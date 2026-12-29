use super::shape::{Dressed, HEADS, HEADS_WITH_ROOM, Outline, Tape, Wardrobe};
use crate::raster::{Drawing, Gallery, Size, draw};
use crate::theme::Palette;
use std::rc::Rc;

const LEAST_FINE_ROWS: i32 = 23;

pub fn scale_of(rows: i32) -> f32 {
    if rows < LEAST_FINE_ROWS {
        return rows as f32 * 2.0 / HEADS;
    }
    (rows as f32 * 2.0 - 0.4) / HEADS_WITH_ROOM
}

pub fn room_above(scale: f32) -> f32 {
    if scale < 6.0 { 0.0 } else { 0.05 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Portrait {
    size: Size,
    palette: Palette,
    tape: Option<Tape>,
    is_plain: bool,
}

impl Portrait {
    fn draw(&self) -> Drawing {
        let (outline, wardrobe) = (Outline::default(), Wardrobe::of(self.palette));
        let page = self.palette.base;
        let scale = scale_of(self.size.rows);
        let dressed = Dressed { wardrobe: &wardrobe, scale, tape: self.tape, paper: page };
        let middle = self.size.columns as f32 / 2.0;
        draw(
            self.size,
            |_, _| page,
            self.is_plain,
            |_, _| true,
            |y| outline.slice(y / scale - room_above(scale)).with_even_hands(scale),
            |slice, x| dressed.color_at(slice, (x - middle) / scale),
        )
    }
}

#[derive(Default)]
pub struct Portraits(Gallery<Portrait>);

impl Portraits {
    pub fn get(&self, size: Size, palette: Palette, tape: Option<Tape>, is_plain: bool) -> Rc<Drawing> {
        self.0.get(Portrait { size, palette, tape, is_plain }, Portrait::draw)
    }
}
