use crate::{Page, Ui};
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme,
    advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer, widget::Tree},
    event::Status,
    keyboard::{Event::KeyPressed, Key, Modifiers, key::Named},
    widget::Stack,
    window,
};

pub fn with_shortcuts(content: Element<'_, Ui>) -> Element<'_, Ui> {
    // Keep the zero-size layer, which Stack::push would normally discard.
    let size = content.as_widget().size_hint();
    Stack::from_vec(vec![content, Element::new(ShortcutLayer)])
        .width(size.width)
        .height(size.height)
        .into()
}

pub fn tab(event: Event, status: Status, _: window::Id) -> Option<Ui> {
    if let Event::Keyboard(KeyPressed {
        key,
        modifiers,
        repeat: false,
        ..
    }) = event
        && key == Key::Named(Named::Tab)
        && status == Status::Ignored
    {
        return Some(Ui::Tab(!modifiers.shift()));
    }
    None
}

fn shortcut(key: Key<&str>, modifiers: Modifiers) -> Option<Ui> {
    if !modifiers.alt() || modifiers.control() || modifiers.logo() {
        return None;
    }
    match (key, modifiers.shift()) {
        (Key::Character("o" | "O"), true) => Some(Ui::ScanEnvironment),
        (_, true) => None,
        (Key::Named(Named::ArrowDown), false) => Some(Ui::MovePage(true)),
        (Key::Named(Named::ArrowUp), false) => Some(Ui::MovePage(false)),
        (Key::Character("t" | "T"), false) => Some(Ui::CycleTheme),
        (Key::Character("b" | "B"), false) => Some(Ui::StartStop),
        (Key::Character("a" | "A"), false) => Some(Ui::PrepareAutomaticRoutes),
        (Key::Character("o" | "O"), false) => Some(Ui::Navigate(Page::Setup)),
        (Key::Character("m" | "M"), false) => Some(Ui::ToggleSidebar),
        (Key::Character("j" | "J"), false) => Some(Ui::Probe),
        (Key::Character("l" | "L"), false) => Some(Ui::CycleLibrary),
        (Key::Character("r" | "R"), false) => Some(Ui::Discover),
        (Key::Character("s" | "S"), false) => Some(Ui::Navigate(Page::Settings)),
        (Key::Character("d" | "D"), false) => Some(Ui::Navigate(Page::Diagnostics)),
        _ => None,
    }
}

struct ShortcutLayer;

impl Widget<Ui, Theme, Renderer> for ShortcutLayer {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(0.0), Length::Fixed(0.0))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Ui>,
        _: &Rectangle,
    ) {
        if let Event::Keyboard(KeyPressed {
            key,
            modifiers,
            repeat,
            ..
        }) = event
            && let Some(message) = shortcut(key.as_ref(), *modifiers)
        {
            shell.capture_event();
            if !repeat {
                shell.publish(message);
            }
        }
    }
}
