use crate::canvas::{Area, Canvas, Ink};
use crate::commands::Command;
use crate::pages::projects::mark_of as mark_of_file;
use crate::pages::tasks::mark_of;
use crate::screen::{Screen, counted};
use crate::theme::{Palette, Rgb};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use life_core::files::FileNow;
use life_core::filter::Filter;
use life_core::find::{DayTyped, Index, Searched, Thing, Typed, What, Worth};
use life_core::layout::{on_russian_layout, on_us_layout};
use life_core::matrix::Level;
use life_core::own_filter::{Conditions, TagsMatch};
use life_core::today::{Entry, EntryState, EntryType};
use opentui::prelude::{Component, Painter};
use std::cmp::Reverse;
use std::ops::Range;
use std::path::PathBuf;

const REVEALED: f32 = 1.0;
const MOST_ROWS: usize = 200;
const MOST_IN_THE_FIRST_PART: usize = 7;
const MOST_ALONE: usize = 11;
const MOST_BESIDE_A_DAY: usize = 4;
const MOST_RECENT: usize = 6;
const MOST_USEFUL: usize = 6;
const FEW: usize = 5;
const MOST_FILES: usize = 5;
const LEAST_LETTERS_OF_A_FILTER: usize = 3;
const LEAST_ASIDE: i32 = 8;
const LEAST_TITLE: i32 = 24;

pub type Marks = Vec<Range<usize>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Open,
    Finish,
    Reopen,
    Today,
    Tomorrow,
    AnotherDay,
    Fields,
    Pin,
    Drop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Thing(What),
    Command(Command),
    Deed(Deed),
    File(PathBuf),
    More,
    Write(String),
    SaveAsFilter(Box<Conditions>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub mark: (&'static str, Rgb),
    pub title: String,
    pub marks: Marks,
    pub aside: String,
    pub aside_marks: Marks,
    pub told: String,
    pub key: &'static str,
    pub is_quiet: bool,
    pub target: Target,
}

impl Line {
    fn new(title: impl Into<String>, target: Target, palette: Palette) -> Self {
        Self {
            mark: ("·", palette.muted),
            title: title.into(),
            marks: Marks::new(),
            aside: String::new(),
            aside_marks: Marks::new(),
            told: String::new(),
            key: "",
            is_quiet: false,
            target,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Heading(String),
    Line(Box<Line>),
}

impl Row {
    fn line(line: Line) -> Self {
        Self::Line(Box::new(line))
    }

    pub fn as_line(&self) -> Option<&Line> {
        match self {
            Self::Heading(_) => None,
            Self::Line(line) => Some(line),
        }
    }
}

pub struct Finding<'a> {
    pub index: &'a Index,
    pub commands: &'a [Command],
    pub recent: &'a [String],
    pub screen: &'a Screen,
    pub shows_all: bool,
}

struct Part {
    heading: &'static str,
    rows: Vec<Row>,
    count: usize,
    best: Option<Worth>,
}

impl Part {
    fn cut(mut self, most: usize, palette: Palette) -> Vec<Row> {
        let hidden = self.count.saturating_sub(most);
        if hidden > 1 {
            self.rows.truncate(most);
            let more = Line::new(format!("{hidden} more"), Target::More, palette);
            self.rows.push(Row::line(Line { mark: ("▾", palette.muted), ..more }));
        }
        self.whole()
    }

    fn whole(self) -> Vec<Row> {
        if self.rows.is_empty() {
            return Vec::new();
        }
        std::iter::once(Row::Heading(self.heading.to_owned())).chain(self.rows).collect()
    }

    fn is_named_exactly(&self) -> bool {
        self.best.is_some_and(|best| best.is_the_whole_title())
    }
}

impl Finding<'_> {
    fn today(&self) -> Date {
        self.screen.data.today.day
    }

    fn mark_of(&self, thing: &Thing) -> (&'static str, Rgb) {
        let palette = self.screen.palette;
        match &thing.what {
            What::Entry(_) if thing.sort == "task" && !thing.is_open() => ("■", palette.good),
            What::Entry(_) if thing.sort == "task" => ("□", palette.muted),
            What::Entry(_) if thing.sort == "event" => ("○", palette.cool),
            What::Entry(_) => ("–", palette.muted),
            What::Tasks(filter) => mark_of(filter, palette, self.screen),
            What::Folder(_) => ("▾", palette.muted),
            What::Section { list, .. } => {
                (mark_of(&Filter::List(list.clone()), palette, self.screen).0, palette.muted)
            }
            What::Calendar(_) | What::Journal(_) => ("◇", palette.accent),
            _ => ("·", palette.muted),
        }
    }

    fn line_of(&self, thing: &Thing, typed: &Typed) -> Row {
        let found = thing.line_found(typed);
        let (aside, aside_marks) = found.unwrap_or_else(|| (thing.place.clone(), Marks::new()));
        Row::line(Line {
            mark: self.mark_of(thing),
            marks: thing.marks(typed),
            aside,
            aside_marks,
            told: thing.told(self.today()),
            is_quiet: !thing.is_open(),
            ..Line::new(&thing.title, Target::Thing(thing.what.clone()), self.screen.palette)
        })
    }

    fn line_of_command(&self, command: &Command, typed: &Typed) -> Row {
        let palette = self.screen.palette;
        Row::line(Line {
            mark: ("›", palette.accent),
            marks: typed.marks_in(&command.text, &command.searched),
            aside: command.about.clone(),
            key: command.key,
            ..Line::new(&command.text, Target::Command(command.clone()), palette)
        })
    }

    fn things(&self, typed: &Typed) -> Part {
        let found = self.index.matches(typed, self.recent, MOST_ROWS);
        let rows = found.best.iter().map(|(_, thing)| self.line_of(thing, typed)).collect();
        let best = found.best.first().map(|(worth, _)| *worth);
        Part { heading: "Found", rows, count: found.count, best }
    }

    fn tasks_that_fit(&self, asks: &Conditions, tasks: &[&Entry]) -> Part {
        let typed = Typed::of(asks.words.as_deref().unwrap_or_default());
        let shown: Vec<&str> = tasks.iter().take(MOST_ROWS).map(|entry| entry.reference.as_str()).collect();
        let rows = self.index.entries(&shown).into_iter().map(|thing| self.line_of(thing, &typed)).collect();
        Part { heading: "Found", rows, count: tasks.len(), best: None }
    }

    fn doings(&self, typed: &Typed) -> Part {
        let place = |command: &Command| {
            let name = command.name();
            self.recent.iter().position(|recent| *recent == name).unwrap_or(usize::MAX)
        };
        let worth = |command: &'_ Command| typed.worth(&command.searched);
        let mut found: Vec<_> = self
            .commands
            .iter()
            .enumerate()
            .filter_map(|(at, command)| {
                let worth = worth(command)?;
                Some(((worth.class(), place(command), worth.unlike_a_start, at), worth, command))
            })
            .collect();
        found.sort_by_key(|(key, _, _)| *key);
        let rows = found.iter().map(|(_, _, command)| self.line_of_command(command, typed)).collect();
        let best = found.iter().map(|(_, worth, _)| *worth).min();
        Part { heading: "Commands", rows, count: found.len(), best }
    }

    fn line_of_file(&self, file: &FileNow, searched: &Searched, typed: &Typed) -> Row {
        let palette = self.screen.palette;
        let changed = file.changed.to_zoned(TimeZone::system()).date();
        let folder = file.path.parent().map(|folder| self.screen.projects.text_of(folder));
        let name = file.name();
        Row::line(Line {
            mark: mark_of_file(file.file_type, palette),
            marks: typed.marks_in(&name, searched),
            aside: folder.unwrap_or_default(),
            told: life_core::find::day_told(changed, self.today()),
            ..Line::new(&name, Target::File(file.path.clone()), palette)
        })
    }

    fn files(&self, typed: &Typed) -> Part {
        let mut found: Vec<(Worth, &FileNow, Searched)> = self
            .screen
            .projects
            .everything()
            .newest()
            .filter_map(|file| {
                let searched = Searched::new(&file.name(), "", "");
                typed.worth(&searched).map(|worth| (worth, file, searched))
            })
            .collect();
        found.sort_by_key(|(worth, file, _)| (worth.class(), Reverse(file.changed)));
        let best = found.first().map(|(worth, ..)| *worth);
        let count = found.len();
        let shown = found.iter().take(MOST_ROWS);
        let rows = shown.map(|(_, file, searched)| self.line_of_file(file, searched, typed)).collect();
        Part { heading: "Files", rows, count, best }
    }

    fn days(&self, typed: &DayTyped) -> Part {
        let lines = typed.things().map(|thing| {
            let place =
                if matches!(thing.what, What::Calendar(_)) { "in the Calendar" } else { "in the Journal" };
            Row::line(Line {
                mark: self.mark_of(&thing),
                aside: place.to_owned(),
                told: life_core::find::day_told(typed.day, self.today()),
                ..Line::new(thing.title, Target::Thing(thing.what), self.screen.palette)
            })
        });
        Part { heading: "Day", rows: lines.into(), count: 2, best: None }
    }

    fn closest(&self, typed: &Typed) -> [Part; 2] {
        let words = life_core::find::vocabulary(self.commands.iter().map(|command| &command.searched));
        let nothing = Typed::default();
        let things = typed.corrected(self.index.vocabulary());
        let doings = typed.corrected(&words);
        [self.things(things.as_ref().unwrap_or(&nothing)), self.doings(doings.as_ref().unwrap_or(&nothing))]
    }

    pub fn rows(&self, text: &str) -> Vec<Row> {
        let typed = Typed::of(text);
        if typed.is_empty() {
            return self.at_first();
        }
        let palette = self.screen.palette;
        let day = DayTyped::read(text, self.today());
        let as_filter = searched_as_filter(text, self.screen);
        let [mut things, mut doings] = [self.things(&typed), self.doings(&typed)];
        let files = self.files(&typed);
        if things.count + doings.count + files.count == 0 && day.is_none() {
            match &as_filter {
                Some((asks, tasks)) => things = self.tasks_that_fit(asks, tasks),
                None => [things, doings] = self.closest(&typed),
            }
        }
        let found = things.count + doings.count + files.count;
        let is_named = things.is_named_exactly() || doings.is_named_exactly();
        let doings_first = match (things.best, doings.best) {
            (Some(thing), Some(doing)) => doing < thing,
            (None, _) => true,
            (_, None) => false,
        };
        let [first, second] = if doings_first { [doings, things] } else { [things, doings] };
        let most = match (&day, self.shows_all) {
            (_, true) => usize::MAX,
            (Some(day), _) if !day.is_clear || is_named => MOST_BESIDE_A_DAY,
            _ if second.count == 0 && as_filter.is_none() => usize::MAX,
            _ if second.count == 0 => MOST_ALONE,
            _ => MOST_IN_THE_FIRST_PART,
        };
        let most_files = if self.shows_all { usize::MAX } else { MOST_FILES };
        let files = files.cut(most_files, palette);
        let is_day_first = day.as_ref().is_some_and(|day| day.is_clear && !is_named) || first.count == 0;
        let days = day.map(|day| self.days(&day).whole()).unwrap_or_default();
        let first = first.cut(most, palette);
        let mut rows: Vec<Row> = if is_day_first {
            days.into_iter().chain(first).chain(second.whole()).collect()
        } else {
            first.into_iter().chain(days).chain(second.whole()).collect()
        };
        rows.extend(files);
        if found < FEW || as_filter.is_some() {
            rows.push(Row::Heading(if rows.is_empty() { "Nothing found" } else { "Or" }.to_owned()));
        }
        if let Some((asks, tasks)) = as_filter {
            let line =
                Line::new("Save this search as a filter", Target::SaveAsFilter(Box::new(asks)), palette);
            let told = counted(tasks.len(), "open task");
            rows.push(Row::line(Line { mark: ("○", palette.accent), told, ..line }));
        }
        if found < FEW {
            let text = text.trim();
            let new = Line::new(format!("Write down \"{text}\""), Target::Write(text.to_owned()), palette);
            rows.push(Row::line(Line { mark: ("+", palette.muted), key: "a", ..new }));
        }
        rows
    }

    fn is_open_now(&self, what: &What) -> bool {
        match what {
            What::Entry(reference) => {
                let has_details = self.screen.is_on_tasks() || self.screen.is_on_calendar();
                has_details && self.screen.shown_task() == Some(reference)
            }
            What::Tasks(filter) => self.screen.is_on_tasks() && self.screen.tasks.which == *filter,
            _ => false,
        }
    }

    fn at_first(&self) -> Vec<Row> {
        let nothing = Typed::default();
        let recent = self.recent.iter().filter_map(|name| self.index.thing(name));
        let recent = recent.filter(|thing| !self.is_open_now(&thing.what)).take(MOST_RECENT);
        let recent: Vec<Row> = recent.map(|thing| self.line_of(thing, &nothing)).collect();
        let mut commands: Vec<&Command> = self.commands.iter().collect();
        commands.sort_by_key(|command| command.place_among_useful());
        let rows = commands.iter().map(|command| self.line_of_command(command, &nothing)).collect();
        let most = if self.shows_all { usize::MAX } else { MOST_USEFUL };
        let commands = Part { heading: "Commands", rows, count: commands.len(), best: None };
        let recent = Part { heading: "Opened lately", count: recent.len(), rows: recent, best: None };
        recent.whole().into_iter().chain(commands.cut(most, self.screen.palette)).collect()
    }
}

fn is_a_priority(word: &str) -> Option<Level> {
    match word {
        "!high" => Some(Level::High),
        "!medium" => Some(Level::Medium),
        "!low" => Some(Level::Low),
        _ => None,
    }
}

fn conditions_of(text: &str, screen: &Screen) -> Conditions {
    let tasks = &screen.data.tasks;
    let mut asks = Conditions::default();
    let mut words = Vec::new();
    for word in text.split_whitespace() {
        match Filter::read(word, tasks).filter(|_| word.starts_with(['#', '~'])) {
            Some(Filter::Tag(tag)) => asks.tags.push(tag),
            Some(Filter::List(list)) => asks.lists.push(list),
            _ => match is_a_priority(&word.to_lowercase()) {
                Some(level) => asks.priorities.push(level),
                None => words.push(word),
            },
        }
    }
    if asks.tags.len() > 1 {
        asks.tags_match = TagsMatch::All;
    }
    Conditions { words: (!words.is_empty()).then(|| words.join(" ")), ..asks }
}

fn searched_as_filter<'a>(text: &str, screen: &'a Screen) -> Option<(Conditions, Vec<&'a Entry>)> {
    if text.trim().chars().count() < LEAST_LETTERS_OF_A_FILTER {
        return None;
    }
    let others = [on_us_layout(text), on_russian_layout(text)].into_iter().filter(|other| other != text);
    std::iter::once(text.to_owned()).chain(others).find_map(|text| {
        let text = text.as_str();
        let asks = conditions_of(text, screen);
        let tasks = asks.tasks(&screen.data.tasks, screen.data.today.day);
        (!tasks.is_empty()).then_some((asks, tasks))
    })
}

pub fn deeds(what: &What, screen: &Screen) -> Vec<(Deed, &'static str, &'static str)> {
    let open = (Deed::Open, "Open it", "Enter");
    let fields = (Deed::Fields, "Edit every field", "");
    let last = (Deed::Drop, "Pause, archive or remove it", "");
    if let What::Habit(reference) = what
        && let Some(habit) = screen.habit(reference)
    {
        let press = match &habit.daily {
            _ if !habit.is_active() => "Go on",
            Some(daily) if !daily.is_done_at_once() => "One more",
            _ if habit.done_today => "Not done",
            _ => "Done",
        };
        return vec![open, (Deed::Finish, press, "Ctrl+D"), fields, last];
    }
    if let What::Countdown(reference) = what
        && let Some(countdown) = screen.countdown(reference)
    {
        let pin = if countdown.pinned { "No longer pinned" } else { "Pin in the Cockpit" };
        return vec![open, (Deed::Pin, pin, ""), fields, (Deed::Drop, "Archive or remove it", "")];
    }
    let What::Entry(reference) = what else {
        let has_fields = !matches!(
            what,
            What::Calendar(_) | What::Journal(_) | What::Folder(_) | What::Section { .. } | What::Tasks(_)
        );
        let has_fields = has_fields || matches!(what, What::Tasks(Filter::List(_) | Filter::Own(_)));
        return std::iter::once(open).chain(has_fields.then_some(fields)).collect();
    };
    let Some(entry) = screen.data.entries.iter().find(|entry| entry.reference == *reference) else {
        return vec![open];
    };
    let is_done = entry.state == EntryState::Done;
    let is_a_note = entry.entry_type == EntryType::Note;
    [
        (true, open),
        (!is_done && !is_a_note, (Deed::Finish, "Done", "Ctrl+D")),
        (is_done, (Deed::Reopen, "Reopen", "Ctrl+D")),
        (!is_a_note, (Deed::Today, "To today", "Ctrl+T")),
        (!is_a_note, (Deed::Tomorrow, "To tomorrow", "")),
        (!is_a_note, (Deed::AnotherDay, "To another day", "")),
        (true, fields),
        (true, (Deed::Drop, "Drop it", "")),
    ]
    .into_iter()
    .filter_map(|(fits, deed)| fits.then_some(deed))
    .collect()
}

pub fn rows_of_deeds(title: &str, what: &What, screen: &Screen, text: &str) -> Vec<Row> {
    let typed = Typed::of(text);
    let lines = deeds(what, screen).into_iter().filter_map(|(deed, told, key)| {
        let searched = life_core::find::Searched::new(told, "", "");
        let fits = typed.is_empty() || typed.worth(&searched).is_some();
        fits.then(|| {
            let line = Line::new(told, Target::Deed(deed), screen.palette);
            Row::line(Line {
                mark: ("›", screen.palette.accent),
                marks: typed.marks_in(told, &searched),
                key,
                ..line
            })
        })
    });
    std::iter::once(Row::Heading(title.to_owned())).chain(lines).collect()
}

pub struct FinderList {
    pub palette: Palette,
    rows: Vec<Row>,
    at: usize,
    first: std::cell::Cell<usize>,
}

impl FinderList {
    pub fn new(palette: Palette) -> Self {
        Self { palette, rows: Vec::new(), at: 0, first: std::cell::Cell::new(0) }
    }

    pub fn offer(&mut self, rows: Vec<Row>) {
        self.at = rows.iter().position(|row| row.as_line().is_some()).unwrap_or(0);
        self.rows = rows;
        self.first.set(0);
    }

    pub fn renew(&mut self, rows: Vec<Row>) {
        let chosen = self.chosen().map(|line| line.target.clone());
        let is_chosen = |row: &Row| row.as_line().is_some_and(|line| Some(&line.target) == chosen.as_ref());
        let (at, first) = (rows.iter().position(is_chosen).unwrap_or(self.at), self.first.get());
        self.offer(rows);
        self.stand_at(at);
        self.first.set(first);
    }

    pub fn stand_at(&mut self, at: usize) {
        let last = self.rows.len().saturating_sub(1);
        self.at = at.min(last);
        if self.chosen().is_none() {
            self.step(1);
        }
    }

    pub fn place(&self) -> usize {
        self.at
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn chosen(&self) -> Option<&Line> {
        self.rows.get(self.at)?.as_line()
    }

    pub fn step(&mut self, by: isize) {
        let count = self.rows.len() as isize;
        if !self.rows.iter().any(|row| row.as_line().is_some()) {
            return;
        }
        loop {
            self.at = (self.at as isize + by).rem_euclid(count) as usize;
            if self.chosen().is_some() {
                return;
            }
        }
    }

    pub fn leap(&mut self, by: isize) {
        let last = self.rows.len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
        if self.chosen().is_none() {
            self.step(if self.at == 0 { 1 } else { by.signum() });
        }
    }

    pub fn point_at(&mut self, row: usize) -> bool {
        let at = self.first.get() + row;
        let is_a_line = self.rows.get(at).is_some_and(|row| row.as_line().is_some());
        if is_a_line {
            self.at = at;
        }
        is_a_line
    }

    fn settle(&self, height: usize) -> usize {
        let above =
            usize::from(self.at > 0 && self.rows.get(self.at - 1).is_some_and(|row| row.as_line().is_none()));
        let first = self.first.get().min(self.rows.len().saturating_sub(height));
        let first = first.min(self.at - above).max((self.at + 1).saturating_sub(height));
        self.first.set(first);
        first
    }
}

fn marked(
    canvas: &mut Canvas<'_, '_>,
    (x, y, room): (i32, i32, i32),
    text: &str,
    marks: &Marks,
    (plain, found): (Ink, Ink),
) -> i32 {
    let text = canvas.fit(text, room);
    let letters: Vec<char> = text.chars().collect();
    let mut x = x;
    let mut from = 0;
    let part = |range: Range<usize>| letters[range].iter().collect::<String>();
    for mark in marks {
        let (start, end) = (mark.start.min(letters.len()), mark.end.min(letters.len()));
        if from < start {
            x = canvas.text(x, y, &part(from..start), plain);
        }
        if start < end {
            x = canvas.text(x, y, &part(start..end), found);
        }
        from = from.max(end);
    }
    if from < letters.len() {
        x = canvas.text(x, y, &part(from..letters.len()), plain);
    }
    x
}

fn paint_line(canvas: &mut Canvas<'_, '_>, area: Area, line: &Line, is_chosen: bool) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    if is_chosen {
        canvas.fill(area, palette.selection);
        canvas.text(area.x, area.y, "▎", Ink::new(palette.accent));
    }
    canvas.text(area.x + 2, area.y, line.mark.0, Ink::new(line.mark.1));
    let mut end = area.right() - 2;
    if !line.key.is_empty() {
        end = canvas.right(end, area.y, line.key, Ink::new(palette.text)) - 2;
    }
    if !line.told.is_empty() {
        end = canvas.right(end, area.y, &line.told, muted) - 2;
    }
    let x = area.x + 4;
    let room = end - x;
    let aside = canvas.width_of(&line.aside);
    let kept = if line.aside_marks.is_empty() {
        0
    } else {
        (aside + 2).min((room - LEAST_TITLE).max(0)).min(room / 2)
    };
    let plain = match (is_chosen, line.is_quiet) {
        (_, true) => muted,
        (true, _) => Ink::new(palette.bright),
        (false, _) => Ink::new(palette.text),
    };
    let found = Ink::new(palette.accent).bold();
    let x = marked(canvas, (x, area.y, room - kept), &line.title, &line.marks, (plain, found)) + 2;
    if end - x >= LEAST_ASIDE.min(aside) && aside > 0 {
        marked(canvas, (x, area.y, end - x), &line.aside, &line.aside_marks, (muted, found));
    }
}

impl Component for FinderList {
    fn paint(&self, painter: &mut Painter<'_>) {
        let palette = self.palette;
        let mut canvas = Canvas::new(painter, palette, REVEALED);
        let area = canvas.area();
        let height = area.height.max(1) as usize;
        let first = self.settle(height);
        for (y, (index, row)) in (0..).zip(self.rows.iter().enumerate().skip(first).take(height)) {
            let line = Area::new(0, y, area.width, 1);
            match row {
                Row::Heading(text) => {
                    canvas.text(2, y, &canvas.fit(text, area.width - 4), Ink::new(palette.muted).bold());
                }
                Row::Line(own) => paint_line(&mut canvas, line, own, index == self.at),
            }
        }
        let muted = Ink::new(palette.muted);
        if first > 0 {
            canvas.right(area.right(), 0, "↑", muted);
        }
        if first + height < self.rows.len() {
            canvas.right(area.right(), area.height - 1, "↓", muted);
        }
    }
}
