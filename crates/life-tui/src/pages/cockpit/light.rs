use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{chip, placed};
use crate::keys::Act;
use crate::screen::{Hit, Screen};
use crate::sky::Colors;
use life_core::light_of_day::{Subject, Told, Voice, Word};

pub const WIDTH: i32 = 37;
pub const ROWS: i32 = 8;
pub const ROWS_WITH_AIR: i32 = 11;
const WIDTH_OF_A_COLUMN: i32 = 13;
const WIDTH_OF_THE_PLACE_IN_A_RING: i32 = 42;
const KEY: &str = "z";
const INVITES: &str = " your place for sunrise and golden hour";

fn width_of(canvas: &Canvas<'_, '_>, words: &[Word]) -> i32 {
    words.iter().map(|word| canvas.width_of(&word.text)).sum()
}

fn ink_of(canvas: &Canvas<'_, '_>, voice: Voice) -> Ink {
    let palette = canvas.palette;
    match voice {
        Voice::Golden => Ink::new(Colors::of(palette).gold).bold(),
        Voice::Strong => Ink::new(palette.bright),
        Voice::Plain => Ink::new(palette.text),
        Voice::Quiet => Ink::new(palette.muted),
    }
}

fn with_and_without_the_key(words: Vec<Word>) -> [Vec<Word>; 2] {
    let key = Word::new(format!("   {KEY}"), Voice::Plain);
    [words.iter().cloned().chain([key]).collect(), words]
}

pub fn paint_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, center: Option<i32>) {
    let ways: Vec<Vec<Word>> = match &screen.cockpit.light {
        Some(light) => {
            let ways = light.line_from_long_to_short(screen.cockpit.moment);
            ways.into_iter().flat_map(with_and_without_the_key).collect()
        }
        None => vec![vec![Word::new(KEY, Voice::Strong), Word::new(INVITES, Voice::Quiet)]],
    };
    let Some(words) = ways.into_iter().find(|words: &Vec<Word>| width_of(canvas, words) <= line.width) else {
        return;
    };
    let width = width_of(canvas, &words);
    let start = center.map_or(line.x, |center| (center - width / 2).max(line.x));
    let mut x = start;
    for word in &words {
        x = canvas.text(x, line.y, &word.text, ink_of(canvas, word.voice));
    }
    canvas.press(Area::new(start, line.y, width, 1), Act::Fold);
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

    fn place(&mut self, canvas: &mut Canvas<'_, '_>, from_long_to_short: &[String], ink: Ink) {
        let narrow = self.area;
        if self.has_air {
            let wider = (WIDTH_OF_THE_PLACE_IN_A_RING - narrow.width).max(0);
            self.area = Area { x: narrow.x - wider / 2, width: narrow.width + wider, ..narrow };
        }
        let fits = |told: &&String| canvas.width_of(told) <= self.area.width;
        if let Some(told) = from_long_to_short.iter().find(fits).or(from_long_to_short.last()) {
            self.line(canvas, told, ink);
        }
        self.area = narrow;
    }

    fn gap(&mut self) {
        self.y += i32::from(self.has_air);
    }

    fn cells(&mut self, canvas: &mut Canvas<'_, '_>, name: (&str, Ink), cells: &[&str], ink: Ink) {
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
    let Some(light) = &screen.cockpit.light else { return };
    let summary = light.summary();
    let (palette, colors) = (canvas.palette, Colors::of(canvas.palette));
    let (plain, quiet) = (Ink::new(palette.text), Ink::new(palette.muted));
    let strong = Ink::new(palette.bright).bold();
    let mut sheet = Sheet { area, y: area.y, has_air };
    sheet.line(canvas, summary.title, strong);
    sheet.gap();
    sheet.cells(canvas, ("", quiet), &summary.halves, quiet);
    for row in &summary.rows {
        let (name, ink) = match row.subject {
            Subject::GoldenHour => (Ink::new(colors.gold).bold(), strong),
            Subject::Sun => (plain, plain),
            Subject::BlueHour => (Ink::new(colors.blue), plain),
        };
        match &row.told {
            Told::Whole(told) => sheet.cells(canvas, (row.name, name), &[told.as_str()], ink),
            Told::Halves { morning, evening } => {
                sheet.cells(canvas, (row.name, name), &[morning.as_str(), evening.as_str()], ink);
            }
        }
    }
    sheet.gap();
    sheet.line(canvas, &summary.length, plain);
    sheet.place(canvas, &summary.place_from_long_to_short, quiet);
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
