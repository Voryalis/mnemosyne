#!/usr/bin/env python3
"""Exercise failed and successful backend approval on an isolated Xvfb display."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

from x11_fixture import display, isolated_environment, process, until, visible_window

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
        env = isolated_environment(root)
        env.update(
            PATH=f"{root}{os.pathsep}{os.environ['PATH']}",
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

        with display(env) as env:
            def xdotool(*args, check=True):
                return subprocess.run(
                    ["xdotool", *args], env=env, capture_output=True,
                    text=True, timeout=5, check=check,
                ).stdout.strip()

            command = [binary, "--display-backend", "x11"]
            with process(command, env=env) as desktop, process(command, env=env) as peer:
                target = visible_window(desktop.pid, env)
                peer_target = visible_window(peer.pid, env)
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

                xdotool("windowsize", peer_target, "520", "400")
                focus_window(peer_target)
                key("alt+s")
                previous_inode = settings.stat().st_ino
                key("shift+Tab")
                key("space")
                until(
                    lambda: settings.stat().st_ino != previous_inode,
                    "the keyboard-activated Save button",
                )
                print("Reverse Tab reached Save settings at the minimum window size.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    arguments = parser.parse_args()
    if any(shutil.which(tool) is None for tool in ("Xvfb", "xdotool")):
        parser.error("Xvfb and xdotool are required")
    exercise(arguments.binary.resolve(strict=True))
