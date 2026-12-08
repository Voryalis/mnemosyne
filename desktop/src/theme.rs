use crate::config::Preference;
use iced::{
    Background, Border, Color, Gradient, Radians, Theme, gradient, theme,
    widget::{button, container, text_input},
};

#[derive(Clone, Copy)]
pub struct Tokens {
    pub window: Color,
    pub sidebar: Color,
    pub panel: Color,
    pub control: Color,
    pub toolbar_top: Color,
    pub toolbar_bottom: Color,
    pub border: Color,
    pub strong_border: Color,
    pub selected: Color,
    pub selected_text: Color,
    pub input_selection: Color,
    pub accent: Color,
    pub text: Color,
    pub secondary: Color,
    pub muted: Color,
    pub alternate: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
}

const fn rgb(value: u32) -> Color {
    Color::from_rgb(
        ((value >> 16) & 255) as f32 / 255.0,
        ((value >> 8) & 255) as f32 / 255.0,
        (value & 255) as f32 / 255.0,
    )
}

const NIVORYTH: Tokens = Tokens {
    window: rgb(0x0D141D),
    sidebar: rgb(0x131E2B),
    panel: rgb(0x192635),
    control: rgb(0x243449),
    toolbar_top: rgb(0x2C3D51),
    toolbar_bottom: rgb(0x192635),
    border: rgb(0x34475C),
    strong_border: rgb(0x687D93),
    selected: rgb(0x294763),
    selected_text: rgb(0xDCE8F3),
    input_selection: rgb(0x294763),
    accent: rgb(0x82B4DC),
    text: rgb(0xDCE8F3),
    secondary: rgb(0x9DB1C6),
    muted: rgb(0x8299B0),
    alternate: rgb(0x162230),
    success: rgb(0x73B5A0),
    warning: rgb(0xD5B780),
    error: rgb(0xD98C96),
};
const AQUA: Tokens = Tokens {
    window: rgb(0xEBEBEB),
    sidebar: rgb(0xD6D6D6),
    panel: rgb(0xFFFFFF),
    control: rgb(0xF8F8F8),
    toolbar_top: rgb(0xE3E3E3),
    toolbar_bottom: rgb(0xB8B8B8),
    border: rgb(0xAAAAAA),
    strong_border: rgb(0x656565),
    selected: rgb(0x35618B),
    selected_text: Color::WHITE,
    input_selection: rgb(0xA8C8E6),
    accent: rgb(0x244E76),
    text: rgb(0x262626),
    secondary: rgb(0x4B4B4B),
    muted: rgb(0x565656),
    alternate: rgb(0xEFF3F8),
    success: rgb(0x175844),
    warning: rgb(0x654619),
    error: rgb(0x8C353E),
};
const OBSIDIAN: Tokens = Tokens {
    window: rgb(0x090909),
    sidebar: rgb(0x151515),
    panel: rgb(0x111111),
    control: rgb(0x262626),
    toolbar_top: rgb(0x303030),
    toolbar_bottom: rgb(0x1B1B1B),
    border: rgb(0x424242),
    strong_border: rgb(0x8F8F8F),
    selected: rgb(0x384F6A),
    selected_text: rgb(0xF1F3F6),
    input_selection: rgb(0x384F6A),
    accent: rgb(0x9EBCD8),
    text: rgb(0xE8E8E8),
    secondary: rgb(0xB8B8B8),
    muted: rgb(0xA2A2A2),
    alternate: rgb(0x191919),
    success: rgb(0x89B8A8),
    warning: rgb(0xD1B78E),
    error: rgb(0xDBA0A6),
};
pub const TEXT: u32 = 13;
pub const SMALL: u32 = 12;
pub const TOOLBAR: u32 = 48;
pub const STATUS: u32 = 29;
pub const CONTROL: u32 = 29;

pub fn effective(preference: Preference, system: theme::Mode) -> Preference {
    match (preference, system) {
        (Preference::System, theme::Mode::Light) => Preference::AquaGraphite,
        (Preference::System, theme::Mode::Dark) => Preference::ObsidianGraphite,
        (Preference::System, _) => Preference::Nivoryth,
        (manual, _) => manual,
    }
}

pub fn tokens(preference: Preference) -> Tokens {
    match preference {
        Preference::AquaGraphite => AQUA,
        Preference::ObsidianGraphite => OBSIDIAN,
        _ => NIVORYTH,
    }
}

impl Tokens {
    pub fn iced(self, name: String) -> Theme {
        Theme::custom(
            name,
            theme::Palette {
                background: self.window,
                text: self.text,
                primary: self.accent,
                success: self.success,
                warning: self.warning,
                danger: self.error,
            },
        )
    }

    pub fn surface(self, background: Color) -> container::Style {
        container::Style::default()
            .background(background)
            .color(self.text)
    }

    pub fn toolbar(self) -> container::Style {
        let gradient = gradient::Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, self.toolbar_top)
            .add_stop(1.0, self.toolbar_bottom);
        container::Style::default()
            .background(Background::Gradient(Gradient::Linear(gradient)))
            .color(self.text)
    }

    pub fn control_border(self, focus: bool) -> Border {
        Border {
            radius: 3.0.into(),
            width: if focus { 2.0 } else { 1.0 },
            color: if focus {
                self.accent
            } else {
                self.strong_border
            },
        }
    }

    pub fn button(self, status: button::Status, selected: bool, navigation: bool) -> button::Style {
        use button::Status::*;
        let background = match (status, selected, navigation) {
            (Disabled, _, _) => Some(self.panel),
            (Pressed, _, _) => Some(shade(self.selected, 0.77)),
            (Hovered, true, _) => Some(shade(self.selected, 0.90)),
            (_, true, _) => Some(self.selected),
            (Hovered, false, true) => Some(self.control),
            (Hovered, false, false) => Some(self.alternate),
            (_, _, false) => Some(self.control),
            _ => None,
        };
        let text_color = match (status, selected) {
            (Disabled, _) => self.muted,
            (Pressed, _) | (_, true) => self.selected_text,
            _ => self.text,
        };
        button::Style {
            background: background.map(Background::Color),
            text_color,
            border: if navigation {
                Border {
                    radius: 3.0.into(),
                    ..Border::default()
                }
            } else {
                self.control_border(status == Hovered)
            },
            ..button::Style::default()
        }
    }

    pub fn input(self, status: text_input::Status) -> text_input::Style {
        text_input::Style {
            background: self.control.into(),
            border: self.control_border(matches!(status, text_input::Status::Focused { .. })),
            icon: self.secondary,
            placeholder: self.secondary,
            value: self.text,
            selection: self.input_selection,
        }
    }
}

fn shade(color: Color, amount: f32) -> Color {
    Color::from_rgb(color.r * amount, color.g * amount, color.b * amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(c: Color) -> f32 {
        fn channel(value: f32) -> f32 {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
    }

    fn contrast(left: Color, right: Color) -> f32 {
        let (left, right) = (luminance(left), luminance(right));
        (left.max(right) + 0.05) / (left.min(right) + 0.05)
    }

    #[test]
    fn small_text_and_selected_rows_meet_aa_across_palettes() {
        for t in [AQUA, OBSIDIAN, NIVORYTH] {
            for (foreground, background) in [
                (t.text, t.window),
                (t.text, t.panel),
                (t.text, t.sidebar),
                (t.text, t.control),
                (t.text, t.toolbar_top),
                (t.text, t.toolbar_bottom),
                (t.secondary, t.sidebar),
                (t.secondary, t.alternate),
                (t.muted, t.panel),
                (t.secondary, t.control),
                (t.text, t.input_selection),
                (t.selected_text, t.selected),
                (t.success, t.window),
                (t.warning, t.window),
                (t.error, t.window),
            ] {
                assert!(
                    contrast(foreground, background) >= 4.5,
                    "{foreground:?} on {background:?}"
                );
            }
            for background in [t.control, t.sidebar, t.alternate] {
                assert!(contrast(t.accent, background) >= 3.0);
            }
        }
    }

    #[test]
    fn interactive_styles_distinguish_rest_hover_press_and_focus() {
        for t in [AQUA, OBSIDIAN, NIVORYTH] {
            use button::Status::*;
            for selected in [true, false] {
                let states = [Active, Hovered, Pressed, Disabled]
                    .map(|status| t.button(status, selected, true).background);
                for (index, background) in states.iter().enumerate() {
                    assert!(!states[..index].contains(background));
                }
            }
            let focus = t.input(text_input::Status::Focused { is_hovered: false });
            assert_ne!(focus.border, t.input(text_input::Status::Active).border);
        }
    }

    #[test]
    fn system_adapts_and_manual_selection_wins() {
        assert_eq!(
            effective(Preference::System, theme::Mode::Light),
            Preference::AquaGraphite
        );
        assert_eq!(
            effective(Preference::System, theme::Mode::Dark),
            Preference::ObsidianGraphite
        );
        assert_eq!(
            effective(Preference::Nivoryth, theme::Mode::Light),
            Preference::Nivoryth
        );
    }
}
