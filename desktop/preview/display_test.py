"""Run only on a temporary Sway output with an empty desktop profile."""
from contextlib import contextmanager
import ctypes
import json
import mmap
import os
from pathlib import Path
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time

from compare import isolated_environment, process, until
from performance import BINARY, command, digest, wait_window

PACKAGE = Path("mnemosyne-pr11-linux-x86_64").resolve()
EXPECTED = "13962e980719cf2990f877a3c9df20e176735437712b6db114c4180d67e63a33"


@contextmanager
def compositor(root, xwayland=True):
    config = root / "sway.conf"
    display_file = root / "xdisplay"
    config.write_text(
        f"xwayland {'force' if xwayland else 'disable'}\ndefault_border none\noutput * mode 936x1024\n"
        "seat * hide_cursor 100\n"
        + (f"exec printenv DISPLAY > {display_file}\n" if xwayland else "")
    )
    env = dict(isolated_environment(root), XDG_RUNTIME_DIR=str(root),
               WLR_BACKENDS="headless", WLR_RENDERER="pixman",
               WLR_LIBINPUT_NO_DEVICES="1", WLR_HEADLESS_OUTPUTS="1",
               WINIT_X11_SCALE_FACTOR="1")
    with process(["sway", "-c", config], env=env) as server:
        def sockets():
            if server.poll() is not None:
                raise RuntimeError("The isolated compositor stopped")
            wl = [f for f in root.glob("wayland-*") if f.is_socket()]
            ipc = [f for f in root.glob("sway-ipc*.sock") if f.is_socket()]
            if wl and ipc and not xwayland:
                return dict(env, WAYLAND_DISPLAY=wl[0].name, SWAYSOCK=str(ipc[0]))
            if wl and ipc and display_file.exists():
                name = display_file.read_text().strip()
                if name.startswith(":"):
                    return dict(env, WAYLAND_DISPLAY=wl[0].name, SWAYSOCK=str(ipc[0]), DISPLAY=name)
        live = until(sockets, "Sway and its XWayland server")
        time.sleep(0.5)
        monitor = json.loads(command(live, "swaymsg", "-r", "-t", "get_outputs"))[0]
        print("OUTPUT", monitor["current_mode"], monitor["scale"])
        yield live


def uncached_copy(root):
    # Only advise away a private executable copy, never the system's shared caches.
    path = root / BINARY
    path.parent.mkdir(parents=True)
    shutil.copy2(PACKAGE / BINARY, path)
    assert digest(path) == EXPECTED
    os.link(PACKAGE / "target/mnemosyne.jar", path.parent.parent / "mnemosyne.jar")
    with path.open("rb") as f:
        os.fsync(f.fileno())
        length = path.stat().st_size
        pages = (length + mmap.PAGESIZE - 1) // mmap.PAGESIZE
        state = (ctypes.c_ubyte * pages)()
        libc = ctypes.CDLL(None, use_errno=True)
        for _ in range(5):
            os.posix_fadvise(f.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
            with mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_COPY) as mapping:
                address = ctypes.addressof(ctypes.c_ubyte.from_buffer(mapping))
                if libc.mincore(ctypes.c_void_p(address), ctypes.c_size_t(length), state):
                    raise OSError(ctypes.get_errno(), "mincore")
                resident = sum(value & 1 for value in state)
            if resident == 0:
                break
            time.sleep(0.1)
    return path, resident, pages


def shell_for(node, pid):
    if node.get("pid") == pid:
        return node.get("shell")
    for child in node.get("nodes", []) + node.get("floating_nodes", []):
        match = shell_for(child, pid)
        if match:
            return match
    return None


def toolbar(env):
    # A blank section of the toolbar, away from text and buttons.
    image = subprocess.check_output(["grim", "-t", "ppm", "-g", "176,6 4x4", "-"],
                                    env=env, timeout=4)
    assert image[:2] == b"P6"
    return image[-3:].hex()


@contextmanager
def window(path, profile, mode, env):
    env = dict(env, XDG_CONFIG_HOME=str(profile), XDG_CACHE_HOME=str(profile / "cache"))
    start = time.monotonic()
    with process([path, "--display-backend", mode], env=env, cwd=path.parent) as app:
        ms, size = wait_window(app, start, "sway", env)
        time.sleep(0.35)
        shell = shell_for(json.loads(command(env, "swaymsg", "-r", "-t", "get_tree")), app.pid)
        print("MAPPED", mode, shell, ms, size)
        assert shell == ("xwayland" if mode == "x11" else "xdg_shell"), shell
        assert size == [936, 1024], size
        yield ms


def startup(root, env, mode):
    trials = []
    for i in range(3):
        work = root / str(i)
        profile = work / "profile"
        path, resident, pages = uncached_copy(work)
        print("EXECUTABLE_PAGES", resident, pages)
        with window(path, profile, mode, env) as ms:
            trials.append(dict(map_ms=ms, resident_pages=resident, total_pages=pages))
            if i == 2:
                initial = toolbar(env)
                if mode == "wayland":
                    # The headless seat gains a keyboard when wtype connects. Allow
                    # the application to bind the new wl_keyboard before key events.
                    command(env, "wtype", "-s", "600", "-M", "alt", "-s", "100",
                            "-k", "t", "-s", "100", "-m", "alt", "-s", "200")
                else:
                    command(env, "xdotool", "key", "--clearmodifiers", "alt+t")
                settings = profile / "mnemosyne-desktop/settings.json"
                until(lambda: settings.exists() and json.loads(settings.read_text()).get("theme")
                      == "aqua-graphite", "the saved Aqua Graphite preference")
                time.sleep(0.3)
                changed = toolbar(env)
                print("THEME", initial, changed)
                assert initial != changed
    with window(path, profile, mode, env):
        restored = toolbar(env)
        assert changed == restored
    print("RESTART", json.dumps(dict(mode=mode, trials=trials, initial=initial,
                                     selected=changed, restored=restored)))


def navigation(root, env, count, pause):
    # Only record the page heading on this synthetic output. No user desktop is involved.
    capture = root / f"heading-{pause}.mkv"
    with window(PACKAGE / BINARY, root / "navigation", "wayland", env):
        # Keep receiving frames after the final key so SIGINT can finish the capture.
        with process(["wf-recorder", "--no-damage", "-g", "192,52 268x48", "-f", capture, "-c", "ffv1"],
                     env=env, stdout=subprocess.DEVNULL) as recorder:
            time.sleep(0.8)
            assert recorder.poll() is None
            args = ["wtype", "-s", "600", "-M", "alt", "-s", "100"]
            for _ in range(count // 2):
                args.extend(["-k", "Down", "-s", str(pause), "-k", "Up", "-s", str(pause)])
            start = time.monotonic()
            subprocess.run(args + ["-m", "alt"], env=env, timeout=15, check=True)
            duration = time.monotonic() - start - 0.7
            time.sleep(0.5)
            recorder.send_signal(signal.SIGINT)
            recorder.wait(timeout=10)
        data = subprocess.check_output(["ffmpeg", "-v", "error", "-i", capture,
                                        "-fps_mode", "passthrough", "-f", "framehash", "-"],
                                       text=True, timeout=12)
        frames = [line.split(",")[-1].strip() for line in data.splitlines()
                  if line and not line.startswith("#")]
        pts = json.loads(subprocess.check_output(
            ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
             "frame=best_effort_timestamp_time", "-of", "json", capture],
            text=True, timeout=12
        ))["frames"]
        assert len(frames) == len(pts)
        times = [float(pts[i]["best_effort_timestamp_time"]) for i in range(1,len(frames))
                 if frames[i] != frames[i-1]]
        changes = len(times)
        if changes < 2:
            raise RuntimeError("Insufficient visible transitions to measure")
        gaps = [1000 * (b-a) for a,b in zip(times,times[1:])]
        print("NAVIGATION", json.dumps(dict(requested=count, key_pause_ms=pause, duration_s=round(duration,3),
            recorded_frames=len(frames), distinct_images=len(set(frames)),
            heading_changes=changes, sent_per_second=round(count/duration,2),
            changes_per_second=round(changes/duration,2),
            median_change_gap_ms=round(statistics.median(gaps),2),
            p95_change_gap_ms=round(statistics.quantiles(gaps,n=100,method="inclusive")[94],2))))


def repeat():
    # Keep the application native Wayland. Only the extra XWayland server changes.
    results = []
    for enabled in (True, False, False, True, False, True, True, False):
        with tempfile.TemporaryDirectory(dir=Path.cwd()) as temp:
            root = Path(temp)
            with compositor(root, enabled) as live:
                trials = []
                for i in range(3):
                    trial = root / str(i)
                    path, resident, pages = uncached_copy(trial)
                    assert resident == 0, (resident, pages)
                    with window(path, trial / "profile", "wayland", live) as ms:
                        trials.append(ms)
                results.append(dict(xwayland_enabled=enabled, map_ms=trials))
    print("REPEATS", json.dumps(results))


if __name__ == "__main__":
    assert digest(PACKAGE / BINARY) == EXPECTED
    if sys.argv[1] == "repeat":
        repeat()
        sys.exit(0)
    with tempfile.TemporaryDirectory(dir=Path.cwd()) as temp:
        root = Path(temp)
        with compositor(root) as session:
            if sys.argv[1] == "navigation":
                navigation(root, session, 60, 50)
                navigation(root, session, 200, 14)
                navigation(root, session, 240, 12)
            else:
                startup(root, session, sys.argv[1])
