#!/usr/bin/env python3
"""Compare the desktop's stock and full-redraw Wayland builds on Linux.

Run from a Hyprland terminal with the desktop closed. No backend or keyring
operations are needed. CPU is process CPU time as a percentage of one core.
This does not measure FPS or cold startup.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
CLOCK = os.sysconf("SC_CLK_TCK")


def sample(pid):
    proc = Path("/proc") / str(pid)
    # comm can contain spaces or parentheses; fields after its final ')' are
    # indexed from field 3 (state). utime and stime are fields 14 and 15.
    fields = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    cpu = (int(fields[11]) + int(fields[12])) / CLOCK
    memory = {}
    for line in (proc / "smaps_rollup").read_text().splitlines():
        key, _, value = line.partition(":")
        if key in ("Rss", "Pss"):
            memory[key.lower() + "_kib"] = int(value.split()[0])
    return time.monotonic(), cpu, memory


def hypr(command):
    return json.loads(subprocess.check_output(
        ["hyprctl", "-j", command], text=True, timeout=5
    ))


def window(pid):
    clients = [c for c in hypr("clients") if c.get("pid") == pid and c.get("mapped")]
    if len(clients) != 1:
        raise RuntimeError(f"Expected one mapped window for desktop PID {pid}")
    c = clients[0]
    monitor = next(m for m in hypr("monitors") if m["id"] == c["monitor"])
    return {
        "logical_size": c["size"],
        "floating": c["floating"],
        "xwayland": c["xwayland"],
        "monitor": monitor["name"],
        "scale": monitor["scale"],
    }


def phase(process, duration, name):
    start, cpu_start, memory_start = sample(process.pid)
    geometry_start = window(process.pid)
    if geometry_start["xwayland"]:
        raise RuntimeError("Expected native Wayland, got XWayland")
    time.sleep(duration)
    end, cpu_end, memory_end = sample(process.pid)
    geometry_end = window(process.pid)
    if geometry_start != geometry_end:
        raise RuntimeError("Window geometry or output changed during sampling")
    result = {
        "phase": name,
        "duration_seconds": round(end - start, 2),
        "cpu_percent_one_core": round(100 * (cpu_end - cpu_start) / (end - start), 2),
        "memory_start": memory_start,
        "memory_end": memory_end,
        "window": geometry_end,
    }
    print(json.dumps(result, indent=2), flush=True)
    return result


def compare_one(label, binary, seconds):
    print(f"\n--- {label} ---", flush=True)
    with tempfile.TemporaryDirectory(prefix="mnemosyne-perf-") as directory:
        env = os.environ.copy()
        for key in ("ZOTERO_API_KEY", "ZOTERO_USER_ID", "ZOTERO_GROUP_IDS"):
            env.pop(key, None)
        env["XDG_CONFIG_HOME"] = directory
        process = subprocess.Popen(
            [str(binary), "--display-backend", "wayland"], cwd=ROOT, env=env
        )
        try:
            input("Select Aqua Graphite and Overview. Keep backend stopped. "
                  "Keep the same window size and mode for both builds. "
                  "Return to terminal and press Enter to begin idle sampling: ")
            print(f"Idle for {seconds} seconds. Do not interact with the app.", flush=True)
            idle = phase(process, seconds, "idle")
            input("Press Enter, then repeatedly hover sidebar/toolbar and "
                  "switch themes for the next sample. Do not resize: ")
            print(f"Interaction sample starts now ({seconds} seconds).", flush=True)
            interaction = phase(process, seconds, "interaction")
            if idle["window"] != interaction["window"]:
                raise RuntimeError("Window geometry changed between samples")
            answer = input("Did you observe graphical artifacts? [yes/no/uncertain]: ").strip().lower()
            if answer not in ("yes", "no", "uncertain"):
                answer = "uncertain"
            return {"build": label, "idle": idle, "interaction": interaction,
                    "artifacts_observed": answer}
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=20)
    parser.add_argument("--output", type=Path, default=ROOT / "target" / "renderer-comparison.json")
    args = parser.parse_args()
    if args.seconds < 5:
        parser.error("--seconds must be at least 5")
    binaries = [
        ("stock", ROOT / "target/stock/release/mnemosyne-desktop"),
        ("full-redraw", ROOT / "target/full-redraw/release/mnemosyne-desktop"),
    ]
    for _, binary in binaries:
        if not binary.is_file() or not os.access(binary, os.X_OK):
            parser.error(f"Missing executable: {binary}")
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    version = hypr("version")
    results = [compare_one(label, binary, args.seconds) for label, binary in binaries]
    matched = results[0]["idle"]["window"] == results[1]["idle"]["window"]
    output = {"checkout_revision": revision, "compositor_version": version.get("version"),
              "matched_geometry": matched, "results": results,
              "limitations": "Manual interaction; no frame-time, FPS or binary revision attestation."}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(output, indent=2) + "\n")
    print(f"Saved {args.output}")
    if not matched:
        print("WARNING: geometry differs between builds; repeat before comparing CPU.")


if __name__ == "__main__":
    main()
