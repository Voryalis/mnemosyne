# Desktop design system

Nivoryth is the initial default. Its glacial-midnight palette uses navy surfaces, steel-blue panels and icy accents. Aqua Graphite uses light metallic surfaces. Obsidian Graphite uses dark monochromatic surfaces and muted blue selection. The optional Follow system setting maps light to Aqua Graphite and dark to Obsidian Graphite. If no preference is available, it uses Nivoryth. Manual selections stay in effect regardless of system changes.

The source of truth is `desktop/src/theme.rs`. The Nivoryth palette preserves the supplied background, sidebar, panel, control, gradient, separator, selection, text and semantic-color tokens. An additional stronger control outline supports identification and focus. Text contrast tests require at least 4.5:1 for normal text and state labels in representative uses. Focus accents are tested against controls at 3:1. Aqua and Obsidian selection colors were darkened for readable text. Warnings and connection states use explicit text in addition to color.

| Component | Shared geometry and style |
| --- | --- |
| Toolbar | 48 logical pixels, linear metallic gradient and one-pixel separator |
| Sidebar | 48, 174 or 213 logical pixels by breakpoint, compact 29-pixel controls with text labels and 15-pixel original vector icons |
| Workspace | Scrollable panels, thin rules, 3-pixel corners and alternating table rows |
| Text | 13-pixel interface text, 12-pixel secondary labels and restrained screen titles |
| Status bar | 29 logical pixels and explicit technical status labels |

All three palettes use the same native renderer and widget tree. Theme updates redraw on demand.

## Application captures

The screenshots show the same overview and disconnected backend state, rendered by the native Linux build.

| Nivoryth | Aqua Graphite | Obsidian Graphite |
| --- | --- | --- |
| [View screenshot](screenshots/nivoryth.png) | [View screenshot](screenshots/aqua-graphite.png) | [View screenshot](screenshots/obsidian-graphite.png) |

The narrow Research screenshot shows actual desktop rendering with a synthetic reference. It exercises the compact toolbar, collapsed navigation, copyable source metadata and reference actions in a 640 × 720 window. [Narrow Research screenshot](screenshots/research-narrow.png)
