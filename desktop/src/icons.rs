use std::cell::Cell;

use iced::{
    Color, Point, Rectangle, Renderer, Theme, mouse,
    widget::canvas::{self, Canvas, Frame, Path, Stroke},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Mark,
    Overview,
    Libraries,
    Research,
    Audit,
    Duplicates,
    Evidence,
    Backup,
    Connections,
    Diagnostics,
    Settings,
    Setup,
}

struct Drawing(Icon, Color);

#[derive(Default)]
struct IconState {
    geometry: canvas::Cache,
    style: Cell<Option<(Icon, Color)>>,
}

pub fn icon<'a, Message: 'a>(glyph: Icon, color: Color, size: u32) -> iced::Element<'a, Message> {
    Canvas::new(Drawing(glyph, color))
        .width(size)
        .height(size)
        .into()
}

impl<Message> canvas::Program<Message> for Drawing {
    type State = IconState;

    fn draw(
        &self,
        state: &IconState,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let style = Some((self.0, self.1));
        if state.style.replace(style) != style {
            state.geometry.clear();
        }
        // Reuse unchanged geometry so incremental rendering can skip these icons.
        vec![state.geometry.draw(renderer, bounds.size(), |frame| {
            self.draw_icon(frame, bounds.width);
        })]
    }
}

impl Drawing {
    fn draw_icon(&self, frame: &mut Frame, width: f32) {
        frame.scale(width / 16.0);
        let stroke = Stroke::default().with_color(self.1).with_width(1.1);
        let lines: &[&[(f32, f32)]] = match self.0 {
            Icon::Mark => &[
                &[
                    (8., 1.),
                    (14., 4.5),
                    (14., 11.5),
                    (8., 15.),
                    (2., 11.5),
                    (2., 4.5),
                    (8., 1.),
                ],
                &[(2., 4.5), (8., 8.), (14., 4.5)],
                &[(8., 8.), (8., 15.)],
                &[(5., 2.75), (11., 6.25), (11., 9.7)],
            ],
            Icon::Overview => &[
                &[(2., 3.), (14., 3.), (14., 13.), (2., 13.), (2., 3.)],
                &[(2., 6.), (14., 6.)],
                &[(6., 6.), (6., 13.)],
            ],
            Icon::Libraries => &[
                &[(3., 3.), (3., 13.)],
                &[(6., 3.), (6., 13.)],
                &[(9., 3.), (9., 13.)],
                &[(11., 3.), (14., 13.)],
                &[(2., 14.), (15., 14.)],
            ],
            Icon::Research => &[&[(10.5, 10.5), (14., 14.)]],
            Icon::Audit => &[
                &[
                    (5., 3.),
                    (3., 3.),
                    (3., 14.),
                    (13., 14.),
                    (13., 3.),
                    (11., 3.),
                ],
                &[(5., 2.), (11., 2.), (11., 5.), (5., 5.), (5., 2.)],
                &[(5., 9.), (7., 11.), (11., 7.)],
            ],
            Icon::Duplicates => &[
                &[(5., 5.), (14., 5.), (14., 14.), (5., 14.), (5., 5.)],
                &[(2., 10.), (2., 2.), (10., 2.)],
            ],
            Icon::Evidence => &[
                &[
                    (3., 2.),
                    (9., 2.),
                    (13., 6.),
                    (13., 14.),
                    (3., 14.),
                    (3., 2.),
                ],
                &[(9., 2.), (9., 6.), (13., 6.)],
                &[(6., 9.), (10., 9.)],
                &[(6., 11.), (10., 11.)],
            ],
            Icon::Backup => &[
                &[
                    (2., 7.),
                    (4., 3.),
                    (12., 3.),
                    (14., 7.),
                    (14., 13.),
                    (2., 13.),
                    (2., 7.),
                    (14., 7.),
                ],
                &[(10., 10.), (12., 10.)],
            ],
            Icon::Connections => &[
                &[(6., 2.), (6., 6.)],
                &[(10., 2.), (10., 6.)],
                &[
                    (4., 6.),
                    (12., 6.),
                    (12., 8.),
                    (10., 11.),
                    (6., 11.),
                    (4., 8.),
                    (4., 6.),
                ],
                &[(8., 11.), (8., 14.)],
            ],
            Icon::Setup => &[
                &[(2., 2.), (14., 2.), (14., 14.), (2., 14.), (2., 2.)],
                &[(5., 8.), (7., 10.), (11., 6.)],
            ],
            Icon::Diagnostics => &[&[
                (1., 9.),
                (4., 9.),
                (6., 4.),
                (9., 12.),
                (11., 7.),
                (15., 7.),
            ]],
            Icon::Settings => &[
                &[(2., 4.), (14., 4.)],
                &[(2., 8.), (14., 8.)],
                &[(2., 12.), (14., 12.)],
                &[(5., 2.), (5., 6.)],
                &[(11., 6.), (11., 10.)],
                &[(7., 10.), (7., 14.)],
            ],
        };
        for points in lines {
            frame.stroke(
                &Path::new(|path| {
                    let (x, y) = points[0];
                    path.move_to(Point::new(x, y));
                    for &(x, y) in &points[1..] {
                        path.line_to(Point::new(x, y));
                    }
                }),
                stroke,
            );
        }
        if matches!(self.0, Icon::Research) {
            frame.stroke(&Path::circle(Point::new(6.5, 6.5), 4.7), stroke);
        }
    }
}
