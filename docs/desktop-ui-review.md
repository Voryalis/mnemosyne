# Native desktop UI review

The new setup flow shortens first launch and keeps library IDs visible in narrow windows. These captures compare v0.1.1 with the development build for v0.1.2. Both show 0.1.1 in the status bar because the captures predate the version change.

## Finding a reference

The released picker displayed only the library alias. An early draft added names but pushed group IDs out of view when a name was long. The picker now measures each label, reserves space for the ID and shows the full selected name underneath when needed. This keeps groups with the same name distinguishable.

| v0.1.1 | v0.1.2 development build |
| --- | --- |
| ![Research with alias-only picker and Search below the query](screenshots/research-v0.1.1.png) | ![Research with a visible group ID and pagination above the results](screenshots/research-draft.png) |

Both views show the same synthetic transport query at 640 × 720 in Nivoryth. Search sits beside the field. Page controls appear above and below lists so the next page is accessible from either end. A reference has a single Back action.

## Starting a session

On a fresh profile the first action is **Set up Zotero**. After approval, the action changes to **Start backend**, **Check Zotero** and **Open libraries** as the session progresses. Errors appear near the action that needs attention. Discovery selects the only readable library automatically. When more than one is readable, it keeps a previously selected library only if access is still available.

| v0.1.1 | v0.1.2 development build |
| --- | --- |
| ![Overview with status above connection setup](screenshots/overview-v0.1.1.png) | ![Overview with Set up Zotero above status and shorter sidebar labels](screenshots/overview-draft.png) |

These views show the disconnected state at 960 × 720 in Aqua Graphite. At this width the old sidebar clipped “Backups and recovery”. The short labels **Backups** and **Setup** leave the full titles on the pages. The toolbar uses a flat surface. Inactive icons use secondary text color and the selected row retains its accent. See the [design system](design-system.md) for sizing.

## Verification

- Compared Overview and Research at 640, 960 and 1280 logical pixels wide, each 720 high, in Nivoryth, Aqua Graphite and Obsidian Graphite. The images came from the Iced widget tree and Tiny Skia renderer offscreen at 1×. At 520 × 400 the selected ID stayed visible with the sidebar expanded. The collapsed view also showed search focus.
- Exercised a disposable profile with the Linux archive layout and a second JAR in the launch directory. The bundled path appeared first. Review filled the draft, and only Save settings approved it. A synthetic read-only MCP process supplied libraries and references. The released JAR handshake was tested separately.
- Exercised collection browsing, reference listing, search, next and previous pages, Details, Back, library switching, theme persistence and session shutdown. Switching libraries cleared the previous results. The offscreen check used button clicks and application messages for text entry, focus and library selection.
- The [X11 regression script](https://github.com/Voryalis/mnemosyne/blob/ce5be46dfa159493b450f122fccb5b21437afdbb/desktop/tools/check-settings-approval-x11.py) covers first launch, inherited routes, rejected and successful saves, two windows sharing settings and keyboard activation of Save at minimum size. See [desktop development](desktop-development.md#verification) for the commands.

## Workstation review

The owner reported discomfort with v0.1.1 and no issues during the subsequent native Hyprland preview check. The [tested development build](https://github.com/Voryalis/mnemosyne/pull/11) met both idle targets. This feedback covers the test session. Continue checking representative research workflows and keyboard access before expanding the interface.

Review method adapted from [Unslop](https://github.com/heydamir/unslop/tree/main/skills/unslop) by Damir Sokolovsky ([@heydamir](https://x.com/heydamir)), CC BY 4.0, for a native Rust/Iced application.

## Research navigation for v0.2.0

A researcher comparing titles needs to see the library, query and current page together. At 640 × 720, the old controls repeated the access mode from the status bar and the query from the search field. Removing those repetitions makes room for seven complete rows in this example, up from five. With longer titles the count varies. Editing the field brings back the original query label until the next search succeeds.

| Before, at bc48b66 | Proposed navigation |
| --- | --- |
| ![Five complete results with the repeated query](screenshots/research-before-navigation.png) | ![Seven complete results and the range beside the page controls](screenshots/research-navigation.png) |

At 900 logical pixels and above, the library picker shares a row with search. Narrow windows stack the controls. Both layouts keep the route visible for groups with similar names. Reference details group authors and dates, omit empty fields and offer URL copying only for eligible links.

![Attachment reader in Obsidian Graphite at 960 × 720](screenshots/research-reader.png)

The reader uses 15-pixel text with more space between lines. Page and offset remain beside the attachment key. **Alt+Left** and **Back** use the same history, so a return to the result list keeps its page. The previous and next controls still move between passages.

These offscreen Iced and Tiny Skia captures use synthetic records at 1×. The status bar shows the existing package version. For workstation review, compare a long group name in a narrow window, a search edited after loading a page, a reference with missing fields and a multi-page PDF. Check that the selected group remains identifiable and that returning from the reader preserves the path to the result list.

## Focused reading and first use

At 1060 × 702 the old reader placed the text beneath the toolbar, search controls, library name and result heading. In the new view the article starts near the top and the text column stays within 708 logical pixels. Copy and Back stay above the document. The position and page controls stay below it as the text scrolls.

| Before at 75df0d8 | Reading view |
| --- | --- |
| ![Attachment inside the full workspace](screenshots/reader-before.png) | ![The same PDF passage with navigation below the text](screenshots/reader-focused.png) |

**F9** restores the workspace at the same passage. The connected Overview keeps **Duplicate scan** beside **Browse libraries** and gives each readable library its own **Search** action.

![Connected Overview with a synthetic group](screenshots/overview-connected.png)

The review applied [Hallmark](https://github.com/Nutlope/hallmark) to the existing native Iced interface. Offscreen Tiny Skia renders used synthetic records at eight window sizes from 520 × 400 through 1920 × 1080. All three palettes were rendered at 640 and 1280 pixels wide. Native input checks exercised search, paging, details, copy, back, F9, library selection and the duplicate scan control. The Linux preview still needs a compositor check for scrolling, keyboard conflicts and redraw on resize.
