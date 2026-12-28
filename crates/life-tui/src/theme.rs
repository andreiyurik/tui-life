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

    fn luminance(self) -> f32 {
        let linear = |channel: u8| {
            let value = f32::from(channel) / 255.0;
            if value <= 0.040_45 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(self.0) + 0.7152 * linear(self.1) + 0.0722 * linear(self.2)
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
