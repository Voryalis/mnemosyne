#!/usr/bin/env python3
"""Compare steady pixels around hover, menu and scroll interactions.

Target a disconnected fixture window or the outer X11 window of nested Weston.
Keep logical size at 640 × 720, with collapsed navigation.
"""

import argparse
import pathlib
import shutil
import subprocess
import time


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def changed(before, after, tolerance="0%"):
    result = subprocess.run(
        ["compare", "-fuzz", tolerance, "-metric", "AE", str(before), str(after), "null:"],
        capture_output=True,
        text=True,
    )
    if result.returncode not in (0, 1):
        raise RuntimeError("Image comparison failed")
    return int(float(result.stderr.strip()))


def probe(window, out, scale):
    def move(x, y):
        run("xdotool", "mousemove", "--window", str(window),
            str(round(x * scale)), str(round(y * scale)))
        time.sleep(0.09)

    def key(shortcut):
        run("xdotool", "windowfocus", str(window), "key", "--clearmodifiers", shortcut)
        time.sleep(0.2)

    def capture(name):
        target = out / f"{name}.png"
        expected = f"{round(640 * scale)}x{round(720 * scale)}"
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            run("import", "-window", str(window), "-strip", str(target))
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
    run("xdotool", "click", "1")
    time.sleep(0.25)
    menu = capture("theme-menu")
    park()
    run("xdotool", "click", "1")
    time.sleep(0.2)
    after_menu = capture("settings-after-menu")

    key("alt+o")
    # Wait for fixed, bounded system version probes in the disposable profile.
    time.sleep(2.4)
    move(540, 490)
    scroll_before = capture("setup-before-scroll")
    run("xdotool", "click", "--repeat", "16", "5")
    time.sleep(0.25)
    scroll_after = capture("setup-scrolled")
    run("xdotool", "click", "--repeat", "24", "4")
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


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("window", type=lambda value: int(value, 0))
    parser.add_argument("output", type=pathlib.Path)
    parser.add_argument("--scale", type=float, default=1.0)
    options = parser.parse_args()
    if not 0.5 <= options.scale <= 4.0:
        parser.error("Scale must be between 0.5 and 4")
    if any(shutil.which(tool) is None for tool in ("xdotool", "import", "identify", "compare")):
        parser.error("xdotool and ImageMagick are required")
    options.output.mkdir(parents=True, exist_ok=True)
    for key, value in probe(options.window, options.output, options.scale).items():
        print(f"{key}: {value}")
