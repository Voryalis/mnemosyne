# Wayland hover rendering investigation

A Hyprland user observed background corruption while hovering desktop controls with the default Tiny Skia renderer. Aqua Graphite made the corruption easiest to see. The same binary rendered correctly under XWayland on that system.

## Reproduce and compare

1. In a Hyprland session, build the desktop and open it using native Wayland. Keep the Java session stopped so the screen stays static during the check.
2. In Settings choose **Aqua Graphite**, return to Overview, and move the pointer repeatedly between the toolbar buttons, sidebar entries and empty workspace. Compare the screen with the pointer in empty workspace before and after the sequence. Repeat in Nivoryth and Obsidian Graphite.
3. Repeat under XWayland at the same window size. For a useful Hyprland comparison, record the compositor version, output scale, tiled or floating mode, and whether resizing clears the corruption. Try both integer and fractional scaling if available.

```sh
./target/release/mnemosyne-desktop --display-backend wayland
./target/release/mnemosyne-desktop --display-backend x11
```

Run one command at a time. The X11 option selects XWayland in a Wayland session with an available XWayland display. It applies to that launch. The default `auto` keeps Winit's Wayland-first display selection.

The original temporary workaround is also available. Removing both variables covers sessions using a pre-opened Wayland socket.

```sh
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET ./target/release/mnemosyne-desktop
```

To inspect the native submission path, repeat the hover sequence in a disconnected test profile with `env WAYLAND_DEBUG=1 ./target/release/mnemosyne-desktop --display-backend wayland 2>wayland.log`. Match the main `wl_surface` from `xdg_wm_base.get_xdg_surface` and look for its buffer attachments, `damage_buffer` and commits. Subsurface traces may include client-side decorations and the pointer. Capture the before-and-after pixels separately because the trace records protocol requests rather than image contents.


### Capture the workstation comparison

Install `grim` and ImageMagick for timed captures. Use a disconnected test profile and leave the backend stopped. In Fish, start the native client from the checkout.

```fish
set -l mn_profile (mktemp -d)
test -d "$mn_profile"
and env -u ZOTERO_API_KEY -u ZOTERO_USER_ID -u ZOTERO_GROUP_IDS \
    XDG_CONFIG_HOME="$mn_profile" ./target/release/mnemosyne-desktop --display-backend wayland
```

Choose Aqua Graphite in Settings and open Overview. From another terminal, run the probe with a fresh output directory and follow its printed prompts. It captures the focused window before hover, while hovered, and after the pointer returns to the same location. Keep geometry and scale fixed for each run. The probe discards the run if either changes or the captured images have different pixel dimensions.

```fish
python3 -B desktop/tools/hover-probe.py /tmp/mnemosyne-hyprland-wayland --hyprland wayland
```

Close the native client. In the first terminal, launch the same profile through XWayland. Keep the theme, dimensions, and pointer sequence the same.

```fish
test -d "$mn_profile"
and env -u ZOTERO_API_KEY -u ZOTERO_USER_ID -u ZOTERO_GROUP_IDS \
    XDG_CONFIG_HOME="$mn_profile" ./target/release/mnemosyne-desktop --display-backend x11
```

```fish
python3 -B desktop/tools/hover-probe.py /tmp/mnemosyne-hyprland-x11 --hyprland x11
```

Each output directory contains three PNGs and a `results.json` with the compositor version, logical size, captured pixel size, output scale, window mode, and changed pixel counts at 1% tolerance. Review the images before sharing them. Repeat with fresh output directories for tiled and floating modes and for each affected scale. Use the protocol trace above if the Wayland capture shows corruption.

A cloud attempt with signed Arch Hyprland 0.57.2 packages reached the nested Wayland registry under headless Sway. Hyprland exited at `CBackend::create() failed!` before creating a client session. The environment exposed no DRM device, and the headless parent offered no Linux dmabuf global. This attempt produced no Hyprland application frames.

## Findings

- Iced 0.14, `iced_tiny_skia` 0.14.1 and Softbuffer 0.4.8 are the locked stack. Tiny Skia uses buffer age and previous layer lists to decide what to clear and redraw into the current buffer. Softbuffer's Wayland `present()` attaches the shared-memory buffer and marks the entire buffer damaged. Weston traces showed repeated full-size `damage_buffer` calls during the hover sequence. A full compositor damage request can therefore carry pixels that the client kept from an earlier redraw.
- The earlier Iced button-hover presentation defect involved skipping presentation when buffer damage was empty. This build already calls `present()` even in that case. Current upstream reports about text damage, application-driven zoom, and overlay clipping are useful comparisons, with different reproduction conditions. [Iced #3032](https://github.com/iced-rs/iced/pull/3032) · [Iced #3486](https://github.com/iced-rs/iced/pull/3486) · [Iced #3531](https://github.com/iced-rs/iced/pull/3531) · [Iced #3351](https://github.com/iced-rs/iced/issues/3351)
- The desktop now caches unchanged canvas icon geometry and refreshes the cache on glyph, color or size changes. Tiny Skia can skip unchanged geometry during a hover repaint. The toolbar gradients, control styles and all three palettes retain their original design.

## Controlled comparison

In a 1060 × 702 Aqua Graphite window at 1× scale, nested Weston 14.0.2 presented native Wayland frames via Pixman. The X11 control ran directly on Xvfb. For each capture, the pointer started and ended in the same empty workspace position after eight passes between the sidebar and toolbar. The hover capture confirmed that both display paths received input.

| Display path | Pixels different after pointer returned, before → after | GUI RSS, before → after |
| --- | ---: | ---: |
| Native Wayland on nested Weston | 120 → 0 | 19,384 → 19,324 KiB |
| X11 on Xvfb | 0 → 0 | 16,652 → 16,620 KiB |

The 120 residual pixels were small color differences around icon strokes. The cache eliminated those differences in this test. The larger Hyprland background corruption and the roles of Hyprland's compositor path and fractional scaling still need an on-system retest. RSS samples include the GUI only.

The desktop retains Tiny Skia on both display backends. Consider a wgpu experiment if the Hyprland reproduction persists and needs a renderer comparison. Audit the active dependency graph, including the previously flagged optional `lru` dependency, and compare settled GUI RSS, PSS and startup on the same hardware before considering a renderer change. [Dependency notes](desktop-development.md#dependencies-and-audit)

## Sprint interaction probe

`desktop/tools/hover-probe.py` captures a parked baseline, toolbar and sidebar hover transitions, input hover, theme dropdown open and close, and environment scrolling followed by a return to the top. Use a disconnected synthetic profile, a 640 × 720 logical window, collapsed navigation, and the numeric X11 window ID from `xwininfo` in place of the example ID. For a native Wayland client under nested Weston, target the outer Weston's X11 window. The harness uses xdotool and ImageMagick.

```sh
python3 -B desktop/tools/hover-probe.py 0x3800001 /tmp/mnemosyne-hover --scale 1
```

For a self-contained X11 run, install Xvfb alongside xdotool and ImageMagick. The binary mode creates a temporary profile, starts an isolated X11 window, and saves the compared frames in the supplied directory.

```fish
python3 -B desktop/tools/hover-probe.py /tmp/mnemosyne-hover-aqua --binary ./target/release/mnemosyne-desktop --theme aqua-graphite --scale 1.25
```

The sprint exercised all three themes at X11 1× and 1.25×, native Wayland under nested Weston at 1× and 2×, and XWayland under nested Weston at 1×. Exact comparison found residual edge pixels after interaction. At ImageMagick's 1% tolerance, at most 14 pixels remained in any compared frame, with the largest residual in X11 1.25× scroll cases. On native Weston, hover and closed-menu comparisons returned to baseline in all six theme and scale pairs. The XWayland sample had at most five edge pixels above the 1% tolerance. The probe rejects cropped frames while the nested window is settling. The Wayland traces showed full buffer damage requests and reused shared-memory buffers. This continued to support a distinction between client-side incremental rasterization and compositor-side presentation. The broad reported Hyprland corruption remains a local reproduction requirement. The sprint's evidence supports keeping Tiny Skia and the explicit XWayland workaround.

The keyboard shortcut layer introduced a separate X11 scroll artifact at 1.25×. In a paired Aqua Graphite run at 640 × 720 logical pixels, the stack-based shortcut implementation left 732 pixels above the 1% threshold after scrolling Setup back to the top, with 718 in a single row below the toolbar. Routing shortcuts through a widget that delegates drawing directly reduced the count to 14, matching the original build before the shortcut layer. The hover and menu counts remained unchanged in this comparison. The X11 and nested Wayland settings tests verified that shortcuts still work while the path input has focus.

## Fractional X11 scroll residue

A separate Xvfb reproduction at 1.25× showed a thin strip near the bottom of Setup after scrolling back to the top. In Aqua Graphite the stock build and `f4bfbe3` each left 741 pixels above the 1% threshold. Of those, 727 came from row 863 and matched the scrolled frame exactly. The stock Aqua Graphite build at 1× left zero pixels above the threshold.

Temporary builds of `iced_tiny_skia` 0.14.1 isolated the behavior while holding the desktop source, theme, scale and Xvfb fixture constant:

| Renderer experiment | Aqua Graphite scroll pixels above 1% after return |
| --- | ---: |
| Stock incremental damage | 741 |
| Expand each logical damage rectangle by one before grouping | 729 |
| Use the full bounds of each changed layer | 1,531 |
| Round the physical damage rectangle outward before clearing and drawing | 0 |
| Redraw the full surface at every presentation | 0 |

The outward-rounding experiment floors the scaled left and top edges and ceils the scaled right and bottom edges in `Renderer::draw`. It keeps the incremental region and leaves individual layer clipping in place. The first run still had 1,940 exactly different pixels after returning to the top, all within the 1% tolerance. Full redraw returned the same pixels exactly in that run. In a separate paired run across all three themes, the stock build left 741 scroll pixels above the 1% threshold in each theme and the outward-rounded build left zero in each. The outward-rounded build also returned to the hover baseline at that tolerance in a real tiled Sway capture at 1.25×, using synthetic Hyprland metadata to drive the probe. These experiments implicate fractional damage boundaries in the X11 fixture. The app still ships the stock renderer. The reported native Hyprland hover corruption requires its own capture.

## Fractional native Wayland comparison

Sway 1.10.1 with wlroots 0.18.2 ran on an isolated headless output with Pixman. A 640 × 720 logical window produced 800 × 900 buffers at 1.25× and 960 × 1080 at 1.5×. The Wayland trace recorded preferred-scale values of 150 and 180, in units of 1/120, and full-size buffer damage submissions. The probe used a Wayland virtual pointer for toolbar and sidebar hover, theme dropdown interaction, and Setup scrolling. A screencopy capture came from the compositor.

Nivoryth, Aqua Graphite and Obsidian Graphite all showed distinct hover, open-menu and scrolled frames. Every parked frame after hover, menu close, or scrolling back to the top returned to its baseline at a 1% pixel tolerance across both scales. Sway headless exercises native fractional buffer negotiation and software composition. The Hyprland compositor path on the affected workstation remains an open verification item.


## Hyprland full-redraw workaround (8 December 2026)

A workstation recording showed large stale background regions following theme changes and other interactions. The initial display was reported to render correctly. The operator subsequently reported "fixed" after trying the isolated full-redraw build; detailed capture, scale, and performance measurements are still pending.

The diagnostic builder copies the exact locked Tiny Skia 0.14.1 registry source into a temporary workspace and substitutes zero for the compositor's buffer age. This selects the existing full-viewport redraw path on every presentation. It does not modify the registry cache, the original lockfile, the regular desktop executable, or the live MCP deployment. It verifies that dependency resolution changes only the renderer source and checksum. Python 3.11 or newer is required.

From this branch, build and launch the workaround:

```fish
python3 -B desktop/tools/build-full-redraw.py --launch
```

To launch again without rebuilding:

```fish
./target/full-redraw/release/mnemosyne-desktop --display-backend wayland
```

The standard Cargo build remains the incremental-rendering control. Compare the same native Hyprland viewport, theme sequence, hover and scroll captures, and settled CPU/RSS for both executables before deciding whether to adopt a renderer patch in the normal distribution. Do not treat this workaround as proof of the specific underlying buffer-age or damage calculation defect.

### Release build integration

The supported desktop release command is `python3 -B desktop/tools/build-full-redraw.py --release --test`. It builds the patched renderer into `target/release/mnemosyne-desktop` and optionally runs patched workspace tests. Hosted desktop CI uses this entrypoint and runs the existing Xvfb settings smoke test against its output. The original diagnostic target remains available without `--release`. Plain Cargo still resolves the stock renderer; use `--target-dir target/stock` when building a comparison executable. This avoids overwriting the corrected release binary. The original dependency sources and committed lockfile remain untouched. Native Hyprland functional acceptance and release CI results must be checked before merging.
