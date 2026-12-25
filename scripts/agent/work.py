import json
from pathlib import Path

from agent import remote
from agent.shared import Stop, checkouts, fetch, git, run, setting, shared_checkout


def unlanded():
    places = {c["branch"]: c["path"] for c in checkouts() if c["branch"]}
    local = git("for-each-ref", "--format=%(refname:short)", "refs/heads").splitlines()
    pushed = git("for-each-ref", "--format=%(refname:lstrip=2)", "refs/remotes/origin").splitlines()
    names = [(b, b) for b in local]
    names += [(b, b.removeprefix("origin/")) for b in pushed if b.removeprefix("origin/") not in local]
    for ref, branch in names:
        if branch in ("main", "HEAD", "origin"):
            continue
        commits = git("cherry", "origin/main", ref).count("+")
        path = places.get(branch)
        dirty = git("status", "--porcelain", cwd=path).splitlines() if path else []
        if not (commits or dirty):
            continue
        changed = git("diff", "--name-only", f"origin/main...{ref}", check=False).splitlines()
        yield {
            "branch": branch,
            "commits": commits,
            "path": path,
            "dirty": len(dirty),
            "age": git("log", "-1", "--format=%cr", ref),
            "files": {*changed, *(line[3:] for line in dirty)},
        }


def update_shared():
    shared = shared_checkout()
    if not shared:
        return None
    branch = git("branch", "--show-current", cwd=shared)
    behind = git("rev-list", "--count", "HEAD..origin/main", cwd=shared)
    if behind == "0":
        return None
    if branch == "main" and not git("status", "--porcelain", cwd=shared):
        if not run(["git", "merge", "--ff-only", "--quiet", "origin/main"], cwd=shared, check=False).returncode:
            return None
    return f"The shared checkout {shared} is {behind} commits behind origin/main (on `{branch}`). Do not read rules or code there."


def ci_of(commit):
    answer = run(
        ["gh", "run", "list", "--commit", commit, "--json", "workflowName,status,conclusion"],
        timeout=15,
        check=False,
    )
    if answer.returncode:
        return "unknown (gh failed)"
    runs = [r for r in json.loads(answer.stdout) if r["workflowName"] in ("lint", "codspeed")]
    if not runs:
        return "NONE STARTED. Run `gh workflow run lint.yml --ref main`"
    return ", ".join(f"{r['workflowName']} {r['conclusion'] or r['status']}" for r in runs)


def pull_requests():
    answer = run(["gh", "pr", "list", "--json", "number,headRefName"], timeout=15, check=False)
    return {p["headRefName"]: p["number"] for p in json.loads(answer.stdout)} if not answer.returncode else {}


def status(show_jobs=True):
    if not fetch():
        print("WARNING: git fetch failed, so this may be out of date.")
    warning = update_shared()
    if warning:
        print(f"WARNING: {warning}")
    main = git("rev-parse", "origin/main")
    print(f"main {main[:7]}, CI: {ci_of(main)}")
    here = git("branch", "--show-current")
    work, open_pulls = list(unlanded()), pull_requests()
    print("Work that is not in main. Read it before you start the same thing:" if work else "Everything is in main.")
    for item in work:
        pull = f", PR #{open_pulls[item['branch']]}" if item["branch"] in open_pulls else ", no PR"
        dirty = f", {item['dirty']} uncommitted files" if item["dirty"] else ""
        place = f" in {item['path']}" if item["path"] else ""
        print(f"  {item['branch']}: {item['commits']} commits{dirty}{pull}, {item['age']}{place}")
    mine = next((item["files"] for item in work if item["branch"] == here), set())
    for item in work:
        both = sorted(mine & item["files"]) if item["path"] and item["branch"] != here else []
        if both:
            print(f"WARNING: `{item['branch']}` also changes {', '.join(both[:6])}")
    if show_jobs and setting("remote"):
        print("Recent jobs:")
        for state, job in remote.jobs():
            print(f"  {state} {job}")
    return 0


def start(branch):
    if not fetch():
        raise Stop("git fetch failed, so the new worktree would start from old code.")
    first = checkouts()[0]["path"]
    folder = setting("worktrees") or f"{first}-worktrees"
    path = Path(folder).expanduser() / branch.replace("/", "-")
    git("worktree", "add", "--quiet", "--no-track", "-b", branch, str(path), "origin/main")
    status(show_jobs=False)
    print(f"\nWork in {path}")
    return 0


def finish(branch):
    if not fetch():
        raise Stop("git fetch failed, so nothing can show that the branch landed.")
    path = next((c["path"] for c in checkouts()[1:] if c["branch"] == branch), None)
    if not path:
        raise Stop(f"No worktree has the branch {branch}.")
    left = next((item for item in unlanded() if item["branch"] == branch), None)
    if left:
        raise Stop(f"{branch} still has {left['commits']} commits and {left['dirty']} files that are not in main.")
    shared = checkouts()[0]["path"]
    git("worktree", "remove", str(path), cwd=shared)
    git("branch", "--delete", "--force", branch, cwd=shared)
    print(f"{branch}: landed, worktree removed")
    return 0
