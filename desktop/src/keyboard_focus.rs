use iced::{
    Rectangle, Task, Vector,
    advanced::widget::{
        Id, Operation, operate,
        operation::{Focusable, Outcome, Scrollable},
    },
    widget::operation::{self, AbsoluteOffset, RelativeOffset},
};

pub const WORKSPACE: &str = "workspace";
pub const SIDEBAR: &str = "sidebar";
pub const SEARCH_FIELD: &str = "research-search";

pub fn reset_scroll<T>() -> Task<T> {
    operation::snap_to(WORKSPACE, RelativeOffset::START)
}

pub const RESULT: &str = "research-result";

pub fn reveal_result<T: Send + 'static>() -> Task<T> {
    operate(ResultBounds::default()).then(|y| {
        operation::scroll_to(
            WORKSPACE,
            AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    })
}

// The picker, library list and search field can take up the entire viewport.
// Measure the actual result location so wrapped titles and scaling are respected.
#[derive(Default)]
struct ResultBounds {
    viewport: Option<f32>,
    top: Option<f32>,
}

impl Operation<f32> for ResultBounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        _: Vector,
        _: &mut dyn Scrollable,
    ) {
        if id == Some(&Id::new(WORKSPACE)) {
            self.viewport = Some(bounds.y);
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&Id::new(RESULT)) {
            self.top = self.viewport.map(|y| (bounds.y - y - 8.0).max(0.0));
        }
    }

    fn finish(&self) -> Outcome<f32> {
        self.top.map_or(Outcome::None, Outcome::Some)
    }
}

pub fn move_focus<T: Send + 'static>(forward: bool) -> Task<T> {
    let focus = if forward {
        operation::focus_next()
    } else {
        operation::focus_previous()
    };
    focus.chain(operate(FocusedBounds::default()).then(|(id, y)| {
        operation::scroll_to(
            id,
            AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    }))
}

#[derive(Default)]
struct FocusedBounds {
    pending: Option<Viewport>,
    viewport: Option<Viewport>,
    offset: Option<(Id, f32)>,
}

struct Viewport {
    id: Id,
    bounds: Rectangle,
    translation: f32,
}

impl Operation<(Id, f32)> for FocusedBounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<(Id, f32)>)) {
        if let Some(viewport) = self.pending.take() {
            let previous = self.viewport.replace(viewport);
            operate(self);
            self.viewport = previous;
        } else {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.pending = id.cloned().map(|id| Viewport {
            id,
            bounds,
            translation: translation.y,
        });
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused()
            && let Some(viewport) = &self.viewport
        {
            self.offset = reveal_offset(viewport.bounds, viewport.translation, bounds)
                .map(|y| (viewport.id.clone(), y));
        }
    }

    fn finish(&self) -> Outcome<(Id, f32)> {
        self.offset.clone().map_or(Outcome::None, Outcome::Some)
    }
}

fn reveal_offset(viewport: Rectangle, current: f32, focused: Rectangle) -> Option<f32> {
    const MARGIN: f32 = 8.0;
    let top = focused.y - viewport.y;
    let bottom = top + focused.height;
    if top < current + MARGIN {
        Some((top - MARGIN).max(0.0))
    } else if bottom > current + viewport.height - MARGIN {
        Some(bottom - viewport.height + MARGIN)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_targets_the_panel_after_wrapped_controls() {
        let mut reader = ResultBounds {
            viewport: Some(48.0),
            ..Default::default()
        };
        let bounds = Rectangle {
            x: 60.0,
            y: 284.0,
            width: 430.0,
            height: 900.0,
        };
        reader.container(Some(&Id::new(SIDEBAR)), bounds);
        assert!(matches!(reader.finish(), Outcome::None));
        reader.container(Some(&Id::new(RESULT)), bounds);
        assert!(matches!(reader.finish(), Outcome::Some(228.0)));
        reader.container(Some(&Id::new(RESULT)), Rectangle { y: 50.0, ..bounds });
        assert!(matches!(reader.finish(), Outcome::Some(0.0)));
    }

    #[test]
    fn tab_reveals_offscreen_fields_without_moving_an_already_visible_field() {
        let viewport = Rectangle {
            x: 48.0,
            y: 48.0,
            width: 472.0,
            height: 324.0,
        };
        let field = |y| Rectangle {
            x: 90.0,
            y,
            width: 360.0,
            height: 32.0,
        };
        assert_eq!(reveal_offset(viewport, 0.0, field(280.0)), None);
        assert_eq!(reveal_offset(viewport, 0.0, field(440.0)), Some(108.0));
        assert_eq!(reveal_offset(viewport, 108.0, field(100.0)), Some(44.0));
    }
}
