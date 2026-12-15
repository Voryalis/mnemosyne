"""Compare the released Linux binary and the PR artifact on one isolated host."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import platform
import statistics
import sys
import tempfile
import time

from performance import BINARY, command, digest, elapsed, observe, sample, wait_window
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from x11_fixture import display, isolated_environment, process, until, visible_window


@contextmanager
def sway_display(root, env):
    config = root / "sway.conf"
    config.write_text("xwayland disable\ndefault_border none\noutput * mode 1060x702\n")
    session = dict(env, WLR_BACKENDS="headless", WLR_RENDERER="pixman",
                   WLR_LIBINPUT_NO_DEVICES="1", WLR_HEADLESS_OUTPUTS="1")
    with process(["sway", "-c", config], env=session) as compositor:
        def sockets():
            if compositor.poll() is not None:
                raise RuntimeError("The test compositor exited")
            wayland = [f for f in root.glob("wayland-*") if f.is_socket()]
            ipc = [f for f in root.glob("sway-ipc*.sock") if f.is_socket()]
            if wayland and ipc:
                return dict(session, WAYLAND_DISPLAY=wayland[0].name, SWAYSOCK=str(ipc[0]))
        ready = until(sockets, "Sway display and IPC")
        time.sleep(0.6)
        print(command(ready, "swaymsg", "-t", "get_version", "-r"), flush=True)
        yield ready


def launch(binary, mode, env, root, timed):
    with tempfile.TemporaryDirectory(dir=root) as profile:
        env = dict(env, XDG_CONFIG_HOME=profile, XDG_CACHE_HOME=profile + "/cache")
        args = [binary, "--display-backend", "x11" if mode == "x11" else "wayland"]
        start = time.monotonic()
        with process(args, env=env, cwd=profile) as app:
            if timed:
                return observe(app, start, mode, env)
            ms, _ = wait_window(app, start, mode, env)
            return ms


def java_child(pid):
    for path in Path(f"/proc/{pid}/task").glob("*/children"):
        try:
            for child in path.read_text().split():
                if Path(f"/proc/{child}/comm").read_text().strip() == "java":
                    return int(child)
        except FileNotFoundError:
            continue
    return None


def session_metrics(bundle, env, root):
    with tempfile.TemporaryDirectory(dir=root) as profile:
        env = dict(env, XDG_CONFIG_HOME=profile, ZOTERO_GROUP_IDS="42",
                   ZOTERO_API_KEY="SyntheticReadOnlyBenchmark", MNEMOSYNE_PROXY="http://127.0.0.1:1",
                   MNEMOSYNE_BACKEND_JAR=str(bundle / "target/mnemosyne.jar"))
        with process([bundle / BINARY, "--display-backend", "x11"], env=env, cwd=profile) as app:
            window = visible_window(app.pid, env)
            command(env, "xdotool", "windowfocus", window)
            time.sleep(0.5)
            command(env, "xdotool", "key", "--clearmodifiers", "alt+b")
            child = until(lambda: java_child(app.pid), "the local Java session")
            time.sleep(4)
            before = sample(app.pid), sample(child)
            time.sleep(10)
            gui, backend = elapsed(before[0], sample(app.pid)), elapsed(before[1], sample(child))
            command(env, "xdotool", "key", "--clearmodifiers", "alt+b")
            until(lambda: not Path(f"/proc/{child}").exists(), "the Java session to stop")
            return dict(gui=gui, java=backend, total_pss_kib=gui["pss_kib"] + backend["pss_kib"])


def compare(args):
    with tempfile.TemporaryDirectory(prefix="mnemosyne-perf-") as directory:
        root = Path(directory)
        env = dict(isolated_environment(root), XDG_RUNTIME_DIR=directory, WINIT_X11_SCALE_FACTOR="1")
        server = display(env, width=1440, height=960) if args.mode == "x11" else sway_display(root, env)
        with server as live:
            builds = {"v0.1.1": args.baseline.resolve(), "pr11": args.preview.resolve()}
            records = {}
            # Swap which binary runs first between the two native sessions.
            order = list(builds) if args.mode == "x11" else list(reversed(builds))
            for key in order:
                record = launch(builds[key] / BINARY, args.mode, live, root, True)
                record["repeats_ms"] = []
                record["sha256"] = digest(builds[key] / BINARY)
                records[key] = record
                print("IDLE", key, json.dumps(record), flush=True)
            if records["v0.1.1"]["size"] != records["pr11"]["size"]:
                raise RuntimeError("Unmatched window geometry")
            for repeat in range(5):
                for key in (order if repeat % 2 else order[::-1]):
                    ms = launch(builds[key] / BINARY, args.mode, live, root, False)
                    records[key]["repeats_ms"].append(ms)
            for key, record in records.items():
                record["median_ms"] = statistics.median(record["repeats_ms"])
                idle = record["idle"]
                record["idle_pass"] = idle["rss_kib"] * 1024 <= 80000000 and idle["cpu_pct"] <= 1
            cpu = next(l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines()
                       if l.startswith("model name"))
            data = dict(display=args.mode, cpu=cpu, kernel=platform.release(), records=records)
            print("PAIR", json.dumps(data), flush=True)
            if args.mode == "x11":
                data["owned_session"] = session_metrics(builds["pr11"], live, root)
                print("SESSION", json.dumps(data["owned_session"]), flush=True)
            Path(f"comparison-{args.mode}.json").write_text(json.dumps(data, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("x11", "sway"))
    parser.add_argument("baseline", type=Path)
    parser.add_argument("preview", type=Path)
    compare(parser.parse_args())
