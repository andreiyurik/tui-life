use crate::dial::Band;
use crate::theme::{Palette, Rgb};
use life_core::day_left::share_of_day;
use life_core::daylight::Light;
use life_core::light_of_day::{LightOfDay, Piece};

const GOLD: Rgb = Rgb(255, 214, 90);
const DEEP_GOLD: Rgb = Rgb(255, 190, 0);
const EMBER: Rgb = Rgb(254, 100, 11);
const RED_SUN: Rgb = Rgb(241, 74, 24);
const WARM_WHITE: Rgb = Rgb(255, 250, 230);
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

    fn at(&self, light: Light, warmth: f32) -> Rgb {
        match light {
            Light::Night => self.night,
            Light::Blue => self.blue,
            Light::Day => self.day,
            Light::Golden => self.ember.mix(self.gold, warmth),
        }
    }
}

pub fn bands(light: &LightOfDay, palette: Palette, now: i32) -> Vec<Band> {
    let colors = Colors::of(palette);
    let band = |piece: Piece| {
        let color = |warmth: f32| {
            let color = colors.at(piece.light, warmth);
            if piece.is_past { colors.ground.mix(color, PAST) } else { color }
        };
        let [from, to] = piece.warmth.map(color);
        Band {
            from: share_of_day(piece.span.from),
            to: share_of_day(piece.span.to),
            colors: Some((from, to)),
        }
    };
    light.pieces(now).into_iter().map(band).collect()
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
