use crate::{Page, Ui};
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{Operation, Tree, tree},
    },
    event::Status,
    keyboard::{Event::KeyPressed, Key, Modifiers, key::Named},
    window,
};

pub fn with_shortcuts(content: Element<'_, Ui>) -> Element<'_, Ui> {
    Element::new(ShortcutFilter(content))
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
        && !modifiers.alt()
        && !modifiers.control()
        && !modifiers.logo()
    {
        return Some(Ui::Tab(!modifiers.shift()));
    }
    None
}

fn shortcut(key: Key<&str>, modifiers: Modifiers) -> Option<Ui> {
    if modifiers.is_empty() && key == Key::Named(Named::F9) {
        return Some(Ui::ToggleReader);
    }
    if modifiers.control()
        && !modifiers.alt()
        && !modifiers.logo()
        && !modifiers.shift()
        && matches!(key, Key::Character("f" | "F"))
    {
        return Some(Ui::FocusSearch);
    }
    if !modifiers.alt() || modifiers.control() || modifiers.logo() {
        return None;
    }
    match (key, modifiers.shift()) {
        (Key::Character("o" | "O"), true) => Some(Ui::ScanEnvironment),
        (_, true) => None,
        (Key::Named(Named::ArrowLeft), false) => Some(Ui::BackToResults),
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

// Delegate the widget tree and rendering unchanged. A Stack above the desktop
// introduces an empty clip layer into Tiny Skia's incremental redraw list.
struct ShortcutFilter<'a>(Element<'a, Ui>);

impl Widget<Ui, Theme, Renderer> for ShortcutFilter<'_> {
    fn tag(&self) -> tree::Tag {
        self.0.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.0.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.0.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.0
            .as_widget_mut()
            .operate(tree, layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.0
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Ui, Theme, Renderer>> {
        self.0
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Ui>,
        viewport: &Rectangle,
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
            return;
        }

        self.0.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_alt_left_returns_to_the_previous_result() {
        let left = Key::Named(Named::ArrowLeft);
        assert!(matches!(
            shortcut(left.clone(), Modifiers::ALT),
            Some(Ui::BackToResults)
        ));
        for mods in [
            Modifiers::empty(),
            Modifiers::CTRL,
            Modifiers::ALT | Modifiers::SHIFT,
        ] {
            assert!(shortcut(left.clone(), mods).is_none());
        }
    }
}
