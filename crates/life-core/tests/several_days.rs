use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use life_core::action::{change_this_one, finish_leftover, finish_or_reopen, move_this_one};
use life_core::arrange::{Arrangement, groups};
use life_core::capture::{self, Known, Target};
use life_core::complete::complete;
use life_core::event::Value;
use life_core::filter::Filter;
use life_core::remind::alerts;
use life_core::today::{Entry, EntryState};
use life_core::{Author, Change, Fields, Snapshot, Store, fields};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const MONDAY: Date = date(2026, 12, 28);
const WEDNESDAY: Date = date(2026, 12, 30);

struct Home {
    folder: TempDir,
    store: Store,
}

fn task(reference: &str, more: Fields) -> Change {
    let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
    fields.extend(more);
    Change::set("entry", reference, fields)
}

impl Home {
    fn with(changes: Vec<Change>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path(), "desktop").unwrap();
        let mut home = Self { folder, store };
        home.save(changes);
        home
    }

    fn trip() -> Self {
        Self::with(vec![task("trip", fields! { "day": MONDAY, "last_day": WEDNESDAY })])
    }

    fn save(&mut self, changes: Vec<Change>) {
        self.store.commit(Author::Me, changes).unwrap();
    }

    fn set(&mut self, fields: Fields) -> life_core::Result<Vec<String>> {
        self.store.commit(Author::Me, vec![Change::set("entry", "trip", fields)])
    }

    fn at(&self, today: Date) -> Snapshot {
        Snapshot::of(&self.store, today, today)
    }

    fn trip_at(&self, today: Date) -> Entry {
        self.at(today).tasks.find("trip").unwrap().clone()
    }

    fn days(&self) -> (Option<Date>, Option<Date>) {
        let trip = self.trip_at(TODAY);
        (trip.day, trip.last_day)
    }
}

#[test]
fn it_is_shown_on_each_of_its_days_and_is_late_only_after_the_last_one() {
    let home = Home::trip();
    for (today, is_shown, is_late) in [
        (TODAY, false, false),
        (MONDAY, true, false),
        (date(2026, 12, 29), true, false),
        (WEDNESDAY, true, false),
        (date(2026, 12, 31), false, true),
    ] {
        let snapshot = home.at(today);
        assert_eq!(snapshot.today.entries.len(), usize::from(is_shown), "{today}");
        assert_eq!(snapshot.journal.entries.len(), usize::from(is_shown), "{today}");
        assert_eq!(snapshot.calendar.on(today).len(), usize::from(is_shown), "{today}");
        assert_eq!(snapshot.today.leftovers.len(), usize::from(is_late), "{today}");
    }
}

#[test]
fn moving_it_keeps_its_length_whoever_moves_it() {
    let mut home = Home::trip();
    let friday = date(2027, 1, 1);
    home.save(move_this_one(&home.trip_at(TODAY), friday, TODAY));
    assert_eq!(home.days(), (Some(friday), Some(date(2027, 1, 3))));
    home.set(fields! { "day": MONDAY }).unwrap();
    assert_eq!(home.days(), (Some(MONDAY), Some(WEDNESDAY)));
    home.set(fields! { "day": MONDAY, "last_day": date(2026, 12, 29) }).unwrap();
    assert_eq!(home.days(), (Some(MONDAY), Some(date(2026, 12, 29))));
    home.store.undo(Author::Me).unwrap();
    assert_eq!(home.days(), (Some(MONDAY), Some(WEDNESDAY)), "one undo takes back both days");
    home.set(fields! { "day": Value::Null }).unwrap();
    assert_eq!(home.days(), (None, None), "without a date there is no last day");
}

#[test]
fn finishing_it_early_or_late_keeps_it_on_the_day_it_was_done() {
    let mut home = Home::trip();
    home.save(finish_or_reopen(&home.trip_at(TODAY), TODAY));
    assert_eq!(home.days(), (Some(TODAY), None));
    let mut home = Home::trip();
    home.save(finish_or_reopen(&home.trip_at(WEDNESDAY), WEDNESDAY));
    assert_eq!(home.days(), (Some(MONDAY), Some(WEDNESDAY)), "on one of its days it stays where it is");
    let mut home = Home::trip();
    let late = date(2027, 1, 5);
    home.save(finish_leftover(&home.trip_at(late), late));
    let trip = home.trip_at(late);
    assert_eq!((trip.day, trip.last_day, trip.state), (Some(late), None, EntryState::Done));
}

#[test]
fn filters_and_groups_know_that_it_goes_on() {
    let home = Home::trip();
    let tuesday = date(2026, 12, 29);
    let snapshot = home.at(tuesday);
    let group = |filter: Filter| {
        let arrangement = Arrangement::usual(&filter, &snapshot.tasks);
        let groups = groups(&snapshot.tasks, &filter, arrangement, tuesday);
        groups.iter().map(|group| group.title.clone()).collect::<Vec<_>>()
    };
    assert_eq!(group(Filter::Today), ["Today"]);
    assert_eq!(group(Filter::Tomorrow), ["Tomorrow"]);
    assert_eq!(group(Filter::NextDays), ["Today, 29 December"]);
    assert_eq!(group(Filter::All), ["Today"]);
}

#[test]
fn a_last_day_that_makes_no_sense_is_explained_and_not_saved() {
    let mut home = Home::trip();
    for (fields, problem) in [
        (fields! { "last_day": TODAY }, "must not be before"),
        (fields! { "last_day": date(2028, 6, 1) }, "more than a year"),
        (fields! { "repeat": "every week" }, "do not go together"),
        (fields! { "last_day": "soon" }, "last_day must be a day"),
    ] {
        let told = home.set(fields).unwrap_err().to_string();
        assert!(told.contains(problem), "{told}");
    }
    let told = home.store.commit(Author::Me, vec![task("other", fields! { "last_day": TODAY })]);
    assert!(told.unwrap_err().to_string().contains("needs a \"day\""));
    assert_eq!(home.days(), (Some(MONDAY), Some(WEDNESDAY)));
}

#[test]
fn two_devices_that_disagree_never_lose_the_task() {
    let mut home = Home::trip();
    let mut phone = Store::open(home.folder.path(), "phone").unwrap();
    home.set(fields! { "day": date(2027, 1, 10) }).unwrap();
    let mut shorter = fields! { "last_day": date(2026, 12, 29) };
    phone.commit(Author::Me, vec![Change::set("entry", "trip", shorter.clone())]).unwrap_err();
    shorter.extend(fields! { "day": MONDAY });
    phone.commit(Author::Me, vec![Change::set("entry", "trip", shorter)]).unwrap();
    home.store.refresh().unwrap();
    assert_eq!(home.days(), (Some(MONDAY), Some(date(2026, 12, 29))));
}

#[test]
fn a_broken_pair_of_days_reads_as_one_day_and_heals_with_the_next_change() {
    let mut home = Home::trip();
    let stamp = |text: &str| text.replace("DEVICE", "phone");
    let known =
        std::fs::read_dir(home.folder.path().join("events/desktop")).unwrap().next().unwrap().unwrap();
    let line = std::fs::read_to_string(known.path()).unwrap();
    let mut event: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
    event["fields"] = serde_json::json!({ "last_day": "2026-12-20" });
    let id = event["id"].as_str().unwrap().replace("desktop", &stamp("DEVICE"));
    event["id"] = Value::String(id);
    let phone = home.folder.path().join("events/phone");
    std::fs::create_dir_all(&phone).unwrap();
    std::fs::write(phone.join(known.file_name()), format!("{event}\n")).unwrap();
    home.store.refresh().unwrap();
    assert_eq!(home.days(), (Some(MONDAY), None));
    home.set(fields! { "state": "done" }).unwrap();
    assert!(!home.store.record("entry", "trip").unwrap().fields.contains_key("last_day"));
}

#[test]
fn one_date_of_something_that_repeats_can_take_several_days() {
    let mut home = Home::with(vec![Change::set(
        "entry",
        "camp",
        fields! { "type": "event", "text": "camp", "state": "open", "day": MONDAY, "repeat": "every month" },
    )]);
    let camp = home.at(MONDAY).journal.entries[0].clone();
    home.save(change_this_one(&camp, fields! { "last_day": WEDNESDAY }, MONDAY));
    assert_eq!(home.at(MONDAY).calendar.on(WEDNESDAY).len(), 1);
    assert_eq!(home.at(MONDAY).calendar.on(date(2027, 1, 28)).len(), 1);
    assert_eq!(home.at(MONDAY).calendar.on(date(2027, 1, 29)).len(), 0);
}

#[test]
fn it_reminds_once_before_its_first_day() {
    let folder = tempfile::tempdir().unwrap();
    let long_ago = || "2026-12-01T08:00:00Z".parse().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
    let fields = fields! {
        "type": "event", "text": "Trip", "state": "open", "day": MONDAY, "last_day": WEDNESDAY,
        "remind": ["09:00"],
    };
    store.commit(Author::Me, vec![Change::create("entry", fields)]).unwrap();
    let count =
        |day: Date, hour: i8| alerts(&store, &day.at(hour, 30, 0, 0).to_zoned(TimeZone::UTC).unwrap()).len();
    assert_eq!((count(TODAY, 9), count(MONDAY, 8), count(MONDAY, 9)), (0, 0, 1));
    assert_eq!((count(WEDNESDAY, 8), count(WEDNESDAY, 9)), (0, 0), "the second and third day stay quiet");
}

fn fields_of(line: &str, target: Option<&Target>) -> (Fields, String) {
    let known = Known::default();
    let capture = match target {
        Some(target) => capture::parse_into(line, target, TODAY, &known),
        None => capture::parse(line, TODAY, &known),
    }
    .unwrap();
    let told = capture.told(TODAY);
    let Some(Change::Set { fields, .. }) = capture.changes.into_iter().next_back() else { unreachable!() };
    (fields, told)
}

#[test]
fn the_first_and_the_last_day_are_typed_together() {
    for (line, first, last) in [
        ("Trip @mon..fri", "2026-12-28", Some("2027-01-01")),
        ("Trip @01-05..01-09", "2027-01-05", Some("2027-01-09")),
        ("Trip @fri..mon", "2027-01-01", Some("2027-01-04")),
        ("Trip @today..tomorrow", "2026-12-27", Some("2026-12-28")),
        ("Trip @2027-02-26..2027-03-02", "2027-02-26", Some("2027-03-02")),
        ("Trip @12-30..01-03", "2026-12-30", Some("2027-01-03")),
        ("Trip @tue..tue", "2026-12-29", None),
    ] {
        let (fields, _) = fields_of(line, None);
        let day = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
        assert_eq!((day("text"), day("day")), (Some("Trip".into()), Some(first.into())), "{line}");
        assert_eq!(day("last_day"), last.map(str::to_owned), "{line}");
    }
    for line in ["Trip @01-09..01-05", "Trip @mon..soon", "Trip mon..fri", "Trip @.."] {
        assert_eq!(fields_of(line, None).0["text"], line, "{line}");
    }
    assert_eq!(
        fields_of("Trip to Lviv @01-05..01-09", None).1,
        "task: Trip to Lviv, from Tuesday 5 January 2027 to Saturday 9 January 2027"
    );
    let (fields, told) = fields_of("Swim @mon..fri every week", None);
    assert!(!fields.contains_key("last_day") && told.contains("one day each time"), "{told}");
}

#[test]
fn a_last_day_is_offered_while_typing_on_both_layouts() {
    let offered = |input: &str| -> Vec<(String, String)> {
        let found = complete(input, TODAY, &Known::default()).suggestions.into_iter();
        found.map(|suggestion| (suggestion.text, suggestion.about)).collect()
    };
    let after = offered("Trip @mon..");
    assert_eq!(after[0], ("@mon..tue".to_owned(), "Mon 28 Dec to Tue 29 Dec, 2 days".to_owned()));
    assert_eq!(offered("Trip @mon..f")[0].0, "@mon..fri");
    assert_eq!(offered("Поездка \"ьщтююа")[0].0, "@mon..fri");
    assert_eq!(offered("Поездка \"01-05юю01-09")[0].0, "@01-05..01-09");
    assert!(offered("Trip @mon..fri").is_empty() && offered("Trip @soon..").is_empty());
}

#[test]
fn a_chosen_time_is_used_until_another_one_is_typed() {
    let target =
        Target { day: Some(MONDAY), time: Some("14:00".to_owned()), minutes: Some(45), ..Target::default() };
    let shown = |line: &str| {
        let (fields, _) = fields_of(line, Some(&target));
        let text = |name: &str| fields.get(name).map(|value| value.to_string().replace('"', ""));
        [text("day"), text("time"), text("minutes")].map(Option::unwrap_or_default)
    };
    assert_eq!(shown("Write"), ["2026-12-28", "14:00", "45"]);
    assert_eq!(shown("Write for 2h"), ["2026-12-28", "14:00", "120"]);
    assert_eq!(shown("Write at 9:00"), ["2026-12-28", "09:00", ""]);
    assert_eq!(shown("Write @fri"), ["2027-01-01", "", ""]);
    let days = Target { day: Some(MONDAY), last_day: Some(WEDNESDAY), ..Target::default() };
    assert_eq!(fields_of("Trip", Some(&days)).0["last_day"], "2026-12-30");
    assert!(!fields_of("Trip @fri", Some(&days)).0.contains_key("last_day"));
}

#[test]
fn only_an_event_that_goes_on_after_midnight_is_still_told_on_the_next_day() {
    let event = |reference: &str, time: &str, minutes: u32| {
        let more = fields! { "type": "event", "day": TODAY, "time": time, "minutes": minutes };
        task(reference, more)
    };
    let home = Home::with(vec![event("party", "22:00", 360), event("film", "20:00", 240)]);
    let told = |day: Date| {
        let today = Snapshot::of(&home.store, day, day).today;
        today.from_last_night.into_iter().map(|entry| entry.text).collect::<Vec<_>>()
    };
    assert_eq!(told(MONDAY), ["party"]);
    assert!(told(TODAY).is_empty() && told(WEDNESDAY).is_empty());
}
