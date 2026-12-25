import os
import re
import subprocess
import sys

BANNED_PATH = re.compile(r'\{ path = "([^"]+)"')
STRICT_LINT = re.compile(r'^(\w+) = (?:"(?:deny|forbid)"|\{ level = "(?:deny|forbid)")', re.MULTILINE)
LIMITS = {
    "clippy.toml": re.compile(r"^(excessive-nesting-threshold) = (\d+)", re.MULTILINE),
    "scripts/lint_arch.py": re.compile(r"^(MAX_LINES) = (\d+)", re.MULTILINE),
}


def git(*arguments):
    return subprocess.run(["git", *arguments], check=True, stdout=subprocess.PIPE, text=True).stdout


def now(path):
    with open(path, encoding="utf-8") as file:
        return file.read()


commits = os.environ.get("COMMIT_RANGE") or "origin/main..HEAD"
base = git("merge-base", *commits.split("..")).strip()
loosened = []
for path, rule in (("clippy.toml", BANNED_PATH), ("Cargo.toml", STRICT_LINT)):
    before, after = (set(rule.findall(text)) for text in (git("show", f"{base}:{path}"), now(path)))
    loosened += [f"{path}: `{name}` is no longer rejected" for name in sorted(before - after)]
for path, rule in LIMITS.items():
    before, after = (dict(rule.findall(text)) for text in (git("show", f"{base}:{path}"), now(path)))
    loosened += [
        f"{path}: `{name}` went from {value} to {after.get(name, 'nothing')}"
        for name, value in before.items()
        if int(after.get(name, sys.maxsize)) > int(value)
    ]
reason = git("log", "--format=%(trailers:key=Gate-Loosened,valueonly)", commits).strip()
if loosened:
    print("\n".join(loosened))
    if not reason:
        sys.exit(
            "gate-diff: this branch makes the gate weaker. Fix the code instead. If the rule is wrong, "
            "add the trailer `Gate-Loosened: <reason>` to the commit and tell the user before you land it."
        )
    print(f"gate-diff: allowed because: {reason}")
