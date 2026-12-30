use super::{birth, mountains};
use crate::canvas::{Area, Canvas, Ink};
use crate::range::EDGE;
use crate::range::hue_of;
use crate::range::scene::Scene;
use crate::range::signs::{Art, sign, size_of};
use crate::raster::Size;
use crate::screen::{Hit, Screen};
use crate::sign_picker::{SignFor, SignPicker};
use crate::theme::Rgb;
use life_core::big_goal::{SIGNS, name_of_sign};

type Colors = (Rgb, Rgb);

const WIDTH_OF_ONE: i32 = 12;
const MOST_IN_A_ROW: i32 = 10;
const ROWS_OF_THE_TITLE: i32 = 2;
const LEAST_PICTURE: i32 = 13;
const ROWS_OF_A_SMALL_SIGN: i32 = 2;
const ROWS_OF_A_LARGE_SIGN: i32 = 3;

#[derive(Clone, Copy)]
struct Layout {
    is_small: bool,
    has_gaps: bool,
    columns: i32,
}

impl Layout {
    fn rows_of_one(self) -> i32 {
        let sign = if self.is_small { ROWS_OF_A_SMALL_SIGN } else { ROWS_OF_A_LARGE_SIGN };
        sign + 1 + i32::from(self.has_gaps)
    }

    fn lines(self) -> i32 {
        (SIGNS.len() as i32 + self.columns - 1) / self.columns
    }

    fn height(self) -> i32 {
        ROWS_OF_THE_TITLE + self.lines() * self.rows_of_one()
    }

    fn fitting(body: Area) -> (Self, i32) {
        let columns = ((body.width - 2) / WIDTH_OF_ONE).clamp(1, MOST_IN_A_ROW);
        let large = Self { is_small: false, has_gaps: true, columns };
        let kinds =
            [large, Self { has_gaps: false, ..large }, Self { is_small: true, has_gaps: false, columns }];
        let above = |layout: Self| body.height - layout.height() - 1;
        let beside = kinds.into_iter().find(|layout| above(*layout) >= LEAST_PICTURE);
        let alone = kinds.into_iter().find(|layout| layout.height() <= body.height);
        match (beside, alone) {
            (Some(layout), _) => (layout, above(layout)),
            (None, Some(layout)) => (layout, 0),
            (None, None) => (kinds[2], 0),
        }
    }
}

fn paint_art(canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32), art: Art, (ink, paper): Colors) {
    let (width, height) = size_of(art);
    let size = Size { columns: (width + 1) / 2, rows: (height + 2) / 3 };
    let mut scene = Scene::new(size);
    let mut dots = scene.dots();
    dots.art(art, (0, 0), 1, |letter| (letter == '#').then_some(ink));
    scene.put(dots);
    scene.draw(false, |_, _| paper).paint(canvas, Area::new(x, y, size.columns, size.rows));
}

pub fn paint(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen, picker: &SignPicker) {
    let palette = canvas.palette;
    let (layout, height) = Layout::fitting(body);
    if height > 0 {
        let picture = Area::new(body.x - EDGE, body.y, body.width + EDGE * 2, height);
        match (&picker.target, &screen.birth) {
            (SignFor::NewGoal, Some(born)) => {
                birth::paint_picture(canvas, picture, screen, born, picker.sign())
            }
            _ => mountains::paint_range_alone(canvas, picture, screen),
        }
    }
    let top = body.y + if height > 0 { height + 1 } else { 0 };
    let panel = Area::new(body.x, top, body.width, body.bottom() - top);
    canvas.fill(panel, palette.raised);
    let before = canvas.legible_on(Some(palette.raised));
    let (left, right) = (panel.x + 2, panel.right() - 2);
    let told = match picker.is_proposed() {
        true => format!("{}, from the name", name_of_sign(picker.sign())),
        false => name_of_sign(picker.sign()),
    };
    let end = canvas.right(right, panel.y, &told, Ink::new(palette.muted));
    let title = canvas.fit(&format!("A sign for: {}", picker.title), end - left - 2);
    canvas.text(left, panel.y, &title, Ink::new(palette.bright).bold());
    paint_signs(
        canvas,
        Area { y: panel.y + ROWS_OF_THE_TITLE, height: panel.height - ROWS_OF_THE_TITLE, ..panel },
        screen,
        (picker, layout),
    );
    canvas.legible_on(before);
}

fn paint_signs(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    (picker, layout): (&SignPicker, Layout),
) {
    let palette = canvas.palette;
    let (columns, tall) = (layout.columns, layout.rows_of_one());
    picker.columns.set(columns as usize);
    let shown = (area.height / tall).max(1);
    let chosen_line = picker.at as i32 / columns;
    let first = (chosen_line - shown + 1).max(0);
    let left = area.x + (area.width - columns * WIDTH_OF_ONE) / 2;
    let below = SIGNS.len() as i32 - (first + shown) * columns;
    let more = [(first * columns, "↑"), (below, "↓")].into_iter().filter(|(count, _)| *count > 0);
    let more: Vec<String> = more.map(|(count, sign)| format!("{sign} {count} more")).collect();
    canvas.right(area.right() - 2, area.y - 1, &more.join("  "), Ink::new(palette.text));
    let signs = (0..).zip(SIGNS).skip((first * columns) as usize).take((shown * columns) as usize);
    for (at, name) in signs {
        let (x, y) = (left + at % columns * WIDTH_OF_ONE, area.y + (at / columns - first) * tall);
        let is_chosen = at as usize == picker.at;
        let place = Area::new(x, y, WIDTH_OF_ONE, tall - i32::from(layout.has_gaps));
        let paper = if is_chosen { palette.selection } else { palette.raised };
        canvas.fill(place, paper);
        let art = sign(name, layout.is_small);
        let hue = hue_of(palette, picker.hue);
        let ink = if is_chosen { hue } else { palette.raised.mix(palette.text, 0.62) };
        let inset = (WIDTH_OF_ONE - (size_of(art).0 + 1) / 2) / 2;
        paint_art(canvas, (x + inset, y), art, (ink, paper));
        let before = canvas.legible_on(Some(paper));
        let ink = Ink::new(if is_chosen { palette.bright } else { palette.muted });
        let ink = if is_chosen { ink.bold() } else { ink };
        canvas.centered(place, place.bottom() - 1, &name_of_sign(name), ink);
        canvas.legible_on(before);
        screen.mark(place, Hit::Sign(at as usize));
    }
}
