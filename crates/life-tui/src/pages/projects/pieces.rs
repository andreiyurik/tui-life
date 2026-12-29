use crate::canvas::{Area, Canvas, Ink};
use crate::theme::{Palette, Rgb};
use life_core::files::FileType;

const WHITE: Rgb = Rgb(255, 255, 255);
const YELLOW: Rgb = Rgb(255, 232, 120);
const BLACK: Rgb = Rgb(0, 0, 0);

type Cell = (char, Rgb, Rgb);

#[derive(Clone, Copy)]
pub(super) struct Materials {
    pub palette: Palette,
    pub desk: Rgb,
    pub edge: Rgb,
    pub paper: Rgb,
    pub note: Rgb,
    ink: Rgb,
}

impl Materials {
    pub fn of(palette: Palette) -> Self {
        let wood = palette.lists[1].mix(palette.lists[2], 0.5);
        let is_dark = palette.is_dark();
        let (deep, edge) = if is_dark { (0.085, 0.22) } else { (0.10, 0.30) };
        let paper = palette.base.mix(palette.text.mix(palette.warn, 0.25), 0.66);
        let note = if is_dark { palette.base.mix(YELLOW, 0.82) } else { YELLOW };
        Self {
            palette,
            desk: palette.base.mix(wood, deep),
            edge: palette.base.mix(wood, edge),
            paper: if is_dark { paper } else { WHITE },
            note,
            ink: if is_dark { palette.base } else { palette.text },
        }
    }
}

pub(super) struct Piece {
    width: i32,
    cells: Vec<Option<Cell>>,
}

impl Piece {
    fn new(width: i32, height: i32) -> Self {
        Self { width, cells: vec![None; (width * height) as usize] }
    }

    fn put(&mut self, x: i32, y: i32, cell: Cell) {
        let at = (y * self.width + x) as usize;
        if (0..self.width).contains(&x) && y >= 0 && at < self.cells.len() {
            self.cells[at] = Some(cell);
        }
    }

    fn fill(&mut self, place: Area, color: Rgb) {
        for y in place.y..place.bottom() {
            for x in place.x..place.right() {
                self.put(x, y, (' ', color, color));
            }
        }
    }

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, x: i32, y: i32, within: Area) {
        for (at, cell) in self.cells.iter().enumerate() {
            let (left, top) = (x + at as i32 % self.width, y + at as i32 / self.width);
            if let Some((character, ink, paper)) = cell.filter(|_| within.contains(left, top)) {
                canvas.cell(left, top, character, ink, paper);
            }
        }
    }

    pub fn folder((width, height): (i32, i32), color: Rgb, desk: Rgb, paper: Option<Rgb>) -> (Self, Rgb) {
        let mut piece = Self::new(width, height);
        let (back, front) = (desk.mix(color, 0.38), desk.mix(color, 0.62));
        for x in 0..(width * 2 / 5).max(4) {
            piece.put(x, 0, ('▄', back, desk));
        }
        piece.fill(Area::new(0, 1, width, height - 1), back);
        if height > 3 {
            if let Some(paper) = paper {
                piece.fill(Area::new(1, 1, width - 2, 1), paper.mix(desk, 0.35));
                piece.fill(Area::new(2, 1, width - 5, 1), paper);
            }
            piece.fill(Area::new(0, 2, width, height - 2), front);
        } else {
            piece.fill(Area::new(0, 1, width, height - 1), front);
        }
        (piece, front)
    }

    pub fn sheet(
        (width, height): (i32, i32),
        file_type: FileType,
        materials: Materials,
        is_old: bool,
        mark: (&str, Rgb),
    ) -> Self {
        let mut piece = Self::new(width, height);
        let paper = if is_old { materials.paper.mix(materials.desk, 0.45) } else { materials.paper };
        piece.fill(Area::new(0, 0, width, height), paper);
        match file_type {
            FileType::Table => piece.draw_table(height, materials, paper),
            FileType::Document => piece.draw_text(height, materials, paper),
            FileType::Photo => piece.draw_landscape(height, materials.palette, paper),
            FileType::Video => piece.draw_film(height, materials, paper, mark),
            FileType::Sound => piece.draw_wave(height, materials, paper),
            FileType::Other => piece.draw_blank(height, materials, paper, mark),
        }
        piece
    }

    pub fn pile((width, height): (i32, i32), front: &Self, materials: Materials) -> Self {
        let mut piece = Self::new(width + 1, height);
        piece.fill(Area::new(1, 0, width, height - 1), materials.paper.mix(materials.desk, 0.55));
        for y in 1..height {
            for x in 0..width {
                if let Some(cell) = front.cells[((y - 1) * front.width + x) as usize] {
                    piece.put(x, y, cell);
                }
            }
        }
        piece
    }

    fn draw_table(&mut self, height: i32, materials: Materials, paper: Rgb) {
        let green = paper.mix(materials.palette.good, 0.55);
        self.fill(Area::new(0, 0, self.width, 1), green);
        let line = paper.mix(materials.ink, 0.25);
        for y in 1..height {
            for x in 0..self.width {
                self.put(x, y, (if x % 4 == 3 { '┼' } else { '─' }, line, paper));
            }
        }
    }

    fn draw_text(&mut self, height: i32, materials: Materials, paper: Rgb) {
        const SHORTER: [i32; 6] = [2, 3, 2, 5, 2, 4];
        let title = paper.mix(materials.ink, 0.72);
        for x in 1..=self.width / 2 {
            self.put(x, 0, ('▄', title, paper));
        }
        let line = paper.mix(materials.ink, 0.42);
        for y in 1..height {
            for x in 1..=self.width - SHORTER[(y * 5 % 6) as usize] {
                self.put(x, y, ('─', line, paper));
            }
        }
        self.put(self.width - 1, 0, ('◣', paper.mix(materials.ink, 0.3), materials.desk));
    }

    fn put_mark(&mut self, height: i32, (symbol, color): (&str, Rgb), paper: Rgb) {
        let symbol = symbol.chars().next().unwrap_or(' ');
        self.put(self.width / 2, height / 2, (symbol, color.legible_on(paper, 4.5), paper));
    }

    fn draw_film(&mut self, height: i32, materials: Materials, paper: Rgb, mark: (&str, Rgb)) {
        let film = paper.mix(BLACK, if materials.palette.is_dark() { 0.5 } else { 0.72 });
        self.fill(Area::new(0, 0, self.width, height), film);
        for x in (1..self.width - 1).step_by(2) {
            self.put(x, 0, ('▪', paper, film));
            self.put(x, height - 1, ('▪', paper, film));
        }
        self.put_mark(height, (mark.0, mark.1.mix(WHITE, 0.4)), film);
    }

    fn draw_wave(&mut self, height: i32, materials: Materials, paper: Rgb) {
        const REACH: [f32; 8] = [0.25, 0.6, 0.35, 1.0, 0.7, 0.45, 0.85, 0.3];
        let color = paper.mix(materials.palette.warn, 0.75);
        let middle = height - 1;
        for x in 1..self.width - 1 {
            let reach = (REACH[x as usize % REACH.len()] * middle as f32).round() as i32;
            let is_in = |half: i32| (half - middle).abs() < reach.max(1);
            for y in 0..height {
                let shade = |half: i32| if is_in(half) { color } else { paper };
                self.put(x, y, ('▀', shade(2 * y), shade(2 * y + 1)));
            }
        }
    }

    fn draw_blank(&mut self, height: i32, materials: Materials, paper: Rgb, mark: (&str, Rgb)) {
        self.put_mark(height, mark, paper);
        self.put(self.width - 1, 0, ('◣', paper.mix(materials.ink, 0.3), materials.desk));
    }

    fn draw_landscape(&mut self, height: i32, palette: Palette, paper: Rgb) {
        let (width, halves) = (self.width - 2, height * 2 - 2);
        let (sky, sun) = (palette.cool.mix(paper, 0.55), palette.warn.mix(paper, 0.2));
        let (far, near) = (palette.accent.mix(paper, 0.35), palette.good.mix(paper, 0.3));
        let color = |x: i32, half: i32| {
            if !(0..halves).contains(&half) {
                return paper;
            }
            let along = x as f32 / (width - 1) as f32;
            let down = half as f32 / (halves - 1) as f32;
            let mountain = 0.42 + 0.3 * (along * 5.2 + 0.6).sin().abs();
            match () {
                () if down > 0.80 + 0.06 * (along * 7.0).sin() => near,
                () if down > 1.05 - mountain => far,
                () if ((along - 0.75) * 1.2).hypot(down - 0.24) < 0.13 => sun,
                () => sky,
            }
        };
        for y in 0..height {
            for x in 0..width {
                self.put(x + 1, y, ('▀', color(x, 2 * y - 1), color(x, 2 * y)));
            }
        }
    }
}

pub(super) fn paint_note(canvas: &mut Canvas<'_, '_>, area: Area, materials: Materials) {
    canvas.fill(area, materials.note);
    let shade = materials.note.mix(materials.desk, 0.35);
    canvas.cell(area.right() - 1, area.bottom() - 1, '◤', shade, materials.desk);
}

pub(super) fn paint_on(canvas: &mut Canvas<'_, '_>, paper: Rgb, write: impl FnOnce(&mut Canvas<'_, '_>)) {
    let own = canvas.palette;
    canvas.palette = own.on_paper(paper);
    let before = canvas.legible_on(Some(paper));
    write(canvas);
    canvas.legible_on(before);
    canvas.palette = own;
}

pub(super) fn paint_button(canvas: &mut Canvas<'_, '_>, place: Area, key: &str, name: &str) {
    let palette = canvas.palette;
    canvas.fill(place, palette.selection);
    let before = canvas.legible_on(Some(palette.selection));
    let after = canvas.text(place.x + 1, place.y, key, Ink::new(palette.accent).bold());
    canvas.text(after + 1, place.y, name, Ink::new(palette.text));
    canvas.legible_on(before);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_sheet_looks_different_and_a_pile_stays_in_its_place() {
        let materials = Materials::of(Palette::default());
        let sheet = |file_type| Piece::sheet((12, 7), file_type, materials, false, ("·", WHITE));
        let all = FileType::ALL.map(sheet);
        for (at, one) in all.iter().enumerate() {
            assert!(all[at + 1..].iter().all(|other| one.cells != other.cells));
            assert_eq!(one.cells.len(), 84);
        }
        let pile = Piece::pile((12, 7), &all[0], materials);
        assert_eq!((pile.width, pile.cells.len()), (13, 91));
        assert!(pile.cells[0].is_none() && pile.cells[12].is_some());
    }
}
