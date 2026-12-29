use super::*;
use life_tui::habits::OnHabit;
use life_tui::theme::Rgb;

const SIZES: [(u16, u16); 9] =
    [(300, 80), (200, 55), (130, 40), (118, 30), (100, 9), (80, 24), (60, 20), (40, 12), (24, 8)];
const LIGHT: &str = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
    yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";

impl Stage {
    fn rows_marked(&self) -> Vec<(i32, i32, RowId)> {
        let rows = self.hits().into_iter().filter_map(|((x, y), hit)| match hit {
            Hit::Row(id) => Some((i32::from(x), i32::from(y), id)),
            _ => None,
        });
        rows.collect()
    }

    fn colors_at(&self, x: u16, y: u16) -> (Rgb, Rgb) {
        let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
        let frame = self.app.render();
        let cell = frame.cell(u32::from(x), u32::from(y)).unwrap();
        (rgb(cell.fg), rgb(cell.bg))
    }
}

#[test]
fn every_text_of_the_notebook_is_readable_on_its_paper_and_the_dots_stay_weak() {
    let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(LIGHT).unwrap()] {
        PALETTE.set(palette);
        for size in [(130, 40), (80, 24), (118, 30), (200, 55)] {
            let stage = Stage::new(size.0, size.1, Page::Journal, true);
            for keys in [&[][..], &["tab"], &["tab"], &["tab"], &["l"], &["h", "h"]] {
                stage.press(keys);
                let frame = stage.app.render();
                for (x, y) in
                    (3..u32::from(size.1) - 1).flat_map(|y| (0..u32::from(size.0)).map(move |x| (x, y)))
                {
                    let cell = frame.cell(x, y).unwrap();
                    let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                    let told = format!("{size:?} {keys:?} {x} {y} {} {contrast}", cell.symbol);
                    if cell.symbol.chars().any(char::is_alphanumeric) {
                        let hit = stage.ui.screen().with(|screen| screen.hit(x as i32, y as i32));
                        let month = stage.shown_month().month();
                        let is_beside = matches!(hit, Some(Hit::Day(day)) if day.month() != month);
                        assert!(
                            contrast >= if is_beside { 3.0 } else { 4.5 },
                            "{told}\n{}",
                            stage.app.text()
                        );
                    }
                    if cell.symbol == "·" {
                        assert!(contrast < 2.0, "{told}");
                    }
                }
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn no_dot_touches_a_word() {
    for size in SIZES {
        let stage = Stage::new(size.0, size.1, Page::Journal, true);
        let text = stage.app.text();
        for line in text.lines().skip(3).filter(|line| !line.contains('■') && !line.contains('▣')) {
            let signs: Vec<char> = line.chars().collect();
            for at in (1..signs.len().saturating_sub(1)).filter(|at| signs[*at] == '·') {
                let is_beside_a_word = [signs[at - 1], signs[at + 1]].iter().any(|sign| *sign != ' ');
                assert!(!is_beside_a_word, "{size:?} {line}");
            }
        }
    }
}

#[test]
fn nothing_of_the_notebook_is_marked_in_the_header_or_the_footer() {
    for fill in [true, false] {
        for size in SIZES {
            let stage = Stage::new(size.0, size.1, Page::Journal, fill);
            stage.press(&["g", "g"]);
            let footer = i32::from(size.1) - 2;
            for (x, y, id) in stage.rows_marked() {
                let is_inside = (3..footer).contains(&y) && (1..i32::from(size.0) - 1).contains(&x);
                assert!(is_inside, "{size:?} {id:?} {x} {y}\n{}", stage.app.text());
            }
        }
    }
}

#[test]
fn the_ribbon_grows_away_from_today_and_brings_back() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Journal, true);
        let on_the_page = |((_, y), hit): &((u16, u16), Hit)| *y >= 3 && *hit == Hit::Today;
        let ((x, top), _) = stage.hits().into_iter().find(on_the_page).unwrap();
        let rows = |stage: &Stage| {
            let is_ribbon = |y: &u16| {
                let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(*y)));
                hit == Some(Hit::Today)
            };
            (3..size.1).filter(is_ribbon).count()
        };
        let on_today = rows(&stage);
        stage.press(&["l", "l"]);
        assert!(rows(&stage) > on_today, "{size:?}\n{}", stage.app.text());
        stage.app.click(x, top);
        stage.settle();
        assert_eq!(stage.shown_day(), TODAY);
    }
}

#[test]
fn a_planned_day_stands_on_the_left_page_and_not_again_in_later() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Journal, true);
        let planned = stage.entry("Lunch with Marta");
        stage.press(&["l", "l"]);
        assert_eq!(stage.selected(), planned);
        assert!(stage.shows("Tuesday"));
        let frame = stage.app.text();
        assert_eq!(frame.matches("Lunch with Marta").count(), 1, "{frame}");
        assert_eq!(
            stage.ui.screen().with(|screen| screen.rows()).iter().filter(|id| **id == planned).count(),
            1
        );
    }
}

#[test]
fn an_empty_line_of_the_day_adds_there() {
    let stage = Stage::demo(Page::Journal);
    stage.press(&["l", "l", "l"]);
    let day = stage.shown_day();
    stage.click(&Hit::AddHere);
    assert!(stage.ui.is_typing());
    stage.enter("Water the garden");
    assert_eq!(stage.planned("Water the garden"), Some(day));
}

#[test]
fn later_shows_the_nearest_first_and_counts_the_rest() {
    let stage = Stage::new(130, 40, Page::Journal, false);
    for day in 1..=30 {
        stage.add(&format!("Thing {day} @2027-01-{day:02}"));
    }
    stage.press(&["escape"]);
    stage.select(stage.entry("Thing 1"));
    assert!(stage.shows("Friday      •  Thing 1") && !stage.shows("•  Thing 30"), "{}", stage.app.text());
    let heading = stage.line_with("Later");
    let more: i32 = heading.split_whitespace().rev().nth(1).unwrap().parse().unwrap();
    let shown = stage.app.text().lines().filter(|line| line.contains("•  Thing ")).count() as i32;
    assert_eq!(shown + more, 30, "{}", stage.app.text());
    let turn = stage.hits().into_iter().map(|(_, hit)| hit).find(|hit| matches!(hit, Hit::Turn(..))).unwrap();
    stage.click(&turn);
    assert!(!stage.shows("Friday      •  Thing 1"), "{}", stage.app.text());
}

#[test]
fn a_dropped_thing_is_selected_again_when_it_comes_back() {
    let stage = Stage::demo(Page::Journal);
    let task = stage.entry("Send the invoice to Acme");
    stage.select(task.clone());
    stage.press(&["d", "d"]);
    assert!(!stage.shows("!  Send the invoice"));
    stage.press(&["u"]);
    assert_eq!(stage.selected(), task);
}

#[test]
fn a_task_is_dragged_from_the_left_page_onto_a_day() {
    let stage = Stage::new(130, 40, Page::Journal, true);
    let task = stage.entry("Send the invoice to Acme");
    stage.drag(&Hit::Row(task), &Hit::Day(date(2026, 12, 31)));
    assert_eq!(stage.planned("Send the invoice to Acme"), Some(date(2026, 12, 31)));
}

#[test]
fn a_narrow_page_keeps_the_habits_in_a_line_and_names_what_is_below() {
    let stage = Stage::new(80, 24, Page::Journal, true);
    let habits = stage.line_with("Habits  ");
    assert!(habits.contains("Train") && habits.contains("Water"), "{habits}");
    assert!(stage.line_with("of 365").contains("Later ↓"));
    let mut press = stage.hits().into_iter().map(|(_, hit)| hit);
    let press = press.find(|hit| matches!(hit, Hit::OnHabit(OnHabit::Press, _))).unwrap();
    let before = stage.saved().today.habits[0].done_today;
    stage.click(&press);
    assert_ne!(stage.saved().today.habits[0].done_today, before);
}

#[test]
fn an_empty_notebook_says_how_to_begin_on_both_pages() {
    let stage = Stage::new(130, 40, Page::Journal, false);
    assert!(stage.shows("Nothing planned yet. Press a to add the first thing."), "{}", stage.app.text());
    assert!(stage.shows("Press a: Renew the passport @2027-03"));
    assert_eq!(stage.colors_at(20, 20).1, life_tui::notebook::paper(PALETTE.get()));
}

fn with_leftovers(size: (u16, u16), page: Page) -> Stage {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
    let task = |reference: &str, text: &str, day: &str| {
        let fields = fields! { "type": "task", "text": text, "day": day, "state": "open" };
        Change::set("entry", reference, fields)
    };
    let habit = fields! { "title": "Train", "per_week": 3, "state": "active", "since": "2026-12-01" };
    let changes = vec![
        task("own", "Own task", "2026-12-27"),
        task("one", "Left one", "2026-12-22"),
        task("two", "Left two", "2026-12-23"),
        task("three", "Left three", "2026-12-24"),
        Change::set("habit", "train", habit),
    ];
    store.commit(Author::Me, changes).unwrap();
    Stage::with(folder, store, size, page, false)
}

#[test]
fn after_a_left_thing_is_answered_the_next_one_is_selected_and_the_last_leaves_nothing_to_harm() {
    for page in [Page::Journal, Page::Cockpit] {
        for size in [(130, 40), (80, 24)] {
            for key in [&["t"][..], &[">"], &["d", "d"]] {
                let stage = with_leftovers(size, page);
                stage.select(RowId::Leftover("two".to_owned()));
                for next in ["three", "one"] {
                    stage.press(key);
                    assert_eq!(stage.selected(), RowId::Leftover(next.to_owned()), "{page:?} {key:?}");
                }
                stage.press(key);
                let selected = stage.ui.screen().with(|screen| screen.selected().cloned());
                assert!(matches!(selected, None | Some(RowId::Calendar)), "{page:?} {size:?} {selected:?}");
                let before = stage.saved();
                stage.press(key);
                assert_eq!(stage.saved(), before, "{page:?} {size:?} {key:?}");
            }
        }
    }
}

#[test]
fn a_left_thing_dragged_onto_the_day_above_is_planned_for_it() {
    let stage = with_leftovers((130, 40), Page::Journal);
    stage.drag(&Hit::Row(RowId::Leftover("one".to_owned())), &Hit::Row(RowId::Entry("own".to_owned())));
    assert_eq!(stage.planned("Left one"), Some(TODAY));
    stage.drag(&Hit::Row(RowId::Entry("own".to_owned())), &Hit::Row(RowId::Entry("one".to_owned())));
    assert_eq!(stage.planned("Own task"), Some(TODAY));
}

#[test]
fn a_second_click_on_the_same_spot_adds_to_the_day_that_was_clicked_first() {
    let stage = Stage::demo(Page::Journal);
    let day = date(2027, 1, 4);
    let (x, y) = stage.place_of(&Hit::Day(day));
    stage.app.click(x, y);
    stage.app.click(x, y);
    stage.settle();
    assert_eq!(stage.shown_day(), day);
    assert!(stage.ui.is_typing());
    stage.enter("Buy a map");
    assert_eq!(stage.planned("Buy a map"), Some(day));
    let stage = Stage::demo(Page::Journal);
    stage.app.click(x, y);
    stage.app.idle(Duration::from_secs(1));
    let under = stage.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y)));
    stage.app.click(x, y);
    stage.settle();
    assert_eq!(under, Some(Hit::Day(stage.shown_day())));
    assert_ne!(stage.shown_day(), day);
}

#[test]
fn a_habit_of_a_past_day_is_ticked_on_the_page_of_that_day() {
    for size in [(130, 40), (80, 24)] {
        let stage = with_leftovers(size, Page::Journal);
        let yesterday = date(2026, 12, 26);
        let is_done = || stage.saved().today.habits[0].on(yesterday).is_done();
        stage.press(&["h"]);
        let row = RowId::HabitDay("train".to_owned(), yesterday);
        assert!(stage.shows("□  Train"), "{}", stage.app.text());
        stage.select(row.clone());
        stage.press(&["space"]);
        assert!(is_done() && stage.shows("■  Train"), "{}", stage.app.text());
        assert_eq!(stage.selected(), row);
        stage.click(&Hit::OnHabit(OnHabit::Press, row.clone()));
        assert!(!is_done());
        stage.press(&["h"]);
        assert_eq!(stage.selected(), RowId::HabitDay("train".to_owned(), date(2026, 12, 25)));
        stage.press(&["l", "l"]);
        assert_eq!(stage.selected(), RowId::Habit("train".to_owned()));
        stage.press(&["l"]);
        assert!(!stage.shows("□  Train"), "{}", stage.app.text());
    }
}

#[test]
fn habits_stand_once_on_a_small_page_and_a_chosen_calendar_has_a_frame() {
    let stage = Stage::new(80, 24, Page::Journal, true);
    let name = stage.saved().today.habits[0].title.clone();
    for _ in 0..24 {
        assert!(stage.app.text().matches(name.as_str()).count() <= 1, "{}", stage.app.text());
        stage.press(&["j"]);
    }
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Journal, true);
        assert!(!stage.shows("╭"));
        stage.select(RowId::Calendar);
        assert!(stage.shows("╭") && stage.shows("╯"), "{}", stage.app.text());
    }
}

#[test]
fn a_date_in_later_keeps_its_distance_from_the_mark_and_a_note_has_its_own() {
    let stage = Stage::new(130, 40, Page::Journal, false);
    stage.add("Pay the insurance @2027-09-17");
    stage.add("note Ideas for the trip @2027-09-18");
    assert!(stage.shows("17 Sep") && stage.shows("•  Pay the insurance"), "{}", stage.app.text());
    assert!(stage.shows("–  Ideas for the trip"), "{}", stage.app.text());
    assert!(!stage.shows("Sep•") && !stage.shows("Sep–") && !stage.shows("September•"));
}

#[test]
fn a_day_in_words_is_told_under_the_field_and_kept() {
    let stage = Stage::demo(Page::Journal);
    for (typed, day) in [
        ("Call Olga on friday", date(2027, 1, 1)),
        ("Buy a ticket 15 jan", date(2027, 1, 15)),
        ("Позвонить маме завтра", date(2026, 12, 28)),
        ("Зайти в банк в пятницу", date(2027, 1, 1)),
    ] {
        stage.press(&["a", "ctrl+u"]);
        stage.app.type_text(typed);
        stage.settle();
        let told = if day == date(2026, 12, 28) {
            "tomorrow".to_owned()
        } else {
            day.strftime("%-d %B").to_string()
        };
        assert!(stage.shows(&told), "{typed}\n{}", stage.app.text());
        stage.press(&["enter"]);
        let words = typed.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
        let title = words.trim_end_matches(" on").trim_end_matches(" завтра");
        assert_eq!(stage.planned(title), Some(day), "{typed}");
    }
    stage.add("Plan friday with Anna");
    assert_ne!(stage.planned("Plan friday with Anna"), Some(date(2027, 1, 1)));
}
