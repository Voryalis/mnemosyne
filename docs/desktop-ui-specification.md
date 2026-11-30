# Desktop UI specification

MNEMOSYNE uses a compositor-managed window with a compact toolbar, sidebar, scrollable workspace and bottom status bar. The three themes share this structure, layout measurements, keyboard commands, actions and data. Controls use small corner radii and visible text states.

| Area | Behavior in v0.1.1 |
| --- | --- |
| Toolbar | Start, cancel or stop an owned Java session, check Zotero, and open settings |
| Sidebar | Workspace, Maintenance and System sections with original line icons and a selected row |
| Overview | Actual backend version when connected, local MCP status, Zotero check status, access mode and readable library count after successful discovery |
| Libraries | Name, alias and permissions reported by the current session |
| Research and maintenance | Explanations and prerequisites for the future desktop workflows; released MCP tools continue to serve these tasks |
| Connections | JAR availability, managed process controls and a Zotero discovery check |
| Diagnostics | Latest bounded code, remediation and key bindings |
| Settings | Instant theme switching and editable JAR, library and proxy settings |
| Status bar | Backend state, Zotero discovery state, access mode and desktop version |

Alt+↑ and Alt+↓ navigate pages, Alt+T cycles themes and system mode, Alt+B starts, cancels or stops the owned backend, Alt+R checks Zotero, Alt+J rechecks the JAR, Alt+S opens Settings and Alt+D opens Diagnostics. In Settings, Tab and Shift+Tab advance or reverse field focus, and Enter saves backend settings. Some compositors reserve global shortcuts; use the corresponding window controls where they intercept a key.

Acceptance requires an X11 or Wayland window with usable scrolling on resize, three visibly distinct palettes with the same UI geometry, legible state labels, visible field focus and a durable theme preference. Screen-reader behavior and compositor-specific shortcut conflicts need platform validation. Native compositor window borders, close actions and scaling remain platform-managed.

Actual application captures for all three palettes are collected in the [design system](design-system.md).
