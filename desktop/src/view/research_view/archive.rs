use super::{action, heading, primary_action, result_row};
use crate::{
    App, Page, Ui,
    research::{
        Query,
        archive::{Backups, Inspection, Preview, Verified},
    },
    theme::{self, Tokens},
};
use iced::{
    Fill,
    widget::{Column, column, text, text_input},
};

pub(super) fn controls(app: &App, t: Tokens, enabled: bool) -> Column<'_, Ui> {
    let mut body = Column::new().spacing(8);
    if app.activity.is_some() {
        return body;
    }
    if !app.worker_ready() {
        let hint = if app.config.maintenance_dir.is_empty() {
            "Set a private maintenance directory in Settings to use archive checks and backups."
        } else {
            "Check the maintenance directory and its permissions (0700), then stop and reconnect."
        };
        return body
            .push(text(hint).size(theme::TEXT).color(t.secondary))
            .push(action("Settings", t, Some(Ui::Navigate(Page::Settings))));
    }
    if app.page == Page::Backup {
        return body
            .push(
                text("Inspect backups for this library without restoring records.")
                    .size(theme::TEXT),
            )
            .push(primary_action(
                "List backups",
                t,
                enabled.then_some(Ui::Read(Query::Backups { start: 0 })),
            ));
    }
    let request = Query::Manifest {
        id: app.manifest.clone(),
        root: app.root.clone(),
        preview: None,
    };
    let valid = request.valid_worker_request();
    body = body
        .push(heading("Archive and compliance index", 15))
        .push(
            text_input("Manifest ID · 32 lowercase hex digits", &app.manifest)
                .size(theme::TEXT)
                .padding([6, 8])
                .style(move |_, status| t.input(status))
                .on_input(Ui::EditManifest),
        )
        .push(
            text_input("AI-use logs collection key · 8 characters", &app.root)
                .size(theme::TEXT)
                .padding([6, 8])
                .style(move |_, status| t.input(status))
                .on_input(Ui::EditRoot),
        );
    if !valid && !app.manifest.is_empty() && !app.root.is_empty() {
        body = body.push(
            text("Use 32 lowercase hex digits and an 8-character uppercase Zotero key.")
                .size(theme::SMALL)
                .color(t.error),
        );
    }
    body.push(primary_action(
        "Preview and save local plan",
        t,
        (enabled && valid).then_some(Ui::Read(request)),
    ))
}

fn line<'a>(value: String, t: Tokens) -> iced::widget::Text<'a> {
    text(value)
        .size(theme::TEXT)
        .color(t.secondary)
        .width(Fill)
        .wrapping(text::Wrapping::WordOrGlyph)
}

pub(super) fn backups(
    page: &Backups,
    start: usize,
    t: Tokens,
    enabled: bool,
) -> Column<'static, Ui> {
    let range = if page.items.is_empty() {
        "No backups on this page.".into()
    } else {
        format!(
            "{}–{} of {} backups",
            start + 1,
            start + page.items.len(),
            page.total
        )
    };
    let mut rows = column![line(range, t)].spacing(6);
    for (i, entry) in page.items.iter().enumerate() {
        rows = rows.push(result_row(
            format!("{}  ·  {}", entry.kind, timestamp(entry.created_at_unix)),
            entry.backup_id.clone(),
            action(
                "Inspect",
                t,
                enabled.then(|| {
                    Ui::Read(Query::Inspect {
                        id: entry.backup_id.clone(),
                    })
                }),
            ),
            i,
            t,
        ));
    }
    rows
}

fn timestamp(seconds: u64) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    match now.as_secs().checked_sub(seconds) {
        Some(0..=59) => "just now".into(),
        Some(s) if s < 3600 => format!("{} min ago", s / 60),
        Some(s) if s < 86400 => format!("{} h ago", s / 3600),
        Some(s) => format!("{} d ago", s / 86400),
        None => format!("Unix time {seconds}"),
    }
}

pub(super) fn inspection(entry: &Inspection, t: Tokens) -> Column<'static, Ui> {
    let record = &entry.backup;
    let summary = serde_json::to_string_pretty(&entry.summary).unwrap_or_default();
    let mut rows = column![
        line(
            format!("{}  ·  {}", record.kind, timestamp(record.created_at_unix)),
            t
        ),
        line(record.backup_id.clone(), t),
        line(
            format!("Created at Unix time {}", record.created_at_unix),
            t
        ),
    ]
    .spacing(8);
    let mut chars = summary.chars();
    let excerpt = chars.by_ref().take(8192).collect::<String>();
    if chars.next().is_some() {
        rows = rows
            .push(text("Showing the first 8,192 characters of the summary.").size(theme::SMALL));
    }
    rows.push(line(excerpt, t).font(iced::Font::MONOSPACE))
}

pub(super) fn preview<'a>(
    plan: &'a Preview,
    app: &'a App,
    t: Tokens,
    enabled: bool,
) -> Column<'a, Ui> {
    let mut rows = column![
        line(
            format!("Collection {}  ·  Index in {}", plan.parent, plan.index),
            t
        ),
        line(format!("Plan SHA-256  {}", plan.plan_sha256), t),
    ]
    .spacing(8);
    for file in &plan.evidence {
        rows = rows
            .push(heading(&file.title, 15).wrapping(text::Wrapping::WordOrGlyph))
            .push(line(
                format!("{}  ·  {}", file.activity, file.collection),
                t,
            ))
            .push(line(
                format!("{}  ·  {} bytes", file.filename, file.bytes),
                t,
            ))
            .push(line(file.sha256.clone(), t));
    }
    rows.push(primary_action(
        "Verify archive and index",
        t,
        (enabled && app.worker_ready()).then(|| {
            Ui::Read(Query::Manifest {
                id: app.manifest.clone(),
                root: app.root.clone(),
                preview: Some(Box::new(plan.expected())),
            })
        }),
    ))
}

pub(super) fn verified(report: &Verified, t: Tokens) -> Column<'static, Ui> {
    let mut rows = column![
        heading("Stored files and compliance index verified", 16).color(t.success),
        line(
            format!("{} files  ·  Index {}", report.items.len(), report.index),
            t
        ),
        line(format!("Plan SHA-256  {}", report.plan_sha256), t),
    ]
    .spacing(8);
    for item in &report.items {
        rows = rows.push(line(format!("{}  ·  {}", item.key, item.sha256), t));
    }
    rows
}
