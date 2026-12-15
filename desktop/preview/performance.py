"""Measure only the preview process. The local mode keeps its window open."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

BASE = Path(__file__).resolve().parent
BINARY = Path("target/release/mnemosyne-desktop")
CLOCK = os.sysconf("SC_CLK_TCK")


def sample(pid):
    proc = Path("/proc") / str(pid)
    parts = (proc / "stat").read_text().rsplit(")", 1)[1].split()
    memory = {}
    for line in (proc / "smaps_rollup").read_text().splitlines():
        key, _, value = line.partition(":")
        if key in ("Rss", "Pss"):
            memory[key.lower() + "_kib"] = int(value.split()[0])
    return time.monotonic(), int(parts[11]) + int(parts[12]), memory


def elapsed(before, after):
    seconds = after[0] - before[0]
    ticks = after[1] - before[1]
    return dict(seconds=round(seconds, 3), ticks=ticks,
                cpu_pct=round(100 * ticks / CLOCK / seconds, 3), **after[2])


def command(env, *args):
    return subprocess.check_output(args, env=env, text=True, timeout=3,
                                   stderr=subprocess.DEVNULL).strip()


def sway_match(tree, pid):
    if tree.get("pid") == pid and tree.get("visible", True):
        r = tree["rect"]
        if r["width"] > 0 and r["height"] > 0:
            return [r["width"], r["height"]]
    for node in tree.get("nodes", []) + tree.get("floating_nodes", []):
        match = sway_match(node, pid)
        if match:
            return match
    return None


def geometry(pid, session, env):
    if session == "hyprland":
        for client in json.loads(command(env, "hyprctl", "-j", "clients")):
            if client.get("pid") == pid and client.get("mapped") and not client.get("xwayland"):
                return client["size"]
    elif session == "sway":
        return sway_match(json.loads(command(env, "swaymsg", "-r", "-t", "get_tree")), pid)
    elif session == "x11":
        win = command(env, "xdotool", "search", "--onlyvisible", "--pid", str(pid)).splitlines()
        if win:
            data = command(env, "xdotool", "getwindowgeometry", "--shell", win[0])
            fields = dict(line.split("=", 1) for line in data.splitlines() if "=" in line)
            return [int(fields["WIDTH"]), int(fields["HEIGHT"])]
    return None


def wait_window(app, start, session, env):
    if session == "untracked":
        return None, None
    while time.monotonic() - start < 12:
        if app.poll() is not None:
            raise RuntimeError("The preview exited before a window was visible.")
        try:
            size = geometry(app.pid, session, env)
            if size:
                return round((time.monotonic() - start) * 1000), size
        except (subprocess.CalledProcessError, json.JSONDecodeError):
            pass
        time.sleep(0.01)
    raise RuntimeError("The compositor did not report a mapped preview window.")


def observe(app, start, session, env, seconds=20):
    latency, initial = wait_window(app, start, session, env)
    time.sleep(1.0)
    size = geometry(app.pid, session, env)
    before = sample(app.pid)
    time.sleep(seconds)
    after = sample(app.pid)
    end_size = geometry(app.pid, session, env)
    if size != end_size or (session != "untracked" and not size):
        raise RuntimeError("Window geometry changed. Repeat without moving or resizing the window.")
    return dict(display=session, map_ms=latency, first_size=initial, size=size,
                idle=elapsed(before, after), ticks_per_sec=CLOCK)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def local():
    binary = BASE / BINARY
    env = os.environ.copy()
    wayland = bool(env.get("WAYLAND_DISPLAY"))
    if wayland and env.get("HYPRLAND_INSTANCE_SIGNATURE") and shutil.which("hyprctl"):
        session = "hyprland"
    elif wayland and env.get("SWAYSOCK") and shutil.which("swaymsg"):
        session = "sway"
    elif not wayland and env.get("DISPLAY") and shutil.which("xdotool"):
        session = "x11"
    else:
        session = "untracked"
    backend = "wayland" if wayland else "x11"
    print("Leave the window untouched for 21 seconds. The preview will stay open.", flush=True)
    with tempfile.TemporaryDirectory(prefix="mnemosyne-idle-") as directory:
        # Keep the timing report independent of any previously saved test settings.
        env["XDG_CONFIG_HOME"] = directory
        started = time.monotonic()
        app = subprocess.Popen([binary, "--display-backend", backend], env=env)
        try:
            result = observe(app, started, session, env)
            result.update(binary_sha256=digest(binary), source=(BASE / "SOURCE").read_text().strip())
            idle = result["idle"]
            result["idle_pass"] = idle["rss_kib"] * 1024 <= 80000000 and idle["cpu_pct"] <= 1
            if result["map_ms"] is not None:
                print(f'Mapped in {result["map_ms"]} ms, window {result["size"]}.')
            print(f'Idle RSS {idle["rss_kib"]/1024:.2f} MiB, PSS {idle["pss_kib"]/1024:.2f} MiB, '
                  f'CPU {idle["cpu_pct"]:.3f}% of one core. Idle targets '
                  f'{"passed" if result["idle_pass"] else "exceeded"}.')
            path = BASE / ("performance-" + time.strftime("%Y%m%d-%H%M%S") + ".json")
            with path.open("x") as handle:
                json.dump(result, handle, indent=2)
                handle.write("\n")
            print(f"Saved {path.name}. You can use the preview now.", flush=True)
        except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
            print(f"Measurement incomplete. {error}", file=sys.stderr, flush=True)
        finally:
            try:
                status = app.wait()
            except KeyboardInterrupt:
                if app.poll() is None:
                    app.terminate()
                status = app.wait()
    return status


if __name__ == "__main__":
    sys.exit(local())
