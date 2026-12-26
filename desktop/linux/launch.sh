#!/bin/sh
set -eu
cd -P -- "$(dirname -- "$0")"
if [ "${1:-}" = --install ]; then
    shift
    # Keep the executable in place. Quote spaces and reject desktop-entry escapes.
    case "$PWD" in
        *[!a-zA-Z0-9_./' '+-]*) echo "Move the preview to a simple path before installing." >&2; exit 1 ;;
    esac
    # Older releases reject unfamiliar settings. Keep the first pre-install copy.
    settings=${XDG_CONFIG_HOME:-"$HOME/.config"}/mnemosyne-desktop/settings.json
    if [ -f "$settings" ] && [ ! -L "$settings" ] && [ ! -e "$settings.before-preview" ]; then
        (umask 077; set -C; cat "$settings" > "$settings.before-preview")
    fi
    applications=${XDG_DATA_HOME:-"$HOME/.local/share"}/applications
    mkdir -p "$applications"
    entry=$(mktemp "$applications/.mnemosyne-XXXXXX")
    cat > "$entry" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Mnemosyne Preview
Exec="$PWD/launch.sh"
Icon=accessories-dictionary
Categories=Office;Education;
Terminal=false
DESKTOP
    mv -f "$entry" "$applications/mnemosyne-preview.desktop"
fi
exec ./target/release/mnemosyne-desktop "$@"
