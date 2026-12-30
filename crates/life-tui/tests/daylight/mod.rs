use super::*;
use life_core::place::Place;
use life_tui::keys::Act;
use life_tui::sky::Colors;
use life_tui::theme::Rgb;

const TITLE: &str = "Light of today";
const ASKED: &str = "Place for sunrise and golden hour";
const LONDON: (f64, f64) = (51.5, -0.1);
const SVALBARD: (f64, f64) = (78.2, 15.6);
const WINDOWS: [(u16, u16); 7] = [(60, 20), (70, 20), (80, 24), (100, 30), (118, 34), (130, 40), (200, 55)];

fn at((latitude, longitude): (f64, f64), size: (u16, u16)) -> Stage {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
    demo::fill(&mut store, TODAY).unwrap();
    demo::fill_home(&demo::home(folder.path()), TODAY).unwrap();
    Place::keep(&folder.path().join("state"), Place::at(latitude, longitude).as_ref()).unwrap();
    Stage::with(folder, store, size, Page::Cockpit, true)
}

fn events(stage: &Stage) -> usize {
    Store::open(stage.folder.path(), "desktop").unwrap().event_count()
}

fn time(stage: &Stage, day: Date, hour: i8, minute: i8) {
    stage.clock.set(day.at(hour, minute, 0, 0));
    stage.app.advance(Duration::from_secs(2));
    stage.settle();
}

fn is_choosing(stage: &Stage) -> bool {
    stage.shows(ASKED)
}

#[test]
fn the_line_tells_the_next_golden_hour_and_the_sun_and_moves_with_the_clock() {
    for size in WINDOWS {
        let stage = at(LONDON, size);
        let line = stage.line_with("golden hour");
        assert!(line.contains("14:56-16:22, in 2h16m") && line.contains("sunset 15:57"), "{size:?} {line}");
        time(&stage, TODAY, 15, 40);
        assert!(stage.line_with("golden hour").contains("until 16:22, 42m left"), "{size:?}");
        time(&stage, TODAY, 21, 40);
        assert!(stage.line_with("golden hour").contains("tomorrow 07:41-09:07   sunrise 08:06"), "{size:?}");
        time(&stage, TODAY.tomorrow().unwrap(), 6, 0);
        assert!(stage.line_with("golden hour").contains("07:41-09:07, in 1h41m"), "{size:?}");
    }
}

#[test]
fn the_light_of_today_opens_and_closes_by_key_and_by_click() {
    for size in WINDOWS {
        let stage = at(LONDON, size);
        let before = stage.app.text();
        let selected = stage.selected();
        stage.press(&["z"]);
        for text in [TITLE, "07:41-09:07", "up 08:06", "down 15:57", "of daylight", "51.5 N 0.1 W"] {
            assert!(stage.shows(text), "{size:?} {text}\n{}", stage.app.text());
        }
        stage.press(&["z"]);
        assert_eq!(stage.app.text(), before, "{size:?}");
        stage.click(&Hit::Key(Act::Fold));
        assert!(stage.shows(TITLE), "{size:?}");
        stage.click(&Hit::Key(Act::Close));
        assert_eq!((stage.app.text(), stage.selected()), (before, selected), "{size:?}");
        stage.press(&["z", "2", "1"]);
        assert!(!stage.shows(TITLE), "another page closes it");
    }
}

#[test]
fn a_place_is_chosen_as_a_city_or_coordinates_by_key_and_by_click() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        assert!(!stage.shows(TITLE));
        stage.press(&["z"]);
        assert!(is_choosing(&stage), "{size:?}\n{}", stage.app.text());
        stage.enter("syd");
        assert!(stage.shows("golden hour") && !is_choosing(&stage), "{size:?}\n{}", stage.app.text());
        stage.press(&["z"]);
        assert!(stage.shows("Sydney") && !stage.shows("about"), "{size:?}\n{}", stage.app.text());
        stage.click(&Hit::Key(Act::Edit));
        assert!(is_choosing(&stage));
        stage.app.type_text("Atlantis");
        stage.settle();
        assert!(stage.shows("Type coordinates, like 48.9 2.4"), "{size:?}\n{}", stage.app.text());
        stage.press(&["enter", "ctrl+u"]);
        stage.enter("51.5074 -0.1278");
        assert!(stage.shows("51.5 N 0.1 W"), "{size:?}\n{}", stage.app.text());
        let kept = std::fs::read_to_string(stage.folder.path().join("state/place.json")).unwrap();
        assert!(!kept.contains("51.50") && !kept.contains("0.12"), "{kept}");
        stage.press(&["i", "enter"]);
        assert_eq!(Place::load(&stage.folder.path().join("state")), None, "the time zone again");
        assert!(!stage.shows("51.5 N"), "{size:?}");
    }
}

#[test]
fn the_place_is_also_in_the_settings() {
    let stage = Stage::demo(Page::Money);
    stage.press(&["s"]);
    stage.click_text("Your place");
    if !is_choosing(&stage) {
        stage.press(&["enter"]);
    }
    assert!(is_choosing(&stage), "{}", stage.app.text());
    stage.enter("lond");
    assert!(stage.shows("London"), "{}", stage.app.text());
    assert_eq!(Place::load(&stage.folder.path().join("state")).unwrap().to_string(), "London");
}

#[test]
fn must_1_a_chosen_place_is_never_written_into_the_data() {
    let stage = Stage::demo(Page::Cockpit);
    let before = events(&stage);
    stage.press(&["z"]);
    stage.enter("Sydney");
    stage.press(&["z", "i"]);
    stage.enter("-33.87 151.21");
    assert_eq!(events(&stage), before);
    let mut folders = vec![stage.folder.path().to_owned()];
    let mut holders = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains("151.2") {
                holders.push(path);
            }
        }
    }
    assert_eq!(holders, [stage.folder.path().join("state/place.json")]);
}

#[test]
fn a_place_without_a_golden_hour_is_told_calmly() {
    for size in WINDOWS {
        let stage = at(SVALBARD, size);
        let line = stage.line_with("no golden hour today");
        assert!(line.contains("the sun stays down"), "{size:?} {line}");
        stage.press(&["z"]);
        assert!(stage.shows("down all day") && stage.shows("no daylight"), "{size:?}\n{}", stage.app.text());
        time(&stage, date(2027, 6, 21), 12, 0);
        assert!(stage.shows("up all day") && stage.shows("daylight day and night"), "{size:?}");
    }
}

#[test]
fn the_running_golden_hour_is_seen_on_the_ring_beside_the_sun() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let near = |one: Rgb, other: Rgb| one.distance(other) < 0.12;
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in [(80, 24), (130, 40)] {
            let stage = at(LONDON, size);
            let gold = Colors::of(palette).gold;
            let golden_cells = || {
                let frame = stage.app.render();
                let cells = (0..60).flat_map(|x| (2..14).map(move |y| (x, y)));
                let is_golden = |(x, y): &(u32, u32)| {
                    let cell = frame.cell(*x, *y).unwrap();
                    [cell.fg, cell.bg].into_iter().any(|color| near(Rgb(color.r, color.g, color.b), gold))
                };
                cells.filter(is_golden).count()
            };
            for minute in [0, 20, 40] {
                time(&stage, TODAY, 15, minute);
                assert!(golden_cells() >= 1, "{size:?} 15:{minute}");
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn an_event_on_the_inner_line_is_chosen_and_the_ring_opens_the_calendar() {
    for size in [(80, 24), (130, 40)] {
        let stage = at(LONDON, size);
        let dinner = stage.entry("Dinner with parents");
        stage.click(&Hit::Row(dinner.clone()));
        assert_eq!((stage.page(), stage.selected()), (Page::Cockpit, dinner));
        stage.click(&Hit::OnCockpit(life_tui::cockpit::OnCockpit::Calendar));
        assert_eq!(stage.page(), Page::Calendar);
    }
}

#[test]
fn no_window_is_too_small_for_the_light() {
    for size in [(24, 8), (40, 12), (60, 16), (66, 17), (67, 18), (100, 9), (116, 32), (118, 30), (300, 80)] {
        for place in [LONDON, SVALBARD] {
            let stage = at(place, size);
            stage.press(&["z"]);
            stage.press(&["escape"]);
            assert_eq!(stage.page(), Page::Cockpit, "{size:?}");
        }
    }
}

fn living_in(zone: &str, size: (u16, u16)) -> Stage {
    ZONE.set(TimeZone::get(zone).unwrap());
    Stage::new(size.0, size.1, Page::Cockpit, true)
}

#[test]
fn an_old_name_of_a_time_zone_finds_its_place() {
    for size in WINDOWS {
        let stage = living_in("Europe/Kiev", size);
        assert!(stage.line_with("golden hour").contains("about"), "{size:?}\n{}", stage.app.text());
        stage.press(&["z"]);
        assert!(stage.shows("about Kyiv"), "{size:?}\n{}", stage.app.text());
    }
}

#[test]
fn the_name_of_a_guessed_place_is_never_cut() {
    for (zone, told) in [
        ("America/Argentina/Buenos_Aires", "about Buenos Aires"),
        ("Antarctica/DumontDUrville", "about DumontDUrville"),
    ] {
        for size in WINDOWS {
            let stage = living_in(zone, size);
            stage.press(&["z"]);
            let line = stage.line_with(told);
            assert!(!line.contains('…'), "{size:?} {line}");
            let is_large = size.0 >= 118;
            assert!(!is_large || line.contains(&format!("{told}, from the time zone")), "{size:?} {line}");
        }
    }
}

#[test]
fn the_line_shows_its_key_by_day_and_in_the_evening() {
    for size in [(80, 24), (100, 30), (118, 34), (130, 40), (200, 55)] {
        let stage = living_in("Europe/London", size);
        for (hour, minute) in [(6, 0), (12, 20), (15, 40), (19, 27), (21, 40)] {
            time(&stage, TODAY, hour, minute);
            let line = stage.line_with("golden hour");
            assert!(line.trim_end().ends_with(" z"), "{size:?} {hour}:{minute} {line}");
        }
    }
}

#[test]
fn without_a_place_every_window_shows_a_way_to_choose_one() {
    const INVITES: &str = "z your place for sunrise and golden hour";
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        assert!(stage.shows(INVITES), "{size:?}\n{}", stage.app.text());
        stage.click_text(INVITES);
        assert!(is_choosing(&stage), "{size:?}\n{}", stage.app.text());
        stage.enter("syd");
        assert!(!stage.shows(INVITES) && stage.shows("golden hour"), "{size:?}\n{}", stage.app.text());
    }
}

#[test]
fn the_time_until_the_golden_hour_is_right_in_the_night_the_clocks_change() {
    let stage = living_in("Australia/Sydney", (130, 40));
    time(&stage, date(2026, 10, 4), 1, 50);
    let line = stage.line_with("golden hour");
    assert!(line.contains("06:13-") && line.contains("in 3h23m"), "{line}");
}
