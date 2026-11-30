#!/usr/bin/env python3
"""Measure the native release window under X11 with a temporary profile."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def window_latency(process, started):
    deadline = started + 10
    while time.perf_counter() < deadline and process.poll() is None:
        check = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--pid", str(process.pid)],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False,
        )
        if check.returncode == 0:
            return round((time.perf_counter() - started) * 1000)
        time.sleep(0.01)
    raise RuntimeError("No native window appeared within ten seconds")


def memory(pid):
    memory_info = Path(f"/proc/{pid}/smaps_rollup").read_text()
    return {
        fields[0].rstrip(":") + "_KiB": int(fields[1])
        for line in memory_info.splitlines()
        if (fields := line.split()) and fields[0] in ("Rss:", "Pss:")
    }


def cpu_ticks(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return int(fields[11]) + int(fields[12])


def measure(binary, idle_seconds):
    samples = []
    with tempfile.TemporaryDirectory(prefix="mnemosyne-benchmark-") as profile:
        environment = os.environ.copy()
        for key in ("ZOTERO_API_KEY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "MNEMOSYNE_HTTP_TOKEN"):
            environment.pop(key, None)
        environment["XDG_CONFIG_HOME"] = profile
        for iteration in range(4):
            started = time.perf_counter()
            process = subprocess.Popen([binary, "--display-backend", "x11"], env=environment, stdin=subprocess.DEVNULL)
            try:
                samples.append(window_latency(process, started))
                if iteration == 0:
                    time.sleep(0.5)
                    idle_memory = memory(process.pid)
                    start, previous = time.perf_counter(), cpu_ticks(process.pid)
                    time.sleep(idle_seconds)
                    used = (cpu_ticks(process.pid) - previous) / os.sysconf("SC_CLK_TCK")
                    idle_cpu = round(100 * used / (time.perf_counter() - start), 3)
            finally:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=3)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait()
    return {"first_map_ms": samples[0], "warm_map_ms": samples[1:],
            "gui_memory": idle_memory, "idle_percent_of_one_cpu": idle_cpu}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="path to the optimized MNEMOSYNE binary")
    parser.add_argument("--idle-seconds", type=int, default=10)
    args = parser.parse_args()
    if not os.environ.get("DISPLAY") or not shutil.which("xdotool"):
        parser.error("An X11 DISPLAY and xdotool are required")
    if args.idle_seconds < 1:
        parser.error("--idle-seconds must be positive")
    print(json.dumps(measure(args.binary.resolve(strict=True), args.idle_seconds), indent=2))
