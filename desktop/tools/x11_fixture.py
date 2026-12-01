"""Helpers for desktop tests on a private Xvfb display."""

import contextlib
import os
import selectors
import subprocess
import time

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



def isolated_environment(root):
    env = {
        key: os.environ[key]
        for key in ("PATH", "LD_LIBRARY_PATH", "LANG", "LC_ALL", "LC_CTYPE")
        if key in os.environ
    }
    env.update(
        HOME=str(root),
        XDG_CONFIG_HOME=str(root),
        XDG_CACHE_HOME=str(root / "cache"),
        XDG_DATA_HOME=str(root / "data"),
    )
    return env


@contextlib.contextmanager
def display(env, width=1024, height=768):
    with process(
        [
            "Xvfb", "-displayfd", "1", "-screen", "0", f"{width}x{height}x24",
            "-dpi", "96", "-nolisten", "tcp", "-noreset", "-ac",
        ],
        env=env,
        stdout=subprocess.PIPE,
        text=True,
    ) as server:
        with selectors.DefaultSelector() as selector:
            selector.register(server.stdout, selectors.EVENT_READ)
            if not selector.select(5):
                raise RuntimeError("The isolated Xvfb display did not start")
            number = server.stdout.readline().strip()
        if not number.isdecimal():
            raise RuntimeError("Xvfb did not report a display number")
        yield dict(env, DISPLAY=f":{number}")


def visible_window(pid, env):
    def search():
        result = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--pid", str(pid)],
            env=env,
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )
        return result.stdout.splitlines()

    return until(search, "the MNEMOSYNE window")[0]
