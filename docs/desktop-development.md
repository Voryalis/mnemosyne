# Desktop development on CachyOS

The initial target is Linux x86_64. The following commands install stable Rust, Java 21, Maven and native graphics libraries on Arch-based distributions.

```fish
sudo pacman -S --needed rustup jdk21-openjdk maven python fontconfig ttf-dejavu wayland libxkbcommon libx11 libxcb libxrandr libxi libxcursor libxinerama libsecret
rustup toolchain install stable --profile minimal --component rustfmt --component clippy
```

Run the following in Fish from the repository checkout. Use the v0.1.1 development branch while PR #10 is under review.

```fish
set -gx JAVA_HOME /usr/lib/jvm/java-21-openjdk
fish_add_path "$JAVA_HOME/bin"

git fetch origin
and git switch feat/desktop-foundation
and begin
    test -s target/mnemosyne.jar; or mvn verify
end
and rustup run stable cargo build --workspace --release --locked --target-dir target
and ./target/release/mnemosyne-desktop
```

`rustup run stable cargo` selects the stable toolchain explicitly, even when `cargo` on PATH is a standalone executable. The build uses `target` explicitly so the launch path matches the build output.

Launch from the checkout to find the default Maven JAR, or set an absolute JAR path in Settings. Configure a numeric library ID, comma-separated group IDs or `auto`, then use Start backend and Check connection. For private reads, use an unlocked Secret Service session (for example GNOME Keyring on Hyprland). Store a read-only test key with the following command.

```sh
secret-tool store --label='MNEMOSYNE Zotero key' application mnemosyne-desktop credential zotero
```

Enter the value at the command prompt. An inherited `ZOTERO_API_KEY` takes precedence. Graphical key entry is planned for v0.2.0. `MNEMOSYNE_BACKEND_JAR`, `ZOTERO_USER_ID`, `ZOTERO_GROUP_IDS` and `MNEMOSYNE_PROXY` are launch-time fallbacks. Backend settings take effect after restarting the desktop-owned session.

Wayland requires a running compositor and working native Wayland libraries. The desktop prefers Wayland and offers `--display-backend x11` as a per-launch XWayland workaround for hover corruption observed on Hyprland. See the [reproduction and rendering investigation](wayland-rendering.md). Linux portal theme notifications depend on the installed desktop portal and user session. Windows, macOS and Linux ARM64 remain unverified.

## Verification

```sh
mvn clean verify
python3 -m pip install -r requirements-socks.txt
python3 -B -m unittest discover -s tests
rustup run stable cargo fmt --all -- --check
rustup run stable cargo clippy --workspace --all-targets --locked -- -D warnings
MNEMOSYNE_TEST_BACKEND_JAR="$PWD/target/mnemosyne.jar" rustup run stable cargo test --workspace --locked
rustup run stable cargo build --workspace --release --locked
```

Use a virtual environment for Python. The optional Rust environment variable enables a compatibility check against the built Java backend with an isolated process environment and an unreachable loopback proxy. The check uses a synthetic library ID and an empty credential environment. The remaining Rust fixtures use generated local files and shell processes.

To capture all three themes, open Overview in a fresh test profile, capture Nivoryth, press Alt+T for Aqua and again for Obsidian, and capture each with your compositor's window screenshot command. Restart once and confirm it retains the final selection.

## Distribution

Start with a native Linux binary, a desktop entry, the existing Java JAR and matching Python scripts. Resolve system Java 21 and Python 3.10+ through packages. PySocks supports optional SOCKS5 maintenance. An Arch package can declare these dependencies and install runtime resources in standard locations. Evaluate AppImage after testing the system Wayland/X11 libraries and locating the JVM. Windows and macOS need native credential-store adapters, signed packages and platform verification. Keep development tools out of runtime bundles, and advertise measured bundle size when packaging is implemented.

## Dependencies and audit

Iced 0.14 supplies the native widgets, Tiny Skia renderer, X11 and Wayland integration, and Linux theme notifications. Tokio 1 handles timed IPC and child supervision. Serde and serde_json provide typed settings and MCP frames. Tracing supplies diagnostic records. Tempfile handles atomic settings replacement and URL validates proxy endpoints. Secret Service uses the host's `secret-tool` client and OS credential service. The foundation has no local database.

RustSec `cargo audit` against advisory database `05e4504` reported no vulnerability-class advisories. It reported four unmaintained transitive packages (`ttf-parser`, `zbus_names`, `zvariant`, `zvariant_derive`) and one unsoundness warning for `lru` in the optional wgpu dependency graph. `cargo tree -i lru` and `cargo tree -i iced_wgpu` show neither in the supported Linux software-renderer build. Recheck those warnings before activating wgpu or adding another platform.
