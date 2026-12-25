import json
import os
import re
from collections import namedtuple
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.error import URLError
from urllib.request import Request, urlopen

from agent.shared import Stop, git, run

BEHIND = 3
MANIFEST = "Cargo.toml"
GATE = "scripts/check.sh"

DEPENDENCIES = re.compile(r"^\[workspace\.dependencies\]\n(.*?)(?=^\[|\Z)", re.MULTILINE | re.DOTALL)
CRATE = re.compile(r'^(?:[\w-]+ = \{ package = "(?=[\w-]+", version))?([\w-]+)(?:", version = | = (?:\{ version = )?)"([^"]+)"', re.MULTILINE)
GIT_CRATE = re.compile(r'^([\w-]+) = \{ git = "([^"]+)", rev = "([^"]+)"', re.MULTILINE)
ACTION = re.compile(r"uses: ([\w.-]+/[\w.-]+)@([0-9a-f]{40}) # v([\d.]+)")
CARGO_TOOL = re.compile(r"bins: ([\w-]+)@([\d.]+)")
PYTHON_TOOL = re.compile(r"\b([a-z][a-z-]*[a-z])(?:@|==)(\d[\d.]*\d)")
LOCKED = re.compile(r'name = "([^"]+)"\nversion = "([^"]+)"\nsource = "(registry|git)')
RELEASE_TAG = re.compile(r"^([0-9a-f]{40})\trefs/tags/v(\d+\.\d+\.\d+)(\^\{\})?$", re.MULTILINE)

# `used` is what the files say and `have` is what a build gets. They differ for a crate in Cargo.lock.
Pin = namedtuple("Pin", "kind name used have source files")
Newest = namedtuple("Newest", "version commit")
Move = namedtuple("Move", "pin newest")


def numbers(version):
    return tuple(int(part) for part in version.split("+")[0].split("."))


def accepts(requirement, version):
    wanted, got = numbers(requirement), numbers(version)
    fixed = next((i for i, part in enumerate(wanted) if part), len(wanted) - 1) + 1
    return got[:fixed] == wanted[:fixed] and got >= wanted


def raised(requirement, version):
    if accepts(requirement, version):
        return requirement
    return ".".join(version.split("+")[0].split(".")[: requirement.count(".") + 1])


def newest_release(index, rust):
    releases = [json.loads(line) for line in index.splitlines()]
    usable = [
        r["vers"]
        for r in releases
        if not r["yanked"] and "-" not in r["vers"] and numbers(r.get("rust_version") or "0") <= numbers(rust)
    ]
    if not usable:
        raise Stop(f"No release of {releases[0]['name']} works with Rust {rust}.")
    return max(usable, key=numbers)


def newest_tag(listing):
    tags = {}
    for commit, version, peeled in RELEASE_TAG.findall(listing):
        if peeled or version not in tags:
            tags[version] = commit
    if not tags:
        raise Stop("An action has no vX.Y.Z tag.")
    version = max(tags, key=numbers)
    return Newest(version, tags[version])


def locked_version(lock, name, requirement):
    found = [version for package, version, _ in LOCKED.findall(lock) if package == name]
    exact = requirement.lstrip("=")
    fitting = [v for v in found if v == exact or ("-" not in v and "-" not in exact and accepts(exact, v))]
    return fitting[0] if fitting else exact


def pins_in(texts, lock):
    section = DEPENDENCIES.search(texts[MANIFEST]).group(1)
    pins = [
        Pin("crate", name, used, locked_version(lock, name, used), None, (MANIFEST,))
        for name, used in CRATE.findall(section)
    ]
    pins += [Pin("git", name, rev, rev, url, (MANIFEST,)) for name, url, rev in GIT_CRATE.findall(section)]
    found = {}
    for path, text in texts.items():
        if path == MANIFEST:
            continue
        tools = [("python", PYTHON_TOOL)] if path == GATE else [("cargo", CARGO_TOOL)]
        for kind, pattern in tools:
            for name, used in pattern.findall(text):
                found.setdefault((kind, name, used, None), []).append(path)
        for name, commit, used in ACTION.findall(text):
            found.setdefault(("action", name, used, commit), []).append(path)
    return pins + [Pin(kind, name, used, used, source, tuple(dict.fromkeys(paths))) for (kind, name, used, source), paths in found.items()]


def is_behind(pin, newest):
    if pin.kind == "git":
        return not newest.commit.startswith(pin.have)
    return pin.have != newest.version


def decide(pins, newest, held, seeds, names):
    known = {pin.name for pin in pins}
    for name in names:
        if name in held:
            raise Stop(f"{name} is held: {held[name]}\nTo release it, remove it from [workspace.metadata.held] in {MANIFEST}.")
        if name not in known:
            raise Stop(f"{name} is not a direct dependency. Known: {', '.join(sorted(known))}")
    behind = [Move(pin, newest[pin]) for pin in pins if is_behind(pin, newest[pin])]
    chosen = [m for m in behind if m.pin.name in names or not (names or m.pin.name in held or m.pin.name in seeds)]
    return chosen, [m for m in behind if m not in chosen and not names]


def rewrite(text, move):
    pin, newest = move
    name = re.escape(pin.name)
    if pin.kind == "crate":
        new = raised(pin.used, newest.version)
        before = rf'(?:^{name} = (?:\{{ version = )?|\{{ package = "{name}", version = )"'
        return re.sub(rf'({before}){re.escape(pin.used)}"', rf'\g<1>{new}"', text, flags=re.MULTILINE)
    if pin.kind == "git":
        return text.replace(f'"{pin.source}", rev = "{pin.used}"', f'"{pin.source}", rev = "{newest.commit[:7]}"')
    if pin.kind == "action":
        return text.replace(f"{pin.name}@{pin.source} # v{pin.used}", f"{pin.name}@{newest.commit} # v{newest.version}")
    return re.sub(rf"\b({name}(?:@|==)){re.escape(pin.used)}(?![\d.])", rf"\g<1>{newest.version}", text)


def lock_specs(lock, held, seeds, names):
    return sorted(
        f"{name}@{version}"
        for name, version, source in LOCKED.findall(lock)
        if name in names or not (names or name in held or name in seeds or source == "git")
    )


def download(url):
    try:
        with urlopen(Request(url, headers={"User-Agent": "dependency-update"}), timeout=30) as answer:
            return answer.read().decode()
    except (URLError, TimeoutError) as error:
        raise Stop(f"{url}: {error}")


def crate_index(name):
    folder = {1: "1", 2: "2", 3: f"3/{name[0]}"}.get(len(name), f"{name[:2]}/{name[2:4]}")
    return download(f"https://index.crates.io/{folder}/{name}")


def look_up(pin, rust):
    if pin.kind in ("crate", "cargo"):
        return Newest(newest_release(crate_index(pin.name), rust), None)
    if pin.kind == "python":
        return Newest(json.loads(download(f"https://pypi.org/pypi/{pin.name}/json"))["info"]["version"], None)
    if pin.kind == "git":
        commit = git("ls-remote", pin.source, "HEAD").split()[0]
        return Newest(commit[:7], commit)
    return newest_tag(git("ls-remote", "--tags", f"https://github.com/{pin.name}"))


def show(moves, held, seeds):
    for pin, newest in moves:
        line = f"{pin.name} {pin.have} -> {newest.version}"
        if pin.name in held:
            print(f"held    {line}: {held[pin.name]}")
        elif pin.name in seeds:
            print(f"alone   {line}: it can change what a seed does. Run `scripts/dev update {pin.name}` in its own commit")
        else:
            print(f"behind  {line}")


def update(options):
    top = Path(git("rev-parse", "--show-toplevel"))
    metadata = json.loads(run(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=top).stdout)
    held, seeds = metadata["metadata"]["held"], metadata["metadata"]["seeds"]
    rust = metadata["packages"][0]["rust_version"]
    workflows = sorted(path.relative_to(top).as_posix() for path in (top / ".github/workflows").glob("*.yml"))
    texts = {path: (top / path).read_text(encoding="utf-8") for path in (MANIFEST, GATE, *workflows)}
    lock = (top / "Cargo.lock").read_text(encoding="utf-8")

    pins = pins_in(texts, lock)
    with ThreadPoolExecutor(8) as pool:
        newest = dict(zip(pins, pool.map(lambda pin: look_up(pin, rust), pins)))
    chosen, left = decide(pins, newest, held, seeds, options.names)
    if options.check:
        show(chosen + left, held, seeds)
        return BEHIND if any(move.pin.name not in held for move in chosen + left) else 0

    changed = dict(texts)
    for move in chosen:
        for path in move.pin.files:
            changed[path] = rewrite(changed[path], move)
    for path, text in changed.items():
        if text != texts[path]:
            (top / path).write_text(text, encoding="utf-8")
    specs = lock_specs(lock, held, seeds, options.names)
    if specs:
        env = {**os.environ, "CARGO_RESOLVER_INCOMPATIBLE_RUST_VERSIONS": "fallback"}
        done = run(["cargo", "update", "--quiet", *specs], cwd=top, env=env, timeout=600, check=False)
        if done.returncode:
            for path, text in texts.items():
                (top / path).write_text(text, encoding="utf-8")
            (top / "Cargo.lock").write_text(lock, encoding="utf-8")
            raise Stop(f"cargo update failed, so nothing was changed:\n{done.stderr.strip()}")
    for pin, new in chosen:
        print(f"moved   {pin.name} {pin.have} -> {new.version}")
    after = (top / "Cargo.lock").read_text(encoding="utf-8")
    print(f"Cargo.lock: {len(set(LOCKED.findall(after)) - set(LOCKED.findall(lock)))} packages changed")
    show(left, held, seeds)
    if any(move.pin.name in seeds for move in chosen):
        print("Saved plans may replay differently. AGENTS.md says which proof the commit message needs.")
    print("Next: `scripts/dev check`, commit, `scripts/dev land`")
    return 0
