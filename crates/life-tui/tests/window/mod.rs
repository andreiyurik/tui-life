use super::{PALETTE, Stage};
use jiff::civil::date;
use life_core::views::CalendarView;
use life_tui::canvas::Area;
use life_tui::page::Page;
use life_tui::screen::RowId;
use life_tui::theme::{Palette, Rgb};
use life_tui::typing_window::paper;
use std::time::Duration;

const LIGHT: &str = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
    yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
const PALE: &str =
    "accent = \"#eeee00\"\nbackground = \"#eff1f5\"\nforeground = \"#9ca0b0\"\nmuted = \"#dddddd\"";
const WINDOWS: [(u16, u16); 4] = [(80, 24), (130, 40), (200, 55), (60, 17)];

fn rgb(color: opentui::prelude::Color) -> Rgb {
    Rgb(color.r, color.g, color.b)
}

impl Stage {
    fn window(&self) -> Option<Area> {
        let frame = self.app.text();
        let rows: Vec<Vec<char>> = frame.lines().map(|line| line.chars().collect()).collect();
        let at = |corner: char| {
            let (y, row) = rows.iter().enumerate().find(|(_, row)| row.contains(&corner))?;
            Some((row.iter().position(|one| *one == corner)? as i32, y as i32))
        };
        let ((left, top), (right, bottom)) = (at('╭')?, at('╯')?);
        Some(Area::new(left, top, right - left + 1, bottom - top + 1))
    }

    fn open_window(&self) -> Area {
        self.press(&["a"]);
        self.window().unwrap_or_else(|| panic!("no window in\n{}", self.app.text()))
    }

    fn color_of_the_border(&self) -> Option<Rgb> {
        let window = self.window()?;
        self.app.render().cell(window.x as u32, window.y as u32).map(|cell| rgb(cell.fg))
    }

    fn click_words(&self, words: &str) {
        let frame = self.app.text();
        let (y, line) = frame.lines().enumerate().find(|(_, line)| line.contains(words)).unwrap();
        let x = line[..line.find(words).unwrap()].chars().count();
        self.app.click(x as u16, y as u16);
        self.settle();
    }
}

#[test]
fn the_window_stands_a_third_from_the_top_with_its_title_and_keys_in_the_border() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        let window = stage.open_window();
        let (width, height) = (i32::from(size.0), i32::from(size.1));
        assert_eq!(window.width, 96.min(width - 2), "{size:?}");
        assert!((window.x - (width - window.right())).abs() <= 1, "{size:?}");
        assert_eq!(window.y, (height - window.height) / 3, "{size:?}");
        assert_eq!(window.height, if height < 30 { 5 } else { 7 }, "{size:?}");
        assert!(stage.line_with("╭").contains("╭─ Add ─"));
        let below = stage.line_with("╯");
        assert!(below.contains("╰─ Enter save ─ Tab shows more ─") && below.contains("─ Esc close ─╯"));
        assert!(stage.shows("› Try: Call Anna tomorrow") && stage.shows("○ task   today"));
    }
}

#[test]
fn the_window_never_moves_while_typing() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        let before = stage.open_window();
        for letter in
            "Позвонить Anna @tomorrow ~work/web #calls 15:00 for 45m coffee 4 usd weight goal".chars()
        {
            stage.app.type_text(&letter.to_string());
            stage.settle();
            let now = stage.window().unwrap();
            assert_eq!((now.x, now.y, now.width), (before.x, before.y, before.width), "{size:?} {letter}");
            assert!(now.bottom() <= i32::from(size.1) - 2, "{size:?} {}", stage.app.text());
        }
    }
}

#[test]
fn what_was_understood_lights_up_while_typing() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    for (typed, understood) in [
        ("Call Anna tomorrow 15:00 for 45m", "○ task   Mon 28 Dec   15:00   45 min"),
        ("Call Anna !high #calls ~work", "○ task   today   in Work   #calls   high priority"),
        ("9:30 Dentist @fri", "◆ event   Fri 1 Jan   09:30"),
        ("lunch 12 usd #food", "◆ expense   today   12 USD   food"),
        ("Позвонить маме завтра", "○ task   Mon 28 Dec"),
        ("weight 80.2", "◆ measurement   today   Weight 80.2 kg"),
        ("book Dune", "◆ book   to the library"),
        ("- An idea", "◆ note   today"),
    ] {
        stage.press(&["ctrl+u"]);
        assert!(stage.shows("Try: "));
        stage.app.type_text(typed);
        stage.settle();
        assert!(stage.shows(understood), "{typed}\n{}", stage.app.text());
        assert!(!stage.shows("Try: ") && !stage.shows("shows more"), "{typed}");
    }
}

#[test]
fn the_window_leaves_the_chosen_day_and_hour_in_sight() {
    for size in [(80, 24), (130, 40), (200, 55)] {
        for view in CalendarView::ALL {
            let stage = Stage::new(size.0, size.1, Page::Calendar, true);
            stage.ui.screen().update(|screen| {
                screen.tasks.views.calendar_mut().view = Some(view);
                screen.show_view(view);
            });
            stage.settle();
            for step in 0..14 {
                stage.press(&[if step % 2 == 0 { "j" } else { "l" }]);
                let chosen = stage.ui.screen().with(|screen| screen.chosen_place.get());
                let chosen = chosen.unwrap_or_else(|| panic!("{size:?} {view:?}\n{}", stage.app.text()));
                stage.press(&["a", "ctrl+u"]);
                let window = stage.window().unwrap();
                let is_apart = window.bottom() <= chosen.y
                    || chosen.bottom() <= window.y
                    || window.right() <= chosen.x
                    || chosen.right() <= window.x;
                assert!(is_apart, "{size:?} {view:?} {chosen:?} {window:?}\n{}", stage.app.text());
                stage.press(&["escape"]);
            }
        }
    }
}

#[test]
fn the_border_draws_itself_once_and_then_nothing_repaints() {
    let stage = Stage::demo(Page::Cockpit);
    stage.app.press("a");
    let first = stage.app.text();
    assert!(!first.contains('╭') && first.contains("Add") && first.contains("Esc close"), "{first}");
    stage.app.type_text("Call");
    assert_eq!(stage.ui.capture_text(), "Call");
    stage.app.idle(Duration::from_millis(80));
    let half = stage.app.text();
    assert!(half.contains("───") && !half.contains('╭'), "{half}");
    stage.app.idle(Duration::from_millis(120));
    assert!(stage.window().is_some());
    stage.app.idle(Duration::from_secs(2));
    assert_eq!(stage.app.idle(Duration::from_secs(10)).frames, 0);
}

#[test]
fn saving_flashes_green_once_and_the_next_key_is_not_lost() {
    let stage = Stage::demo(Page::Cockpit);
    let palette = Palette::default().on_paper(paper(Palette::default()));
    stage.press(&["a"]);
    assert_eq!(stage.color_of_the_border(), Some(palette.accent));
    stage.app.type_text("Buy stamps");
    stage.app.press("enter");
    assert_eq!(stage.color_of_the_border(), Some(palette.good));
    assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Buy stamps"));
    stage.app.press("a");
    stage.app.type_text("Buy envelopes");
    assert_eq!(stage.ui.capture_text(), "Buy envelopes");
    stage.settle();
    assert_eq!(stage.color_of_the_border(), Some(palette.accent));
    stage.app.press("enter");
    stage.app.press("2");
    assert_eq!(stage.page(), Page::Tasks);
    stage.app.idle(Duration::from_millis(250));
    assert_eq!(stage.window(), None);
    stage.app.idle(Duration::from_secs(8));
    assert_eq!(stage.app.idle(Duration::from_secs(10)).frames, 0);
}

#[test]
fn a_click_while_the_window_flashes_reaches_the_page() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    let window = stage.window().unwrap();
    stage.app.type_text("Buy stamps");
    stage.app.press("enter");
    stage.app.click(window.x as u16 + 5, window.y as u16 + 2);
    assert_eq!(stage.window(), None);
}

#[test]
fn a_refused_line_stays_and_turns_the_border_until_it_is_changed() {
    let stage = Stage::demo(Page::Health);
    let palette = Palette::default().on_paper(paper(Palette::default()));
    stage.select(RowId::Measure("weight".to_owned()));
    stage.press(&["a", "enter"]);
    assert!(stage.ui.is_typing() && stage.shows("Nothing added yet"));
    assert_eq!(stage.color_of_the_border(), Some(palette.warn));
    stage.app.type_text("80.2");
    stage.settle();
    assert_eq!(stage.color_of_the_border(), Some(palette.accent));
    stage.press(&["enter"]);
    assert_eq!(stage.saved().health.weight.unwrap().value, 80.2);
}

#[test]
fn everything_in_the_border_works_by_click() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.click_words("Tab shows more");
    assert!(stage.shows("weight 82.4"), "{}", stage.app.text());
    stage.click_words("target weight 78");
    assert_eq!(stage.ui.capture_text(), "target ");
    stage.click_words("Esc close");
    assert!(!stage.ui.is_typing() && stage.window().is_none());
    stage.press(&["a"]);
    stage.app.type_text("Buy stamps");
    stage.click_words("Enter save");
    assert!(!stage.ui.is_typing());
    assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Buy stamps"));
}

#[test]
fn a_click_in_the_text_puts_the_cursor_there_and_a_click_beside_keeps_the_text() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("Buy stamps");
    stage.settle();
    stage.click_words("stamps");
    stage.app.type_text("red ");
    assert_eq!(stage.ui.capture_text(), "Buy red stamps");
    let window = stage.window().unwrap();
    stage.app.click(window.x as u16 + 40, window.y as u16 + 1);
    stage.app.click(3, 1);
    stage.settle();
    stage.app.type_text("two ");
    assert!(stage.ui.is_typing());
    assert_eq!(stage.ui.capture_text(), "Buy red two stamps");
}

#[test]
fn every_kind_of_line_has_its_own_title() {
    let stage = Stage::demo(Page::Cockpit);
    for (keys, title) in [
        (&["a"][..], "─ Add ─"),
        (&["i"], "─ Edit ─"),
        (&["A"], "─ Subtask ─"),
        (&["4", "g", "d"], "─ Go to a day ─"),
        (&["6", "j", "j", "a"], "─ Measurement ─"),
        (&["2", "a"], "─ Add ─"),
    ] {
        stage.press(keys);
        assert!(stage.shows(title), "{keys:?}\n{}", stage.app.text());
        stage.press(&["escape"]);
    }
}

#[test]
fn every_word_in_the_window_is_readable_in_every_theme() {
    let themes = [LIGHT, PALE].map(|theme| Palette::from_colors(theme).unwrap());
    for palette in themes.into_iter().chain([Palette::default()]) {
        PALETTE.set(palette);
        for size in WINDOWS {
            let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
            for typed in ["", "Call Anna tomorrow 15:00 ~wo", "goal", "lunch 12 usd", "Buy it 1..2..3 usd"] {
                stage.press(&["a"]);
                stage.app.type_text(typed);
                stage.settle();
                let window = stage.window().unwrap();
                let frame = stage.app.render();
                for y in window.y..window.bottom() {
                    for x in window.x..window.right() {
                        let cell = frame.cell(x as u32, y as u32).unwrap();
                        if cell.symbol.chars().any(char::is_alphanumeric) {
                            let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                            assert!(contrast >= 4.5, "{size:?} {typed} {contrast}\n{}", stage.app.text());
                        }
                    }
                }
                let beside = frame.cell(window.x as u32 + 5, window.y as u32 + 1).unwrap();
                assert_eq!(rgb(beside.bg), paper(palette));
                stage.press(&["escape"]);
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn the_page_is_dimmed_under_the_window_the_finder_the_keys_and_a_form() {
    let stage = Stage::demo(Page::Tasks);
    let color = || rgb(stage.app.render().cell(5, 1).unwrap().fg);
    let usual = color();
    for (open, close) in [("a", "escape"), ("/", "escape"), ("?", "escape"), ("e", "escape")] {
        stage.press(&[open]);
        assert_ne!(color(), usual, "{open}");
        stage.press(&[close]);
        assert_eq!(color(), usual, "{open}");
    }
}

#[test]
fn a_tiny_window_keeps_the_plain_line_at_the_bottom() {
    for size in [(59, 24), (80, 16), (40, 12), (24, 8)] {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        stage.press(&["a"]);
        assert_eq!(stage.window(), None);
        stage.app.type_text("Call");
        stage.settle();
        let frame = stage.app.text();
        let line = frame.lines().position(|line| line.contains("› Call")).unwrap();
        assert!(line >= usize::from(size.1) - 5, "{size:?}\n{frame}");
        stage.press(&["enter"]);
        assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Call"));
    }
}

#[test]
fn a_resize_keeps_the_text_and_places_the_window_anew() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("Buy stamps");
    stage.app.resize(80, 24);
    stage.settle();
    assert_eq!(stage.window().unwrap(), Area::new(1, 6, 78, 5));
    stage.app.resize(50, 24);
    stage.settle();
    assert!(stage.window().is_none() && stage.shows("› Buy stamps"));
    stage.press(&["enter"]);
    assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Buy stamps"));
}

#[test]
fn a_resize_in_the_calendar_keeps_the_chosen_day_in_sight() {
    let stage = Stage::demo(Page::Calendar);
    stage.press(&["a"]);
    for size in [(200, 55), (80, 24), (130, 40)] {
        stage.app.resize(size.0, size.1);
        stage.settle();
        let chosen = stage.ui.screen().with(|screen| screen.chosen_place.get()).unwrap();
        let window = stage.window().unwrap();
        assert!(window.bottom() <= chosen.y || chosen.bottom() <= window.y, "{size:?}");
    }
}

#[test]
fn a_task_added_on_a_chosen_day_goes_there() {
    let stage = Stage::demo(Page::Calendar);
    stage.press(&["g", "d"]);
    assert!(stage.shows("Enter open"));
    stage.enter("12 jan");
    stage.press(&["a"]);
    assert!(stage.shows("○ task   Tue 12 Jan"), "{}", stage.app.text());
    stage.enter("Call Anna");
    assert_eq!(stage.planned("Call Anna"), Some(date(2027, 1, 12)));
    assert!(matches!(stage.selected(), RowId::Entry(_)));
}

impl Stage {
    fn chosen_on_calendar(&self) -> Area {
        let chosen = self.ui.screen().with(|screen| screen.chosen_place.get());
        chosen.unwrap_or_else(|| panic!("nothing chosen in\n{}", self.app.text()))
    }

    fn row_of_the_input(&self) -> usize {
        self.app.text().lines().position(|line| line.contains("│  › ")).unwrap()
    }
}

fn is_apart(one: Area, two: Area) -> bool {
    one.bottom() <= two.y || two.bottom() <= one.y || one.right() <= two.x || two.right() <= one.x
}

#[test]
fn an_open_list_never_covers_the_chosen_day_or_hour() {
    for size in [(80, 24), (130, 40), (200, 55)] {
        for view in CalendarView::ALL {
            let stage = Stage::new(size.0, size.1, Page::Calendar, true);
            stage.ui.screen().update(|screen| {
                screen.tasks.views.calendar_mut().view = Some(view);
                screen.show_view(view);
            });
            stage.settle();
            for day in ["", "4 jan", "13 jan", "20 jan", "30 jan", "13 sep"] {
                if !day.is_empty() {
                    stage.press(&["g", "d"]);
                    stage.enter(day);
                }
                for keys in [&[][..], &["j", "j", "j"], &["j", "j", "j", "j"], &["k", "k", "k", "k", "k"]] {
                    stage.press(keys);
                    stage.press(&["a"]);
                    stage.app.type_text("Call Anna ");
                    stage.settle();
                    let row = stage.row_of_the_input();
                    let closed = stage.window().unwrap();
                    for typed in ["@", "", "tab"] {
                        match typed {
                            "@" => stage.app.type_text("@"),
                            "" => stage.app.press("ctrl+u"),
                            key => stage.app.press(key),
                        }
                        stage.settle();
                        let (chosen, window) = (stage.chosen_on_calendar(), stage.window().unwrap());
                        let told = format!("{size:?} {view:?} {day} {keys:?} {typed}\n{}", stage.app.text());
                        assert!(is_apart(window, chosen), "{chosen:?} {window:?} {told}");
                        assert_eq!(stage.row_of_the_input(), row, "{told}");
                        assert!(typed.is_empty() || window.height >= closed.height + 3, "{told}");
                        assert!(window.y >= 0 && window.bottom() <= i32::from(size.1) - 2, "{told}");
                    }
                    stage.press(&["escape"]);
                }
            }
        }
    }
}

#[test]
fn a_small_window_stands_under_the_chosen_hour_and_not_on_the_names_of_the_days() {
    let stage = Stage::new(80, 24, Page::Calendar, true);
    stage.press(&["g", "d"]);
    stage.enter("20 jan");
    for _ in 0..12 {
        stage.press(&["a"]);
        let (chosen, window) = (stage.chosen_on_calendar(), stage.window().unwrap());
        assert!(window.y >= 5, "{chosen:?} {window:?}\n{}", stage.app.text());
        assert!(chosen.bottom() + 10 > 22 || window.y >= chosen.bottom(), "{}", stage.app.text());
        stage.press(&["escape", "j"]);
    }
}

#[test]
fn enter_is_told_to_take_while_a_suggestion_is_chosen() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a", "tab"]);
    assert!(stage.shows("Enter save"));
    stage.press(&["down", "down"]);
    assert!(stage.shows("Enter take") && !stage.shows("Enter save"));
    stage.press(&["enter"]);
    assert!(stage.ui.is_typing() && stage.shows("Enter save") && !stage.shows("Enter take"));
}

#[test]
fn a_finished_currency_is_not_continued() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("coffee 4 us");
    stage.settle();
    assert!(stage.shows("usdt"));
    stage.app.type_text("d");
    stage.settle();
    assert!(!stage.shows("usdt") && !stage.shows("usdc"), "{}", stage.app.text());
}

#[test]
fn a_day_that_is_not_understood_keeps_the_window_and_the_text() {
    let stage = Stage::demo(Page::Calendar);
    let palette = Palette::default().on_paper(paper(Palette::default()));
    stage.press(&["g", "d"]);
    stage.enter("blah");
    assert!(stage.ui.is_typing() && stage.shows("blah is not a day"), "{}", stage.app.text());
    assert_eq!(stage.ui.capture_text(), "blah");
    assert_eq!(stage.color_of_the_border(), Some(palette.warn));
    assert!(stage.shows("Go to a day"));
    stage.press(&["ctrl+u"]);
    stage.enter("12 jan");
    assert!(!stage.ui.is_typing());
    assert_eq!(stage.ui.screen().with(|screen| screen.calendar.day), date(2027, 1, 12));
}

#[test]
fn up_brings_back_the_line_that_escape_left_and_it_is_told_once() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("Call Anna tomorrow");
    stage.press(&["escape"]);
    assert!(!stage.ui.is_typing());
    stage.press(&["a"]);
    assert_eq!(stage.ui.capture_text(), "");
    assert!(stage.shows("Up brings back: Call Anna tomorrow"), "{}", stage.app.text());
    stage.press(&["escape", "a"]);
    assert!(!stage.shows("Up brings back"));
    stage.press(&["up"]);
    assert_eq!(stage.ui.capture_text(), "Call Anna tomorrow");
    assert!(stage.shows("○ task   Mon 28 Dec"));
    stage.press(&["enter"]);
    assert_eq!(stage.planned("Call Anna"), Some(date(2026, 12, 28)));
    stage.press(&["a", "up"]);
    assert_eq!(stage.ui.capture_text(), "");
}

#[test]
fn a_long_list_tells_how_much_is_below_and_the_wheel_scrolls_it() {
    let stage = Stage::new(80, 24, Page::Cockpit, true);
    stage.press(&["a", "tab"]);
    let first = stage.line_with("↓");
    assert!(first.contains(" more"), "{}", stage.app.text());
    let window = stage.window().unwrap();
    let wheel = |code: u8| {
        stage.app.feed(format!("\x1b[<{code};{};{}M", window.x + 10, window.y + 7).as_bytes());
        stage.settle();
    };
    wheel(65);
    wheel(65);
    assert_ne!(stage.line_with("↓"), first);
    assert!(stage.shows("Enter save"));
    for _ in 0..40 {
        wheel(65);
    }
    assert!(!stage.app.text().lines().any(|line| line.contains('↓') && line.contains(" more")));
    for _ in 0..50 {
        wheel(64);
    }
    assert_eq!(stage.line_with("↓"), first);
}

#[test]
fn a_saved_line_says_so_in_the_border() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("Buy stamps");
    stage.app.press("enter");
    assert!(stage.app.text().contains("✓ Saved"));
    stage.settle();
    assert!(!stage.shows("✓ Saved"));
}

#[test]
fn lines_pasted_with_carriage_returns_stay_apart() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.feed(b"\x1b[200~Call Olga\rBuy stamps\x1b[201~");
    stage.settle();
    assert!(stage.shows("○ 2 tasks"), "{}", stage.app.text());
}
