use life_core::own_filter::OwnFilter;
use life_core::schema::LIST_COLORS;
use life_core::tasks::List;
use life_core::today::Priority;
use opentui::prelude::Color;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6 && digits.is_ascii())?;
        let channel = |start: usize| u8::from_str_radix(&digits[start..start + 2], 16).ok();
        Some(Self(channel(0)?, channel(2)?, channel(4)?))
    }

    pub fn mix(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let blend =
            |from: u8, to: u8| (f32::from(from) + (f32::from(to) - f32::from(from)) * amount).round() as u8;
        Self(blend(self.0, other.0), blend(self.1, other.1), blend(self.2, other.2))
    }

    fn linear(self) -> [f32; 3] {
        [self.0, self.1, self.2].map(|channel| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        })
    }

    fn luminance(self) -> f32 {
        let [red, green, blue] = self.linear();
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    fn oklab(self) -> [f32; 3] {
        let mixed = |weights: [f32; 3], of: [f32; 3]| {
            weights.iter().zip(of).map(|(weight, value)| weight * value).sum::<f32>()
        };
        let light = self.linear();
        let cones =
            [[0.412_22, 0.536_33, 0.051_45], [0.211_9, 0.680_7, 0.107_4], [0.088_3, 0.281_72, 0.629_98]]
                .map(|weights| mixed(weights, light).cbrt());
        [[0.210_45, 0.793_62, -0.004_07], [1.978, -2.428_59, 0.450_59], [0.025_9, 0.782_77, -0.808_68]]
            .map(|weights| mixed(weights, cones))
    }

    pub fn distance(self, other: Self) -> f32 {
        let pairs = self.oklab().into_iter().zip(other.oklab());
        pairs.map(|(one, two)| (one - two).powi(2)).sum::<f32>().sqrt()
    }

    pub fn contrast(self, other: Self) -> f32 {
        let (left, right) = (self.luminance(), other.luminance());
        (left.max(right) + 0.05) / (left.min(right) + 0.05)
    }

    fn readable_on(self, background: Self, toward: Self, ratio: f32) -> Self {
        (0..=20)
            .map(|step| self.mix(toward, step as f32 / 20.0))
            .find(|color| color.contrast(background) >= ratio)
            .unwrap_or(toward)
    }

    pub fn legible_on(self, paper: Self, ratio: f32) -> Self {
        self.readable_on(paper, contrast_end(paper), ratio)
    }

    pub fn color(self) -> Color {
        Color::rgb(self.0, self.1, self.2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub base: Rgb,
    pub raised: Rgb,
    pub selection: Rgb,
    pub text: Rgb,
    pub bright: Rgb,
    pub muted: Rgb,
    pub faint: Rgb,
    pub accent: Rgb,
    pub good: Rgb,
    pub warn: Rgb,
    pub cool: Rgb,
    pub alarm: Rgb,
    pub lists: [Rgb; LIST_COLORS.len()],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Quiet,
    Calm,
    Strong,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    pub paper: Rgb,
    pub edge: Rgb,
    pub ink: Rgb,
    pub aside: Rgb,
}

const THEME_NAMES: [&str; LIST_COLORS.len()] =
    ["red", "orange", "yellow", "green", "cyan", "blue", "magenta", "bright_magenta"];

const FALLBACK: &str = r##"
accent = "#7aa2f7"
selection = "#283457"
muted = "#7a83ab"
background = "#1a1b26"
lighter_background = "#24283b"
foreground = "#c0caf5"
bright_foreground = "#e6eaff"
green = "#9ece6a"
yellow = "#e0af68"
blue = "#7dcfff"
red = "#f7768e"
orange = "#ff9e64"
cyan = "#73daca"
magenta = "#bb9af7"
bright_magenta = "#f5a9d0"
"##;

impl Default for Palette {
    fn default() -> Self {
        Self::from_colors(FALLBACK).expect("the built-in palette is complete")
    }
}

impl Palette {
    pub fn from_colors(text: &str) -> Option<Self> {
        let colors: HashMap<&str, Rgb> = text
            .lines()
            .filter_map(|line| {
                let (name, value) = line.split_once('=')?;
                Some((name.trim(), Rgb::parse(value.trim().trim_matches('"'))?))
            })
            .collect();
        let color = |name: &str| colors.get(name).copied();
        let base = color("background")?;
        let text = color("foreground")?.readable_on(base, contrast_end(base), 7.0);
        let bright = color("bright_foreground").unwrap_or(text).readable_on(base, contrast_end(base), 9.0);
        let accent = color("accent")?;
        let raised = base.mix(text, 0.055);
        let vivid = |name: &str| color(name).unwrap_or(accent).readable_on(raised, text, 3.2);
        Some(Self {
            base,
            raised,
            selection: base.mix(accent, 0.2),
            text,
            bright,
            muted: color("muted").unwrap_or(text).readable_on(raised, text, 4.5),
            faint: base.mix(text, 0.24),
            accent: accent.readable_on(raised, text, 3.6),
            good: vivid("green"),
            warn: vivid("yellow"),
            cool: vivid("blue"),
            alarm: vivid("red"),
            lists: THEME_NAMES.map(vivid),
        })
    }

    pub fn of_list(&self, list: &List) -> Rgb {
        self.color_named(list.color.as_deref(), &list.reference)
    }

    pub fn of_filter(&self, filter: &OwnFilter) -> Rgb {
        self.color_named(filter.color.as_deref(), &filter.reference)
    }

    fn color_named(&self, color: Option<&str>, reference: &str) -> Rgb {
        let chosen = LIST_COLORS.iter().position(|name| color == Some(name));
        let letters = || reference.bytes().map(usize::from).sum::<usize>();
        self.lists[chosen.unwrap_or_else(|| letters() % LIST_COLORS.len())]
    }

    pub fn fill(&self, color: Rgb, weight: Weight) -> Fill {
        let (depth, ink, contrast) = match weight {
            Weight::Quiet => (0.08, self.muted, 4.5),
            Weight::Calm => (0.24, self.text, 6.0),
            Weight::Strong => (0.5, self.bright, 6.0),
        };
        let paper = self.raised.mix(color, depth);
        Fill {
            paper,
            edge: if weight == Weight::Quiet { paper.mix(color, 0.4) } else { color },
            ink: ink.legible_on(paper, contrast),
            aside: self.muted.legible_on(paper, 4.5),
        }
    }

    pub fn on_paper(self, paper: Rgb) -> Self {
        let ink = |color: Rgb, ratio: f32| color.legible_on(paper, ratio);
        let vivid = |color: Rgb| ink(color, 4.5);
        let text = ink(self.text, 7.0);
        Self {
            base: paper,
            raised: paper,
            selection: paper.mix(self.accent, 0.24),
            text,
            bright: ink(self.bright, 9.0),
            muted: vivid(self.muted),
            faint: paper.mix(text, 0.24),
            accent: vivid(self.accent),
            good: vivid(self.good),
            warn: vivid(self.warn),
            cool: vivid(self.cool),
            alarm: vivid(self.alarm),
            lists: self.lists.map(vivid),
        }
    }

    pub fn of_categories(&self) -> Vec<Rgb> {
        const NEAREST_IN_THEME: f32 = 0.05;
        const NEAREST_MADE: f32 = 0.07;
        const FROM_SIGNS_IN_THEME: f32 = 0.07;
        const FROM_SIGNS_MADE: f32 = 0.11;
        let [_, orange, yellow, _, cyan, blue, magenta, pink] = self.lists;
        let own = [blue, orange, magenta, yellow, pink, cyan];
        let between = [
            (blue, magenta),
            (orange, pink),
            (cyan, blue),
            (orange, yellow),
            (magenta, pink),
            (yellow, cyan),
        ];
        let made = between.into_iter().map(|(one, two)| one.mix(two, 0.5));
        let made = made.chain(own.map(|color| color.mix(self.text, 0.5)));
        let mut kept: Vec<Rgb> = Vec::new();
        for (colors, from_signs, nearest) in [
            (own.to_vec(), FROM_SIGNS_IN_THEME, NEAREST_IN_THEME),
            (made.collect(), FROM_SIGNS_MADE, NEAREST_MADE),
        ] {
            let is_no_sign =
                |color: &Rgb| [self.good, self.alarm].iter().all(|sign| color.distance(*sign) >= from_signs);
            let mut left: Vec<Rgb> = colors.into_iter().filter(is_no_sign).collect();
            while !left.is_empty() {
                let apart = |color: Rgb| {
                    let taken = kept.iter().chain([&self.muted]);
                    taken.map(|other| color.distance(*other)).fold(f32::INFINITY, f32::min)
                };
                let farthest = |best: usize, at: usize| {
                    if apart(left[at]) > apart(left[best]) { at } else { best }
                };
                let best = if kept.is_empty() { 0 } else { (0..left.len()).fold(0, farthest) };
                let is_apart = apart(left[best]) >= nearest;
                let color = left.remove(best);
                kept.extend(is_apart.then_some(color));
            }
        }
        if kept.is_empty() {
            kept.push(self.accent);
        }
        let darker: Vec<Rgb> = kept.iter().map(|color| color.mix(self.base, 0.35)).collect();
        kept.extend(darker);
        kept
    }

    pub fn is_dark(&self) -> bool {
        self.base.luminance() < self.text.luminance()
    }

    pub fn on(&self, paper: Rgb) -> Rgb {
        let ends = [self.base, self.bright, contrast_end(paper)];
        let best = ends.into_iter().find(|ink| ink.contrast(paper) >= 4.5);
        best.unwrap_or(contrast_end(paper))
    }

    pub fn of_priority(&self, priority: Priority) -> Rgb {
        match priority {
            Priority::High => self.alarm,
            Priority::Medium => self.warn,
            Priority::Low => self.cool,
        }
    }

    pub fn current() -> Self {
        theme_files()
            .into_iter()
            .find_map(|path| Self::from_colors(&fs::read_to_string(path).ok()?))
            .unwrap_or_default()
    }
}

fn contrast_end(background: Rgb) -> Rgb {
    if background.luminance() < 0.18 { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) }
}

fn theme_files() -> Vec<PathBuf> {
    if let Some(path) = env::var_os("LIFE_THEME") {
        return vec![PathBuf::from(path)];
    }
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    [".local/state/omarchy/current/theme/colors.toml", ".config/omarchy/current/theme/colors.toml"]
        .into_iter()
        .map(|path| home.join(path))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stays_readable_on_a_pale_theme_with_weak_colors() {
        let palette = Palette::from_colors(
            "accent = \"#eeee00\"\nbackground = \"#eff1f5\"\nforeground = \"#9ca0b0\"\nmuted = \"#dddddd\"",
        )
        .unwrap();
        assert!(palette.text.contrast(palette.base) >= 7.0);
        assert!(palette.muted.contrast(palette.raised) >= 4.5);
        assert!(palette.accent.contrast(palette.raised) >= 3.6);
    }

    #[test]
    fn category_colors_differ_from_each_other_and_from_good_and_alarm_in_three_themes() {
        let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
            yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
        let green = "accent = \"#e8918a\"\nbackground = \"#0f1a1b\"\nforeground = \"#e4e2d6\"\nred = \"#dd6f66\"\n\
            yellow = \"#e3b567\"\ngreen = \"#8fb37a\"\ncyan = \"#66b8b4\"\nblue = \"#74a7cf\"\nmagenta = \"#c78bab\"\n\
            orange = \"#e2874d\"\nbright_magenta = \"#dda9c5\"\nmuted = \"#6d8784\"";
        for theme in [None, Some(light), Some(green)] {
            let palette = theme.map_or_else(Palette::default, |theme| Palette::from_colors(theme).unwrap());
            let colors = palette.of_categories();
            assert!(colors.len() >= 10, "{theme:?} {}", colors.len());
            for (index, color) in colors[..colors.len() / 2].iter().enumerate() {
                for sign in [palette.good, palette.alarm] {
                    assert!(color.distance(sign) >= 0.07, "{theme:?} {color:?}");
                }
                for other in colors[..index].iter().chain([&palette.muted]) {
                    assert!(color.distance(*other) >= 0.05, "{theme:?} {color:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn a_theme_with_one_color_still_gives_categories_a_color() {
        let same = ["red", "yellow", "green", "blue", "cyan", "magenta", "orange", "bright_magenta"];
        let colors: String = same.iter().map(|name| format!("{name} = \"#8fb37a\"\n")).collect();
        let theme =
            format!("accent = \"#8fb37a\"\nbackground = \"#0f1a1b\"\nforeground = \"#e4e2d6\"\n{colors}");
        assert!(!Palette::from_colors(&theme).unwrap().of_categories().is_empty());
    }

    #[test]
    fn text_is_readable_on_every_block_in_dark_and_light_themes() {
        let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
            yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
        for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
            let colors = palette.lists.into_iter().chain([palette.cool, palette.warn, palette.muted]);
            for color in colors.chain([palette.accent]) {
                for weight in [Weight::Quiet, Weight::Calm, Weight::Strong] {
                    let fill = palette.fill(color, weight);
                    let contrast = fill.ink.contrast(fill.paper).min(fill.aside.contrast(fill.paper));
                    assert!(contrast >= 4.5, "{contrast} for {weight:?} {color:?}");
                }
                assert!(palette.on(color).contrast(color) >= 4.5, "{color:?}");
            }
        }
    }

    #[test]
    fn an_incomplete_theme_is_refused() {
        assert_eq!(Palette::from_colors("accent = \"#ffffff\""), None);
        assert_eq!(Rgb::parse("#12345"), None);
        assert_eq!(Rgb::parse("#ééé"), None);
    }
}
