use super::{action, list_line, panel, primary_action};
use crate::{
    App, Ui,
    theme::{self, Tokens},
    tunnel::Action,
};
use iced::{
    Element,
    widget::{Row, column, container, text, text_input},
};

pub(super) fn controls(app: &App, t: Tokens) -> Element<'_, Ui> {
    let tunnel = &app.tunnel;
    let enabled = app.config.chatgpt;
    let idle = !tunnel.saving && !app.closing;
    let button = |event| idle.then_some(Ui::Tunnel(event));
    let mut controls = column![
        text(tunnel.status.help())
            .size(theme::TEXT)
            .color(t.secondary),
    ]
    .spacing(9);
    let mut actions = Row::new().spacing(8);
    if !tunnel.running() {
        let inherited = std::env::var_os("CONTROL_PLANE_API_KEY").is_some_and(|s| !s.is_empty());
        controls = controls.push(
            text("Enable only if you trust the mnemosyne tunnel profile and its server. They receive your Zotero key and library settings. Use a read-only Zotero key.")
                .size(theme::SMALL).color(t.secondary),
        );
        if inherited {
            controls =
                controls.push(text("Using the runtime key supplied at launch.").size(theme::SMALL));
        } else {
            controls = controls.push(
                text_input(
                    "Tunnel runtime key • saved in Linux Secret Service",
                    &tunnel.input,
                )
                .secure(true)
                .size(theme::TEXT)
                .padding([6, 8])
                .on_input_maybe(idle.then_some(|key| Ui::Tunnel(Action::Edit(key))))
                .style(move |_, status| t.input(status)),
            );
        }
        let (label, event) = if !tunnel.input.is_empty() {
            ("Save and enable", Action::Enable)
        } else if enabled {
            ("Retry", Action::Retry)
        } else {
            ("Enable with existing key", Action::Enable)
        };
        actions = actions.push(primary_action(label, t, button(event)));
    }
    if enabled {
        actions = actions.push(action("Disable tunnel", t, button(Action::Disable)));
    } else {
        let label = if tunnel.confirm_forget {
            "Confirm removal"
        } else {
            "Forget stored key"
        };
        actions = actions.push(action(label, t, button(Action::Forget)));
    }
    controls = controls.push(actions.wrap());
    if let Some(message) = tunnel.notice {
        controls = controls.push(text(message).size(theme::TEXT).color(t.text));
    }
    panel(
        "ChatGPT tunnel",
        column![
            list_line("mnemosyne", tunnel.status.label(enabled), t.text, false, t),
            container(controls).padding(11)
        ],
        t,
    )
}
