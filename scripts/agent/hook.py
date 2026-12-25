import json
import re
import sys
from pathlib import Path

from agent import work
from agent.shared import in_shared_checkout, setting

HEAVY_CARGO = re.compile(
    r"(?:^|[;&|(\n]|\b(?:time|exec|then|do)\s)\s*(?:\w+=(?:\"[^\"]*\"|'[^']*'|\S*)\s+)*"
    r"cargo\s+(?:\+\S+\s+)?(?:b|build|t|test|c|check|clippy|bench|r|run|d|doc|miri|nextest|codspeed)\b"
)
ELSEWHERE = re.compile(r"\b(?:ssh|podman|docker)\s")


def refusal(event):
    arguments = event.get("tool_input", {})
    if event.get("tool_name") == "Bash":
        command = arguments.get("command", "")
        if setting("remote") and HEAVY_CARGO.search(command) and not ELSEWHERE.search(command):
            return "Builds and tests run on the compute server, not here. Use `scripts/dev run 'cargo ...'`, or `scripts/dev check` for the whole gate."
        return None
    path = arguments.get("file_path") or arguments.get("notebook_path")
    if path and Path(path).is_absolute() and in_shared_checkout(path):
        return "Several agents read this checkout, so nobody edits it. Run `scripts/dev start <type>/<topic>` and edit in the worktree it prints."
    return None


def main(name):
    if name == "session-start":
        return work.status(show_jobs=False)
    reason = refusal(json.load(sys.stdin))
    if reason:
        decision = {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": reason,
        }
        print(json.dumps({"hookSpecificOutput": decision}))
    return 0
