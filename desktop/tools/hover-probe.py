#!/usr/bin/env python3
"""Compare steady pixels around hover, menu and scroll interactions.

Target a disconnected fixture window or the outer X11 window of nested Weston.
With --binary, launch the fixture on a private Xvfb display.
"""

import argparse
from functools import partial
import json
import pathlib
import shutil
import subprocess
import tempfile
import time

from x11_fixture import display, isolated_environment, process, visible_window


def run(*command, env=None):
    return subprocess.run(
        command, env=env, check=True, capture_output=True, text=True, timeout=15
    ).stdout


def changed(before, after, tolerance="0%"):
    result = subprocess.run(
        ["compare", "-fuzz", tolerance, "-metric", "AE", str(before), str(after), "null:"],
        capture_output=True,
        text=True,
        timeout=15,
    )
    if result.returncode not in (0, 1):
        raise RuntimeError("Image comparison failed")
    return int(float(result.stderr.strip()))


def probe(window, out, scale, env=None):
    control = partial(run, env=env)

    def move(x, y):
        control("xdotool", "mousemove", "--window", str(window),
                str(round(x * scale)), str(round(y * scale)))
        time.sleep(0.09)

    def key(shortcut):
        control("xdotool", "windowfocus", str(window), "key", "--clearmodifiers", shortcut)
        time.sleep(0.2)

    def capture(name):
        target = out / f"{name}.png"
        expected = f"{round(640 * scale)}x{round(720 * scale)}"
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            control("import", "-window", str(window), "-strip", str(target))
            if run("identify", "-format", "%wx%h", str(target)) == expected:
                return target
            time.sleep(0.12)
        raise RuntimeError(f"Capture is cropped or window geometry differs from {expected}")

    def park():
        move(585, 640)
        time.sleep(0.25)

    key("alt+s")
    park()
    baseline = capture("settings-before")
    for _ in range(6):
        for point in [(490, 24), (21, 143), (136, 164), (298, 282)]:
            move(*point)
    move(610, 24)
    hovered = capture("settings-hover")
    park()
    after_hover = capture("settings-after-hover")

    move(136, 164)
    control("xdotool", "click", "1")
    time.sleep(0.25)
    menu = capture("theme-menu")
    park()
    control("xdotool", "click", "1")
    time.sleep(0.2)
    after_menu = capture("settings-after-menu")

    key("alt+o")
    # Wait for fixed, bounded system version probes in the disposable profile.
    time.sleep(2.4)
    move(540, 490)
    scroll_before = capture("setup-before-scroll")
    control("xdotool", "click", "--repeat", "16", "5")
    time.sleep(0.25)
    scroll_after = capture("setup-scrolled")
    control("xdotool", "click", "--repeat", "24", "4")
    time.sleep(0.25)
    restored = capture("setup-after-scroll")

    return {
        "hover_changed": changed(baseline, hovered),
        "hover_residual": changed(baseline, after_hover),
        "hover_residual_over_1pct": changed(baseline, after_hover, "1%"),
        "menu_changed": changed(baseline, menu),
        "menu_residual": changed(baseline, after_menu),
        "menu_residual_over_1pct": changed(baseline, after_menu, "1%"),
        "scroll_changed": changed(scroll_before, scroll_after),
        "scroll_residual": changed(scroll_before, restored),
        "scroll_residual_over_1pct": changed(scroll_before, restored, "1%"),
    }


def probe_binary(binary, out, scale, theme):
    with tempfile.TemporaryDirectory(prefix="mnemosyne-hover-") as directory:
        root = pathlib.Path(directory)
        profile = root / "mnemosyne-desktop"
        profile.mkdir(mode=0o700)
        settings = profile / "settings.json"
        settings.write_text(json.dumps({"theme": theme}))
        settings.chmod(0o600)
        env = isolated_environment(root)
        env["WINIT_X11_SCALE_FACTOR"] = str(scale)
        width, height = round(640 * scale), round(720 * scale)
        with display(env, max(1060, width), max(768, height)) as env:
            with process([binary, "--display-backend", "x11"], cwd=root, env=env) as app:
                window = visible_window(app.pid, env)
                run("xdotool", "windowsize", window, str(width), str(height), env=env)
                return probe(window, out, scale, env)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("window", nargs="?", type=lambda value: int(value, 0))
    parser.add_argument("output", type=pathlib.Path)
    parser.add_argument("--scale", type=float, default=1.0)
    parser.add_argument("--binary", type=pathlib.Path)
    parser.add_argument("--theme", choices=("nivoryth", "aqua-graphite", "obsidian-graphite"))
    options = parser.parse_args()
    if (options.binary is None) == (options.window is None):
        parser.error("Provide either an existing window ID or --binary")
    if options.theme is not None and options.binary is None:
        parser.error("--theme requires --binary")
    if not 0.5 <= options.scale <= 4.0:
        parser.error("Scale must be between 0.5 and 4")
    if any(shutil.which(tool) is None for tool in ("xdotool", "import", "identify", "compare")):
        parser.error("xdotool and ImageMagick are required")
    if options.binary is not None and shutil.which("Xvfb") is None:
        parser.error("--binary requires Xvfb")
    output = options.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    if options.binary is None:
        metrics = probe(options.window, output, options.scale)
    else:
        metrics = probe_binary(
            options.binary.resolve(strict=True), output, options.scale, options.theme or "nivoryth"
        )
    for key, value in metrics.items():
        print(f"{key}: {value}")
