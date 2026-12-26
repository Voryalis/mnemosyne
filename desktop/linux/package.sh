#!/bin/sh
# Run from the repository root after Maven and the full-redraw release build.
set -eu
bundle=mnemosyne-preview
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root="$stage/$bundle"
mkdir -p "$root/target/release"
install -m 755 target/release/mnemosyne-desktop "$root/target/release/"
install -m 644 target/mnemosyne.jar "$root/target/"
install -m 755 desktop/linux/launch.sh "$root/"
install -m 644 LICENSE "$root/"
git rev-parse HEAD > "$root/SOURCE"
tar -czf "$bundle.tar.gz" -C "$stage" "$bundle"
sha256sum "$bundle.tar.gz" | tee "$bundle.tar.gz.sha256"
mkdir "$stage/extracted preview"
tar -xzf "$bundle.tar.gz" -C "$stage/extracted preview"
launcher="$stage/extracted preview/$bundle/launch.sh"
XDG_DATA_HOME="$stage/data" "$launcher" --install --help
grep -Fx "Exec=\"$launcher\"" "$stage/data/applications/mnemosyne-preview.desktop"
