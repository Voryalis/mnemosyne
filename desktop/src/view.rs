use crate::{
    Activity, App, Field, Page, Preference, Ui, backend,
    icons::{Icon, icon},
    theme::{self, Tokens},
};
use iced::{
    Alignment, Color, Element, Fill, font,
    widget::{
        Button, Column, Row, button, column, container, row, rule, scrollable, text, text_input,
    },
};

pub fn view(app: &App) -> Element<'_, Ui> {
    let t = app.palette();
    let toolbar = container(
        row![
            icon(Icon::Mark, t.accent, 22),
            heading("MNEMOSYNE", 15),
            iced::widget::Space::new().width(Fill),
            action(
                "Check connection",
                t,
                (app.client.is_some() && app.activity.is_none()).then_some(Ui::Discover)
            ),
            action(backend_action(app), t, backend_control(app)),
            action("Settings", t, Some(Ui::Navigate(Page::Settings))),
        ]
        .align_y(Alignment::Center)
        .spacing(8),
    )
    .height(theme::TOOLBAR)
    .width(Fill)
    .padding([0, 13])
    .align_y(Alignment::Center)
    .style(move |_| t.toolbar());
    let middle = row![
        sidebar(app, t),
        rule::vertical(1).style(move |_| iced::widget::rule::Style {
            color: t.border,
            radius: 0.0.into(),
            fill_mode: rule::FillMode::Full,
            snap: true
        }),
        content(app, t)
    ]
    .height(Fill);
    let status = container(
        row![
            text(backend_status(app))
                .size(theme::SMALL)
                .color(backend_color(app, t)),
            text("│").size(theme::SMALL).color(t.strong_border),
            text(zotero_status(app))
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

fn action(label: &str, t: Tokens, on_press: Option<Ui>) -> Button<'_, Ui> {
    button(text(label).size(theme::TEXT))
        .height(theme::CONTROL)
        .padding([6, 10])
        .on_press_maybe(on_press)
        .style(move |_, status| t.button(status, false, false))
}

fn sidebar(app: &App, t: Tokens) -> Element<'_, Ui> {
    let sections = [
        ("WORKSPACE", &Page::ALL[..3]),
        ("MAINTENANCE", &Page::ALL[3..7]),
        ("SYSTEM", &Page::ALL[7..]),
    ];
    let groups = sections
        .into_iter()
        .fold(Column::new().spacing(16), |groups, (label, pages)| {
            let items = pages.iter().fold(Column::new().spacing(2), |items, &page| {
                let selected = app.page == page;
                items.push(
                    button(
                        row![
                            icon(
                                page.icon(),
                                if selected { t.selected_text } else { t.accent },
                                15
                            ),
                            text(page.title()).size(theme::TEXT),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Fill)
                    .height(theme::CONTROL)
                    .padding([6, 8])
                    .on_press_with(move || Ui::Navigate(page))
                    .style(move |_, status| t.button(status, selected, true)),
                )
            });
            groups.push(
                column![
                    container(heading(label, theme::SMALL).color(t.secondary)).padding([3, 8]),
                    items,
                ]
                .spacing(3),
            )
        });
    container(scrollable(groups).height(Fill))
        .width(theme::SIDEBAR)
        .height(Fill)
        .padding([13, 9])
        .style(move |_| t.surface(t.sidebar))
        .into()
}

fn content(app: &App, t: Tokens) -> Element<'_, Ui> {
    let body = match app.page {
        Page::Overview => overview(app, t),
        Page::Libraries => libraries(app, t),
        Page::Connections => connections(app, t),
        Page::Diagnostics => diagnostics(app, t),
        Page::Settings => settings(app, t),
        Page::Research => unavailable(
            "Search, document retrieval and citations are available through the MCP research tools.",
            t,
        ),
        Page::Audit => unavailable(
            "Desktop library health reporting is planned. Use MCP to inspect individual library records.",
            t,
        ),
        Page::Duplicates => unavailable(
            "Use MCP for duplicate detection and consolidation previews. Applying a plan requires reviewing the changes and providing its exact confirmation.",
            t,
        ),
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
        column![heading(app.page.title(), 25), body]
            .spacing(16)
            .padding(22)
            .width(Fill),
    )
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
            radius: 3.0.into(),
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
        container(text(label).size(theme::TEXT).color(t.secondary)).width(190),
        text(value.into())
            .size(theme::TEXT)
            .color(value_color)
            .width(Fill),
    ]
    .align_y(Alignment::Center)
    .spacing(10);
    container(line)
        .width(Fill)
        .height(32)
        .padding([6, 11])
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
        list_line("Zotero connectivity", zotero_status(app), t.text, false, t),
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
    let explanation = if app.client.is_some() {
        "Check the Zotero connection to refresh library names and permissions."
    } else if app.jar_present == Some(true) {
        "Start the backend to open a private local MCP session. Library discovery becomes available after the session is ready."
    } else {
        "Select the built MNEMOSYNE JAR and configure a Zotero library in Settings to connect this desktop."
    };
    let next_action = if app.client.is_some() {
        action(
            "Check connection",
            t,
            app.activity.is_none().then_some(Ui::Discover),
        )
    } else if app.jar_present == Some(true) {
        action("Start backend", t, backend_control(app))
    } else {
        action("Open Settings", t, Some(Ui::Navigate(Page::Settings)))
    };
    column![
        panel("Workspace status", info, t),
        panel(
            "Connection setup",
            container(
                column![
                    text(explanation).size(theme::TEXT).color(t.secondary),
                    next_action,
                ]
                .spacing(12)
            )
            .padding(12),
            t
        ),
    ]
    .spacing(15)
    .into()
}

fn libraries(app: &App, t: Tokens) -> Element<'_, Ui> {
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
            let permission = match (library.read, library.write) {
                (true, true) => "Read and write",
                (true, false) => "Read only",
                _ => "Unavailable",
            };
            rows.push(
                container(
                    row![
                        text(&library.name).size(theme::TEXT).width(Fill),
                        text(&library.alias)
                            .size(theme::TEXT)
                            .width(120)
                            .color(t.secondary),
                        text(permission)
                            .size(theme::TEXT)
                            .width(120)
                            .color(t.secondary),
                    ]
                    .spacing(10),
                )
                .padding([7, 11])
                .width(Fill)
                .style(move |_| t.surface(if index % 2 == 0 { t.panel } else { t.alternate })),
            )
        },
    );
    panel("Configured libraries", rows, t)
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
            list_line("Zotero discovery", zotero_status(app), t.text, false, t),
            container(
                Row::new()
                    .push(action("Check JAR", t, (!app.probing).then_some(Ui::Probe)))
                    .push(action(backend_action(app), t, backend_control(app)))
                    .push(action(
                        "Check connection",
                        t,
                        (app.activity.is_none() && app.client.is_some()).then_some(Ui::Discover)
                    ))
                    .spacing(8)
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
                list_line(
                    "Tab / Shift+Tab",
                    "Move between configuration fields",
                    t.text,
                    false,
                    t
                ),
            ],
            t
        ),
    ]
    .spacing(15)
    .into()
}

fn settings(app: &App, t: Tokens) -> Element<'_, Ui> {
    let buttons = Preference::ALL
        .into_iter()
        .fold(Row::new().spacing(6), |items, preference| {
            items.push(
                button(text(preference.to_string()).size(theme::TEXT))
                    .height(theme::CONTROL)
                    .padding([6, 8])
                    .on_press_with(move || Ui::ChooseTheme(preference))
                    .style(move |_, status| {
                        t.button(status, preference == app.config.theme, false)
                    }),
            )
        });
    let appearance = panel("Appearance", container(buttons).padding(11), t);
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
            items.push(
                row![
                    text(label).size(theme::TEXT).color(t.secondary).width(125),
                    text_input(hint, value)
                        .size(theme::TEXT)
                        .padding([6, 8])
                        .on_input(move |value| Ui::Edit(field, value))
                        .on_submit(Ui::Save)
                        .style(move |_, status| t.input(status)),
                ]
                .align_y(Alignment::Center)
                .spacing(10),
            )
        },
    );
    let mut details = column![
        inputs,
        text("Credentials use the launch environment or Linux Secret Service. Backend changes take effect on the next start.").size(theme::SMALL).color(t.secondary),
        action("Save settings", t, Some(Ui::Save)),
    ].spacing(12);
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
    (!app.closing && (app.activity.is_none() || app.cancel.is_some())).then_some(Ui::StartStop)
}

fn backend_action(app: &App) -> &'static str {
    match (app.activity, app.client.is_some()) {
        (Some(Activity::Starting), _) => "Cancel startup",
        (Some(Activity::Stopping), _) => "Stopping…",
        (Some(Activity::Discovering), _) => "Cancel and stop",
        (_, true) => "Stop backend",
        _ => "Start backend",
    }
}

fn backend_status(app: &App) -> &'static str {
    match (app.activity, app.client.is_some()) {
        (Some(Activity::Starting), _) => "Backend starting",
        (Some(Activity::Stopping), _) => "Backend stopping",
        (Some(Activity::Discovering), _) | (_, true) => "Backend ready",
        _ if app.problem.is_some() => "Backend unavailable",
        _ => "Backend stopped",
    }
}

fn backend_color(app: &App, t: Tokens) -> Color {
    if app.client.is_some() || app.activity == Some(Activity::Discovering) {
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

fn zotero_status(app: &App) -> &'static str {
    if app.activity == Some(Activity::Discovering) {
        return "Checking Zotero";
    }
    match app.discovery {
        Some(true) if app.libraries.iter().any(|library| library.read) => {
            "Zotero discovery verified"
        }
        Some(true) => "No readable library grants confirmed",
        Some(false) => "Zotero discovery unavailable",
        None => "Zotero not checked",
    }
}
