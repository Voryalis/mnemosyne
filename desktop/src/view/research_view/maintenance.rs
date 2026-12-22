use super::{action, detail_action, heading, primary_action, result_row};
use crate::{
    App, Ui,
    research::{Child, Item, Page, Query, Reference, Verification, valid_digest, valid_item_key},
    theme::{self, Tokens},
};
use iced::{
    Alignment, Fill,
    widget::{Column, Space, column, container, row, text, text_input},
};

pub(super) fn audit(
    page: &Page<Item<Reference>>,
    start: usize,
    t: Tokens,
    enabled: bool,
) -> Column<'static, Ui> {
    let count = page.items.len();
    let mut findings = Column::new().spacing(2);
    let mut flagged = 0;
    for item in &page.items {
        let missing = item.data.missing_fields();
        if missing.is_empty() {
            continue;
        }
        findings = findings.push(result_row(
            item.data.title.trim().to_owned(),
            format!("{}   ·   Missing {}", item.key, missing.join(", ")),
            detail_action(&item.key, enabled && valid_item_key(&item.key), t),
            flagged,
            t,
        ));
        flagged += 1;
    }
    let summary = if count == 0 {
        "No references on this page.".into()
    } else {
        format!(
            "References {}–{}   ·   {} of {} flagged on this page",
            start.saturating_add(1),
            start.saturating_add(count),
            flagged,
            count
        )
    };
    column![
        container(text(summary).size(theme::TEXT).color(t.secondary)).padding(10),
        findings
    ]
}

pub(super) fn files<'a>(
    app: &'a App,
    page: &'a Page<Child>,
    t: Tokens,
    enabled: bool,
) -> Column<'a, Ui> {
    let mut rows = Column::new().spacing(2);
    for (index, file) in page.items.iter().enumerate() {
        let name = [&file.filename, &file.title, &file.key]
            .into_iter()
            .find(|label| !label.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| "Unnamed file".into());
        let selected = app.evidence_key.as_ref() == Some(&file.key);
        let (detail, control) = if !file.verifiable() {
            (
                format!(
                    "{}   ·   Requires a standalone file stored in Zotero",
                    file.key
                ),
                Space::new().into(),
            )
        } else if selected {
            (file.key.clone(), Space::new().into())
        } else {
            (
                file.key.clone(),
                action(
                    "Check file",
                    t,
                    enabled.then(|| Ui::SelectEvidence(file.key.clone())),
                ),
            )
        };
        rows = rows.push(result_row(name, detail, control, index, t));
        if selected && file.verifiable() {
            let hash = app.digest.trim();
            let submit = (enabled && valid_digest(hash)).then(|| {
                Ui::Read(Query::Verify {
                    key: file.key.clone(),
                    expected: hash.to_owned(),
                })
            });
            let input = text_input("Expected SHA-256 from the manifest", &app.digest)
                .size(theme::TEXT)
                .padding([6, 8])
                .width(Fill)
                .on_input_maybe(enabled.then_some(Ui::EditDigest))
                .on_submit_maybe(submit.clone())
                .style(move |_, status| t.input(status));
            let hint = if hash.is_empty() {
                "Paste all 64 hexadecimal digits."
            } else if valid_digest(hash) {
                "Ready to compare this file."
            } else {
                "Expected 64 digits using 0–9 and A–F."
            };
            rows = rows.push(
                container(
                    column![
                        input,
                        row![
                            text(hint).size(theme::SMALL).color(t.secondary).width(Fill),
                            primary_action("Compare", t, submit)
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center)
                    ]
                    .spacing(8),
                )
                .padding(12),
            );
        }
    }
    rows
}

pub(super) fn comparison<'a>(
    check: &'a Verification,
    key: &str,
    expected: &'a str,
    t: Tokens,
) -> Column<'a, Ui> {
    let (label, color) = if check.verified {
        ("SHA-256 matches", t.success)
    } else {
        ("SHA-256 mismatch", t.error)
    };
    let digest = |value: &'a str| {
        text(value)
            .size(theme::TEXT)
            .font(iced::Font::MONOSPACE)
            .wrapping(text::Wrapping::WordOrGlyph)
    };
    let body = column![
        heading(label, 18).color(color),
        text(format!(
            "{}   ·   {}   ·   {} bytes",
            check.filename, key, check.size
        ))
        .size(theme::TEXT)
        .wrapping(text::Wrapping::WordOrGlyph),
        text("Expected from manifest")
            .size(theme::SMALL)
            .color(t.secondary),
        digest(expected),
        text("Retrieved from Zotero")
            .size(theme::SMALL)
            .color(t.secondary),
        digest(&check.sha256),
        action(
            "Copy retrieved SHA-256",
            t,
            Some(Ui::CopyResearch(check.sha256.clone()))
        ),
    ]
    .spacing(9);
    column![container(body).padding(12)]
}
