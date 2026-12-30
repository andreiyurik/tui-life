mod typed;

use crate::big_goal::{self, BIG_GOAL, MILESTONE};
use crate::calendar::day_to_go;
use crate::capture::TAPE_MEASURES;
use crate::countdown::CountdownType;
use crate::event::Value;
use crate::filter::Filter;
use crate::habit::{DailyAmount, HabitState};
use crate::health::{BODY_FAT, WEIGHT};
use crate::link::{Link, Owner};
use crate::money::{amount_text, capitalized};
use crate::series::days_between;
use crate::snapshot::Snapshot;
use crate::store::{Record, Store};
use crate::text::value_text;
use crate::today::{Entry, EntryState, EntryType};
use crate::tracked::THINGS;
use jiff::ToSpan;
use jiff::civil::Date;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::ops::Range;
pub use typed::{Searched, Typed, Worth, folded, has_folded, vocabulary};

const DAYS_AWAY_WITHOUT_A_DATE: u32 = 30;
const LETTERS_BEFORE_A_MARK: usize = 18;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Entry(String),
    Tasks(Filter),
    Section { list: String, section: String },
    Folder(String),
    Goal(String),
    BigGoal(String),
    Milestone { reference: String, big_goal: String },
    Habit(String),
    Countdown(String),
    Measure(String),
    Item(String),
    Account(String),
    Bill(String),
    Budget(String),
    Transaction(String),
    Review(Date),
    Calendar(Date),
    Journal(Date),
}

impl What {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Entry(_) => "entry",
            Self::Tasks(Filter::List(_)) => "list",
            Self::Tasks(Filter::Tag(_)) => "tag",
            Self::Tasks(Filter::Own(_)) => "filter",
            Self::Tasks(_) => "tasks",
            Self::Section { .. } => "section",
            Self::Folder(_) => "folder",
            Self::Goal(_) => "goal",
            Self::BigGoal(_) => BIG_GOAL,
            Self::Milestone { .. } => MILESTONE,
            Self::Habit(_) => "habit",
            Self::Countdown(_) => "countdown",
            Self::Measure(_) => "measure",
            Self::Item(_) => "item",
            Self::Account(_) => "account",
            Self::Bill(_) => "bill",
            Self::Budget(_) => "budget",
            Self::Transaction(_) => "transaction",
            Self::Review(_) => "review",
            Self::Calendar(_) => "calendar",
            Self::Journal(_) => "journal",
        }
    }

    pub fn reference(&self) -> String {
        match self {
            Self::Entry(reference)
            | Self::Folder(reference)
            | Self::Goal(reference)
            | Self::BigGoal(reference)
            | Self::Milestone { reference, .. }
            | Self::Habit(reference)
            | Self::Countdown(reference)
            | Self::Measure(reference)
            | Self::Item(reference)
            | Self::Account(reference)
            | Self::Bill(reference)
            | Self::Budget(reference)
            | Self::Transaction(reference)
            | Self::Tasks(Filter::List(reference) | Filter::Own(reference)) => reference.clone(),
            Self::Tasks(filter) => filter.name(),
            Self::Section { list, section } => format!("{list}/{section}"),
            Self::Review(day) | Self::Calendar(day) | Self::Journal(day) => day.to_string(),
        }
    }

    pub fn name(&self) -> String {
        format!("{} {}", self.kind(), self.reference())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Open,
    Closed(&'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub what: What,
    pub sort: &'static str,
    pub title: String,
    pub place: String,
    pub body: String,
    pub state: State,
    pub day: Option<Date>,
    searched: Searched,
    days_away: u32,
}

impl Thing {
    fn new(what: What, sort: &'static str, title: impl Into<String>) -> Self {
        let title = title.into();
        Self {
            what,
            sort,
            title,
            place: String::new(),
            body: String::new(),
            state: State::Open,
            day: None,
            searched: Searched::default(),
            days_away: 0,
        }
    }

    fn placed(self, place: impl Into<String>) -> Self {
        Self { place: place.into(), ..self }
    }

    fn with_body<'a>(self, parts: impl IntoIterator<Item = Option<&'a str>>) -> Self {
        let body = parts.into_iter().flatten().filter(|part| !part.is_empty());
        Self { body: body.collect::<Vec<_>>().join("\n"), ..self }
    }

    fn closed_when(self, is_closed: bool, told: &'static str) -> Self {
        Self { state: if is_closed { State::Closed(told) } else { self.state }, ..self }
    }

    fn on(self, day: Option<Date>, today: Date) -> Self {
        let away = day.map_or(0, |day| u32::try_from(days_between(today, day).abs()).unwrap_or(u32::MAX));
        Self { day, days_away: away, ..self }
    }

    fn searched_with(self, also: &str) -> Self {
        let place = format!("{} {also}", self.place);
        let day = self.day.map(|day| day.strftime("%B %Y").to_string());
        let body = day.into_iter().fold(self.body.clone(), |body, day| format!("{body}\n{day}"));
        Self { searched: Searched::new(&self.title, place.trim(), &body), ..self }
    }

    pub fn is_open(&self) -> bool {
        self.state == State::Open
    }

    pub fn is_a_task(&self) -> bool {
        self.sort == "task"
    }

    pub fn told(&self, today: Date) -> String {
        let is_a_task = self.is_a_task();
        let state = match self.state {
            State::Closed(told) if !is_a_task => Some(told),
            _ => None,
        };
        let sort = (!is_a_task).then_some(self.sort);
        let day = self.day.map(|day| day_told(day, today));
        state.into_iter().chain(sort).map(str::to_owned).chain(day).collect::<Vec<_>>().join(", ")
    }

    pub fn about(&self, today: Date) -> String {
        let sort = (!self.is_a_task()).then_some(self.sort).map(str::to_owned);
        let state = match self.state {
            State::Open => None,
            State::Closed(told) => Some(told.to_owned()),
        };
        let place = Some(self.place.clone()).filter(|place| !place.is_empty());
        let day = self.day.map(|day| day_told(day, today));
        sort.into_iter().chain(state).chain(place).chain(day).collect::<Vec<_>>().join(", ")
    }

    pub fn marks(&self, typed: &Typed) -> Vec<Range<usize>> {
        typed.marks_in(&self.title, &self.searched)
    }

    pub fn line_found(&self, typed: &Typed) -> Option<(String, Vec<Range<usize>>)> {
        let marked =
            |line: &str| Some(typed.marks_in(line, &self.searched)).filter(|marks| !marks.is_empty());
        let in_title: usize = self.marks(typed).iter().map(Range::len).sum();
        let (line, marks) = self
            .body
            .lines()
            .filter_map(|line| Some((line, marked(line)?)))
            .max_by_key(|(_, marks)| marks.iter().map(Range::len).sum::<usize>())?;
        if marks.iter().map(Range::len).sum::<usize>() <= in_title {
            return None;
        }
        let hidden = marks[0].start.saturating_sub(LETTERS_BEFORE_A_MARK);
        let hidden = if hidden < 3 { 0 } else { hidden };
        let shown: String = line.chars().skip(hidden).collect();
        let before = if hidden > 0 { "…" } else { "" };
        let shift = |place: usize| place - hidden + before.chars().count();
        let marks = marks.into_iter().map(|mark| shift(mark.start)..shift(mark.end)).collect();
        Some((format!("{before}{shown}"), marks))
    }
}

pub fn day_told(day: Date, today: Date) -> String {
    match days_between(today, day) {
        0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        -1 => "yesterday".to_owned(),
        _ if day.year() == today.year() => day.strftime("%-d %b").to_string(),
        _ => day.strftime("%-d %b %Y").to_string(),
    }
}

fn text_of<'a>(record: &'a Record, field: &str) -> Option<&'a str> {
    record.fields.get(field).and_then(Value::as_str)
}

fn day_of(record: &Record, field: &str) -> Option<Date> {
    text_of(record, field)?.parse().ok()
}

#[derive(Default)]
pub struct Index {
    things: Vec<Thing>,
    vocabulary: OnceCell<Vec<String>>,
}

#[derive(Debug, PartialEq)]
pub struct Matches<'a> {
    pub count: usize,
    pub best: Vec<(Worth, &'a Thing)>,
}

fn entries(snapshot: &Snapshot) -> impl Iterator<Item = Thing> {
    let (tasks, today) = (&snapshot.tasks, snapshot.today.day);
    let titles: HashMap<&str, &str> =
        snapshot.entries.iter().map(|entry| (entry.reference.as_str(), entry.text.as_str())).collect();
    let is_told_by_its_series = {
        let titles = titles.clone();
        move |entry: &Entry| {
            let series = entry.series.as_deref().and_then(|series| titles.get(series));
            entry.state == EntryState::Done && series == Some(&entry.text.as_str())
        }
    };
    let is_there = move |entry: &&Entry| entry.state != EntryState::Dropped && !is_told_by_its_series(entry);
    snapshot.entries.iter().filter(is_there).map(move |entry| {
        let sort = match entry.entry_type {
            EntryType::Task => "task",
            EntryType::Event => "event",
            EntryType::Note => "note",
        };
        let parent = entry.parent.as_deref().and_then(|parent| titles.get(parent));
        let place = match (parent, entry.entry_type) {
            (Some(parent), _) => format!("in {parent}"),
            (None, EntryType::Task) => tasks.place_of(entry).unwrap_or_default(),
            (None, _) => entry.time.clone().unwrap_or_default(),
        };
        let mut thing = Thing::new(What::Entry(entry.reference.clone()), sort, &entry.text)
            .placed(place)
            .with_body([entry.details.as_deref()])
            .closed_when(entry.state == EntryState::Done, "done")
            .on(entry.day_nearest(today), today);
        if thing.day.is_none() {
            thing.days_away = DAYS_AWAY_WITHOUT_A_DATE;
        }
        let marks: String = entry.tags.iter().map(|tag| format!(" #{tag}")).collect();
        let list = parent.and_then(|_| tasks.place_of(entry)).unwrap_or_default();
        thing.searched_with(&format!("{list}{marks}"))
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reader {
    Person,
    Assistant,
}

fn places_of_tasks(snapshot: &Snapshot, reader: Reader) -> Vec<Thing> {
    let tasks = &snapshot.tasks;
    let filter = |filter: Filter, sort: &'static str| {
        let title = filter.title(tasks);
        Thing::new(What::Tasks(filter), sort, title)
    };
    let mut things: Vec<Thing> = Filter::SMART.map(|smart| filter(smart, "tasks")).into();
    let mut folders: Vec<&String> = Vec::new();
    for list in &tasks.lists {
        let folder = list.folder.as_ref().filter(|folder| !folder.is_empty() && list.is_active());
        let place = folder.map(|folder| format!("in {folder}")).unwrap_or_default();
        things.push(
            filter(Filter::List(list.reference.clone()), "list")
                .with_body([Some(
                    links_told(snapshot.links.on(Owner::List(&list.reference)), reader).as_str(),
                )])
                .placed(place)
                .closed_when(!list.is_active(), "archived"),
        );
        things.extend(list.sections.iter().filter(|_| list.is_active()).map(|section| {
            let what = What::Section { list: list.reference.clone(), section: section.clone() };
            Thing::new(what, "section", section).placed(&list.title)
        }));
        if let Some(folder) = folder.filter(|folder| !folders.contains(folder)) {
            folders.push(folder);
        }
    }
    things
        .extend(folders.into_iter().map(|folder| Thing::new(What::Folder(folder.clone()), "folder", folder)));
    things.extend(tasks.filters.iter().map(|own| {
        filter(Filter::Own(own.reference.clone()), "filter").with_body([Some(own.asks.told(tasks).as_str())])
    }));
    things.extend(tasks.tags.keys().map(|tag| filter(Filter::Tag(tag.clone()), "tag")));
    things
}

fn links_told(links: &[Link], reader: Reader) -> String {
    let told = links.iter().map(|link| match reader {
        Reader::Person => format!("{} {}", link.name.as_deref().unwrap_or_default(), link.url),
        Reader::Assistant => link.told(),
    });
    told.collect::<Vec<_>>().join("\n")
}

fn records_of(store: &Store, snapshot: &Snapshot, reader: Reader) -> Vec<Thing> {
    let today = snapshot.today.day;
    let mut things = Vec::new();
    for record in store.records("goal") {
        let state = text_of(record, "state").unwrap_or_default();
        things.push(
            Thing::new(What::Goal(record.reference.clone()), "goal", title_of(record))
                .with_body(["why", "plan"].map(|field| text_of(record, field)))
                .closed_when(state == "reached", "reached")
                .closed_when(state == "dropped", "dropped")
                .on(day_of(record, "due"), today),
        );
    }
    let let_go = snapshot.big_goals.let_go.iter();
    things.extend(let_go.map(|goal| {
        Thing::new(What::BigGoal(goal.reference.clone()), "big goal", &goal.title)
            .closed_when(true, "let go")
            .on(goal.since, today)
    }));
    for goal in &snapshot.big_goals.all {
        let words = [&goal.done_when, &goal.obstacle, &goal.why].map(Option::as_deref);
        let links = links_told(snapshot.links.on(Owner::BigGoal(&goal.reference)), reader);
        things.push(
            Thing::new(What::BigGoal(goal.reference.clone()), "big goal", &goal.title)
                .with_body(words.into_iter().chain([Some(links.as_str())]))
                .closed_when(goal.state == big_goal::State::Reached, "reached")
                .on(goal.by, today),
        );
        things.extend(goal.milestones.iter().map(|milestone| {
            let what =
                What::Milestone { reference: milestone.reference.clone(), big_goal: goal.reference.clone() };
            Thing::new(what, "milestone", &milestone.title)
                .placed(format!("in {}", goal.title))
                .closed_when(milestone.is_done, "done")
        }));
    }
    for habit in snapshot.today.habits.iter().chain(&snapshot.today.resting) {
        let daily = habit.daily.as_ref().map(DailyAmount::told).unwrap_or_default();
        things.push(
            Thing::new(What::Habit(habit.reference.clone()), "habit", &habit.title)
                .placed(daily)
                .with_body([habit.cue.as_deref()])
                .closed_when(habit.state == HabitState::Paused, "paused")
                .closed_when(habit.state == HabitState::Archived, "archived"),
        );
    }
    for countdown in snapshot.countdowns.active.iter().chain(&snapshot.countdowns.archived) {
        let day = countdown.next.unwrap_or(countdown.start());
        let sort = match countdown.countdown_type {
            CountdownType::Birthday => "birthday",
            CountdownType::Anniversary => "anniversary",
            CountdownType::Day | CountdownType::Since => "countdown",
        };
        let passed = countdown.counts_up().then(|| countdown.when());
        things.push(
            Thing::new(What::Countdown(countdown.reference.clone()), sort, &countdown.title)
                .placed(passed.unwrap_or_default())
                .closed_when(!countdown.is_active(), "archived")
                .on(Some(day), today),
        );
    }
    let health = &snapshot.health;
    let measures = health.weight.iter().chain(&health.body_fat).chain(&health.tape);
    things.extend(measures.map(|measure| {
        Thing::new(What::Measure(measure.name.clone()), "measurement", capitalized(&measure.name))
            .placed(value_text(measure.value, &measure.unit))
    }));
    let places = [WEIGHT, BODY_FAT].into_iter().chain(TAPE_MEASURES.iter().copied());
    things.extend(places.filter(|name| health.measure(name).is_none()).map(|name| {
        Thing::new(What::Measure(name.to_owned()), "measurement", capitalized(name))
            .placed("not measured yet")
    }));
    let others = THINGS.iter().map(|thing| (thing.name.to_owned(), thing.title.to_owned()));
    let others = others.chain(health.wellbeing.tracked.own().into_iter().map(|own| (own.name, own.title)));
    let is_new = |name: &str| ![WEIGHT, BODY_FAT].contains(&name) && !TAPE_MEASURES.contains(&name);
    things.extend(others.filter(|(name, _)| is_new(name) && health.is_shown(name)).map(|(name, title)| {
        let state = if health.has_values(&name) { "on the page Health" } else { "not measured yet" };
        Thing::new(What::Measure(name), "measurement", title).placed(state)
    }));
    things.extend(snapshot.library.items.iter().map(|item| {
        let by = item.by.as_ref().map(|by| format!("by {by}")).unwrap_or_default();
        Thing::new(What::Item(item.reference.clone()), item.item_type.name(), &item.title)
            .placed(by)
            .with_body([&item.why, &item.takeaway, &item.link].map(Option::as_deref))
            .closed_when(item.state == crate::library::ItemState::Done, "done")
    }));
    for record in store.records("account") {
        let sort = text_of(record, "type").filter(|sort| *sort == "debt").map_or("account", |_| "debt");
        things.push(
            Thing::new(What::Account(record.reference.clone()), sort, title_of(record))
                .with_body([text_of(record, "type"), text_of(record, "currency")])
                .closed_when(text_of(record, "state") == Some("closed"), "closed"),
        );
    }
    for record in store.records("bill") {
        let is_stopped = text_of(record, "state") == Some("stopped");
        things.push(
            Thing::new(What::Bill(record.reference.clone()), "bill", title_of(record))
                .placed(amount_of(record))
                .with_body([text_of(record, "category")])
                .closed_when(is_stopped, "stopped")
                .on(day_of(record, "next").filter(|_| !is_stopped), today),
        );
    }
    for record in store.records("budget") {
        let title = capitalized(&record.reference);
        things.push(
            Thing::new(What::Budget(record.reference.clone()), "budget", title).placed(amount_of(record)),
        );
    }
    for record in store.records("transaction") {
        let sort = match text_of(record, "type") {
            Some("income") => "income",
            Some("transfer") => "transfer",
            _ => "expense",
        };
        let amount = amount_of(record);
        things.push(
            Thing::new(What::Transaction(record.reference.clone()), sort, title_of(record))
                .with_body([Some(amount.as_str()), text_of(record, "category"), text_of(record, "account")])
                .placed(amount.clone())
                .on(day_of(record, "day"), today),
        );
    }
    for record in store.records("review") {
        let Some(week) = day_of(record, "week") else { continue };
        let title = week.strftime("Week of %-d %B %Y").to_string();
        let words = ["went_well", "change", "focus"].map(|field| text_of(record, field));
        let review = Thing::new(What::Review(week), "review", title).with_body(words);
        things.push(Thing { day: None, ..review.on(Some(week), today) });
    }
    things
}

fn title_of(record: &Record) -> String {
    let title = ["title", "text"].iter().find_map(|field| text_of(record, field));
    title.map_or_else(|| capitalized(&record.reference), str::to_owned)
}

fn amount_of(record: &Record) -> String {
    let amount = text_of(record, "amount").and_then(|amount| amount.parse().ok()).map(amount_text);
    format!("{} {}", amount.unwrap_or_default(), text_of(record, "currency").unwrap_or_default())
}

impl Index {
    pub fn of(store: &Store, snapshot: &Snapshot) -> Self {
        Self::read_by(Reader::Person, store, snapshot)
    }

    pub fn for_an_assistant(store: &Store, snapshot: &Snapshot) -> Self {
        Self::read_by(Reader::Assistant, store, snapshot)
    }

    fn read_by(reader: Reader, store: &Store, snapshot: &Snapshot) -> Self {
        let places = places_of_tasks(snapshot, reader).into_iter();
        let places = places.chain(records_of(store, snapshot, reader));
        let things = places.map(|thing| thing.searched_with("")).chain(entries(snapshot)).collect();
        Self { things, vocabulary: OnceCell::new() }
    }

    pub fn len(&self) -> usize {
        self.things.len()
    }

    pub fn is_empty(&self) -> bool {
        self.things.is_empty()
    }

    pub fn thing(&self, name: &str) -> Option<&Thing> {
        self.things.iter().find(|thing| name.starts_with(thing.what.kind()) && thing.what.name() == name)
    }

    pub fn entries(&self, references: &[&str]) -> Vec<&Thing> {
        let places: HashMap<&str, usize> =
            references.iter().enumerate().map(|(place, reference)| (*reference, place)).collect();
        let place = |thing: &Thing| match &thing.what {
            What::Entry(reference) => places.get(reference.as_str()).copied(),
            _ => None,
        };
        let mut found: Vec<(usize, &Thing)> =
            self.things.iter().filter_map(|thing| Some((place(thing)?, thing))).collect();
        found.sort_unstable_by_key(|(place, _)| *place);
        found.into_iter().map(|(_, thing)| thing).collect()
    }

    pub fn vocabulary(&self) -> &[String] {
        self.vocabulary.get_or_init(|| vocabulary(self.things.iter().map(|thing| &thing.searched)))
    }

    pub fn matches(&self, typed: &Typed, recent: &[String], most: usize) -> Matches<'_> {
        let recent: Vec<&Thing> = recent.iter().filter_map(|name| self.thing(name)).collect();
        let place = |thing: &Thing| recent.iter().position(|one| std::ptr::eq(*one, thing));
        let mut found: Vec<_> = self
            .things
            .iter()
            .enumerate()
            .filter_map(|(index, thing)| {
                let worth = typed.worth(&thing.searched)?;
                let recent = place(thing).unwrap_or(usize::MAX);
                let among_equals = (!thing.is_open(), recent, worth.unlike_a_start, thing.days_away);
                Some(((worth.class(), among_equals, index), worth))
            })
            .collect();
        let count = found.len();
        if count > most && most > 0 {
            found.select_nth_unstable_by_key(most - 1, |(key, _)| *key);
            found.truncate(most);
        }
        found.sort_unstable_by_key(|(key, _)| *key);
        let best = found.into_iter().take(most).map(|((_, _, index), worth)| (worth, &self.things[index]));
        Matches { count, best: best.collect() }
    }

    pub fn find(&self, text: &str, most: usize) -> (Typed, Matches<'_>) {
        let typed = Typed::of(text);
        let exact = self.matches(&typed, &[], most);
        if exact.count > 0 {
            return (typed, exact);
        }
        match typed.corrected(self.vocabulary()) {
            Some(corrected) => {
                let close = self.matches(&corrected, &[], most);
                (corrected, close)
            }
            None => (typed, exact),
        }
    }
}

pub struct DayTyped {
    pub day: Date,
    pub is_clear: bool,
}

impl DayTyped {
    pub fn read(text: &str, today: Date) -> Option<Self> {
        let text = text.trim();
        let read_on = |day: Date| day_to_go(text, day, day);
        let next = read_on(today)?;
        let a_year_earlier = today.checked_sub(1.year()).ok().and_then(read_on);
        let far = |day: Date| days_between(today, day).abs();
        let day = a_year_earlier.filter(|earlier| far(*earlier) < far(next)).unwrap_or(next);
        let has = |wanted: fn(&char) -> bool| text.chars().any(|letter| wanted(&letter));
        let is_a_date = has(char::is_ascii_digit) && (has(|letter| letter.is_alphabetic()) || text.len() > 5);
        let is_a_whole_word = |word: &str| word.eq_ignore_ascii_case(text);
        let is_named = ["today", "tomorrow", "yesterday"].iter().any(|word| is_a_whole_word(word));
        Some(Self { day, is_clear: is_a_date || is_named || text.contains(' ') })
    }

    pub fn things(&self) -> [Thing; 2] {
        let title = self.day.strftime("%A, %-d %B %Y").to_string();
        [
            Thing::new(What::Calendar(self.day), "calendar", &title),
            Thing::new(What::Journal(self.day), "journal", &title),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Change, Fields, demo, fields};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn index_of(changes: Vec<Change>) -> Index {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, changes).unwrap();
        Index::of(&store, &Snapshot::of(&store, TODAY, TODAY))
    }

    fn entry(reference: &str, text: &str, more: Fields) -> Change {
        let mut fields = fields! { "type": "task", "text": text, "state": "open" };
        fields.extend(more);
        Change::set("entry", reference, fields)
    }

    fn found(index: &Index, typed: &str) -> Vec<String> {
        index.find(typed, 20).1.best.into_iter().map(|(_, thing)| thing.what.name()).collect()
    }

    #[test]
    fn open_tasks_come_before_done_ones_and_near_dates_before_far_ones() {
        let index = index_of(vec![
            entry("done", "Call Anna", fields! { "state": "done", "day": TODAY }),
            entry("far", "Call Anna", fields! { "day": "2027-05-01" }),
            entry("someday", "Call Anna", fields! {}),
            entry("near", "Call Anna", fields! { "day": "2026-12-29" }),
            entry("dropped", "Call Anna", fields! { "state": "dropped" }),
            entry("inside", "Recall Annabel", fields! { "day": TODAY }),
        ]);
        let expected = ["entry near", "entry someday", "entry far", "entry done", "entry inside"];
        assert_eq!(found(&index, "call anna"), expected);
        let recent = ["entry far".to_owned()];
        let best = index.matches(&Typed::of("call anna"), &recent, 1);
        assert_eq!((best.count, best.best[0].1.what.name().as_str()), (5, "entry far"));
    }

    #[test]
    fn every_kind_of_thing_is_found_with_its_ref() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        demo::fill(&mut store, TODAY).unwrap();
        let snapshot = Snapshot::of(&store, TODAY, TODAY);
        let index = Index::of(&store, &snapshot);
        let kinds = [
            "entry",
            "list",
            "tag",
            "tasks",
            "section",
            "folder",
            "goal",
            "habit",
            "measure",
            "item",
            "account",
            "bill",
            "budget",
            "transaction",
            "review",
        ];
        for kind in kinds {
            let thing = index.things.iter().find(|thing| thing.what.kind() == kind);
            let thing = thing.unwrap_or_else(|| panic!("nothing of the kind {kind}"));
            let all = index.matches(&Typed::of(&thing.title), &[], index.len());
            let names: Vec<String> = all.best.iter().map(|(_, thing)| thing.what.name()).collect();
            assert!(names.contains(&thing.what.name()), "{}: {names:?}", thing.title);
            assert_eq!(index.thing(&thing.what.name()), Some(thing));
            assert!(!thing.about(TODAY).is_empty() || thing.is_a_task(), "{thing:?}");
        }
    }

    #[test]
    fn a_repeating_task_is_found_once_and_a_subtask_names_its_task() {
        let index = index_of(vec![
            Change::set("list", "home", fields! { "title": "Home", "state": "active", "folder": "House" }),
            entry("water", "Water the plants", fields! { "day": "2026-12-28", "repeat": "every day" }),
            entry("water/2026-12-26", "Water the plants", fields! { "state": "done", "day": "2026-12-26" }),
            entry(
                "trip",
                "Trip to Lisbon",
                fields! { "list": "home", "details": "Bring\nthe blue passport" },
            ),
            entry("tickets", "Buy tickets", fields! { "parent": "trip" }),
        ]);
        assert_eq!(found(&index, "water"), ["entry water"]);
        let about = |typed: &str| index.find(typed, 1).1.best[0].1.about(TODAY);
        assert_eq!(about("tickets"), "in Trip to Lisbon");
        assert_eq!(about("lisbon"), "Home");
        assert_eq!(about("home"), "list, in House");
        assert_eq!(found(&index, "house"), ["folder House"]);
        let (typed, matches) = index.find("passport", 1);
        let (line, marks) = matches.best[0].1.line_found(&typed).unwrap();
        assert_eq!((line.as_str(), marks), ("the blue passport", vec![Range { start: 9, end: 17 }]));
        assert_eq!(index.find("lisbon", 1).1.best[0].1.line_found(&Typed::of("lisbon")), None);
    }

    #[test]
    fn a_month_and_a_year_narrow_what_is_found_and_every_word_must_fit() {
        let index = index_of(vec![
            entry("old", "Cinema", fields! { "day": "2025-12-13", "state": "done" }),
            entry("new", "Cinema", fields! { "day": "2026-12-13", "state": "done" }),
            entry("other", "Bakery", fields! { "day": "2025-12-13", "state": "done" }),
        ]);
        assert_eq!(found(&index, "cinema december 2025"), ["entry old"]);
        assert_eq!(found(&index, "cinema dec 2026"), ["entry new"]);
        assert_eq!(found(&index, "december bakery"), ["entry other"]);
        assert!(found(&index, "cinema march 2025").is_empty());
    }

    #[test]
    fn a_day_in_words_is_read_and_a_clear_one_is_known_as_such() {
        let day = |text: &str| DayTyped::read(text, TODAY).map(|typed| (typed.day, typed.is_clear));
        assert_eq!(day("12 jan"), Some((date(2027, 1, 12), true)));
        assert_eq!(day("tomorrow"), Some((date(2026, 12, 28), true)));
        assert_eq!(day("next friday"), Some((date(2027, 1, 1), true)));
        assert_eq!(day("mar"), Some((date(2027, 3, 1), false)));
        assert_eq!(day("15"), Some((date(2026, 12, 15), false)));
        assert_eq!(day("call"), None);
        for (text, nearest) in [
            ("24 dec", date(2026, 12, 24)),
            ("24 dec 2027", date(2027, 12, 24)),
            ("12-20", date(2026, 12, 20)),
            ("yesterday", date(2026, 12, 26)),
        ] {
            assert_eq!(day(text).unwrap().0, nearest, "{text}");
        }
        let [calendar, journal] = DayTyped::read("12 jan", TODAY).unwrap().things();
        assert_eq!(
            (calendar.title.as_str(), calendar.about(TODAY)),
            ("Tuesday, 12 January 2027", "calendar".into())
        );
        assert_eq!(journal.what, What::Journal(date(2027, 1, 12)));
    }
}
