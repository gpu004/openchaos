import json
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ENV = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}

CARGO_REUSABLE_COPY = ROOT / "target/gate-selftest"

CORE = "crates/openchaos/src/plan.rs"
CORE_MANIFEST = "crates/openchaos/Cargo.toml"
BENCH = "crates/openchaos-bench/src/report.rs"

MUST_PASS = None
COMMENT = "Comment in Rust source"
DEPENDENCY = "is not on the allowlist"
PRIVATE_DOC = "not public"
TYPE = "which core already owns"
OWN_VERSION = "outside the root Cargo.toml"
HELD = "needs both an exact version and a reason"

ARCH_PLANTS = [
    ("core dep hegeltest", CORE_MANIFEST, '[dependencies.hegeltest]\nversion = "0.46"', DEPENDENCY),
    ("core dep renamed hegeltest", CORE_MANIFEST, '[dependencies.pbt]\npackage = "hegeltest"\nversion = "0.46"', DEPENDENCY),
    ("core dep tokio", CORE_MANIFEST, '[dependencies.tokio]\nversion = "1"', DEPENDENCY),
    ("core dev-dep hegeltest", CORE_MANIFEST, '[dev-dependencies.hegeltest]\nversion = "0.46"', DEPENDENCY),
    ("version in a crate", "crates/openchaos-hegel/Cargo.toml", '[dev-dependencies.libc]\nversion = "0.2"', OWN_VERSION),
    ("short version in a crate", "crates/openchaos-hegel/Cargo.toml", '[build-dependencies]\nlibc = "0.2"', OWN_VERSION),
    ("second struct Plan", BENCH, "pub struct Plan;", TYPE),
    ("second private enum Kind", BENCH, "enum Kind {}", TYPE),
    ("second type alias Fault", BENCH, "pub type Fault = u8;", TYPE),
    ("second trait Plan", BENCH, "pub trait Plan {}", TYPE),
    ("second pub(in path) struct Fault", BENCH, "pub(in crate::report) struct Fault;", TYPE),
    ("line comment", CORE, "// narration", COMMENT),
    ("line comment without space", CORE, "//narration", COMMENT),
    ("trailing comment", CORE, "const A: u8 = 1; // narration", COMMENT),
    ("trailing comment without space", CORE, "const A: u8 = 1; //narration", COMMENT),
    ("comment after a string", CORE, 'const A: &str = "a"// narration', COMMENT),
    ("block comment", CORE, "/* narration */", COMMENT),
    ("block doc comment", CORE, "/** narration */", COMMENT),
    ("four-slash comment", CORE, "//// narration", COMMENT),
    ("SAFETY comment on safe code", CORE, "const A: u8 = 1; // SAFETY: narration", COMMENT),
    ("comment in a new file", "crates/openchaos/src/new.rs", "// narration", COMMENT),
    ("comment in a path with a space", "crates/openchaos/src/a b.rs", "// narration", COMMENT),
    ("doc on pub(crate) fn", CORE, "/// Narration.\n#[must_use]\npub(crate) fn f() {}", PRIVATE_DOC),
    ("doc on private struct", CORE, "/// Narration.\nstruct Hidden;", PRIVATE_DOC),
    ("501-line file", "crates/openchaos/src/big.rs", "\n" * 500, "exceeds 500 lines"),
    ("501-line file in src/tests", "crates/openchaos/src/tests/big.rs", "\n" * 500, "exceeds 500 lines"),
    ("unsafe outside hooks.rs", BENCH, "unsafe fn f() {}", "unsafe outside"),
    ("unsafe in core outside os.rs", CORE, "unsafe fn f() {}", "unsafe outside"),
    ("action with a major-only comment", ".github/workflows/plant.yml", f"uses: a/b@{'0' * 40} # v1", "not pinned"),
    ("action pinned to a tag", ".github/workflows/plant.yml", "uses: a/b@v1.2.3", "not pinned"),
    ("issue lookup through search", ".github/workflows/plant.yml", "run: gh issue list --author x", "can miss an open issue"),
    ("em dash in Markdown", "README.md", "a \N{EM DASH} b", "Em dash"),
    ("curly quotes in Markdown", "docs/a b.md", "\N{LEFT DOUBLE QUOTATION MARK}a\N{RIGHT DOUBLE QUOTATION MARK}", "Em dash"),
    ("em dash in Rust", CORE, 'const A: &str = "\N{EM DASH}";', "Em dash"),
    ("em dash in TOML", "rustfmt.toml", "# \N{EM DASH}", "Em dash"),
]

ALLOWED = '''
/// A plain // doc comment that says unsafe and std.
pub const URL: &str = "https://a // b /* c */ unsafe std";
pub const QUOTE: char = '"';
pub fn first<'a>(a: &'a str, _b: &'a str) -> &'a str { a }
'''

CORE_PLANTS = {
    "hegel in core": "pub use hegel::TestCase;",
    "hegel alias in core": "pub use hegel as h;",
}

CLIPPY_CONTROL = "#[must_use] pub fn f() -> usize { std::collections::BTreeMap::<u8, u8>::new().len() }"
METHOD = "clippy::disallowed_methods"
KIND = "clippy::disallowed_types"
CLIPPY_PLANTS = {
    "HashMap alias": (KIND, "pub fn f() -> usize { use std::collections::HashMap as M; M::<u8, u8>::new().len() }"),
    "Instant alias": (KIND, "pub use std::time::Instant as Tick;"),
    "RandomState": (KIND, "pub type S = std::hash::RandomState;"),
    "DefaultHasher": (KIND, "pub type H = std::hash::DefaultHasher;"),
    "AtomicU64": (KIND, "pub static N: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);"),
    "OnceLock": (KIND, "pub static N: std::sync::OnceLock<u8> = std::sync::OnceLock::new();"),
    "Condvar": (KIND, "pub fn f(c: &std::sync::Condvar) { c.notify_all(); }"),
    "mpsc::channel": (METHOD, "pub fn f() -> bool { std::sync::mpsc::channel::<u8>().1.recv().is_ok() }"),
    "thread::scope": (METHOD, "pub fn f() { std::thread::scope(|_| {}); }"),
    "thread::Builder": (METHOD, "pub fn f() -> bool { std::thread::Builder::new().spawn(|| 1).is_ok() }"),
    "thread::park_timeout": (METHOD, "pub fn f() { std::thread::park_timeout(core::time::Duration::ZERO); }"),
    "available_parallelism": (METHOD, "pub fn f() -> bool { std::thread::available_parallelism().is_ok() }"),
    "process::id": (METHOD, "pub fn f() -> u32 { std::process::id() }"),
    "env::args": (METHOD, "pub fn f() -> usize { std::env::args().count() }"),
    "env::vars": (METHOD, "pub fn f() -> usize { std::env::vars().count() }"),
    "file mtime": (METHOD, "pub fn f(m: &std::fs::Metadata) -> bool { m.modified().is_ok() }"),
    "TcpStream::connect": (METHOD, "pub fn f() -> bool { std::net::TcpStream::connect(\"x:1\").is_ok() }"),
    "pointer address": (METHOD, "pub fn f(x: &u8) -> usize { core::ptr::from_ref(x).addr() }"),
    "mutable pointer address": (METHOD, "pub fn f(x: &mut u8) -> usize { core::ptr::from_mut(x).addr() }"),
    "pointer format": ("clippy::pointer_format", "pub fn f(x: &u8) -> String { format!(\"{x:p}\") }"),
    "debug_assert!": ("clippy::disallowed_macros", "pub fn f(a: bool) { debug_assert!(a); }"),
    "unreachable!": ("clippy::unreachable", "pub fn f() { unreachable!() }"),
    "process::exit": ("clippy::exit", "pub fn f() { std::process::exit(1) }"),
    ".ok() on a Result": ("clippy::unused_result_ok", "pub fn f() { std::fs::remove_file(\"x\").ok(); }"),
    "nesting": ("clippy::excessive_nesting", "pub fn f(a: bool) { { { { { if a { drop(String::new()); } } } } } }"),
    "#[allow]": ("clippy::allow_attributes", "#[allow(dead_code, reason = \"because\")] pub fn f() {}"),
}
EXPECT_BAN = "#[expect(clippy::disallowed_types, reason = \"because\")] pub fn f() {}"


def run(command, cwd, env=ENV):
    return subprocess.run(
        command, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
    )


def copy_repo(copy):
    listed = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT, env=ENV, check=True, stdout=subprocess.PIPE, text=True,
    ).stdout
    for name in filter(None, listed.split("\0")):
        if (ROOT / name).is_file():
            (copy / name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy(ROOT / name, copy / name)
    subprocess.run(["git", "init", "--quiet"], cwd=copy, env=ENV, check=True)
    return copy


def append(copy, path, text):
    target = copy / path
    target.parent.mkdir(parents=True, exist_ok=True)
    with target.open("a", encoding="utf-8") as file:
        file.write(f"\n{text}\n")


def replace(copy, path, old, new):
    text = (copy / path).read_text(encoding="utf-8")
    assert old in text, f"{path} no longer contains {old!r}"
    (copy / path).write_text(text.replace(old, new), encoding="utf-8")


def arch_case(name, expected, plant, cwd=".", broken_tool=None):
    with tempfile.TemporaryDirectory() as directory:
        copy = copy_repo(Path(directory, "repo"))
        plant(copy)
        env = ENV
        if broken_tool:
            tool = Path(directory, "bin", broken_tool)
            tool.parent.mkdir()
            tool.write_text("#!/bin/sh\nexit 2\n")
            tool.chmod(0o755)
            env = {**ENV, "PATH": f"{tool.parent}:{ENV['PATH']}"}
        result = run(["sh", str(copy / "scripts/lint-arch.sh")], copy / cwd, env)
    if expected is MUST_PASS:
        return name, result.returncode == 0, result.stdout
    return name, result.returncode != 0 and expected in result.stdout, result.stdout


def rename_core(copy):
    (copy / "crates/openchaos").rename(copy / "crates/core")
    for manifest in copy.glob("crates/openchaos-*/Cargo.toml"):
        replace(copy, manifest, '"../openchaos"', '"../core"')
    append(copy, "crates/core/Cargo.toml", '[dependencies.hegeltest]\nversion = "0.46"')


def arch_cases():
    yield "control", MUST_PASS, lambda copy: None
    yield "control with lookalikes", MUST_PASS, lambda copy: append(copy, CORE, ALLOWED)
    for name, path, text, expected in ARCH_PLANTS:
        yield name, expected, lambda copy, path=path, text=text: append(copy, path, text)
    yield "crate without [lints]", "does not inherit", lambda copy: replace(
        copy, CORE_MANIFEST, "[lints]\nworkspace = true\n", ""
    )
    yield "exact version without a reason", HELD, lambda copy: replace(copy, "Cargo.toml", 'libc = "0.2"', 'libc = "=0.2.191"')
    yield "reason without an exact version", HELD, lambda copy: replace(
        copy, "Cargo.toml", "[workspace.metadata.held]\n", '[workspace.metadata.held]\nlibc = "because"\n'
    )
    yield "core moved to another directory", DEPENDENCY, rename_core
    comment = lambda copy: append(copy, CORE, "// narration")
    yield "run from scripts/", COMMENT, comment, "scripts"
    yield "outside a git repository", "ls-files", lambda copy: shutil.rmtree(copy / ".git")
    yield "git fails", "ls-files", lambda copy: None, ".", "git"
    yield "cargo fails", "metadata", lambda copy: None, ".", "cargo"
    yield "no workflows", "found no files", lambda copy: shutil.rmtree(copy / ".github")


def arch():
    with ThreadPoolExecutor(4) as pool:
        yield from pool.map(lambda case: arch_case(*case), arch_cases())


def clippy_codes(crate, plants):
    shutil.rmtree(CARGO_REUSABLE_COPY, ignore_errors=True)
    copy = copy_repo(CARGO_REUSABLE_COPY)
    body = "\n".join(f"pub mod p{i} {{ {plant} }}" for i, plant in enumerate(plants))
    append(copy, f"{crate}/src/lib.rs", "pub mod plant;")
    (copy / crate / "src/plant.rs").write_text(f"{body}\n", encoding="utf-8")
    result = subprocess.run(
        ["cargo", "clippy", "--quiet", "--message-format=json", "--all-features", "--lib"],
        cwd=copy / crate, env={**ENV, "CARGO_TARGET_DIR": str(ROOT / "target")},
        stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
    )
    codes = [set() for _ in plants]
    for line in result.stdout.splitlines():
        message = json.loads(line).get("message", {})
        for span in message.get("spans", ()) if message.get("level") == "error" else ():
            if span["is_primary"] and span["file_name"].endswith("plant.rs"):
                codes[span["line_start"] - 1].add((message["code"] or {}).get("code"))
    return codes


def clippy():
    plants = [CLIPPY_CONTROL, *(plant for _, plant in CLIPPY_PLANTS.values())]
    control, *rejections = clippy_codes("crates/openchaos", plants)
    yield "clippy control", not control, str(control)
    for (name, (expected, _)), codes in zip(CLIPPY_PLANTS.items(), rejections):
        yield f"clippy: {name}", expected in codes, str(codes)
    [codes] = clippy_codes("crates/openchaos", [EXPECT_BAN])
    yield "rustc: #[expect] on a determinism ban", "E0453" in codes, str(codes)
    for name, codes in zip(CORE_PLANTS, clippy_codes("crates/openchaos", [*CORE_PLANTS.values()])):
        yield f"rustc: {name}", bool(codes), str(codes)


PARTS = {"arch": arch, "clippy": clippy}
failures = 0
cases = 0
for part in sys.argv[1:] or PARTS:
    for name, passed, output in PARTS[part]():
        cases += 1
        failures += not passed
        if not passed:
            print(f"FAILED    {name}\n{output}", flush=True)
if failures:
    sys.exit(f"gate-selftest: {failures} case(s) went the wrong way")
print(f"gate-selftest: {cases} cases went the right way")
