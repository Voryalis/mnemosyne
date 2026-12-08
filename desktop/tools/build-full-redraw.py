#!/usr/bin/env python3
"""Build the full-redraw Tiny Skia desktop from committed HEAD.

Requires Python 3.11+, Git, rustup stable and the normal desktop dependencies.
Never edits the checkout, original lockfile or Cargo registry sources.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = "iced_tiny_skia"
VERSION = "0.14.1"
CARGO = ["rustup", "run", "stable", "cargo"]


def run(args, cwd, capture=False):
    return subprocess.run(
        args, cwd=cwd, check=True, text=True,
        stdout=subprocess.PIPE if capture else None,
    ).stdout


def package(metadata):
    matches = [
        p for p in metadata["packages"]
        if p["name"] == PACKAGE and p["version"] == VERSION
    ]
    if len(matches) != 1:
        raise RuntimeError(f"Expected exactly one {PACKAGE} {VERSION}")
    return matches[0]


def normalized_lock(path):
    data = tomllib.loads(path.read_text(encoding="utf-8"))
    matches = [
        p for p in data["package"]
        if p["name"] == PACKAGE and p["version"] == VERSION
    ]
    if len(matches) != 1:
        raise RuntimeError("Unexpected renderer in lockfile")
    matches[0].pop("source", None)
    matches[0].pop("checksum", None)
    return data


def patch_renderer(crate):
    source = crate / "src/window/compositor.rs"
    original = source.read_text(encoding="utf-8")
    needle = "let age = buffer.age();"
    if original.count(needle) != 1 or "let last_layers = {" not in original:
        raise RuntimeError("Unexpected upstream compositor; refusing to patch")
    source.write_text(
        original.replace(
            needle,
            "// MNEMOSYNE experiment: never trust previous buffer contents.\n"
            "        let age = 0u8;",
        ),
        encoding="utf-8",
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", action="store_true", help="Build into the standard target/release directory instead of the diagnostic directory")
    parser.add_argument("--test", action="store_true", help="Run workspace tests with the patched renderer")
    parser.add_argument("--launch", action="store_true", help="Launch the experimental Wayland desktop after a successful build")
    args = parser.parse_args()
    target = ROOT / "target" if args.release else ROOT / "target" / "full-redraw"
    if run(["git", "status", "--porcelain", "--untracked-files=no"], ROOT, True).strip():
        raise RuntimeError("Commit or stash tracked changes before building")
    revision = run(["git", "rev-parse", "HEAD"], ROOT, True).strip()
    print(f"Building full-redraw desktop at {revision}", flush=True)

    with tempfile.TemporaryDirectory(prefix="mnemosyne-redraw-") as directory:
        temp = Path(directory)
        work = temp / "workspace"
        work.mkdir()
        archive = temp / "source.tar"
        run(["git", "archive", "--format=tar", f"--output={archive}", revision], ROOT)
        run(["tar", "-xf", str(archive)], work)

        lockfile = work / "Cargo.lock"
        original_lock = normalized_lock(lockfile)
        metadata = json.loads(run(CARGO + [
            "metadata", "--locked", "--format-version", "1",
        ], work, True))
        upstream = package(metadata)
        if not (upstream.get("source") or "").startswith("registry+"):
            raise RuntimeError("Expected the locked registry renderer")

        crate = temp / PACKAGE
        shutil.copytree(Path(upstream["manifest_path"]).parent, crate)
        patch_renderer(crate)
        config = "patch.crates-io.iced_tiny_skia.path=" + json.dumps(str(crate))

        patched = json.loads(run(CARGO + [
            "metadata", "--offline", "--format-version", "1", "--config", config,
        ], work, True))
        if Path(package(patched)["manifest_path"]).resolve() != (crate / "Cargo.toml").resolve():
            raise RuntimeError("Cargo did not select the patched renderer")
        if normalized_lock(lockfile) != original_lock:
            raise RuntimeError("Unexpected dependency changes; refusing to build")

        run(CARGO + [
            "build", "--workspace", "--release", "--offline", "--locked",
            "--target-dir", str(target), "--config", config,
        ], work)
        if args.test:
            run(CARGO + [
                "test", "--workspace", "--offline", "--locked",
                "--target-dir", str(target), "--config", config,
            ], work)

    binary = target / "release" / "mnemosyne-desktop"
    if not binary.is_file():
        raise RuntimeError("Expected full-redraw executable not found")
    print(f"Full-redraw executable: {binary}")
    print("Run from the original checkout with --display-backend wayland.", flush=True)
    if args.launch:
        run([str(binary), "--display-backend", "wayland"], ROOT)


if __name__ == "__main__":
    main()
