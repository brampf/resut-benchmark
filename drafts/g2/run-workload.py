"""Run process-cold G2 smoke or comparison trials with external macOS RSS."""

import argparse
from datetime import datetime, timezone
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import time

from PIL import Image


ROOT = Path(__file__).resolve().parents[2]
PROMPT = "A blue ceramic mug on a wooden table in morning light."
BASE_MODELS = {"klein": "flux2-klein-4b", "z-image": "z-image-turbo"}
ENTRY_POINTS = {"klein": "mflux-generate-flux2", "z-image": "mflux-generate-z-image-turbo"}
SHA = {
    "klein": "e7b7dc27f91deacad38e78976d1f2b499d76a294",
    "z-image": "f332072aa78be7aecdf3ee76d5c247082da564a6",
}
# Exploratory limits for this spike only. G3 owns frozen tolerances.
MIN_FREE_PERCENT = 15
MAX_SWAP_GROWTH_MIB = 512
OTHER_WORK = re.compile(
    r"siliconed|drawthings|mflux|diffusers|ollama|lm studio|llama|mlx|"
    r"/resut-engine/|rustc|build/(?:acquisition|oracle)/bin/python",
    re.IGNORECASE,
)


def utcnow():
    return datetime.now(timezone.utc).isoformat()


def capture(*command):
    return subprocess.check_output(command, text=True, timeout=15).strip()


def host_state():
    pressure = capture("/usr/bin/memory_pressure", "-Q")
    swap = capture("/usr/sbin/sysctl", "vm.swapusage")
    therm = capture("/usr/bin/pmset", "-g", "therm")
    processes = capture("/bin/ps", "-axo", "pid=,ppid=,%cpu=,comm=")
    ancestors = {os.getpid(), os.getppid()}
    competitors = [
        line for line in processes.splitlines()
        if int(line.split(maxsplit=1)[0]) not in ancestors and OTHER_WORK.search(line)
    ]
    return {
        "at": utcnow(),
        "memory_pressure": pressure,
        "free_percent": int(re.search(r"free percentage: (\d+)%", pressure)[1]),
        "swap": swap,
        "swap_used_mib": float(re.search(r"used = ([\d.]+)M", swap)[1]),
        "thermal": therm,
        "possible_competitors": competitors,
    }


def check_host(state, baseline):
    if state["possible_competitors"]:
        raise RuntimeError("Potential competing work is present. See the saved host state.")
    if state["free_percent"] < MIN_FREE_PERCENT:
        raise RuntimeError("Memory free percentage is below the G2 floor.")
    if state["swap_used_mib"] - baseline["swap_used_mib"] > MAX_SWAP_GROWTH_MIB:
        raise RuntimeError("Swap grew beyond the G2 recovery limit.")
    if "CPU_Speed_Limit" in state["thermal"] or "CPU_Scheduler_Limit" in state["thermal"]:
        raise RuntimeError("pmset reports active thermal or performance limits.")


def trial_command(provider, model, snapshot, output, size, steps):
    if provider == "diffusers":
        return [
            sys.executable, str(ROOT / "drafts/g2/reference-image.py"),
            model, str(snapshot), PROMPT, str(output), "--size", str(size),
            "--steps", str(steps), "--seed", "42",
        ]
    return [
        str(ROOT / "build/venvs/mflux/bin" / ENTRY_POINTS[model]),
        "--model", str(snapshot), "--base-model", BASE_MODELS[model],
        "--prompt", PROMPT, "--width", str(size), "--height", str(size),
        "--steps", str(steps), "--seed", "42", "--metadata", "--output", str(output),
    ]


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")


def run_trial(folder, provider, model, snapshot, size, steps, phase, env):
    folder.mkdir()
    output = folder / "image.png"
    command = trial_command(provider, model, snapshot, output, size, steps)
    result = {
        "provider": provider, "model": model, "phase": phase,
        "size": size, "steps": steps, "seed": 42, "prompt": PROMPT,
        "snapshot_revision": snapshot.name, "command": command, "started": utcnow(),
        "status": "failed",
    }
    try:
        try:
            with (folder / "stdout.txt").open("w") as out, (folder / "stderr.txt").open("w") as err:
                start = time.monotonic_ns()
                with subprocess.Popen(
                    ["/usr/bin/time", "-lp", *command], cwd=ROOT, env=env,
                    stdout=out, stderr=err, start_new_session=True,
                ) as process:
                    try:
                        result["exit_code"] = process.wait(timeout=600)
                    except BaseException:
                        try:
                            os.killpg(process.pid, signal.SIGKILL)
                        except ProcessLookupError:
                            pass
                        process.wait()
                        raise
                result["wall_seconds"] = (time.monotonic_ns() - start) / 1e9
        finally:
            result["ended"] = utcnow()
        metrics = (folder / "stderr.txt").read_text(errors="replace")
        rss = re.search(r"^\s*(\d+)\s+maximum resident set size\s*$", metrics, re.MULTILINE)
        result["maximum_rss_bytes"] = int(rss[1]) if rss else None
        footprint = re.search(r"^\s*(\d+)\s+peak memory footprint\s*$", metrics, re.MULTILINE)
        result["peak_footprint_bytes"] = int(footprint[1]) if footprint else None
        if result["exit_code"] != 0:
            raise RuntimeError(f"Provider exited {result['exit_code']}. See stderr.txt.")
        with Image.open(output) as image:
            if image.format != "PNG" or image.size != (size, size):
                raise ValueError(f"Unexpected image format and size: {image.format}, {image.size}")
            image.load()
        with output.open("rb") as stream:
            result["image_sha256"] = hashlib.file_digest(stream, "sha256").hexdigest()
        if not result["maximum_rss_bytes"]:
            raise RuntimeError("The external collector did not report maximum resident set size.")
        result["status"] = "passed"
    except BaseException as error:
        result["error"] = str(error)
        raise
    finally:
        write_json(folder / "trial.json", result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", choices=SHA)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("evidence", type=Path)
    parser.add_argument("providers", nargs="+", choices=("mflux", "diffusers"))
    parser.add_argument("--compare", action="store_true")
    args = parser.parse_args()
    if args.compare and (args.model != "klein" or len(set(args.providers)) != 2 or len(args.providers) != 2):
        parser.error("comparison requires Klein and exactly two distinct providers")
    snapshot = args.snapshot.absolute()
    if snapshot.name != SHA[args.model] or not (snapshot / "model_index.json").is_file():
        parser.error("expected a local snapshot at the applicable pinned revision")
    evidence = args.evidence.resolve()
    if not evidence.is_relative_to(ROOT / "artifacts/g2"):
        parser.error("evidence must be within artifacts/g2")

    env = os.environ.copy()
    runtime = ROOT / "build/g2/runtime"
    for setting, directory in {
        "HOME": "home", "CFFIXED_USER_HOME": "home", "TMPDIR": "tmp",
        "XDG_CACHE_HOME": "xdg", "MFLUX_CACHE_DIR": "mflux",
        "MPLCONFIGDIR": "matplotlib", "TORCH_HOME": "torch",
    }.items():
        target = runtime / directory
        target.mkdir(parents=True, exist_ok=True)
        env[setting] = str(target)
    env.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1", HF_HUB_DISABLE_TELEMETRY="1",
               HF_HUB_DISABLE_IMPLICIT_TOKEN="1",
               PYTHONDONTWRITEBYTECODE="1", PYTORCH_ENABLE_MPS_FALLBACK="0")

    with (ROOT / "build/g2/workload.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        evidence.mkdir()
        baseline = host_state()
        write_json(evidence / "baseline.json", baseline)
        for provider in args.providers:
            phases = ["warmup", *(f"trial-{n}" for n in range(1, 6))] if args.compare else ["smoke"]
            for phase in phases:
                folder = evidence / f"{provider}-{phase}"
                state = host_state()
                write_json(evidence / f"{folder.name}-before.json", state)
                check_host(state, baseline)
                try:
                    run_trial(folder, provider, args.model, snapshot, 512,
                              4 if args.model == "klein" else (9 if provider == "diffusers" else 8),
                              phase, env)
                finally:
                    state = host_state()
                    write_json(evidence / f"{folder.name}-after.json", state)
                check_host(state, baseline)


if __name__ == "__main__":
    main()
