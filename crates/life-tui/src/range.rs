pub mod birth;
pub mod ridge;
pub mod scene;
pub mod signs;
pub mod victory;

use self::ridge::{Paints, Place, Ridge, chance};
use self::scene::{Dots, Scene};
use self::signs::{CLIMBER, MAN, TENT, TENT_SMALL, TINY, sign, size_of};
use crate::canvas::{Area, Canvas};
use crate::raster::{Drawing, Gallery, Size};
use crate::theme::{Palette, Rgb};
use life_core::big_goal::{BigGoal, HUES, State, Way, number_of};
use std::ops::Range as Span;
use std::rc::Rc;

pub const EDGE: i32 = 3;
pub const RAYS: u8 = 7;
const WIDE_FROM: i32 = 160;
const SMALL_BELOW: i32 = 13;
const SMALL_SIGNS_BELOW: i32 = 11;
const TINY_BELOW: i32 = 10;
const BIG_FROM: i32 = 25;
const MOST_IN_THE_HAZE: usize = 8;
const HUE_IN_LISTS: [usize; HUES] = [5, 1, 6, 2, 7, 4];
const WHITE: Rgb = Rgb(255, 255, 255);
const BLACK: Rgb = Rgb(0, 0, 0);
const PLACES_IN_THE_HAZE: [f32; MOST_IN_THE_HAZE] = [1.0, 4.0, 2.0, 3.0, 5.0, 0.0, 1.4, 3.4];
const LOWER_BY: [f32; 5] = [0.6, 0.0, 1.6, 0.3, 1.1];
const FAR: [(f32, f32, f32, &str, usize); 3] =
    [(0.16, 0.3, 0.66, "alp", 4), (0.62, 0.34, 0.62, "shoulders", 8), (0.93, 0.25, 0.7, "twin", 6)];
const LEAST_SHARE_SEEN: f32 = 0.02;
const SEED_BEFORE_A_NAME: usize = 3;
const EIGHTHS: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Moves,
    Still,
    Later,
    Reached,
}

impl Standing {
    fn has_a_climber(self) -> bool {
        matches!(self, Self::Moves | Self::Still)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub shape: String,
    pub sign: String,
    pub seed: usize,
    pub hue: usize,
    pub standing: Standing,
    pub share: f32,
    pub lamps: Option<(usize, usize)>,
    pub near: Option<f32>,
    pub has_gold: bool,
}

impl Shown {
    pub fn at_the_foot(shape: &str, hue: usize, sign: &str) -> Self {
        Self {
            shape: shape.to_owned(),
            sign: sign.to_owned(),
            seed: SEED_BEFORE_A_NAME,
            hue,
            standing: Standing::Moves,
            share: 0.0,
            lamps: None,
            near: None,
            has_gold: false,
        }
    }

    pub fn of(goal: &BigGoal) -> Self {
        let standing = match goal.state {
            State::Active if goal.is_still() => Standing::Still,
            State::Active => Standing::Moves,
            State::Reached => Standing::Reached,
            State::Waiting | State::Dropped => Standing::Later,
        };
        let lamps = (goal.way == Way::Milestones).then(|| (goal.milestones_done(), goal.milestones.len()));
        Self {
            shape: goal.shape.clone(),
            sign: goal.sign.clone(),
            seed: number_of(&goal.reference),
            hue: goal.hue,
            standing,
            share: if goal.state == State::Reached {
                1.0
            } else {
                goal.share.unwrap_or_default().clamp(0.0, 1.0) as f32
            },
            lamps,
            near: goal.near_hill().map(|(_, share)| share.clamp(0.0, 1.0) as f32),
            has_gold: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rays {
    pub over: usize,
    pub step: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub size: Size,
    pub palette: Palette,
    pub is_plain: bool,
    pub goals: Vec<Shown>,
    pub haze: Vec<Shown>,
    pub chosen: Option<usize>,
    pub rays: Option<Rays>,
    pub sky: Sky,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sky {
    Night,
    Dawn,
    Lights,
}

impl Sky {
    fn dawn(self) -> f32 {
        if self == Self::Night { 0.0 } else { 0.8 }
    }
}

#[derive(Default)]
pub struct Ranges(Gallery<Range>);

impl Ranges {
    pub fn get(&self, range: Range) -> Rc<Drawing> {
        self.0.get(range, Range::draw)
    }
}

pub fn fitting(width: i32) -> usize {
    if width < WIDE_FROM { 5 } else { 7 }
}

pub fn hue_of(palette: Palette, hue: usize) -> Rgb {
    palette.lists[HUE_IN_LISTS[hue % HUES]]
}

pub fn sky_at(palette: Palette, row: i32, rows: i32, dawn: f32) -> Rgb {
    let down = row as f32 / (rows - 1).max(1) as f32;
    let warm = palette.warn.mix(palette.alarm, 0.35);
    let hues = (0..HUES).map(|hue| hue_of(palette, hue));
    let cool = hues.max_by_key(|hue| i32::from(hue.2) - i32::from(hue.0)).unwrap_or(palette.cool);
    let rest = palette.base.mix(palette.accent, 0.10 * (down - 0.25).max(0.0) / 0.75);
    let light = ((dawn * 1.9 - (1.0 - down) * 0.9).clamp(0.0, 1.0) * 10.0).round() / 10.0;
    let colored = cool.mix(warm, (down * 1.25).min(1.0));
    rest.mix(colored.mix(palette.base, 0.32 + 0.4 * (1.0 - down)), light)
}

pub fn filled_in(palette: Palette, hue: Rgb, standing: Standing) -> [Rgb; 3] {
    let shade = if palette.is_dark() { palette.base } else { palette.text };
    match standing {
        Standing::Later => {
            let gray = palette.base.mix(palette.text, if palette.is_dark() { 0.2 } else { 0.22 });
            let hue = gray.mix(hue, 0.28);
            [hue, hue.mix(palette.base, 0.12), hue.mix(palette.base, 0.24)]
        }
        Standing::Still => {
            let hue = hue.mix(palette.base.mix(palette.text, 0.3), 0.45);
            [hue, hue.mix(shade, 0.2), hue.mix(shade, 0.38)]
        }
        Standing::Moves | Standing::Reached => [hue, hue.mix(shade, 0.2), hue.mix(shade, 0.38)],
    }
}

pub fn rock_in(palette: Palette, standing: Standing) -> [Rgb; 3] {
    let shares = match (standing, palette.is_dark()) {
        (Standing::Later, _) => [0.10, 0.085, 0.07],
        (_, true) => [0.27, 0.21, 0.15],
        (_, false) => [0.17, 0.23, 0.30],
    };
    shares.map(|share| palette.base.mix(palette.text, share))
}

pub fn snow_in(palette: Palette) -> [Rgb; 3] {
    match palette.is_dark() {
        true => [0.86, 0.68, 0.5].map(|share| palette.base.mix(palette.bright, share)),
        false => {
            let white = palette.base.mix(WHITE, 0.9);
            [0.0, 0.12, 0.25].map(|share| white.mix(palette.text, share))
        }
    }
}

pub fn clothes(palette: Palette, letter: char) -> Option<Rgb> {
    let is_dark = palette.is_dark();
    let jacket = palette.alarm.mix(palette.warn, 0.25);
    match letter {
        '#' | 'H' => Some(palette.bright),
        'J' => Some(jacket),
        'B' => Some(jacket.mix(if is_dark { palette.base } else { palette.text }, 0.45)),
        'L' if is_dark => Some(palette.accent.mix(palette.base, 0.45)),
        'L' => Some(palette.text),
        _ => None,
    }
}

fn walker(rows: i32, foot: usize) -> signs::Art {
    match rows {
        BIG_FROM.. => CLIMBER[foot % 2],
        TINY_BELOW.. => MAN[foot % 2],
        _ => TINY,
    }
}

struct Climb {
    goal: usize,
    middle: f32,
    row: f32,
    left: f32,
}

struct Lamp {
    at: (i32, i32),
    is_lit: bool,
}

impl Range {
    pub fn each(&self) -> i32 {
        (self.size.columns - EDGE * 2) / self.goals.len().max(1) as i32
    }

    pub fn slot(&self, at: usize) -> Span<i32> {
        let start = EDGE + self.each() * at as i32;
        start..start + self.each() - 1
    }

    fn is_small(&self) -> bool {
        self.size.rows < SMALL_BELOW
    }

    fn rows(&self) -> f32 {
        self.size.rows as f32
    }

    fn scale(&self) -> i32 {
        if self.size.rows >= BIG_FROM { 2 } else { 1 }
    }

    fn sign_of(&self, goal: &Shown) -> signs::Art {
        sign(&goal.sign, self.size.rows < SMALL_SIGNS_BELOW)
    }

    pub fn paper_at(&self, column: i32, row: i32) -> Rgb {
        let sky = sky_at(self.palette, row, self.size.rows, self.sky.dawn());
        let sky = if self.sky == Sky::Lights { self.with_lights(sky, column, row) } else { sky };
        let is_chosen =
            self.chosen.filter(|_| self.goals.len() > 1).is_some_and(|at| self.slot(at).contains(&column));
        match is_chosen {
            true => sky.mix(self.palette.selection, 0.15 + 0.75 * row as f32 / self.rows()),
            false => sky,
        }
    }

    fn with_lights(&self, sky: Rgb, column: i32, row: i32) -> Rgb {
        let (x, y, rows) = (column as f32 + 0.5, row as f32 + 0.5, self.rows());
        let curtains = [(0.16, self.palette.good, 0.031), (0.3, hue_of(self.palette, 2), 0.023)];
        let lit = |sky: Rgb, (at, (base, tone, speed)): (usize, (f32, Rgb, f32))| {
            let turn = x * speed;
            let middle =
                rows * (base + 0.07 * (turn + at as f32 * 2.0).sin() + 0.035 * (turn * 2.7 + 1.0).sin());
            let ray = 0.16 * (1.0 + (x * 0.19 + at as f32 * 1.7).sin());
            let up = (middle - y) / (rows * 0.26) / (1.0 - ray);
            let light = match up {
                -0.12..0.0 => 1.0 + up / 0.12,
                0.0..1.0 => (1.0 - up).powf(1.4),
                _ => 0.0,
            };
            sky.mix(tone, (light * 8.0).round() / 8.0 * 0.26)
        };
        curtains.into_iter().enumerate().fold(sky, lit)
    }

    fn top_of(&self, at: usize) -> f32 {
        let (_, sign_rows) = size_of(self.sign_of(&self.goals[at]));
        let room = (sign_rows * self.scale() + 1) as f32 / 3.0;
        match self.goals[at].standing {
            Standing::Later => room + self.rows() * 0.16,
            _ => room + LOWER_BY[at % LOWER_BY.len()] * self.rows() / 18.0,
        }
    }

    fn place_of(&self, at: usize) -> Place {
        let (each, rows, is_alone) = (self.each() as f32, self.rows(), self.goals.len() == 1);
        let part = if self.goals[at].standing == Standing::Later { 0.58 } else { 0.72 };
        let (middle, half) = match is_alone {
            true => (self.size.columns as f32 * 0.5, (self.size.columns as f32 * 0.42).min(rows * 2.4)),
            false => (EDGE as f32 + each * (at as f32 + 0.5) - 0.5, (each * part).min(rows * 2.6)),
        };
        Place { middle: middle.round(), half, top: self.top_of(at), base: rows }
    }

    fn to_an_eighth(share: f32, place: Place) -> f32 {
        let steps = (place.base - place.top) * EIGHTHS;
        if share > 0.0 && share < 1.0 {
            (share * steps).round().clamp(1.0, steps - 1.0) / steps
        } else {
            share
        }
    }

    fn mountain(&self, at: usize) -> Ridge {
        self.mountain_on(at, self.place_of(at))
    }

    fn mountain_on(&self, at: usize, place: Place) -> Ridge {
        let (goal, palette) = (&self.goals[at], self.palette);
        let filled = filled_in(palette, hue_of(palette, goal.hue), goal.standing);
        let is_later = goal.standing == Standing::Later;
        let snow = (goal.shape == "fuji").then(|| snow_in(palette)).map(|snow| match is_later {
            true => snow.map(|snow| snow.mix(palette.base, 0.65)),
            false => snow,
        });
        let light = if palette.is_dark() { WHITE } else { palette.text };
        let glow = (!is_later).then(|| filled[0].mix(light, 0.45));
        let paints = Paints { filled, rock: rock_in(palette, goal.standing), snow, glow };
        Ridge::new(&goal.shape, goal.seed, place, paints, Self::to_an_eighth(goal.share, place))
    }

    fn hill(&self, at: usize, near: f32) -> Ridge {
        let (goal, palette, behind) = (&self.goals[at], self.palette, self.place_of(at));
        let hue = hue_of(palette, goal.hue);
        let filled = filled_in(palette, hue, goal.standing);
        let rock = rock_in(palette, goal.standing).map(|rock| rock.mix(palette.text, 0.1).mix(hue, 0.16));
        let light = if palette.is_dark() { WHITE } else { palette.text };
        let paints = Paints { filled, rock, snow: None, glow: Some(filled[0].mix(light, 0.45)) };
        let each = if self.goals.len() == 1 { behind.half } else { self.each() as f32 };
        let place = Place {
            middle: behind.middle + each * 0.2,
            half: each * 0.32,
            top: behind.base - (behind.base - behind.top) * 0.42,
            base: behind.base,
        };
        Ridge::new("alp", goal.seed + 5, place, paints, Self::to_an_eighth(near, place))
    }

    fn lamps_of(&self, at: usize, mountain: &Ridge) -> Vec<Lamp> {
        let goal = &self.goals[at];
        let Some((done, all)) = goal.lamps.filter(|_| goal.standing.has_a_climber()) else {
            return Vec::new();
        };
        let Place { half, .. } = mountain.place();
        let lamp = |number: usize| {
            let height = number as f32 / all as f32;
            let aside = if number % 2 == 1 { 0.16 } else { -0.02 } * (1.25 - height);
            let column = (mountain.summit() + aside * half) * 2.0;
            Lamp {
                at: (column.round() as i32, (mountain.row_of(height) * 3.0).round() as i32),
                is_lit: number <= done,
            }
        };
        (1..all).map(lamp).filter(|lamp| lamp.is_lit || !self.is_small()).collect()
    }

    fn put_lamp(&self, dots: &mut Dots, lamp: &Lamp) {
        let palette = self.palette;
        let (x, y) = lamp.at;
        let (light, pole) = match (lamp.is_lit, palette.is_dark()) {
            (true, true) => (self.warm(), palette.base.mix(BLACK, 0.2)),
            (true, false) => (self.warm(), palette.text),
            (false, _) => (palette.base.mix(palette.text, 0.52), palette.base.mix(palette.text, 0.42)),
        };
        let (tall, thick) = if self.is_small() { (1, 1) } else { (3, 2) };
        (1..=tall).for_each(|up| dots.dot(x, y - up, pole));
        for up in tall + 1..=tall + thick {
            dots.dot(x, y - up, light);
            dots.dot(x + 1, y - up, light);
        }
    }

    fn warm(&self) -> Rgb {
        self.palette.warn.mix(WHITE, 0.5)
    }

    fn corner_of_the_sign(&self, at: usize, mountain: &Ridge) -> (i32, i32) {
        let (width, height) = size_of(self.sign_of(&self.goals[at]));
        let x = (mountain.summit() * 2.0).round() as i32 - width * self.scale() / 2;
        let y = (mountain.place().top * 3.0).round() as i32 - height * self.scale();
        match self.is_small() || self.is_plain {
            true => (x.div_euclid(2) * 2, (y.div_euclid(3) * 3).max(0)),
            false => (x, y),
        }
    }

    fn cells_of_the_sign(&self, at: usize, mountain: &Ridge) -> Area {
        let ((width, height), scale) = (size_of(self.sign_of(&self.goals[at])), self.scale());
        let (x, y) = self.corner_of_the_sign(at, mountain);
        let (left, top) = (x.div_euclid(2), y.div_euclid(3).max(0));
        let (right, bottom) = ((x + width * scale + 1).div_euclid(2), (y + height * scale + 2).div_euclid(3));
        Area::new(left, top, right - left, bottom - top)
    }

    pub fn sign(&self, at: usize) -> Area {
        self.cells_of_the_sign(at, &self.mountain(at))
    }

    fn put_sign(&self, dots: &mut Dots, at: usize, mountain: &Ridge) {
        let (goal, palette) = (&self.goals[at], self.palette);
        let hue = hue_of(palette, goal.hue);
        let ink = match goal.standing {
            Standing::Later => palette.base.mix(palette.text, 0.34),
            _ if self.chosen == Some(at) => {
                hue.mix(if palette.is_dark() { WHITE } else { palette.text }, 0.3)
            }
            _ => hue,
        };
        let corner = self.corner_of_the_sign(at, mountain);
        dots.art(self.sign_of(goal), corner, self.scale(), |letter| (letter == '#').then_some(ink));
    }

    fn put_flag(&self, dots: &mut Dots, hill: &Ridge) {
        let (x, y) = ((hill.summit() * 2.0).round() as i32, (hill.place().top * 3.0).round() as i32);
        let (pole, cloth): (i32, &[(i32, i32)]) = match self.is_small() {
            true => (3, &[(1, 3), (2, 3), (1, 2)]),
            false => (6, &[(1, 6), (2, 6), (3, 6), (4, 6), (1, 5), (2, 5), (3, 5), (1, 4)]),
        };
        (1..=pole).for_each(|up| dots.dot(x, y - up, self.palette.bright));
        cloth.iter().for_each(|(aside, up)| dots.dot(x + aside, y - up, self.warm()));
    }

    fn put_flag_of_a_year(&self, dots: &mut Dots, mountain: &Ridge) {
        const HIGH: f32 = 0.72;
        let foot = (mountain.left_side_at(HIGH) * 2.0) as i32 + 1;
        let row = (mountain.row_of(HIGH) * 3.0) as i32;
        let gold = self.palette.warn;
        (0..5).for_each(|up| dots.dot(foot, row - up, self.palette.bright));
        [(1, 4), (2, 4), (3, 4), (1, 3), (2, 3)]
            .iter()
            .for_each(|(x, up)| dots.dot(foot + x, row - up, gold));
    }

    fn climb_on(&self, goal: usize, ridge: &Ridge, share: f32) -> Climb {
        let share = Self::to_an_eighth(share, ridge.place());
        let left = if self.goals.len() > 1 { self.slot(goal).start as f32 } else { 0.0 };
        let middle = ridge.left_side_at(share.clamp(LEAST_SHARE_SEEN, 0.97));
        Climb { goal, middle, row: ridge.row_of(share).min(self.rows()), left }
    }

    fn put_climber(&self, dots: &mut Dots, climb: &Climb) {
        let (palette, rows) = (self.palette, self.size.rows);
        let feet = (climb.row * 3.0).round() as i32;
        let x = ((climb.middle * 2.0).round() as i32).max((climb.left * 2.0) as i32 + 2);
        let (art, scale, aside) = match self.goals[climb.goal].standing {
            Standing::Moves if rows >= BIG_FROM => (walker(rows, 0), 1, 2),
            Standing::Moves => (walker(rows, 0), 1, 1),
            _ if self.is_small() => (TENT_SMALL, 1, 0),
            _ => (TENT, self.scale(), 0),
        };
        let (_, height) = size_of(art);
        dots.art(art, (x - aside, feet - height * scale), scale, |letter| match letter {
            'o' => Some(palette.warn),
            letter => clothes(palette, letter),
        });
    }

    fn put_rays(&self, dots: &mut Dots, rays: Rays, lamp: &Lamp) {
        let lift = if self.is_small() { 2 } else { 5 };
        let (color, radius) = match rays.step {
            step @ 0..4 => (self.warm(), f32::from(step) + 2.0),
            _ => (self.warm().mix(self.palette.base, 0.5), 6.0),
        };
        let (wide, tall) = if self.is_small() { (0.7, 0.6) } else { (1.2, 1.0) };
        for ray in 0..8 {
            let angle = ray as f32 * std::f32::consts::FRAC_PI_4;
            let x = lamp.at.0 as f32 + 0.5 + angle.cos() * radius * wide;
            let y = (lamp.at.1 - lift) as f32 + angle.sin() * radius * tall;
            dots.dot(x.round() as i32, y.round() as i32, color);
        }
    }

    fn put_far_ridges(&self, scene: &mut Scene) {
        let (width, rows, palette) = (self.size.columns as f32, self.rows(), self.palette);
        let paints = Paints::plain([0.055, 0.05, 0.045].map(|share| palette.base.mix(palette.text, share)));
        for (middle, half, top, shape, seed) in FAR {
            let place = Place { middle: width * middle, half: width * half, top: rows * top, base: rows };
            scene.ridge(Ridge::new(shape, seed, place, paints, 0.0));
        }
        let each = self.each() as f32;
        for (at, goal) in self.haze.iter().take(MOST_IN_THE_HAZE).enumerate() {
            let aside = if self.goals.len() < 7 { PLACES_IN_THE_HAZE[at] } else { at as f32 + 0.95 };
            scene.ridge(self.in_the_haze(goal, EDGE as f32 + each * aside, each * 0.5));
        }
    }

    fn in_the_haze(&self, goal: &Shown, middle: f32, half: f32) -> Ridge {
        let (palette, base) = (self.palette, self.rows());
        let place = Place { middle, half, top: base * (0.3 + chance(goal.seed, 0) * 0.1), base };
        let paints = Paints {
            filled: filled_in(palette, hue_of(palette, goal.hue), Standing::Later),
            rock: rock_in(palette, Standing::Later),
            snow: None,
            glow: None,
        };
        Ridge::new(&goal.shape, goal.seed, place, paints, goal.share)
    }

    fn climbs(&self) -> Vec<Climb> {
        let moves = (0..self.goals.len()).filter(|at| self.goals[*at].standing.has_a_climber());
        moves
            .map(|at| match self.goals[at].near {
                Some(near) => self.climb_on(at, &self.hill(at, near), near),
                None => self.climb_on(at, &self.mountain(at), self.goals[at].share),
            })
            .collect()
    }

    pub fn climber(&self, goal: usize) -> Option<Area> {
        let climb = self.climbs().into_iter().find(|climb| climb.goal == goal)?;
        let (width, height) = if self.size.rows >= BIG_FROM { (8, 5) } else { (5, 3) };
        let left = climb.middle.max(climb.left + 1.0) as i32 - 1;
        Some(Area::new(left, climb.row as i32 - height + 1, width, height))
    }

    fn scene(&self) -> Scene {
        let mut scene = Scene::new(self.size);
        self.put_far_ridges(&mut scene);
        let mut order: Vec<usize> = (0..self.goals.len()).collect();
        order.sort_by_key(|at| (self.goals[*at].standing != Standing::Later, at % 2 == 0));
        let mut above = scene.dots();
        for at in order {
            let goal = &self.goals[at];
            let mountain = self.mountain(at);
            let mut dots = scene.dots();
            let lamps = self.lamps_of(at, &mountain);
            lamps.iter().for_each(|lamp| self.put_lamp(&mut dots, lamp));
            if let Some(rays) = self.rays.filter(|rays| rays.over == at)
                && let Some(lamp) = lamps.iter().rfind(|lamp| lamp.is_lit)
            {
                self.put_rays(&mut above, rays, lamp);
            }
            self.put_sign(&mut dots, at, &mountain);
            if goal.has_gold {
                self.put_flag_of_a_year(&mut dots, &mountain);
            }
            scene.ridge(mountain);
            scene.put(dots);
            if let Some(near) = goal.near.filter(|_| goal.standing.has_a_climber()) {
                let hill = self.hill(at, near);
                let mut dots = scene.dots();
                self.put_flag(&mut dots, &hill);
                scene.ridge(hill);
                scene.put(dots);
            }
        }
        self.climbs().iter().for_each(|climb| self.put_climber(&mut above, climb));
        scene.put(above);
        scene
    }

    fn draw(&self) -> Drawing {
        self.scene().draw(self.is_plain, |column, row| self.paper_at(column, row))
    }

    pub fn paint(self, canvas: &mut Canvas<'_, '_>, area: Area, ranges: &Ranges) {
        for (row, column) in
            (0..self.size.rows).flat_map(|row| (0..self.size.columns).map(move |at| (row, at)))
        {
            let paper = self.paper_at(column, row);
            canvas.cell(area.x + column, area.y + row, ' ', paper, paper);
        }
        ranges.get(self).paint(canvas, area);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(standing: Standing, share: f32) -> Shown {
        let (shape, sign) = ("alp".to_owned(), "house".to_owned());
        Shown { shape, sign, seed: 3, hue: 1, standing, share, lamps: None, near: None, has_gold: false }
    }

    fn range(goals: Vec<Shown>, (columns, rows): (i32, i32), is_plain: bool) -> Range {
        let palette = Palette::default();
        let size = Size { columns, rows };
        Range {
            size,
            palette,
            is_plain,
            goals,
            haze: Vec::new(),
            chosen: Some(0),
            rays: None,
            sky: Sky::Night,
        }
    }

    #[test]
    fn the_height_of_the_colour_is_the_share_to_an_eighth_of_a_row() {
        for share in [0.1_f32, 0.23, 0.5, 0.77, 0.99] {
            let range = range(vec![shown(Standing::Moves, share); 5], (130, 17), false);
            let place = range.place_of(0);
            let drawn = Range::to_an_eighth(share, place);
            assert!((drawn - share).abs() * (place.base - place.top) <= 1.0 / 16.0 + 1e-4, "{share} {drawn}");
            let mountain = range.mountain(0);
            let filled = filled_in(range.palette, hue_of(range.palette, 1), Standing::Moves);
            let line = mountain.row_of(drawn);
            let color = |row: f32| mountain.color_at(mountain.summit(), row).unwrap();
            assert!(!filled.contains(&color(line - 0.1)), "{share}");
            assert!(filled.contains(&color((line + 0.3).min(16.95))), "{share}");
        }
        let place = range(vec![shown(Standing::Moves, 0.0)], (130, 17), false).place_of(0);
        assert_eq!(Range::to_an_eighth(0.0, place), 0.0);
        assert!(Range::to_an_eighth(0.0001, place) > 0.0 && Range::to_an_eighth(0.9999, place) < 1.0);
    }

    #[test]
    fn a_climber_moves_a_tent_rests_and_haze_waits() {
        let goals =
            vec![shown(Standing::Moves, 0.3), shown(Standing::Still, 0.3), shown(Standing::Later, 0.3)];
        let range = range(goals, (130, 17), false);
        assert!(range.climber(0).is_some() && range.climber(1).is_some());
        assert!(range.climber(2).is_none());
        let scene = range.scene();
        let count = |color: Rgb, slot: Span<i32>| {
            let dots = slot.flat_map(|x| (0..17).map(move |y| (x as f32 + 0.25, y as f32 + 0.5)));
            dots.filter(|(x, y)| scene.color_at(*x, *y) == Some(color)).count()
        };
        assert_eq!(count(range.palette.warn, range.slot(0)), 0);
        assert!(count(range.palette.warn, range.slot(1)) > 0);
        assert!(count(range.palette.bright, range.slot(0)) > 0);
        assert_eq!(count(range.palette.bright, range.slot(2)), 0);
    }

    #[test]
    fn climber_and_tent_stand_in_their_own_column() {
        for size in [(60, 9), (80, 11), (130, 17), (200, 27)] {
            for share in [0.0, 0.02, 0.4, 0.8, 1.0] {
                for standing in [Standing::Moves, Standing::Still] {
                    let range = range(vec![shown(standing, share); 5], size, false);
                    for at in 0..5 {
                        let (slot, climber) = (range.slot(at), range.climber(at).unwrap());
                        assert!(slot.contains(&climber.x), "{size:?} {share} {at} {climber:?} {slot:?}");
                        assert!(
                            climber.bottom() <= size.1 + 1 && climber.y >= 0,
                            "{size:?} {share} {climber:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_range_has_a_form_at_every_size_down_to_sixty_by_twenty() {
        for size in [(60, 9), (72, 11), (80, 11), (130, 17), (200, 27), (300, 40)] {
            for count in 1..=7 {
                let drawing = range(vec![shown(Standing::Moves, 0.4); count], size, false).draw();
                assert!(drawing.covers(size.0 / 2, size.1 - 1), "{size:?} {count}");
                assert!(!drawing.covers(0, 0), "{size:?} {count}");
            }
        }
    }

    #[test]
    fn plain_terminals_get_the_range_in_half_blocks() {
        let goals = vec![shown(Standing::Moves, 0.4), shown(Standing::Still, 0.7)];
        let signs = range(goals.clone(), (130, 17), true).draw().characters();
        assert!(signs.chars().all(|sign| " ▌▄".contains(sign)), "{signs}");
        assert!(range(goals, (130, 17), false).draw().characters().chars().any(|sign| !" ▌▄".contains(sign)));
    }

    #[test]
    fn the_range_is_drawn_once_until_something_changes() {
        let ranges = Ranges::default();
        let one = || range(vec![shown(Standing::Moves, 0.4); 3], (80, 11), false);
        let first = ranges.get(one());
        assert!(Rc::ptr_eq(&first, &ranges.get(one())));
        assert!(!Rc::ptr_eq(&first, &ranges.get(Range { chosen: Some(1), ..one() })));
        assert!(!Rc::ptr_eq(
            &first,
            &ranges.get(range(vec![shown(Standing::Moves, 0.5); 3], (80, 11), false))
        ));
    }
}
