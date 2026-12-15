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
            container(text("Settings · Alt+S").size(theme::SMALL))
                .padding(4)
                .style(move |_| t.surface(t.panel)),
            tooltip::Position::Bottom,
        )
        .into()
    } else {
        action("Settings", t, Some(Ui::Navigate(Page::Settings)))
    };
    let toolbar = container(
        row![
            icon(Icon::Mark, t.accent, 22),
            heading("MNEMOSYNE", 16),
            iced::widget::Space::new().width(Fill),
            action(
                "Check Zotero",
                t,
                (app.client.is_some() && app.activity.is_none()).then_some(Ui::Discover)
            ),
            action(backend_action(app), t, backend_control(app)),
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
            "Expand navigation · Alt+M"
        } else {
            "Collapse navigation · Alt+M"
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
        Page::Overview => overview(app, t),
        Page::Libraries => column![libraries(app, t, layout), research_view::workspace(app, t),]
            .spacing(12)
            .into(),
        Page::Connections => connections(app, t),
        Page::Diagnostics => diagnostics(app, t),
        Page::Settings => settings(app, t, layout),
        Page::Setup => environment_setup(app, t),
        Page::Research => research_view::workspace(app, t),
        Page::Audit => unavailable(
            "Desktop library health reporting is planned. Use MCP to inspect individual library records.",
            t,
        ),
        Page::Duplicates => research_view::workspace(app, t),
        Page::Evidence => unavailable(
            "Use MCP to preview staged evidence and verify archive bytes, SHA-256 hashes and the compliance index.",
            t,
        ),
        Page::Backup => unavailable(
            "Use MCP to list private backups, preview recovery and confirm eligible restorations.",
            t,
        ),
    };
    scrollable(
        column![heading(app.page.title(), 24), body]
            .spacing(16)
            .padding(layout.padding())
            .width(Fill),
    )
    .id(crate::keyboard_focus::WORKSPACE)
    .width(Fill)
    .height(Fill)
    .into()
}

fn panel<'a>(title: &'a str, body: impl Into<Element<'a, Ui>>, t: Tokens) -> Element<'a, Ui> {
    container(column![
        container(heading(title, theme::TEXT))
            .height(32)
            .padding([0, 11])
            .align_y(Alignment::Center)
            .width(Fill)
            .style(move |_| t.surface(t.control)),
        divider(t),
        body.into(),
    ])
    .width(Fill)
    .style(move |_| container::Style {
        border: iced::Border {
            color: t.border,
            width: 1.0,
            radius: theme::PANEL_RADIUS.into(),
        },
        ..t.surface(t.panel)
    })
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

fn overview(app: &App, t: Tokens) -> Element<'_, Ui> {
    let version = app
        .client
        .as_ref()
        .map_or("Unavailable", |client| &client.version);
    let info = column![
        list_line("Backend version", version, t.text, false, t),
        list_line(
            "MCP session",
            backend_status(app),
            backend_color(app, t),
            true,
            t
        ),
        list_line(
            "Zotero connectivity",
            zotero_status(app, false),
            t.text,
            false,
            t
        ),
        list_line("Access mode", "Read-only", t.text, true, t),
        list_line(
            "Discovered libraries",
            if app.discovery == Some(true) {
                app.libraries
                    .iter()
                    .filter(|library| library.read)
                    .count()
                    .to_string()
            } else {
                "Unavailable".into()
            },
            t.text,
            false,
            t
        ),
    ];
    let setup = Some(Ui::Navigate(Page::Setup));
    let (explanation, primary, secondary) = if app.libraries.iter().any(|library| library.read) {
        (
            "Browse collections and references, or press Ctrl+F to search.",
            primary_action("Open libraries", t, Some(Ui::Navigate(Page::Libraries))),
            action(
                "Check Zotero",
                t,
                app.activity.is_none().then_some(Ui::Discover),
            ),
        )
    } else if app.client.is_some() {
        (
            if app.discovery == Some(true) {
                "Check that your Zotero key has read access to a personal or group library."
            } else {
                "Check Zotero to load library names and permissions."
            },
            primary_action(
                "Check Zotero",
                t,
                app.activity.is_none().then_some(Ui::Discover),
            ),
            action("Setup", t, setup),
        )
    } else if app.needs_setup() {
        (
            "Choose a local backend and set up read access to your Zotero libraries.",
            primary_action("Set up Zotero", t, setup),
            action("Manual settings", t, Some(Ui::Navigate(Page::Settings))),
        )
    } else {
        (
            "Start a local read-only session, then check Zotero.",
            primary_action(backend_action(app), t, backend_control(app)),
            action("Setup", t, setup),
        )
    };
    let (message, color) = match app.problem {
        Some(problem) => (problem.description(), t.error),
        None => (explanation, t.secondary),
    };
    column![
        panel(
            "Zotero workspace",
            container(
                column![
                    text(message).size(theme::TEXT).color(color),
                    row![primary, secondary].spacing(8).wrap(),
                ]
                .spacing(12)
            )
            .padding(12),
            t
        ),
        panel("Workspace status", info, t),
    ]
    .spacing(12)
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
                                text(format!("{}  ·  {}", library.alias, permissions(library)))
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
    panel(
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
    )
}

fn unavailable(message: &str, t: Tokens) -> Element<'_, Ui> {
    panel(
        "Desktop controls unavailable",
        container(text(message).size(theme::TEXT).color(t.secondary)).padding(12),
        t,
    )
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
    let mut details = column![
        inputs,
        text("Save to approve the backend for the next session. Manage your Zotero key in Setup.")
            .size(theme::SMALL)
            .color(t.secondary),
        row![
            action("Setup", t, Some(Ui::Navigate(Page::Setup))),
            primary_action("Save settings", t, Some(Ui::Save)),
        ]
        .spacing(8)
        .wrap(),
    ]
    .spacing(12);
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
        let next = if app.libraries.iter().any(|library| library.read) {
            primary_action("Open libraries", t, Some(Ui::Navigate(Page::Libraries)))
        } else if app.client.is_some() {
            primary_action("Check Zotero", t, Some(Ui::Discover))
        } else {
            primary_action(backend_action(app), t, backend_control(app))
        };
        setup = setup.push(next);
    }
    setup
        .push(panel("Local backend", container(candidates).padding(12), t))
        .push(panel(
            "Zotero authorization",
            container(credential).padding(12),
            t,
        ))
        .push(panel("Local environment", results, t))
        .into()
}
