use super::{
    action, backend_action, backend_color, backend_control, backend_status, divider, heading,
    list_line, primary_action, zotero_status,
};
use crate::{
    Activity, App, Page, Ui, backend,
    icons::{Icon, icon},
    theme::{self, Tokens},
};
use iced::{
    Alignment, Element, Fill,
    widget::{Column, Row, column, container, row, text},
};

pub(super) fn overview(app: &App, t: Tokens) -> Element<'_, Ui> {
    let count = app.libraries.iter().filter(|l| l.read).count();
    let setup = Some(Ui::Navigate(Page::Setup));
    let manual = Some(Ui::Navigate(Page::Settings));
    let idle = app.activity.is_none() && !app.closing;
    let mut lead = Column::new().spacing(14);
    let mut actions = Row::new().spacing(8);
    let mut libraries = Column::new();
    if let Some(activity) = app.activity {
        let label = match activity {
            Activity::Starting => "Starting the local backend…",
            Activity::Stopping => "Stopping the local backend…",
            Activity::Discovering => "Checking access to your Zotero libraries…",
            Activity::Reading => "Waiting for Zotero…",
        };
        lead = lead.push(heading(label, 20));
        actions = actions.push(action(backend_action(app), t, backend_control(app)));
    } else if count > 0 && app.client.is_some() {
        lead = lead.push(heading("Your libraries", 24));
        actions = actions
            .push(primary_action(
                "Browse libraries",
                t,
                Some(Ui::Navigate(Page::Libraries)),
            ))
            .push(action(
                "Duplicate scan",
                t,
                Some(Ui::Navigate(Page::Duplicates)),
            ))
            .push(action("Check Zotero", t, idle.then_some(Ui::Discover)));
        for library in app.libraries.iter().filter(|entry| entry.read) {
            let name = if library.name.trim().is_empty() {
                "Untitled library"
            } else {
                &library.name
            };
            let entry = row![
                icon(Icon::Libraries, t.secondary, 18),
                column![
                    heading(name, 15).wrapping(text::Wrapping::WordOrGlyph),
                    text(&library.alias).size(theme::SMALL).color(t.secondary)
                ]
                .spacing(3)
                .width(Fill),
                action(
                    "Search",
                    t,
                    idle.then(|| Ui::SearchLibrary(library.alias.clone()))
                )
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            libraries = libraries
                .push(divider(t))
                .push(container(entry).padding([13, 4]).width(Fill));
        }
    } else if let Some(path) = app.proposed_bundle() {
        lead = lead.push(heading("Connect your Zotero library", 24))
            .push(text("Review the local Java backend before using it. The desktop will request read access to your personal and group libraries.").size(15).color(t.secondary))
            .push(column![heading("Included backend", theme::TEXT),
                text(path).size(theme::TEXT).font(iced::Font::MONOSPACE).wrapping(text::Wrapping::WordOrGlyph)].spacing(6))
            .push(text("Approval saves this path. Choose Connect to Zotero to start now. Future launches connect automatically unless you select manual start in Settings.").size(theme::TEXT).color(t.secondary));
        actions = actions
            .push(primary_action(
                "Approve backend",
                t,
                (idle && app.can_start()).then_some(Ui::ApproveBundle),
            ))
            .push(action("Manual settings", t, manual));
    } else if app.client.is_some() {
        lead = lead.push(heading("Find your libraries", 24)).push(
            text(if app.discovery == Some(true) {
                "No readable libraries were found. Check the permissions on your Zotero key."
            } else {
                "Check which personal and group libraries you can read."
            })
            .size(15)
            .color(t.secondary),
        );
        actions = actions
            .push(primary_action(
                "Check Zotero",
                t,
                idle.then_some(Ui::Discover),
            ))
            .push(action("Setup", t, setup));
    } else if app.needs_setup() {
        lead = lead.push(heading("Set up your research library", 24)).push(
            text("Choose a local backend and review which Zotero libraries to connect.")
                .size(15)
                .color(t.secondary),
        );
        actions = actions
            .push(primary_action("Set up Zotero", t, setup))
            .push(action("Manual settings", t, manual));
    } else {
        let missing = app.problem == Some(backend::Problem::CredentialsUnavailable);
        let title = if missing {
            "Add your Zotero key"
        } else {
            "Open your research library"
        };
        lead = lead.push(heading(title, 24))
            .push(text("Mnemosyne uses your saved key or a key supplied at launch to check which libraries you can read.").size(15).color(t.secondary));
        let connect =
            (idle && app.can_start() && app.jar_present == Some(true)).then_some(Ui::Connect);
        actions = if missing {
            actions
                .push(primary_action("Zotero key settings", t, setup))
                .push(action("Retry connection", t, connect))
        } else {
            actions
                .push(primary_action("Connect to Zotero", t, connect))
                .push(action("Setup", t, setup))
        };
    }
    if let Some(problem) = app.problem {
        lead = lead.push(text(problem.description()).size(theme::TEXT).color(t.error));
    }
    if let Some(note) = app.settings_message
        && app.needs_setup()
    {
        lead = lead.push(text(note).size(theme::TEXT).color(t.secondary));
    }
    let version = app
        .client
        .as_ref()
        .map_or("Unavailable", |c| c.version.as_str());
    let available = if app.discovery == Some(true) {
        count.to_string()
    } else {
        "Unavailable".into()
    };
    let status = column![
        heading("Session details", 16),
        divider(t),
        list_line("Backend version", version, t.text, false, t),
        list_line(
            "MCP session",
            backend_status(app),
            backend_color(app, t),
            false,
            t
        ),
        list_line(
            "Zotero connection",
            zotero_status(app, false),
            t.text,
            false,
            t
        ),
        list_line("Access mode", "Read-only", t.text, false, t),
        list_line("Readable libraries", available, t.text, false, t)
    ]
    .spacing(3);
    let mut content = column![lead.push(actions.wrap())].spacing(26);
    if count > 0 && app.client.is_some() {
        content = content.push(libraries);
    }
    content = content.push(status).push(
        row![
            text(app.tunnel.status.label(app.config.chatgpt))
                .size(theme::TEXT)
                .color(t.secondary)
                .width(Fill),
            action("ChatGPT tunnel", t, Some(Ui::Navigate(Page::Connections))),
        ]
        .align_y(Alignment::Center),
    );
    container(content)
        .max_width(800)
        .width(Fill)
        .padding(if app.layout().narrow() { 8 } else { 24 })
        .into()
}
