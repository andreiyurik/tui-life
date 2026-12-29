use crate::event::Change;
use crate::fields;
use crate::store::Store;
use crate::vital::{
    Vital, WATCH_HRV, WATCH_MODERATE, WATCH_PULSE, WATCH_SLEEP, WATCH_SLEEP_END, WATCH_SLEEP_START,
    WATCH_STEPS, WATCH_STRENGTH, WATCH_VIGOROUS, WATCH_VO2MAX,
};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const SECONDS_OF_A_MINUTE: f64 = 60.0;
const FARTHEST_FROM_GREENWICH_IN_SECONDS: i64 = 14 * 3600;
const CLOCK_LETTERS: usize = 19;
const LONGEST_FORM_OF_A_TIME: usize = 29;
const STRENGTH_IN_A_NAME: &str = "strength";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Sleep,
    Endurance,
    Days,
    Hrv,
    Activities,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Changed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub first: Date,
    pub last: Date,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    values: BTreeMap<(&'static str, Date), f64>,
    activities: BTreeSet<u64>,
    pub skipped: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Activity {
    activity_id: Option<u64>,
    start_time_local: Option<String>,
    duration: Option<f64>,
    activity_type: Option<ActivityType>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivityType {
    type_key: Option<String>,
}

impl Kind {
    pub const ALL: [Self; 5] = [Self::Sleep, Self::Endurance, Self::Days, Self::Hrv, Self::Activities];

    pub fn title(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Endurance => "VO2max",
            Self::Days => "pulse, steps and minutes",
            Self::Hrv => "HRV",
            Self::Activities => "activities",
        }
    }
}

impl Span {
    fn holds(self, day: Date) -> bool {
        (self.first..=self.last).contains(&day)
    }
}

fn day_in(value: &Value, name: &str) -> Option<Date> {
    value.get(name)?.as_str()?.get(..10)?.parse().ok()
}

fn number_in(value: &Value, path: &[&str]) -> Result<Option<f64>, Changed> {
    let found = path.iter().try_fold(value, |value, name| value.get(name).filter(|value| !value.is_null()));
    found.map(|value| value.as_f64().ok_or(Changed)).transpose()
}

fn listed<'a>(answer: &'a Value, name: Option<&str>) -> Result<&'a [Value], Changed> {
    let list = match name {
        _ if answer.is_null() => return Ok(&[]),
        None => answer,
        Some(name) => match answer.get(name) {
            Some(list) => list,
            None if answer.as_object().is_some_and(serde_json::Map::is_empty) => return Ok(&[]),
            None => return Err(Changed),
        },
    };
    if list.is_null() { Ok(&[]) } else { list.as_array().map(Vec::as_slice).ok_or(Changed) }
}

fn local_clock(value: &Value) -> Option<DateTime> {
    match value {
        Value::Number(number) => {
            let moment = Timestamp::from_millisecond(number.as_i64()?).ok()?;
            Some(moment.to_zoned(TimeZone::UTC).datetime())
        }
        Value::String(text) => match text.parse::<i64>() {
            Ok(milliseconds) => local_clock(&Value::from(milliseconds)),
            Err(_) => text.get(..CLOCK_LETTERS)?.parse().ok(),
        },
        _ => None,
    }
}

fn from_midnight_of(day: Date, night: &Value, local: &str, greenwich: &str) -> Option<f64> {
    let clock = local_clock(night.get(local)?)?;
    let seconds_after =
        |moment: DateTime| moment.duration_since(day.to_datetime(jiff::civil::Time::midnight()));
    let there = night.get(greenwich).filter(|value| !value.is_null()).map(local_clock);
    if let Some(there) = there {
        let apart = clock.duration_since(there?).as_secs().abs();
        if apart > FARTHEST_FROM_GREENWICH_IN_SECONDS {
            return None;
        }
    }
    Some((seconds_after(clock).as_secs_f64() / SECONDS_OF_A_MINUTE).round())
}

impl Reading {
    pub fn read(&mut self, kind: Kind, answer: &Value, span: Span, today: Date) -> Result<usize, Changed> {
        match kind {
            Kind::Sleep => self.read_sleep(answer, span),
            Kind::Endurance => self.read_endurance(answer, span),
            Kind::Days => self.read_days(answer, span, today),
            Kind::Hrv => self.read_hrv(answer, span),
            Kind::Activities => self.read_activities(answer, span),
        }
    }

    fn put(&mut self, name: &'static str, day: Date, value: Option<f64>) -> bool {
        let Some(value) = value else { return true };
        let is_believable =
            Vital::named(name).is_some_and(|vital| (vital.least..=vital.most).contains(&value));
        if is_believable {
            self.values.insert((name, day), value);
        } else {
            self.skipped += 1;
        }
        is_believable
    }

    fn days_of(
        list: &[Value],
        span: Span,
        day_of: impl Fn(&Value) -> Option<Date>,
    ) -> Result<Vec<(Date, &Value)>, Changed> {
        let known: Vec<(Date, &Value)> = list.iter().filter_map(|one| Some((day_of(one)?, one))).collect();
        if known.is_empty() && !list.is_empty() {
            return Err(Changed);
        }
        Ok(known.into_iter().filter(|(day, _)| span.holds(*day)).collect())
    }

    fn read_sleep(&mut self, answer: &Value, span: Span) -> Result<usize, Changed> {
        let list = listed(answer, None)?;
        for (day, night) in Self::days_of(list, span, |night| day_in(night, "calendarDate"))? {
            let seconds = number_in(night, &["sleepTimeSeconds"])?.filter(|seconds| *seconds > 0.0);
            let Some(seconds) = seconds else { continue };
            if !self.put(WATCH_SLEEP, day, Some((seconds / SECONDS_OF_A_MINUTE).round())) {
                continue;
            }
            let start = from_midnight_of(day, night, "sleepStartTimestampLocal", "sleepStartTimestampGMT");
            let end = from_midnight_of(day, night, "sleepEndTimestampLocal", "sleepEndTimestampGMT");
            match start.zip(end) {
                Some((start, end)) if start < end => {
                    self.put(WATCH_SLEEP_START, day, Some(start));
                    self.put(WATCH_SLEEP_END, day, Some(end));
                }
                _ => self.skipped += 1,
            }
        }
        Ok(list.len())
    }

    fn read_endurance(&mut self, answer: &Value, span: Span) -> Result<usize, Changed> {
        let list = listed(answer, None)?;
        let has_a_kind = |one: &Value| one.as_object().is_some_and(|one| !one.is_empty());
        if !list.iter().all(has_a_kind) {
            return Err(Changed);
        }
        let running: Vec<Value> =
            list.iter().filter_map(|one| one.get("generic")).filter(|one| !one.is_null()).cloned().collect();
        for (day, value) in Self::days_of(&running, span, |one| day_in(one, "calendarDate"))? {
            let precise = number_in(value, &["vo2MaxPreciseValue"])?;
            let value = precise.or(number_in(value, &["vo2MaxValue"])?);
            self.put(WATCH_VO2MAX, day, value.map(|value| (value * 10.0).round() / 10.0));
        }
        Ok(list.len())
    }

    fn read_days(&mut self, answer: &Value, span: Span, today: Date) -> Result<usize, Changed> {
        let list = listed(answer, Some("data"))?;
        for (day, whole) in Self::days_of(list, span, |one| day_in(one, "calendarDate"))? {
            let resting = number_in(whole, &["heartRate", "restingValue"])?;
            let lowest = number_in(whole, &["heartRate", "minValue"])?;
            self.put(WATCH_PULSE, day, resting.filter(|resting| Some(*resting) != lowest));
            if day < today {
                self.put(WATCH_STEPS, day, number_in(whole, &["movement", "steps", "value"])?);
                self.put(WATCH_MODERATE, day, number_in(whole, &["intensityMinutes", "moderate"])?);
                self.put(WATCH_VIGOROUS, day, number_in(whole, &["intensityMinutes", "vigorous"])?);
            }
        }
        Ok(list.len())
    }

    fn read_hrv(&mut self, answer: &Value, span: Span) -> Result<usize, Changed> {
        let list = listed(answer, Some("hrvSummaries"))?;
        for (day, night) in Self::days_of(list, span, |one| day_in(one, "calendarDate"))? {
            self.put(WATCH_HRV, day, number_in(night, &["lastNightAvg"])?);
        }
        Ok(list.len())
    }

    fn read_activities(&mut self, answer: &Value, span: Span) -> Result<usize, Changed> {
        let list = answer.as_array().ok_or(Changed)?;
        for one in list {
            let one = Activity::deserialize(one).map_err(|_| Changed)?;
            let typed = one.activity_type.and_then(|kind| kind.type_key).ok_or(Changed)?;
            let day = one.start_time_local.as_deref().and_then(|start| start.get(..10)?.parse().ok());
            let day: Date = day.ok_or(Changed)?;
            let is_new = one.activity_id.is_none_or(|id| self.activities.insert(id));
            if typed.contains(STRENGTH_IN_A_NAME) && is_new && span.holds(day) {
                let seconds = one.duration.filter(|seconds| *seconds > 0.0).unwrap_or_default();
                *self.values.entry((WATCH_STRENGTH, day)).or_default() += seconds;
            }
        }
        Ok(list.len())
    }

    pub fn changes(mut self, store: &Store, kinds: &[Kind], span: Span) -> Vec<Change> {
        let saved = |name: &str, day: Date| {
            store.record("measure", &format!("{name}/{day}"))?.fields.get("value")?.as_f64()
        };
        let vital = Vital::named(WATCH_STRENGTH).expect("the table has the strength of the watch");
        for ((name, _), seconds) in &mut self.values {
            if *name == WATCH_STRENGTH {
                *seconds = (*seconds / SECONDS_OF_A_MINUTE).round().min(vital.most);
            }
        }
        if kinds.contains(&Kind::Activities) {
            for day in span.first.series(jiff::ToSpan::days(1)).take_while(|day| *day <= span.last) {
                if saved(WATCH_STRENGTH, day).is_some_and(|minutes| minutes > 0.0) {
                    self.values.entry((WATCH_STRENGTH, day)).or_insert(0.0);
                }
            }
        }
        let is_new = |((name, day), value): &((&str, Date), f64)| saved(name, *day) != Some(*value);
        let change = |((name, day), value): ((&str, Date), f64)| {
            let unit = Vital::named(name).map_or("", |vital| vital.unit);
            Change::create("measure", fields! { "name": name, "day": day, "value": value, "unit": unit })
        };
        self.values.into_iter().filter(is_new).map(change).collect()
    }
}

pub fn names_and_types(answer: &Value) -> Vec<String> {
    let mut told = BTreeSet::new();
    look_into(answer, String::new(), &mut told);
    told.into_iter().collect()
}

fn look_into(value: &Value, path: String, told: &mut BTreeSet<String>) {
    let kind = match value {
        Value::Array(list) if !list.is_empty() => {
            return list.iter().for_each(|one| look_into(one, format!("{path}[]"), told));
        }
        Value::Object(fields) => {
            return fields.iter().for_each(|(name, value)| look_into(value, format!("{path}.{name}"), told));
        }
        Value::Array(_) => "empty list".to_owned(),
        Value::Null => "null".to_owned(),
        Value::Bool(_) => "yes or no".to_owned(),
        Value::Number(number) if number.is_f64() => "number with a point".to_owned(),
        Value::Number(_) => "whole number".to_owned(),
        Value::String(text) => form_of_text(text),
    };
    told.insert(if path.is_empty() { kind } else { format!("{path}: {kind}") });
}

fn form_of_text(text: &str) -> String {
    let hidden = text.chars().map(|letter| if letter.is_ascii_digit() { '0' } else { letter });
    let form: String = hidden.take(LONGEST_FORM_OF_A_TIME).collect();
    let is_a_time = form.starts_with("0000-00-00") && form.chars().all(|letter| "0-:T Z.+".contains(letter));
    if is_a_time { format!("text like {form}") } else { "text".to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Author;
    use crate::store::device_of_the_watch;
    use jiff::civil::date;
    use serde_json::json;

    const TODAY: Date = date(2026, 12, 29);
    const SPAN: Span = Span { first: date(2026, 12, 16), last: TODAY };

    fn read(kind: Kind, answer: &Value) -> Reading {
        let mut reading = Reading::default();
        reading.read(kind, answer, SPAN, TODAY).unwrap();
        reading
    }

    fn values(kind: Kind, answer: &Value) -> Vec<(String, f64)> {
        let values = read(kind, answer).values;
        values.into_iter().map(|((name, day), value)| (format!("{name}/{day}"), value)).collect()
    }

    fn night(start: &Value, end: &Value, there: &Value) -> Value {
        json!([{
            "calendarDate": "2026-12-29", "sleepTimeSeconds": 25800,
            "sleepStartTimestampLocal": start, "sleepEndTimestampLocal": end, "sleepStartTimestampGMT": there,
        }])
    }

    #[test]
    fn both_forms_of_a_time_are_read_and_the_night_belongs_to_the_day_of_waking() {
        let wanted = [
            ("watch-sleep/2026-12-29".to_owned(), 430.0),
            ("watch-sleep-end/2026-12-29".to_owned(), 425.0),
            ("watch-sleep-start/2026-12-29".to_owned(), -35.0),
        ];
        let of = |text: &str| text.parse::<Timestamp>().unwrap().as_millisecond();
        let numbers = night(
            &json!(of("2026-12-28T23:25:00Z")),
            &json!(of("2026-12-29T07:05:00Z")),
            &json!(of("2026-12-28T22:25:00Z")),
        );
        let texts = night(
            &json!("2026-12-28T23:25:00.0"),
            &json!("2026-12-29T07:05:00.0"),
            &json!("2026-12-28T22:25:00.0"),
        );
        let with_a_zone =
            night(&json!("2026-12-28T23:25:00+13:00"), &json!("2026-12-29 07:05:00"), &Value::Null);
        for answer in [numbers, texts, with_a_zone] {
            assert_eq!(values(Kind::Sleep, &answer), wanted, "{answer}");
        }
    }

    #[test]
    fn a_night_with_times_that_cannot_be_keeps_only_its_length() {
        let far = night(
            &json!("2026-12-28T23:25:00"),
            &json!("2026-12-29T07:05:00"),
            &json!("2026-12-26T22:25:00"),
        );
        let reading = read(Kind::Sleep, &far);
        assert_eq!((reading.values.len(), reading.skipped), (1, 1));
    }

    #[test]
    fn a_resting_pulse_equal_to_the_lowest_is_skipped_and_an_unfinished_day_has_no_steps() {
        let day = |day: &str, resting: i32, lowest: i32| {
            json!({
                "calendarDate": day, "source": "garmin",
                "heartRate": { "restingValue": resting, "minValue": lowest },
                "movement": { "steps": { "value": 8400, "goal": 9000 } },
                "intensityMinutes": { "moderate": 20, "vigorous": 5, "goal": 150 },
            })
        };
        let answer = json!({ "data": [day("2026-12-27", 48, 48), day("2026-12-28", 52, 47), day("2026-12-29", 51, 46)] });
        let names: Vec<String> = values(Kind::Days, &answer).into_iter().map(|(name, _)| name).collect();
        assert!(!names.contains(&"watch-pulse/2026-12-27".to_owned()));
        assert!(names.contains(&"watch-steps/2026-12-28".to_owned()));
        let of_today: Vec<&String> = names.iter().filter(|name| name.ends_with("2026-12-29")).collect();
        assert_eq!(of_today, ["watch-pulse/2026-12-29"]);
    }

    fn activity(id: u64, start: &str, seconds: f64, kind: &str) -> Value {
        json!({
            "activityId": id, "activityName": "Secret gym", "locationName": "Home street",
            "startTimeLocal": start, "duration": seconds, "activityType": { "typeKey": kind, "typeId": 13 },
        })
    }

    #[test]
    fn strength_is_the_sum_of_a_day_and_the_same_activity_counts_once() {
        let answer = json!([
            activity(1, "2026-12-28 17:01:18", 1500.0, "strength_training"),
            activity(2, "2026-12-28 23:50:00", 900.4, "strength_training"),
            activity(2, "2026-12-28 23:50:00", 900.4, "strength_training"),
            activity(3, "2026-12-28 07:00:00", 3000.0, "running"),
        ]);
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path(), "desktop").unwrap();
        let changes = read(Kind::Activities, &answer).changes(&store, &[Kind::Activities], SPAN);
        let [Change::Set { fields, .. }] = changes.as_slice() else { panic!("{changes:?}") };
        assert_eq!((fields["name"].as_str(), fields["value"].as_f64()), (Some(WATCH_STRENGTH), Some(40.0)));
        let told = format!("{changes:?}");
        assert!(!told.contains("gym") && !told.contains("street"));
    }

    #[test]
    fn fetching_twice_writes_nothing_new_and_a_deleted_activity_lowers_its_day() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), &device_of_the_watch("desktop")).unwrap();
        let one = activity(1, "2026-12-28 17:01:18", 2400.0, "strength_training");
        let two = activity(2, "2026-12-28 19:01:18", 600.0, "strength_training");
        let of = |list: Value, store: &Store| {
            read(Kind::Activities, &list).changes(store, &[Kind::Activities], SPAN)
        };
        let changes = of(json!([one, two]), &store);
        store.commit(Author::Me, changes).unwrap();
        assert!(of(json!([one, two]), &store).is_empty());
        for (list, left) in [(json!([one]), 40.0), (json!([]), 0.0)] {
            let changes = of(list, &store);
            store.commit(Author::Me, changes).unwrap();
            let record = store.record("measure", "watch-strength/2026-12-28").unwrap();
            assert_eq!(record.fields["value"].as_f64(), Some(left));
        }
        assert!(of(json!([]), &store).is_empty());
    }

    #[test]
    fn an_empty_answer_is_no_change_and_another_form_is_told() {
        for (kind, empty) in [
            (Kind::Sleep, json!([])),
            (Kind::Sleep, json!([{ "calendarDate": "2026-12-28", "sleepTimeSeconds": null }])),
            (Kind::Endurance, json!([{ "generic": null, "cycling": null }])),
            (Kind::Days, json!({ "data": [] })),
            (Kind::Hrv, json!({})),
            (Kind::Hrv, Value::Null),
            (Kind::Activities, json!([])),
        ] {
            assert!(values(kind, &empty).is_empty(), "{kind:?} {empty}");
        }
        for (kind, other) in [
            (Kind::Sleep, json!({ "nights": [] })),
            (Kind::Sleep, json!([{ "date": "2026-12-28" }])),
            (Kind::Sleep, json!([{ "calendarDate": "2026-12-28", "sleepTimeSeconds": "7 hours" }])),
            (Kind::Days, json!([])),
            (Kind::Hrv, json!({ "list": [] })),
            (Kind::Activities, json!([{ "duration": 5 }])),
            (Kind::Activities, Value::Null),
        ] {
            let read = Reading::default().read(kind, &other, SPAN, TODAY);
            assert_eq!(read, Err(Changed), "{kind:?} {other}");
        }
    }

    #[test]
    fn vo2max_keeps_one_decimal_and_a_value_hard_to_believe_is_skipped() {
        let of = |day: &str, precise: Value, value: Value| json!({ "generic": { "calendarDate": day, "vo2MaxPreciseValue": precise, "vo2MaxValue": value } });
        let answer = json!([
            of("2026-12-26", json!(42.84), json!(43)),
            of("2026-12-27", Value::Null, json!(43)),
            of("2026-12-28", json!(430.0), json!(430)),
            of("2026-11-01", json!(41.0), json!(41)),
        ]);
        let reading = read(Kind::Endurance, &answer);
        assert_eq!(reading.values.values().copied().collect::<Vec<_>>(), [42.8, 43.0]);
        assert_eq!(reading.skipped, 1);
    }

    #[test]
    fn a_check_tells_names_and_types_and_no_value() {
        let answer =
            json!([{ "calendarDate": "2026-12-28", "sleepTimeSeconds": 25811, "note": "bad dream" }]);
        let told = names_and_types(&answer);
        assert_eq!(
            told,
            ["[].calendarDate: text like 0000-00-00", "[].note: text", "[].sleepTimeSeconds: whole number"]
        );
    }

    #[test]
    fn an_import_is_not_what_undo_takes_back_and_no_day_of_writing() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let typed = fields! { "name": "sleep", "day": "2026-12-29", "value": 400, "unit": "min" };
        store.commit(Author::Me, vec![Change::create("measure", typed)]).unwrap();
        let days = store.saved_by_day();
        let mut watch = Store::open(folder.path(), &device_of_the_watch("desktop")).unwrap();
        let night = night(&Value::Null, &Value::Null, &Value::Null);
        let changes = read(Kind::Sleep, &night).changes(&watch, &[Kind::Sleep], SPAN);
        watch.commit(Author::Me, changes).unwrap();
        store.refresh().unwrap();
        assert!(store.record("measure", "watch-sleep/2026-12-29").is_some());
        assert_eq!(store.saved_by_day(), days);
        let undone = store.undo(Author::Me).unwrap().unwrap();
        assert_eq!(undone.reference, "sleep/2026-12-29");
        assert!(store.record("measure", "watch-sleep/2026-12-29").is_some());
    }
}
