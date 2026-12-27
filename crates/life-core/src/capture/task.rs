use super::{Capture, CaptureKind, Context, Known, KnownGoal, Line};
use crate::event::{Change, Fields};
use crate::fields;
use crate::money::capitalized;
use crate::schema::{MOST_MINUTES, is_clock_time, minutes_from_text, slug};
use crate::tasks::{INBOX, List, new_list};
use crate::text::length_text;
use crate::today::Priority;
use jiff::civil::Time;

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
    is_event: bool,
    is_top: bool,
}

impl<'a> Parts<'a> {
    fn read(line: &Line<'a>, known: &'a Known, is_subtask: bool) -> Self {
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
        let mut at = 0;
        while at < words.len() {
            at += parts.take(&words[at..], known, is_led_by_time);
        }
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

    fn take(&mut self, words: &[&'a str], known: &'a Known, is_led_by_time: bool) -> usize {
        let word = words[0];
        if self.place.is_none()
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
            if goal.is_some() {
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
        if self.time.is_none()
            && !is_led_by_time
            && word.eq_ignore_ascii_case("at")
            && let Some((time, minutes)) = words.get(1).and_then(|word| span(word))
        {
            self.time = Some(time);
            self.minutes = minutes.or(self.minutes);
            return 2;
        }
        self.words.push(word);
        1
    }
}

pub(super) fn task_or_event(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let mut parts = Parts::read(line, context.known, context.parent.is_some());
    if context.parent.is_some() {
        parts.place = None;
    }
    let text = parts.words.join(" ");
    if text.is_empty() {
        return None;
    }
    let mut fields: Fields = fields! { "text": text, "state": "open" };
    let mut when = None;
    if let Some(month) = line.month.as_ref().filter(|_| line.day.is_none()) {
        fields.extend(fields! { "month": month });
    } else if line.day.is_some() || parts.is_event || !(line.is_undated || context.parent.is_some()) {
        let day = line.day.unwrap_or(context.planned);
        fields.extend(fields! { "day": day });
        when = Some(day);
    }
    let mut told = vec![match (&parts.time, parts.minutes) {
        (Some(time), Some(minutes)) => format!("{time} {text}, {}", length_text(minutes)),
        (Some(time), None) => format!("{time} {text}"),
        (None, Some(minutes)) => format!("{text}, {}", length_text(minutes)),
        (None, None) => text,
    }];
    let kind = if parts.is_event { CaptureKind::Event } else { CaptureKind::Task };
    fields.extend(fields! { "type": kind.name() });
    if let Some(time) = &parts.time {
        fields.extend(fields! { "time": time });
    }
    if let Some(minutes) = parts.minutes {
        fields.extend(fields! { "minutes": minutes });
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
    if let (None, Some(month)) = (when, &line.month) {
        told.push(format!("in {month}"));
    } else if when.is_none() && context.parent.is_none() {
        told.push("without a date".to_owned());
    }
    if parts.is_top {
        fields.extend(fields! { "top": true });
    }
    let mut changes: Vec<Change> = parts.place.and_then(|place| place.change).into_iter().collect();
    changes.push(Change::create("entry", fields));
    Some(Capture { kind, summary: told.join(", "), when, changes })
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

fn tag(word: &str) -> Option<String> {
    let typed = word.strip_prefix('#')?;
    typed.contains(char::is_alphabetic).then(|| slug(typed))
}

fn priority(word: &str) -> Option<Priority> {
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

fn span(word: &str) -> Option<(String, Option<u32>)> {
    let Some((start, end)) = word.split_once(['-', '–']) else { return Some((clock_time(word)?, None)) };
    let (start, end) = (clock_time(start)?, clock_time(end)?);
    let minute = |time: &str| time.parse::<Time>().ok().map(minute_of);
    let minutes = (minute(&end)? + MOST_MINUTES - minute(&start)?) % MOST_MINUTES;
    Some((start, (minutes > 0).then_some(minutes)))
}

fn minute_of(time: Time) -> u32 {
    (i32::from(time.hour()) * 60 + i32::from(time.minute())) as u32
}

fn clock_time(word: &str) -> Option<String> {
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
    use super::super::{CaptureKind, parse, parse_subtask};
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
}
