use super::hour::{self, HourInWords, is_before_a_time};
use super::{Capture, CaptureKind, Context, Known, KnownGoal, Line, Part};
use crate::day_words::{self, DayInWords};
use crate::event::{Change, Fields};
use crate::fields;
use crate::money::capitalized;
use crate::remind::{MORNING, Reminder, reminders_told};
use crate::repeat::{Phrase, Repeat};
use crate::schema::{MOST_MINUTES, is_clock_time, minutes_from_text, slug};
use crate::tasks::{INBOX, List, new_list};
use crate::text::length_text;
use crate::today::Priority;
use jiff::ToSpan;
use jiff::civil::{Date, Time};
use std::borrow::Cow;

const EVENT: &str = "event";
const MOST_TEXTS_TOLD: usize = 3;
const ONE_DAY_EACH_TIME: &str = "one day each time";
const NEVER_AFTER_A_LEADING_REPEAT: &[&str] = &["of", "is"];

struct Place {
    list: Option<(String, String)>,
    section: Option<String>,
    change: Option<Change>,
    is_new: bool,
}

impl Place {
    fn read(word: &str, known: &Known) -> Option<Self> {
        let typed = word.strip_prefix('~').filter(|typed| typed.starts_with(char::is_alphabetic))?;
        let (name, section) = typed.split_once('/').map_or((typed, None), |(name, rest)| (name, Some(rest)));
        let section = section.filter(|section| !slug(section).is_empty());
        let named = || known.lists.iter().filter(|list| list.is_named(name));
        let list = named().find(|list| list.is_active()).or_else(|| named().next());
        if let Some(list) = list {
            return Some(Self::in_known(list, section));
        }
        if name.eq_ignore_ascii_case(INBOX) {
            return Some(Self { list: None, section: None, change: None, is_new: false });
        }
        let (title, section) = (readable(name), section.map(readable));
        let sections: Vec<String> = section.iter().cloned().collect();
        let change = new_list(&title, &sections);
        Some(Self { list: Some((slug(name), title)), section, change: Some(change), is_new: true })
    }

    fn in_known(list: &List, section: Option<&str>) -> Self {
        let known = section.and_then(|typed| list.section(typed)).map(str::to_owned);
        let mut fields = Fields::new();
        let section = known.or_else(|| {
            let section = readable(section?);
            let sections = list.sections.iter().chain([&section]).collect::<Vec<_>>();
            fields.extend(fields! { "sections": sections });
            Some(section)
        });
        if !list.is_active() {
            fields.extend(fields! { "state": "active" });
        }
        let change = (!fields.is_empty()).then(|| Change::set("list", &list.reference, fields));
        Self { list: Some((list.reference.clone(), list.title.clone())), section, change, is_new: false }
    }

    fn of_target(context: Context<'_>) -> Option<Self> {
        let target = context.target?;
        let list = context.known.lists.iter().find(|list| Some(&list.reference) == target.list.as_ref())?;
        let list = Some((list.reference.clone(), list.title.clone()));
        Some(Self { list, section: target.section.clone(), change: None, is_new: false })
    }

    fn told(&self) -> Option<String> {
        let (_, title) = self.list.as_ref()?;
        let new = if self.is_new { "the new list " } else { "" };
        Some(match &self.section {
            Some(section) => format!("in {new}{title} / {section}"),
            None => format!("in {new}{title}"),
        })
    }
}

fn readable(typed: &str) -> String {
    let words = typed.replace(['-', '_'], " ");
    capitalized(&words.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[derive(Default)]
struct Parts<'a> {
    words: Vec<&'a str>,
    place: Option<Place>,
    tags: Vec<String>,
    goal: Option<&'a KnownGoal>,
    priority: Option<Priority>,
    time: Option<String>,
    minutes: Option<u32>,
    repeat: Option<Phrase>,
    remind: Vec<Reminder>,
    day: Option<Date>,
    is_event: bool,
    is_top: bool,
}

struct DayTyped {
    day: Date,
    time: Option<(String, Option<u32>)>,
    used: usize,
}

#[derive(Clone, Copy)]
struct Setting<'a> {
    known: &'a Known,
    today: Date,
    has_day: bool,
    is_beside_a_day: bool,
    is_subtask: bool,
    is_led_by_time: bool,
    follows_a_phrase: bool,
    keeps_its_place: bool,
}

impl<'a> Parts<'a> {
    fn read(line: &Line<'a>, context: Context<'a>) -> Self {
        let is_subtask = context.parent.is_some();
        let mut words = line.words.clone();
        let mut parts = Self::default();
        if let Some(first) = words.first().copied()
            && let Some(rest) = first.strip_prefix('!').filter(|_| priority(first).is_none())
        {
            parts.is_top = true;
            if rest.is_empty() {
                words.remove(0);
            } else {
                words[0] = rest;
            }
        }
        let is_mark = |word: &&&str| word.starts_with(['~', '#', '!']);
        let is_led_by_time =
            words.iter().find(|word| !is_mark(word)).is_some_and(|word| span(word).is_some());
        let setting = Setting {
            known: context.known,
            today: context.today,
            has_day: line.day.is_some() || line.month.is_some() || line.is_undated,
            is_beside_a_day: line.day.is_some(),
            is_subtask,
            is_led_by_time,
            follows_a_phrase: false,
            keeps_its_place: context.keeps_its_place(),
        };
        parts.take_all(&words, setting);
        if parts.words.len() > 1
            && let Some((time, minutes)) = span(parts.words[0])
        {
            parts.words.remove(0);
            parts.is_event = !is_subtask;
            parts.time = Some(time);
            parts.minutes = minutes.or(parts.minutes);
        }
        parts
    }

    fn take_all(&mut self, words: &[&'a str], setting: Setting<'a>) {
        let mut at = 0;
        while at < words.len() {
            at += self.take(&words[at..], setting);
        }
    }

    fn has_no_words(words: &[&'a str], setting: Setting<'a>) -> bool {
        let mut rest = Self::default();
        let mut at = 0;
        while at < words.len() && rest.words.is_empty() {
            at += rest.take(&words[at..], Setting { follows_a_phrase: true, ..setting });
        }
        rest.words.is_empty()
    }

    fn repeat(&self, words: &[&'a str], setting: Setting<'a>) -> Option<Phrase> {
        if self.repeat.is_some() || setting.is_subtask {
            return None;
        }
        let day_named = |word: &str| super::day_from_text(word, setting.today);
        let phrase = Repeat::read(words, &day_named)?;
        let rest = &words[phrase.words..];
        let setting = Setting { is_beside_a_day: true, ..setting };
        let is_leading = !setting.follows_a_phrase && self.words.len() == usize::from(setting.is_led_by_time);
        let fits = if is_leading {
            let next = rest.first().map(|word| word.to_lowercase()).unwrap_or_default();
            !NEVER_AFTER_A_LEADING_REPEAT.contains(&next.as_str()) && !Self::has_no_words(rest, setting)
        } else {
            Self::has_no_words(rest, setting)
        };
        fits.then_some(phrase)
    }

    fn reminders(&self, words: &[&'a str], setting: Setting<'a>) -> Option<(Vec<Reminder>, usize)> {
        let is_first = self.words.is_empty() && !setting.follows_a_phrase;
        if is_first || !words[0].eq_ignore_ascii_case("remind") {
            return None;
        }
        let is_next =
            |at: usize, wanted: &str| words.get(at).is_some_and(|word| word.eq_ignore_ascii_case(wanted));
        let mut at = 1 + usize::from(is_next(1, "me"));
        let mut found = Vec::new();
        loop {
            let skipped = usize::from(!found.is_empty() && is_next(at, "and"));
            let rest = words.get(at + skipped..).unwrap_or_default();
            let Some((reminder, used)) = Reminder::read(rest, &clock_time) else { break };
            at += skipped + used;
            if !found.contains(&reminder) {
                found.push(reminder);
            }
        }
        (!found.is_empty() && Self::has_no_words(&words[at..], setting)).then_some((found, at))
    }

    fn day(&self, words: &[&'a str], setting: Setting<'a>) -> Option<DayTyped> {
        let is_first = self.words.len() == usize::from(setting.is_led_by_time) && !setting.follows_a_phrase;
        if is_first || setting.has_day || self.day.is_some() {
            return None;
        }
        let takes_a_time = self.time.is_none() && !setting.is_led_by_time;
        let time_at = |at: usize| words.get(at).and_then(|word| span(word)).filter(|_| takes_a_time);
        let hour_at = |at: usize| hour::read(words.get(at..)?).filter(|_| takes_a_time);
        let hour = hour_at(0).filter(|hour| hour.needs_a_day);
        let start = hour.as_ref().map_or(usize::from(time_at(0).is_some()), |hour| hour.used);
        let before = time_at(0).or(hour.map(|hour| (hour.time, None)));
        let last = self.words.last().copied();
        let DayInWords { day, used, may_be_a_word } =
            day_words::read(last.filter(|_| start == 0), words.get(start..)?, setting.today)?;
        let end = start + used;
        let is_at = words.get(end).is_some_and(|word| is_before_a_time(word));
        let has_a_time =
            before.is_some() || time_at(end + usize::from(is_at)).is_some() || hour_at(end).is_some();
        if may_be_a_word && !has_a_time {
            return None;
        }
        let after = time_at(end).filter(|_| before.is_none());
        let used = end + usize::from(after.is_some());
        let setting = Setting { is_beside_a_day: true, ..setting };
        Self::has_no_words(&words[used..], setting).then_some(DayTyped { day, time: before.or(after), used })
    }

    fn take(&mut self, words: &[&'a str], setting: Setting<'a>) -> usize {
        let Setting { known, is_led_by_time, .. } = setting;
        let word = words[0];
        if let Some(phrase) = self.repeat(words, setting) {
            let used = phrase.words;
            self.repeat = Some(phrase);
            return used;
        }
        if self.remind.is_empty()
            && let Some((reminders, used)) = self.reminders(words, setting)
        {
            self.remind = reminders;
            return used;
        }
        if let Some(DayTyped { day, time, used }) = self.day(words, setting) {
            self.day = Some(day);
            if let Some((time, minutes)) = time {
                self.time = Some(time);
                self.minutes = minutes.or(self.minutes);
            }
            return used;
        }
        if self.time.is_none()
            && !is_led_by_time
            && !self.words.is_empty()
            && word.matches(':').count() == 2
            && let Some((time, Some(minutes))) = span(word)
            && Self::has_no_words(&words[1..], setting)
        {
            self.time = Some(time);
            self.minutes = Some(minutes);
            self.is_event = !setting.is_subtask;
            return 1;
        }
        if self.place.is_none()
            && !setting.keeps_its_place
            && let Some(place) = Place::read(word, known)
        {
            self.place = Some(place);
            return 1;
        }
        if self.priority.is_none()
            && let Some(priority) = priority(word)
        {
            self.priority = Some(priority);
            return 1;
        }
        if let Some(tag) = tag(word) {
            let goal = known.goal(&tag).filter(|_| self.goal.is_none() && !known.tags.contains_key(&tag));
            if goal.is_some() && setting.keeps_its_place {
                self.words.push(word);
            } else if goal.is_some() {
                self.goal = goal;
            } else if !self.tags.contains(&tag) {
                self.tags.push(tag);
            }
            return 1;
        }
        if self.minutes.is_none()
            && let Some((minutes, used)) = length(words)
        {
            self.minutes = Some(minutes);
            return used;
        }
        if let Some(HourInWords { time, used, .. }) = self.hour(words, setting) {
            self.time = Some(time);
            return used;
        }
        if self.time.is_none()
            && !is_led_by_time
            && is_before_a_time(word)
            && let Some((time, minutes)) = words.get(1).and_then(|word| span(word))
        {
            self.time = Some(time);
            self.minutes = minutes.or(self.minutes);
            return 2;
        }
        self.words.push(word);
        1
    }

    fn hour(&self, words: &[&'a str], setting: Setting<'a>) -> Option<HourInWords> {
        let takes_a_time = self.time.is_none() && !setting.is_led_by_time;
        let hour = hour::read(words).filter(|_| takes_a_time)?;
        if hour.is_led && !hour.needs_a_day {
            return Some(hour);
        }
        let is_first = self.words.is_empty() && !setting.follows_a_phrase;
        let rest = &words[hour.used..];
        let is_before_a_repeat =
            || self.repeat(rest, Setting { follows_a_phrase: true, ..setting }).is_some();
        let is_beside_a_day = setting.is_beside_a_day
            || self.day.is_some()
            || self.repeat.is_some()
            || (!rest.is_empty() && is_before_a_repeat());
        let is_allowed = !is_first && (is_beside_a_day || !hour.needs_a_day);
        (is_allowed && Self::has_no_words(rest, setting)).then_some(hour)
    }
}

pub(super) fn carries_a_plan(line: &Line<'_>, context: Context<'_>, is_a_price: bool) -> bool {
    let parts = Parts::read(line, context);
    let is_a_category = line.category().is_some_and(|tag| context.known.categories.contains_key(&tag));
    line.day.or(parts.day).is_some_and(|day| day > context.today || (day == context.today && !is_a_price))
        || line.month.is_some()
        || line.is_undated
        || parts.time.is_some()
        || line.words.iter().any(|word| span(word).is_some())
        || parts.is_top
        || parts.priority.is_some()
        || parts.repeat.is_some()
        || parts.place.is_some()
        || (parts.goal.is_some() && !is_a_category)
}

pub(super) fn task_or_event(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let mut parts = Parts::read(line, context);
    if context.parent.is_some() {
        parts.place = None;
    } else if parts.place.is_none() {
        parts.place = Place::of_target(context);
    }
    if let Some(target) = context.target {
        parts.tags.retain(|typed| !target.tags.contains(typed));
        parts.tags.splice(0..0, target.tags.iter().cloned());
    }
    if let Some(target) = context.target.filter(|_| context.parent.is_none()) {
        parts.priority = parts.priority.or(target.priority);
        parts.is_top |= target.is_top;
        let meant = context.known.goals.iter().find(|goal| Some(&goal.reference) == target.goal.as_ref());
        parts.goal = parts.goal.or(meant);
    }
    let is_a_step = context.is_a_step();
    parts.is_event &= !is_a_step;
    let is_at_a_chosen_time = context.parent.is_none()
        && parts.time.is_none()
        && context.target.is_some_and(|target| target.time.is_some());
    if is_at_a_chosen_time && parts.words.len() > 1 && parts.words[0].eq_ignore_ascii_case(EVENT) {
        parts.words.remove(0);
        parts.is_event = true;
    }
    let day = line.day.or(parts.day);
    if context.keeps_its_place() && parts.words.is_empty() {
        parts.words = line.words.iter().copied().filter(|word| tag(word).is_some()).collect();
        parts.tags.clear();
    }
    let text = parts.words.join(" ");
    if text.is_empty() {
        return None;
    }
    let mut fields: Fields = fields! { "text": text, "state": "open" };
    if let Some(order) = context.target.and_then(|target| target.order.as_ref()) {
        fields.extend(fields! { "order": order });
    }
    let mut when = None;
    let mut last_day = None;
    let mut told_repeat = None;
    let is_day_typed = day.is_some() || line.month.is_some() || line.is_undated;
    if let Some(target) = context.target.filter(|_| !is_day_typed && parts.time.is_none()) {
        parts.time.clone_from(&target.time);
        parts.minutes = parts.minutes.or(target.minutes);
    }
    let month_of_target = context.target.and_then(|target| target.month.as_ref());
    let month_chosen = line.month.as_ref().or(month_of_target.filter(|_| !is_day_typed && !parts.is_event));
    if let Some(phrase) = parts.repeat.take() {
        let month = line.month.as_ref().and_then(|month| format!("{month}-01").parse().ok());
        let (first, repeat) = phrase.starting(day.or(month).unwrap_or(context.planned));
        told_repeat = Some(repeat.told());
        fields.extend(fields! { "day": first, "repeat": repeat });
        when = Some(first);
    } else if let Some(month) = month_chosen.filter(|_| day.is_none()) {
        fields.extend(fields! { "month": month });
    } else if day.is_some()
        || parts.is_event
        || is_a_step && parts.time.is_some()
        || !(line.is_undated || context.gives_no_day())
    {
        let planned = day.unwrap_or(context.planned);
        fields.extend(fields! { "day": planned });
        when = Some(planned);
        let chosen = context.target.and_then(|target| target.last_day).filter(|_| !is_day_typed);
        last_day = line.last_day.or(chosen);
        if let Some(last) = last_day {
            fields.extend(fields! { "last_day": last });
        }
    }
    let mut told = vec![match (&parts.time, parts.minutes) {
        (Some(time), Some(minutes)) => format!("{time} {text}, {}", length_text(minutes)),
        (Some(time), None) => format!("{time} {text}"),
        (None, Some(minutes)) => format!("{text}, {}", length_text(minutes)),
        (None, None) => text,
    }];
    let clock = parts.time.iter().cloned().chain(parts.minutes.map(length_text));
    let mut shown: Vec<Part> = clock.map(Part::new).collect();
    let kind = if parts.is_event { CaptureKind::Event } else { CaptureKind::Task };
    fields.extend(fields! { "type": kind.name() });
    if let Some(time) = &parts.time {
        fields.extend(fields! { "time": time });
    }
    if let Some(minutes) = parts.minutes {
        fields.extend(fields! { "minutes": minutes });
    }
    let repeats = told_repeat.is_some();
    told.extend(told_repeat);
    if repeats && line.last_day.is_some() {
        told.push(ONE_DAY_EACH_TIME.to_owned());
    }
    if !parts.remind.is_empty() {
        let remind: Vec<Reminder> =
            parts.remind.iter().map(|reminder| at_a_clear_time(*reminder, parts.time.is_some())).collect();
        told.push(format!("reminds {}", reminders_told(&remind)));
        fields.extend(fields! { "remind": remind });
    }
    if let Some(place) = &parts.place {
        told.extend(place.told());
        if let Some((list, _)) = &place.list {
            fields.extend(fields! { "list": list });
        }
        if let Some(section) = &place.section {
            fields.extend(fields! { "section": section });
        }
    }
    if !parts.tags.is_empty() {
        told.push(parts.tags.iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" "));
        fields.extend(fields! { "tags": parts.tags });
    }
    if let Some(priority) = parts.priority {
        told.push(format!("{} priority", priority.name()));
        fields.extend(fields! { "priority": priority });
    }
    if let Some(goal) = parts.goal {
        told.push(format!("for {}", goal.title));
        fields.extend(fields! { "goal": goal.reference });
    }
    if let Some(parent) = context.parent {
        fields.extend(fields! { "parent": parent });
    }
    shown.extend(told.iter().skip(1).map(Part::new));
    if let (None, Some(month)) = (when, month_chosen) {
        shown.push(Part::new(format!("in {month}")));
        told.push(format!("in {month}"));
    } else if when.is_none() && context.parent.is_none() {
        told.push("without a date".to_owned());
        shown.push(Part::missing("without a date"));
    }
    if parts.is_top {
        fields.extend(fields! { "top": true });
    }
    let mut changes: Vec<Change> = parts.place.and_then(|place| place.change).into_iter().collect();
    changes.push(Change::create("entry", fields));
    let summary = told.join(", ");
    Some(Capture {
        kind,
        summary,
        parts: shown,
        when,
        last_day,
        repeats,
        count: 1,
        changes,
        notes: Vec::new(),
        alarm: None,
    })
}

pub(super) fn several<'a>(lines: impl IntoIterator<Item = &'a str>, context: Context<'_>) -> Option<Capture> {
    let mut found: Vec<(String, Capture)> = Vec::new();
    let mut known = Cow::Borrowed(context.known);
    for line in lines {
        let (text, is_done) = without_marks(line);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let context = Context { known: &known, ..context };
        let Some(mut capture) = task_or_event(&Line::read(&text, context), context) else { continue };
        if capture.changes.len() > 1 {
            known.to_mut().learn(&capture.changes);
        }
        let Some(Change::Set { fields, .. }) = capture.changes.last_mut() else { continue };
        if is_done {
            fields.extend(fields! { "state": "done" });
        }
        let text = fields.get("text").and_then(|text| text.as_str()).unwrap_or_default().to_owned();
        found.push((text, capture));
    }
    if found.len() < 2 {
        return found.pop().map(|(_, capture)| capture);
    }
    let count = found.len();
    let texts: Vec<&str> = found.iter().take(MOST_TEXTS_TOLD).map(|(text, _)| text.as_str()).collect();
    let mut summary = texts.join(", ");
    if count > texts.len() {
        summary = format!("{summary} and {} more", count - texts.len());
    }
    let mut parts = vec![Part::new(summary.clone())];
    if let Some(place) = Place::of_target(context).and_then(|place| place.told()) {
        summary = format!("{summary}, {place}");
        parts.insert(0, Part::new(place));
    }
    let first = found[0].1.when;
    let when = first.filter(|_| found.iter().all(|(_, capture)| capture.when == first));
    let last_day = found[0].1.last_day.filter(|_| when.is_some());
    let changes = found.into_iter().flat_map(|(_, capture)| capture.changes).collect();
    Some(Capture {
        kind: CaptureKind::Task,
        summary,
        parts,
        when,
        last_day,
        repeats: false,
        count,
        changes,
        notes: Vec::new(),
        alarm: None,
    })
}

fn without_marks(line: &str) -> (&str, bool) {
    let line = line.trim();
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let numbered = line.split_once(['.', ')']).filter(|(number, _)| is_number(number));
    let rest = ["-", "*", "+", "•"].iter().find_map(|bullet| line.strip_prefix(bullet));
    let rest = rest.or(numbered.map(|(_, rest)| rest)).filter(|rest| rest.starts_with(char::is_whitespace));
    let line = rest.map_or(line, str::trim_start);
    let unchecked = ["[ ]", "[]", "☐", "□"].iter().find_map(|mark| line.strip_prefix(mark));
    let checked = ["[x]", "[X]", "☑", "✓", "✔"].iter().find_map(|mark| line.strip_prefix(mark));
    match (unchecked, checked) {
        (Some(rest), _) => (rest, false),
        (None, Some(rest)) => (rest, true),
        (None, None) => (line, false),
    }
}

pub(super) fn list(rest: &[&str], context: Context<'_>) -> Option<Capture> {
    let typed = rest.join(" ");
    let (title, sections) = match typed.split_once(':') {
        Some((title, sections)) => (title.trim(), sections),
        None if rest.len() == 1 => (typed.as_str(), ""),
        None => return None,
    };
    if slug(title).is_empty() {
        return None;
    }
    let mut sections: Vec<String> = sections
        .split(',')
        .map(|section| capitalized(section.trim()))
        .filter(|section| !section.is_empty())
        .collect();
    let known = context.known.lists.iter().find(|list| list.is_named(title));
    let mut summary = known.map_or_else(|| capitalized(title), |list| list.title.clone());
    if !sections.is_empty() {
        summary = format!("{summary}, with {}", sections.join(", "));
    }
    let change = match known {
        Some(list) => {
            sections.retain(|section| list.section(section).is_none());
            let sections: Vec<String> = list.sections.iter().cloned().chain(sections).collect();
            Change::set("list", &list.reference, fields! { "state": "active", "sections": sections })
        }
        None => new_list(&capitalized(title), &sections),
    };
    Some(Capture::one(CaptureKind::List, summary, None, change))
}

fn at_a_clear_time(reminder: Reminder, has_time: bool) -> Reminder {
    match reminder {
        Reminder::Before { days, minutes } if !has_time => {
            let time = MORNING.saturating_sub(i64::from(minutes).minutes());
            Reminder::At { days, time }
        }
        reminder => reminder,
    }
}

fn tag(word: &str) -> Option<String> {
    let typed = word.strip_prefix('#')?;
    typed.contains(char::is_alphabetic).then(|| slug(typed))
}

pub(super) fn priority(word: &str) -> Option<Priority> {
    let typed = word.strip_prefix('!')?.to_lowercase();
    match typed.as_str() {
        "1" => Some(Priority::High),
        "2" => Some(Priority::Medium),
        "3" => Some(Priority::Low),
        name => Priority::ALL.into_iter().find(|priority| priority.name() == name),
    }
}

fn length(words: &[&str]) -> Option<(u32, usize)> {
    let [first, typed, rest @ ..] = words else { return None };
    if !first.eq_ignore_ascii_case("for") {
        return None;
    }
    let is_count = typed.parse::<f64>().is_ok();
    let next = rest.first().filter(|next| is_count || minutes_from_text(next).is_some_and(|more| more < 60));
    next.and_then(|next| Some((minutes_from_text(&format!("{typed}{next}"))?, 3)))
        .or_else(|| Some((minutes_from_text(typed)?, 2)))
}

pub(super) fn span(word: &str) -> Option<(String, Option<u32>)> {
    let Some((start, end)) = word.split_once(['-', '–']) else { return Some((clock_time(word)?, None)) };
    let (start, end) = match (clock_time(start), clock_time(end)) {
        (Some(start), Some(end)) => (start, end),
        (Some(first), None) => (first, bare_hour(end)?),
        (None, Some(last)) => (bare_hour_before(start, end, &last)?, last),
        (None, None) => return None,
    };
    let minute = |time: &str| time.parse::<Time>().ok().map(minute_of);
    let minutes = (minute(&end)? + MOST_MINUTES - minute(&start)?) % MOST_MINUTES;
    Some((start, (minutes > 0).then_some(minutes)))
}

fn bare_hour(word: &str) -> Option<String> {
    let is_short = matches!(word.len(), 1 | 2) && word.bytes().all(|byte| byte.is_ascii_digit());
    is_short.then(|| clock_time(&format!("{word}:00"))).flatten()
}

fn bare_hour_before(word: &str, end: &str, last: &str) -> Option<String> {
    let hour = bare_hour(word)?;
    if !end.to_lowercase().ends_with("pm") {
        return Some(hour);
    }
    let afternoon = clock_time(&format!("{word}pm")).filter(|afternoon| afternoon.as_str() < last);
    Some(afternoon.unwrap_or(hour))
}

fn minute_of(time: Time) -> u32 {
    (i32::from(time.hour()) * 60 + i32::from(time.minute())) as u32
}

pub(crate) fn clock_time(word: &str) -> Option<String> {
    let typed = word.to_lowercase();
    let half = [("am", 0), ("pm", 12)]
        .into_iter()
        .find_map(|(name, hours)| typed.strip_suffix(name).map(|digits| (digits.to_owned(), hours)));
    let (digits, hours) =
        half.as_ref().map_or((typed.as_str(), None), |(digits, hours)| (digits.as_str(), Some(*hours)));
    let (hour, minute) = match digits.split_once(':') {
        Some(parts) => parts,
        None if hours.is_some() => (digits, "00"),
        None => return None,
    };
    if hour.is_empty() || hour.len() > 2 || minute.len() != 2 {
        return None;
    }
    let hour: u32 = hour.parse().ok()?;
    let hour = match hours {
        Some(hours) if (1..=12).contains(&hour) => hour % 12 + hours,
        Some(_) => return None,
        None => hour,
    };
    let time = format!("{hour:0>2}:{minute}");
    is_clock_time(&time).then_some(time)
}

#[cfg(test)]
mod tests {
    use super::super::{CaptureKind, Target, parse, parse_into, parse_several, parse_subtask};
    use super::*;
    use crate::schema::problems;
    use crate::tasks::ListState;
    use jiff::civil::{Date, date};
    use serde_json::json;
    use std::collections::BTreeMap;

    const SUNDAY: Date = date(2026, 12, 27);

    fn known() -> Known {
        let list = |reference: &str, title: &str, state, sections: &[&str]| List {
            reference: reference.to_owned(),
            title: title.to_owned(),
            state,
            folder: None,
            color: None,
            sections: sections.iter().map(|section| (*section).to_owned()).collect(),
            order: String::new(),
            open: 0,
        };
        Known {
            lists: vec![
                list("work", "Work", ListState::Active, &["To do", "Waiting"]),
                list("old", "Old flat", ListState::Archived, &[]),
            ],
            tags: BTreeMap::from([("calls".to_owned(), 2), ("launch".to_owned(), 1)]),
            goals: vec![KnownGoal {
                reference: "g1".to_owned(),
                title: "Learn Spanish".to_owned(),
                name: "words-learn-spanish".to_owned(),
            }],
            ..Known::default()
        }
    }

    fn fields_of(input: &str) -> Fields {
        captured(input).1
    }

    fn captured(input: &str) -> (Capture, Fields) {
        let capture =
            parse(input, SUNDAY, &known()).unwrap_or_else(|| panic!("{input:?} was not understood"));
        for change in &capture.changes {
            let Change::Set { kind, fields, reference } = change else { panic!("a capture always sets") };
            let is_whole = kind == "entry"
                || !known().lists.iter().any(|list| Some(&list.reference) == reference.as_ref());
            if is_whole {
                assert_eq!(problems(kind, fields), Vec::<String>::new(), "{input}");
            }
        }
        let Some(Change::Set { fields, .. }) = capture.changes.last().cloned() else { unreachable!() };
        (capture, fields)
    }

    #[test]
    fn one_line_sets_the_list_section_tags_priority_and_length() {
        let (capture, fields) = captured("Write the page ~work/to-do #Calls #new !high for 1h30m @tomorrow");
        assert_eq!(fields["text"], "Write the page");
        assert_eq!((&fields["list"], &fields["section"]), (&json!("work"), &json!("To do")));
        assert_eq!((&fields["tags"], &fields["priority"]), (&json!(["calls", "new"]), &json!("high")));
        assert_eq!((&fields["minutes"], &fields["day"]), (&json!(90), &json!("2026-12-28")));
        assert_eq!(capture.changes.len(), 1);
        assert_eq!(
            capture.told(SUNDAY),
            "task: Write the page, 1 h 30 min, in Work / To do, #calls #new, high priority, tomorrow"
        );
    }

    #[test]
    fn an_unknown_list_or_section_is_created_with_the_task() {
        let (capture, fields) = captured("Paint the door ~home-repairs/this-month");
        assert_eq!((&fields["list"], &fields["section"]), (&json!("home-repairs"), &json!("This month")));
        assert_eq!(
            capture.changes[0],
            Change::set(
                "list",
                "home-repairs",
                fields! { "title": "Home repairs", "state": "active", "sections": ["This month"] }
            )
        );
        assert!(capture.summary.contains("in the new list Home repairs / This month"));
        let (capture, _) = captured("Ask Olga ~work/later");
        let sections = fields! { "sections": ["To do", "Waiting", "Later"] };
        assert_eq!(capture.changes[0], Change::set("list", "work", sections));
    }

    #[test]
    fn an_archived_list_comes_back_and_the_inbox_is_no_list() {
        let (capture, fields) = captured("Return the keys ~old-flat");
        assert_eq!(fields["list"], "old");
        assert_eq!(capture.changes[0], Change::set("list", "old", fields! { "state": "active" }));
        let (capture, fields) = captured("Return the keys ~inbox");
        assert_eq!((capture.changes.len(), fields.get("list")), (1, None));
    }

    #[test]
    fn a_tag_means_a_goal_only_by_a_whole_word_of_it() {
        let (capture, fields) = captured("Repeat the verbs #spanish #calls");
        assert_eq!((&fields["goal"], &fields["tags"]), (&json!("g1"), &json!(["calls"])));
        assert!(capture.summary.ends_with("#calls, for Learn Spanish"), "{}", capture.summary);
        assert_eq!(captured("Repeat #spa").1["tags"], json!(["spa"]));
        assert_eq!(captured("Fix issue #42").1["text"], "Fix issue #42");
    }

    #[test]
    fn a_time_inside_plans_the_task_and_a_leading_time_makes_an_event() {
        for (typed, time, minutes) in [
            ("Call Anna at 9:30", "09:30", None),
            ("Call Anna at 3pm for 30 min", "15:00", Some(30)),
            ("Call Anna at 15:00-16:15", "15:00", Some(75)),
        ] {
            let (capture, fields) = captured(typed);
            assert_eq!((capture.kind, &fields["text"]), (CaptureKind::Task, &json!("Call Anna")), "{typed}");
            assert_eq!(fields["time"], time, "{typed}");
            assert_eq!(fields.get("minutes"), minutes.map(|minutes: u32| json!(minutes)).as_ref(), "{typed}");
        }
        let (capture, fields) = captured("~work 23:00-00:30 Night train @fri");
        assert_eq!((capture.kind, &fields["text"]), (CaptureKind::Event, &json!("Night train")));
        assert_eq!((&fields["time"], &fields["minutes"]), (&json!("23:00"), &json!(90)));
    }

    #[test]
    fn a_bare_hour_counts_beside_a_day_or_with_its_part_of_the_day() {
        for (typed, text, day, time) in [
            ("Call Anna tomorrow at 10", "Call Anna", "2026-12-28", "10:00"),
            ("Call Anna at 10 tomorrow", "Call Anna", "2026-12-28", "10:00"),
            ("Call Anna on Friday at 9", "Call Anna", "2027-01-01", "09:00"),
            ("Call Anna at 9 on Friday", "Call Anna", "2027-01-01", "09:00"),
            ("Call Anna at 3 tomorrow", "Call Anna", "2026-12-28", "15:00"),
            ("Call Anna at 6:30 tomorrow", "Call Anna", "2026-12-28", "06:30"),
            ("Call Anna in 3 days at 23", "Call Anna", "2026-12-30", "23:00"),
            ("Call Anna at 9 @fri", "Call Anna", "2027-01-01", "09:00"),
            ("Call Anna tomorrow at 10 ~work !high", "Call Anna", "2026-12-28", "10:00"),
            ("Call Anna tomorrow at 10 remind 10m", "Call Anna", "2026-12-28", "10:00"),
            ("Call Anna tomorrow at 10 am", "Call Anna", "2026-12-28", "10:00"),
            ("Call Anna sat at 5", "Call Anna", "2027-01-02", "17:00"),
            ("Swim every tue at 7", "Swim", "2026-12-29", "07:00"),
            ("Swim at 7 every tue", "Swim", "2026-12-29", "07:00"),
            ("Call Anna 10 in the morning", "Call Anna", "2026-12-27", "10:00"),
            ("Call Anna tomorrow at 8 in the evening", "Call Anna", "2026-12-28", "20:00"),
            ("Call Anna at 7 pm about the rent", "Call Anna about the rent", "2026-12-27", "19:00"),
            ("Позвонить Анне завтра в 10", "Позвонить Анне", "2026-12-28", "10:00"),
            ("Позвонить Анне в 10 завтра", "Позвонить Анне", "2026-12-28", "10:00"),
            ("Позвонить Анне в пятницу в 9", "Позвонить Анне", "2027-01-01", "09:00"),
            ("Позвонить Анне завтра в 10 часов", "Позвонить Анне", "2026-12-28", "10:00"),
            ("Позвонить Анне завтра 10 утра", "Позвонить Анне", "2026-12-28", "10:00"),
            ("Позвонить Анне в 10 утра", "Позвонить Анне", "2026-12-27", "10:00"),
            ("Позвонить Анне завтра в 7 вечера", "Позвонить Анне", "2026-12-28", "19:00"),
            ("Позвонить Анне в 7:30 вечера", "Позвонить Анне", "2026-12-27", "19:30"),
        ] {
            let (capture, fields) = captured(typed);
            assert_eq!(capture.kind, CaptureKind::Task, "{typed}");
            assert_eq!((&fields["text"], &fields["day"]), (&json!(text), &json!(day)), "{typed}");
            assert_eq!(fields["time"], time, "{typed}");
            assert_eq!(capture.parts[0].text, time, "{typed}");
        }
        for (typed, text) in [
            ("Meet 5 friends at 7 Eleven", "Meet 5 friends at 7 Eleven"),
            ("Meet Olga at 7 Eleven tomorrow", "Meet Olga at 7 Eleven"),
            ("Read chapter 10 tomorrow", "Read chapter 10"),
            ("Положить в 2 коробки завтра", "Положить в 2 коробки"),
            ("Положить завтра в 2 коробки", "Положить завтра в 2 коробки"),
            ("Look at 9", "Look at 9"),
            ("Стоянка на 3 дня", "Стоянка на 3 дня"),
            ("Отель 3 ночи", "Отель 3 ночи"),
            ("Learn to sail at 10 @someday", "Learn to sail at 10"),
        ] {
            let fields = fields_of(typed);
            assert_eq!((&fields["text"], fields.get("time")), (&json!(text), None), "{typed}");
        }
        let (capture, fields) = captured("9:30 Dentist tomorrow at 10");
        assert_eq!((capture.kind, &fields["time"]), (CaptureKind::Event, &json!("09:30")));
    }

    #[test]
    fn someday_leaves_a_task_without_a_date_but_never_an_event() {
        let (capture, fields) = captured("Learn to sail @someday");
        assert_eq!((capture.when, fields.get("day")), (None, None));
        assert!(capture.summary.ends_with("without a date"));
        assert_eq!(captured("9:30 Dentist @someday").1["day"], "2026-12-27");
    }

    #[test]
    fn ordinary_words_stay_in_the_text() {
        for text in [
            "Buy ~5 kg of apples",
            "Wait for Olga",
            "Look at 9 flats",
            "Swim 50m",
            "Open ~/notes.txt",
            "Say hi!",
            "List the apartment on the site",
            "Book for 2 people",
        ] {
            let capture = parse(text, SUNDAY, &known()).unwrap();
            if capture.kind == CaptureKind::Task {
                assert_eq!(captured(text).1["text"], text);
            } else {
                assert!(text.starts_with("Book"), "{text}: {:?}", capture.kind);
            }
        }
    }

    #[test]
    fn a_task_repeats_from_the_first_day_that_fits() {
        for (typed, repeat, day, told) in [
            (
                "Water the plants every 3 days",
                "every 3 days",
                "2026-12-27",
                "task: Water the plants, every 3 days, from today",
            ),
            (
                "Pay rent every month on 5",
                "every month on 5",
                "2027-01-05",
                "task: Pay rent, every month on the 5th, from Tuesday 5 January 2027",
            ),
            (
                "Train every mon, thu",
                "every mon, thu",
                "2026-12-28",
                "task: Train, every Monday and Thursday, from tomorrow",
            ),
            (
                "Read the news every weekday",
                "every weekday",
                "2026-12-28",
                "task: Read the news, every weekday, from tomorrow",
            ),
            (
                "Team drinks every last fri",
                "every month on last fri",
                "2027-01-29",
                "task: Team drinks, every month on the last Friday, from Friday 29 January 2027",
            ),
            (
                "Pay the cleaner every 2 weeks until 06-01",
                "every 2 weeks until 2027-06-01",
                "2026-12-27",
                "task: Pay the cleaner, every 2 weeks until 1 June 2027, from today",
            ),
            (
                "Course every week 10 times @01-15",
                "every week for 10 times",
                "2027-01-15",
                "task: Course, every week, 10 times, from Friday 15 January 2027",
            ),
            (
                "Take the pills every day for 10 days",
                "every day until 2027-01-05",
                "2026-12-27",
                "task: Take the pills, every day until 5 January 2027, from today",
            ),
            (
                "Clean the filter every 2 months after finishing",
                "every 2 months after finishing",
                "2026-12-27",
                "task: Clean the filter, again 2 months after you finish it, from today",
            ),
            (
                "Every mon Plan the week ~work",
                "every mon",
                "2026-12-28",
                "task: Plan the week, every Monday, in Work, from tomorrow",
            ),
            (
                "Полить цветы every other day tomorrow",
                "every 2 days",
                "2026-12-28",
                "task: Полить цветы, every 2 days, from tomorrow",
            ),
            (
                "Back up every month @01-31",
                "every month on 31",
                "2027-01-31",
                "task: Back up, every month on the 31st, from Sunday 31 January 2027",
            ),
        ] {
            let (capture, fields) = captured(typed);
            assert_eq!((&fields["repeat"], &fields["day"]), (&json!(repeat), &json!(day)), "{typed}");
            assert_eq!(capture.told(SUNDAY), told);
        }
    }

    #[test]
    fn an_event_repeats_with_its_time_and_its_reminders() {
        for typed in [
            "10:00-10:30 Team call every tue remind 10m",
            "10:00-10:30 every tue Team call remind 10m before",
            "10:00-10:30 Team call remind me 10 min before every tue",
        ] {
            let (capture, fields) = captured(typed);
            assert_eq!((capture.kind, &fields["text"]), (CaptureKind::Event, &json!("Team call")), "{typed}");
            assert_eq!((&fields["repeat"], &fields["day"]), (&json!("every tue"), &json!("2026-12-29")));
            assert_eq!((&fields["remind"], &fields["minutes"]), (&json!(["10m"]), &json!(30)));
            assert!(capture.told(SUNDAY).contains("every Tuesday, reminds 10 min before, from Tuesday 29"));
        }
    }

    #[test]
    fn a_day_may_stand_before_a_time_a_length_or_a_reminder() {
        for line in [
            "Call Olga tomorrow at 15:00 remind 10m",
            "Call Olga at 15:00 tomorrow remind 10m",
            "Call Olga at 15:00 remind 10m tomorrow",
            "Call Olga @tomorrow at 15:00 remind 10m",
        ] {
            let fields = fields_of(line);
            assert_eq!(fields["text"], "Call Olga", "{line}");
            assert_eq!(fields["day"], "2026-12-28", "{line}");
            assert_eq!(fields["time"], "15:00", "{line}");
            assert_eq!(fields["remind"], json!(["10m"]), "{line}");
        }
        assert_eq!(fields_of("Water it every 3 days tomorrow remind 9:00")["day"], "2026-12-28");
        assert_eq!(fields_of("Plan tomorrow with Anna at 15:00")["text"], "Plan tomorrow with Anna");
        assert_eq!(fields_of("Tomorrow at 15:00")["text"], "Tomorrow");
    }

    #[test]
    fn a_long_line_of_repeated_words_is_read_at_once() {
        let line = format!("Sing {}end", "every day tomorrow remind 10m ".repeat(60));
        assert_eq!(fields_of(&line)["text"], line.as_str());
    }

    #[test]
    fn reminders_are_a_length_before_or_a_clock_time() {
        for (typed, remind, told) in [
            ("Call Olga at 15:00 remind 10m", json!(["10m"]), "reminds 10 min before"),
            ("Call Olga at 15:00 remind on time", json!(["on time"]), "reminds on time"),
            (
                "Fly to Rome at 15:00 remind 1d, 2h",
                json!(["1d", "2h"]),
                "reminds 1 day before and 2 h before",
            ),
            (
                "Fly to Rome at 15:00 @fri remind 1d at 18:00 and 1h30m before",
                json!(["1d 18:00", "1h30m"]),
                "reminds 1 day before at 18:00 and 1 h 30 min before",
            ),
            ("Buy milk remind 18:00", json!(["18:00"]), "reminds at 18:00"),
            ("Buy milk remind me at 6pm", json!(["18:00"]), "reminds at 18:00"),
            ("Renew the visa @fri remind 1 week", json!(["7d 09:00"]), "reminds 7 days before at 09:00"),
        ] {
            let (capture, fields) = captured(typed);
            assert_eq!(fields["remind"], remind, "{typed}");
            assert!(capture.told(SUNDAY).contains(told), "{}", capture.told(SUNDAY));
            assert!(!fields["text"].as_str().unwrap().contains("emind"), "{typed}");
        }
    }

    #[test]
    fn sentences_about_repeating_and_reminding_stay_ordinary() {
        for text in [
            "Read every page",
            "Call every client",
            "Buy every sun cream they have",
            "Plan every day of the trip",
            "Every day of the trip needs a plan",
            "Water it every day until the frost",
            "Ask why every week is late",
            "every day",
            "Remind Olga about the photo",
            "Remind 10 people about the party",
            "Remind me to call Olga",
            "Ask Olga to remind Anna",
            "Learn to remind 2h of work",
            "Check every 0 days",
        ] {
            let (capture, fields) = captured(text);
            assert_eq!((capture.kind, &fields["text"]), (CaptureKind::Task, &json!(text)), "{text}");
            assert_eq!((fields.get("repeat"), fields.get("remind")), (None, None), "{text}");
        }
    }

    #[test]
    fn a_subtask_cannot_repeat_on_its_own() {
        let capture = parse_subtask("Buy soil every week", "trip", SUNDAY, &known()).unwrap();
        let Some(Change::Set { fields, .. }) = capture.changes.last() else { unreachable!() };
        assert_eq!((&fields["text"], fields.get("repeat")), (&json!("Buy soil every week"), None));
    }

    #[test]
    fn a_subtask_waits_inside_its_task_unless_it_gets_its_own_day() {
        let known = known();
        let read = |typed: &str| {
            let capture = parse_subtask(typed, "trip", SUNDAY, &known).unwrap();
            assert_eq!(capture.kind, CaptureKind::Task, "{typed}");
            let Some(Change::Set { fields, .. }) = capture.changes.last().cloned() else { unreachable!() };
            assert_eq!(problems("entry", &fields), Vec::<String>::new(), "{typed}");
            fields
        };
        let fields = read("Buy tickets !high ~work");
        assert_eq!((&fields["parent"], &fields["text"]), (&json!("trip"), &json!("Buy tickets")));
        assert_eq!((fields.get("day"), fields.get("list")), (None, None));
        assert_eq!(read("Buy tickets tomorrow")["day"], "2026-12-28");
        assert_eq!(read("9:30 Call the hotel @fri")["time"], "09:30");
        assert_eq!(read("coffee 4 usd")["text"], "coffee 4 usd");
    }

    #[test]
    fn a_top_task_may_carry_a_priority_too() {
        let (_, fields) = captured("! Ship it !2");
        assert_eq!((&fields["top"], &fields["priority"]), (&json!(true), &json!("medium")));
        let (_, fields) = captured("!high Ship it");
        assert_eq!((fields.get("top"), &fields["priority"]), (None, &json!("high")));
    }

    #[test]
    fn a_list_is_made_with_its_sections_or_gets_new_ones() {
        let (capture, fields) = captured("list Home: to do, waiting");
        assert_eq!(
            (capture.kind, capture.summary.as_str()),
            (CaptureKind::List, "Home, with To do, Waiting")
        );
        assert_eq!(fields["sections"], json!(["To do", "Waiting"]));
        let (capture, fields) = captured("list work: waiting, done");
        assert_eq!(capture.changes[0].reference().as_deref(), Some("work"));
        assert_eq!(fields["sections"], json!(["To do", "Waiting", "Done"]));
    }

    fn saved(capture: &Capture) -> Vec<&Fields> {
        let mut saved = Vec::new();
        for change in &capture.changes {
            if let Change::Set { fields, .. } = change {
                saved.push(fields);
            }
        }
        saved
    }

    #[test]
    fn a_line_goes_where_the_person_is_unless_it_says_otherwise() {
        let known = known();
        let target = |list: Option<&str>, section: Option<&str>, day, tag: Option<&str>| Target {
            day,
            list: list.map(str::to_owned),
            section: section.map(str::to_owned),
            tags: tag.map(str::to_owned).into_iter().collect(),
            ..Target::default()
        };
        let work = target(Some("work"), Some("Waiting"), None, None);
        let capture = parse_into("Send the plan", &work, SUNDAY, &known).unwrap();
        assert_eq!(capture.told(SUNDAY), "task: Send the plan, in Work / Waiting, without a date");
        let fields = saved(&capture)[0];
        assert_eq!((&fields["list"], &fields["section"]), (&json!("work"), &json!("Waiting")));
        assert!(!fields.contains_key("day"));
        let capture = parse_into("Send the plan tomorrow", &work, SUNDAY, &known).unwrap();
        assert_eq!(capture.when, Some(date(2026, 12, 28)));
        let capture = parse_into("Send the plan ~inbox", &work, SUNDAY, &known).unwrap();
        assert_eq!(capture.told(SUNDAY), "task: Send the plan, without a date");
        let today = target(None, None, Some(SUNDAY), None);
        assert_eq!(parse_into("Call Anna", &today, SUNDAY, &known).unwrap().when, Some(SUNDAY));
        let calls = target(None, None, None, Some("calls"));
        let capture = parse_into("Anna #deep", &calls, SUNDAY, &known).unwrap();
        assert_eq!(saved(&capture)[0]["tags"], json!(["calls", "deep"]));
        let capture = parse_into("Water the plants every 3 days", &work, SUNDAY, &known).unwrap();
        assert_eq!(capture.when, Some(SUNDAY), "something that repeats needs its first day");
        let capture = parse_into("coffee 4 usd #food", &work, SUNDAY, &known).unwrap();
        assert_eq!(capture.kind, CaptureKind::Expense);
    }

    #[test]
    fn a_line_takes_the_priority_the_month_and_the_place_of_its_column() {
        let known = known();
        let column = Target {
            month: Some("2026-12".to_owned()),
            priority: Some(Priority::Medium),
            is_top: true,
            order: Some("0jq5k".to_owned()),
            ..Target::default()
        };
        let capture = parse_into("Call Anna", &column, SUNDAY, &known).unwrap();
        assert_eq!(capture.told(SUNDAY), "task: Call Anna, medium priority, in 2026-12");
        let fields = saved(&capture)[0];
        assert_eq!((&fields["order"], &fields["top"]), (&json!("0jq5k"), &json!(true)));
        let capture = parse_into("Call Anna !low tomorrow", &column, SUNDAY, &known).unwrap();
        let fields = saved(&capture)[0];
        assert_eq!((&fields["priority"], &fields["day"]), (&json!("low"), &json!("2026-12-28")));
        assert!(!fields.contains_key("month"));
    }

    #[test]
    fn several_lines_keep_every_new_section_of_a_list() {
        let text = "Order prints ~work/later\nPay the printer ~work/money\nCall ~work/later";
        let capture = parse_several(text.lines(), &Target::default(), SUNDAY, &known()).unwrap();
        let written: Vec<_> =
            saved(&capture).into_iter().filter_map(|fields| fields.get("sections")).collect();
        let both = [&json!(["To do", "Waiting", "Later"]), &json!(["To do", "Waiting", "Later", "Money"])];
        assert_eq!((capture.count, &written[..]), (3, &both[..]));
    }

    #[test]
    fn several_lines_become_several_tasks_without_their_marks() {
        let known = known();
        let text =
            "- Milk\n* [ ] Bread !high\n\n1. Call Anna tomorrow\n2) coffee 4 usd\n[x] Butter\n- 10-12 eggs";
        let list = Target { list: Some("work".to_owned()), ..Target::default() };
        let capture = parse_several(text.lines(), &list, SUNDAY, &known).unwrap();
        assert_eq!(capture.told(SUNDAY), "6 tasks: Milk, Bread, Call Anna and 3 more, in Work");
        let fields = saved(&capture);
        let texts: Vec<&str> = fields.iter().map(|fields| fields["text"].as_str().unwrap()).collect();
        assert_eq!(texts, ["Milk", "Bread", "Call Anna", "coffee 4 usd", "Butter", "10-12 eggs"]);
        assert_eq!((&fields[1]["priority"], &fields[4]["state"]), (&json!("high"), &json!("done")));
        assert!(fields.iter().all(|fields| fields["list"] == "work" && fields["type"] == "task"));
        let one = parse_several("- Milk\n\n".lines(), &list, SUNDAY, &known).unwrap();
        assert_eq!(one.told(SUNDAY), "task: Milk, in Work, without a date");
        assert_eq!(parse_several("\n  \n".lines(), &list, SUNDAY, &known), None);
    }

    #[test]
    fn a_time_may_leave_the_minutes_out_on_one_side() {
        for (word, start, minutes) in [
            ("9:30-10", "09:30", 30),
            ("9-10:30", "09:00", 90),
            ("9-5pm", "09:00", 480),
            ("1-2pm", "13:00", 60),
            ("11-1pm", "11:00", 120),
            ("10-12pm", "10:00", 120),
            ("9-11am", "09:00", 120),
        ] {
            assert_eq!(span(word), Some((start.to_owned(), Some(minutes))), "{word}");
        }
        for word in ["9-10", "2026-12", "9:30-", "-10:00", "9:30-100", "A-10:00"] {
            assert_eq!(span(word), None, "{word}");
        }
        let bank = parse("9:30-10 Bank", date(2026, 12, 27), &Known::default()).unwrap();
        assert_eq!((bank.kind, bank.summary.as_str()), (CaptureKind::Event, "09:30 Bank, 30 min"));
    }

    #[test]
    fn a_day_in_words_takes_the_time_beside_it_and_leaves_ordinary_titles_whole() {
        for (input, title, day, time) in [
            ("Позвонить маме завтра в 9:30", "Позвонить маме", "2026-12-28", "09:30"),
            ("Встреча в пятницу в 15:00", "Встреча", "2027-01-01", "15:00"),
            ("Встреча 8 января в 15:00", "Встреча", "2027-01-08", "15:00"),
            ("Встреча в 15:00 в пятницу", "Встреча", "2027-01-01", "15:00"),
            ("Встреча во вторник во 15:00", "Встреча", "2026-12-29", "15:00"),
            ("Отчёт в эту пятницу", "Отчёт", "2027-01-01", ""),
            ("Call Anna day after tomorrow", "Call Anna", "2026-12-29", ""),
            ("Dinner sat 19:00", "Dinner", "2027-01-02", "19:00"),
            ("Dinner on sat", "Dinner", "2027-01-02", ""),
            ("Write the letter next week", "Write the letter", "2026-12-28", ""),
            ("Send the photos friday", "Send the photos", "2027-01-01", ""),
        ] {
            let fields = fields_of(input);
            let read = |name: &str| fields.get(name).and_then(|value| value.as_str()).unwrap_or_default();
            assert_eq!((read("text"), read("day"), read("time")), (title, day, time), "{input}");
        }
        for title in [
            "План на завтра",
            "Сделать отчёт за сегодня",
            "Plan for tomorrow",
            "Collect the news of today",
            "Sort photos last friday",
            "Отчёт за прошлую пятницу",
            "в пятницу",
            "Watch Black Friday",
            "Чёрная пятница",
            "Learn how cats sat",
            "Buy sun",
            "Изучить среда",
            "Read 1 may 1945",
            "Plan next week",
        ] {
            let fields = fields_of(title);
            assert_eq!((&fields["text"], &fields["day"]), (&title.into(), &"2026-12-27".into()), "{title}");
        }
    }
}
