import hashlib
import os
import re
import secrets
import shlex
import shutil
import sys
import tempfile
import time
from pathlib import Path

from agent.shared import Stop, git, run, setting

HERE = Path(__file__).resolve().parent
OFFLINE = 75
PRIVATE_FILES = ("**/.env*", "**/*.pem", "**/*.key", "**/id_rsa*", "**/id_ed25519*")
NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]*")
STATE = 'if [ -f exit ]; then cat exit; elif kill -0 "$(cat pid)" 2>/dev/null; then echo running; else echo died; fi'


def place():
    remote = setting("remote")
    host, _, root = remote.partition(":")
    if not (host and root):
        raise Stop(
            "No compute server is set. Run `git config openchaos.remote HOST:/FOLDER`.",
            OFFLINE,
        )
    return host, f"{root}/agent"


def reconnect():
    helper = setting("connect")
    if helper:
        lines = run([os.path.expanduser(helper)], timeout=170, check=False).stdout.split("\n")
        result = next((line for line in reversed(lines) if line.startswith("RESULT=")), "no RESULT line")
        if result.startswith("RESULT=OK"):
            return
    else:
        result = "ssh failed and openchaos.connect is not set"
    raise Stop(
        f"The compute server is not reachable: {result}\n"
        "Jobs already started keep running. Do not run cargo on this machine instead.\n"
        "Ask the user once to log in.",
        OFFLINE,
    )


def talk(command, timeout, **options):
    for last in (False, True):
        done = run(command, timeout=timeout, check=False, **options)
        if done.returncode not in (124, 128, 255):
            return done
        if last:
            raise Stop(f"The compute server failed twice: {done.stderr.strip()}", OFFLINE)
        reconnect()


def ssh(script, timeout=60, **options):
    host, _ = place()
    login = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=15", host]
    return talk([*login, f"bash -c {shlex.quote(script)}"], timeout, **options)


def in_job(job, script, **options):
    if not NAME.fullmatch(job):
        raise Stop(f"Not a job name: {job}")
    _, root = place()
    done = ssh(f"cd {shlex.quote(f'{root}/jobs/{job}')} || exit 1; {script}", **options)
    if done.returncode:
        raise Stop(f"{job}: {done.stderr.strip()}")
    return done.stdout


def snapshot():
    top = git("rev-parse", "--show-toplevel")
    index = Path(git("rev-parse", "--path-format=absolute", "--git-path", "index"))
    with tempfile.TemporaryDirectory() as folder:
        copy = Path(folder, "index")
        if index.exists():
            shutil.copy(index, copy)
        env = {**os.environ, "GIT_INDEX_FILE": str(copy)}
        hidden = [f":(exclude,glob){pattern}" for pattern in PRIVATE_FILES]
        git("add", "--all", "--", ".", *hidden, cwd=top, env=env)
        tree = git("write-tree", cwd=top, env=env)
    head = git("rev-parse", "HEAD")
    if tree == git("rev-parse", "HEAD^{tree}"):
        return head, tree
    message = "chore(wip): Snapshot of uncommitted work"
    return git("commit-tree", tree, "-p", head, "-m", message), tree


def commit_range():
    base = git("merge-base", "origin/main", "HEAD", check=False)
    if not base:
        raise Stop("This worktree shares no history with origin/main. Run `git fetch origin`.")
    return f"{base}..{git('rev-parse', 'HEAD')}"


def start(command, limit, label):
    host, root = place()
    commit, tree = snapshot()
    commits = commit_range()
    key = hashlib.sha256(f"{tree}\n{commits}\n{command}".encode()).hexdigest()
    prepare = f"""
        set -e
        mkdir -p {root}/jobs {root}/lanes {root}/files
        [ -d {root}/repo.git ] || git init --quiet --bare {root}/repo.git
        cd {root}/jobs
        grep -lsx {key} */key | while read -r found; do
          job=${{found%/key}}
          if [ "$(cat $job/exit 2>/dev/null)" = 0 ]; then echo "passed $job"; fi
          if [ ! -f $job/exit ] && kill -0 "$(cat $job/pid)" 2>/dev/null; then echo "running $job"; fi
        done | tail -1"""
    prepared = ssh(prepare)
    if prepared.returncode:
        raise Stop(f"Could not prepare the server: {prepared.stderr.strip()}")
    if prepared.stdout.strip():
        state, job = prepared.stdout.split()
        print(f"{job}: the same command on the same files is already {state}")
        return job
    tree_name = Path(git("rev-parse", "--show-toplevel")).name
    slug = re.sub(r"[^A-Za-z0-9]+", "-", tree_name).strip("-")[:40]
    job = f"{slug}-{time.strftime('%m%d-%H%M%S')}-{secrets.token_hex(2)}"
    push = ["git", "push", "--quiet", "--no-verify", f"{host}:{root}/repo.git", f"{commit}:refs/jobs/{job}"]
    pushed = talk(push, 180)
    if pushed.returncode:
        raise Stop(f"Could not send the snapshot: {pushed.stderr.strip()}")
    arguments = shlex.join([root, job, commit, limit, commits])
    write = "\n".join(
        f"printf %s {shlex.quote(text)} >{name}"
        for name, text in {
            "key": f"{key}\n",
            "about": f"{tree_name} {tree[:12]} {label}\n",
            "command": f"{command}\n",
            "job.sh": (HERE / "job.sh").read_text(encoding="utf-8"),
        }.items()
    )
    launch = f"""
        mkdir {root}/jobs/{job} 2>/dev/null || exit 0
        cd {root}/jobs/{job}
        mkdir out
        {write}
        setsid nohup bash job.sh {arguments} >log 2>&1 </dev/null &
        echo $! >pid"""
    launched = ssh(launch)
    if launched.returncode:
        raise Stop(f"Could not start the job: {launched.stderr.strip()}")
    print(f"{job}: started. Any thread can follow it with `scripts/dev wait {job}`", flush=True)
    return job


def wait(job):
    pause = 'for _ in $(seq 40); do [ -f exit ] && break; kill -0 "$(cat pid)" 2>/dev/null || break; sleep 1; done'
    state = "running"
    while state == "running":
        state = in_job(job, f"{pause}; {STATE}", timeout=80).strip()
    return finish(job, state)


def excerpt(log, first=120, last=20):
    begin = next((i for i, line in enumerate(log) if line.startswith("FAILED")), max(0, len(log) - first))
    shown = log[begin : begin + first]
    rest = log[begin + first :]
    if len(rest) > last:
        shown.append(f"... {len(rest) - last} more lines in the full log ...")
    return shown + rest[-last:]


def finish(job, state):
    host, root = place()
    folder = Path(git("rev-parse", "--show-toplevel"), "target/jobs", job)
    folder.mkdir(parents=True, exist_ok=True)
    source = f"{host}:{root}/jobs/{job}/"
    copied = talk(["rsync", "-a", "--include=/log", "--include=/out/***", "--exclude=*", source, f"{folder}/"], 600)
    if copied.returncode:
        raise Stop(f"{job}: could not copy the results: {copied.stderr.strip()}")
    log = (folder / "log").read_text(encoding="utf-8", errors="replace").splitlines()
    passed = state == "0"
    print("\n".join(log[-20:] if passed else excerpt(log)))
    if state == "died":
        print(f"{job}: DIED without an exit code, so the server probably restarted. Start it again.")
        return 1
    print(f"{job}: {'passed' if passed else f'FAILED with exit code {state}'}. Full log: {folder}/log")
    return int(state)


def jobs(limit=10):
    _, root = place()
    script = f"""cd {root}/jobs 2>/dev/null || exit 0
        for job in $(ls -t | head -{limit}); do
          (cd $job; echo "$({STATE}) $job $(cat about)")
        done"""
    names = {"0": "passed", "running": "running", "died": "died"}
    for line in ssh(script).stdout.splitlines():
        state, _, rest = line.partition(" ")
        yield names.get(state, f"failed({state})"), rest


def show_log(job):
    print(in_job(job, "cat log"), end="")
    return 0


def stop(job):
    in_job(job, 'if [ ! -f exit ]; then pkill -TERM -s "$(cat pid)"; fi')
    print(f"{job}: stopped")
    return 0


def put(name, path):
    host, root = place()
    if not NAME.fullmatch(name):
        raise Stop(f"Use letters, digits, dots and hyphens in the name: {name}")
    target = f"{root}/files/{name}"
    if ssh(f"mkdir -p {root}/files && mkdir {target}").returncode:
        raise Stop(f"{name} already exists on the server. Pick another name.")
    copied = talk(["rsync", "-a", path, f"{host}:{target}/"], 3600)
    if copied.returncode:
        raise Stop(copied.stderr.strip())
    print(f"{name}: stored. Any thread can fetch it with `scripts/dev get {name}`")
    return 0


def get(name, path):
    host, root = place()
    if not NAME.fullmatch(name):
        raise Stop(f"Not a stored name: {name}")
    copied = talk(["rsync", "-a", f"{host}:{root}/files/{name}/", path], 3600)
    if copied.returncode:
        raise Stop(copied.stderr.strip())
    print(f"{name}: copied to {path}")
    return 0


def files():
    _, root = place()
    print(ssh(f"cd {root}/files 2>/dev/null && du -sh -- * 2>/dev/null").stdout, end="")
    return 0


def submit(command, options, label=None):
    job = start(command, options.limit, label or command.splitlines()[0][:80])
    sys.stdout.flush()
    return 0 if options.background else wait(job)


def bench(options):
    script = (HERE / "bench.sh").read_text(encoding="utf-8")
    base = git("rev-parse", options.base) if options.base else ""
    return submit(f"BENCH_BASE={base}\n{script}", options, "bench")
