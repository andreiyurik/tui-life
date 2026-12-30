use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{chip, placed};
use crate::keys::Act;
use crate::screen::{Hit, Screen};
use crate::sky::{Colors, Sky, Tone, Words, clock};
use crate::theme::Rgb;
use life_core::daylight::{A_DAY, Light, Parts, Span, Sun};
use life_core::text::short_length;

pub const WIDTH: i32 = 37;
pub const ROWS: i32 = 8;
pub const ROWS_WITH_AIR: i32 = 11;
const WIDTH_OF_A_COLUMN: i32 = 13;
const ASKS_FOR_A_PLACE: [(&str, Tone); 2] = [("z", Tone::Bright), (" sunrise and golden hour", Tone::Quiet)];

fn width_of(canvas: &Canvas<'_, '_>, words: &Words) -> i32 {
    words.iter().map(|(text, _)| canvas.width_of(text)).sum()
}

fn ink_of(canvas: &Canvas<'_, '_>, tone: Tone) -> Ink {
    let palette = canvas.palette;
    match tone {
        Tone::Gold => Ink::new(Colors::of(palette).gold).bold(),
        Tone::Bright => Ink::new(palette.bright),
        Tone::Plain => Ink::new(palette.text),
        Tone::Quiet => Ink::new(palette.muted),
    }
}

pub fn paint_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, center: Option<i32>) {
    let asks = || ASKS_FOR_A_PLACE.map(|(text, tone)| (text.to_owned(), tone)).to_vec();
    let ways = match &screen.cockpit.sky {
        Some(sky) => sky.told(screen.day_left().now).to_vec(),
        None => vec![asks()],
    };
    let Some(words) = ways.into_iter().find(|words| width_of(canvas, words) <= line.width) else { return };
    let width = width_of(canvas, &words);
    let start = center.map_or(line.x, |center| (center - width / 2).max(line.x));
    let mut x = start;
    for (text, tone) in &words {
        x = canvas.text(x, line.y, text, ink_of(canvas, *tone));
    }
    canvas.press(Area::new(start, line.y, width, 1), Act::Fold);
}

fn span_told(span: Span) -> String {
    if span.from == 0 {
        return format!("until {}", clock(span.to));
    }
    format!("{}-{}", clock(span.from), clock(span.to))
}

fn halves(sky: &Sky, light: Light) -> Vec<String> {
    let told = |span: Option<Span>| span.map_or_else(|| "not today".to_owned(), span_told);
    match sky.light.parts_of(light) {
        Parts::Never => vec!["not today".to_owned()],
        Parts::AroundNoon(span) => vec![format!("{}, noon too", span_told(span))],
        Parts::Apart { morning, evening } => vec![told(morning), told(evening)],
    }
}

fn sun_told(sky: &Sky) -> Vec<String> {
    let told = |way: &str, at: Option<i32>| match at {
        Some(at) => format!("{way} {}", clock(at)),
        None => format!("not {way}"),
    };
    match sky.light.sun() {
        Sun::StaysUp => vec!["up all day".to_owned()],
        Sun::StaysDown => vec!["down all day".to_owned()],
        Sun::Turns { up, down } => vec![told("up", up), told("down", down)],
    }
}

fn length_told(sky: &Sky) -> String {
    match sky.light.minutes_of_sun() {
        0 => "no daylight".to_owned(),
        A_DAY => "daylight day and night".to_owned(),
        minutes => format!("{} of daylight", short_length(minutes as u32)),
    }
}

struct Sheet {
    area: Area,
    y: i32,
    has_air: bool,
}

impl Sheet {
    fn line(&mut self, canvas: &mut Canvas<'_, '_>, text: &str, ink: Ink) {
        let line = Area { y: self.y, height: 1, ..self.area };
        if self.y < self.area.bottom() {
            if self.has_air {
                canvas.centered(line, self.y, text, ink);
            } else {
                canvas.text(line.x, line.y, &canvas.fit(text, line.width), ink);
            }
        }
        self.y += 1;
    }

    fn gap(&mut self) {
        self.y += i32::from(self.has_air);
    }

    fn cells(&mut self, canvas: &mut Canvas<'_, '_>, name: (&str, Ink), cells: &[String], ink: Ink) {
        if self.y < self.area.bottom() {
            canvas.text(self.area.x, self.y, name.0, name.1);
            for (at, cell) in (1..).zip(cells) {
                let x = self.area.x + at * WIDTH_OF_A_COLUMN;
                if x + canvas.width_of(cell) <= self.area.right() {
                    canvas.text(x, self.y, cell, ink);
                }
            }
        }
        self.y += 1;
    }
}

pub fn paint_sheet(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, has_air: bool) {
    let Some(sky) = &screen.cockpit.sky else { return };
    let (palette, colors) = (canvas.palette, Colors::of(canvas.palette));
    let named = |color: Rgb| Ink::new(color);
    let (plain, quiet) = (Ink::new(palette.text), Ink::new(palette.muted));
    let mut sheet = Sheet { area, y: area.y, has_air };
    sheet.line(canvas, "Light of today", Ink::new(palette.bright).bold());
    sheet.gap();
    sheet.cells(canvas, ("", quiet), &["morning", "evening"].map(str::to_owned), quiet);
    let golden = halves(sky, Light::Golden);
    sheet.cells(canvas, ("golden hour", named(colors.gold).bold()), &golden, Ink::new(palette.bright).bold());
    sheet.cells(canvas, ("sun", plain), &sun_told(sky), plain);
    sheet.cells(canvas, ("blue hour", named(colors.blue)), &halves(sky, Light::Blue), plain);
    sheet.gap();
    sheet.line(canvas, &length_told(sky), plain);
    sheet.line(canvas, &sky.place_told(), quiet);
    sheet.gap();
    let chips =
        vec![chip("i", "another place", Hit::Key(Act::Edit)), chip("Esc", "back", Hit::Key(Act::Close))];
    let Some(row) = placed(canvas, chips, area.width).into_iter().next().filter(|_| sheet.y < area.bottom())
    else {
        return;
    };
    let aside = if has_air { (area.width - crate::chips::width_of(canvas, &row)) / 2 } else { 0 };
    for (x, chip) in row {
        chip.paint(canvas, area.x + aside + x, sheet.y, screen);
    }
}
