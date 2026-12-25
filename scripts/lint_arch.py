import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BENCH_HOOKS = "crates/openchaos-bench/src/hooks.rs"
MAX_LINES = 500
CORE_DEPENDENCIES = {
    None: {"libc", "rand", "turmoil"},
    "dev": {
        "futures",
        "openraft",
        "openraft-macros",
        "openraft-rt",
        "openraft-rt-tokio",
        "serde",
        "serde_json",
        "tokio",
    },
}

COMMENT_OR_LITERAL = re.compile(
    r"""//[^\n]*|/\*.*?\*/|\b[bc]?r(?P<hashes>\#*)".*?"(?P=hashes)"""
    r"""|"(?:\\.|[^"\\])*"|'(?:\\.[^'\n]*|[^\\'\n])'""",
    re.DOTALL,
)
BLANKS_AND_ATTRIBUTES = re.compile(r"(?:\s|#\[[^\]]*\])*")
RESTRICTED_ITEM = re.compile(r"pub\s*\(")
PRIVATE_ITEM = re.compile(
    r"(?:async |const |unsafe )*(?:fn|struct|enum|union|trait|type|mod|static|const)\b"
)
CORE_TYPE = re.compile(r"\bpub(?:\(crate\))? (?:struct|enum|union|trait|type) (\w+)")
TYPE_DEFINITION = re.compile(r"\b(?:struct|enum|union|trait|type)\s+(\w+)")
TYPOGRAPHY = re.compile("[\u2014\u201c\u201d]")
PINNED_ACTION = re.compile(r"\S+@[0-9a-f]{40} # v\d+\.\d+\.\d+")

OWN_VERSION = re.compile(r"""(?:^(?!(?:path|package)\s*=)[\w-]+|\b(?:version|git))\s*=\s*["']""")

violations = []


def report(path, line, violation, fix):
    violations.append((path, line))
    print(f"[ARCH] {path}:{line}\n  Violation: {violation}\n  Fix: {fix}")


def output_of(*command):
    return subprocess.run(
        command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True
    ).stdout


def non_empty(items, what):
    if not items:
        raise SystemExit(f"lint-arch: found no {what}")
    return items


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def tracked_and_new_files(*patterns):
    listed = output_of(
        "git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", *patterns
    )
    existing = [p for p in listed.split("\0") if p and (ROOT / p).exists()]
    return non_empty(existing, f"files matching {' '.join(patterns)}")


def line_of(text, position):
    return text.count("\n", 0, position) + 1


def blank(match):
    return re.sub(r"[^\n]", " ", match.group())


def workspace():
    return json.loads(output_of("cargo", "metadata", "--no-deps", "--format-version", "1"))


def packages_by_manifest(metadata):
    return {
        Path(p["manifest_path"]).relative_to(ROOT).as_posix(): p
        for p in metadata["packages"]
    }


def core_manifest(packages):
    return non_empty(
        [m for m, p in packages.items() if p["name"] == "openchaos"], "core crate"
    )[0]


def check_manifests(packages, core):
    for manifest, package in packages.items():
        if "\n[lints]\nworkspace = true\n" not in read(manifest):
            report(
                manifest,
                1,
                "Crate does not inherit the workspace lints.",
                "Add `[lints]` with `workspace = true`.",
            )
        if manifest != core:
            continue
        for dependency in package["dependencies"]:
            if dependency["name"] not in CORE_DEPENDENCIES.get(dependency["kind"], ()):
                report(
                    manifest,
                    1,
                    f"Dependency `{dependency['name']}` is not on the allowlist.",
                    "Core stays small and free of property-testing libraries. Put the feature in its own crate.",
                )


def check_versions(packages, held):
    for manifest in packages:
        in_dependencies = False
        for number, line in enumerate(read(manifest).splitlines(), 1):
            if line.startswith("["):
                in_dependencies = "dependencies" in line
            elif in_dependencies and OWN_VERSION.search(line):
                report(
                    manifest,
                    number,
                    "Dependency version outside the root Cargo.toml.",
                    "Put the version in [workspace.dependencies] and write `name.workspace = true` here.",
                )
    exact = {
        dependency["name"]
        for package in packages.values()
        for dependency in package["dependencies"]
        if dependency["req"].startswith("=")
    }
    for name in sorted(exact ^ {name for name, reason in held.items() if reason.strip()}):
        report(
            "Cargo.toml",
            1,
            f"`{name}` needs both an exact version and a reason, or neither.",
            "Pin it with `=` and say why in [workspace.metadata.held], or remove both.",
        )


def check_comments(path, text, code):
    documented = None
    for match in COMMENT_OR_LITERAL.finditer(text):
        comment, line = match.group(), line_of(text, match.start())
        if not comment.startswith(("//", "/*")):
            continue
        item = BLANKS_AND_ATTRIBUTES.match(code, match.end()).end()
        if comment.startswith("///") and not comment.startswith("////"):
            starts_line = item == 0 or code[item - 1] == "\n"
            private = starts_line and PRIVATE_ITEM.match(code, item)
            if item != documented and (private or RESTRICTED_ITEM.match(code, item)):
                report(
                    path,
                    line,
                    "Doc comment on an item that is not public.",
                    "Delete it, or say it with a name, a type or a named test.",
                )
            documented = item
        elif comment.startswith("//!"):
            continue
        elif not (comment.startswith("// SAFETY: ") and code.startswith("unsafe", item)):
            report(
                path,
                line,
                "Comment in Rust source.",
                "Delete it, rename to make it obvious, move it into a /// doc comment, or encode it as a named test.",
            )


def check_sources(core_src):
    unsafe_allowed = (BENCH_HOOKS, f"{core_src}os.rs")
    texts = {path: read(path) for path in tracked_and_new_files("*.rs")}
    codes = {p: COMMENT_OR_LITERAL.sub(blank, text) for p, text in texts.items()}
    core_types = non_empty(
        {
            name
            for path, code in codes.items()
            if path.startswith(core_src)
            for name in CORE_TYPE.findall(code)
        },
        "core types",
    )
    for path, code in codes.items():
        check_comments(path, texts[path], code)
        lines = texts[path].count("\n")
        if lines > MAX_LINES:
            report(
                path,
                lines,
                f"File exceeds {MAX_LINES} lines ({lines}).",
                "Split it by concern into focused modules.",
            )
        if path not in unsafe_allowed:
            for match in re.finditer(r"\bunsafe\b", code):
                report(
                    path,
                    line_of(code, match.start()),
                    f"unsafe outside {' and '.join(unsafe_allowed)}.",
                    "Use a safe API; only the Valgrind asm and the replaced C functions need unsafe.",
                )
        if not path.startswith(core_src):
            for match in TYPE_DEFINITION.finditer(code):
                if match.group(1) in core_types:
                    report(
                        path,
                        line_of(code, match.start()),
                        f"Defines `{match.group(1)}`, which core already owns.",
                        "Use the openchaos type instead of a second implementation.",
                    )


def check_workflows():
    for workflow in tracked_and_new_files(".github/workflows/*.yml", ".github/workflows/*.yaml"):
        for number, line in enumerate(read(workflow).splitlines(), 1):
            if re.search(r"\bissue list\b.*--(?:author|app|search)\b", line):
                report(
                    workflow,
                    number,
                    "Issue lookup through GitHub's search, which can miss an open issue and so open a duplicate.",
                    "List with `--json number,title,author` and filter in jq.",
                )
            uses = re.match(r"\s*(?:- )?uses:\s*(.*)", line)
            if uses and not PINNED_ACTION.fullmatch(uses.group(1)):
                report(
                    workflow,
                    number,
                    "Action is not pinned to a SHA with an exact version comment.",
                    "Write `owner/action@<40-hex SHA> # vX.Y.Z`.",
                )


def check_typography():
    for path in tracked_and_new_files("*.md", "*.rs", "*.toml"):
        for number, line in enumerate(read(path).splitlines(), 1):
            if TYPOGRAPHY.search(line):
                report(
                    path,
                    number,
                    "Em dash or curly double quote.",
                    "Use a period, a comma or a straight quote.",
                )


metadata = workspace()
packages = packages_by_manifest(metadata)
core = core_manifest(packages)
check_manifests(packages, core)
check_versions(packages, metadata["metadata"]["held"])
check_sources(core.replace("Cargo.toml", "src/"))
check_workflows()
check_typography()
if violations:
    sys.exit(f"\nlint-arch: {len(violations)} violation(s)")
