# Desktop design system

Nivoryth is the initial default. Its glacial-midnight palette uses navy surfaces, steel-blue panels and icy accents. Aqua Graphite uses light metallic surfaces. Obsidian Graphite uses dark monochromatic surfaces and muted blue selection. The optional Follow system setting maps light to Aqua Graphite and dark to Obsidian Graphite. If no preference is available, it uses Nivoryth. Manual selections stay in effect regardless of system changes.

The source of truth is `desktop/src/theme.rs`. The Nivoryth palette preserves the supplied background, sidebar, panel, control, separator, selection, text and semantic-color tokens. An additional stronger control outline supports identification and focus. Text contrast tests require at least 4.5:1 for normal text and state labels in representative uses. Focus accents are tested against controls at 3:1. Aqua and Obsidian selection colors were darkened for readable text. Warnings and connection states use explicit text in addition to color.

| Component | Shared geometry and style |
| --- | --- |
| Toolbar | 48 logical pixels, flat sidebar surface and one-pixel separator |
| Sidebar | 48, 176 or 240 logical pixels by breakpoint, 32-pixel navigation rows and 16-pixel vector icons |
| Workspace | Flat sections with thin rules, 32-pixel action buttons, 4-pixel control corners and alternating table rows |
| Reading view | Centered column up to 708 logical pixels, 26-pixel title, 18-pixel body with 1.6 line height and 15-pixel monospace BibTeX |
| Text | 13-pixel interface text, 12-pixel secondary labels, 14-pixel reference titles and 24-pixel screen titles |
| Status bar | 29 logical pixels and explicit technical status labels |

All three palettes use the same native renderer and widget tree. Theme updates redraw on demand.

See the [native UI review](desktop-ui-review.md) for before-and-after captures from the v0.1.2 test build.

## v0.1.1 application captures

The screenshots show the same overview and disconnected backend state, rendered by the native Linux build.

| Nivoryth | Aqua Graphite | Obsidian Graphite |
| --- | --- | --- |
| [View screenshot](screenshots/nivoryth.png) | [View screenshot](screenshots/aqua-graphite.png) | [View screenshot](screenshots/obsidian-graphite.png) |

The narrow Research screenshot shows actual desktop rendering with a synthetic reference. It exercises the compact toolbar, collapsed navigation, copyable source metadata and reference actions in a 640 × 720 window. [Narrow Research screenshot](screenshots/research-narrow.png)
