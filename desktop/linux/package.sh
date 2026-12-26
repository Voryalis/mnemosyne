#!/bin/sh
# Run from the repository root after Maven and the full-redraw release build.
set -eu
binary=target/release/mnemosyne-desktop
glibc=$(objdump -T "$binary" | grep -oE 'GLIBC_[0-9.]+' | sort -Vu | tail -1)
echo "Highest glibc requirement: $glibc"
test -n "$glibc" && test "$(printf '%s\n' "$glibc" GLIBC_2.39 | sort -V | tail -1)" = GLIBC_2.39 || exit 1
bundle=mnemosyne-preview
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root="$stage/$bundle"
mkdir -p "$root/target/release"
install -m 755 "$binary" "$root/target/release/"
install -m 644 target/mnemosyne.jar "$root/target/"
install -m 755 desktop/linux/launch.sh "$root/"
install -m 644 LICENSE desktop/linux/INSTALL.md "$root/"
git rev-parse HEAD > "$root/SOURCE"
tar -czf "$bundle.tar.gz" -C "$stage" "$bundle"
sha256sum "$bundle.tar.gz" | tee "$bundle.tar.gz.sha256"
mkdir "$stage/extracted preview"
tar -xzf "$bundle.tar.gz" -C "$stage/extracted preview"
launcher="$stage/extracted preview/$bundle/launch.sh"
export XDG_CONFIG_HOME="$stage/config" XDG_DATA_HOME="$stage/data"
settings="$XDG_CONFIG_HOME/mnemosyne-desktop/settings.json"
mkdir -p "$(dirname "$settings")"
echo '{}' > "$settings"
"$launcher" --install --help
cmp "$settings" "$settings.before-preview"
echo '{"chatgpt":true}' > "$settings"
"$launcher" --install --help
grep -Fx '{}' "$settings.before-preview"
grep -Fx "Exec=\"$launcher\"" "$stage/data/applications/mnemosyne-preview.desktop"
