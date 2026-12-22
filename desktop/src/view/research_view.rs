mod archive;
mod maintenance;
use crate::{
    Activity, App, Page, Ui,
    research::{ChildKind, Query, Reply, valid_item_key},
    theme::{self, Tokens},
};
use iced::{
    Alignment, Element, Fill, Shrink,
    advanced::text::{self as layout_text, Paragraph},
    widget::{Column, Row, column, container, pick_list, responsive, row, text, text_input},
};

use super::{action, heading, panel, picker_style, primary_action};

#[derive(Clone, Debug, Eq, PartialEq)]
struct LibraryOption<'a> {
    alias: &'a str,
    label: String,
    full_name: Option<&'a str>,
}

impl std::fmt::Display for LibraryOption<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn measure(label: &str) -> <iced::Renderer as layout_text::Renderer>::Paragraph {
    Paragraph::with_text(layout_text::Text {
        content: label,
        bounds: iced::Size::INFINITE,
        size: theme::TEXT.into(),
        font: iced::Font::DEFAULT,
        line_height: Default::default(),
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Center,
        shaping: layout_text::Shaping::Auto,
        wrapping: layout_text::Wrapping::None,
    })
}

impl<'a> LibraryOption<'a> {
    fn new(name: &'a str, alias: &'a str, width: f32) -> Self {
        let name = name.trim();
        let mut option = Self {
            alias,
            label: alias.to_owned(),
            full_name: None,
        };
        if name.is_empty() || name == alias {
            return option;
        }

        // Iced menu rows have a fixed height. Reserve the alias even for duplicate names.
        let first_line = name.split_once(['\r', '\n']).map_or(name, |(line, _)| line);
        let label = format!("{first_line} ({alias})");
        let line = measure(&label);
        if first_line == name && line.min_width() <= width {
            option.label = label;
        } else {
            option.full_name = Some(name);
            let available = width - measure(&format!("… ({alias})")).min_width();
            if available > 0.0
                && let Some(hit) = line.hit_test(iced::Point::new(available, 1.0))
                && let Some(prefix) = first_line.get(..hit.cursor().min(first_line.len()))
                && !prefix.trim().is_empty()
            {
                option.label = format!("{}… ({alias})", prefix.trim_end());
            }
        }
        option
    }
}

fn library_picker(app: &App, t: Tokens) -> Element<'_, Ui> {
    responsive(move |size| {
        // Leave room for the arrow, padding and the dropdown scrollbar.
        let label_width = size.width - 48.0;
        let libraries: Vec<_> = app
            .libraries
            .iter()
            .filter(|library| library.read)
            .map(|library| LibraryOption::new(&library.name, &library.alias, label_width))
            .collect();
        let selected = libraries
            .iter()
            .find(|library| Some(library.alias) == app.library_choice.as_deref())
            .cloned();
        let full_name = selected.as_ref().and_then(|option| option.full_name);
        let picker = pick_list(libraries, selected, |library: LibraryOption<'_>| {
            Ui::SelectLibrary(library.alias.to_owned())
        })
        .placeholder("Choose a readable library")
        .width(Fill)
        .text_size(theme::TEXT)
        .text_shaping(layout_text::Shaping::Auto)
        .padding([6, 8])
        .style(move |_, status| picker_style(t, status));
        column![picker]
            .push(full_name.map(|name| {
                text(name)
                    .size(theme::SMALL)
                    .color(t.secondary)
                    .width(Fill)
                    .wrapping(layout_text::Wrapping::WordOrGlyph)
            }))
            .spacing(4)
            .into()
    })
    .height(Shrink)
    .into()
}

pub(super) fn workspace(app: &App, t: Tokens) -> Element<'_, Ui> {
    let ready = app.client.is_some() && app.activity.is_none();
    let enabled = ready && app.library_choice.is_some();
    let mut content = Column::new().spacing(12);
    if !app.libraries.iter().any(|library| library.read) {
        let message = if app.discovery == Some(true) {
            "No readable libraries were found. Check the library permissions for your Zotero key."
        } else if app.client.is_some() {
            "Check the Zotero connection to load readable libraries."
        } else {
            "Connect to Zotero from Overview to load your libraries."
        };
        content = content
            .push(text(message).size(theme::TEXT).color(t.secondary))
            .push(if ready {
                primary_action("Check Zotero", t, Some(Ui::Discover))
            } else {
                action("Overview", t, Some(Ui::Navigate(Page::Overview)))
            });
    } else {
        let picker = library_picker(app, t);
        content = match app.page {
            Page::Research => {
                let search = row![
                    text_input("Search titles, creators or years", &app.search_input)
                        .id(crate::keyboard_focus::SEARCH_FIELD)
                        .width(Fill)
                        .size(theme::TEXT)
                        .padding([6, 8])
                        .style(move |_, status| t.input(status))
                        .on_input_maybe(ready.then_some(Ui::EditSearch))
                        .on_submit(Ui::Search),
                    primary_action(
                        "Search",
                        t,
                        (enabled && !app.search_input.trim().is_empty()).then_some(Ui::Search),
                    )
                ]
                .spacing(8)
                .align_y(Alignment::Center);
                if app.layout().narrow() {
                    content.spacing(8).push(picker).push(search)
                } else {
                    content.push(
                        row![
                            container(picker).width(iced::Length::FillPortion(2)),
                            search.width(iced::Length::FillPortion(3))
                        ]
                        .spacing(12),
                    )
                }
            }
            Page::Audit => content.push(picker)
                .push(text("Check titles, authors and dates in batches of 20 references. Some item types may omit these fields.").size(theme::TEXT).color(t.secondary))
                .push(row![
                    primary_action("Check references", t, enabled.then_some(Ui::Read(Query::References{collection:None,start:0}))),
                    action("Duplicate scan", t, Some(Ui::Navigate(Page::Duplicates))),
                ].spacing(8).wrap()),
            Page::Evidence => content.push(picker)
                .push(archive::controls(app, t, enabled))
                .push(text("Single file check").size(theme::TEXT))
                .push(action("Browse standalone files", t, enabled.then_some(Ui::Read(Query::Standalone{start:0})))),
            Page::Backup => content.push(picker).push(archive::controls(app, t, enabled)),
            Page::Duplicates => content.push(picker).push(action(
                "Scan first 100 references",
                t,
                enabled.then_some(Ui::Read(Query::Duplicates)),
            )),
            _ => content.push(picker).push(
                row![
                    action(
                        "Collections",
                        t,
                        enabled.then_some(Ui::Read(Query::Collections { start: 0 }))
                    ),
                    action(
                        "All references",
                        t,
                        enabled.then_some(Ui::Read(Query::References {
                            collection: None,
                            start: 0
                        }))
                    ),
                ]
                .spacing(8)
                .wrap(),
            ),
        };
    }
    if app.activity == Some(Activity::Reading) {
        content = content.push(
            row![
                text("Waiting for Zotero…")
                    .size(theme::TEXT)
                    .color(t.secondary),
                action(
                    "Cancel and stop session",
                    t,
                    app.cancel.is_some().then_some(Ui::StartStop)
                ),
            ]
            .spacing(8)
            .wrap(),
        );
    }
    if let Some((screen, problem)) = app.read_problem
        && app.page == screen
    {
        content = content.push(text(problem.description()).size(theme::TEXT).color(t.error));
    }
    // The persistent status bar already shows the session's access mode.
    let controls = if app.page == Page::Research {
        content.into()
    } else {
        panel("Read-only Zotero", container(content).padding(12), t)
    };
    let mut workspace = column![controls].spacing(12);
    if let Some(result) = &app.read_result
        && result.screen == app.page
    {
        let panel = research_result(app, result, t, enabled);
        workspace = workspace.push(
            container(panel)
                .id(crate::keyboard_focus::RESULT)
                .width(Fill),
        );
    }
    workspace.into()
}

fn research_result<'a>(
    app: &'a App,
    result: &'a crate::ReadResult,
    t: Tokens,
    enabled: bool,
) -> Element<'a, Ui> {
    let query = &result.query;
    let reply = &result.reply;
    let mut rows = Column::new().spacing(2);
    let (title, empty) = match reply {
        Reply::Collections(page) => {
            for (index, item) in page.items.iter().enumerate() {
                let mut names = vec![item.data.name.as_str()];
                let mut parent = item.data.parent_collection.as_str();
                for _ in 0..page.items.len() {
                    let Some(key) = parent else { break };
                    let Some(ancestor) = page.items.iter().find(|candidate| candidate.key == key)
                    else {
                        names.push(key);
                        break;
                    };
                    if ancestor.key == item.key {
                        break;
                    }
                    names.push(&ancestor.data.name);
                    parent = ancestor.data.parent_collection.as_str();
                }
                names.reverse();
                rows = rows.push(result_row(
                    names.join(" / "),
                    String::new(),
                    action(
                        "Browse references",
                        t,
                        enabled.then(|| {
                            Ui::Read(Query::References {
                                collection: Some(item.key.clone()),
                                start: 0,
                            })
                        }),
                    ),
                    index,
                    t,
                ));
            }
            (
                "Collections",
                page.items
                    .is_empty()
                    .then_some("No collections on this page."),
            )
        }
        Reply::References(page) if app.page == Page::Audit => {
            rows = maintenance::audit(page, query.start(), t, enabled);
            ("Metadata review", None)
        }
        Reply::Backups(page) => {
            rows = archive::backups(page, query.start(), t, enabled);
            ("Private backups", None)
        }
        Reply::Inspection(entry) => {
            rows = archive::inspection(entry, t);
            ("Backup summary", None)
        }
        Reply::Preview(plan) => {
            rows = archive::preview(plan, app, t, enabled);
            ("Reviewed manifest", None)
        }
        Reply::Archive(report) => {
            rows = archive::verified(report, t);
            ("Archive verification", None)
        }
        Reply::ChangedManifest => {
            rows = rows.push(
                text("The response differs from the preview. Review the current manifest again.")
                    .color(t.error),
            );
            ("Verification incomplete", None)
        }
        Reply::Standalone(page) => {
            rows = maintenance::files(app, page, t, enabled);
            (
                "Standalone attachments",
                page.items
                    .is_empty()
                    .then_some("No standalone attachments on this page."),
            )
        }
        Reply::Verification(check) => {
            if let Query::Verify { key, expected } = query {
                rows = maintenance::comparison(check, key, expected, t);
            }
            ("File integrity", None)
        }
        Reply::References(page) => {
            for (index, item) in page.items.iter().enumerate() {
                let summary = item.data.byline();
                rows = rows.push(result_row(
                    item.data.title.clone(),
                    summary,
                    detail_action(&item.key, enabled, t),
                    index,
                    t,
                ));
            }
            (
                "References",
                page.items
                    .is_empty()
                    .then_some("No references on this page."),
            )
        }
        Reply::Search(page) => {
            if let Query::Search { query, .. } = query
                && query != app.search_input.trim()
            {
                rows = rows.push(
                    container(
                        text(format!("Results for {query}"))
                            .size(theme::TEXT)
                            .color(t.secondary)
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                    )
                    .padding(8),
                );
            }
            for (index, item) in page.results.iter().enumerate() {
                if let Some(key) = app
                    .library_choice
                    .as_deref()
                    .and_then(|library| item.key(library))
                {
                    rows = rows.push(result_row(
                        item.title.clone(),
                        key.to_owned(),
                        detail_action(key, enabled, t),
                        index,
                        t,
                    ));
                }
            }
            if page.results.is_empty() {
                rows = rows.push(
                    container(text("No matching references on this page.").size(theme::TEXT))
                        .padding(8),
                );
            }
            ("Search results", None)
        }
        Reply::Detail(item) => {
            let reference = &item.data;
            let byline = reference.byline();
            let title = if reference.title.trim().is_empty() {
                "Untitled reference"
            } else {
                &reference.title
            };
            let mut metadata =
                column![heading(title, 18).wrapping(layout_text::Wrapping::WordOrGlyph)].spacing(6);
            if !byline.is_empty() {
                metadata = metadata.push(
                    text(byline)
                        .size(14)
                        .color(t.secondary)
                        .wrapping(layout_text::Wrapping::WordOrGlyph),
                );
            }
            if !reference.doi.trim().is_empty() {
                metadata = metadata.push(
                    text(format!("DOI  {}", reference.doi))
                        .size(theme::TEXT)
                        .wrapping(layout_text::Wrapping::WordOrGlyph),
                );
            }
            if !reference.url.trim().is_empty() {
                metadata = metadata.push(
                    text(&reference.url)
                        .size(theme::TEXT)
                        .color(t.secondary)
                        .wrapping(layout_text::Wrapping::WordOrGlyph),
                );
            }
            rows = column![
                metadata,
                row![
                    action(
                        "Attachments",
                        t,
                        enabled.then(|| Ui::Read(Query::Children {
                            key: item.key.clone(),
                            kind: ChildKind::Attachments,
                            start: 0,
                        }))
                    ),
                    action(
                        "Notes",
                        t,
                        enabled.then(|| Ui::Read(Query::Children {
                            key: item.key.clone(),
                            kind: ChildKind::Notes,
                            start: 0,
                        }))
                    ),
                    action(
                        "Copy citation",
                        t,
                        Some(Ui::CopyResearch(reference.citation()))
                    ),
                    action(
                        "View BibTeX",
                        t,
                        (enabled && valid_item_key(&item.key)).then(|| Ui::Read(Query::BibTeX {
                            key: item.key.clone()
                        }))
                    ),
                ]
                .push(
                    url::Url::parse(&reference.url)
                        .ok()
                        .filter(|address| matches!(address.scheme(), "http" | "https")
                            && address.username().is_empty()
                            && address.password().is_none())
                        .map(|_| action(
                            "Copy source URL",
                            t,
                            Some(Ui::CopyResearch(reference.url.clone()))
                        ))
                )
                .spacing(8)
                .wrap(),
            ]
            .spacing(8)
            .padding(12);
            ("Reference details", None)
        }
        Reply::Children(kind, page) => {
            for (index, item) in page.items.iter().enumerate() {
                let title = if item.title.is_empty() {
                    &item.key
                } else {
                    &item.title
                };
                let description = [&item.filename, &item.content_type]
                    .into_iter()
                    .filter(|value| !value.is_empty())
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join("    ");
                if *kind == ChildKind::Notes {
                    rows = rows.push(result_row(
                        title.to_owned(),
                        description,
                        action(
                            "Read note",
                            t,
                            (enabled && valid_item_key(&item.key)).then(|| {
                                Ui::Read(Query::Note {
                                    key: item.key.clone(),
                                    offset: 0,
                                })
                            }),
                        ),
                        index,
                        t,
                    ));
                    continue;
                }
                let Query::Children { key: parent, .. } = query else {
                    continue;
                };
                let (detail, control) = match item.unavailable_reason(parent) {
                    Some(reason) => {
                        let description = if description.is_empty() {
                            reason.to_owned()
                        } else {
                            format!("{description}    {reason}")
                        };
                        (description, iced::widget::Space::new().into())
                    }
                    None => (
                        description,
                        action(
                            "Read text",
                            t,
                            enabled.then(|| {
                                Ui::Read(Query::Attachment {
                                    key: item.key.clone(),
                                    parent: parent.clone(),
                                    page: 1,
                                    offset: 0,
                                })
                            }),
                        ),
                    ),
                };
                rows = rows.push(result_row(title.to_owned(), detail, control, index, t));
            }
            let title = match kind {
                ChildKind::Attachments => "Attachments",
                ChildKind::Notes => "Notes",
            };
            (
                title,
                page.items.is_empty().then_some("No entries on this page."),
            )
        }
        Reply::Note(chunk) | Reply::Attachment(crate::research::AttachmentChunk { chunk, .. }) => {
            let (title, no_text) = if let Reply::Attachment(doc) = reply {
                let source = &doc.source;
                rows = rows.push(
                    container(
                        column![
                            heading(&source.bibliography.title, 16)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                            text(format!("{}    {}", source.item_key, doc.location()))
                                .size(theme::SMALL)
                                .color(t.secondary),
                        ]
                        .spacing(4),
                    )
                    .padding([8, 12]),
                );
                (
                    "Attachment text",
                    if doc.page.is_some() {
                        "No text could be extracted from this PDF page."
                    } else {
                        "This file has no extractable text."
                    },
                )
            } else {
                ("Note text", "This note has no text.")
            };
            if !chunk.text.is_empty() {
                rows = rows.push(
                    container(
                        column![
                            text(&chunk.text)
                                .size(15)
                                .line_height(iced::widget::text::LineHeight::Relative(1.45))
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                            action("Copy text", t, Some(Ui::CopyResearch(chunk.text.clone()))),
                        ]
                        .spacing(8),
                    )
                    .padding(12),
                );
            }
            if chunk.truncated {
                rows = rows.push(
                    container(
                        text("The backend reached its maximum readable offset.")
                            .size(theme::SMALL)
                            .color(t.secondary),
                    )
                    .padding(8),
                );
            }
            (title, chunk.text.is_empty().then_some(no_text))
        }
        Reply::BibTeX(value) => {
            let empty = value.trim().is_empty();
            if !empty {
                let (preview, shortened) = crate::research::bibtex_preview(value);
                let body = column![action("Copy BibTeX", t, Some(Ui::CopyBibTeX))]
                    .push(shortened.then(|| text("Showing the first 4,096 characters. Copy BibTeX includes the full entry.")
                        .size(theme::SMALL).color(t.secondary)))
                    .push(text(preview).font(iced::Font::MONOSPACE)
                        .size(theme::TEXT).wrapping(iced::widget::text::Wrapping::WordOrGlyph))
                    .spacing(8);
                rows = rows.push(container(body).padding(12));
            }
            (
                "BibTeX",
                empty.then_some("Zotero returned no BibTeX for this reference."),
            )
        }
        Reply::Duplicates(scan) => {
            rows = rows.push(
                container(
                    text(format!("Scanned {} references", scan.scanned))
                        .size(theme::TEXT)
                        .color(t.secondary),
                )
                .padding(8),
            );
            for (index, group) in scan.matches.iter().enumerate() {
                let detail = group.keys.iter().fold(Row::new().spacing(8), |keys, key| {
                    keys.push(action(
                        key,
                        t,
                        enabled.then(|| Ui::Read(Query::Detail { key: key.clone() })),
                    ))
                });
                rows = rows.push(
                    container(
                        column![
                            heading(&group.field, theme::TEXT),
                            text(&group.value)
                                .size(theme::TEXT)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                            detail.wrap(),
                        ]
                        .spacing(8),
                    )
                    .padding(8)
                    .width(Fill)
                    .style(move |_| {
                        t.surface(if index.is_multiple_of(2) {
                            t.panel
                        } else {
                            t.alternate
                        })
                    }),
                );
            }
            if scan.matches.is_empty() {
                rows = rows.push(
                    container(
                        text("No duplicate candidates in the scanned range.").size(theme::TEXT),
                    )
                    .padding(8),
                );
            }
            ("Duplicate candidates", None)
        }
    };
    if let Some(empty) = empty {
        rows = rows.push(container(text(empty).size(theme::TEXT).color(t.secondary)).padding(8));
    }
    let previous = result
        .offsets
        .last()
        .and_then(|&position| query.at(position));
    let next = reply.next(query);
    let show_navigation =
        query.is_text() || previous.is_some() || next.is_some() || !app.read_back.is_empty();
    if show_navigation {
        let navigation = || {
            let mut controls = Row::new().spacing(8);
            if !app.read_back.is_empty() {
                controls = controls.push(action("Back", t, enabled.then_some(Ui::BackToResults)));
            }
            if query.is_text() {
                controls = controls.push(action("Reading view", t, Some(Ui::ToggleReader)));
            }
            if matches!(reply, Reply::Attachment(_)) {
                let page = query.position().page;
                for (target, same, other) in [
                    (&previous, "Previous chunk", "Previous page"),
                    (&next, "Next chunk", "Next page"),
                ] {
                    if let Some(target) = target {
                        let label = if target.position().page == page {
                            same
                        } else {
                            other
                        };
                        controls = controls.push(action(
                            label,
                            t,
                            enabled.then(|| Ui::Read(target.clone())),
                        ));
                    }
                }
            } else if previous.is_some() || next.is_some() {
                let (previous_label, next_label) = if matches!(reply, Reply::Note(_)) {
                    ("Previous chunk", "Next chunk")
                } else {
                    ("Previous page", "Next page")
                };
                controls = controls
                    .push(action(
                        previous_label,
                        t,
                        previous.clone().filter(|_| enabled).map(Ui::Read),
                    ))
                    .push(action(
                        next_label,
                        t,
                        next.clone().filter(|_| enabled).map(Ui::Read),
                    ));
            }
            if let Reply::Search(page) = reply
                && !page.results.is_empty()
                && app.library_choice.as_deref().is_some_and(|library| {
                    page.results.iter().all(|item| item.key(library).is_some())
                })
            {
                let start = query.start();
                controls = controls.push(
                    text(format!(
                        "Results {}–{}",
                        start + 1,
                        start + page.results.len()
                    ))
                    .size(theme::SMALL)
                    .color(t.secondary),
                );
            }
            container(controls.align_y(Alignment::Center).wrap()).padding(8)
        };
        rows = column![navigation(), rows].spacing(2);
        let repeat_controls = match reply {
            Reply::Detail(_) | Reply::BibTeX(_) | Reply::Verification(_) | Reply::Inspection(_) => {
                false
            }
            Reply::Attachment(doc) => {
                doc.chunk.text.len() > 350 || doc.chunk.text.lines().count() > 6
            }
            Reply::Children(_, page) => page.items.len() > 4,
            _ => true,
        };
        if repeat_controls {
            rows = rows.push(navigation());
        }
    }
    panel(title, rows, t)
}

fn detail_action(key: &str, enabled: bool, t: Tokens) -> Element<'static, Ui> {
    action(
        "Details",
        t,
        enabled.then(|| {
            Ui::Read(Query::Detail {
                key: key.to_owned(),
            })
        }),
    )
}

fn result_row<'a>(
    name: String,
    detail: String,
    button: Element<'a, Ui>,
    index: usize,
    t: Tokens,
) -> Element<'a, Ui> {
    let mut content = column![
        text(if name.is_empty() {
            "Untitled reference".into()
        } else {
            name
        })
        .size(14)
        .width(Fill)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
    ]
    .spacing(4);
    if !detail.is_empty() {
        content = content.push(
            text(detail)
                .size(theme::SMALL)
                .color(t.secondary)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        );
    }
    container(
        row![content.width(Fill), button]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([8, 12])
    .style(move |_| {
        t.surface(if index.is_multiple_of(2) {
            t.panel
        } else {
            t.alternate
        })
    })
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_labels_expose_names_and_distinguish_duplicate_names() {
        let personal = LibraryOption::new("Research", "personal", 250.0);
        let group = LibraryOption::new("Research", "group:42", 250.0);
        assert_eq!(personal.to_string(), "Research (personal)");
        assert_eq!(group.to_string(), "Research (group:42)");
        assert_ne!(personal, group);
    }

    #[test]
    fn long_names_keep_the_route_visible_and_the_full_name_available() {
        let name = "Transport policy and regional planning ".repeat(5);
        for alias in ["group:42", "group:43"] {
            let option = LibraryOption::new(&name, alias, 240.0);
            assert!(option.label.ends_with(&format!("… ({alias})")));
            assert!(measure(&option.label).min_width() < 250.0);
            assert_eq!(option.full_name, Some(name.trim()));
        }
        for name in ["Two\nlines", "Two\rlines", "Two\r\nlines"] {
            let option = LibraryOption::new(name, "personal", 240.0);
            assert_eq!(option.label, "Two… (personal)");
            assert_eq!(option.full_name, Some(name));
        }
    }

    #[test]
    fn library_labels_fall_back_to_alias() {
        for name in ["", "  ", "personal"] {
            let option = LibraryOption::new(name, "personal", 250.0);
            assert_eq!(option.to_string(), "personal");
        }
    }
}
