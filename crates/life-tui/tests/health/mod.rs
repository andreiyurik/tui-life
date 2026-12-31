use super::*;
use life_core::health::MeasureNow;
use life_tui::body::{Asks, Place, Typed};
use life_tui::theme::Rgb;

const WINDOWS: [(u16, u16); 3] = [(80, 24), (130, 40), (200, 55)];
const ODD_WINDOWS: [(u16, u16); 8] =
    [(40, 12), (100, 9), (118, 30), (300, 80), (30, 14), (80, 18), (62, 40), (24, 8)];

fn row(place: Place) -> RowId {
    RowId::Measure(place.name().to_owned())
}

fn ask(place: Place, asks: Asks) -> Hit {
    Hit::Ask(Typed { place, asks })
}

fn measured(name: &str, day: Date, value: f64) -> Change {
    let unit = Place::named(name).unwrap().usual_unit();
    Change::set(
        "measure",
        format!("{name}/{day}"),
        fields! { "name": name, "day": day, "value": value, "unit": unit },
    )
}

fn wanted(name: &str, value: f64) -> Change {
    let unit = Place::named(name).unwrap().usual_unit();
    Change::set("target", name, fields! { "name": name, "value": value, "unit": unit })
}

fn ago(days: i64) -> Date {
    TODAY.saturating_sub(days.days())
}

fn years_of_values() -> Vec<Change> {
    let weights = (0..157).map(|week| measured("weight", ago(week * 7), 78.4 + week as f64 / 10.0));
    let tape = (0..78).flat_map(|round| {
        [("waist", 85.0), ("neck", 38.0), ("hips", 98.0)]
            .map(|(name, from)| measured(name, ago(round * 14), from + round as f64 / 5.0))
    });
    weights.chain(tape).chain([wanted("weight", 78.0)]).collect()
}

impl Stage {
    fn with_body(size: (u16, u16), changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        if !changes.is_empty() {
            store.commit(Author::Me, changes).unwrap();
        }
        Self::with(folder, store, size, Page::Health, false)
    }

    fn typed(&self) -> Option<Typed> {
        self.ui.screen().with(|screen| screen.health.typed)
    }

    fn measure_of(&self, place: Place) -> Option<MeasureNow> {
        self.saved().health.measure(place.name()).cloned()
    }

    fn value_of(&self, place: Place) -> Option<f64> {
        self.measure_of(place).map(|measure| measure.value)
    }

    fn target_of(&self, place: Place) -> Option<f64> {
        self.measure_of(place)?.target
    }
}

fn on_the_body() -> impl Iterator<Item = (Place, bool)> {
    let front = Place::IN_FRONT.into_iter().chain(Place::PLATES).chain([Place::Neck, Place::Ldl]);
    front.map(|place| (place, false)).chain(Place::ON_THE_TAPE.map(|place| (place, true)))
}

#[test]
fn a_click_on_a_label_or_on_the_body_selects_and_a_second_one_opens_the_field() {
    for size in WINDOWS {
        for (place, is_shape) in on_the_body() {
            let stage = Stage::new(size.0, size.1, Page::Health, true);
            if is_shape {
                stage.press(&["S"]);
            }
            let before = stage.saved();
            let other = if place == Place::Waist { Place::Weight } else { Place::Waist };
            stage.select(row(other));
            let spots: Vec<(u16, u16)> = (0..size.1)
                .flat_map(|y| (0..size.0).map(move |x| (x, y)))
                .filter(|(x, y)| {
                    let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
                    hit == Some(Hit::Row(row(place)))
                })
                .collect();
            for (x, y) in [spots[0], spots[spots.len() / 2], spots[spots.len() - 1]] {
                stage.select(row(other));
                stage.app.click(x, y);
                stage.settle();
                assert_eq!((stage.selected(), stage.typed()), (row(place), None), "{size:?} {place:?}");
                stage.app.click(x, y);
                stage.settle();
                assert_eq!(stage.typed(), Some(Typed { place, asks: Asks::Value }), "{size:?} {place:?}");
                stage.press(&["escape"]);
                assert!(!stage.ui.is_typing());
            }
            assert_eq!(stage.saved(), before);
        }
    }
}

#[test]
fn enter_saves_and_tab_saves_and_goes_to_the_next_place() {
    for size in WINDOWS.into_iter().chain([(40, 12)]) {
        let stage = Stage::with_body(size, Vec::new());
        stage.press(&["S"]);
        stage.select(row(Place::Neck));
        stage.press(&["space"]);
        stage.app.type_text("38,5");
        stage.press(&["tab"]);
        stage.app.type_text("103");
        stage.press(&["tab"]);
        stage.press(&["tab"]);
        assert_eq!(stage.typed().map(|typed| typed.place), Some(Place::Waist));
        stage.press(&["shift+tab"]);
        stage.enter("34");
        assert!(!stage.ui.is_typing() && stage.shows("Saved: Arm 34 cm"), "{}", stage.app.text());
        let values = [Place::Neck, Place::Chest, Place::Arm, Place::Waist].map(|place| stage.value_of(place));
        assert_eq!(values, [Some(38.5), Some(103.0), Some(34.0), None]);
        stage.press(&["u"]);
        assert_eq!(stage.value_of(Place::Arm), None);
        assert_eq!(stage.selected(), row(Place::Arm));
    }
}

#[test]
fn a_wrong_number_stays_in_the_field_with_the_reason_and_esc_leaves_everything_as_it_was() {
    let stage = Stage::demo(Page::Health);
    stage.select(row(Place::Weight));
    let before = stage.saved();
    for (typed, reason) in [
        ("abc", "abc is not a value in kg. Type a number, like"),
        ("8", "Weight 8 kg is hard to believe. Type 20 to 400"),
        ("8l", "8l is not a value in kg"),
    ] {
        stage.press(&["space"]);
        for key in ["enter", "tab"] {
            stage.press(&["ctrl+u"]);
            stage.app.type_text(typed);
            stage.press(&[key]);
            assert!(stage.shows(reason) && stage.shows(typed), "{key}\n{}", stage.app.text());
            assert_eq!(stage.typed().map(|typed| typed.place), Some(Place::Weight));
        }
        stage.press(&["backspace"]);
        assert!(!stage.shows(reason) && stage.shows("Enter save"));
        stage.press(&["escape"]);
        assert!(!stage.ui.is_typing());
    }
    stage.press(&["space", "enter"]);
    assert!(!stage.ui.is_typing());
    assert_eq!(stage.saved(), before);
}

#[test]
fn a_click_elsewhere_saves_the_number_and_a_wrong_one_keeps_the_field() {
    let stage = Stage::demo(Page::Health);
    stage.click(&Hit::Row(row(Place::Waist)));
    stage.press(&["space"]);
    stage.app.type_text("89.5");
    stage.click(&Hit::Row(row(Place::Neck)));
    assert_eq!((stage.value_of(Place::Waist), stage.selected()), (Some(89.5), row(Place::Neck)));
    assert!(!stage.ui.is_typing());
    stage.press(&["space"]);
    stage.app.type_text("abc");
    stage.click(&Hit::Row(row(Place::Waist)));
    assert!(stage.ui.is_typing() && stage.shows("abc is not a value in cm"));
    assert_eq!(stage.selected(), row(Place::Neck));
    stage.click(&Hit::Key(Act::Close));
    assert!(!stage.ui.is_typing());
}

#[test]
fn the_hints_under_an_open_field_are_buttons() {
    let stage = Stage::demo(Page::Health);
    stage.select(row(Place::Neck));
    stage.press(&["space"]);
    stage.app.type_text("38");
    stage.click(&Hit::Key(Act::NextPane));
    assert_eq!(stage.typed().map(|typed| typed.place), Some(Place::Chest));
    stage.app.type_text("101");
    stage.click(&Hit::Key(Act::Open));
    assert_eq!((stage.value_of(Place::Neck), stage.value_of(Place::Chest)), (Some(38.0), Some(101.0)));
    stage.press(&["space"]);
    stage.app.type_text("90");
    stage.click(&Hit::Key(Act::Close));
    assert!(!stage.ui.is_typing());
    assert_eq!(stage.value_of(Place::Chest), Some(101.0));
}

#[test]
fn measure_all_asks_the_places_that_are_measured_and_tells_the_next_day() {
    for by_click in [false, true] {
        let stage = Stage::demo(Page::Health);
        assert!(stage.shows("▲ Tape, 15 days ago") && stage.shows("measure all"), "{}", stage.app.text());
        if by_click {
            let (x, y) = stage.place_of(&Hit::Key(Act::AddList));
            assert!(y < 10);
            stage.app.click(x, y);
            stage.settle();
        } else {
            stage.press(&["o"]);
        }
        for (name, value) in [("Neck", "38"), ("Chest", ""), ("Waist", "90")] {
            assert_eq!(stage.selected_title(), name);
            stage.enter(value);
        }
        assert!(!stage.ui.is_typing());
        assert!(stage.shows("Measured neck and waist"), "{}", stage.app.text());
        assert!(stage.shows("▲ Tape"), "the chest is still older");
        stage.press(&["o"]);
        assert_eq!(stage.selected_title(), "Chest");
        stage.enter("102");
        assert!(stage.shows("Measured chest. Next on 10 January"), "{}", stage.app.text());
        assert!(!stage.shows("▲ Tape") && stage.shows("Tape in 14 days"));
    }
    let stage = Stage::with_body((80, 24), Vec::new());
    stage.press(&["o"]);
    assert_eq!(stage.selected(), row(Place::Waist));
    stage.press(&["enter"]);
    assert!(!stage.ui.is_typing(), "nothing else is asked unless the shape is wanted");
    stage.press(&["S", "o"]);
    let tape = [Place::Neck, Place::Chest, Place::Arm, Place::Waist, Place::Hips, Place::Thigh];
    for place in tape {
        assert_eq!(stage.selected(), row(place));
        stage.enter(if place == Place::Waist { "" } else { "50" });
    }
    assert!(!stage.ui.is_typing());
    assert_eq!(tape.map(|place| stage.value_of(place).is_some()), [true, true, true, false, true, true]);
}

#[test]
fn a_target_is_set_changed_and_taken_away_in_its_place() {
    for size in WINDOWS {
        let stage =
            Stage::with_body(size, vec![measured("chest", ago(14), 100.0), measured("chest", TODAY, 102.0)]);
        stage.select(row(Place::Chest));
        assert!(stage.shows("+ target"));
        stage.click(&ask(Place::Chest, Asks::Target));
        stage.enter("106");
        assert_eq!(stage.target_of(Place::Chest), Some(106.0));
        assert!(stage.shows("4 cm to go to 106"), "{size:?}\n{}", stage.app.text());
        stage.press(&["T"]);
        stage.enter("104");
        assert_eq!(stage.target_of(Place::Chest), Some(104.0));
        stage.press(&["T", "backspace", "enter"]);
        assert_eq!(stage.target_of(Place::Chest), None);
        assert!(stage.shows("No target for Chest"));
        stage.press(&["u"]);
        assert_eq!((stage.target_of(Place::Chest), stage.selected()), (Some(104.0), row(Place::Chest)));
    }
    let stage = Stage::with_body((130, 40), Vec::new());
    stage.select(row(Place::Weight));
    stage.press(&["T"]);
    assert!(!stage.ui.is_typing() && stage.shows("Weight has no value yet. Press Space"));
}

#[test]
fn a_small_window_with_the_tape_due_tells_how_to_move() {
    let stage = Stage::new(80, 24, Page::Health, true);
    assert!(stage.shows("Tape, ") && stage.shows("o measure all"), "{}", stage.app.text());
    assert!(stage.footer().contains("hjkl move"), "{}", stage.footer());
}

#[test]
fn enter_on_an_unchanged_target_saves_nothing() {
    let stage = Stage::with_body((130, 40), vec![measured("weight", TODAY, 80.0), wanted("weight", 78.0)]);
    let events = || {
        Store::open(stage.folder.path(), "desktop")
            .unwrap()
            .record("target", "weight")
            .unwrap()
            .changed
            .clone()
    };
    let before = events();
    stage.press(&["T", "enter"]);
    assert!(!stage.ui.is_typing() && events() == before);
    assert!(!stage.shows("Target of Weight"), "{}", stage.app.text());
}

#[test]
fn pounds_are_converted_before_they_are_checked_and_saved() {
    let stage = Stage::with_body((130, 40), vec![measured("weight", ago(7), 80.0)]);
    stage.select(row(Place::Weight));
    stage.press(&["space"]);
    stage.enter("175 lb");
    let weight = stage.measure_of(Place::Weight).unwrap();
    assert_eq!((weight.value, weight.unit.as_str()), (79.38, "kg"));
    stage.press(&["space"]);
    stage.enter("2000 lb");
    assert!(stage.ui.is_typing() && stage.shows("hard to believe"), "{}", stage.app.text());
    stage.press(&["escape"]);
    stage.add("weight 176 lb");
    assert_eq!(stage.value_of(Place::Weight), Some(79.83));
}

#[test]
fn only_the_filled_in_word_adds_nothing() {
    let stage = Stage::demo(Page::Health);
    stage.select(row(Place::Weight));
    let before = stage.saved();
    stage.press(&["a"]);
    assert_eq!(stage.ui.capture_text(), "weight ");
    stage.press(&["enter"]);
    assert_eq!(stage.saved(), before);
    assert!(stage.ui.is_typing() && stage.shows("Nothing added yet"), "{}", stage.app.text());
}

#[test]
fn a_target_passed_on_the_day_it_was_set_is_told_as_passed() {
    let stage = Stage::with_body((130, 40), vec![measured("weight", ago(7), 80.0)]);
    stage.press(&["T"]);
    stage.enter("78");
    stage.press(&["space"]);
    stage.enter("77");
    assert!(stage.shows("1 kg past your target 78"), "{}", stage.app.text());
}

#[test]
fn a_passed_target_is_told_as_passed() {
    let stage = Stage::with_body(
        (130, 40),
        vec![measured("weight", ago(7), 80.0), measured("weight", TODAY, 77.0), wanted("weight", 78.0)],
    );
    assert!(stage.shows("1 kg past your target 78"), "{}", stage.app.text());
    assert!(!stage.shows("at this pace"));
}

#[test]
fn days_of_the_history_are_chosen_corrected_dropped_and_brought_back() {
    let stage = Stage::demo(Page::Health);
    stage.select(row(Place::Waist));
    stage.press(&["tab"]);
    let RowId::MeasureDay(name, last) = stage.selected() else { panic!("{:?}", stage.selected()) };
    assert_eq!(name, "waist");
    stage.press(&["k"]);
    let chosen = stage.selected();
    assert!(chosen != RowId::MeasureDay(name.clone(), last));
    let points = stage.measure_of(Place::Waist).unwrap().points.len();
    stage.press(&["d", "d"]);
    assert_eq!(stage.measure_of(Place::Waist).unwrap().points.len(), points - 1);
    stage.press(&["u"]);
    assert_eq!(stage.measure_of(Place::Waist).unwrap().points.len(), points);
    assert_eq!(stage.selected(), chosen);
    stage.press(&["space"]);
    assert!(stage.ui.is_typing());
    stage.press(&["escape", "h"]);
    assert_eq!(stage.selected(), row(Place::Waist));
    stage.click(&Hit::Row(chosen.clone()));
    assert_eq!(stage.selected(), chosen);
    stage.press(&["d", "d"]);
    stage.select(row(Place::Waist));
    stage.press(&["d", "d", "u"]);
    assert_eq!(stage.selected(), row(Place::Waist));
}

#[test]
fn three_years_of_values_keep_the_latest_and_real_older_ones() {
    for size in WINDOWS {
        let stage = Stage::with_body(size, years_of_values());
        stage.select(row(Place::Weight));
        let days = stage.ui.screen().with(|screen| screen.health.shown_days.borrow().clone());
        let points = stage.measure_of(Place::Weight).unwrap().points;
        assert!(days.len() > 4 && days.len() < 60, "{size:?} {}", days.len());
        assert!(days.is_sorted() && days.last() == Some(&TODAY));
        assert!(days.first().is_some_and(|day| *day < ago(600)), "{size:?}\n{}", stage.app.text());
        assert!(days.iter().all(|day| points.iter().any(|(known, _)| known == day)));
        assert!(
            stage.shows("Above the gap, the last of each")
                || stage.shows("Above the gap, by ")
                || stage.shows("Above, by "),
            "{size:?}\n{}",
            stage.app.text()
        );
        stage.press(&["tab"]);
        for day in days.iter().rev() {
            assert_eq!(stage.selected(), RowId::MeasureDay("weight".to_owned(), *day));
            stage.press(&["k"]);
        }
        stage.press(&["g", "g"]);
        assert_eq!(stage.selected(), RowId::MeasureDay("weight".to_owned(), days[0]));
    }
}

#[test]
fn height_and_sex_are_asked_where_body_fat_stands() {
    let stage =
        Stage::with_body((130, 40), vec![measured("waist", TODAY, 90.0), measured("neck", TODAY, 38.0)]);
    stage.select(row(Place::BodyFat));
    assert!(stage.shows("Life works it out from your height, sex, waist"), "{}", stage.app.text());
    stage.press(&["space"]);
    assert_eq!(stage.typed(), Some(Typed { place: Place::BodyFat, asks: Asks::Height }));
    stage.enter("18");
    assert!(stage.shows("Height 18 cm is hard to believe"));
    stage.press(&["ctrl+u"]);
    stage.enter("180");
    assert_eq!(stage.typed(), Some(Typed { place: Place::BodyFat, asks: Asks::Sex }));
    stage.enter("x");
    assert!(stage.shows("Type m for male or f for female"));
    stage.press(&["ctrl+u"]);
    stage.enter("ь");
    assert!(!stage.ui.is_typing());
    assert!(stage.value_of(Place::BodyFat).is_some_and(|value| value > 10.0 && value < 35.0));
    assert!(stage.shows("3 to 4 points"), "{}", stage.app.text());
    let stage = Stage::with_body((80, 24), vec![measured("neck", TODAY, 38.0)]);
    stage.click(&ask(Place::BodyFat, Asks::Height));
    stage.enter("170");
    stage.enter("f");
    assert!(!stage.saved().health.body_fat_needs.iter().any(|need| need.starts_with("sex")));
}

#[test]
fn empty_data_shows_the_body_and_a_way_to_add_every_place() {
    for size in WINDOWS {
        let stage = Stage::with_body(size, Vec::new());
        let usual = Place::IN_FRONT.into_iter().chain(Place::PLATES);
        assert_eq!(stage.app.text().matches("+ add").count(), 8, "{size:?}\n{}", stage.app.text());
        assert!(stage.shows("Press Space and type") && stage.shows("Connect Garmin"));
        for place in usual {
            stage.click(&ask(place, Asks::Value));
            assert_eq!(stage.typed(), Some(Typed { place, asks: Asks::Value }));
            stage.press(&["escape"]);
        }
    }
}

#[test]
fn a_measure_is_found_and_the_page_opens_on_it() {
    let stage = Stage::demo(Page::Cockpit);
    for (typed, place) in [("waist", Place::Waist), ("thigh", Place::Thigh)] {
        stage.press(&["/"]);
        stage.enter(typed);
        assert_eq!((stage.page(), stage.selected()), (Page::Health, row(place)));
    }
}

#[test]
fn nothing_is_painted_or_clickable_outside_the_page_at_odd_sizes() {
    for changes in [years_of_values(), Vec::new()] {
        let stage = Stage::with_body((130, 40), changes);
        for (width, height) in ODD_WINDOWS.into_iter().chain(WINDOWS) {
            stage.app.resize(width, height);
            for place in Place::ALL.into_iter().filter(|place| *place != Place::Garmin) {
                for keys in [&[][..], &["tab"], &["T"], &["space"], &["S"]] {
                    stage.select(row(place));
                    stage.press(keys);
                    let text = stage.app.text();
                    let lines: Vec<&str> = text.lines().collect();
                    let told = format!("{width}x{height} {place:?} {keys:?}\n{text}");
                    assert_eq!(lines.len(), usize::from(height), "{told}");
                    let above_footer = lines[usize::from(height) - 2];
                    let has_a_message = stage.ui.screen().with(|screen| screen.message.is_some());
                    assert_eq!(!above_footer.trim().is_empty(), has_a_message, "{told}");
                    for y in [0, height - 2, height - 1] {
                        for x in 0..width {
                            let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y)));
                            assert!(!matches!(hit, Some(Hit::Row(_) | Hit::Ask(_))), "{told}");
                        }
                    }
                    if stage.ui.is_typing() {
                        stage.press(&["escape"]);
                    }
                }
            }
        }
    }
}

#[test]
fn every_text_is_readable_on_what_is_painted_behind_it_in_both_themes() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in WINDOWS {
            for changes in [years_of_values(), Vec::new()] {
                let stage = Stage::with_body(size, changes);
                for place in Place::ALL.into_iter().filter(|place| *place != Place::Garmin) {
                    let typing = if place.takes_a_value() { &["space", "5"][..] } else { &["tab"] };
                    for keys in [&[][..], &["tab"], typing, &["S"]] {
                        stage.select(row(place));
                        stage.press(keys);
                        let frame = stage.app.render();
                        for (y, x) in (3..u32::from(size.1) - 1)
                            .flat_map(|y| (0..u32::from(size.0)).map(move |x| (y, x)))
                        {
                            let cell = frame.cell(x, y).unwrap();
                            if cell.symbol.chars().any(char::is_alphanumeric) {
                                let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                                let told = format!("{size:?} {place:?} {keys:?} {x} {y} {}", cell.symbol);
                                assert!(contrast >= 4.5, "{told} {contrast}\n{}", stage.app.text());
                            }
                        }
                        if stage.ui.is_typing() {
                            stage.press(&["escape"]);
                        }
                    }
                }
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn an_idle_body_does_not_repaint() {
    let stage = Stage::demo(Page::Health);
    assert_eq!(stage.app.idle(Duration::from_secs(20)).frames, 0);
    stage.press(&["k", "space"]);
    let frames = stage.app.idle(Duration::from_secs(5)).frames;
    assert!(frames <= 12, "{frames}");
}

#[test]
fn the_reason_of_a_wrong_number_leaves_room_for_the_way_out_in_a_small_window() {
    let stage = Stage::new(80, 24, Page::Health, true);
    stage.select(row(Place::Weight));
    stage.press(&["space"]);
    stage.enter("806");
    assert!(stage.shows("Weight 806 kg is hard to believe. Type 20 to 400"), "{}", stage.app.text());
    assert!(stage.shows("Esc leave"), "{}", stage.app.text());
}

#[test]
fn i_corrects_the_last_value_in_its_label_with_the_same_check() {
    for size in WINDOWS.into_iter().chain([(40, 12)]) {
        let stage = Stage::new(size.0, size.1, Page::Health, true);
        stage.select(row(Place::Weight));
        let before = stage.saved();
        let count = stage.measure_of(Place::Weight).unwrap().points.len();
        stage.press(&["i"]);
        assert!(stage.ui.form_hint().is_none());
        stage.enter("811");
        assert!(stage.shows("Weight 811 kg is hard"), "{size:?}\n{}", stage.app.text());
        assert_eq!(stage.saved(), before);
        stage.press(&["ctrl+u"]);
        stage.enter("180 cm");
        assert_eq!(stage.saved(), before);
        stage.press(&["ctrl+u"]);
        stage.enter("180 lb");
        assert_eq!(stage.value_of(Place::Weight), Some(81.65));
        stage.press(&["u", "i"]);
        stage.enter("80.4");
        let weight = stage.measure_of(Place::Weight).unwrap();
        assert_eq!((weight.value, weight.unit.as_str(), weight.points.len()), (80.4, "kg", count));
        stage.press(&["u"]);
        assert_eq!(stage.saved(), before);
        stage.press(&["i"]);
        stage.enter("80");
        assert_eq!(stage.value_of(Place::Weight), Some(80.0), "typing replaces the old value");
        stage.press(&["i", "enter"]);
        assert!(!stage.ui.is_typing());
        assert_eq!(stage.value_of(Place::Weight), Some(80.0));
    }
}

#[test]
fn a_day_of_the_history_is_corrected_in_its_row() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Health, true);
        stage.select(row(Place::Waist));
        stage.press(&["tab", "k"]);
        let RowId::MeasureDay(_, day) = stage.selected() else { panic!() };
        let on = |stage: &Stage| {
            let points = stage.measure_of(Place::Waist).unwrap().points;
            points.into_iter().find(|(known, _)| *known == day).unwrap().1
        };
        let (was, latest) = (on(&stage), stage.value_of(Place::Waist));
        for key in ["i", "space"] {
            stage.press(&[key]);
            assert_eq!(stage.typed(), Some(Typed { place: Place::Waist, asks: Asks::Correct(day) }));
            let line = stage.line_with(&day.strftime("%-d %b").to_string());
            assert!(line.contains(&format!("{was}")) && line.contains("cm"), "{size:?} {line}");
            stage.press(&["escape"]);
        }
        stage.press(&["i"]);
        stage.enter("990");
        assert!(stage.ui.is_typing() && stage.shows("Waist 990 cm is hard to believe"));
        stage.press(&["ctrl+u"]);
        stage.enter("93.1");
        assert_eq!((on(&stage), stage.value_of(Place::Waist)), (93.1, latest));
        assert_eq!(stage.selected(), RowId::MeasureDay("waist".to_owned(), day));
    }
}

#[test]
fn the_quick_line_refuses_what_the_field_refuses() {
    let stage = Stage::demo(Page::Health);
    let before = stage.saved();
    stage.add("weight 806");
    assert_eq!((stage.saved(), stage.ui.capture_text()), (before.clone(), "weight 806".to_owned()));
    stage.press(&["escape"]);
    stage.add("target weight 806");
    assert_eq!(stage.saved(), before);
}

#[test]
fn a_adds_to_the_chosen_measure() {
    let stage = Stage::demo(Page::Health);
    for place in Place::ALL {
        stage.select(row(place));
        stage.press(&["a"]);
        assert_eq!(stage.ui.capture_text(), place.first_words());
        stage.press(&["escape"]);
    }
}

#[test]
fn clicks_inside_an_open_field_do_nothing() {
    for size in WINDOWS {
        let stage = Stage::with_body(size, Vec::new());
        let (x, y) = stage.place_of(&ask(Place::Waist, Asks::Value));
        stage.app.click(x, y);
        stage.app.click(x, y);
        stage.settle();
        assert_eq!(stage.typed(), Some(Typed { place: Place::Waist, asks: Asks::Value }), "{size:?}");
        stage.app.type_text("8");
        for y in [y, y + 1] {
            for x in x - 6..x + 4 {
                stage.app.click(x, y);
                stage.settle();
                assert!(stage.typed().is_some(), "{size:?} {x} {y}");
            }
        }
        assert_eq!(stage.value_of(Place::Waist), None);
        stage.enter("7");
        assert!(stage.value_of(Place::Waist).is_some(), "{}", stage.app.text());
        let stage = Stage::new(size.0, size.1, Page::Health, true);
        stage.select(row(Place::Waist));
        stage.press(&["tab", "k", "i"]);
        let (x, y) = stage.place_of(&Hit::Row(stage.selected()));
        for x in x..x + 20 {
            stage.app.click(x, y);
            stage.settle();
            assert!(stage.typed().is_some(), "{size:?} {x} {y}");
        }
    }
}

#[test]
fn shift_tab_goes_back_in_the_round() {
    let stage = Stage::demo(Page::Health);
    stage.press(&["o", "shift+tab"]);
    assert_eq!(stage.selected_title(), "Neck");
    stage.app.type_text("83");
    stage.press(&["ctrl+u"]);
    stage.app.type_text("37");
    stage.press(&["tab", "tab"]);
    assert_eq!(stage.selected_title(), "Waist");
    stage.press(&["shift+tab", "shift+tab"]);
    assert_eq!(stage.selected_title(), "Neck");
    stage.enter("38");
    assert_eq!((stage.selected_title().as_str(), stage.value_of(Place::Neck)), ("Chest", Some(38.0)));
    stage.enter("102");
    stage.enter("90");
    assert!(stage.shows("Measured neck, chest and waist. Next on 10 January"), "{}", stage.app.text());
}

#[test]
fn keys_act_on_the_measure_when_its_day_is_not_on_the_screen() {
    let stage = Stage::demo(Page::Health);
    stage.select(row(Place::Weight));
    let before = stage.measure_of(Place::Weight).unwrap().points;
    stage.press(&["tab", "k", "k"]);
    stage.app.resize(60, 20);
    stage.settle();
    assert!(!stage.shows("j k day"), "{}", stage.app.text());
    stage.press(&["space"]);
    assert_eq!(stage.typed(), Some(Typed { place: Place::Weight, asks: Asks::Value }));
    stage.press(&["escape"]);
    stage.app.resize(130, 40);
    stage.settle();
    stage.press(&["tab", "k", "k"]);
    stage.app.resize(60, 20);
    stage.settle();
    stage.press(&["d", "d"]);
    assert_eq!(stage.measure_of(Place::Weight).unwrap().points, before[..before.len() - 1]);
}

#[test]
fn a_target_on_the_other_side_of_an_old_value_is_still_to_go() {
    for (values, target, told) in [
        ([70.0, 80.0, 86.0, 84.6], 78.0, "6.6 kg to go to 78"),
        ([90.0, 80.0, 74.0, 75.4], 82.0, "6.6 kg to go to 82"),
    ] {
        let days = [ago(700), ago(450), ago(20), TODAY];
        let changes = days.into_iter().zip(values).map(|(day, value)| measured("weight", day, value));
        let stage = Stage::with_body((130, 40), changes.collect());
        stage.press(&["T"]);
        stage.enter(&target.to_string());
        assert!(stage.shows(told) && !stage.shows("past your target"), "{}", stage.app.text());
    }
}

#[test]
fn values_that_do_not_fit_are_told_and_the_lowest_is_of_all() {
    let mut changes: Vec<Change> =
        (0..60).map(|back| measured("weight", ago(back), 80.0 + back as f64 / 10.0)).collect();
    changes.push(measured("weight", ago(33), 71.0));
    let stage = Stage::with_body((80, 24), changes);
    assert!(stage.shows("lowest 71") && stage.shows("Above, by "), "{}", stage.app.text());
}

#[test]
fn an_open_first_field_is_not_told_to_be_opened() {
    let stage = Stage::with_body((130, 40), Vec::new());
    stage.press(&["space"]);
    assert!(!stage.shows("Press Space") && stage.shows("Type the number. Enter saves it"));
}

#[test]
fn the_four_in_front_and_the_scale_are_seen_at_every_size() {
    for size in WINDOWS {
        for fill in [false, true] {
            let stage = Stage::new(size.0, size.1, Page::Health, fill);
            for place in Place::IN_FRONT.into_iter().chain(Place::PLATES) {
                stage.place_of(&Hit::Row(row(place)));
            }
            assert_eq!(stage.shows("Neck"), fill, "{size:?}\n{}", stage.app.text());
        }
    }
}

#[test]
fn the_shape_is_one_key_or_one_click_away_and_back_keeps_it() {
    let stage = Stage::with_body((130, 40), vec![measured("weight", ago(1), 80.0)]);
    let of_the_front = stage.app.text();
    assert!(!stage.shows("Neck"));
    stage.press(&["S"]);
    assert!(stage.shows("Neck") && stage.shows("Chest"), "{}", stage.app.text());
    stage.select(row(Place::Neck));
    stage.press(&["7"]);
    stage.press(&["ctrl+o"]);
    assert_eq!((stage.page(), stage.selected()), (Page::Health, row(Place::Neck)));
    assert!(stage.shows("Chest"));
    stage.press(&["S"]);
    assert!(!stage.shows("Neck"));
    stage.select(row(Place::Waist));
    stage.click(&Hit::Key(Act::Arrange));
    stage.click(&Hit::Key(Act::Arrange));
    stage.select(row(Place::Weight));
    assert_eq!(stage.app.text(), of_the_front);
}

#[test]
fn an_empty_page_offers_one_first_step() {
    for size in WINDOWS {
        let stage = Stage::with_body(size, Vec::new());
        assert_eq!(stage.selected(), row(Place::Waist));
        assert_eq!(stage.app.text().matches("Start with this one").count(), 1, "{size:?}");
    }
}

#[test]
fn a_scale_line_saves_three_values_and_one_undo_takes_them_back() {
    let stage = Stage::with_body((130, 40), Vec::new());
    stage.add(
        "\u{432}\u{435}\u{441} 83,15, \u{436}\u{438}\u{440} 19,7, \u{43c}\u{44b}\u{448}\u{446}\u{44b} 36,7",
    );
    let muscle = Place::named("muscle").unwrap();
    let values = || [Place::Weight, Place::BodyFat, muscle].map(|place| stage.value_of(place));
    assert_eq!(values(), [Some(83.15), Some(19.7), Some(36.7)], "{}", stage.app.text());
    stage.press(&["u"]);
    assert_eq!(values(), [None; 3]);
}

#[test]
fn very_high_pressure_opens_a_calm_window_and_is_saved() {
    for size in WINDOWS {
        let stage = Stage::with_body(size, Vec::new());
        stage.add("pressure 184/121");
        assert!(stage.shows("184/121 is very high") && stage.shows("measure again"), "{}", stage.app.text());
        assert!(stage.saved().health.has_values("pressure"));
        stage.press(&["j"]);
        assert!(stage.shows("184/121 is very high"));
        stage.press(&["escape"]);
        assert!(!stage.ui.is_typing());
        stage.select(row(Place::Weight));
        assert!(stage.shows("184/121") && stage.shows("very high today"), "{}", stage.app.text());
        stage.select(row(Place::Pressure));
        assert!(stage.shows("Sit down") || stage.shows("measure again"), "{}", stage.app.text());
        stage.add("pressure 178/118");
        assert!(!stage.shows("very high today"), "{}", stage.app.text());
    }
}

#[test]
fn a_measure_is_hidden_and_an_own_one_is_added_in_one_step() {
    let stage = Stage::demo(Page::Health);
    stage.select(row(Place::Strength));
    stage.press(&["z"]);
    assert!(stage.shows("Strength is hidden. Its 4 values stay"), "{}", stage.app.text());
    assert!(!stage.saved().health.is_shown("strength") && stage.saved().health.has_values("strength"));
    stage.press(&["O"]);
    assert!(stage.shows("Hidden, its values stay"), "{}", stage.app.text());
    stage.app.type_text("strength");
    stage.press(&["enter"]);
    assert!(stage.saved().health.is_shown("strength"));
    stage.press(&["O"]);
    stage.app.type_text("grip 48 kg");
    stage.press(&["enter"]);
    let health = stage.saved().health;
    assert_eq!(health.measure("grip").map(|grip| grip.value), Some(48.0), "{}", stage.app.text());
    assert!(health.is_shown("grip") && stage.shows("Grip"));
    stage.press(&["u"]);
    assert!(!stage.saved().health.has_values("grip"));
}

#[test]
fn the_assistant_line_has_no_health_value() {
    let stage = Stage::demo(Page::Health);
    for place in Place::ALL {
        stage.select(row(place));
        let told = stage.ui.whereabouts();
        for value in ["81", "90.5", "124", "2.9", "38.5"] {
            assert!(!told.contains(value), "{told}");
        }
    }
}

fn values_of(name: &'static str, unit: &'static str, values: &[(i64, f64)]) -> Vec<Change> {
    let one = |(back, value): &(i64, f64)| {
        Change::create("measure", fields! { "name": name, "day": ago(*back), "value": value, "unit": unit })
    };
    values.iter().map(one).collect()
}

#[test]
fn the_page_opens_on_the_first_of_the_four_that_needs_something() {
    let sleeps_little = values_of("sleep", "min", &[(1, 300.0), (2, 310.0), (3, 305.0)]);
    let sleeps_well: Vec<(i64, f64)> = (0..7).map(|back| (back, 480.0)).collect();
    let sleeps_well = values_of("sleep", "min", &sleeps_well);
    let waist = [values_of("height", "cm", &[(90, 180.0)]), values_of("waist", "cm", &[(1, 100.0)])].concat();
    let weight = values_of("weight", "kg", &[(1, 80.0)]);
    let opened = |changes: Vec<Change>| Stage::with_body((130, 40), changes).selected();
    assert_eq!(opened([sleeps_little, waist.clone(), weight.clone()].concat()), row(Place::Sleep));
    assert_eq!(opened([sleeps_well.clone(), waist, weight.clone()].concat()), row(Place::Waist));
    assert_eq!(opened([sleeps_well, weight.clone()].concat()), row(Place::Weight));
    assert_eq!(opened(weight), row(Place::Weight));
    assert_eq!(opened(Vec::new()), row(Place::Waist));
}

#[test]
fn a_very_high_reading_is_in_sight_whatever_is_chosen_and_at_every_size() {
    for size in WINDOWS.into_iter().chain([(60, 20)]) {
        let stage = Stage::with_body(size, values_of("weight", "kg", &[(0, 80.0)]));
        stage.add("pressure 118/76 184/121");
        stage.press(&["escape"]);
        for place in [Place::Weight, Place::Pressure, Place::Sleep] {
            stage.select(row(place));
            assert!(stage.shows("184/121") && stage.shows("very high"), "{size:?}\n{}", stage.app.text());
            assert!(stage.shows("easure again") || stage.shows("BP again"), "{size:?}\n{}", stage.app.text());
            assert!(!stage.shows("nothing now"));
        }
    }
}

#[test]
fn an_old_reading_opens_no_window_and_says_no_now() {
    let stage = Stage::with_body((130, 40), Vec::new());
    stage.add(&format!("pressure 184/121 @{}", ago(10)));
    assert!(!stage.shows("emergency") && !stage.shows("measure again"), "{}", stage.app.text());
    assert!(stage.saved().health.has_values("pressure"));
}

#[test]
fn a_measure_of_older_notes_is_offered_and_shown() {
    let biceps = values_of("biceps", "cm", &[(40, 34.0), (20, 34.5), (1, 35.0)]);
    let stage = Stage::with_body((130, 40), biceps);
    stage.press(&["O"]);
    stage.app.type_text("biceps");
    stage.settle();
    assert!(stage.shows("Has values, not on the page yet"), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert_eq!(stage.selected_title(), "Biceps", "{}", stage.app.text());
    let health = stage.saved().health;
    assert_eq!(
        health.measure("biceps").map(|now| (now.value, now.unit.clone())),
        Some((35.0, "cm".to_owned()))
    );
    stage.press(&["u"]);
    stage.press(&["O"]);
    stage.app.type_text("biceps 35.5 cm");
    stage.press(&["enter"]);
    assert_eq!(
        stage.saved().health.measure("biceps").map(|now| now.value),
        Some(35.5),
        "{}",
        stage.app.text()
    );
}

#[test]
fn hiding_after_undo_hides_the_same_measure_again() {
    let stage = Stage::demo(Page::Health);
    stage.select(row(Place::Strength));
    for keys in [["z", "u"], ["z", "u"]] {
        stage.press(&keys);
        assert_eq!(stage.selected(), row(Place::Strength));
        assert!(stage.saved().health.is_shown("strength"));
    }
}

#[test]
fn a_reached_aim_is_green_at_once() {
    let fine: Vec<(i64, f64)> = (0..7).map(|back| (back, 480.0)).collect();
    let stage = Stage::with_body((130, 40), values_of("sleep", "min", &fine));
    let green = Palette::default().good;
    let frame = stage.app.text();
    let (y, line) = frame.lines().enumerate().find(|(_, line)| line.contains("8h")).unwrap();
    let x = line[..line.find("8h").unwrap()].chars().count();
    let cell = stage.app.render().cell(x as u32, y as u32).unwrap().fg;
    assert_eq!(Rgb(cell.r, cell.g, cell.b), green, "{frame}");
}

#[test]
fn a_line_on_the_page_reads_capitals_commas_and_a_word_that_stands_already() {
    let stage = Stage::with_body((130, 40), values_of("weight", "kg", &[(3, 84.0)]));
    for line in ["Вес 83,15 жир 19,7% мышцы 36,7кг", "weight Weight 83.15 Fat 19.7 Muscle 36.7"]
    {
        stage.press(&["a", "ctrl+u"]);
        stage.enter(line);
        assert!(!stage.ui.is_typing(), "{line}\n{}", stage.app.text());
        let values = [Place::Weight, Place::Muscle].map(|place| stage.value_of(place));
        assert_eq!(values, [Some(83.15), Some(36.7)], "{line}");
        stage.press(&["u"]);
        assert_eq!(stage.value_of(Place::Weight), Some(84.0));
    }
}

#[test]
fn both_pressures_of_a_day_are_seen_and_corrected_together() {
    let stage = Stage::with_body((130, 40), Vec::new());
    stage.add("pressure 120/70");
    stage.add("pressure 140/80");
    stage.select(row(Place::Pressure));
    stage.press(&["i"]);
    assert!(stage.shows("120/70 140/80"), "{}", stage.app.text());
    stage.press(&["ctrl+u"]);
    stage.enter("122/72 138/78");
    let pressure = stage.saved().health.wellbeing.pressure.unwrap();
    assert_eq!((pressure.upper, pressure.lower, pressure.readings), (130.0, 75.0, 2));
    stage.press(&["i", "ctrl+u"]);
    stage.enter("125/75");
    let pressure = stage.saved().health.wellbeing.pressure.unwrap();
    assert_eq!((pressure.upper, pressure.readings), (125.0, 1));
}

#[test]
fn dropping_a_day_of_pressure_says_that_every_reading_goes() {
    let stage = Stage::with_body((130, 40), Vec::new());
    for line in ["pressure 120/70", "pressure 140/80", "pressure 130/75"] {
        stage.add(line);
    }
    stage.select(row(Place::Pressure));
    stage.press(&["d", "d"]);
    assert!(stage.shows("Dropped all 3 readings of the last day of: "), "{}", stage.app.text());
    assert!(stage.saved().health.wellbeing.pressure.is_none());
    stage.press(&["u"]);
    assert_eq!(stage.saved().health.wellbeing.pressure.unwrap().readings, 3);
}
