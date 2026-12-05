use crate::Ui;
use iced::{
    Border, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        widget::{Operation, Tree, operation::Focusable, tree},
    },
    keyboard::{self, Key, key::Named},
    widget::Button,
    window,
};

pub fn wrap<'a>(button: Button<'a, Ui>, action: Option<Ui>, color: Color) -> Element<'a, Ui> {
    if let Some(action) = action {
        Element::new(FocusButton {
            button: button.on_press(action.clone()),
            action,
            color,
        })
    } else {
        button.into()
    }
}

struct FocusButton<'a> {
    button: Button<'a, Ui>,
    action: Ui,
    color: Color,
}

#[derive(Default)]
struct State {
    focused: bool,
    window_inactive: bool,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }

    fn focus(&mut self) {
        self.focused = true;
    }

    fn unfocus(&mut self) {
        self.focused = false;
    }
}

impl Widget<Ui, Theme, Renderer> for FocusButton<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.button as &dyn Widget<Ui, Theme, Renderer>)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(&self.button as &dyn Widget<Ui, Theme, Renderer>);
    }

    fn size(&self) -> Size<Length> {
        self.button.size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.button.size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.button.layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.focusable(None, layout.bounds(), tree.state.downcast_mut::<State>());
        self.button
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        self.button.draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let state = tree.state.downcast_ref::<State>();
        if state.focused && !state.window_inactive && layout.bounds().intersects(viewport) {
            use renderer::Renderer as _;
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        color: self.color,
                        width: 2.0,
                        radius: 3.0.into(),
                    },
                    snap: true,
                    ..renderer::Quad::default()
                },
                Color::TRANSPARENT,
            );
        }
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
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(window::Event::Focused | window::Event::Unfocused) => {
                state.window_inactive = matches!(event, Event::Window(window::Event::Unfocused));
                if state.focused {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(iced::touch::Event::FingerPressed { .. }) => {
                if state.focused {
                    state.unfocus();
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                modifiers,
                repeat,
                ..
            }) if state.focused
                && !state.window_inactive
                && !modifiers.alt()
                && !modifiers.control()
                && !modifiers.logo()
                && matches!(key, Key::Named(Named::Enter | Named::Space)) =>
            {
                if !repeat {
                    shell.publish(self.action.clone());
                }
                shell.capture_event();
                return;
            }
            _ => {}
        }
        self.button.update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.button
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }
}
