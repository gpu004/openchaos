"""Architecture rules that clippy cannot express.

Every tool error, missing path or empty file list raises, so a broken check exits nonzero.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HOOKS = "crates/openchaos-bench/src/hooks.rs"
MAX_LINES = 500
CORE_DEPENDENCIES = {}
LANG_DEPENDENCIES = {None: {"openchaos-core", "hegeltest"}, "dev": {"anyhow", "clap"}}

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


def files(*patterns):
    """Tracked and new files, so a check sees a file before `git add` does."""
    listed = output_of(
        "git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", *patterns
    )
    existing = [p for p in listed.split("\0") if p and (ROOT / p).exists()]
    return non_empty(existing, f"files matching {' '.join(patterns)}")


def line_of(text, position):
    return text.count("\n", 0, position) + 1


def blank(match):
    return re.sub(r"[^\n]", " ", match.group())


def check_manifests():
    """Returns the source directory of the core crate."""
    metadata = json.loads(
        output_of("cargo", "metadata", "--no-deps", "--format-version", "1")
    )
    packages = {
        Path(p["manifest_path"]).relative_to(ROOT).as_posix(): p
        for p in metadata["packages"]
    }
    core = non_empty(
        [m for m, p in packages.items() if p["name"] == "openchaos-core"], "core crate"
    )[0]
    non_empty([m for m in packages if m.startswith("lang/")], "lang/* crate")
    for manifest, package in packages.items():
        if "\n[lints]\nworkspace = true\n" not in read(manifest):
            report(
                manifest,
                1,
                "Crate does not inherit the workspace lints.",
                "Add `[lints]` with `workspace = true`.",
            )
        if manifest == core:
            allowed = CORE_DEPENDENCIES
        elif manifest.startswith("lang/"):
            allowed = LANG_DEPENDENCIES
        else:
            continue
        for dependency in package["dependencies"]:
            if dependency["name"] not in allowed.get(dependency["kind"], ()):
                report(
                    manifest,
                    1,
                    f"Dependency `{dependency['name']}` is not on the allowlist.",
                    "Core has no dependencies; lang/* draws randomness from Hegel and SimRng only.",
                )
    return core.replace("Cargo.toml", "src/")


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
    texts = {path: read(path) for path in files("*.rs")}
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
        if path != HOOKS:
            for match in re.finditer(r"\bunsafe\b", code):
                report(
                    path,
                    line_of(code, match.start()),
                    f"unsafe outside {HOOKS}.",
                    "Use a safe API; only the Valgrind client-request asm needs unsafe.",
                )
        if path.startswith(core_src):
            for match in re.finditer(r"\bstd\b", code):
                report(
                    path,
                    line_of(code, match.start()),
                    "openchaos-core references std.",
                    "Core is no_std so clocks, threads and I/O cannot be named; use core or alloc.",
                )
        if path.startswith("lang/"):
            for match in TYPE_DEFINITION.finditer(code):
                if match.group(1) in core_types:
                    report(
                        path,
                        line_of(code, match.start()),
                        f"Language package defines `{match.group(1)}`, which core already owns.",
                        "Re-export or bind the openchaos-core type instead of a second implementation.",
                    )


def check_workflows():
    for workflow in files(".github/workflows/*.yml", ".github/workflows/*.yaml"):
        for number, line in enumerate(read(workflow).splitlines(), 1):
            uses = re.match(r"\s*(?:- )?uses:\s*(.*)", line)
            if uses and not PINNED_ACTION.fullmatch(uses.group(1)):
                report(
                    workflow,
                    number,
                    "Action is not pinned to a SHA with an exact version comment.",
                    "Write `owner/action@<40-hex SHA> # vX.Y.Z`.",
                )


def check_typography():
    for path in files("*.md", "*.rs", "*.toml"):
        for number, line in enumerate(read(path).splitlines(), 1):
            if TYPOGRAPHY.search(line):
                report(
                    path,
                    number,
                    "Em dash or curly double quote.",
                    "Use a period, a comma or a straight quote.",
                )


check_sources(check_manifests())
check_workflows()
check_typography()
if violations:
    sys.exit(f"\nlint-arch: {len(violations)} violation(s)")
