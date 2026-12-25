import json
from pathlib import Path

from agent import remote
from agent.shared import Stop, checkouts, fetch, git, run, setting, shared_checkout


def unlanded():
    trees = [{"name": c["branch"] or c["path"].name, "ref": git("rev-parse", "HEAD", cwd=c["path"]), "path": c["path"]} for c in checkouts() if c["path"].is_dir()]
    taken = {tree["name"] for tree in trees}
    local = git("for-each-ref", "--format=%(refname:short)", "refs/heads").splitlines()
    pushed = git("for-each-ref", "--format=%(refname:lstrip=2)", "refs/remotes/origin").splitlines()
    branches = [{"name": name, "ref": name, "path": None} for name in local if name not in taken]
    taken.update(local)
    branches += [
        {"name": ref.removeprefix("origin/"), "ref": ref, "path": None}
        for ref in pushed
        if ref.removeprefix("origin/") not in taken
    ]
    for item in trees + branches:
        name, ref, path = item["name"], item["ref"], item["path"]
        if name in ("HEAD", "origin"):
            continue
        commits = git("cherry", "origin/main", ref).count("+")
        dirty = git("status", "--porcelain", cwd=path).splitlines() if path else []
        if not (commits or dirty):
            continue
        changed = git("diff", "--name-only", f"origin/main...{ref}", check=False).splitlines()
        yield {
            **item,
            "commits": commits,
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


def status(show_jobs=True):
    if not fetch():
        print("WARNING: git fetch failed, so this may be out of date.")
    warning = update_shared()
    if warning:
        print(f"WARNING: {warning}")
    main = git("rev-parse", "origin/main")
    print(f"main {main[:7]}, CI: {ci_of(main)}")
    here = Path(git("rev-parse", "--show-toplevel"))
    work = list(unlanded())
    print("Work that is not in main. Read it before you start the same thing:" if work else "Everything is in main.")
    for item in work:
        dirty = f", {item['dirty']} uncommitted files" if item["dirty"] else ""
        place = f" in {item['path']}" if item["path"] else ""
        print(f"  {item['name']}: {item['commits']} commits{dirty}, {item['age']}{place}")
    mine = next((item["files"] for item in work if item["path"] == here), set())
    for item in work:
        both = sorted(mine & item["files"]) if item["path"] not in (None, here) else []
        if both:
            print(f"WARNING: `{item['name']}` also changes {', '.join(both[:6])}")
    if show_jobs and setting("remote"):
        print("Recent jobs:")
        for state, job in remote.jobs():
            print(f"  {state} {job}")
    return 0


def start(name):
    if not fetch():
        raise Stop("git fetch failed, so the new worktree would start from old code.")
    folder = setting("worktrees") or f"{checkouts()[0]['path']}-worktrees"
    path = Path(folder).expanduser() / name.replace("/", "-")
    git("worktree", "add", "--quiet", "--detach", str(path), "origin/main")
    status(show_jobs=False)
    print(f"\nWork in {path}")
    return 0


def finish(name):
    if not fetch():
        raise Stop("git fetch failed, so nothing can show that the work landed.")
    tree = next((c for c in checkouts()[1:] if name in (c["branch"], c["path"].name)), None)
    if not tree:
        raise Stop(f"There is no worktree called {name}.")
    left = next((item for item in unlanded() if item["path"] == tree["path"]), None)
    if left:
        raise Stop(f"{name} still has {left['commits']} commits and {left['dirty']} files that are not in main.")
    git("worktree", "remove", str(tree["path"]), cwd=checkouts()[0]["path"])
    print(f"{name}: landed, worktree removed")
    return 0
