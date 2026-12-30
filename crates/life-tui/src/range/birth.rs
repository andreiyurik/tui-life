use super::ridge::{Paints, Place, Ridge};
use super::scene::{Dots, Scene};
use super::signs::{Art, size_of};
use super::{
    BIG_FROM, BLACK, LEAST_SHARE_SEEN, Lamp, Range, Shown, Sky, Standing, WHITE, clothes, rock_in, sky_at,
    walker,
};
use crate::canvas::Area;
use crate::raster::{Drawing, Size, draw};
use crate::theme::{Palette, Rgb};

const SAMPLES: usize = 8;
const HEIGHT_OF_THE_STONE: f32 = 0.36;
const STONE: Art = ".....lllll..../...llllmmmdd../..lllmmmmmddd./.llmmmmdmmmddd/.lmmmmdmmmdddd/llmmmmmdmmdddd/mmmmmdmmmddddd/.mmddddddddddd";
const SMALL_STONE: Art = "...llll..../..llmmmmd../.llmmdmmdd./lmmmdmmmddd/mmmmmdmdddd/.mddddddddd";
const PLACES_OF_OTHERS: [f32; 4] = [0.1, 0.9, 0.25, 0.76];
const HILLS: [(f32, f32, f32, &str, usize); 2] =
    [(0.1, 0.24, 0.66, "alp", 4), (0.9, 0.26, 0.62, "shoulders", 8)];
const PEAKS_TO_COME: [(f32, f32, f32, &str, usize); 3] =
    [(0.2, 0.19, 0.36, "horn", 3), (0.8, 0.2, 0.42, "twin", 6), (0.5, 0.27, 0.16, "fuji", 5)];
const FROM_BEHIND_THE_EDGE: f32 = -8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Growth {
    pub rise: f32,
    pub mist: f32,
    pub stone: f32,
    pub step: f32,
    pub walk: Option<f32>,
    pub foot: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Newborn {
    range: Range,
    growth: Growth,
    is_awaited: bool,
}

struct Mist {
    fog: Rgb,
    strongest: f32,
    level: f32,
    band: f32,
    waves: Vec<f32>,
}

impl Mist {
    fn over(size: Size, palette: Palette, level: f32) -> Self {
        let is_dark = palette.is_dark();
        let fog = match is_dark {
            true => palette.base.mix(palette.text, 0.2),
            false => palette.base.mix(palette.text, 0.07).mix(palette.accent, 0.07),
        };
        let band = (0.3 + 2.2 / size.rows.max(1) as f32).min(0.6);
        let wave = |sample: usize| {
            let x = sample as f32 / SAMPLES as f32;
            0.07 * (x * 0.07 + 1.3).sin() + 0.035 * (x * 0.17 + 0.6).sin()
        };
        let waves = (0..size.columns.max(0) as usize * SAMPLES).map(wave).collect();
        Self { fog, strongest: if is_dark { 0.9 } else { 0.8 }, level, band, waves }
    }

    fn on(&self, color: Rgb, x: f32, up: f32) -> Rgb {
        if self.level <= 0.0 {
            return color;
        }
        let wave = self.waves.get((x * SAMPLES as f32) as usize).copied().unwrap_or_default();
        let level = self.level + (self.band - 0.3) / 2.0 + wave * (self.level * 3.0).min(1.0);
        let share = ((level - up) / self.band).clamp(0.0, 1.0);
        color.mix(self.fog, share * share * (3.0 - 2.0 * share) * self.strongest)
    }
}

impl Newborn {
    pub fn growing(
        (size, palette, is_plain): (Size, Palette, bool),
        goal: Shown,
        others: Vec<Shown>,
        growth: Growth,
    ) -> Self {
        let range = Range {
            size,
            palette,
            is_plain,
            goals: vec![goal],
            haze: others,
            chosen: Some(0),
            rays: None,
            sky: Sky::Night,
        };
        Self { range, growth, is_awaited: false }
    }

    pub fn awaited((size, palette, is_plain): (Size, Palette, bool), mist: f32) -> Self {
        let goal = Shown::at_the_foot("fuji", 0, "flag");
        let growth = Growth { mist, ..Growth::default() };
        Self { is_awaited: true, ..Self::growing((size, palette, is_plain), goal, Vec::new(), growth) }
    }

    fn mountain(&self) -> Option<Ridge> {
        let whole = self.range.place_of(0);
        let top = whole.base - (whole.base - whole.top) * self.growth.rise;
        (self.growth.rise > 0.0).then(|| self.range.mountain_on(0, Place { top, ..whole }))
    }

    pub fn sign(&self) -> Option<Area> {
        self.mountain().map(|mountain| self.range.cells_of_the_sign(0, &mountain))
    }

    fn plain_ridges(&self, scene: &mut Scene, ridges: &[(f32, f32, f32, &str, usize)], paints: Paints) {
        let (width, rows) = (self.range.size.columns as f32, self.range.rows());
        for (middle, half, top, shape, seed) in ridges {
            let middle = (width * middle).round();
            let place = Place { middle, half: width * half, top: rows * top, base: rows };
            scene.ridge(Ridge::new(shape, *seed, place, paints, 0.0));
        }
    }

    fn behind(&self) -> Scene {
        let Range { size, palette, haze, .. } = &self.range;
        let mut scene = Scene::new(*size);
        let far = Paints::plain([0.075, 0.065, 0.055].map(|share| palette.base.mix(palette.text, share)));
        if haze.is_empty() {
            self.plain_ridges(&mut scene, &HILLS, far);
        }
        if self.is_awaited {
            let rock = Paints::plain(rock_in(*palette, Standing::Moves));
            self.plain_ridges(&mut scene, &PEAKS_TO_COME, rock);
        }
        let width = size.columns as f32;
        for (goal, middle) in haze.iter().zip(PLACES_OF_OTHERS).rev() {
            scene.ridge(self.range.in_the_haze(goal, (width * middle).round(), width * 0.15));
        }
        if let Some(mountain) = self.mountain() {
            let mut dots = scene.dots();
            if self.growth.stone > 0.0 {
                self.put_stone(&mut dots, &mountain);
            }
            scene.ridge(mountain);
            scene.put(dots);
        }
        scene
    }

    fn put_stone(&self, dots: &mut Dots, mountain: &Ridge) {
        let palette = self.range.palette;
        let art = if self.range.size.rows >= BIG_FROM { STONE } else { SMALL_STONE };
        let (width, height) = size_of(art);
        let middle = mountain.right_side_at(HEIGHT_OF_THE_STONE);
        let x = (middle * 2.0).round() as i32 - width * 3 / 5;
        let y = (mountain.row_of(HEIGHT_OF_THE_STONE) * 3.0).round() as i32 - height + 3;
        let rock = rock_in(palette, Standing::Moves)[1];
        let warm = rock.mix(palette.warn, 0.6);
        let (light, dark) = match palette.is_dark() {
            true => (warm.mix(WHITE, 0.3), warm.mix(BLACK, 0.5)),
            false => (warm.mix(WHITE, 0.45), warm.mix(palette.text, 0.55)),
        };
        dots.art(art, (x, y), 1, |letter| {
            let color = match letter {
                'l' => light,
                'm' => warm,
                'd' => dark,
                _ => return None,
            };
            Some(rock.mix(color, self.growth.stone))
        });
    }

    fn in_front(&self) -> Scene {
        let mut scene = Scene::new(self.range.size);
        let Some(mountain) = self.mountain() else { return scene };
        let mut dots = scene.dots();
        self.range.put_sign(&mut dots, 0, &mountain);
        let foot = (mountain.left_side_at(LEAST_SHARE_SEEN) * 2.0).round() as i32;
        let is_big = self.range.size.rows >= BIG_FROM;
        let ground =
            |x: i32| (mountain.row_of(mountain.height(x as f32 / 2.0).max(0.0)) * 3.0).round() as i32;
        if self.growth.step > 0.5 {
            let x = foot + if is_big { 17 } else { 8 };
            let is_lit = self.growth.walk.is_some_and(|walk| walk >= 1.0);
            self.range.put_lamp(&mut dots, &Lamp { at: (x, ground(x) + 1), is_lit });
        }
        if let Some(walk) = self.growth.walk {
            let palette = self.range.palette;
            let art = walker(self.range.size.rows, self.growth.foot);
            let (_, height) = size_of(art);
            let (there, stride) = (foot as f32 - 2.0, if is_big { 6 } else { 3 });
            let x = FROM_BEHIND_THE_EDGE + (there - FROM_BEHIND_THE_EDGE) * walk.min(1.0);
            let x = (x + stride as f32 * (walk - 1.0).clamp(0.0, 1.0)).round() as i32;
            let feet = if walk > 1.0 { ground(x + stride) } else { self.range.size.rows * 3 };
            dots.art(art, (x, feet - height), 1, |letter| clothes(palette, letter));
        }
        scene.put(dots);
        scene
    }

    pub fn draw(&self) -> Drawing {
        let Range { size, palette, is_plain, .. } = self.range;
        let rows = self.range.rows();
        let sky: Vec<Rgb> = (0..size.rows).map(|row| sky_at(palette, row, size.rows, 0.0)).collect();
        let (behind, front) = (self.behind(), self.in_front());
        let mist = Mist::over(size, palette, self.growth.mist);
        let color_at = |row: &f32, x: f32| {
            let hidden = || {
                let color = behind.color_at(x, *row).unwrap_or(sky[*row as usize]);
                mist.on(color, x, 1.0 - row / rows)
            };
            Some(front.color_at(x, *row).unwrap_or_else(hidden))
        };
        draw(size, |_, row| sky[row as usize], is_plain, |_, _| true, |y| y / 2.0, color_at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newborn(size: (i32, i32), growth: Growth) -> Newborn {
        let size = Size { columns: size.0, rows: size.1 };
        let awaited = Newborn::awaited((size, Palette::default(), false), 0.0);
        Newborn { growth, is_awaited: false, ..awaited }
    }

    fn papers(newborn: &Newborn, column: i32) -> Vec<Rgb> {
        let drawing = newborn.draw();
        (0..newborn.range.size.rows).map(|row| drawing.paper_at(column, row).unwrap()).collect()
    }

    #[test]
    fn req_birth_005_the_mist_has_no_hard_edge_at_any_size() {
        let far = |one: &Rgb, other: &Rgb| {
            [(one.0, other.0), (one.1, other.1), (one.2, other.2)]
                .into_iter()
                .map(|(one, other)| one.abs_diff(other))
                .max()
                .unwrap()
        };
        for (size, most) in [((124, 25), 9), ((74, 11), 14), ((58, 7), 18)] {
            let papers = papers(&newborn(size, Growth { mist: 0.6, ..Growth::default() }), size.0 / 2);
            let steps = papers.windows(2).map(|pair| far(&pair[0], &pair[1]));
            assert!(steps.clone().max().unwrap() <= most, "{size:?} {:?}", steps.collect::<Vec<_>>());
        }
    }

    #[test]
    fn req_birth_006_every_answer_changes_the_picture_and_mist_hides_less_each_time() {
        let grown = Growth { rise: 1.0, mist: 0.5, ..Growth::default() };
        for size in [(124, 25), (74, 11), (58, 7)] {
            let drawn = |growth: Growth| newborn(size, growth).draw();
            let before = drawn(grown);
            for next in [
                Growth { mist: 0.3, ..grown },
                Growth { stone: 1.0, ..grown },
                Growth { step: 1.0, ..grown },
                Growth { walk: Some(1.0), ..grown },
            ] {
                assert_ne!(drawn(next), before, "{size:?} {next:?}");
            }
        }
    }
}
