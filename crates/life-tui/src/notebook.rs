use crate::canvas::{Area, Canvas, Ink};
use crate::theme::{Palette, Rgb};

const SHADED_COLUMNS: i32 = 5;
const EDGES: i32 = 2;
const DOT_EVERY: i32 = 4;
const WIDEST: i32 = 200;
const NARROW: i32 = 60;
const SHADED_WHEN_NARROW: i32 = 3;
const RIBBON_WIDTH: i32 = 2;
const WHITE: Rgb = Rgb(255, 255, 255);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spine {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub area: Area,
    spine: Spine,
}

impl Sheet {
    pub fn text(self) -> Area {
        let Area { x, y, width, height } = self.area;
        match self.spine {
            Spine::Right => Area::new(x + 3, y, width - 8, height),
            Spine::Left if width < NARROW => Area::new(x + 3, y, width - 6, height),
            Spine::Left => Area::new(x + 6, y, width - 10, height),
        }
    }

    fn shaded(self) -> i32 {
        let is_narrow = self.spine == Spine::Left && self.area.width < NARROW;
        if is_narrow { SHADED_WHEN_NARROW } else { SHADED_COLUMNS }
    }

    fn away_from_spine(self, x: i32) -> i32 {
        match self.spine {
            Spine::Left => x - self.area.x,
            Spine::Right => self.area.right() - 1 - x,
        }
    }

    fn has_dot(self, x: i32, y: i32) -> bool {
        let from_spine = self.away_from_spine(x);
        x % DOT_EVERY == 0
            && (y - self.area.y) % 2 == 1
            && from_spine >= self.shaded()
            && from_spine < self.area.width - 2
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notebook {
    pub day: Sheet,
    pub ahead: Option<Sheet>,
}

pub fn paper(palette: Palette) -> Rgb {
    if palette.is_dark() {
        palette.base.mix(palette.text.mix(palette.warn, 0.5), 0.165)
    } else {
        WHITE.mix(palette.warn, 0.09)
    }
}

impl Notebook {
    pub fn with_two_pages(whole: Area) -> Self {
        let width = whole.width.min(WIDEST);
        let area = Area::new(whole.x + (whole.width - width) / 2, whole.y, width, whole.height);
        let inside = area.width - 2 * EDGES;
        let left = inside - inside / 2;
        let day = Area::new(area.x + EDGES, area.y, left, area.height);
        let ahead = Area::new(day.right(), area.y, inside - left, area.height);
        Self {
            day: Sheet { area: day, spine: Spine::Right },
            ahead: Some(Sheet { area: ahead, spine: Spine::Left }),
        }
    }

    pub fn with_one_page(area: Area) -> Self {
        let sheet = Area::new(area.x - 1, area.y, area.width, area.height);
        Self { day: Sheet { area: sheet, spine: Spine::Left }, ahead: None }
    }

    fn sheets(self) -> impl Iterator<Item = Sheet> {
        std::iter::once(self.day).chain(self.ahead)
    }

    pub fn paint(self, canvas: &mut Canvas<'_, '_>, write: impl FnOnce(&mut Canvas<'_, '_>)) {
        let own = canvas.palette;
        let paper = paper(own);
        let crease = if own.is_dark() { paper.mix(own.base, 0.45) } else { paper.mix(own.text, 0.22) };
        for sheet in self.sheets() {
            let area = sheet.area;
            canvas.fill(area, paper);
            for x in area.x..area.right() {
                let from_spine = sheet.away_from_spine(x);
                if from_spine < sheet.shaded() {
                    let light = (from_spine + 1) as f32 / sheet.shaded() as f32;
                    canvas.fill(Area::new(x, area.y, 1, area.height), crease.mix(paper, light));
                }
            }
        }
        let outer = self.ahead.unwrap_or(self.day).area;
        for step in 0..EDGES {
            let tone = own.base.mix(paper, 0.5 - 0.25 * step as f32);
            canvas.fill(Area::new(outer.right() + step, outer.y, 1, outer.height), tone);
            if self.ahead.is_some() {
                canvas.fill(Area::new(self.day.area.x - 1 - step, outer.y, 1, outer.height), tone);
            }
        }
        canvas.palette = own.on_paper(paper);
        let legible_before = canvas.legible_on(Some(paper));
        let whole = Area::new(self.day.area.x, outer.y, outer.right() - self.day.area.x, outer.height);
        canvas.watch(whole);
        write(canvas);
        let written = canvas.stop_watching();
        canvas.legible_on(None);
        let dot = Ink::new(paper.mix(canvas.palette.text, 0.22));
        for sheet in self.sheets() {
            for y in sheet.area.y..sheet.area.bottom() {
                for x in (sheet.area.x..sheet.area.right()).filter(|x| sheet.has_dot(*x, y)) {
                    let is_free = |written: &crate::canvas::Written| {
                        (x - 1..=x + 1).all(|beside| written.is_free(beside, y))
                    };
                    if written.as_ref().is_some_and(is_free) {
                        canvas.text(x, y, "·", dot);
                    }
                }
            }
        }
        canvas.legible_on(legible_before);
        canvas.palette = own;
    }

    pub fn ribbon(self, rows: i32) -> Area {
        let sheet = self.day.area;
        let from_right = match self.day.spine {
            Spine::Right => SHADED_COLUMNS,
            Spine::Left => RIBBON_WIDTH + 1,
        };
        Area::new(sheet.right() - from_right, sheet.y, RIBBON_WIDTH, rows.min(sheet.height))
    }
}

pub fn paint_ribbon(canvas: &mut Canvas<'_, '_>, ribbon: Area) {
    let palette = canvas.palette;
    let colors = [palette.alarm, palette.alarm.mix(palette.base, 0.18)];
    let end = ribbon.bottom() - 1;
    for (at, (color, cut)) in colors.into_iter().zip(['▛', '▜']).enumerate() {
        let x = ribbon.x + at as i32;
        canvas.fill(Area::new(x, ribbon.y, 1, ribbon.height - 1), color);
        canvas.cell(x, end, cut, color, palette.base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PALE: &str = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";

    #[test]
    fn every_ink_is_readable_on_the_paper_and_the_dots_are_weaker_than_faint_lines() {
        for own in [Palette::default(), Palette::from_colors(PALE).unwrap()] {
            let paper = paper(own);
            let palette = own.on_paper(paper);
            let inks = [palette.text, palette.bright, palette.muted, palette.accent, palette.good];
            let inks =
                inks.into_iter().chain([palette.warn, palette.cool, palette.alarm]).chain(palette.lists);
            for ink in inks {
                assert!(ink.contrast(paper) >= 4.5, "{ink:?}");
            }
            let dot = paper.mix(palette.text, 0.22);
            assert!(dot.contrast(paper) <= palette.faint.contrast(paper));
            assert!(paper.contrast(own.base) > 1.02);
        }
    }

    #[test]
    fn two_pages_share_the_width_and_the_ribbon_hangs_beside_the_text() {
        let book = Notebook::with_two_pages(Area::new(3, 3, 124, 35));
        let ahead = book.ahead.unwrap();
        assert_eq!((book.day.area.x, book.day.area.width), (5, 60));
        assert_eq!((ahead.area.x, ahead.area.width), (65, 60));
        assert_eq!((book.day.text().x, book.day.text().right()), (8, 60));
        assert_eq!(book.ribbon(5), Area::new(60, 3, 2, 5));
        let page = Notebook::with_one_page(Area::new(3, 3, 74, 19));
        assert_eq!((page.day.text().x, page.day.text().right()), (8, 72));
        assert_eq!(page.ribbon(3).x, 73);
    }
}
