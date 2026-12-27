use crate::canvas::{Area, Canvas, Ink};
use crate::panel::wrapped;
use crate::screen::{Hit, Screen};
use jiff::Zoned;
use life_core::remind::{Alert, Snooze};

const WIDTH: i32 = 62;
const SIDE: i32 = 3;
const LABEL_WIDTH: i32 = 7;
const MOST_TITLE_LINES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Done,
    Snooze(Snooze),
    Dismiss,
    DismissAll,
}

impl Answer {
    pub fn to(key: char) -> Option<Self> {
        let snooze = |index: usize| Snooze::ALL.get(index).copied().map(Self::Snooze);
        match key {
            ' ' | 'x' => Some(Self::Done),
            '1'..='9' => snooze(key as usize - '1' as usize),
            '0' => Some(Self::DismissAll),
            'q' => Some(Self::Dismiss),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reminding {
    pub title: String,
    pub when: String,
    pub can_be_finished: bool,
    pub others: usize,
    pub is_open: bool,
}

impl Reminding {
    pub fn of(alert: &Alert, others: usize, is_open: bool, now: &Zoned) -> Self {
        Self {
            title: alert.entry.text.clone(),
            when: alert.when(now),
            can_be_finished: alert.can_be_finished(),
            others,
            is_open,
        }
    }
}

struct Chip {
    key: String,
    name: String,
    answer: Answer,
}

fn chip(key: &str, name: impl Into<String>, answer: Answer) -> Chip {
    Chip { key: key.to_owned(), name: name.into(), answer }
}

impl Chip {
    fn width(&self, canvas: &Canvas<'_, '_>) -> i32 {
        canvas.width_of(&self.key) + canvas.width_of(&self.name) + 3
    }

    fn paint(&self, canvas: &mut Canvas<'_, '_>, x: i32, y: i32, screen: &Screen) {
        let palette = canvas.palette;
        let area = Area::new(x, y, self.width(canvas), 1);
        canvas.fill(area, palette.raised.mix(palette.text, 0.2));
        let after = canvas.text(x + 1, y, &self.key, Ink::new(palette.accent).bold());
        canvas.text(after + 1, y, &self.name, Ink::new(palette.bright));
        screen.mark(area, Hit::Answer(self.answer));
    }
}

fn answers(reminding: &Reminding) -> [(&'static str, Vec<Chip>); 2] {
    let mut now = Vec::new();
    if reminding.can_be_finished {
        now.push(chip("Space", "done", Answer::Done));
    }
    now.push(chip("Esc", "dismiss", Answer::Dismiss));
    if reminding.others > 0 {
        now.push(chip("0", format!("dismiss all {}", reminding.others + 1), Answer::DismissAll));
    }
    let snoozes = Snooze::ALL.iter().enumerate();
    let later =
        snoozes.map(|(index, snooze)| chip(&(index + 1).to_string(), snooze.name(), Answer::Snooze(*snooze)));
    [("Now", now), ("Later", later.collect())]
}

fn placed(canvas: &Canvas<'_, '_>, chips: Vec<Chip>, width: i32) -> Vec<(i32, i32, Chip)> {
    let (mut x, mut y) = (0, 0);
    let mut placed = Vec::new();
    for chip in chips {
        let wide = chip.width(canvas);
        if x > 0 && x + wide > width {
            (x, y) = (0, y + 1);
        }
        placed.push((x, y, chip));
        x += wide + 1;
    }
    placed
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let Some(reminding) = screen.reminding.as_ref().filter(|reminding| reminding.is_open) else { return };
    screen.forget_hits();
    let palette = canvas.palette;
    let width = WIDTH.min(area.width);
    let room = width - 2 * SIDE;
    let mut title = wrapped(canvas, &reminding.title, room);
    title.truncate(MOST_TITLE_LINES);
    let rows = answers(reminding).map(|(label, chips)| (label, placed(canvas, chips, room - LABEL_WIDTH)));
    let rows_of_chips: i32 = rows.iter().map(|(_, chips)| chips.last().map_or(0, |(_, y, _)| y + 1)).sum();
    let height = (title.len() as i32 + rows_of_chips + 7).min(area.height);
    let window = Area::new((area.width - width) / 2, (area.height - height) / 2, width, height);
    canvas.fill(window, palette.raised.mix(palette.text, 0.08));
    let x = window.x + SIDE;
    let mut y = window.y + 1;
    canvas.text(x, y, "♪ Reminder", Ink::new(palette.accent).bold());
    if reminding.others > 0 {
        let more = format!("{} more", reminding.others);
        canvas.right(window.right() - SIDE, y, &more, Ink::new(palette.muted));
    }
    y += 2;
    for line in &title {
        canvas.text(x, y, line, Ink::new(palette.bright).bold());
        y += 1;
    }
    canvas.text(x, y, &canvas.fit(&reminding.when, room), Ink::new(palette.cool));
    y += 2;
    for (label, chips) in rows {
        canvas.text(x, y, label, Ink::new(palette.muted));
        let used = chips.last().map_or(0, |(_, row, _)| row + 1);
        for (across, row, chip) in chips {
            chip.paint(canvas, x + LABEL_WIDTH + across, y + row, screen);
        }
        y += used + 1;
    }
}
