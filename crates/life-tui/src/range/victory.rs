use super::ridge::{Paints, Place, Ridge, chance};
use super::scene::{Disc, Dots, Scene};
use super::signs::{Art, BIG_CHEER, BIG_MAN, CHEER, MAN, sign, size_of};
use super::{Shown, Standing, WHITE, clothes, filled_in, hue_of, rock_in, sky_at, snow_in};
use crate::canvas::{Area, Canvas, Ink};
use crate::raster::{Drawing, Size};
use crate::theme::{Palette, Rgb};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_3, TAU};

pub const LONG: f32 = 6.6;
const WALK: f32 = 1.6;
const FLAG: f32 = 1.9;
const DAWN: f32 = 2.1;
const DAWN_LASTS: f32 = 2.4;
const SUN: f32 = 2.5;
const SUN_RISES: f32 = 1.9;
const SIGN: f32 = 4.75;
const SIGN_GATHERS: f32 = 0.45;
const TEXT: f32 = 5.3;
const STANDS_STILL: f32 = TEXT + 0.4;
const FROM_SHARE: f32 = 0.62;
const TINY_BELOW: i32 = 23;
const SMALL_BELOW: i32 = 30;
const FAINTEST: u8 = 4;
const MOST_VIVID: f32 = 238.0;
const LIGHT_YELLOW: Rgb = Rgb(255, 208, 74);
const SEED_OF_SPARKS: usize = 8;
const SEED_OF_STARS: usize = 3;

type Point = (f32, f32);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub title: String,
    pub why: String,
    pub when: String,
    pub sums: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Victory {
    pub goal: Shown,
    pub others: Vec<Shown>,
    pub told: Told,
}

pub struct Showing {
    pub victory: Victory,
    pub passed: f32,
    pub film: Film,
}

impl Showing {
    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, is_plain: bool) {
        self.victory.paint(canvas, is_plain, self.passed, &self.film);
    }
}

#[derive(PartialEq, Clone)]
struct Moving {
    share: f32,
    sun: i32,
    figure: (usize, i32, i32),
    flag: (i32, i32, i32),
    has_a_sign: bool,
}

struct Last {
    victory: Victory,
    stage: Stage,
    sky: Vec<Rgb>,
    moving: Moving,
    drawing: Drawing,
}

#[derive(Default)]
pub struct Film(RefCell<Option<Last>>);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Stage {
    size: Size,
    palette: Palette,
    is_plain: bool,
}

struct Spark {
    at: Point,
    ink: usize,
    level: u8,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Round,
    Own,
}

struct Burst {
    begins: f32,
    middle: Point,
    kind: Kind,
    ink: usize,
    radius: f32,
}

fn ease(part: f32) -> f32 {
    1.0 - (1.0 - part.clamp(0.0, 1.0)).powi(3)
}

fn along_lines(points: &[Point], steps: usize) -> Vec<Point> {
    let between = |pair: &[Point]| {
        let [(x, y), (to_x, to_y)] = [pair[0], pair[1]];
        (0..steps).map(move |at| {
            let part = at as f32 / steps as f32;
            (x + (to_x - x) * part, y + (to_y - y) * part)
        })
    };
    points.windows(2).flat_map(between).collect()
}

fn ring(count: usize, radius: f32) -> Vec<Point> {
    let point = |at: usize| (at as f32 * TAU / count as f32).sin_cos();
    (0..count).map(point).map(|(y, x)| (x * radius, y * radius)).collect()
}

fn outline(sign: &str) -> Vec<Point> {
    match sign {
        "house" => [
            along_lines(&[(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0)], 15),
            along_lines(&[(0.75, 0.0), (0.75, 0.9), (-0.75, 0.9), (-0.75, 0.0)], 11),
            along_lines(&[(-0.2, 0.9), (-0.2, 0.4), (0.2, 0.4), (0.2, 0.9)], 3),
        ]
        .concat(),
        "motorcycle" => {
            let spoke = |at: usize| {
                let (y, x) = (at as f32 * FRAC_PI_3).sin_cos();
                [0.36, 0.5, 0.64, 0.78].map(|far| (x * far, y * far))
            };
            [ring(44, 1.0), ring(10, 0.22), (0..6).flat_map(spoke).collect()].concat()
        }
        "play" => along_lines(&[(-0.7, -1.0), (1.0, 0.0), (-0.7, 1.0), (-0.7, -1.0)], 20),
        "speech" => {
            let dots = vec![(-0.5, 0.0), (0.0, 0.0), (0.5, 0.0), (-0.75, 1.0), (-0.95, 1.25)];
            [ring(44, 1.0), dots].concat()
        }
        "race" => (-3..=3)
            .flat_map(|x: i32| (-2..=2).map(move |y: i32| (x, y)))
            .filter(|(x, y)| (x + y).rem_euclid(2) == 0)
            .map(|(x, y)| (x as f32 / 3.0, y as f32 / 3.0))
            .collect(),
        "sail" => [
            along_lines(&[(0.0, -1.0), (0.8, 0.4), (0.0, 0.4), (0.0, -1.0)], 10),
            along_lines(&[(-0.15, -0.7), (-0.8, 0.4), (-0.15, 0.4)], 9),
            along_lines(&[(-1.0, 0.6), (1.0, 0.6), (0.6, 1.0), (-0.6, 1.0), (-1.0, 0.6)], 8),
        ]
        .concat(),
        "tree" => {
            let crown = ring(40, 0.8).into_iter().map(|(x, y)| (x, y - 0.3));
            crown.chain(along_lines(&[(0.0, 0.0), (0.0, 1.1), (0.3, 1.1)], 7)).collect()
        }
        "note" => {
            let head = |x: f32, y: f32| ring(12, 0.28).into_iter().map(move |(dx, dy)| (x + dx, y + dy));
            let stems = along_lines(&[(-0.35, 0.7), (-0.35, -0.9), (0.85, -0.9), (0.85, 0.5)], 14);
            stems.into_iter().chain(head(-0.62, 0.7)).chain(head(0.58, 0.5)).collect()
        }
        "book" => {
            let page = |side: f32| {
                let corners = [(0.0, -0.6), (side, -0.8), (side, 0.6), (0.0, 0.8)];
                [
                    along_lines(&corners, 11),
                    along_lines(&[(side * 0.25, -0.2), (side * 0.8, -0.3)], 5),
                    along_lines(&[(side * 0.25, 0.2), (side * 0.8, 0.1)], 5),
                ]
                .concat()
            };
            [page(-1.0), page(1.0)].concat()
        }
        _ => [ring(22, 1.0), ring(12, 0.55)].concat(),
    }
}

impl Stage {
    fn rows_of_picture(&self) -> i32 {
        let under = match self.size.rows {
            rows if rows < TINY_BELOW => 5,
            rows if rows < SMALL_BELOW => 7,
            _ => 10,
        };
        (self.size.rows - under).max(1)
    }

    fn is_small(&self) -> bool {
        self.size.rows < SMALL_BELOW
    }

    fn step(&self) -> i32 {
        if self.is_small() { 1 } else { 2 }
    }

    fn picture(&self) -> Size {
        Size { rows: self.rows_of_picture(), ..self.size }
    }

    fn top(&self) -> f32 {
        (self.rows_of_picture() as f32 * if self.is_small() { 0.56 } else { 0.58 }).round()
    }

    fn sky(&self, time: f32) -> Vec<Rgb> {
        let (rows, dawn) = (self.rows_of_picture(), dawn_at(time));
        (0..rows).map(|row| sky_at(self.palette, row, rows, dawn)).collect()
    }

    fn sign_scale(&self) -> i32 {
        if self.is_small() { 1 } else { 3 }
    }

    fn light(&self) -> Rgb {
        if self.palette.is_dark() { WHITE } else { self.palette.bright }
    }

    fn vivid(&self, ink: Rgb) -> Rgb {
        let Rgb(red, green, blue) = ink;
        let most = f32::from(red.max(green).max(blue).max(1));
        let brighter = |part: u8| (f32::from(part) * MOST_VIVID / most).round() as u8;
        if self.palette.is_dark() { ink } else { Rgb(brighter(red), brighter(green), brighter(blue)) }
    }

    fn heart_of(&self, ink: Rgb) -> Rgb {
        if self.palette.is_dark() { ink.mix(WHITE, 0.7) } else { ink.mix(WHITE, 0.35) }
    }

    fn warm(&self) -> Rgb {
        match self.palette.is_dark() {
            true => self.palette.warn.mix(WHITE, 0.3),
            false => self.vivid(self.palette.warn).mix(LIGHT_YELLOW, 0.3),
        }
    }
}

fn dawn_at(time: f32) -> f32 {
    ((time - DAWN) / DAWN_LASTS).clamp(0.0, 1.0)
}

fn beat_at(time: f32, begins: f32, speed: f32) -> i32 {
    if time < STANDS_STILL { ((time - begins).max(0.0) * speed) as i32 } else { 0 }
}

impl Victory {
    fn mountain(&self, stage: Stage, share: f32) -> Ridge {
        let (palette, rows) = (stage.palette, stage.rows_of_picture() as f32);
        let columns = stage.size.columns as f32;
        let filled = filled_in(palette, hue_of(palette, self.goal.hue), Standing::Reached);
        let paints = Paints {
            filled,
            rock: rock_in(palette, Standing::Reached),
            snow: (self.goal.shape == "fuji").then(|| snow_in(palette)),
            glow: (share < 1.0).then(|| filled[0].mix(stage.light(), 0.5)),
        };
        let half = (columns * 0.4).min(rows * 1.7);
        let place = Place { middle: columns / 2.0, half, top: stage.top(), base: rows };
        let ridge = Ridge::new(&self.goal.shape, self.goal.seed, place, paints, share);
        let middle = (columns - ridge.summit()).round();
        let level = if stage.is_small() { 3.0 } else { 5.5 };
        Ridge::new(&self.goal.shape, self.goal.seed, Place { middle, ..place }, paints, share)
            .with_a_level_top(level)
    }

    fn moving(&self, stage: Stage, time: f32) -> Moving {
        let step = stage.step();
        let steps = if stage.is_small() { 8.0 } else { 11.0 };
        let walked = (time / WALK).clamp(0.0, 1.0);
        let share = FROM_SHARE + (1.0 - FROM_SHARE) * ((walked * steps + 1e-4).floor() / steps);
        let mountain = self.mountain(stage, share);
        let peak = mountain.summit() * 2.0;
        let top = (stage.top() * 3.0) as i32;
        let is_walking = walked < 1.0;
        let figure = if is_walking {
            let x = mountain.left_side_at(share) * 2.0 + 2.0 * step as f32;
            let feet = (mountain.row_of(mountain.height(x / 2.0).max(0.0)) * 3.0).round() as i32 + step;
            ((time * 6.9) as usize % 2, x.round() as i32, feet)
        } else {
            (2 + beat_at(time, WALK, 3.3) as usize % 2, (peak - 4.0 * step as f32).round() as i32, top)
        };
        let up = ((time - WALK) / (FLAG - WALK)).clamp(0.0, 1.0);
        let tall = (up * if stage.is_small() { 10.0 } else { 20.0 }).round() as i32;
        let wide = ((time - FLAG) / 0.25).clamp(0.0, 1.0) * if stage.is_small() { 7.0 } else { 14.0 };
        let wave = if stage.is_small() { 0 } else { beat_at(time, FLAG, 5.0) % 2 };
        let risen = ((time - SUN) / SUN_RISES).clamp(0.0, 1.0);
        let rows = stage.rows_of_picture() as f32;
        let sun = ((0.93 - 0.3 * risen) * rows * 3.0).round() as i32;
        Moving {
            share,
            sun: if risen > 0.0 { sun } else { 0 },
            figure,
            flag: (tall, wide as i32, wave),
            has_a_sign: time >= SIGN + SIGN_GATHERS,
        }
    }

    fn sign_place(&self, stage: Stage) -> (Art, i32, i32) {
        let art = sign(&self.goal.sign, false);
        let (width, _) = size_of(art);
        let peak = (self.mountain(stage, 1.0).summit() * 2.0).round() as i32;
        (art, peak - width * stage.sign_scale() / 2, 3)
    }

    fn scene(&self, stage: Stage, moving: &Moving) -> Scene {
        let (palette, size) = (stage.palette, stage.picture());
        let (columns, rows) = (size.columns as f32, size.rows as f32);
        let mut scene = Scene::new(size);
        if moving.sun > 0 {
            scene.disc(Disc {
                middle: (columns * 0.76, moving.sun as f32 / 3.0),
                radius: sun_radius(stage),
                color: palette.warn.mix(WHITE, if palette.is_dark() { 0.35 } else { 0.6 }),
            });
        }
        let rock = [0.12, 0.10, 0.08].map(|share| palette.base.mix(palette.text, share));
        for (other, (aside, top)) in self.others.iter().zip([(0.13, 0.66), (0.87, 0.66), (0.3, 0.74)]) {
            let place = Place { middle: columns * aside, half: columns * 0.21, top: rows * top, base: rows };
            scene.ridge(Ridge::new(&other.shape, other.seed, place, Paints::plain(rock), 0.0));
        }
        let mountain = self.mountain(stage, moving.share);
        let peak = mountain.summit() * 2.0;
        scene.ridge(mountain);
        let mut dots = scene.dots();
        self.put_flag(&mut dots, stage, moving, peak);
        let (pose, x, feet) = moving.figure;
        let art = match (pose, stage.is_small()) {
            (0 | 1, true) => MAN[pose],
            (0 | 1, false) => BIG_MAN[pose],
            (_, true) => CHEER[pose - 2],
            (_, false) => BIG_CHEER[pose - 2],
        };
        let (width, height) = size_of(art);
        dots.art(art, (x - width / 2, feet - height), 1, |letter| clothes(palette, letter));
        if moving.has_a_sign {
            let (art, x, y) = self.sign_place(stage);
            let hue = stage.vivid(hue_of(palette, self.goal.hue));
            dots.squares(art, (x, y), stage.sign_scale(), hue);
        }
        scene.put(dots);
        scene
    }

    fn put_flag(&self, dots: &mut Dots, stage: Stage, moving: &Moving, peak: f32) {
        let (tall, wide, wave) = moving.flag;
        let step = stage.step();
        let (x, feet) = (peak.round() as i32 + 3 * step, (stage.top() * 3.0) as i32);
        let pole = if stage.palette.is_dark() { stage.palette.bright } else { stage.palette.text };
        for (up, thick) in (0..tall).flat_map(|up| (0..step).map(move |thick| (up, thick))) {
            dots.dot(x + thick, feet - 1 - up, pole);
        }
        let deep = if stage.is_small() { 4 } else { 7 };
        for down in 0..deep {
            let from_middle = (down as f32 - (deep - 1) as f32 / 2.0).abs();
            let notch = deep as f32 / 2.0 - from_middle * if stage.is_small() { 0.8 } else { 1.1 };
            let width = if wide > deep { wide - notch as i32 } else { wide };
            for across in 0..width {
                let bent = i32::from(!stage.is_small() && (across / 4 + wave) % 2 == 1);
                dots.dot(x + step + across, feet - tall + down + bent, stage.warm());
            }
        }
    }

    fn bursts(&self, stage: Stage) -> Vec<Burst> {
        let (columns, sky, top) = (stage.size.columns as f32, stage.rows_of_picture() as f32, stage.top());
        let radius = sky * if stage.is_small() { 0.95 } else { 0.85 };
        [
            (2.2, -0.62, 0.42, Kind::Round, 0, 0.9),
            (2.65, 0.6, 0.34, Kind::Round, 1, 1.0),
            (2.95, -0.36, 0.4, Kind::Own, 0, 1.0),
            (3.2, 0.84, 0.5, Kind::Round, 2, 0.8),
            (3.4, 0.38, 0.4, Kind::Own, 1, 1.0),
            (3.65, -0.8, 0.32, Kind::Round, 2, 0.9),
            (3.85, 0.7, 0.3, Kind::Round, 0, 0.9),
        ]
        .map(|(begins, aside, down, kind, ink, part)| Burst {
            begins,
            middle: (columns / 2.0 + aside * columns * 0.46, (radius * 0.32).max(down * top)),
            kind,
            ink,
            radius: radius * part,
        })
        .into()
    }

    fn sparks(&self, stage: Stage, time: f32) -> Vec<Spark> {
        if time >= LONG - 0.05 {
            return Vec::new();
        }
        let foot = stage.rows_of_picture() as f32 * 0.8;
        let mut sparks = Vec::new();
        for (at, burst) in self.bursts(stage).iter().enumerate() {
            burst.sparks(&self.goal.sign, time - burst.begins, (foot, at), stage.is_small(), &mut sparks);
        }
        if time >= SIGN - 0.05 {
            sparks.iter_mut().for_each(|spark| spark.level += 1);
            sparks.retain(|spark| spark.level <= FAINTEST);
        }
        self.last_burst(stage, time - SIGN, foot * 3.0, &mut sparks);
        sparks
    }

    fn last_burst(&self, stage: Stage, time: f32, foot: f32, sparks: &mut Vec<Spark>) {
        let (art, left, top) = self.sign_place(stage);
        let (scale, (width, height)) = (stage.sign_scale() as f32, size_of(art));
        let (x, y) = (left as f32 + width as f32 * scale / 2.0, top as f32 + height as f32 * scale / 2.0);
        if (-0.35..0.0).contains(&time) {
            let head = foot + (y - foot) * ease(1.0 + time / 0.35);
            let tail =
                (0..3_u8).map(|at| Spark { at: (x, head + f32::from(at) * 2.0), ink: 0, level: 1 + at });
            sparks.extend(tail);
        }
        if (0.0..SIGN_GATHERS).contains(&time) {
            let grown = ease(time / SIGN_GATHERS);
            for (down, line) in art.split('/').enumerate() {
                for (across, _) in line.char_indices().filter(|(_, letter)| *letter == '#') {
                    let place = (left as f32 + across as f32 * scale, top as f32 + down as f32 * scale);
                    let at = (x + (place.0 - x) * grown, y + (place.1 - y) * grown);
                    sparks.push(Spark { at, ink: 0, level: u8::from(time >= 0.2) });
                }
            }
        }
        if !(0.1..1.1).contains(&time) {
            return;
        }
        let level = match time {
            ..0.35 => 0,
            ..0.65 => 1,
            ..0.85 => 2,
            _ => FAINTEST,
        };
        let grown = ease((time - 0.1) / 0.7);
        for (count, reach, ink) in [(40, 1.05, 1), (40, 1.32, 2), (30, 1.62, 0)] {
            for (ray, (behind, back)) in
                (0..count).flat_map(|ray| (0..3_u8).zip([0.0, 0.07, 0.14]).map(move |tail| (ray, tail)))
            {
                let (sin, cos) = ((ray as f32 + reach) * TAU / count as f32).sin_cos();
                let far = width as f32 * scale * (0.45 + (reach - 0.45) * (grown - back).max(0.0));
                let at = (x + cos * far, y + sin * far * 0.72);
                sparks.push(Spark { at, ink, level: (level + behind).min(FAINTEST) });
            }
        }
    }

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, is_plain: bool, time: f32, film: &Film) {
        let whole = canvas.area();
        let size = Size { columns: whole.width, rows: whole.height };
        let stage = Stage { size, palette: canvas.palette, is_plain };
        let (sky, moving) = (stage.sky(time), self.moving(stage, time));
        let mut last = film.0.borrow_mut();
        let known = last.take().filter(|last| last.victory == *self && last.stage == stage);
        let paper_at = |_: i32, row: i32| sky[row as usize];
        let drawing = match known {
            Some(known) if known.moving == moving && known.sky == sky => known.drawing,
            Some(known) if known.moving.share == moving.share => {
                let places = [&known.moving, &moving].map(|moving| self.places(stage, moving)).concat();
                let is_changed = |column: i32, row: i32| {
                    let is_moving = places.iter().any(|place| place.contains(column, row));
                    let has_a_new_sky = known.sky[row as usize] != sky[row as usize];
                    is_moving || has_a_new_sky && known.drawing.shows_the_page(column, row)
                };
                self.scene(stage, &moving).draw_again(&known.drawing, is_changed, is_plain, paper_at)
            }
            _ => self.scene(stage, &moving).draw(is_plain, paper_at),
        };
        self.paint_sky(canvas, stage, &drawing, &sky, time);
        drawing.paint(canvas, Area::new(0, 0, size.columns, stage.rows_of_picture()));
        *last = Some(Last { victory: self.clone(), stage, sky, moving, drawing });
        self.paint_words(canvas, stage, time);
    }

    fn places(&self, stage: Stage, moving: &Moving) -> Vec<Area> {
        let cells = |x: i32, y: i32, width: i32, height: i32| {
            let (left, top) = (x.div_euclid(2), y.div_euclid(3));
            Area::new(left, top, (x + width).div_euclid(2) - left + 1, (y + height).div_euclid(3) - top + 1)
        };
        let (_, x, feet) = moving.figure;
        let peak = (self.mountain(stage, 1.0).summit() * 2.0) as i32;
        let top = (stage.top() * 3.0) as i32;
        let radius = (sun_radius(stage) * 2.0) as i32 + 2;
        let sun = Area::new(
            (stage.size.columns as f32 * 0.76) as i32 - radius,
            moving.sun / 3 - radius,
            radius * 2,
            radius * 2,
        );
        let mut places = vec![cells(x - 8, feet - 16, 16, 18), cells(peak, top - 24, 28, 26), sun];
        if moving.has_a_sign {
            let (art, x, y) = self.sign_place(stage);
            let (width, height) = size_of(art);
            places.push(cells(x, y, width * stage.sign_scale(), height * stage.sign_scale()));
        }
        places
    }

    fn cells_of_sparks(
        &self,
        stage: Stage,
        drawing: &Drawing,
        sky: &[Rgb],
        time: f32,
    ) -> BTreeMap<(i32, i32), (u8, u8, Rgb)> {
        let palette = stage.palette;
        let hue = stage.vivid(hue_of(palette, self.goal.hue));
        let third = if palette.is_dark() { hue.mix(WHITE, 0.55) } else { stage.vivid(palette.accent) };
        let inks = [hue, stage.warm(), third];
        let mut dots: BTreeMap<(i32, i32), (u8, u8, Rgb)> = BTreeMap::new();
        for Spark { at: (x, y), ink, level } in self.sparks(stage, time) {
            let (x, y) = (x.round() as i32, y.round() as i32);
            let (column, row) = (x.div_euclid(2), y.div_euclid(3));
            let Some(paper) = usize::try_from(row).ok().and_then(|row| sky.get(row)).copied() else {
                continue;
            };
            let color = match level {
                0 => stage.heart_of(inks[ink]),
                1 => inks[ink],
                2 => inks[ink].mix(paper, 0.3),
                3 => inks[ink].mix(paper, 0.55),
                _ => inks[ink].mix(paper, 0.75),
            };
            let bit = 1_u8 << (y.rem_euclid(3) * 2 + x.rem_euclid(2));
            let known = dots.entry((column, row)).or_insert((0, level, color));
            known.0 |= bit;
            if level < known.1 {
                (known.1, known.2) = (level, color);
            }
        }
        dots.retain(|(column, row), _| !drawing.covers(*column, *row));
        dots
    }

    fn paint_sky(
        &self,
        canvas: &mut Canvas<'_, '_>,
        stage: Stage,
        drawing: &Drawing,
        sky: &[Rgb],
        time: f32,
    ) {
        let palette = stage.palette;
        let mut dots = self.cells_of_sparks(stage, drawing, sky, time);
        let dawn = dawn_at(time);
        let stars = if palette.is_dark() && dawn < 1.0 { stage.size.columns / 5 } else { 0 };
        for star in 0..stars as usize {
            let column = chance(SEED_OF_STARS, star * 2) * stage.size.columns as f32;
            let row = chance(SEED_OF_STARS, star * 2 + 1) * sky.len() as f32;
            let color = sky[row as usize].mix(palette.text, 0.45 * (1.0 - dawn));
            dots.entry((column as i32, row as i32)).or_insert((1 << (star % 6), FAINTEST, color));
        }
        for (row, paper) in (0..).zip(sky) {
            for column in (0..stage.size.columns).filter(|column| !drawing.covers(*column, row)) {
                let (sign, ink) = match dots.get(&(column, row)) {
                    Some((_, _, ink)) if stage.is_plain => ('·', *ink),
                    Some((bits, _, ink)) => (crate::raster::corners(*bits), *ink),
                    None => (' ', *paper),
                };
                canvas.cell(column, row, sign, ink, *paper);
            }
        }
    }

    fn paint_words(&self, canvas: &mut Canvas<'_, '_>, stage: Stage, time: f32) {
        let (palette, floor) = (stage.palette, stage.rows_of_picture());
        let hue = hue_of(palette, self.goal.hue);
        let whole = canvas.area();
        for row in floor..whole.bottom() {
            let share = (0.24 - 0.06 * (row - floor) as f32).max(0.0);
            canvas.fill(Area::new(0, row, whole.width, 1), palette.base.mix(hue, share));
        }
        let lines = [
            (&self.told.title, Ink::new(palette.bright).bold()),
            (&self.told.why, Ink::new(hue).italic()),
            (&self.told.when, Ink::new(palette.text)),
            (&self.told.sums, Ink::new(palette.muted)),
        ];
        let is_tiny = stage.size.rows < TINY_BELOW;
        let mut y = floor + i32::from(!is_tiny);
        let place = Area::new(2, 0, whole.width - 4, whole.height);
        for (at, (text, ink)) in lines.into_iter().filter(|(text, _)| !text.is_empty()).enumerate() {
            if at == 0 || time >= TEXT + (at as f32 - 1.0) * 0.3 {
                canvas.centered(place, y, text, ink);
            }
            y += 1 + i32::from(!stage.is_small() && at < 2);
        }
        if time >= TEXT + 1.2 && y < whole.bottom() {
            let hint = "Enter  see your peaks    Esc  goals    u  not yet";
            canvas.hint_centered(place, whole.bottom() - 1, hint, Ink::new(palette.muted));
        }
    }
}

fn sun_radius(stage: Stage) -> f32 {
    if stage.is_small() { 1.5 } else { 2.6 }
}

impl Burst {
    fn sparks(
        &self,
        sign: &str,
        time: f32,
        (foot, number): (f32, usize),
        is_small: bool,
        sparks: &mut Vec<Spark>,
    ) {
        let (x, y) = (self.middle.0 * 2.0, self.middle.1 * 3.0);
        let mut put =
            |at: Point, level: u8| sparks.push(Spark { at, ink: self.ink, level: level.min(FAINTEST) });
        if (-0.42..0.0).contains(&time) {
            let head = foot * 3.0 + (y - foot * 3.0) * ease(1.0 + time / 0.42);
            [(0.0, 1), (2.0, 3), (4.0, 4)]
                .into_iter()
                .for_each(|(under, level)| put((x, head + under), level));
            return;
        }
        let is_own = self.kind == Kind::Own;
        let life = if is_own { 1.45 } else { 1.15 };
        if !(0.0..life).contains(&time) {
            return;
        }
        let level = match time / life {
            ..0.08 => 0,
            ..0.5 => 1,
            ..0.68 => 2,
            ..0.84 => 3,
            _ => FAINTEST,
        };
        let points = match is_own {
            true => outline(sign),
            false => [ring(34, 1.0), ring(24, 0.7), ring(12, 0.38)].concat(),
        };
        let (speed, flat, fall) = if is_own { (0.5, 0.85, 3.0) } else { (0.62, 0.78, 5.0) };
        let drop = (time - 0.45).max(0.0).powi(2) * fall;
        let far = |grown: f32| self.radius * grown;
        for (at, (aside, down)) in points.into_iter().enumerate() {
            let uneven = if is_own { 1.0 } else { 0.9 + chance(SEED_OF_SPARKS + number, at) * 0.18 };
            let place = |time: f32| {
                let reach = far(ease(time / speed)) * uneven;
                (x + aside * reach, y + down * reach * flat + drop)
            };
            let own = place(time);
            put(own, level);
            if is_own && !is_small {
                put((own.0 + if aside < 0.0 { 1.0 } else { -1.0 }, own.1), level + u8::from(time > 0.5));
            }
            if !is_own && time < 0.75 {
                for (back, lower) in [(0.05, 0), (0.11, 1), (0.18, 2)] {
                    if time > back {
                        put(place(time - back), level.max(1) + lower);
                    }
                }
            }
        }
        if time < 0.1 {
            for (dx, dy) in (-2_i32..=2).flat_map(|dx| (-2_i32..=2).map(move |dy| (dx, dy))) {
                if dx.abs() + dy.abs() < 4 {
                    put((x + dx as f32, y + dy as f32), 0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn victory(columns: i32, rows: i32) -> (Victory, Stage) {
        let goal = Shown {
            shape: "fuji".to_owned(),
            sign: "motorcycle".to_owned(),
            seed: 3,
            hue: 0,
            standing: Standing::Reached,
            share: 1.0,
            lamps: None,
            near: None,
            has_gold: false,
        };
        let stage = Stage { size: Size { columns, rows }, palette: Palette::default(), is_plain: false };
        (Victory { goal, others: Vec::new(), told: Told::default() }, stage)
    }

    #[test]
    fn on_light_paper_the_fireworks_begin_bright_and_never_as_dark_balls() {
        let (_, stage) = victory(130, 40);
        let palette = Palette { base: Rgb(239, 241, 245), text: Rgb(76, 79, 105), ..Palette::default() };
        let stage = Stage { palette, ..stage };
        for brown in [Rgb(163, 117, 58), Rgb(60, 90, 40), Rgb(30, 102, 245)] {
            let Rgb(red, green, blue) = stage.heart_of(stage.vivid(brown));
            assert!(red.max(green).max(blue) >= 220, "{brown:?}");
        }
    }

    #[test]
    fn sparks_fly_only_in_the_sky() {
        for (columns, rows) in [(60, 20), (80, 24), (130, 40)] {
            let (victory, stage) = victory(columns, rows);
            let mut count = 0;
            for time in (0..66).map(|tenth| tenth as f32 / 10.0) {
                let moving = victory.moving(stage, time);
                let sky = stage.sky(time);
                let drawing = victory.scene(stage, &moving).draw(false, |_, row| sky[row as usize]);
                let shown = victory.cells_of_sparks(stage, &drawing, &sky, time);
                count += shown.len();
                assert!(shown.keys().all(|(column, row)| !drawing.covers(*column, *row)), "{time}");
            }
            assert!(count > 200, "{columns} {rows} {count}");
        }
    }
}
