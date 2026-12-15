# Native desktop UI review

The draft shortens first launch and keeps the selected library identifiable in narrow windows. The comparison uses the v0.1.1 tag and the current branch. Both display 0.1.1 in the status bar until the release version changes.

## Finding a reference

The released picker displayed only the library alias. An early draft added names but pushed group IDs out of view when a name was long. The picker now measures each label, reserves space for the ID and shows the full selected name underneath when needed. This keeps groups with the same name distinguishable.

| v0.1.1 | Draft |
| --- | --- |
| ![Research with alias-only picker and Search below the query](screenshots/research-v0.1.1.png) | ![Research with a visible group ID and pagination above the results](screenshots/research-draft.png) |

Both views show the same synthetic transport query at 640 × 720 in Nivoryth. Search sits beside the field. Page controls appear above and below lists so the next page is accessible from either end. A reference has a single Back action.

## Starting a session

On a fresh profile the first action is **Set up Zotero**. After approval, the action changes to **Start backend**, **Check Zotero** and **Open libraries** as the session progresses. Errors appear near the action that needs attention. Discovery selects the only readable library automatically. When more than one is readable, it keeps a previously selected library only if access is still available.

| v0.1.1 | Draft |
| --- | --- |
| ![Overview with status above connection setup](screenshots/overview-v0.1.1.png) | ![Overview with Set up Zotero above status and shorter sidebar labels](screenshots/overview-draft.png) |

These views show the disconnected state at 960 × 720 in Aqua Graphite. At this width the old sidebar clipped “Backups and recovery”. The short labels **Backups** and **Setup** leave the full titles on the pages. The toolbar uses a flat surface. Inactive icons use secondary text color and the selected row retains its accent. See the [design system](design-system.md) for sizing.

## Verification

- Compared Overview and Research at 640, 960 and 1280 logical pixels wide, each 720 high, in Nivoryth, Aqua Graphite and Obsidian Graphite. The images came from the Iced widget tree and Tiny Skia renderer offscreen at 1×. At 520 × 400 the selected ID stayed visible with the sidebar expanded. The collapsed view also showed search focus.
- Exercised a disposable profile with the Linux archive layout and a second JAR in the launch directory. The bundled path appeared first. Review filled the draft, and only Save settings approved it. A synthetic read-only MCP process supplied libraries and references. The released JAR handshake was tested separately.
- Exercised collection browsing, reference listing, search, next and previous pages, Details, Back, library switching, theme persistence and session shutdown. Switching libraries cleared the previous results. The offscreen check used button clicks and application messages for text entry, focus and library selection.
- The [X11 regression script](../desktop/tools/check-settings-approval-x11.py) covers first launch, inherited routes, rejected and successful saves, two windows sharing settings and keyboard activation of Save at minimum size. See [desktop development](desktop-development.md#verification) for the commands.

## Workstation review

The owner reported that the v0.1.1 interface was uncomfortable. Review the revised setup and research flow on CachyOS with Hyprland before changing the navigation structure or publishing a build. Repeat native Wayland and XWayland checks for scaling, scrolling, focus, hover redraw and theme switching. Compare idle CPU and memory against the [workstation baseline](performance.md). Offscreen captures cannot establish compositor behavior or workstation performance.

Review method adapted from [Unslop](https://github.com/heydamir/unslop/tree/main/skills/unslop) by Damir Sokolovsky ([@heydamir](https://x.com/heydamir)), CC BY 4.0, for a native Rust/Iced application.
