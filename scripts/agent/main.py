import json
import re
import time

from agent import remote, work
from agent.shared import Stop, fetch, git, run, setting

WORKFLOWS = ("lint", "codspeed")
CODSPEED = "CodSpeed Performance Analysis"
NEEDED = ("repo hygiene", "rust (stable)", "rust (1.100)", "benchmarks (simulation)", CODSPEED)
GOOD = ("success", "neutral", "skipped")
BENCHMARK_ROW = re.compile(r"\|\s*(\S+)\s*\|\s*\[``\s*(.+?)\s*``\]\([^)]*\)\s*\|(.+)\|")
LOG_PREFIX = re.compile(r"^[^\t]*\t[^\t]*\t\S+Z ?")
COLOR = re.compile(r"(?:\x1b|\^\[)\[[0-9;]*m")


def gh(*arguments, **options):
    return run(["gh", *arguments], **options).stdout


def checks_of(commit):
    answer = json.loads(gh("api", f"repos/{{owner}}/{{repo}}/commits/{commit}/check-runs?per_page=100"))
    newest = {}
    for check in sorted(answer["check_runs"], key=lambda c: c["id"]):
        newest[check["name"]] = check
    return list(newest.values())


def optional(check):
    return "(beta)" in check["name"]


def pending(checks):
    return [c["name"] for c in checks if c["status"] != "completed"]


def failed(checks):
    return [c for c in checks if c["status"] == "completed" and c["conclusion"] not in GOOD]


def missing(checks):
    return [name for name in NEEDED if name not in {c["name"] for c in checks}]


def problems(checks):
    found = [f"{c['name']} failed" for c in failed(checks) if not optional(c)]
    found += [f"{name} is still running" for name in pending(checks)]
    return found + [f"{name} has not reported" for name in missing(checks)]


def settle(commit):
    deadline = time.monotonic() + 45 * 60
    grace = time.monotonic() + 180
    while True:
        checks = checks_of(commit)
        if pending(checks):
            grace = time.monotonic() + 180
        elif not missing(checks) or time.monotonic() > grace:
            return checks
        if time.monotonic() > deadline:
            raise Stop(f"Still waiting after 45 minutes: {', '.join(pending(checks))}")
        time.sleep(20)


def failure_log(check):
    ids = re.search(r"/runs/(\d+)/job/(\d+)", check["details_url"] or "")
    if not ids:
        return check["details_url"]
    text = gh("run", "view", ids[1], "--job", ids[2], "--log-failed", check=False, timeout=90)
    lines = [COLOR.sub("", LOG_PREFIX.sub("", line)) for line in text.splitlines()]
    end = next((i for i, line in enumerate(lines) if "Process completed with exit code" in line), len(lines))
    return "\n".join(f"    {line}" for line in lines[max(0, end - 60) : end + 1])


def codspeed(checks):
    text = next((c["output"]["summary"] or "" for c in checks if c["name"] == CODSPEED), "")
    rows = BENCHMARK_ROW.findall(text)
    lines = [f"CodSpeed {mark} {name}: {' '.join(rest.replace('|', '->').split())}" for mark, name, rest in rows]
    if rows and "different hardware" in text:
        lines.append("Base and head ran on different hardware, so these numbers alone prove nothing.")
    if rows:
        lines.append("Count it on one core before you explain it: `scripts/dev bench --base COMMIT`")
    return lines


def ci(commit, wait):
    fetch()
    commit = git("rev-parse", commit or "origin/main")
    checks = settle(commit) if wait else checks_of(commit)
    print(git("log", "-1", "--format=%h %s", commit))
    for check in failed(checks):
        print(f"FAILED {check['name']}{' (beta, does not count)' if optional(check) else ''}\n{failure_log(check)}")
    print("\n".join(codspeed(checks) or ["CodSpeed: no change reported"]))
    left = problems(checks)
    print("CI: green" if not left else "CI: not green\n  " + "\n  ".join(left))
    return 1 if left else 0


def rebase():
    if not fetch():
        raise Stop("git fetch failed, so nothing was pushed.")
    if git("merge-base", "HEAD", "origin/main") == git("rev-parse", "origin/main"):
        return
    print("main moved, so your commits are rebased onto it", flush=True)
    if run(["git", "rebase", "--quiet", "origin/main"], check=False).returncode:
        files = git("diff", "--name-only", "--diff-filter=U")
        git("rebase", "--abort")
        raise Stop(f"Conflict with main in: {files}\nRun `git rebase origin/main`, resolve it, then land again.")


def check(options):
    if setting("remote"):
        return remote.submit("sh scripts/check.sh all", options, "check")
    return run(["sh", "scripts/check.sh"], timeout=3600, check=False, capture_output=False).returncode


def land(options):
    if git("status", "--porcelain"):
        raise Stop("Commit or remove your uncommitted files first.")
    for _ in range(4):
        rebase()
        commit = git("rev-parse", "HEAD")
        if commit == git("rev-parse", "origin/main"):
            raise Stop("There is nothing to land: this is already main.")
        if options.unchecked:
            print(f"The gate did not run: {options.unchecked}")
        elif check(options):
            print("Nothing was pushed.")
            return 1
        push = ["git", "-c", f"openchaos.landing={commit}", "push", "--quiet", "origin", f"{commit}:refs/heads/main"]
        pushed = run(push, timeout=120, check=False)
        if not pushed.returncode:
            return confirm(commit)
        if "fetch first" not in pushed.stderr and "non-fast-forward" not in pushed.stderr:
            raise Stop(f"The push failed: {pushed.stderr.strip()}")
    raise Stop("main moved during four attempts. Nothing was pushed. Try again.")


def confirm(commit):
    print(f"In main: {git('log', '-1', '--format=%h %s', commit)}", flush=True)
    warning = work.update_shared()
    if warning:
        print(f"WARNING: {warning}")
    for name in WORKFLOWS:
        confirm_started(name, commit)
    print("See how CI ends with `scripts/dev ci --wait`. If it fails, fix main before anything else.")
    return 0


def confirm_started(workflow, commit):
    for _ in range(9):
        runs = json.loads(gh("run", "list", "--workflow", f"{workflow}.yml", "--commit", commit, "--json", "url"))
        if runs:
            print(f"  {workflow}: {runs[0]['url']}")
            return
        time.sleep(10)
    gh("workflow", "run", f"{workflow}.yml", "--ref", "main")
    print(f"  {workflow} did not start by itself, so it was started by hand")
