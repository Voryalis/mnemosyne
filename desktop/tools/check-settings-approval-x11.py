#!/usr/bin/env python3
"""Exercise first launch and backend approval on an isolated Xvfb display."""

import argparse
import json
import os
from pathlib import Path
import shutil
import socket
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
for variable in ("MNEMOSYNE_WRITE_LIBRARIES", "JAVA_TOOL_OPTIONS", "UNRELATED_FIXTURE_SECRET", "CONTROL_PLANE_API_KEY"):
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
for line in sys.stdin:
    call = json.loads(line)
    if "id" not in call:
        continue
    assert call["method"] == "tools/call" and call["params"]["name"] == "refresh_libraries"
    data = {"discoveryStatus": "ok", "libraryDetails": [
        {"alias": "group:42", "name": "Fixture", "read": True, "write": False}
    ]}
    print(json.dumps({"jsonrpc": "2.0", "id": call["id"],
                      "result": {"structuredContent": data}}), flush=True)
    path.with_suffix(".discovered").touch()
path.with_suffix(".stopped").touch()
'''


TUNNEL = '''#!/usr/bin/env python3
import os
from pathlib import Path
import signal
import sys
import time

assert sys.argv[1:] == ["run", "--profile", "mnemosyne"]
assert os.environ["CONTROL_PLANE_API_KEY"] == "SyntheticRuntimeKey"
assert os.environ["ZOTERO_API_KEY"] == "SyntheticApprovalFixture"
assert os.environ["ZOTERO_GROUP_IDS"] == "42"
assert os.environ["MNEMOSYNE_ACCESS_MODE"] == "read-only"
for name in ("MNEMOSYNE_WRITE_LIBRARIES", "JAVA_TOOL_OPTIONS", "UNRELATED_FIXTURE_SECRET"):
    assert name not in os.environ
root = Path.home()
def stop(*args):
    (root / "tunnel.stopped").touch()
    sys.exit(0)

signal.signal(signal.SIGTERM, stop)
with (root / "tunnel.log").open("a") as log:
    print(os.getpid(), file=log)
time.sleep(20)
'''


def verify_tunnel(root, binary, env, key, focus):
    profile = root / "tunnel-client/mnemosyne.yaml"
    profile.parent.mkdir()
    profile.touch(mode=0o600)
    launch = root / ".local/opt/tunnel-client/tunnel-client"
    launch.parent.mkdir(parents=True)
    launch.write_text(TUNNEL)
    launch.chmod(0o700)
    config = root / "mnemosyne-desktop/settings.json"
    settings = {"jar": str(root / "approved.jar"), "groups": "42"}
    log = root / "tunnel.log"
    discovered = root / "starts.discovered"
    env = dict(env, CONTROL_PLANE_API_KEY="SyntheticRuntimeKey")
    command = [binary, "--display-backend", "x11"]

    def check_no_launch():
        discovered.unlink(missing_ok=True)
        with process(command, env=env) as app:
            visible_window(app.pid, env)
            until(discovered.exists, "Zotero discovery without a new tunnel")
            time.sleep(0.5)
            if log.exists():
                raise AssertionError("Unexpected tunnel launch")

    config.write_text(json.dumps(settings))
    check_no_launch()
    config.write_text(json.dumps(dict(settings, chatgpt=True)))
    with socket.create_server(("127.0.0.1", 8081)) as listener:
        check_no_launch()
        listener.settimeout(2)
        connection, _ = listener.accept()
        with connection:
            connection.settimeout(2)
            if connection.recv(1):
                raise AssertionError("Desktop sent data to the existing listener")
    print("Opt-out and occupied port both prevented a tunnel launch.")

    with process(command, env=env) as app:
        target = visible_window(app.pid, env)
        until(log.exists, "tunnel startup after discovery")
        focus(target)
        discovered.unlink(missing_ok=True)
        key("alt+r")
        until(discovered.exists, "Zotero recheck without a second tunnel")
        time.sleep(0.3)
        key("alt+b")
        until((root / "tunnel.stopped").exists, "tunnel shutdown with the backend")
        if len(log.read_text().splitlines()) != 1:
            raise AssertionError("Rechecking Zotero created a duplicate tunnel")
        print("Approved tunnel started once with read-only routes and stopped with the backend.")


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
        settings.write_text(json.dumps({"jar": str(approved), "groups": "42", "manual_start": True}))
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

            def focus_window(window_id):
                xdotool("windowraise", window_id, "windowfocus", window_id)
                time.sleep(0.12)

            def key(shortcut):
                xdotool("key", "--clearmodifiers", shortcut)
                time.sleep(0.12)

            # Match the Linux archive layout. A second JAR in the launch directory
            # must neither start implicitly nor outrank the one in the archive.
            bundle = root / "Linux preview" / "target"
            executable = bundle / "release" / binary.name
            executable.parent.mkdir(parents=True)
            shutil.copy2(binary, executable)
            bundled = bundle / "mnemosyne.jar"
            bundled.touch()
            cwd = root / "unrelated"
            (cwd / "target").mkdir(parents=True)
            (cwd / "target" / "mnemosyne.jar").touch()
            unexpected = cwd / "target" / "starts.log"
            for profile, routes, review_y in [
                ("fresh", {}, "228"),
                ("inherited", {"ZOTERO_GROUP_IDS": "42"}, "212"),
            ]:
                first_env = dict(env, XDG_CONFIG_HOME=str(root / profile), **routes)
                profile_settings = root / profile / "mnemosyne-desktop" / "settings.json"
                launches = bundle / "starts.log"
                launches.unlink(missing_ok=True)
                with process([executable, "--display-backend", "x11"], env=first_env, cwd=cwd) as app:
                    target = visible_window(app.pid, first_env)
                    xdotool("windowsize", target, "640", "720")
                    focus_window(target)
                    key("alt+b")
                    # Setup waits for system probes with a two-second timeout.
                    time.sleep(2.5)
                    if unexpected.exists() or launches.exists():
                        raise AssertionError("A discovered JAR started before approval")
                    # The automatic-discovery explanation takes one extra line.
                    xdotool("mousemove", "--window", target, "130", review_y, "click", "1")
                    time.sleep(0.2)
                    if profile_settings.exists():
                        raise AssertionError("Review alone saved the backend")
                    xdotool("mousemove", "--window", target, "130", "285", "click", "1")
                    key("Return")
                    until(profile_settings.exists, f"{profile} backend approval")
                    saved = json.loads(profile_settings.read_text())
                    expected = "" if routes else "auto"
                    if saved["jar"] != str(bundled) or (saved["user"], saved["groups"]) != (expected, expected):
                        raise AssertionError(f"Incorrect path or routes for {profile} profile")
                    time.sleep(0.25)
                    key("alt+b")
                    until(launches.exists, "the approved bundled backend to start")
                    if unexpected.exists() or launches.read_text().splitlines() != [str(bundled)]:
                        raise AssertionError("The wrong backend started after approval")
                    key("alt+b")
                    until(launches.with_suffix(".stopped").exists, "the bundled backend to stop")
                    launches.with_suffix(".stopped").unlink()
                    print(f"Bundled JAR required approval and preserved {profile} routes.")

                if profile == "fresh":
                    with process([executable, "--display-backend", "x11"], env=first_env, cwd=cwd) as app:
                        target = visible_window(app.pid, first_env)
                        until(launches.with_suffix(".discovered").exists, "automatic library discovery")
                        focus_window(target)
                        key("alt+b")
                        until(launches.with_suffix(".stopped").exists, "automatic session to stop")
                        key("alt+j")
                        time.sleep(0.5)
                        if launches.read_text().splitlines() != [str(bundled)] * 2:
                            raise AssertionError("Rechecking the JAR restarted a stopped session")
                        print("Relaunch discovered libraries once and respected Stop.")

            command = [binary, "--display-backend", "x11"]
            with process(command, env=env) as desktop, process(command, env=env) as peer:
                target = visible_window(desktop.pid, env)
                peer_target = visible_window(peer.pid, env)
                xdotool("windowsize", target, "640", "720")

                focus_window(target)

                def focus_jar():
                    # The narrow Settings layout stacks the JAR field below Appearance.
                    xdotool("mousemove", "--window", target, "130", "285", "click", "1")
                    time.sleep(0.12)

                def enter_path(path):
                    focus_jar()
                    key("ctrl+a")
                    xdotool("type", "--clearmodifiers", "--delay", "40", str(path))

                if launch_log():
                    raise AssertionError("A manual profile started on launch")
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


            verify_tunnel(root, binary, env, key, focus_window)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    arguments = parser.parse_args()
    if any(shutil.which(tool) is None for tool in ("Xvfb", "xdotool")):
        parser.error("Xvfb and xdotool are required")
    exercise(arguments.binary.resolve(strict=True))
