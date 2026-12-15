#!/bin/sh
set -eu
source_dir="$1"
dest="$2"
rev="$(git -C "$source_dir" rev-parse HEAD)"
test "$rev" = "95c4d4feb0ef84aa0f57e7e93b4bdb403b4c852f"
test "$(uname -m)" = x86_64
mkdir -p "$dest/target/release"
install -m755 "$source_dir/target/release/mnemosyne-desktop" "$dest/target/release/"
install -m644 "$source_dir/target/mnemosyne.jar" "$dest/target/"
install -m755 desktop/preview/test.sh "$dest/"
install -m644 desktop/preview/performance.py desktop/preview/START.md "$source_dir/LICENSE" "$dest/"
printf '%s\n' "$rev" > "$dest/SOURCE"
cd "$dest"
sha256sum SOURCE performance.py test.sh target/release/mnemosyne-desktop target/mnemosyne.jar > SHA256SUMS
./test.sh --launch --help
