use crate::cockpit::{DAY_ENDS, DAY_STARTS, share_of_day};
use crate::dial::Band;
use crate::theme::{Palette, Rgb};
use life_core::daylight::{Light, TOP_OF_BLUE, TOP_OF_GOLD, TOP_OF_NIGHT};
use life_core::light_of_day::LightOfDay;

const GOLD: Rgb = Rgb(255, 214, 90);
const DEEP_GOLD: Rgb = Rgb(255, 190, 0);
const EMBER: Rgb = Rgb(254, 100, 11);
const RED_SUN: Rgb = Rgb(241, 74, 24);
const WARM_WHITE: Rgb = Rgb(255, 250, 230);
const ONLY_EMBER: f64 = -1.0;
const ONLY_GOLD: f64 = 4.0;
const PAST: f32 = 0.24;

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub gold: Rgb,
    pub blue: Rgb,
    pub sun: Rgb,
    pub sun_on_gold: Rgb,
    pub moon: Rgb,
    ember: Rgb,
    night: Rgb,
    day: Rgb,
    ground: Rgb,
}

impl Colors {
    pub fn of(palette: Palette) -> Self {
        let Palette { base, text, accent, bright, .. } = palette;
        let [_, _, yellow, ..] = palette.lists;
        let ground = base.mix(text, 0.13);
        if palette.is_dark() {
            let gold = yellow.mix(GOLD, 0.55);
            Self {
                gold,
                ember: yellow.mix(EMBER, 0.4),
                blue: accent,
                night: base.mix(accent, 0.3),
                day: base.mix(text, 0.5),
                sun: bright.mix(gold, 0.25),
                sun_on_gold: bright.mix(WARM_WHITE, 0.7),
                moon: bright,
                ground,
            }
        } else {
            Self {
                gold: yellow.mix(DEEP_GOLD, 0.8),
                ember: yellow.mix(EMBER, 0.6),
                blue: accent,
                night: base.mix(text.mix(accent, 0.3), 0.62),
                day: base.mix(accent, 0.24),
                sun: RED_SUN,
                sun_on_gold: RED_SUN,
                moon: bright,
                ground,
            }
        }
    }

    fn at(&self, light: Light, height: f64) -> Rgb {
        match light {
            Light::Night => self.night,
            Light::Blue => self.blue,
            Light::Day => self.day,
            Light::Golden => {
                let way = (height - ONLY_EMBER) / (ONLY_GOLD - ONLY_EMBER);
                self.ember.mix(self.gold, way as f32)
            }
        }
    }
}

pub fn bands(light: &LightOfDay, palette: Palette, now: i32) -> Vec<Band> {
    let colors = Colors::of(palette);
    let daylight = &light.daylight;
    let running = light.golden_hour_at(now);
    let heights = [TOP_OF_NIGHT, TOP_OF_BLUE, ONLY_EMBER, ONLY_GOLD, TOP_OF_GOLD];
    let mut cuts: Vec<i32> = heights
        .into_iter()
        .flat_map(|height| daylight.turns_at(height))
        .map(|turn| turn.at)
        .chain([DAY_STARTS, now, DAY_ENDS])
        .filter(|at| (DAY_STARTS..=DAY_ENDS).contains(at))
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    let band = |pair: &[i32]| {
        let middle = pair[0].midpoint(pair[1]);
        let kind = Light::at_height(daylight.height_at(middle));
        let is_running = running.is_some_and(|span| (span.from..span.to).contains(&middle));
        let color = |at: i32| {
            let color = colors.at(kind, daylight.height_at(at));
            if middle < now && !is_running { colors.ground.mix(color, PAST) } else { color }
        };
        Band {
            from: share_of_day(pair[0]),
            to: share_of_day(pair[1]),
            colors: Some((color(pair[0]), color(pair[1]))),
        }
    };
    cuts.windows(2).map(band).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use jiff::tz::TimeZone;
    use life_core::place::{Cities, Place};

    #[test]
    fn the_golden_hour_that_runs_stays_lit_and_the_rest_of_the_past_is_dim() {
        let palette = Palette::default();
        let place = Place::at(51.5, -0.1).unwrap();
        let day = date(2026, 12, 30);
        let london = LightOfDay::over(Some(&place), &Cities::default(), day, &TimeZone::UTC).unwrap();
        let color = |now: i32, minute: i32| {
            let at = share_of_day(minute);
            let bands = bands(&london, palette, now);
            bands.iter().rfind(|band| band.from <= at && at < band.to).unwrap().colors.unwrap()
        };
        let (at_noon, in_gold, at_night) = (720, 15 * 60 + 40, 21 * 60);
        let golden = 15 * 60 + 10;
        assert_eq!(color(at_noon, golden), color(in_gold, golden));
        assert!(
            color(at_night, golden).0.distance(palette.base)
                < color(at_noon, golden).0.distance(palette.base)
        );
        assert!(color(in_gold, 13 * 60) != color(at_noon, 13 * 60));
    }
}
