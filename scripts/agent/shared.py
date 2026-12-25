import subprocess
from pathlib import Path


class Stop(Exception):
    def __init__(self, message, code=1):
        super().__init__(message)
        self.code = code


def run(command, timeout=60, check=True, **options):
    options = {"capture_output": True, "text": True, "errors": "replace", **options}
    try:
        done = subprocess.run(command, timeout=timeout, **options)
    except subprocess.TimeoutExpired:
        done = subprocess.CompletedProcess(command, 124, "", f"no answer in {timeout} s")
    except FileNotFoundError:
        done = subprocess.CompletedProcess(command, 127, "", f"{command[0]} is not installed")
    if check and done.returncode:
        raise Stop(f"{' '.join(command[:4])} failed ({done.returncode}): {done.stderr.strip()}")
    return done


def git(*arguments, **options):
    return run(["git", *arguments], **options).stdout.strip()


def setting(name):
    return git("config", "--get", f"openchaos.{name}", check=False)


def fetch():
    return run(["git", "fetch", "--quiet", "--prune", "origin"], timeout=20, check=False).returncode == 0


def checkouts():
    found = []
    for line in git("worktree", "list", "--porcelain").splitlines():
        key, _, value = line.partition(" ")
        if key == "worktree":
            found.append({"path": Path(value), "branch": None})
        elif key == "branch":
            found[-1]["branch"] = value.removeprefix("refs/heads/")
    return found


def shared_checkout():
    first, *linked = checkouts()
    return first["path"] if linked else None


def in_shared_checkout(path):
    path = Path(path).resolve()
    owners = [c["path"].resolve() for c in checkouts()]
    owners = [owner for owner in owners if path == owner or owner in path.parents]
    shared = shared_checkout()
    return bool(shared and owners) and max(owners, key=lambda o: len(o.parts)) == shared.resolve()
