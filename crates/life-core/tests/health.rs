use jiff::ToSpan;
use jiff::civil::{Date, date};
use life_core::health::Health;
use life_core::tracked::{own, shown};
use life_core::vital::{BODY_FAT, GARMIN, PRESSURE, SLEEP, WAIST, WEIGHT};
use life_core::{Author, Change, Snapshot, Store, fields};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 29);

fn ago(days: i64) -> Date {
    TODAY.saturating_sub(days.days())
}

fn measure(name: &str, unit: &str, back: i64, value: f64) -> Change {
    Change::create("measure", fields! { "name": name, "unit": unit, "day": ago(back), "value": value })
}

struct Life {
    store: Store,
    _folder: TempDir,
}

impl Life {
    fn with(changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, changes).unwrap();
        Self { store, _folder: folder }
    }

    fn save(&mut self, change: Change) {
        self.store.commit(Author::Me, vec![change]).unwrap();
        assert!(self.store.issues().is_empty(), "{:?}", self.store.issues());
    }

    fn health(&self) -> Health {
        Snapshot::of(&self.store, TODAY, TODAY).health
    }
}

#[test]
fn body_fat_of_the_scale_and_of_the_tape_are_never_one_line() {
    let mut life = Life::with(vec![
        measure("height", "cm", 90, 181.0),
        measure("waist", "cm", 60, 96.0),
        measure("neck", "cm", 60, 39.0),
        measure("waist", "cm", 5, 90.0),
        measure("neck", "cm", 5, 38.5),
        Change::create("setting", fields! { "name": "sex", "value": "male" }),
    ]);
    let of_the_tape = life.health();
    assert!(of_the_tape.body_fat_is_calculated);
    let told = of_the_tape.told(BODY_FAT);
    assert!(told.value.starts_with("about ") && !told.value.contains('.'), "{told:?}");
    assert_eq!(told.under, "from the tape");
    life.save(measure(BODY_FAT, "%", 1, 27.4));
    let of_the_scale = life.health();
    let points = of_the_scale.body_fat.as_ref().unwrap().points.clone();
    assert_eq!(points, [(ago(1), 27.4)]);
    let told = of_the_scale.told(BODY_FAT);
    assert_eq!(told.value, "27.4 %");
    assert!(told.under.starts_with("tape about") && told.next.contains("another way to measure"), "{told:?}");
}

#[test]
fn a_typed_value_stands_for_its_day_and_the_watch_value_stays() {
    let mut life =
        Life::with(vec![measure("watch-sleep", "min", 1, 300.0), measure("watch-sleep", "min", 2, 480.0)]);
    assert_eq!(life.health().told(SLEEP).value, "6h 30m");
    life.save(measure("sleep", "min", 1, 420.0));
    assert_eq!(life.health().told(SLEEP).value, "7h 30m");
    let kept = life.store.record("measure", &format!("watch-sleep/{}", ago(1))).unwrap();
    assert_eq!(kept.fields["value"].as_f64(), Some(300.0));
    life.save(Change::drop("measure", format!("sleep/{}", ago(1))));
    assert_eq!(life.health().told(SLEEP).value, "6h 30m");
}

#[test]
fn a_measure_with_values_is_shown_until_it_is_hidden_and_hiding_keeps_its_values() {
    let mut life = Life::with(vec![measure("neck", "cm", 3, 38.0)]);
    let health = life.health();
    assert!(health.is_shown("neck") && health.is_shown(WAIST) && health.is_shown(WEIGHT));
    assert!(!health.is_shown("thigh") && !health.is_shown("muscle"));
    life.save(shown("neck", false));
    let health = life.health();
    assert!(!health.is_shown("neck") && health.has_values("neck"));
    assert_eq!(health.measure("neck").unwrap().value, 38.0);
    life.save(shown("neck", true));
    assert!(life.health().is_shown("neck"));
    life.save(shown("thigh", true));
    assert!(life.health().is_shown("thigh"));
}

#[test]
fn an_own_measure_has_its_title_and_unit_and_hiding_garmin_makes_no_own_measure() {
    let mut life = Life::with(vec![own("grip", "Grip", "kg"), measure("grip", "kg", 1, 48.0)]);
    life.save(shown(GARMIN, false));
    let health = life.health();
    let names: Vec<_> = health.wellbeing.tracked.own().into_iter().map(|own| (own.name, own.unit)).collect();
    assert_eq!(names, [("grip".to_owned(), "kg".to_owned())]);
    assert_eq!(health.told("grip").value, "48 kg");
    assert!(health.wellbeing.tracked.is_hidden(GARMIN));
}

#[test]
fn an_average_from_135_85_sends_to_a_doctor_without_a_diagnosis() {
    let days = |values: [(f64, f64); 3]| {
        let of = |(back, (upper, lower)): (i64, (f64, f64))| {
            [measure("pressure-upper", "mmHg", back, upper), measure("pressure-lower", "mmHg", back, lower)]
        };
        Life::with((1..).zip(values).flat_map(of).collect()).health().told(PRESSURE)
    };
    let high = days([(140.0, 88.0), (138.0, 87.0), (136.0, 86.0)]);
    assert_eq!(high.next, "Your average at home is 138/87. From 135/85 on, show it to a doctor.");
    let only_the_lower = days([(120.0, 86.0), (121.0, 85.0), (119.0, 85.0)]);
    assert!(only_the_lower.next.contains("show it to a doctor") && !only_the_lower.is_good);
    let near = days([(134.0, 84.0), (133.0, 83.0), (135.0, 82.0)]);
    assert_eq!((near.is_good, near.next.as_str()), (true, "close to 135/85: go on, morning and evening"));
    let fine = days([(121.0, 78.0), (120.0, 77.0), (122.0, 79.0)]);
    assert!(fine.is_good && fine.next == "reached. Nothing to do today", "{fine:?}");
    let one = [measure("pressure-upper", "mmHg", 0, 150.0), measure("pressure-lower", "mmHg", 0, 95.0)];
    let one = Life::with(one.into()).health().told(PRESSURE);
    assert_eq!(one.next, "One reading says little. Measure for 7 days, morning and evening.");
    let very_high = days([(184.0, 121.0), (120.0, 78.0), (121.0, 79.0)]);
    assert!(very_high.next.contains("show it to a doctor") && !very_high.is_good, "{very_high:?}");
    for told in [very_high, high, only_the_lower, fine, one] {
        let all = format!("{told:?}").to_lowercase();
        assert!(!all.contains("hypertension") && !all.contains("you have"), "{all}");
    }
}

#[test]
fn an_older_life_reads_every_measure_without_a_problem() {
    let old =
        [("weight", "lb", 180.0), ("waist", "in", 34.0), ("strength", "sessions", 3.0), ("sleep", "h", 7.5)];
    let old = old.into_iter().map(|(name, unit, value)| measure(name, unit, 2, value));
    let life = Life::with(old.collect());
    assert!(life.store.issues().is_empty(), "{:?}", life.store.issues());
    let health = life.health();
    assert_eq!(health.told(WEIGHT).value, "180 lb");
    for name in [SLEEP, "strength", WAIST, "endurance", PRESSURE, "pulse", "steps", "hrv"] {
        let _ = health.told(name);
    }
}

fn pressure(back: i64, readings: &[(f64, f64)]) -> Vec<Change> {
    let one = |name: &str, all: Vec<f64>| {
        let mean = (all.iter().sum::<f64>() / all.len() as f64).round();
        let day = ago(back);
        let fields =
            fields! { "name": name, "unit": "mmHg", "day": day, "value": mean, "readings": all.clone() };
        Change::create("measure", fields)
    };
    vec![
        one("pressure-upper", readings.iter().map(|one| one.0).collect()),
        one("pressure-lower", readings.iter().map(|one| one.1).collect()),
    ]
}

#[test]
fn a_very_high_reading_of_today_stands_until_a_later_one_is_lower_or_the_day_is_over() {
    let calm = [(1, vec![(120.0, 78.0)]), (2, vec![(121.0, 79.0)]), (3, vec![(119.0, 77.0)])];
    let calm: Vec<Change> = calm.iter().flat_map(|(back, all)| pressure(*back, all)).collect();
    let mut life = Life::with(calm);
    assert!(life.health().told(PRESSURE).is_good);
    for change in pressure(0, &[(118.0, 76.0), (184.0, 121.0)]) {
        life.save(change);
    }
    let told = life.health().told(PRESSURE);
    assert_eq!(
        (told.value.as_str(), told.under.as_str(), told.is_good),
        ("184/121", "very high today", false)
    );
    assert!(told.next.contains("minute") && told.next.contains("doctor"), "{told:?}");
    for change in pressure(0, &[(118.0, 76.0), (184.0, 121.0), (128.0, 82.0)]) {
        life.save(change);
    }
    let told = life.health().told(PRESSURE);
    assert!(told.here.contains("highest today 184/121") && !told.is_good, "{told:?}");
    assert!(told.next.starts_with("the last one is lower. 184/121 came before it"), "{told:?}");
    let tomorrow = Snapshot::of(&life.store, TODAY.tomorrow().unwrap(), TODAY).health.told(PRESSURE);
    assert!(tomorrow.under == "7-day mean" && !tomorrow.next.contains("184/121"), "{tomorrow:?}");
}

#[test]
fn morning_and_evening_both_count_in_the_mean_of_seven_days() {
    let days = (0..3).flat_map(|back| pressure(back, &[(120.0, 70.0), (140.0, 80.0)])).collect();
    let told = Life::with(days).health().told(PRESSURE);
    assert_eq!(told.value, "130/75");
    assert!(told.here.contains("the mean of 6 readings on 3 days"), "{told:?}");
}

#[test]
fn readings_that_do_not_match_the_value_are_ignored() {
    let mut changes = pressure(0, &[(120.0, 70.0), (140.0, 80.0)]);
    changes.extend([
        Change::set("measure", format!("pressure-upper/{TODAY}"), fields! { "value": 125.0 }),
        Change::set("measure", format!("pressure-lower/{TODAY}"), fields! { "value": 81.0 }),
    ]);
    assert_eq!(Life::with(changes).health().told(PRESSURE).value, "125/81");
}

#[test]
fn the_next_step_follows_the_numbers() {
    let aim =
        |value: f64| Change::create("target", fields! { "name": "weight", "value": value, "unit": "kg" });
    let next = |changes: Vec<Change>| Life::with(changes).health().told(WEIGHT);
    let weights = |last: f64| vec![measure("weight", "kg", 20, 84.0), measure("weight", "kg", 0, last)];
    let no_aim = next(weights(83.0));
    assert!(no_aim.next.starts_with("T sets a target") && !no_aim.is_good, "{no_aim:?}");
    let far = next([weights(83.0), vec![aim(78.0)]].concat());
    let near = next([weights(78.4), vec![aim(78.0)]].concat());
    let reached = next([weights(78.0), vec![aim(78.0)]].concat());
    assert!(reached.is_good && !far.is_good && !near.is_good, "{far:?}\n{near:?}\n{reached:?}");
    assert!(far.next != near.next && near.next != reached.next && far.next != reached.next);
    let long_ago = next(vec![measure("weight", "kg", 40, 83.0), aim(78.0)]);
    assert!(long_ago.next.contains("40 days ago"), "{long_ago:?}");
}

#[test]
fn the_words_of_sleep_are_true_for_what_was_typed() {
    let hours = Life::with((0..5).map(|back| measure("sleep", "min", back, 430.0)).collect());
    let told = format!("{:?}", hours.health().told(SLEEP));
    assert!(!told.contains("bedtime") || told.contains("times"), "{told}");
    let nights = (0..5).flat_map(|back| {
        let start = [1410.0, 1430.0, 1400.0, 1425.0, 1390.0][back as usize];
        [
            measure("sleep", "min", back, 430.0),
            measure("sleep-start", "min", back, start),
            measure("sleep-end", "min", back, 400.0),
        ]
    });
    let told = Life::with(nights.collect()).health().told(SLEEP);
    assert!(format!("{told:?}").contains("bedtime"), "{told:?}");
}

fn nights(starts: &[f64], length: f64) -> Life {
    let all = starts.iter().zip(0..).flat_map(|(start, back)| {
        [
            measure("sleep", "min", back, length),
            measure("sleep-start", "min", back, *start),
            measure("sleep-end", "min", back, start + length),
        ]
    });
    Life::with(all.collect())
}

#[test]
fn wild_nights_are_never_called_even() {
    let wild = nights(&[-30.0, -30.0, 120.0, -120.0, -30.0], 490.0).health().told(SLEEP);
    assert_eq!(wild.under, "bedtime ±48m");
    let one_of_ten = [-30.0, -30.0, -30.0, -30.0, 240.0, -30.0, -30.0, -30.0, -30.0, -30.0];
    let hidden = nights(&one_of_ten, 490.0).health().told(SLEEP);
    assert!(hidden.here.contains("1 night over an hour off"), "{hidden:?}");
    for told in [wild, hidden] {
        assert!(!told.is_good && told.next == "the same hour tonight, about 23:30", "{told:?}");
    }
    let even = nights(&[-30.0, -20.0, -40.0, -30.0, -30.0], 490.0).health().told(SLEEP);
    assert!(even.is_good && even.next.contains("keep it: to bed about 23:30"), "{even:?}");
}

#[test]
fn seven_hours_in_bed_are_not_seven_hours_of_sleep() {
    for length in [405.0, 427.0, 479.0] {
        let told = nights(&[-30.0; 5], length).health().told(SLEEP);
        assert!(!told.is_good && !told.next.contains("reached") && !told.next.contains("keep"), "{told:?}");
        assert!(!told.next.contains("only"), "{told:?}");
    }
    let enough = nights(&[-30.0; 5], 480.0).health().told(SLEEP);
    assert!(enough.is_good && !enough.next.contains("reached"), "{enough:?}");
    let typed = Life::with((0..5).map(|back| measure("sleep", "min", back, 427.0)).collect());
    assert!(typed.health().told(SLEEP).is_good);
}
