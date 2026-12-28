use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{Chip, chip, placed};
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
    pub finishes: Option<String>,
    pub others: usize,
    pub is_open: bool,
}

impl Reminding {
    pub fn of(alert: &Alert, others: usize, is_open: bool, now: &Zoned) -> Self {
        Self {
            title: alert.title(),
            when: alert.when(now),
            finishes: alert.what_finishes_it(),
            others,
            is_open,
        }
    }
}

fn answers(reminding: &Reminding) -> [(&'static str, Vec<Chip>); 2] {
    let answer = |key: &str, name: &str, answer: Answer| chip(key, name, Hit::Answer(answer));
    let mut now = Vec::new();
    if let Some(finishes) = &reminding.finishes {
        now.push(answer("Space", finishes, Answer::Done));
    }
    now.push(answer("Esc", "dismiss", Answer::Dismiss));
    if reminding.others > 0 {
        let all = format!("dismiss all {}", reminding.others + 1);
        now.push(answer("0", &all, Answer::DismissAll));
    }
    let snoozes = Snooze::ALL.iter().enumerate();
    let later =
        snoozes.map(|(at, snooze)| answer(&(at + 1).to_string(), &snooze.name(), Answer::Snooze(*snooze)));
    [("Now", now), ("Later", later.collect())]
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
    let rows_of_chips: i32 = rows.iter().map(|(_, chips)| chips.len() as i32).sum();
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
        for row in chips {
            for (across, chip) in row {
                chip.paint(canvas, x + LABEL_WIDTH + across, y, screen);
            }
            y += 1;
        }
        y += 1;
    }
}
