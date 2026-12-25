import json
import re
import time

from agent.shared import Stop, run

FIELDS = "number,title,state,isDraft,mergeable,headRefOid,headRefName,statusCheckRollup,comments,url"
NEEDED = ("lint", "codspeed")
CODSPEED = "CodSpeed Performance Analysis"
GOOD = ("SUCCESS", "NEUTRAL", "SKIPPED")
BENCHMARK_ROW = re.compile(r"\|\s*(\S+)\s*\|\s*\[``\s*(.+?)\s*``\]\([^)]*\)\s*\|(.+)\|")
LOG_PREFIX = re.compile(r"^[^\t]*\t[^\t]*\t\S+Z ?")
COLOR = re.compile(r"(?:\x1b|\^\[)\[[0-9;]*m")


def gh(*arguments, **options):
    return run(["gh", *arguments], **options).stdout


def read(number):
    pull = json.loads(gh("pr", "view", *([number] if number else []), "--json", FIELDS))
    pull["checks"] = [
        {
            "name": check.get("name") or check.get("context"),
            "workflow": check.get("workflowName") or "",
            "result": check.get("conclusion") or check.get("state") or "",
            "link": check.get("detailsUrl") or check.get("targetUrl") or "",
        }
        for check in pull["statusCheckRollup"]
    ]
    return pull


def optional(check):
    return "(beta)" in check["name"]


def pending(pull):
    return [c["name"] for c in pull["checks"] if c["result"] in ("", "PENDING", "EXPECTED")]


def failed(pull):
    return [c for c in pull["checks"] if c["result"] and c["result"] not in (*GOOD, "PENDING", "EXPECTED")]


def missing(pull):
    seen = {c[key] for c in pull["checks"] for key in ("workflow", "name")}
    return [name for name in (*NEEDED, CODSPEED) if name not in seen]


def settle(number):
    deadline = time.monotonic() + 45 * 60
    grace = time.monotonic() + 120
    while True:
        pull = read(number)
        if pending(pull):
            grace = time.monotonic() + 120
        undecided = missing(pull) or (pull["state"], pull["mergeable"]) == ("OPEN", "UNKNOWN")
        late = undecided and time.monotonic() < grace
        if not pending(pull) and not late:
            return pull
        if time.monotonic() > deadline:
            raise Stop(f"Still waiting after 45 minutes: {', '.join(pending(pull))}")
        time.sleep(20)


def failure_log(check):
    ids = re.search(r"/runs/(\d+)/job/(\d+)", check["link"])
    if not ids:
        return check["link"]
    text = gh("run", "view", ids[1], "--job", ids[2], "--log-failed", check=False, timeout=90)
    lines = [COLOR.sub("", LOG_PREFIX.sub("", line)) for line in text.splitlines()]
    end = next((i for i, line in enumerate(lines) if "Process completed with exit code" in line), len(lines))
    return "\n".join(f"    {line}" for line in lines[max(0, end - 40) : end + 1])


def codspeed(pull):
    comments = [c["body"] for c in pull["comments"] if "CODSPEED_PERFORMANCE_REPORT" in c["body"]]
    if not comments:
        return ["CodSpeed: no report"], False
    text = comments[-1]
    title = re.search(r"^## (.+)$", text, re.MULTILINE)
    lines = [f"CodSpeed: {title[1].replace('*', '') if title else 'unreadable report'}"]
    compared = re.search(r"Comparing <code>.*?</code> \((\w+)\)", text)
    if compared and not pull["headRefOid"].startswith(compared[1]):
        lines.append(f"  This report is for {compared[1]}, not for the current head.")
    rows = BENCHMARK_ROW.findall(text)
    lines += [f"  {mark} {name}: {' '.join(rest.replace('|', '->').split())}" for mark, name, rest in rows]
    if "different hardware" in text:
        lines.append("  Base and head ran on different hardware, so the numbers alone prove nothing.")
    return lines, bool(rows)


def report(pull):
    print(f"PR #{pull['number']} {pull['title']}\n{pull['url']}")
    print(f"{pull['state']}, {pull['mergeable']}, head {pull['headRefOid'][:7]}")
    lines, moved = codspeed(pull)
    print("\n".join(lines))
    if moved:
        print("  Count it on one core before you explain it: `scripts/dev bench`")
    for check in failed(pull):
        print(f"FAILED {check['name']}{' (does not block)' if optional(check) else ''}\n{failure_log(check)}")
    problems = blockers(pull)
    print("Ready to land." if not problems else "Not ready:\n  " + "\n  ".join(problems))


def blockers(pull):
    problems = [f"{c['name']} failed" for c in failed(pull) if not optional(c)]
    problems += [f"{name} is still running" for name in pending(pull)]
    problems += [f"{name} never reported: push again, or close and reopen the PR" for name in missing(pull)]
    if pull["state"] != "OPEN":
        problems.append(f"the PR is {pull['state'].lower()}")
    elif pull["isDraft"]:
        problems.append("the PR is a draft")
    elif pull["mergeable"] == "CONFLICTING":
        problems.append("it conflicts with main: merge origin/main into the branch")
    elif pull["mergeable"] != "MERGEABLE":
        problems.append("GitHub has not decided yet whether it can merge: run this again")
    return problems


def watch(number, wait):
    pull = settle(number) if wait else read(number)
    report(pull)
    return 1 if blockers(pull) else 0


def land(number, slower):
    pull = settle(number)
    problems = blockers(pull)
    if slower:
        problems = [p for p in problems if not p.startswith("CodSpeed")]
    if problems:
        report(pull)
        return 1
    head = pull["headRefOid"]
    body = ["--body", f"Slower on purpose: {slower}"] if slower else []
    gh("pr", "merge", str(pull["number"]), "--merge", "--match-head-commit", head, *body)
    merged = json.loads(gh("pr", "view", str(pull["number"]), "--json", "mergeCommit"))["mergeCommit"]["oid"]
    print(f"In main: {merged[:7]} ({pull['title']})")
    for name in NEEDED:
        confirm_started(name, merged)
    print(f"Remove the worktree with `scripts/dev finish {pull['headRefName']}`")
    return 0


def confirm_started(workflow, commit):
    for _ in range(9):
        runs = json.loads(gh("run", "list", "--workflow", f"{workflow}.yml", "--commit", commit, "--json", "url"))
        if runs:
            print(f"  {workflow} on main: {runs[0]['url']}")
            return
        time.sleep(10)
    gh("workflow", "run", f"{workflow}.yml", "--ref", "main")
    print(f"  {workflow} did not start by itself for this merge, so it was started by hand")
