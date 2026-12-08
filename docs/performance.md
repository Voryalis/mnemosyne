# Native desktop performance

The engineering targets for an optimized build on the primary Linux workstation are idle GUI RSS ≤80 MB, cold startup ≤1 second, and idle CPU ≤1% of one logical CPU. Interactive rendering should target 60 FPS on supported displays. Measure every process separately before adding combined totals.

## Renderer

The Iced build uses Tiny Skia over native software presentation on X11 and Wayland. Its gradients, line icons and compact static tables fit the software renderer without graphics-driver initialization. The hardware option uses wgpu, a GPU device and a larger runtime dependency stack, which may become a better fit once paginated document rendering is measured. This milestone evaluates the options by feature footprint and measures Tiny Skia. Comparative timing remains open.

Idle frames are event-driven. The application opens a window before it starts Java, and it starts Java only on request. Desktop Tokio uses one worker and at most two transient blocking threads for filesystem operations. The only periodic desktop health check runs while an owned session is ready. System theme changes arrive as events.

## Reproduce on Linux

1. Build with `cargo build --workspace --release --locked`. Record CPU, architecture, distribution, compositor, resolution, scaling and selected renderer.
2. On X11, install `xdotool` and run `python3 desktop/tools/measure-x11.py ./target/release/mnemosyne-desktop` for first and warm mapping times, RSS, PSS and idle CPU in an isolated profile. For manual probing, run `./target/release/mnemosyne-desktop &` and save its PID. Measure process launch to first mapped window on X11, or to first compositor frame with the compositor profiler on Wayland. Report several first launches and warm repeats separately. State whether the filesystem cache was cleared.
3. Run `grep -E '^(Rss|Pss):' /proc/$PID/smaps_rollup` and `pidstat -p "$PID" 1 30`. Report RSS, PSS, average CPU and the sample duration after the window settles. Check the process tree using `pstree -p "$PID"`.
4. Start a desktop-owned backend with a synthetic isolated configuration. Measure the Java child the same way. For Python, run a standalone disposable-group maintenance preview and capture the worker while it is active. Repeat separately for an optional test tunnel. Sum PSS across sampled processes for combined proportional memory.
5. Profile window resize, theme switching, scrolling and search or discovery as those operations exist. On Wayland use the compositor's frame timing tool; Use X11 window enumeration for mapping time and a separate frame profiler for rendering. Record 95th-percentile time and missed frames where the capture tool exposes them.

The release build has no embedded browser. Capture data from an isolated profile with synthetic or no library credentials.

## Observed baseline

Measured on 30 November 2026 with an optimized x86_64 build on Debian 13, an Intel Xeon Platinum 8573C host and a two-CPU container quota. Xvfb ran at 1440 × 960 with 1× scaling and Tiny Skia. The first launch used a fresh profile with OS file caches intact.

| Measurement | Observed |
| --- | --- |
| First visible window / three warm launches | 57 ms / 63, 49 and 49 ms |
| GUI idle resident / proportional memory | 16,336 KiB / 13,854 KiB |
| GUI idle CPU | 0.00% of one logical CPU at 10-second sampling resolution |
| GUI with local Java session resident / proportional memory | 16,620 KiB / 14,116 KiB |
| Java 21 child resident / proportional memory | 124,400 KiB / 122,955 KiB |
| Combined GUI + Java resident / proportional memory | 141,020 KiB / 137,071 KiB |
| Optimized GUI executable | Approximately 17 MiB, excluding backend and runtimes |

All three themes switched in the same window. Restarting after choosing Obsidian restored the same appearance, and the real Java backend reported v0.1.0 before it shut down on request. The benchmark used a synthetic library ID and an unreachable loopback proxy. Python and tunnel processes were inactive. Frame time, cold disk startup, compositor behavior and primary-workstation targets remain to be measured on CachyOS or Hyprland.

## Sprint measurements

The optimized sprint build was measured on the same Debian 13 Xvfb environment with Tiny Skia. `desktop/tools/measure-x11.py` used a fresh profile, an explicit X11 launch, visible-window polling, and a 30-second idle interval. The kernel filesystem caches stayed intact. A separate GUI run started the Java backend with a synthetic route and an unreachable loopback proxy, sampled both processes, then stopped the owned session.

| Measurement | Observed |
| --- | --- |
| First window mapping / three subsequent starts | 115 ms / 46, 39 and 33 ms |
| Idle GUI RSS / PSS | 16,604 / 9,546 KiB |
| Idle GUI CPU | 0.00% of one logical CPU over 30 seconds |
| GUI RSS / PSS with the owned Java session | 16,924 / 14,406 KiB |
| Java 21 backend RSS / PSS | 121,436 / 119,974 KiB |

The GUI exercised bounded discovery and research with synthetic responses, including cancellation while waiting for a response. The fixture validates responsiveness and process cleanup qualitatively. These results leave live network latency, compositor frame pacing, and CachyOS RSS to local verification.


## Paired desktop measurements

The optimized baseline (`ae152fb`) and follow-up (`7230684`) ran in fresh profiles on the same Debian 13 host. Xvfb measured a 1440 × 960 output at 1×. Sway 1.10.1 with wlroots and Pixman measured an 800 × 900 physical output at 1.25× (640 × 720 logical). The X11 timer stopped at window mapping. The Wayland timer stopped at the first full-size buffer submission in the protocol trace. Each idle CPU sample lasted 20 seconds with Java stopped. OS page caches stayed intact.

| Measurement | Baseline | Follow-up |
| --- | ---: | ---: |
| X11 idle desktop RSS | 16,652 KiB | 16,840 KiB |
| Fractional Wayland idle desktop RSS | 18,572 KiB | 18,808 KiB |
| X11 first mapping / three repeats | 163 ms / 51, 42, 45 ms | 41 ms / 50, 43, 42 ms |
| Wayland first full-size buffer / three repeats | 420 ms / 52, 41, 41 ms | 417 ms / 84, 62, 41 ms |
| Fractional Wayland idle CPU | 0.05% | 0.00% |

These are single paired measurements and include launcher and polling overhead. A separate X11 sample settled at 17,040 KiB RSS for the desktop and 121,292 KiB RSS for its owned Java process. That sample used a synthetic route and an unreachable loopback proxy.


## Full-redraw workstation comparison

Close existing desktop windows; leave the independently deployed MCP tunnel untouched. Build both executables from the same clean desktop checkout and run the paired probe in Hyprland:

```fish
rustup run stable cargo build --workspace --release --locked --target-dir target/stock
and python3 -B desktop/tools/build-full-redraw.py
and python3 -B desktop/tools/compare-renderers.py
```

The probe launches one native Wayland desktop at a time with an isolated configuration directory. Leave the backend stopped and do not change credentials. Select the same theme and window geometry for both runs; follow the idle and interactive sampling prompts. The result is saved to `target/renderer-comparison.json`. Keep the hover and theme-switch sequence comparable. CPU is expressed as a percentage of one logical CPU; RSS and PSS are in KiB. It records the operator's observation of corruption, not an automated pixel comparison. Repeat if geometry differs. This does not measure FPS, startup latency or attest the executable revisions. Use the existing rendering capture protocol for quantitative pixel verification.


### Workstation results — 8 December 2026

Operator-supplied paired probe output at checkout `2b45cea920b5b02590d63e4f4dd3e83f227f4f3b`: CachyOS x86_64, Intel Core i5-1335U, Hyprland 0.57.2, native Wayland, tiled 936 × 1024 logical window on eDP-1 at scale 1. Geometry matched. Java was intended to remain stopped under the probe instructions.

| Metric | Stock | Full redraw |
| --- | ---: | ---: |
| Idle sample duration (s) | 20.03 | 20.02 |
| Idle CPU (% of one logical CPU) | 0.05 | 0.10 |
| Idle RSS (KiB) | 25,696 | 25,044 |
| Idle PSS (KiB) | 17,664 | 17,102 |
| Interaction sample duration (s) | 20.03 | 20.02 |
| Interactive CPU (% of one logical CPU) | 9.89 | 15.19 |
| Interactive end RSS (KiB) | 25,772 | 25,488 |
| Interactive end PSS (KiB) | 17,740 | 17,483 |
| Operator observed artifacts | Yes | No |

Both meet the idle CPU and memory targets in this sample. Full redraw increases measured interactive CPU by 5.30 percentage points (53.6% relative). Prefer the corrected full-redraw build for native Hyprland use. This single paired sample uses manual interactions; it does not establish FPS, cold startup, pixel-exact rendering, executable revision attestation, statistical reproducibility or performance on other compositors. The reproduction at 1× shows fractional scaling is not necessary for the reported corruption. Keep stock as a control until a narrower renderer fix is independently verified.
