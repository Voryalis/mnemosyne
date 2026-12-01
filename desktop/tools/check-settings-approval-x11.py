#!/usr/bin/env python3
"""Exercise failed and successful backend approval on an isolated Xvfb display."""

import argparse
import contextlib
import json
import os
from pathlib import Path
import selectors
import shutil
import subprocess
import tempfile
import time

# The desktop passes only synthetic paths and authorization to this MCP stand-in.
FIXTURE = '''#!/usr/bin/env python3
import json
import os
from pathlib import Path
import sys

request = json.loads(sys.stdin.readline())
assert request["method"] == "initialize"
assert os.environ["MNEMOSYNE_ACCESS_MODE"] == "read-only"
assert os.environ["ZOTERO_API_KEY"] == "SyntheticApprovalFixture"
for variable in ("MNEMOSYNE_WRITE_LIBRARIES", "JAVA_TOOL_OPTIONS", "UNRELATED_FIXTURE_SECRET"):
    assert variable not in os.environ
path = Path(sys.argv[2]).with_name("starts.log")
with path.open("a") as log:
    print(sys.argv[2], file=log)
print(json.dumps({
    "jsonrpc": "2.0",
    "id": request["id"],
    "result": {
        "protocolVersion": "2025-03-26",
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "MNEMOSYNE", "version": "0.1.0"}
    }
}), flush=True)
for _ in sys.stdin:
    pass
path.with_suffix(".stopped").touch()
'''


@contextlib.contextmanager
def process(command, **options):
    child = subprocess.Popen(command, **options)
    try:
        yield child
    finally:
        if child.poll() is None:
            child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()


def until(check, description):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        if result := check():
            return result
        time.sleep(0.05)
    raise RuntimeError(f"Timed out waiting for {description}")


def exercise(binary):
    with tempfile.TemporaryDirectory(prefix="mnemosyne-approval-") as directory:
        root = Path(directory)
        config = root / "mnemosyne-desktop"
        config.mkdir(mode=0o700)
        settings = config / "settings.json"
        starts = root / "starts.log"
        approved, candidate = root / "approved.jar", root / "candidate.jar"
        approved.touch()
        candidate.touch()
        fixture = root / "java"
        fixture.write_text(FIXTURE)
        fixture.chmod(0o700)
        settings.write_text(json.dumps({"jar": str(approved), "groups": "42"}))
        settings.chmod(0o600)
        env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith(("ZOTERO_", "MNEMOSYNE_", "WAYLAND_"))
            and key not in {"DBUS_SESSION_BUS_ADDRESS", "WINIT_X11_SCALE_FACTOR", "XAUTHORITY"}
        }
        env.update(
            PATH=f"{root}{os.pathsep}{os.environ['PATH']}",
            XDG_CONFIG_HOME=str(root),
            XDG_CACHE_HOME=str(root / "cache"),
            XDG_DATA_HOME=str(root / "data"),
            ZOTERO_API_KEY="SyntheticApprovalFixture",
            MNEMOSYNE_ACCESS_MODE="read-write",
            MNEMOSYNE_WRITE_LIBRARIES="auto",
            JAVA_TOOL_OPTIONS="-Dfixture.should.not.be.inherited=true",
            UNRELATED_FIXTURE_SECRET="SyntheticUnrelatedFixture",
        )

        def launch_log():
            return starts.read_text().splitlines() if starts.exists() else []

        def saved_path():
            return json.loads(settings.read_text())["jar"]

        with process(
            [
                "Xvfb", "-displayfd", "1", "-screen", "0", "1024x768x24",
                "-dpi", "96", "-nolisten", "tcp", "-noreset", "-ac",
            ],
            stdout=subprocess.PIPE,
            text=True,
        ) as server:
            with selectors.DefaultSelector() as selector:
                selector.register(server.stdout, selectors.EVENT_READ)
                if not selector.select(5):
                    raise RuntimeError("The isolated Xvfb display did not start")
                display = server.stdout.readline().strip()
            if not display.isdecimal():
                raise RuntimeError("Xvfb did not report a display number")
            env["DISPLAY"] = f":{display}"

            def xdotool(*args, check=True):
                return subprocess.run(
                    ["xdotool", *args], env=env, capture_output=True,
                    text=True, timeout=5, check=check,
                ).stdout.strip()

            command = [binary, "--display-backend", "x11"]
            with process(command, env=env) as desktop, process(command, env=env) as peer:
                def window(child):
                    return until(
                        lambda: xdotool(
                            "search", "--onlyvisible", "--pid", str(child.pid), check=False
                        ).splitlines(),
                        "the MNEMOSYNE window",
                    )[0]

                target = window(desktop)
                peer_target = window(peer)
                xdotool("windowsize", target, "640", "720")

                def focus_window(window_id):
                    xdotool("windowraise", window_id, "windowfocus", window_id)
                    time.sleep(0.12)

                focus_window(target)

                def key(shortcut):
                    xdotool("key", "--clearmodifiers", shortcut)
                    time.sleep(0.12)

                def focus_jar():
                    # The narrow Settings layout stacks the JAR field below Appearance.
                    xdotool("mousemove", "--window", target, "130", "285", "click", "1")
                    time.sleep(0.12)

                def enter_path(path):
                    focus_jar()
                    key("ctrl+a")
                    xdotool("type", "--clearmodifiers", "--delay", "40", str(path))

                key("alt+s")
                enter_path(candidate)
                # Config rejects a readable-by-others settings file even when run as root.
                settings.chmod(0o644)
                key("Return")
                time.sleep(0.4)
                key("alt+b")
                until(launch_log, "backend start after the rejected save")
                if launch_log() != [str(approved)] or saved_path() != str(approved):
                    raise AssertionError("Rejected settings replaced the approved JAR")

                # Exercise the shortcut while the field keeps focus. A leaked B
                # would change the candidate path saved in the next step.
                key("alt+b")
                until(starts.with_suffix(".stopped").exists, "the first fixture to stop")
                settings.chmod(0o600)
                focus_jar()
                key("Return")
                until(lambda: saved_path() != str(approved), "candidate persistence")
                if saved_path() != str(candidate):
                    raise AssertionError("The backend shortcut changed the candidate path")
                time.sleep(0.25)
                key("alt+b")
                until(lambda: len(launch_log()) == 2, "backend start after approval")
                if launch_log()[-1] != str(candidate):
                    raise AssertionError("The approved candidate was not used")
                print("Rejected save retained the old JAR. Successful save activated the candidate.")

                focus_window(peer_target)
                key("alt+t")
                until(
                    lambda: json.loads(settings.read_text()).get("theme") == "aqua-graphite",
                    "the theme chosen in the other window",
                )
                if saved_path() != str(candidate):
                    raise AssertionError("The other window's theme save reverted the approved path")

                focus_window(target)
                enter_path(approved)
                key("Return")
                until(lambda: saved_path() == str(approved), "the latest backend settings")
                if json.loads(settings.read_text()).get("theme") != "aqua-graphite":
                    raise AssertionError("Saving backend settings reverted the other window's theme")
                print("Independent windows preserved each other's settings.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    arguments = parser.parse_args()
    if any(shutil.which(tool) is None for tool in ("Xvfb", "xdotool")):
        parser.error("Xvfb and xdotool are required")
    exercise(arguments.binary.resolve(strict=True))
