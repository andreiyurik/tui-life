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
    let fine = days([(134.0, 84.0), (133.0, 83.0), (135.0, 82.0)]);
    assert!(fine.is_good && fine.next == "nothing now", "{fine:?}");
    let one = [measure("pressure-upper", "mmHg", 0, 150.0), measure("pressure-lower", "mmHg", 0, 95.0)];
    let one = Life::with(one.into()).health().told(PRESSURE);
    assert_eq!(one.next, "One reading says little. Measure for 7 days, morning and evening.");
    let very_high = days([(184.0, 121.0), (120.0, 78.0), (121.0, 79.0)]);
    assert!(very_high.next.starts_with("The last one was very high") && !very_high.is_good);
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
