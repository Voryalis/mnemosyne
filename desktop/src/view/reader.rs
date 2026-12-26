use super::{action, divider, heading};
use crate::{
    Activity, App, ReadResult, Ui, keyboard_focus,
    research::{Query, Reply, bibtex_preview},
    theme::{self, Tokens},
};
use iced::{
    Alignment, Element, Fill,
    widget::{Column, Row, Space, column, container, row, scrollable, text},
};

pub(super) fn focused<'a>(app: &'a App, result: &'a ReadResult, t: Tokens) -> Element<'a, Ui> {
    let ready = app.activity.is_none() && app.client.is_some();
    let mut body = Column::new().spacing(20).width(Fill);
    let mut copy = None;
    let (title, location) = match &result.reply {
        Reply::Attachment(doc) => {
            let name = doc.source.bibliography.title.trim();
            let title = if name.is_empty() { "Attachment" } else { name };
            body =
                body.push(heading(title, theme::READ_TITLE).wrapping(text::Wrapping::WordOrGlyph));
            body = body.push(
                text(format!("Attachment {}", doc.source.item_key))
                    .size(theme::TEXT)
                    .color(t.secondary),
            );
            ("Attachment", doc.location())
        }
        Reply::Note(chunk) => ("Note", format!("Text offset {}", chunk.offset)),
        Reply::BibTeX(_) => ("BibTeX", String::new()),
        _ => unreachable!("only text responses enter the reader"),
    };
    match &result.reply {
        Reply::Attachment(crate::research::AttachmentChunk { chunk, .. }) | Reply::Note(chunk) => {
            if chunk.text.trim().is_empty() {
                let reason = match &result.reply {
                    Reply::Note(_) => "This note has no text.",
                    Reply::Attachment(doc) if doc.page.is_some() => {
                        "No text could be extracted from this PDF page."
                    }
                    _ => "This file has no extractable text.",
                };
                body = body.push(text(reason).size(theme::READ_TEXT).color(t.secondary));
            } else {
                body = body.push(
                    text(&chunk.text)
                        .size(theme::READ_TEXT)
                        .line_height(text::LineHeight::Relative(1.6))
                        .wrapping(text::Wrapping::WordOrGlyph),
                );
                copy = Some(action(
                    "Copy text",
                    t,
                    Some(Ui::CopyResearch(chunk.text.clone())),
                ));
            }
            if chunk.truncated {
                body = body.push(
                    text("The backend reached its maximum readable offset.")
                        .size(theme::TEXT)
                        .color(t.warning),
                );
            }
        }
        Reply::BibTeX(value) if !value.trim().is_empty() => {
            let (entry, shortened) = bibtex_preview(value);
            if shortened {
                body = body.push(
                    text("Showing 4,096 characters. Copy BibTeX includes the full entry.")
                        .size(theme::TEXT)
                        .color(t.secondary),
                );
            }
            body = body.push(
                text(entry)
                    .font(iced::Font::MONOSPACE)
                    .size(theme::READ_CODE)
                    .line_height(text::LineHeight::Relative(1.5))
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
            copy = Some(action("Copy BibTeX", t, Some(Ui::CopyBibTeX)));
        }
        _ => {
            body =
                body.push(text("Zotero returned no BibTeX for this reference.").size(theme::TEXT))
        }
    }
    let top = Row::new()
        .push(
            (!app.read_back.is_empty())
                .then(|| action("Back", t, ready.then_some(Ui::BackToResults))),
        )
        .push(heading(title, theme::TEXT).color(t.secondary))
        .push(Space::new().width(Fill))
        .push(copy)
        .push(action("Workspace", t, Some(Ui::ToggleReader)))
        .spacing(12)
        .align_y(Alignment::Center);
    let mut page = column![container(top).padding([12, 16]).width(Fill), divider(t),];
    if let Some((screen, problem)) = app.read_problem
        && screen == app.page
    {
        page = page.push(
            container(text(problem.description()).size(theme::TEXT).color(t.error))
                .padding([8, 16]),
        );
    }
    page = page.push(
        scrollable(
            container(container(body).max_width(theme::READ_WIDTH).width(Fill))
                .center_x(Fill)
                .padding(if app.layout().narrow() { 24 } else { 42 }),
        )
        .id(keyboard_focus::WORKSPACE)
        .height(Fill)
        .width(Fill),
    );
    let mut navigation = Row::new().spacing(8).align_y(Alignment::Center);
    if app.activity == Some(Activity::Reading) {
        navigation = navigation
            .push(text("Loading…").size(theme::TEXT))
            .push(action(
                "Cancel and stop",
                t,
                app.cancel.is_some().then_some(Ui::StartStop),
            ));
    } else {
        for (target, back) in [
            (
                result.offsets.last().and_then(|&pos| result.query.at(pos)),
                true,
            ),
            (result.reply.next(&result.query), false),
        ] {
            if let Some(target) = target {
                navigation = navigation.push(action(
                    turn_label(&result.query, &target, back),
                    t,
                    ready.then_some(Ui::Read(target)),
                ));
            }
        }
    }
    if !location.is_empty() || app.activity.is_some() {
        let bar = row![
            text(location)
                .size(theme::TEXT)
                .color(t.secondary)
                .width(Fill)
                .wrapping(text::Wrapping::WordOrGlyph),
            navigation
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        page = page
            .push(divider(t))
            .push(container(bar).padding([10, 16]).width(Fill));
    }
    container(page)
        .height(Fill)
        .width(Fill)
        .style(move |_| t.surface(t.window))
        .into()
}

fn turn_label(current: &Query, target: &Query, back: bool) -> &'static str {
    match (current.position().page == target.position().page, back) {
        (true, true) => "Previous chunk",
        (true, false) => "Next chunk",
        (false, true) => "Previous page",
        (false, false) => "Next page",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_distinguishes_pdf_pages_from_passages() {
        let at = |page, offset| Query::Attachment {
            key: "ATTACH01".into(),
            parent: "PARENT01".into(),
            page,
            offset,
        };
        let first = at(1, 0);
        let last = at(1, 2048);
        let next = at(2, 0);
        assert_eq!(turn_label(&first, &last, false), "Next chunk");
        assert_eq!(turn_label(&last, &first, true), "Previous chunk");
        assert_eq!(turn_label(&last, &next, false), "Next page");
        assert_eq!(turn_label(&next, &last, true), "Previous page");
    }
}
