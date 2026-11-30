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
