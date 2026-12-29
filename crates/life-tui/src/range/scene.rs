use super::ridge::Ridge;
use super::signs::Art;
use crate::raster::{Drawing, Size, draw, draw_over};
use crate::theme::Rgb;

#[derive(Clone, Debug)]
pub struct Dots {
    columns: i32,
    rows: i32,
    colors: Vec<Option<Rgb>>,
}

impl Dots {
    pub fn on(size: Size) -> Self {
        let (columns, rows) = (size.columns.max(0) * 2, size.rows.max(0) * 3);
        Self { columns, rows, colors: vec![None; (columns * rows) as usize] }
    }

    pub fn dot(&mut self, x: i32, y: i32, color: Rgb) {
        if (0..self.columns).contains(&x) && (0..self.rows).contains(&y) {
            self.colors[(y * self.columns + x) as usize] = Some(color);
        }
    }

    pub fn art(&mut self, art: Art, (x, y): (i32, i32), scale: i32, ink: impl Fn(char) -> Option<Rgb>) {
        for (down, line) in (0..).zip(art.split('/')) {
            for (across, letter) in (0..).zip(line.chars()) {
                let Some(color) = ink(letter) else { continue };
                for (right, lower) in (0..scale).flat_map(|right| (0..scale).map(move |lower| (right, lower)))
                {
                    self.dot(x + across * scale + right, y + down * scale + lower, color);
                }
            }
        }
    }

    pub fn squares(&mut self, art: Art, (x, y): (i32, i32), scale: i32, color: Rgb) {
        let side = (scale - 1).max(1);
        for (down, line) in (0..).zip(art.split('/')) {
            for (across, _) in (0..).zip(line.chars()).filter(|(_, letter)| *letter == '#') {
                for (right, lower) in (0..side).flat_map(|right| (0..side).map(move |lower| (right, lower))) {
                    self.dot(x + across * scale + right, y + down * scale + lower, color);
                }
            }
        }
    }

    fn at(&self, x: f32, row: f32) -> Option<Rgb> {
        let (column, line) = ((x * 2.0) as i32, (row * 3.0) as i32);
        let is_inside = (0..self.columns).contains(&column) && (0..self.rows).contains(&line);
        is_inside.then(|| self.colors[(line * self.columns + column) as usize]).flatten()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Disc {
    pub middle: (f32, f32),
    pub radius: f32,
    pub color: Rgb,
}

impl Disc {
    fn at(&self, x: f32, row: f32) -> Option<Rgb> {
        let away = (x - self.middle.0).hypot((row - self.middle.1) * 2.0);
        (away < self.radius * 2.0).then_some(self.color)
    }
}

enum Layer {
    Ridge(Box<Ridge>),
    Dots(Dots),
    Disc(Disc),
}

pub struct Scene {
    size: Size,
    layers: Vec<Layer>,
}

impl Scene {
    pub fn new(size: Size) -> Self {
        Self { size, layers: Vec::new() }
    }

    pub fn dots(&self) -> Dots {
        Dots::on(self.size)
    }

    pub fn ridge(&mut self, ridge: Ridge) {
        self.layers.push(Layer::Ridge(Box::new(ridge)));
    }

    pub fn put(&mut self, dots: Dots) {
        self.layers.push(Layer::Dots(dots));
    }

    pub fn disc(&mut self, disc: Disc) {
        self.layers.push(Layer::Disc(disc));
    }

    pub fn color_at(&self, x: f32, row: f32) -> Option<Rgb> {
        self.layers.iter().rev().find_map(|layer| match layer {
            Layer::Ridge(ridge) => ridge.color_at(x, row),
            Layer::Dots(dots) => dots.at(x, row),
            Layer::Disc(disc) => disc.at(x, row),
        })
    }

    pub fn draw_again(
        &self,
        before: &Drawing,
        is_changed: impl Fn(i32, i32) -> bool,
        is_plain: bool,
        paper_at: impl Fn(i32, i32) -> Rgb,
    ) -> Drawing {
        let color_at = |row: &f32, x: f32| self.color_at(x, *row);
        let line_at = |y: f32| y / 2.0;
        draw_over(Some(before), is_changed, self.size, paper_at, is_plain, |_, _| true, line_at, color_at)
    }

    pub fn draw(&self, is_plain: bool, paper_at: impl Fn(i32, i32) -> Rgb) -> Drawing {
        draw(self.size, paper_at, is_plain, |_, _| true, |y| y / 2.0, |row, x| self.color_at(x, *row))
    }
}
