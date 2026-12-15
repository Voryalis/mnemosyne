# Mnemosyne desktop v0.1.2 · Linux preview

## Getting started

Overview now shows the next action. Review the bundled Java backend once, save the path in Settings and connect to Zotero. With one readable library, the desktop selects it automatically. If your groups share a name, their IDs stay visible even in narrow windows.

In Research, use **Ctrl+F** to search and **Back** to return from a reference. Page controls appear above and below the results. Setup and Backups have shorter sidebar labels.

## Installation and upgrades

Download [mnemosyne-0.1.2-linux-x86_64.tar.gz](https://github.com/Voryalis/mnemosyne/releases/download/v0.1.2/mnemosyne-0.1.2-linux-x86_64.tar.gz) and [its checksum](https://github.com/Voryalis/mnemosyne/releases/download/v0.1.2/mnemosyne-0.1.2-linux-x86_64.tar.gz.sha256). In the directory containing both files, run

```sh
sha256sum -c mnemosyne-0.1.2-linux-x86_64.tar.gz.sha256 &&
tar -xzf mnemosyne-0.1.2-linux-x86_64.tar.gz &&
cd mnemosyne-0.1.2-linux-x86_64 &&
./launch.sh --display-backend wayland
```

For XWayland or X11 use `./launch.sh --display-backend x11`. The archive includes `INSTALL.md` with dependencies and setup instructions. The desktop targets Linux x86_64 and requires glibc 2.39 or newer and native display libraries. Java 21 is required to start the backend.

Keep the previous folder until you verify the new connection. Existing approved paths stay active. If you relied on the launch directory alone, approve the JAR in Setup once. To use the bundled copy, select its full path and choose **Save settings**. The regular launcher uses the normal desktop profile. PR test profiles are separate, but the Linux Secret Service entry is shared.

The desktop stays read-only. The Java backend remains at v0.1.0. No update to a separately deployed MCP server is needed.

## Test coverage

[PR #11](https://github.com/Voryalis/mnemosyne/pull/11) includes the before-and-after views and performance measurements for the development build. The owner reported no issues on Hyprland. The development build met both idle targets. Hosted tests covered X11, Wayland and XWayland, backend approval, theme persistence and fractional redraw. One hosted native launch exceeded one second. [All 24 follow-up launches](https://github.com/Voryalis/mnemosyne/actions/runs/49555746346) stayed below one second with the executable uncached. Cold startup and physical display FPS on the workstation remain unverified.
