import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
from agent import main, update  # noqa: E402
from agent.shared import Stop  # noqa: E402

GATE = 'disallowed-types = [\n  { path = "std::Bad", reason = "x" },\n]\nexcessive-nesting-threshold = 5\n'
SSH = '#!/bin/sh\n[ ! -e "$SSH_BROKEN" ] || exit 255\nwhile [ "$1" = -o ]; do shift 2; done\nshift\nexec sh -c "$*"\n'
RUNS = '[{"url":"u","workflowName":"lint","status":"queued","conclusion":""}]'
GREEN = [
    {"id": i, "name": name, "status": "completed", "conclusion": "success", "details_url": "", "output": {"summary": ""}}
    for i, name in enumerate(main.NEEDED)
]
SLOWER = "| \N{CROSS MARK} | [`` shrink ``](https://x?a=b) | 16.4 s | 18.8 s | -13.06% |\nran on different hardware"
failures = []


def case(name, passed, detail=""):
    if not passed:
        print(f"FAILED  dev: {name}\n{detail}", flush=True)
        failures.append(name)


def write(path, text, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    path.chmod(mode)


class Repo:
    def __init__(self, folder):
        self.folder = Path(folder).resolve()
        self.main = self.folder / "main"
        write(self.folder / "bin/ssh", SSH, 0o755)
        write(self.folder / "bin/gh", f"#!/bin/sh\necho '{RUNS}'\n", 0o755)
        self.broken = self.folder / "broken"
        clean = {k: v for k, v in os.environ.items() if not k.startswith("GIT_") and k != "COMMIT_RANGE"}
        self.env = {
            **clean, "PATH": f"{self.folder}/bin:{clean['PATH']}", "SSH_BROKEN": str(self.broken),
            "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@example.invalid",
            "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@example.invalid",
        }
        self.sh("git init -q --bare -b main origin.git && git init -q -b main main", self.folder)
        write(self.main / "clippy.toml", GATE)
        write(self.main / "Cargo.toml", '[workspace.lints.clippy]\nexit = "deny"\n')
        write(self.main / "scripts/lint_arch.py", "MAX_LINES = 500\n")
        write(self.main / "scripts/check.sh", "test ! -e bad\n")
        write(self.main / ".gitignore", "/target/\n")
        self.sh(f"git add -A && git commit -qm base && git remote add origin {self.folder}/origin.git && git push -q origin main && git fetch -q")
        self.sh(f"git config core.hooksPath {ROOT}/.githooks && git config openchaos.remote server:{self.folder}/server")
        self.sh(f"git config openchaos.worktrees {self.folder}/trees")

    def sh(self, command, cwd=None, **options):
        done = subprocess.run(
            command, shell=True, cwd=cwd or self.main, env=self.env,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, **options,
        )
        return done.returncode, done.stdout

    def dev(self, arguments, cwd=None, **options):
        return self.sh(f"python3 {ROOT}/scripts/dev {arguments}", cwd, **options)

    def denied(self, tool, cwd=None, **arguments):
        event = json.dumps({"tool_name": tool, "tool_input": arguments})
        return '"deny"' in self.dev("hook pre-tool", cwd, input=event)[1]


def worktrees(repo):
    code, out = repo.dev("start one")
    tree = repo.folder / "trees/one"
    case("start makes a worktree", code == 0 and tree.is_dir(), out)
    case("edit in the shared checkout is denied", repo.denied("Edit", file_path=str(repo.main / "a.rs")))
    case("edit in a worktree is allowed", not repo.denied("Edit", file_path=str(tree / "a.rs")))
    case("edit outside the repo is allowed", not repo.denied("Write", file_path="/elsewhere/a.rs"))
    for command in ("cargo test", "cd x && RUSTFLAGS='-D warnings' cargo clippy --all", "time cargo +beta b"):
        case(f"local `{command}` is denied", repo.denied("Bash", command=command))
    for command in ("cargo fmt --all", "scripts/dev run 'cargo test'", "ssh box 'cd x && cargo test'", "git log --grep cargo"):
        case(f"`{command}` is allowed", not repo.denied("Bash", command=command))
    code, out = repo.sh("git commit -q --allow-empty -m 'chore: X'")
    case("commit in the shared checkout is refused", code != 0 and "scripts/dev start" in out, out)
    for target, reason in (("main", "scripts/dev land"), ("topic", "no branches")):
        code, out = repo.sh(f"git push origin $(git commit-tree 'HEAD^{{tree}}' -p HEAD -m x):refs/heads/{target}", tree)
        case(f"a plain push to {target} is refused", code != 0 and reason in out, out)
    write(tree / "a.txt", "one")
    out = repo.dev("status")[1]
    case("status shows uncommitted work", "  one:" in out and "1 uncommitted files" in out, out)
    code, out = repo.dev("finish one")
    case("finish keeps unlanded work", code != 0 and tree.is_dir(), out)
    repo.sh("git remote set-url origin /nowhere")
    code, out = repo.dev("finish one")
    case("finish needs a fresh main", code != 0 and "fetch failed" in out and tree.is_dir(), out)
    repo.sh(f"git remote set-url origin {repo.folder}/origin.git")
    repo.dev("start two")
    write(repo.folder / "trees/two/a.txt", "two")
    out = repo.dev("status", tree)[1]
    case("status warns about the same file", "`two` also changes a.txt" in out, out)
    code, out = repo.sh("git -C trees/two clean -fdq", repo.folder)
    code, out = repo.dev("finish two")
    case("finish removes a landed worktree", code == 0 and not (repo.folder / "trees/two").exists(), out)
    return tree


def jobs(repo, tree):
    write(tree / ".env.local", "secret")
    code, out = repo.dev("""run 'cat a.txt; ls -A; echo "it'"'"'s $((1 + 1))" >$OUT/r'""", tree)
    results = [p.read_text().strip() for p in tree.glob("target/jobs/*/out/r")]
    case("run sees uncommitted files and copies results", code == 0 and "one" in out and results == ["it's 2"], out)
    case("run never sends .env files", ".env.local" not in out, out)
    code, out = repo.dev("""run 'cat a.txt; ls -A; echo "it'"'"'s $((1 + 1))" >$OUT/r'""", tree)
    case("the same files are not tested twice", code == 0 and "already passed" in out, out)
    code, out = repo.dev("run 'echo why; exit 7'", tree)
    case("run returns the exit code", code == 7 and "why" in out and "FAILED" in out, out)
    write(tree / "a.txt", "changed")
    out = repo.dev("run 'cat a.txt; test ! -e left && touch left'", tree)[1]
    out += repo.dev("run 'cat a.txt; test ! -e left; echo clean=$?'", tree)[1]
    case("a lane starts clean", out.count("changed") == 2 and "clean=0" in out, out)
    code, out = repo.dev("run --background 'sleep 60'", tree)
    job = out.split(":")[0]
    state = repo.dev("jobs", tree)[1]
    case("jobs lists a running job", f"running {job}" in state, state)
    repo.dev(f"stop {job}", tree)
    code, out = repo.dev(f"wait {job}", tree)
    case("a stopped job fails", code != 0, out)
    code, out = repo.dev("run --limit 1s 'sleep 30'", tree)
    case("a job past its limit fails", code == 124, out)
    repo.broken.touch()
    code, out = repo.dev("run 'true'", tree)
    case("an unreachable server is named", code == 75 and "not reachable" in out, out)
    repo.broken.unlink()
    write(repo.folder / "report/r.md", "kept")
    code, out = repo.dev(f"put report-1 {repo.folder}/report", tree)
    again = repo.dev(f"put report-1 {repo.folder}/report", tree)[0]
    repo.dev(f"get report-1 {repo.folder}/back", tree)
    kept = repo.folder / "back/report/r.md"
    case("put and get keep a folder, once", code == 0 and again != 0 and kept.is_file(), out)


def gate(repo, tree):
    check = f"python3 {ROOT}/scripts/gate_diff.py"
    case("an unchanged gate passes", repo.sh(check, tree)[0] == 0)
    for path, old, new in (
        ("clippy.toml", '{ path = "std::Bad", reason = "x" },', ""),
        ("clippy.toml", "threshold = 5", "threshold = 9"),
        ("Cargo.toml", '"deny"', '"warn"'),
        ("scripts/lint_arch.py", "500", "900"),
    ):
        text = (tree / path).read_text()
        write(tree / path, text.replace(old, new))
        code, out = repo.sh(check, tree)
        case(f"weaker {path} is refused: {new or 'removed ban'}", code != 0 and "Gate-Loosened" in out, out)
        write(tree / path, text)
    write(tree / "clippy.toml", "")
    repo.sh("git add clippy.toml && git commit --no-verify -qm 'chore: X' -m 'Gate-Loosened: wrong rule'", tree)
    code, out = repo.sh(check, tree)
    case("a stated reason is allowed and printed", code == 0 and "wrong rule" in out, out)


def commit(repo, tree, path, text):
    write(tree / path, text)
    repo.sh(f"git add {path} && git commit --no-verify -qm 'chore: X'", tree)
    return repo.sh("git rev-parse HEAD", tree)[1].strip()


def landing(repo):
    first, second = repo.folder / "trees/first", repo.folder / "trees/second"
    repo.dev("start first")
    repo.dev("start second")
    tip = lambda: repo.sh("git -C origin.git rev-parse main", repo.folder)[1].strip()
    before = tip()
    commit(repo, first, "bad", "x")
    code, out = repo.dev("land", first)
    case("a failed gate pushes nothing", code != 0 and tip() == before and "Nothing was pushed" in out, out)
    repo.sh("git reset -q --hard origin/main", first)
    landed = commit(repo, first, "shared.txt", "first")
    write(first / "loose", "x")
    code, out = repo.dev("land", first)
    case("uncommitted files block landing", code != 0 and tip() == before, out)
    (first / "loose").unlink()
    code, out = repo.dev("land", first)
    case("land pushes the checked commit to main", code == 0 and tip() == landed and "lint: u" in out, out)
    shared = repo.sh("git rev-parse HEAD")[1].strip()
    case("land updates the shared checkout", shared == landed, shared)
    commit(repo, second, "other.txt", "second")
    code, out = repo.dev("land", second)
    parent = repo.sh("git rev-parse HEAD~1", second)[1].strip()
    case("land rebases when main moved", code == 0 and parent == landed and "main moved" in out, out)
    commit(repo, first, "other.txt", "conflict")
    before = tip()
    code, out = repo.dev("land", first)
    status = repo.sh("git status", first)[1]
    case("a conflict is named and undone", code != 0 and "other.txt" in out and "rebase in progress" not in status, out + status)
    case("a conflict pushes nothing", tip() == before)
    write(second / "bad", "x")
    repo.sh("git add bad && git commit --no-verify -qm 'chore: X'", second)
    repo.broken.touch()
    code, out = repo.dev("land", second)
    case("no server means no push", code == 75 and tip() == before, out)
    code, out = repo.dev("land --unchecked 'server is down'", second)
    case("a stated reason lands without the gate", code == 0 and tip() != before and "server is down" in out, out)
    repo.broken.unlink()


def ci():
    red = {**GREEN[0], "conclusion": "failure"}
    for name, checks, expected in (
        ("green CI is green", GREEN, None),
        ("a red check counts", [*GREEN[1:], red], "repo hygiene failed"),
        ("a red beta job does not", [*GREEN, {**red, "name": "rust (beta)"}], None),
        ("a running check counts", [*GREEN[1:], {**red, "status": "in_progress"}], "still running"),
        ("CI that never started counts", [], "repo hygiene has not reported"),
        ("a missing CodSpeed result counts", GREEN[:-1], "CodSpeed Performance Analysis has not reported"),
    ):
        found = main.problems(checks)
        case(name, not found if expected is None else expected in " ".join(found), str(found))
    text = "\n".join(main.codspeed([{**GREEN[-1], "output": {"summary": SLOWER}}]))
    case("CodSpeed changes are listed", "shrink: 16.4 s -> 18.8 s -> -13.06%" in text and "different hardware" in text, text)


MANIFEST = """[workspace.dependencies]
free = "0.0.1"
alias = { package = "renamed", version = "3.0" }
kept = "=1.0.0-alpha.1"
seeded = { version = "0.9", features = ["x"] }
sim = { git = "https://x/sim", rev = "aaaaaaa", features = ["y"] }

[profile.dev]
opt-level = 1
"""
LOCK = "".join(
    f'name = "{name}"\nversion = "{version}"\nsource = "{source}+u"\n'
    for name, version, source in (
        ("free", "0.0.1", "registry"), ("kept", "1.0.0-alpha.1", "registry"), ("seeded", "0.9.5", "registry"),
        ("seeded", "0.10.5", "registry"), ("deep", "2.0.0", "registry"), ("renamed", "3.0.1", "registry"), ("sim", "0.7.2", "git"),
    )
)
OLD, NEW = "a" * 40, "b" * 40
TEXTS = {
    update.MANIFEST: MANIFEST,
    update.GATE: "uvx --from lint-py==1.0.1 lint\nuvx --from x --with lint-py==1.0.1 y\n",
    "one.yml": f"uses: a/b@{OLD} # v1.2.3\n",
    "two.yml": f"uses: a/b@{OLD} # v1.2.3\nbins: cargo-x@6.2.0\n",
}
NEWEST = {"free": "0.0.2", "renamed": "4.1.0", "kept": "1.0.0", "seeded": "0.10.5", "sim": "bbbbbbb", "lint-py": "1.1.0", "a/b": "2.0.0", "cargo-x": "6.2.0"}


def updates():
    for requirement, version, expected in (
        ("1", "1.9.0", "1"), ("1", "2.3.4", "2"), ("0.54", "0.54.10", "0.54"), ("0.54", "0.60.1", "0.60"),
        ("0.0.1", "0.0.2", "0.0.2"), ("6.2.0", "6.3.0", "6.2.0"), ("0.9", "1.0.0", "1.0"),
    ):
        got = update.raised(requirement, version)
        case(f"{requirement} becomes {expected} for {version}", got == expected, got)

    release = lambda vers, yanked=False, rust=None: json.dumps({"name": "x", "vers": vers, "yanked": yanked, "rust_version": rust})
    index = "\n".join([release("1.9.0"), release("1.10.0"), release("1.11.0", rust="1.200"), release("1.12.0", yanked=True), release("2.0.0-rc.1")])
    case("yanked, unstable and too new releases are skipped", update.newest_release(index, "1.100") == "1.10.0")
    tags = f"{OLD}\trefs/tags/v9.0.0\n{OLD}\trefs/tags/v10.0.0\n{NEW}\trefs/tags/v10.0.0^{{}}\n{OLD}\trefs/tags/v11\n"
    case("an annotated tag resolves to its commit", update.newest_tag(tags) == ("10.0.0", NEW))

    pins = update.pins_in(TEXTS, LOCK)
    newest = {pin: update.Newest(NEWEST[pin.name], NEW) for pin in pins}
    held, seeds = {"kept": "why"}, ["seeded", "sim"]
    chosen, left = update.decide(pins, newest, held, seeds, [])
    names = lambda moves: sorted({move.pin.name for move in moves})
    case("held and seeded ones stay", names(chosen) == ["a/b", "free", "lint-py", "renamed"], names(chosen))
    case("what stays is reported", names(left) == ["kept", "seeded", "sim"], names(left))
    case("a seeded one moves by name", names(update.decide(pins, newest, held, seeds, ["seeded"])[0]) == ["seeded"])
    for name in ("kept", "unknown"):
        try:
            update.decide(pins, newest, held, seeds, [name])
            case(f"{name} is refused by name", False)
        except Stop:
            pass

    after = dict(TEXTS)
    for move in chosen + left[1:]:
        for path in move.pin.files:
            after[path] = update.rewrite(after[path], move)
    whole = "\n".join(after.values())
    for text, count in (
        ('free = "0.0.2"', 1), ('package = "renamed", version = "4.1"', 1), ('kept = "=1.0.0-alpha.1"', 1), ('seeded = { version = "0.10", features', 1),
        ('rev = "bbbbbbb", features', 1), ("lint-py==1.1.0", 2), (f"a/b@{NEW} # v2.0.0", 2), ("cargo-x@6.2.0", 1),
    ):
        case(f"the files say {text}", whole.count(text) == count, whole)
    case("the lockfile update leaves held and seeded ones", update.lock_specs(LOCK, held, seeds, []) == ["deep@2.0.0", "free@0.0.1", "renamed@3.0.1"])


with tempfile.TemporaryDirectory() as directory:
    repo = Repo(directory)
    tree = worktrees(repo)
    if sys.platform == "linux":
        jobs(repo, tree)
        landing(repo)
    else:
        print("skipped  dev: jobs and landing (need Linux)")
    gate(repo, tree)
ci()
updates()
if failures:
    sys.exit(f"dev-selftest: {len(failures)} case(s) failed")
print("dev-selftest: passed")
