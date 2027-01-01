use crate::canvas::{Area, Canvas, Ink};
use crate::theme::Palette;
use opentui::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const REVEALED: f32 = 1.0;
pub const BETWEEN: &str = "     ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Button,
    Key,
    Bright,
    Told,
    Quiet,
    Good,
    Warn,
    Alarm,
    Dimmed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece<P> {
    pub text: String,
    pub how: How,
    pub press: Option<P>,
}

pub fn told<P>(text: impl Into<String>, how: How) -> Piece<P> {
    Piece { text: text.into(), how, press: None }
}

pub fn button<P: Clone>(key: &str, does: &str, press: P) -> [Piece<P>; 2] {
    let press = Some(press);
    [
        Piece { text: format!(" {key} "), how: How::Button, press: press.clone() },
        Piece { text: format!(" {does}"), how: How::Bright, press },
    ]
}

pub fn dimmed<P: Clone>(key: &str, does: &str, press: P) -> [Piece<P>; 2] {
    let [key, does] = button(key, does, press);
    [Piece { how: How::Dimmed, ..key }, Piece { how: How::Quiet, ..does }]
}

pub fn key<P: Clone>(key: &str, does: &str, press: P) -> [Piece<P>; 2] {
    let press = Some(press);
    [
        Piece { text: key.to_owned(), how: How::Key, press: press.clone() },
        Piece { text: format!("  {does}"), how: How::Quiet, press },
    ]
}

pub struct KeyRow<P> {
    pub palette: Palette,
    pub pieces: Vec<Piece<P>>,
    pub presses: Presses<P>,
}

pub struct Presses<P>(Rc<RefCell<Vec<(Area, P)>>>);

impl<P: Clone + 'static> Presses<P> {
    pub fn new() -> Self {
        Self(Rc::default())
    }

    pub fn replace(&self, presses: Vec<(Area, P)>) {
        self.0.replace(presses);
    }

    pub fn listen(&self, widget: &impl Widget, press: impl Fn(P) + 'static) {
        let (presses, painted) = (self.0.clone(), widget.downgrade());
        widget.on_mouse(move |_, event| {
            let Some(painted) = painted.upgrade() else { return };
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                let rect = painted.rect();
                let x = (f64::from(event.x) - rect.screen_x) as i32;
                let y = (f64::from(event.y) - rect.screen_y) as i32;
                let pressed = presses.borrow().iter().find(|(area, _)| area.contains(x, y)).cloned();
                if let Some((_, pressed)) = pressed {
                    press(pressed);
                }
            }
        });
    }
}

impl<P: Clone + 'static> KeyRow<P> {
    pub fn new(palette: Palette) -> Self {
        Self { palette, pieces: Vec::new(), presses: Presses::new() }
    }

    pub fn listen(row: &Custom<Self>, press: impl Fn(P) + 'static) {
        row.with(|own| own.presses.listen(row, press));
    }
}

impl<P: Clone + 'static> Component for KeyRow<P> {
    fn paint(&self, painter: &mut Painter<'_>) {
        let palette = self.palette;
        let mut canvas = Canvas::new(painter, palette, REVEALED);
        let end = canvas.area().width;
        let mut presses = Vec::new();
        let mut x = 0;
        for (at, piece) in self.pieces.iter().enumerate() {
            let fitted = canvas.fit(&piece.text, (end - x).max(0));
            let what_it_does =
                self.pieces.get(at + 1).filter(|_| matches!(piece.how, How::Button | How::Key | How::Dimmed));
            let needed =
                canvas.width_of(&piece.text) + what_it_does.map_or(0, |does| canvas.width_of(&does.text));
            if x >= end || (piece.press.is_some() && x + needed > end) {
                break;
            }
            let width = canvas.width_of(&fitted);
            let area = Area::new(x, 0, width, 1);
            let (paper, ink) = match piece.how {
                How::Button => (palette.accent, Ink::new(palette.on(palette.accent)).bold()),
                How::Key => (palette.raised, Ink::new(palette.accent).bold()),
                How::Bright => (palette.raised, Ink::new(palette.bright)),
                How::Told => (palette.raised, Ink::new(palette.text)),
                How::Quiet => (palette.raised, Ink::new(palette.muted)),
                How::Good => (palette.raised, Ink::new(palette.good).bold()),
                How::Warn => (palette.raised, Ink::new(palette.warn).bold()),
                How::Alarm => (palette.raised, Ink::new(palette.alarm).bold()),
                How::Dimmed => (palette.faint.mix(palette.raised, 0.5), Ink::new(palette.muted)),
            };
            canvas.fill(area, paper);
            canvas.legible_on(Some(paper));
            x = canvas.text(x, 0, &fitted, ink);
            presses.extend(piece.press.clone().map(|press| (area, press)));
        }
        self.presses.replace(presses);
    }
}
