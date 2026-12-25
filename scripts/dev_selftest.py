import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
from agent import pull  # noqa: E402

GATE = 'disallowed-types = [\n  { path = "std::Bad", reason = "x" },\n]\nexcessive-nesting-threshold = 5\n'
SSH = '#!/bin/sh\n[ ! -e "$SSH_BROKEN" ] || exit 255\nwhile [ "$1" = -o ]; do shift 2; done\nshift\nexec sh -c "$*"\n'
PASS = {"name": "rust", "workflow": "lint", "result": "SUCCESS", "link": ""}
OPEN = {
    "state": "OPEN", "isDraft": False, "mergeable": "MERGEABLE", "headRefOid": "abcdef1234", "comments": [],
    "checks": [PASS, {**PASS, "name": "benchmarks", "workflow": "codspeed"}, {**PASS, "name": pull.CODSPEED, "workflow": ""}],
}
SLOWER = (
    "<!-- __CODSPEED_PERFORMANCE_REPORT_COMMENT__ -->\n## Merging this PR will **degrade performance by 13.06%**\n"
    "| \N{CROSS MARK} | [`` shrink ``](https://x?a=b) | 16.4 s | 18.8 s | -13.06% |\n"
    "Comparing <code>feat/x</code> (0000000) with <code>main</code> (1111111)"
)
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
        write(self.folder / "bin/gh", "#!/bin/sh\nexit 1\n", 0o755)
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
    code, out = repo.dev("start feat/one")
    tree = repo.folder / "trees/feat-one"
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
    code, out = repo.sh("git push origin $(git commit-tree 'HEAD^{tree}' -p HEAD -m x):main", tree)
    case("push to main is refused", code != 0 and "nobody pushes to main" in out, out)
    write(tree / "a.txt", "one")
    out = repo.dev("status")[1]
    case("status shows uncommitted work", "feat/one" in out and "1 uncommitted files" in out, out)
    code, out = repo.dev("finish feat/one")
    case("finish keeps unlanded work", code != 0 and tree.is_dir(), out)
    repo.sh("git remote set-url origin /nowhere")
    code, out = repo.dev("finish feat/one")
    case("finish needs a fresh main", code != 0 and "fetch failed" in out and tree.is_dir(), out)
    repo.sh(f"git remote set-url origin {repo.folder}/origin.git")
    repo.dev("start feat/two")
    write(repo.folder / "trees/feat-two/a.txt", "two")
    out = repo.dev("status", tree)[1]
    case("status warns about the same file", "`feat/two` also changes a.txt" in out, out)
    code, out = repo.sh("git -C trees/feat-two clean -fdq", repo.folder)
    code, out = repo.dev("finish feat/two")
    case("finish removes a landed worktree", code == 0 and not (repo.folder / "trees/feat-two").exists(), out)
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


def pulls():
    red = {**PASS, "result": "FAILURE"}
    for name, change, expected in (
        ("a green PR can land", {}, None),
        ("a red check blocks", {"checks": [*OPEN["checks"], red]}, "failed"),
        ("a red beta job does not", {"checks": [*OPEN["checks"], {**red, "name": "rust (beta)"}]}, None),
        ("a running check blocks", {"checks": [*OPEN["checks"], {**PASS, "result": ""}]}, "still running"),
        ("CI that never started blocks", {"checks": []}, "lint never reported"),
        ("a missing CodSpeed result blocks", {"checks": OPEN["checks"][:2]}, "CodSpeed Performance Analysis never reported"),
        ("a conflict blocks", {"mergeable": "CONFLICTING"}, "merge origin/main"),
    ):
        problems = pull.blockers({**OPEN, **change})
        case(name, not problems if expected is None else expected in " ".join(problems), str(problems))
    lines, moved = pull.codspeed({**OPEN, "comments": [{"body": SLOWER}]})
    text = "\n".join(lines)
    case("CodSpeed changes are listed", moved and "shrink: 16.4 s -> 18.8 s -> -13.06%" in text, text)
    case("an old CodSpeed report is named", "not for the current head" in text, text)


with tempfile.TemporaryDirectory() as directory:
    repo = Repo(directory)
    tree = worktrees(repo)
    if sys.platform == "linux":
        jobs(repo, tree)
    else:
        print("skipped  dev: jobs (needs Linux)")
    gate(repo, tree)
pulls()
if failures:
    sys.exit(f"dev-selftest: {len(failures)} case(s) failed")
print("dev-selftest: passed")
