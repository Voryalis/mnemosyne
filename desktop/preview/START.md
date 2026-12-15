# Mnemosyne PR #11 · Linux x86_64

This is the development build at ce5be46. The status bar still says 0.1.1. The Linux binary is built on Ubuntu 24.04 for broader glibc compatibility. The preview includes the corrected full-redraw desktop and Java backend. No Git checkout, Rust or Maven is needed.

1. Extract the archive into a new directory. Open a terminal in the extracted folder.
2. Run `./test.sh` with Python 3 under Hyprland, Sway or X11. Leave the window idle for 21 seconds. The launcher reports process memory, CPU and, when supported, time to a mapped window. It saves a small performance JSON next to this file and keeps the desktop open. There is no automatic upload.
3. Use **Set up Zotero** and approve the bundled `target/mnemosyne.jar` before connecting. Java 21 is required to start the backend. A test run uses temporary settings that disappear when you close the window.

For a separate persistent test profile without timing, use `./test.sh --launch`. To try XWayland use `./test.sh --launch --display-backend x11`. Its settings live under the user's state directory in `mnemosyne-preview/ce5be46`. Neither mode uses your main desktop settings file. **Linux Secret Service is shared.** Saving or removing a key changes the shared entry. Leave credentials and the backend untouched during timing.

On CachyOS, the native dependencies are Wayland or X11, fontconfig, ttf-dejavu, libxkbcommon, libxkbcommon-x11, libx11, libxcb, libxrandr, libxi, libxcursor and libxinerama. Key management requires libsecret and an unlocked keyring. X11 map timing also uses xdotool.

Targets are 80 MB resident memory and 1% of one logical CPU while idle. Mapping time includes compositor polling and does not establish a cold disk start or frame rate. Each run samples the GUI only. If timing is interrupted, close the preview and start again.
