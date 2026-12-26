mod chatgpt;
mod overview;
mod reader;
mod research_view;

use crate::{
    Activity, App, Field, Page, Preference, Ui, backend,
    environment::Status,
    focus_button,
    icons::{Icon, icon},
    layout::Layout,
    theme::{self, Tokens},
};
use iced::{
    Alignment, Color, Element, Fill, font,
    widget::{
        Button, Column, Row, button, column, container, pick_list, row, rule, scrollable, text,
        text_input, tooltip,
    },
};

pub fn view(app: &App) -> Element<'_, Ui> {
    let t = app.palette();
    if !app.show_reader_tools
        && let Some(result) = app.current_text()
    {
        return reader::focused(app, result, t);
    }
    let layout = app.layout();
    let narrow = layout.narrow();
    let toolbar_settings: Element<'_, Ui> = if narrow {
        tooltip(
            focus_button::wrap(
                button(icon(Icon::Settings, t.secondary, theme::NAV_ICON))
                    .padding([7, 8])
                    .style(move |_, state| t.button(state, false, false)),
                Some(Ui::Navigate(Page::Settings)),
                t.accent,
            ),
            container(text("Settings (Alt+S)").size(theme::SMALL))
                .padding(4)
                .style(move |_| t.surface(t.panel)),
            tooltip::Position::Bottom,
        )
        .into()
    } else {
        action("Settings", t, Some(Ui::Navigate(Page::Settings)))
    };
    let show_session = match app.page {
        Page::Overview | Page::Setup => app.client.is_some(),
        _ => true,
    };
    let toolbar = container(
        row![
            icon(Icon::Mark, t.accent, 22),
            heading("Mnemosyne", 17),
            iced::widget::Space::new().width(Fill),
            (app.client.is_some() && app.page != Page::Overview).then(|| action(
                "Check Zotero",
                t,
                app.activity.is_none().then_some(Ui::Discover)
            )),
            show_session.then(|| action(backend_action(app), t, backend_control(app))),
            toolbar_settings,
        ]
        .align_y(Alignment::Center)
        .spacing(if narrow { 4 } else { 8 }),
    )
    .height(theme::TOOLBAR)
    .width(Fill)
    .padding([0, if layout == Layout::Wide { 12 } else { 8 }])
    .align_y(Alignment::Center)
    .style(move |_| t.toolbar());
    let middle = row![
        sidebar(app, t, layout),
        rule::vertical(1).style(move |_| iced::widget::rule::Style {
            color: t.border,
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true
        }),
        content(app, t, layout)
    ]
    .height(Fill);
    let status = container(
        row![
            text(backend_status(app))
                .size(theme::SMALL)
                .color(backend_color(app, t)),
            text("│").size(theme::SMALL).color(t.strong_border),
            text(zotero_status(app, narrow))
                .size(theme::SMALL)
                .color(t.secondary),
            iced::widget::Space::new().width(Fill),
            text("Read-only").size(theme::SMALL).color(t.secondary),
            text("│").size(theme::SMALL).color(t.strong_border),
            text(concat!("Desktop ", env!("CARGO_PKG_VERSION")))
                .size(theme::SMALL)
                .color(t.secondary),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .height(theme::STATUS)
    .padding([0, 13])
    .align_y(Alignment::Center)
    .style(move |_| t.surface(t.sidebar));
    column![toolbar, divider(t), middle, divider(t), status]
        .width(Fill)
        .height(Fill)
        .into()
}

fn heading(label: &str, size: u32) -> iced::widget::Text<'_> {
    text(label).size(size).font(iced::Font {
        weight: font::Weight::Semibold,
        ..iced::Font::DEFAULT
    })
}

fn divider(t: Tokens) -> Element<'static, Ui> {
    rule::horizontal(1)
        .style(move |_| iced::widget::rule::Style {
            color: t.border,
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true,
        })
        .into()
}

fn action(label: &str, t: Tokens, on_press: Option<Ui>) -> Element<'_, Ui> {
    focus_button::wrap(action_button(label, t), on_press, t.accent)
}

fn primary_action(label: &str, t: Tokens, on_press: Option<Ui>) -> Element<'_, Ui> {
    let button = action_button(label, t).style(move |_, status| t.button(status, true, false));
    focus_button::wrap(button, on_press, t.selected_text)
}

fn action_button(label: &str, t: Tokens) -> Button<'_, Ui> {
    button(
        text(label)
            .size(theme::TEXT)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .clip(true)
    .height(theme::CONTROL)
    .padding([6, 10])
    .style(move |_, status| t.button(status, false, false))
}

fn sidebar(app: &App, t: Tokens, layout: Layout) -> Element<'_, Ui> {
    let icons_only = layout.narrow() && !app.sidebar_expanded;
    let sections = [
        ("Workspace", &Page::ALL[..3]),
        ("Maintenance", &Page::ALL[3..7]),
        ("System", &Page::ALL[7..]),
    ];
    let mut groups = Column::new().spacing(if icons_only { 8 } else { 16 });
    if layout.narrow() {
        let label = if icons_only {
            "Expand navigation (Alt+M)"
        } else {
            "Collapse navigation (Alt+M)"
        };
        groups = groups.push(tooltip(
            focus_button::wrap(
                action_button(if icons_only { "»" } else { "« Collapse" }, t).width(Fill),
                Some(Ui::ToggleSidebar),
                t.accent,
            ),
            container(text(label).size(theme::SMALL))
                .padding(4)
                .style(move |_| t.surface(t.panel)),
            tooltip::Position::Right,
        ));
    }
    for (label, pages) in sections {
        let mut group = Column::new().spacing(2);
        if !icons_only {
            group = group
                .push(container(heading(label, theme::SMALL).color(t.secondary)).padding([4, 8]));
        }
        for &page in pages {
            let selected = app.page == page;
            let mut content = row![icon(
                page.icon(),
                if selected {
                    t.selected_text
                } else {
                    t.secondary
                },
                theme::NAV_ICON
            )]
            .spacing(8)
            .align_y(Alignment::Center);
            if !icons_only {
                let label = match page {
                    Page::Backup => "Backups",
                    Page::Setup => "Setup",
                    _ => page.title(),
                };
                content = content.push(
                    text(label)
                        .size(theme::TEXT)
                        .wrapping(iced::widget::text::Wrapping::None),
                );
            }
            let item = button(content)
                .width(Fill)
                .height(theme::NAV_CONTROL)
                .padding([4, 8])
                .clip(true)
                .style(move |_, status| t.button(status, selected, true));
            let item = focus_button::wrap(
                item,
                Some(Ui::Navigate(page)),
                if selected { t.selected_text } else { t.accent },
            );
            if icons_only {
                group = group.push(tooltip(
                    item,
                    container(text(page.title()).size(theme::SMALL))
                        .padding(4)
                        .style(move |_| t.surface(t.panel)),
                    tooltip::Position::Right,
                ));
            } else {
                group = group.push(item);
            }
        }
        groups = groups.push(group);
    }
    container(
        scrollable(groups)
            .id(crate::keyboard_focus::SIDEBAR)
            .height(Fill),
    )
    .width(layout.sidebar(app.sidebar_expanded))
    .height(Fill)
    .padding([8, if icons_only { 4 } else { 8 }])
    .style(move |_| t.surface(t.sidebar))
    .into()
}

fn content(app: &App, t: Tokens, layout: Layout) -> Element<'_, Ui> {
    let body = match app.page {
        Page::Overview => overview::overview(app, t),
        Page::Libraries => column![libraries(app, t, layout), research_view::workspace(app, t),]
            .spacing(12)
            .into(),
        Page::Connections => connections(app, t),
        Page::Diagnostics => diagnostics(app, t),
        Page::Settings => settings(app, t, layout),
        Page::Setup => environment_setup(app, t),
        Page::Research | Page::Audit | Page::Duplicates | Page::Evidence | Page::Backup => {
            research_view::workspace(app, t)
        }
    };
    let max_width = match app.page {
        Page::Overview => 840,
        Page::Research | Page::Libraries | Page::Duplicates | Page::Audit | Page::Evidence => 1180,
        _ => 920,
    };
    let title = (app.page != Page::Overview).then(|| heading(app.page.title(), 24));
    scrollable(
        container(
            container(
                column![title, body]
                    .spacing(16)
                    .padding(layout.padding())
                    .width(Fill),
            )
            .width(Fill)
            .max_width(max_width),
        )
        .center_x(Fill),
    )
    .id(crate::keyboard_focus::WORKSPACE)
    .width(Fill)
    .height(Fill)
    .into()
}

fn panel<'a>(title: &'a str, body: impl Into<Element<'a, Ui>>, t: Tokens) -> Element<'a, Ui> {
    column![
        container(heading(title, 15))
            .height(32)
            .padding([0, 10])
            .align_y(Alignment::Center)
            .width(Fill),
        divider(t),
        body.into(),
    ]
    .width(Fill)
    .into()
}

fn list_line<'a>(
    label: &'a str,
    value: impl Into<std::borrow::Cow<'a, str>>,
    value_color: Color,
    alternate: bool,
    t: Tokens,
) -> Element<'a, Ui> {
    let line = row![
        container(text(label).size(theme::TEXT).color(t.secondary)).width(142),
        text(value.into())
            .size(theme::TEXT)
            .color(value_color)
            .width(Fill),
    ]
    .align_y(Alignment::Center)
    .spacing(10);
    container(line)
        .width(Fill)
        .padding([7, 11])
        .style(move |_| t.surface(if alternate { t.alternate } else { t.panel }))
        .into()
}

fn libraries(app: &App, t: Tokens, layout: Layout) -> Element<'_, Ui> {
    if app.discovery != Some(true) || app.libraries.is_empty() {
        let message = if app.discovery == Some(true) {
            "Discovery returned no configured libraries."
        } else {
            "Start the backend and check the Zotero connection to discover libraries."
        };
        return panel(
            "Library browser",
            container(text(message).size(theme::TEXT).color(t.secondary)).padding(12),
            t,
        );
    }
    if layout.narrow() {
        let items =
            app.libraries
                .iter()
                .enumerate()
                .fold(Column::new(), |items, (index, library)| {
                    items.push(
                        container(
                            column![
                                text(&library.name).size(theme::TEXT).width(Fill),
                                text(format!("{}    {}", library.alias, permissions(library)))
                                    .size(theme::SMALL)
                                    .color(t.secondary)
                                    .width(Fill),
                            ]
                            .spacing(3),
                        )
                        .width(Fill)
                        .padding([7, 11])
                        .style(move |_| {
                            t.surface(if index.is_multiple_of(2) {
                                t.panel
                            } else {
                                t.alternate
                            })
                        }),
                    )
                });
        return panel("Configured libraries", items, t);
    }
    let header = row![
        heading("Library", theme::TEXT).width(Fill),
        heading("Alias", theme::TEXT).width(120),
        heading("Permissions", theme::TEXT).width(120),
    ]
    .spacing(10);
    let rows = app.libraries.iter().enumerate().fold(
        column![
            container(header)
                .padding([7, 11])
                .style(move |_| t.surface(t.control)),
        ],
        |rows, (index, library)| {
            rows.push(
                container(
                    row![
                        text(&library.name).size(theme::TEXT).width(Fill),
                        text(&library.alias)
                            .size(theme::TEXT)
                            .width(120)
                            .color(t.secondary),
                        text(permissions(library))
                            .size(theme::TEXT)
                            .width(120)
                            .color(t.secondary),
                    ]
                    .spacing(10),
                )
                .padding([7, 11])
                .width(Fill)
                .style(move |_| {
                    t.surface(if index.is_multiple_of(2) {
                        t.panel
                    } else {
                        t.alternate
                    })
                }),
            )
        },
    );
    panel("Configured libraries", rows, t)
}

fn picker_style(t: Tokens, status: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        text_color: t.text,
        placeholder_color: t.secondary,
        handle_color: t.accent,
        background: t.control.into(),
        border: t.control_border(!matches!(status, pick_list::Status::Active)),
    }
}

fn permissions(library: &backend::Library) -> &'static str {
    match (library.read, library.write) {
        (true, true) => "Read and write",
        (true, false) => "Read only",
        _ => "Unavailable",
    }
}

fn connections(app: &App, t: Tokens) -> Element<'_, Ui> {
    let check = match app.jar_present {
        Some(true) => "Found",
        Some(false) => "Missing",
        None => "Checking",
    };
    let backend = panel(
        "Local Java backend",
        column![
            list_line("Backend JAR", check, t.text, false, t),
            list_line(
                "Managed session",
                backend_status(app),
                backend_color(app, t),
                true,
                t
            ),
            list_line(
                "Zotero discovery",
                zotero_status(app, false),
                t.text,
                false,
                t
            ),
            container(
                Row::new()
                    .push(action("Check JAR", t, (!app.probing).then_some(Ui::Probe)))
                    .push(action(backend_action(app), t, backend_control(app)))
                    .push(action(
                        "Check Zotero",
                        t,
                        (app.activity.is_none() && app.client.is_some()).then_some(Ui::Discover)
                    ))
                    .spacing(8)
                    .wrap()
            )
            .padding(11),
        ],
        t,
    );
    column![backend, chatgpt::controls(app, t)]
        .spacing(15)
        .into()
}

fn diagnostics(app: &App, t: Tokens) -> Element<'_, Ui> {
    let (code, detail, color) = if let Some(problem) = app.problem {
        let code = serde_json::to_value(problem)
            .ok()
            .and_then(|data| data.as_str().map(str::to_owned))
            .unwrap_or_default();
        (code, problem.description(), t.error)
    } else {
        (
            "—".to_owned(),
            "No desktop operation has reported a problem in this session.",
            t.secondary,
        )
    };
    column![
        panel(
            "Latest diagnostic",
            column![
                list_line("Code", code, color, false, t),
                container(text(detail).size(theme::TEXT).color(t.text)).padding([8, 11]),
            ],
            t
        ),
        panel(
            "Keyboard controls",
            column![
                list_line(
                    "Alt+↑ / Alt+↓",
                    "Move through the sidebar",
                    t.text,
                    false,
                    t
                ),
                list_line(
                    "Alt+B / Alt+R",
                    "Start or stop backend / Check connection",
                    t.text,
                    true,
                    t
                ),
                list_line(
                    "Alt+T / Alt+J",
                    "Cycle appearance / Check JAR",
                    t.text,
                    false,
                    t
                ),
                list_line(
                    "Alt+S / Alt+D",
                    "Open Settings / Diagnostics",
                    t.text,
                    true,
                    t
                ),
                list_line("Tab / Shift+Tab", "Move focus", t.text, false, t),
                list_line("Enter / Space", "Activate focused button", t.text, true, t),
                list_line("Ctrl+F", "Find references", t.text, false, t),
                list_line("F9", "Toggle reading view", t.text, true, t),
                list_line("Alt+Left", "Go back one result", t.text, false, t),
            ],
            t
        ),
    ]
    .spacing(15)
    .into()
}

fn settings(app: &App, t: Tokens, layout: Layout) -> Element<'_, Ui> {
    let choices: Element<'_, Ui> = if layout.narrow() {
        pick_list(Preference::ALL, Some(app.config.theme), Ui::ChooseTheme)
            .text_size(theme::TEXT)
            .padding([6, 8])
            .style(move |_, status| picker_style(t, status))
            .into()
    } else {
        Preference::ALL
            .into_iter()
            .fold(Row::new().spacing(6), |items, preference| {
                let selected = preference == app.config.theme;
                let choice = button(
                    text(preference.to_string())
                        .size(theme::TEXT)
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .height(theme::CONTROL)
                .padding([6, 8])
                .clip(true)
                .style(move |_, status| t.button(status, selected, false));
                items.push(focus_button::wrap(
                    choice,
                    Some(Ui::ChooseTheme(preference)),
                    if selected { t.selected_text } else { t.accent },
                ))
            })
            .wrap()
            .into()
    };
    let mut appearance = Column::new().spacing(6).push(choices);
    if app.appearance_error {
        appearance = appearance.push(
            text("The theme is active for this session. Its preference could not be saved.")
                .size(theme::SMALL)
                .color(t.error),
        );
    }
    let appearance = panel("Appearance", container(appearance).padding(11), t);
    let fields = [
        (
            "Backend JAR",
            "/absolute/path/to/mnemosyne.jar",
            app.draft.jar.as_str(),
            Field::Jar,
        ),
        (
            "Personal library",
            "Numeric user ID or auto",
            app.draft.user.as_str(),
            Field::User,
        ),
        (
            "Group libraries",
            "Comma-separated group IDs or auto",
            app.draft.groups.as_str(),
            Field::Groups,
        ),
        (
            "Proxy",
            "Direct HTTPS unless supplied through the environment",
            app.draft.proxy.as_str(),
            Field::Proxy,
        ),
        (
            "Maintenance",
            "Optional private directory, e.g. /home/me/maintenance",
            app.draft.maintenance_dir.as_str(),
            Field::Maintenance,
        ),
    ];
    let inputs = fields.into_iter().fold(
        Column::new().spacing(8),
        |items, (label, hint, value, field)| {
            let label = text(label).size(theme::TEXT).color(t.secondary);
            let field = text_input(hint, value)
                .size(theme::TEXT)
                .padding([6, 8])
                .width(Fill)
                .on_input(move |value| Ui::Edit(field, value))
                .on_submit(Ui::Save)
                .style(move |_, status| t.input(status));
            if layout.narrow() {
                items.push(column![label, field].spacing(4))
            } else {
                items.push(
                    row![label.width(125), field]
                        .align_y(Alignment::Center)
                        .spacing(10),
                )
            }
        },
    );
    let can_connect = app.jar_present == Some(true)
        && !app.needs_setup()
        && app.client.is_none()
        && app.activity.is_none()
        && app.draft.jar == app.config.jar
        && app.draft.user == app.config.user
        && app.draft.groups == app.config.groups
        && app.draft.proxy == app.config.proxy
        && app.draft.maintenance_dir == app.config.maintenance_dir;
    let mut details = column![
        inputs,
        text("For archive checks and backups, enter an existing private directory you own (0700). Save and reconnect to use the bundled worker. Leave blank to disable it.")
            .size(theme::SMALL).color(t.secondary),
        text("Leave Proxy empty for direct HTTPS unless set at launch. For a proxy, enter a host and port such as socks5h://127.0.0.1:1080 or http://127.0.0.1:8080. Omit credentials.")
            .size(theme::SMALL).color(t.secondary),
        row![
            text(if app.draft.manual_start { "Connect manually on launch" } else { "Connect on launch with a saved backend and library routes" })
                .size(theme::TEXT).width(Fill),
            action(if app.draft.manual_start { "Use automatic start" } else { "Use manual start" }, t, Some(Ui::ToggleManualStart)),
        ].align_y(Alignment::Center).spacing(8),
        text("Save to approve the backend for the next session. Manage your Zotero key in Setup.")
            .size(theme::SMALL)
            .color(t.secondary),
        row![
            action("Setup", t, Some(Ui::Navigate(Page::Setup))),
            can_connect.then(|| action("Connect to Zotero", t, app.can_start().then_some(Ui::Connect))),
            primary_action("Save settings", t, Some(Ui::Save)),
        ]
        .spacing(8)
        .wrap(),
    ]
    .spacing(12);
    if app.activity.is_some() {
        details = details.push(
            text(backend_status(app))
                .size(theme::TEXT)
                .color(t.secondary),
        );
    } else if let Some(problem) = app.problem {
        details = details.push(text(problem.description()).size(theme::TEXT).color(t.error));
    } else if app.client.is_some() {
        details = details.push(action("Overview", t, Some(Ui::Navigate(Page::Overview))));
    }
    if let Some(note) = app.settings_message {
        details = details.push(text(note).size(theme::SMALL).color(t.secondary));
    }
    column![
        appearance,
        panel("Backend settings", container(details).padding(11), t)
    ]
    .spacing(15)
    .into()
}

fn backend_control(app: &App) -> Option<Ui> {
    if app.needs_setup() && app.page == Page::Setup {
        return None;
    }
    (!app.closing
        && (app.cancel.is_some()
            || (app.activity.is_none() && (app.client.is_some() || app.can_start()))))
    .then_some(Ui::StartStop)
}

fn backend_action(app: &App) -> &'static str {
    match (app.activity, app.client.is_some()) {
        (Some(Activity::Starting), _) => "Cancel startup",
        (Some(Activity::Stopping), _) => "Stopping…",
        (Some(Activity::Discovering | Activity::Reading), _) => "Cancel and stop",
        (_, true) => "Stop backend",
        _ if app.needs_setup() => "Set up Zotero",
        _ => "Start backend",
    }
}

fn backend_status(app: &App) -> &'static str {
    match (app.activity, app.client.is_some()) {
        (Some(Activity::Starting), _) => "Backend starting",
        (Some(Activity::Stopping), _) => "Backend stopping",
        (Some(Activity::Discovering | Activity::Reading), _) | (_, true) => "Backend ready",
        _ if matches!(
            app.problem,
            Some(
                backend::Problem::RoutesMissing
                    | backend::Problem::Settings
                    | backend::Problem::CredentialsUnavailable
            )
        ) =>
        {
            "Setup required"
        }
        _ if app.problem.is_some() => "Backend unavailable",
        _ => "Backend stopped",
    }
}

fn backend_color(app: &App, t: Tokens) -> Color {
    if app.client.is_some()
        || matches!(
            app.activity,
            Some(Activity::Discovering | Activity::Reading)
        )
    {
        t.success
    } else if app
        .problem
        .is_some_and(|problem| problem != backend::Problem::ZoteroDiscovery)
    {
        t.error
    } else {
        t.secondary
    }
}

fn zotero_status(app: &App, compact: bool) -> &'static str {
    if app.activity == Some(Activity::Discovering) {
        return "Checking Zotero";
    }
    match app.discovery {
        Some(true) if app.libraries.iter().any(|library| library.read) => {
            if compact {
                "Zotero verified"
            } else {
                "Zotero discovery verified"
            }
        }
        Some(true) if compact => "No readable grants",
        Some(true) => "No readable library grants confirmed",
        Some(false) if compact => "Zotero unavailable",
        Some(false) => "Zotero discovery unavailable",
        None => "Zotero not checked",
    }
}

fn environment_setup(app: &App, t: Tokens) -> Element<'_, Ui> {
    let notice = if app.environment_scanning {
        "Checking standard installation locations and registered runtimes…"
    } else {
        "Check installed software and connection settings on this computer."
    };
    let actions = container(
        row![
            action(
                "Rescan",
                t,
                (!app.environment_scanning).then_some(Ui::ScanEnvironment)
            ),
            action("Connections", t, Some(Ui::Navigate(Page::Connections))),
        ]
        .spacing(7)
        .wrap(),
    )
    .padding([0, 11]);
    let connection = match app.discovery {
        Some(true) if app.libraries.iter().any(|library| library.read) => Some(Status::Verified),
        Some(true) => Some(Status::Unauthorized),
        Some(false) => Some(Status::Unavailable),
        None if app.problem == Some(backend::Problem::CredentialsUnavailable) => {
            Some(Status::Unauthorized)
        }
        None => None,
    };
    let connection_text = if app.activity == Some(Activity::Discovering) {
        "Checking Zotero"
    } else {
        connection.map_or("Zotero not checked", Status::label)
    };
    let mut results = column![
        container(text(notice).size(theme::TEXT).color(t.secondary)).padding(11),
        actions,
        list_line("Zotero connection", connection_text, t.secondary, false, t),
    ];
    if let Some(report) = &app.environment {
        for (index, entry) in report.findings.iter().enumerate() {
            let color = match entry.status {
                Status::Verified => t.success,
                Status::Unauthorized => t.warning,
                Status::Detected
                | Status::Unavailable
                | Status::NotConfigured
                | Status::External => t.secondary,
            };
            results = results.push(
                container(
                    column![
                        row![
                            heading(entry.component, theme::TEXT).width(Fill),
                            text(entry.status.label()).size(theme::SMALL).color(color),
                        ]
                        .spacing(6),
                        text(entry.detail).size(theme::SMALL).color(t.secondary),
                    ]
                    .spacing(3),
                )
                .width(Fill)
                .padding([7, 11])
                .style(move |_| {
                    t.surface(if index.is_multiple_of(2) {
                        t.panel
                    } else {
                        t.alternate
                    })
                }),
            );
        }
    }
    let appearance = match app.mode {
        iced::theme::Mode::Light => "Light preference detected",
        iced::theme::Mode::Dark => "Dark preference detected",
        _ => "System preference unavailable",
    };
    results = results.push(list_line(
        "System appearance",
        appearance,
        t.secondary,
        false,
        t,
    ));
    let automatic = app.offer_automatic_routes();
    let review_label = if automatic {
        "Review path and automatic discovery"
    } else {
        "Review this path"
    };
    let guidance = if app.environment_scanning {
        "Looking for the local backend…"
    } else if automatic {
        "Review a JAR and save it in Settings. Automatic discovery uses your Zotero key to find personal and group libraries."
    } else {
        "Review and save a path in Settings to use it for the next session."
    };
    let mut candidates = column![text(guidance).size(theme::TEXT).color(t.secondary)].spacing(8);
    if let Some(report) = &app.environment {
        for jar in &report.jars {
            candidates = candidates.push(
                column![
                    text(jar.to_string_lossy())
                        .size(theme::TEXT)
                        .width(Fill)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                    action(
                        review_label,
                        t,
                        jar.to_str().map(|_| Ui::ReviewJar(jar.clone()))
                    ),
                ]
                .spacing(4),
            );
        }
        if report.jars.is_empty() {
            candidates = candidates
                .push(text("Use Settings to enter an approved JAR path.").size(theme::SMALL));
        }
    }
    candidates = candidates.push(
        row![
            action("Manual settings", t, Some(Ui::Navigate(Page::Settings))),
            action(
                "Use automatic discovery",
                t,
                Some(Ui::PrepareAutomaticRoutes)
            ),
        ]
        .spacing(8)
        .wrap(),
    );
    let mut credential = column![
        text("Save a read-scoped key in Linux Secret Service. A launch-time ZOTERO_API_KEY takes priority.")
            .size(theme::TEXT).color(t.secondary),
        text(crate::keyring::ZOTERO_KEYS).size(theme::SMALL).color(t.accent),
        text_input("Zotero API key", &app.key_input).secure(true).size(theme::TEXT)
            .padding([6, 8]).style(move |_, status| t.input(status))
            .on_submit_maybe((!app.keyring_busy && !app.key_input.is_empty()).then_some(Ui::StoreKey))
            .on_input_maybe((!app.keyring_busy).then_some(Ui::EditKey)),
        row![
            action("Save or replace key", t, (!app.keyring_busy && !app.key_input.is_empty()).then_some(Ui::StoreKey)),
            action(if app.confirm_key_removal { "Confirm key removal" } else { "Remove stored key" },
                t, (!app.keyring_busy).then_some(Ui::RemoveKey)),
            action("Copy Zotero key page URL", t, Some(Ui::CopyKeyPage)),
        ].spacing(7).wrap(),
    ].spacing(8);
    if let Some((message, success)) = app.keyring_message {
        credential = credential.push(text(message).size(theme::SMALL).color(if success {
            t.success
        } else {
            t.error
        }));
    }
    let mut setup = Column::new().spacing(12);
    if let Some(problem) = app.problem {
        setup = setup.push(text(problem.description()).size(theme::TEXT).color(t.error));
    }
    if !app.needs_setup() {
        let next = if app.activity.is_some() {
            primary_action(backend_action(app), t, backend_control(app))
        } else if app.libraries.iter().any(|library| library.read) {
            primary_action("Open libraries", t, Some(Ui::Navigate(Page::Libraries)))
        } else if app.client.is_some() {
            primary_action("Check Zotero", t, Some(Ui::Discover))
        } else {
            primary_action(
                "Connect to Zotero",
                t,
                (app.can_start() && app.jar_present == Some(true)).then_some(Ui::Connect),
            )
        };
        setup = setup.push(next);
    }
    let backend = panel("Local backend", container(candidates).padding(12), t);
    let access = panel("Zotero authorization", container(credential).padding(12), t);
    setup = if app.needs_setup() {
        setup.push(backend).push(access)
    } else {
        setup.push(access).push(backend)
    };
    setup.push(panel("Local environment", results, t)).into()
}
