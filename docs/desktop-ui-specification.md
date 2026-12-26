# Desktop UI specification

MNEMOSYNE uses a compositor-managed window with a compact toolbar, sidebar, scrollable workspace and bottom status bar. The three themes share this structure, layout measurements, keyboard commands, actions and data. Controls use small corner radii and visible text states.

| Area | Behavior in v0.1.2 |
| --- | --- |
| Toolbar | Open Setup when configuration is missing, start, cancel or stop an owned Java session, check Zotero, and open settings |
| Sidebar | Workspace, Maintenance and System sections with original line icons and a selected row |
| Overview | The next setup or research action, actual backend version when connected, local MCP status, Zotero check status, access mode and readable library count after successful discovery |
| Libraries | Name, alias and permissions, automatic selection of a sole readable library, with paged collections and references for a selected readable library |
| Research | Paged bibliographic search, reference metadata, citation and URL copying, attachment listings, and bounded plain-text note reading |
| Duplicates | Read-only candidates and matching fields from a bounded scan of the first 100 references |
| Other maintenance | Explanations of future desktop workflows, with the released MCP tools available separately |
| Environment setup | Cached discovery, reviewed backend and route drafts, masked key management, and explicit start, check and library navigation |
| Connections | JAR availability, local backend controls, Zotero discovery and optional ChatGPT tunnel setup with separate local and network status |
| Diagnostics | Latest bounded code, remediation and key bindings |
| Settings | Instant theme switching and editable JAR, library and proxy settings |
| Status bar | Backend state, Zotero discovery state, access mode and desktop version |

Alt+↑ and Alt+↓ navigate pages, Alt+T cycles themes and system mode, Alt+B opens Setup when configuration is missing or starts, cancels or stops the owned backend, Alt+R checks Zotero, Alt+J rechecks the JAR, Alt+S opens Settings and Alt+D opens Diagnostics. Tab and Shift+Tab move between available action buttons and inputs. Enter or Space activates a focused button. In Settings, Enter in a backend field saves the draft. Alt+O opens Environment setup, Alt+Shift+O rescans, and Alt+A prepares automatic routes for review while on that screen. Alt+M expands or collapses navigation at narrow widths. Alt+L cycles readable library choices on Libraries, Research, Library audit, Duplicates, Evidence archives and Backups. Ctrl+F opens Research and focuses its search field when readable libraries are available. Alt+Left returns to the preceding result on the current screen when a read is idle. Use the corresponding window controls if your compositor reserves a shortcut.

Acceptance requires an X11 or Wayland window with usable scrolling on resize, three visibly distinct palettes with the same UI geometry, legible state labels, visible field focus and a durable theme preference. The X11 smoke check covered keyboard entry and saving at 750 × 550, then displayed a synthetic connection failure in Diagnostics. Screen-reader behavior and compositor-specific shortcut conflicts need platform validation. Native compositor window borders, close actions and scaling remain platform-managed.

Actual application captures for all three palettes are collected in the [design system](design-system.md).

## Adaptive window layout

| Logical width | Navigation and workspace |
| --- | --- |
| 1200 and above | 240 px sidebar with labels, expanded toolbar, 24 px workspace padding, and full-width forms and tables |
| 900–1199 | 176 px sidebar, tighter toolbar spacing, and 16 px workspace padding |
| Below 900 | 48 px icon sidebar with tooltips, expandable to 176 px, a compact toolbar, 10 px workspace padding, a theme dropdown, stacked form labels, and stacked library rows |

Resize events select a breakpoint using logical dimensions. The content and navigation have independent vertical scroll areas. Opening a different screen returns the workspace to the top. Tab and Shift+Tab bring a focused input or button into view in its own scroll area, including the sidebar. Single-line text fields keep horizontal caret scrolling for long paths. The compositor owns decorations and tiling. The desktop requests a minimum window size of 520 × 400 logical pixels.

The [native UI review](desktop-ui-review.md) covers the v0.1.2 test build.

### Development branch · First use

On Overview, review the path to the packaged JAR and select **Approve backend**. This saves the path and enables automatic library discovery. Select **Connect to Zotero** to start a read-only session. If the key is missing, use **Zotero key settings** to open Setup. Saved profiles with a backend and library routes connect once at startup. Choose **Use manual start** and **Save settings** to disable this for later launches. Manual paths, specific library IDs and proxy settings remain available in Settings.

Choose **Search** beside a library to search it, **Browse libraries** to view collections and references, or **Duplicate scan** to choose a library and scan the first 100 references. The desktop displays candidates without merging them.

### Development branch · Reading and citations

Attachment text, notes and BibTeX open in a dedicated reading view. **Workspace** or **F9** restores the library and navigation controls. **Reading view** or **F9** reopens the current passage at its top. **Ctrl+F** opens the search workspace. **Alt+L** changes libraries only while workspace controls are visible.

Open a reference from Libraries or Research. Choose **Attachments** and **Read text** to view a stored PDF, DOCX, XLSX, TXT, Markdown, JSON, CSV or BibTeX attachment. Linked files and unsupported formats show why reading is unavailable.

The bundled backend accepts synced attachments up to 25 MiB. If a read fails, check the file size, sync state and access permissions. The desktop keeps backend error details private. See the [research navigation comparison](desktop-ui-review.md#research-navigation-for-v020).

**Next chunk** continues within the current page. For PDFs, **Next page** appears at the end of a page. Use the previous controls to retrace passages or **Back** to return to the attachment list. The reader shows the parent reference, attachment key and text offset. A blank PDF page can still lead to another page. **Copy text** copies the current passage.

For a citation export, choose **View BibTeX** on the reference. **Copy BibTeX** copies the entire Zotero entry, including line breaks, even when the preview is shortened. **Back** returns to the reference.

### v0.1.1 verification matrix

The 11 screens rendered in all three themes at 1920 × 1080, 1280 × 800, 960 × 1080, 800 × 900 and 640 × 720 logical pixels on Xvfb at 1× and on native Wayland under nested Weston at 1×. X11 was additionally checked at 1.25× for the 960 and 640 logical widths. Native Wayland was checked at 2× at 640 × 720 logical pixels.

The X11 run resized the same window across breakpoints in both directions and verified editing and saving a long synthetic JAR path at narrow width in each theme. At 640 × 720, a separate interaction check verified the theme dropdown, the navigation toggle, and preparation of automatic routes without changing the saved configuration. The Weston check exercised native Wayland input and buffer presentation. The sprint also exercised XWayland under nested Weston. Hyprland remains a local retest.

The sprint added 1200, 1000 and 900 logical-pixel boundary cases to the 1× X11 and nested Weston matrix. The synthetic X11 interaction run covered collection hierarchy, short-page navigation, search, citation metadata, attachment listing, an empty note list, duplicate matches and cancellation while waiting for a reply. The cancellation check verified that the desktop-owned fixture exited. An isolated D-Bus Secret Service session also accepted store, replace, lookup and removal commands with synthetic keys. The fixture used an in-memory collection, so persistence in the workstation keyring remains a local acceptance check. [Narrow Research screenshot](screenshots/research-narrow.png)

The note reader requests plain text in chunks of up to 2,048 UTF-16 code units. It is available from a reference’s Notes list and keeps navigation back to that list. A newly loaded chunk starts at the top even if the previous chunk was scrolled to its controls. Copy text is explicit and copies only the displayed chunk. [Synthetic note reader screenshot](screenshots/research-note.png)

A Sway 1.10.1 headless run used native fractional Wayland at 1.25× and 1.5×. The same window resized through all eight target widths, the 520 × 400 minimum, and two wider return sizes. Each of the 11 screens rendered in all three themes at both scales. The test checked the actual logical and physical dimensions and captured a distinct rendered frame for each screen.

At 520 × 400 logical pixels, reverse Tab revealed Save settings and Space saved an isolated profile under Xvfb and 1.25× native Wayland. The Wayland check covered all three palettes.


## Read-only maintenance in the development build

- **Library audit → Check references** shows missing titles, authors and dates on the current page. Use **Details** to inspect a finding, **Back** to return and **Next page** to continue. Each page contains up to 20 references. **Duplicate scan** opens the separate candidate search.
- **Evidence archives → Browse standalone files** lists attachments for the selected library. Choose **Check file** on a stored file, paste its trusted SHA-256 and select **Compare**. The result shows both digests, the item key, filename and byte count. Linked files are ineligible. This check covers only that file.
- **Settings → Maintenance** accepts an existing absolute path to a directory you own with mode `0700`. Use Python 3.10+ and install PySocks for a SOCKS proxy. Save, stop the existing session and reconnect. Clear the path and reconnect to disable the worker.
- **Evidence archives** accepts a 32-character lowercase hex manifest ID and the eight-character key of the AI-use logs collection. Stage the reviewed manifest at `evidence/<id>/manifest.json` inside the private directory. **Preview and save local plan** validates the staged files and records the plan locally. Review the titles, activities, file hashes and destinations. **Verify archive and index** checks the stored records, file bytes and index against that preview. See [Evidence preparation](zotero-ai-evidence.md).
- **Backups → List backups** shows the newest backups first for the selected library. **Inspect** displays the backup ID, operation, timestamp and a bounded summary. Restoration remains outside the desktop.
