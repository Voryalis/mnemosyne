# Desktop development on CachyOS

The initial target is Linux x86_64. The following commands install stable Rust, Java 21, Maven and native graphics libraries on Arch-based distributions.

```fish
sudo pacman -S --needed rustup jdk21-openjdk maven python fontconfig ttf-dejavu wayland libxkbcommon libxkbcommon-x11 libx11 libxcb libxrandr libxi libxcursor libxinerama libsecret
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
```

The v0.1.1 desktop preview is published. For a prebuilt Linux x86_64 archive see the [release page](https://github.com/Voryalis/mnemosyne/releases/tag/v0.1.1) and its included INSTALL.md. To build the exact released source, run the following in Fish from a clean development checkout; do not switch the separately deployed MCP checkout.

```fish
set -gx JAVA_HOME /usr/lib/jvm/java-21-openjdk
fish_add_path "$JAVA_HOME/bin"

git fetch origin
and git switch --detach v0.1.1
and begin
    test -s target/mnemosyne.jar; or mvn verify
end
and python3 -B desktop/tools/build-full-redraw.py --release --launch
```

The recommended Hyprland build uses the isolated full-redraw Tiny Skia workaround (Python 3.11+). The stock renderer reproduced black/white background corruption on Hyprland 0.57.2 at scale 1; the full-redraw build did not reproduce it in the paired workstation benchmark. See [measurements](performance.md#workstation-results--8-december-2026). The builder selects stable Rust explicitly and retains the original registry sources and lockfile. Relaunch the corrected build using `./target/release/mnemosyne-desktop --display-backend wayland` from the checkout. The release builder places the corrected executable in the standard release directory. For comparisons use `cargo build --workspace --release --locked --target-dir target/stock`; plain Cargo does not include the workaround and must not overwrite the release executable.

## First launch on the development branch

The published v0.1.1 archive has its own INSTALL.md. On the development branch, a release binary under `target/release` finds `target/mnemosyne.jar` relative to the executable from any launch directory.

1. Choose **Set up Zotero**. Verify the absolute path under **Local backend**. On a fresh profile choose **Review path and automatic discovery**. If library IDs are already configured, choose **Review this path**.
2. In Settings, keep `auto` to discover personal and group libraries with a key, or specify the IDs you want. Enter a proxy only if needed. Choose **Save settings**, then **Setup**.
3. Configure the key for automatic discovery or private reads. Start the backend and check Zotero before opening Libraries. A single readable library is selected automatically.

Saved paths continue to work. A profile relying only on the launch directory now needs one explicit path approval. If the bundle moves, review the new location and save it. A missing JAR can be checked again with **Rescan** after it is restored.

For private reads, start and unlock Linux Secret Service, such as GNOME Keyring on Hyprland. Create or review a Zotero API key, enter it in the masked field, and explicitly save it. The same action replaces the desktop entry. Remove stored key requires a second confirmation. Use **Start backend**, then **Check Zotero**, then **Open libraries**. Restart the owned session after changing credentials or backend settings. [Zotero key management](https://www.zotero.org/settings/keys)

An inherited `ZOTERO_API_KEY` takes precedence. `MNEMOSYNE_BACKEND_JAR`, `ZOTERO_USER_ID`, `ZOTERO_GROUP_IDS` and `MNEMOSYNE_PROXY` remain supported as launch-time fallbacks.

Wayland requires a running compositor and working native Wayland libraries. The full-redraw build is preferred for the affected Hyprland configuration. The desktop also offers `--display-backend x11` as a per-launch XWayland workaround. See the [reproduction and rendering investigation](wayland-rendering.md). Linux portal theme notifications depend on the installed desktop portal and user session. Windows, macOS and Linux ARM64 remain unverified.

## Verification

```sh
mvn clean verify
python3 -m pip install -r requirements-socks.txt
python3 -B -m unittest discover -s tests
rustup run stable cargo fmt --all -- --check
rustup run stable cargo clippy --workspace --all-targets --locked -- -D warnings
MNEMOSYNE_TEST_BACKEND_JAR="$PWD/target/mnemosyne.jar" rustup run stable cargo test --workspace --locked
python3 -B desktop/tools/build-full-redraw.py --release --test
```

Use a virtual environment for Python. The optional Rust environment variable checks the built Java backend's MCP handshake, read-only tool metadata, and discovery failure handling in an isolated process environment. The check uses a synthetic library ID, an empty credential environment, and an unreachable loopback proxy. The remaining Rust fixtures use generated local files and shell processes.

On Linux, use the following smoke test after building the release binary. Install Xvfb and xdotool first. The script starts its own X11 display, writes a temporary profile, and uses a synthetic MCP subprocess. It launches a copy of the binary outside the bundle with a competing JAR in the working directory. Fresh and inherited library settings exercise initial approval. It also checks that a rejected settings write keeps the previously approved JAR, that Alt+B leaves the focused path unchanged, and that a successful save activates the new path for the next start. Two windows sharing the profile verify that theme and backend saves preserve each other's changes. The test also exercises reverse Tab and Space to save from a 520 × 400 window.

```fish
python3 -B desktop/tools/check-settings-approval-x11.py ./target/release/mnemosyne-desktop
```

To capture all three themes, open Overview in a fresh test profile, capture Nivoryth, press Alt+T for Aqua and again for Obsidian, and capture each with your compositor's window screenshot command. Restart once and confirm it retains the final selection.

## Distribution

Start with a native Linux binary, a desktop entry, the existing Java JAR and matching Python scripts. Resolve system Java 21 and Python 3.10+ through packages. PySocks supports optional SOCKS5 maintenance. An Arch package can declare these dependencies and install runtime resources in standard locations. Evaluate AppImage after testing the system Wayland/X11 libraries and locating the JVM. Windows and macOS need native credential-store adapters, signed packages and platform verification. Keep development tools out of runtime bundles, and advertise measured bundle size when packaging is implemented.

## Dependencies and audit

Iced 0.14 supplies the native widgets, Tiny Skia renderer, X11 and Wayland integration, and Linux theme notifications. Tokio 1 handles timed IPC and child supervision. Serde and serde_json provide typed settings and MCP frames. Tracing supplies diagnostic records. Tempfile handles atomic settings replacement and URL validates proxy endpoints. Secret Service uses the host's `secret-tool` client and OS credential service. The foundation has no local database.

RustSec `cargo audit` against advisory database `05e4504` reported no vulnerability-class advisories. It reported four unmaintained transitive packages (`ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`) and one unsoundness warning for `lru` in the optional wgpu dependency graph. `cargo tree -i lru` and `cargo tree -i iced_wgpu` show neither in the supported Linux software-renderer build. Recheck those warnings before activating wgpu or adding another platform.

### Proposed development desktop entry

A local desktop entry can launch a specific development checkout with its own working directory.

```ini
[Desktop Entry]
Type=Application
Name=MNEMOSYNE Desktop
Exec="/absolute/path/to/mnemosyne/target/release/mnemosyne-desktop" --display-backend wayland
Path=/absolute/path/to/mnemosyne
Terminal=false
Categories=Education;Science;
```

Use the absolute path to the reviewed checkout. Keep secrets in Secret Service or the private launch environment. The proposal uses the corrected Hyprland development build and its checkout JAR; build the executable with the full-redraw builder first. A packaged installer remains future work.

## Developer acceptance checklist

- In Hyprland compare native Wayland `--display-backend wayland` and the temporary XWayland workaround `--display-backend x11`. Hover the sidebar, toolbar, theme dropdown and fields, then scroll Setup. Repeat at the actual fractional scale and tiled width. [Rendering protocol](wayland-rendering.md)
- Tile wide and narrow, verify label and toolbar fit across the 900 and 1200 logical-pixel edges, then navigate and edit a long path using the keyboard. Switch through all three themes and restart to check persistence.
- On a disposable desktop profile, review a proposed JAR path and automatic routes. Confirm each stays a draft until saved.
- Test save, replace and removal with a synthetic credential in a separate test login or an isolated D-Bus Secret Service session. A temporary desktop configuration directory still uses the shared MNEMOSYNE keyring entry in the current login session. Restart the owned backend after credential changes.
- Start the reviewed read-only backend, check connectivity, select a readable library, page through collections and references, and try a search, reference details and a duplicate scan. Cancel an outstanding read and verify only the desktop-owned session closes.


## Workstation acceptance and UX follow-up — 8 December 2026

The project owner reported that everything works in the corrected desktop release candidate, but finds the current interface uncomfortable to use. The owner considers the interface acceptable for the v0.1.1 foundation milestone, not a satisfactory long-term design. This is general operator acceptance feedback, not item-by-item evidence for every test in the checklist above.

Prioritize a desktop UX review after v0.1.1, before expanding the interface substantially. Review navigation, information hierarchy, interaction flow, layout density and the number of steps required for routine research tasks as candidate areas of investigation; the owner has not yet identified specific design defects or approved a replacement design. Preserve working functionality and rendering correctness during redesign. Do not treat functional acceptance as design approval.
