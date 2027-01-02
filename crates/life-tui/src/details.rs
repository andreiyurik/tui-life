use crate::focus::progress_lines;
use crate::screen::Screen;
use crate::tasks::Scroll;
use life_core::arrange::{Span, day_title};
use life_core::money::capitalized;
use life_core::remind::reminders_told;
use life_core::series::days_between;
use life_core::tasks::INBOX;
use life_core::text::length_text;
use life_core::today::{Entry, EntryState, EntryType, Priority};
use std::cell::Cell;

pub const CHANGE: &str = "change";
const MOST_LINES_OF_A_GOAL: usize = 2;
const LEAST_ROWS_TO_WRITE: i32 = 6;
const SCROLL_MARGIN: i32 = 1;
const CHIP_GAP: i32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detail {
    Title,
    Parent,
    When,
    Time,
    Length,
    Repeat,
    Remind,
    List,
    Priority,
    Tags,
    Goal,
    More,
    Subtask(String),
    NewSubtask,
    Notes,
}

impl Detail {
    pub fn field(&self) -> Option<&'static str> {
        Some(match self {
            Self::Title | Self::Subtask(_) => "text",
            Self::Time => "time",
            Self::Length => "minutes",
            Self::Repeat => "repeat",
            Self::Remind => "remind",
            Self::Notes => "details",
            _ => return None,
        })
    }

    pub fn chip(&self) -> &'static str {
        match self {
            Self::NewSubtask => "Subtask",
            Self::Time => "Time",
            Self::Length => "Length",
            Self::Repeat => "Repeat",
            Self::Remind => "Reminder",
            Self::Priority => "Priority",
            Self::Tags => "Tag",
            Self::Goal => "Goal",
            _ => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Quiet,
    Planned,
    Late,
    InList,
    Goal,
    Priority(Priority),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Gap,
    Title(Vec<String>),
    Field { label: &'static str, value: String, tone: Tone },
    Goal(Vec<String>),
    Chips(Vec<(Detail, i32, i32)>),
    Heading { title: &'static str, aside: String },
    Subtask(usize),
    NewSubtask,
    Notes(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetailRow {
    pub id: Option<Detail>,
    pub height: i32,
    pub look: Look,
}

impl DetailRow {
    fn of(id: Detail, height: i32, look: Look) -> Self {
        Self { id: Some(id), height, look }
    }

    fn still(look: Look) -> Self {
        Self { id: None, height: 1, look }
    }
}

pub type Measure<'a> = &'a dyn Fn(&str) -> i32;

#[derive(Clone, Copy, Debug, Default)]
pub struct Room<'a> {
    pub width: i32,
    pub height: i32,
    pub written: Option<&'a (Detail, i32)>,
}

impl Room<'_> {
    fn is_written(&self, detail: &Detail) -> bool {
        self.written.is_some_and(|(written, _)| written == detail)
    }
}

pub fn wrap(text: &str, width: i32, measure: Measure<'_>) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_inclusive(' ') {
            if !line.is_empty() && measure(&line) + measure(word.trim_end()) > width {
                lines.push(std::mem::take(&mut line));
            }
            let mut rest = word;
            while measure(&line) + measure(rest.trim_end()) > width {
                let fits = |end: &usize| measure(&line) + measure(&rest[..*end]) <= width;
                let ends = rest.char_indices().map(|(at, character)| at + character.len_utf8());
                let end = ends
                    .take_while(fits)
                    .last()
                    .unwrap_or_else(|| rest.chars().next().map_or(0, char::len_utf8));
                line.push_str(&rest[..end]);
                lines.push(std::mem::take(&mut line));
                rest = &rest[end..];
            }
            line.push_str(rest);
        }
        lines.push(line);
    }
    lines
}

pub fn when_of(entry: &Entry, screen: &Screen) -> (String, Tone) {
    let today = screen.data.today.day;
    let is_open = entry.state == EntryState::Open;
    match (entry.day, &entry.month) {
        (Some(first), _) if entry.last_day.is_some() => {
            let last = entry.final_day().unwrap_or(first);
            let told = format!("{} to {}", first.strftime("%a %-d %b"), last.strftime("%a %-d %b"));
            (told, if is_open && last < today { Tone::Late } else { Tone::Planned })
        }
        (Some(day), _) => match days_between(day, today) {
            late @ 2.. if is_open => {
                (day.strftime(&format!("%a %-d %b, {late} days late")).to_string(), Tone::Late)
            }
            1 if is_open => (day_title(day, today), Tone::Late),
            _ => (day_title(day, today), Tone::Planned),
        },
        (None, Some(month)) => {
            let first = format!("{month}-01").parse::<jiff::civil::Date>();
            let told = first.map_or_else(|_| month.clone(), |first| first.strftime("%B %Y").to_string());
            let is_late = is_open && Span::of(entry, today) == Span::Earlier;
            (told, if is_late { Tone::Late } else { Tone::Planned })
        }
        (None, None) => ("No date".to_owned(), Tone::Quiet),
    }
}

fn time_of(entry: &Entry) -> Option<String> {
    let start = entry.time.as_ref()?;
    Some(entry.ends_at().map_or_else(|| start.clone(), |end| format!("{start} to {end}")))
}

fn chips(missing: Vec<Detail>, width: i32, measure: Measure<'_>) -> Option<DetailRow> {
    let (mut x, mut y) = (0, 0);
    let mut placed = Vec::new();
    for chip in missing {
        let own = measure(chip.chip()) + 2;
        if x > 0 && x + own > width {
            (x, y) = (0, y + 1);
        }
        placed.push((chip, x, y));
        x += own + CHIP_GAP;
    }
    (!placed.is_empty()).then(|| DetailRow::of(Detail::More, y + 1, Look::Chips(placed)))
}

pub fn missing(screen: &Screen, entry: &Entry) -> Vec<Detail> {
    let is_subtask = entry.parent.is_some();
    let is_task = entry.entry_type == EntryType::Task;
    let has_goals = !screen.data.today.goals.is_empty();
    [
        (entry.subtasks.is_empty() && is_task && !is_subtask, Detail::NewSubtask),
        (entry.time.is_none(), Detail::Time),
        (entry.minutes.is_none(), Detail::Length),
        (entry.repeat.is_none() && !is_subtask && entry.series.is_none(), Detail::Repeat),
        (entry.remind.is_empty(), Detail::Remind),
        (entry.priority.is_none(), Detail::Priority),
        (entry.tags.is_empty(), Detail::Tags),
        (entry.goal.is_none() && has_goals, Detail::Goal),
    ]
    .into_iter()
    .filter_map(|(is_missing, detail)| is_missing.then_some(detail))
    .collect()
}

pub const LABEL: i32 = 10;

pub fn rows(screen: &Screen, entry: &Entry, room: Room<'_>, measure: Measure<'_>) -> Vec<DetailRow> {
    let field = |id: Detail, label: &'static str, value: String, tone: Tone| {
        DetailRow::of(id, 1, Look::Field { label, value, tone })
    };
    let typed = |id: Detail, label: &'static str, value: Option<String>, tone: Tone| {
        let value = value.or_else(|| room.is_written(&id).then(String::new));
        value.map(|value| field(id, label, value, tone))
    };
    let title = wrap(&entry.text, room.width - 3, measure);
    let mut rows = vec![DetailRow::of(Detail::Title, title.len() as i32, Look::Title(title))];
    rows.push(DetailRow::still(Look::Gap));
    if let Some(parent) = entry.parent.as_deref().and_then(|parent| screen.entry(parent)) {
        rows.push(field(Detail::Parent, "Part of", parent.text.clone(), Tone::Plain));
    }
    let (when, tone) = when_of(entry, screen);
    rows.push(field(Detail::When, "When", when, tone));
    let reminders = Some(&entry.remind).filter(|remind| !remind.is_empty());
    rows.extend(typed(Detail::Time, "Time", time_of(entry), Tone::Planned));
    rows.extend(typed(Detail::Length, "Length", entry.minutes.map(length_text), Tone::Plain));
    for (index, value) in progress_lines(screen.progress_on(entry), screen.rhythm()).into_iter().enumerate() {
        let label = if index == 0 { "Monk mode" } else { "" };
        rows.push(DetailRow::still(Look::Field { label, value, tone: Tone::Plain }));
    }
    rows.extend(typed(Detail::Repeat, "Repeats", entry.repeat.as_ref().map(|rule| rule.told()), Tone::Plain));
    rows.extend(typed(
        Detail::Remind,
        "Reminds",
        reminders.map(|remind| reminders_told(remind)),
        Tone::Plain,
    ));
    if entry.parent.is_none() {
        let place = screen.data.tasks.place_of(entry);
        let tone = if place.is_some() { Tone::InList } else { Tone::Quiet };
        rows.push(field(Detail::List, "List", place.unwrap_or_else(|| INBOX.to_owned()), tone));
    }
    rows.extend(entry.priority.map(|priority| {
        field(Detail::Priority, "Priority", capitalized(priority.name()), Tone::Priority(priority))
    }));
    if !entry.tags.is_empty() {
        let tags = entry.tags.iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" ");
        rows.push(field(Detail::Tags, "Tags", tags, Tone::Plain));
    }
    if let Some(goal) = entry.goal.as_deref().and_then(|goal| screen.data.today.goal_title(goal)) {
        let width = room.width - LABEL - measure(CHANGE) - 2;
        let mut lines = wrap(&format!("→ {goal}"), width, measure);
        if lines.len() > MOST_LINES_OF_A_GOAL {
            let rest = lines.split_off(MOST_LINES_OF_A_GOAL - 1).concat();
            lines.push(cut(&rest, width, measure));
        }
        rows.push(DetailRow::of(Detail::Goal, lines.len() as i32, Look::Goal(lines)));
    }
    rows.push(DetailRow::still(Look::Gap));
    rows.extend(chips(missing(screen, entry), room.width, measure));
    if !entry.subtasks.is_empty() || room.is_written(&Detail::NewSubtask) {
        let (done, total) = entry.subtasks_done_and_total();
        rows.push(DetailRow::still(Look::Gap));
        rows.push(DetailRow::still(Look::Heading { title: "Subtasks", aside: format!("{done}/{total}") }));
        rows.extend(entry.subtasks.iter().enumerate().map(|(index, subtask)| {
            DetailRow::of(Detail::Subtask(subtask.reference.clone()), 1, Look::Subtask(index))
        }));
        rows.push(DetailRow::of(Detail::NewSubtask, 1, Look::NewSubtask));
    }
    rows.push(DetailRow::still(Look::Gap));
    rows.push(DetailRow::still(Look::Heading { title: "Details", aside: String::new() }));
    let notes = wrap(entry.details.as_deref().unwrap_or_default(), room.width, measure);
    let height = match room.written {
        Some((Detail::Notes, written)) => {
            (written + 1).max(LEAST_ROWS_TO_WRITE).min((room.height - 1).max(1))
        }
        _ => notes.len().max(1) as i32,
    };
    rows.push(DetailRow::of(Detail::Notes, height, Look::Notes(notes)));
    rows
}

fn cut(text: &str, width: i32, measure: Measure<'_>) -> String {
    let mut kept = String::new();
    for character in text.chars() {
        if measure(&kept) + 2 > width {
            break;
        }
        kept.push(character);
    }
    format!("{}…", kept.trim_end())
}

pub fn stops(rows: &[DetailRow]) -> Vec<Detail> {
    rows.iter().filter_map(|row| row.id.clone()).collect()
}

pub fn stepped<'a>(stops: &'a [Detail], now: &Detail, by: isize) -> Option<&'a Detail> {
    let near = || match now {
        Detail::Subtask(_) => stops.iter().rposition(|stop| matches!(stop, Detail::Subtask(_))),
        _ => None,
    };
    let at = stops.iter().position(|stop| stop == now).or_else(near).unwrap_or(0);
    stops.get(at.saturating_add_signed(by).min(stops.len().saturating_sub(1)))
}

pub fn place_of(rows: &[DetailRow], wanted: &Detail) -> Option<(i32, i32)> {
    let mut top = 0;
    for row in rows {
        if row.id.as_ref() == Some(wanted) {
            return Some((top, top + row.height));
        }
        top += row.height;
    }
    None
}

pub fn settled(scroll: &Cell<Scroll>, height: i32, total: i32, selected: Option<(i32, i32)>) -> i32 {
    let mut now = scroll.get();
    if let Some((top, bottom)) = selected.filter(|_| !now.is_free) {
        let margin = SCROLL_MARGIN.min((height - (bottom - top)) / 2).max(0);
        now.offset = now.offset.max(bottom + margin - height).min((top - margin).max(0));
    }
    now.offset = now.offset.clamp(0, (total - height).max(0));
    scroll.set(now);
    now.offset
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure(text: &str) -> i32 {
        text.chars().count() as i32
    }

    #[test]
    fn text_is_wrapped_between_words_and_keeps_its_lines() {
        assert_eq!(wrap("one two three", 8, &measure), ["one two ", "three"]);
        assert_eq!(wrap("one\n\n  two", 8, &measure), ["one", "", "  two"]);
        assert_eq!(wrap("abcdefghij", 4, &measure), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a bcdefghij", 4, &measure), ["a ", "bcde", "fghi", "j"]);
        assert_eq!(wrap("", 4, &measure), Vec::<String>::new());
        assert_eq!(wrap("широко", 1, &measure).len(), 6);
        assert_eq!(wrap("ab", 0, &measure), ["a", "b"]);
    }

    #[test]
    fn a_column_scrolls_only_as_far_as_the_selected_line_needs() {
        let scroll = Cell::default();
        assert_eq!(settled(&scroll, 10, 30, Some((4, 5))), 0);
        assert_eq!(settled(&scroll, 10, 30, Some((12, 13))), 4);
        assert_eq!(settled(&scroll, 10, 30, Some((9, 10))), 4, "it stays while the line is visible");
        assert_eq!(settled(&scroll, 10, 30, Some((2, 3))), 1);
        assert_eq!(settled(&scroll, 10, 30, Some((29, 30))), 20);
        scroll.set(Scroll { offset: 7, is_free: true });
        assert_eq!(settled(&scroll, 10, 30, Some((0, 1))), 7, "the wheel looks around freely");
        assert_eq!(settled(&scroll, 10, 5, None), 0);
    }
}
