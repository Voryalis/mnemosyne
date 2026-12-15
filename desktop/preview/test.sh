#!/bin/sh
set -eu
cd "$(dirname "$0")"
sha256sum --quiet -c SHA256SUMS
umask 077
export XDG_CONFIG_HOME="${XDG_STATE_HOME:-$HOME/.local/state}/mnemosyne-preview/95c4d4f"
mkdir -p "$XDG_CONFIG_HOME"
unset MNEMOSYNE_BACKEND_JAR MNEMOSYNE_PROXY ZOTERO_GROUP_IDS ZOTERO_USER_ID ZOTERO_API_KEY
case "${1:-}" in
    --launch) shift
        exec ./target/release/mnemosyne-desktop "$@" ;;
    --help|-h)
        echo "Run ./test.sh to measure a fresh window, or ./test.sh --launch [--display-backend wayland|x11] to start without measurement."
        exit 0 ;;
    "") exec python3 -B performance.py ;;
    *) echo "Use ./test.sh --help for options." >&2
        exit 2 ;;
esac
