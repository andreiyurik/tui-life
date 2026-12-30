use crate::cockpit::{DAY_ENDS, DAY_STARTS, share_of_day};
use crate::dial::Band;
use crate::theme::{Palette, Rgb};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use life_core::daylight::{A_DAY, Daylight, HORIZON, Light, TOP_OF_BLUE, TOP_OF_GOLD, TOP_OF_NIGHT};
use life_core::place::{Cities, Place};
use life_core::text::short_length;

const GOLD: Rgb = Rgb(255, 214, 90);
const DEEP_GOLD: Rgb = Rgb(255, 190, 0);
const EMBER: Rgb = Rgb(254, 100, 11);
const RED_SUN: Rgb = Rgb(241, 74, 24);
const WARM_WHITE: Rgb = Rgb(255, 250, 230);
const ONLY_EMBER: f64 = -1.0;
const ONLY_GOLD: f64 = 4.0;
const PAST: f32 = 0.24;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Gold,
    Bright,
    Plain,
    Quiet,
}

pub type Words = Vec<(String, Tone)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    pub place: Place,
    pub is_a_guess: bool,
    pub light: Daylight,
    zone: TimeZone,
}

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

pub fn clock(minute: i32) -> String {
    let minute = minute.rem_euclid(A_DAY);
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

impl Sky {
    pub fn over(typed: Option<&Place>, cities: &Cities, day: Date, zone: &TimeZone) -> Option<Self> {
        let guess = || cities.of_the_zone(zone.iana_name()?);
        let place = typed.or_else(guess)?.clone();
        let light = Daylight::of(&place, day, zone);
        Some(Self { is_a_guess: typed.is_none(), light, place, zone: zone.clone() })
    }

    pub fn is_still_right(&self, typed: Option<&Place>, day: Date, zone: &TimeZone) -> bool {
        let is_same_place = match typed {
            Some(typed) => !self.is_a_guess && *typed == self.place,
            None => self.is_a_guess,
        };
        is_same_place && self.light.day == day && self.zone == *zone
    }

    pub fn is_golden(&self, now: i32) -> bool {
        self.golden_now(now).is_some()
    }

    fn golden_now(&self, now: i32) -> Option<(i32, i32)> {
        let span = self.light.golden_after(now).filter(|span| span.from <= now)?;
        Some((span.from, span.to))
    }

    pub fn bands(&self, palette: Palette, now: i32) -> Vec<Band> {
        let colors = Colors::of(palette);
        let running = self.golden_now(now);
        let heights = [TOP_OF_NIGHT, TOP_OF_BLUE, ONLY_EMBER, ONLY_GOLD, TOP_OF_GOLD];
        let mut cuts: Vec<i32> = heights
            .into_iter()
            .flat_map(|height| self.light.turns_at(height))
            .map(|turn| turn.at)
            .chain([DAY_STARTS, now, DAY_ENDS])
            .filter(|at| (DAY_STARTS..=DAY_ENDS).contains(at))
            .collect();
        cuts.sort_unstable();
        cuts.dedup();
        let band = |pair: &[i32]| {
            let middle = pair[0].midpoint(pair[1]);
            let light = Light::at_height(self.light.height_at(middle));
            let is_running = running.is_some_and(|(from, to)| (from..to).contains(&middle));
            let color = |at: i32| {
                let color = colors.at(light, self.light.height_at(at));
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

    fn golden_told(&self, now: i32) -> [Words; 2] {
        let about = if self.is_a_guess { "about " } else { "" };
        let name = || ("golden hour".to_owned(), Tone::Gold);
        let Some(span) = self.light.golden_after(now) else {
            let none = vec![("no golden hour today".to_owned(), Tone::Plain)];
            return [none.clone(), none];
        };
        let short = match span.from {
            from if from <= now => vec![name(), (format!(" until {about}{}", clock(span.to)), Tone::Bright)],
            from => {
                let day = if from >= A_DAY { " tomorrow" } else { "" };
                let times = format!("{}-{}", clock(from), clock(span.to));
                vec![name(), (format!("{day} {about}{times}"), Tone::Bright)]
            }
        };
        let aside = match span.from {
            from if from <= now => format!(", {} left", short_length((span.to - now) as u32)),
            from if from >= A_DAY => String::new(),
            from => format!(", in {}", short_length((from - now) as u32)),
        };
        let long = short.iter().cloned().chain([(aside, Tone::Quiet)]).collect();
        [long, short]
    }

    fn sun_told(&self, now: i32) -> Words {
        let Some(turn) = self.light.sun_turns_after(now) else {
            let stays = if self.light.height_at(now) >= HORIZON { "up" } else { "down" };
            return vec![(format!("   the sun stays {stays}"), Tone::Quiet)];
        };
        let name = if turn.is_rising { "sunrise" } else { "sunset" };
        vec![(format!("   {name} "), Tone::Quiet), (clock(turn.at), Tone::Plain)]
    }

    pub fn told(&self, now: i32) -> [Words; 3] {
        let [long, short] = self.golden_told(now);
        let whole = long.iter().cloned().chain(self.sun_told(now)).collect();
        [whole, long, short]
    }

    pub fn place_told(&self) -> String {
        if self.is_a_guess {
            format!("about {}, from the time zone", self.place)
        } else {
            self.place.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const DAY: Date = date(2026, 12, 30);

    fn sky((latitude, longitude): (f64, f64), day: Date) -> Sky {
        let place = Place::at(latitude, longitude).unwrap();
        Sky::over(Some(&place), &Cities::default(), day, &TimeZone::UTC).unwrap()
    }

    fn told(sky: &Sky, now: i32) -> String {
        sky.told(now)[0].iter().map(|(words, _)| words.as_str()).collect()
    }

    #[test]
    fn the_line_tells_the_golden_hour_that_runs_the_next_one_and_the_one_of_tomorrow() {
        let london = sky((51.5, -0.1), DAY);
        assert_eq!(told(&london, 12 * 60 + 20), "golden hour 14:59-16:25, in 2h39m   sunset 16:00");
        assert_eq!(told(&london, 15 * 60 + 40), "golden hour until 16:25, 45m left   sunset 16:00");
        assert_eq!(told(&london, 21 * 60 + 40), "golden hour tomorrow 07:41-09:07   sunrise 08:06");
    }

    #[test]
    fn what_never_comes_is_told_calmly() {
        let north = |day: Date| sky((78.2, 15.6), day);
        assert_eq!(told(&north(date(2026, 6, 21)), 720), "no golden hour today   the sun stays up");
        assert_eq!(told(&north(date(2026, 12, 21)), 720), "no golden hour today   the sun stays down");
    }

    #[test]
    fn the_golden_hour_that_runs_stays_lit_and_the_rest_of_the_past_is_dim() {
        let palette = Palette::default();
        let london = sky((51.5, -0.1), DAY);
        let color = |now: i32, minute: i32| {
            let at = share_of_day(minute);
            let bands = london.bands(palette, now);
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

    #[test]
    fn a_guess_is_told_as_one_and_no_place_is_no_sky() {
        let cities = Cities::read("GB\t+513030-0000731\tEurope/London");
        let zone = TimeZone::get("Europe/London").unwrap();
        let guessed = Sky::over(None, &cities, DAY, &zone).unwrap();
        assert_eq!(guessed.place_told(), "about London, from the time zone");
        assert_eq!(told(&guessed, 720), "golden hour about 14:59-16:25, in 2h59m   sunset 16:00");
        assert!(guessed.is_still_right(None, DAY, &zone));
        assert!(!guessed.is_still_right(Some(&guessed.place), DAY, &zone));
        assert_eq!(Sky::over(None, &cities, DAY, &TimeZone::UTC), None);
    }
}
