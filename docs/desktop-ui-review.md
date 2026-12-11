# Native desktop UI/UX review

Status: source audit and initial polish, not a validated redesign. Baseline: v0.1.1 and draft commit `5c38053`.

Method adapted from [Unslop](https://github.com/heydamir/unslop/tree/main/skills/unslop) by Damir Sokolovsky ([@heydamir](https://x.com/heydamir)), CC BY 4.0. Reviewed the skill, signs, tokens, visual guidance and written reference descriptions. Applied to native Rust/Iced rather than its usual web stack. The actual native screen and reference images were not rendered or inspected in this session.

## Direction

- Product: a Zotero research workbench for finding, reading and citing records, with reviewed library maintenance on the roadmap.
- Character: quiet, exact, scholarly.
- World: a research library's catalog, index cards and marginal annotations.
- Moments: the bibliographic title and its authors/source metadata; the selected library or collection.
- Signature: readable library names paired with stable aliases, with a similarly consistent source identity in reference views.

## Audit and ordered passes

| Pass | Source finding | Initial change / decision |
| --- | --- | --- |
| Spacing | 29px controls, irregular 5/7/11/13px gaps, compressed navigation and result rows (`theme.rs`, `view.rs`, `research_view.rs`) | Navigation rows 32 logical px; 4/8/12/16 spacing in navigation and research rows. Preserve the existing narrow settings geometry as far as possible because the X11 approval fixture uses a fixed coordinate. |
| Color | Toolbar gradients and accent on every navigation icon; Nivoryth uses an ink-blue ramp | Flat sidebar-colored toolbar, secondary ink on inactive navigation. Retain all three palettes and selected-state colors as the existing identity; reassess ramp neutrality on a real screen. |
| Icons | Existing custom consistent line set; navigation icons 15px | Keep custom mark and line icons; 16px navigation size and consistent label gap. |
| Copy | All-cap sidebar group labels; aliases shown as choice labels in v0.1.1 | Sentence-case group labels; keep the prior draft's name-plus-alias selector. |
| Type | Existing 12/13px body and 25px headings | 24px page title, 16px wordmark, 14px reference result titles. Keep existing bundled font and compact settings until rendered checks. |
| Layout | Wide sidebar only 213px; same research controls before long results | 240px wide sidebar, 176px medium/expanded narrow; retain collapsed 48px and existing page order. Prior draft supplies top and bottom result navigation. |
| Details | 3px control and panel corners; keyboard focus already implemented | Shared 6px control and 8px panel radii; keep focus and semantic state distinctions. Extend palette and flat-toolbar tests. |
| Visuals | No evidence of decorative filler in reviewed shell | No generated images or charts; research records carry the visual emphasis. |
| Motion | Existing native renderer workaround; no gratuitous animation identified in reviewed view | No added animation or rendering changes. |

The reviewed code does not show the heavy generic AI patterns (glows, emoji menus, hype, hero decoration) that would justify a wholesale reskin. Use polish mode now; evaluate deeper workflow redesign with the owner before changing page order or navigation architecture.

## Acceptance and gaps

- Capture before/after native screenshots in Nivoryth, Aqua Graphite and Obsidian Graphite at 640, 960 and 1280 logical widths. Check clipping, contrast, sidebar and long library names, settings approval and keyboard focus.
- Walk through launch, backend approval, connection, selecting libraries, searching, reference details and Back/pagination. Record task steps, failures, and owner feedback.
- Verify native X11 and Wayland, corrected full-redraw build, theme persistence and the existing CPU/RAM baseline. Do not equate palette unit tests or CI with rendered accessibility or workstation acceptance.
- Review status and unavailable feature discoverability before adding broader navigation or onboarding changes. No backend, credentials, data operations, renderer or release policy changes in this pass.
