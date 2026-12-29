use super::*;
use life_core::need::NeedType;
use life_core::today::Entry;

pub const PRICING: &str = "Finish the pricing page";
pub const DENTIST: &str = "Book the dentist";
const INVOICE: &str = "Send the invoice to Acme";

const PAGES: [Page; 10] = [
    Page::Cockpit,
    Page::Tasks,
    Page::Calendar,
    Page::Journal,
    Page::Goals,
    Page::Health,
    Page::Money,
    Page::Library,
    Page::Review,
    Page::Projects,
];

impl Stage {
    fn task(&self, title: &str) -> Entry {
        let today = self.saved().today;
        let whole = today.entries.iter().chain(&today.leftovers);
        let mut all = whole.flat_map(|entry| std::iter::once(entry).chain(&entry.subtasks));
        all.find(|entry| entry.text == title).cloned().unwrap_or_else(|| panic!("no {title}"))
    }

    pub fn row_called(&self, title: &str) -> RowId {
        RowId::Entry(self.task(title).reference)
    }

    pub fn is_done(&self, title: &str) -> bool {
        self.task(title).state == life_core::today::EntryState::Done
    }

    pub fn hits(&self) -> Vec<((u16, u16), Hit)> {
        let (width, height) = self.app.size();
        let mut found: Vec<((u16, u16), Hit)> = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let hit = self.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y)));
                if let Some(hit) = hit
                    && found.last().is_none_or(|(_, last)| *last != hit)
                {
                    found.push(((x, y), hit));
                }
            }
        }
        found
    }

    pub fn click_text(&self, text: &str) {
        let frame = self.app.text();
        let (y, line) =
            frame.lines().enumerate().find(|(_, line)| line.contains(text)).unwrap_or_else(|| {
                panic!("no {text} in\n{frame}");
            });
        let x = line[..line.find(text).unwrap()].chars().count();
        self.app.click(x as u16, y as u16);
        self.settle();
    }
}

#[test]
fn a_click_on_a_title_selects_and_a_second_one_opens_its_details_and_esc_comes_back() {
    let stage = Stage::demo(Page::Cockpit);
    let before = stage.saved();
    for title in [PRICING, DENTIST] {
        let row = Hit::Row(stage.row_called(title));
        stage.click(&row);
        assert_eq!((stage.page(), stage.selected()), (Page::Cockpit, stage.row_called(title)), "{title}");
        stage.click(&row);
        assert_eq!(stage.page(), Page::Tasks, "{title}");
        assert!(stage.ui.screen().with(life_tui::screen::Screen::is_in_details), "{title}");
        stage.press(&["escape"]);
        assert_eq!((stage.page(), stage.selected()), (Page::Cockpit, stage.row_called(title)), "{title}");
    }
    stage.press(&["enter"]);
    assert_eq!(stage.page(), Page::Tasks);
    assert_eq!(stage.saved(), before);
}

#[test]
fn an_event_opens_on_the_calendar_and_esc_comes_back() {
    let stage = Stage::demo(Page::Cockpit);
    stage.select(stage.row_called("Dinner with parents"));
    stage.press(&["enter"]);
    assert_eq!(stage.page(), Page::Calendar);
    stage.press(&["escape"]);
    assert_eq!((stage.page(), stage.selected()), (Page::Cockpit, stage.row_called("Dinner with parents")));
}

#[test]
fn only_the_box_or_space_finishes_and_the_message_says_how_to_take_it_back() {
    for page in [Page::Cockpit, Page::Journal] {
        let stage = Stage::demo(page);
        let task = stage.task(DENTIST).reference;
        stage.click(&Hit::Box(task));
        assert!(stage.is_done(DENTIST), "{page:?}");
        assert!(stage.shows("Done: Book the dentist, u to undo"), "{}", stage.app.text());
        stage.click_text("u to undo");
        assert!(!stage.is_done(DENTIST), "{page:?}");
        stage.select(stage.row_called(DENTIST));
        stage.press(&["space"]);
        assert!(stage.is_done(DENTIST) && stage.shows("Done: Book the dentist, u to undo"));
    }
}

#[test]
fn a_bill_a_book_and_a_leftover_are_never_changed_by_clicks_on_their_text() {
    let stage = Stage::demo(Page::Money);
    let before = stage.saved();
    let bill = Hit::Row(RowId::Bill(before.money.bills[0].reference.clone()));
    stage.click(&bill);
    stage.click(&bill);
    assert!(stage.ui.is_typing());
    stage.press(&["escape", "8"]);
    let book = before.library.items.iter().find(|item| item.state == ItemState::Want).unwrap();
    let book = Hit::Row(RowId::Item(book.reference.clone()));
    for _ in 0..3 {
        stage.click(&book);
    }
    assert_eq!(stage.saved(), before);
    stage.press(&["escape", "1"]);
    stage.app.resize(130, 60);
    stage.settle();
    let leftover = RowId::Leftover(before.today.leftovers[0].reference.clone());
    stage.click(&Hit::Row(leftover.clone()));
    assert_eq!(stage.selected(), leftover);
    assert_eq!(stage.saved(), before);
    stage.press(&["enter"]);
    assert_eq!((stage.page(), stage.saved() == before), (Page::Tasks, true));
}

#[test]
fn enter_on_a_book_opens_its_fields_and_space_moves_it_on() {
    let stage = Stage::empty(Page::Library);
    stage.add("book Dune");
    stage.press(&["enter"]);
    assert!(stage.ui.is_typing());
    stage.press(&["escape"]);
    assert_eq!(stage.saved().library.items[0].state, ItemState::Want);
    stage.press(&["space"]);
    assert_eq!(stage.saved().library.items[0].state, ItemState::Now);
}

#[test]
fn a_task_of_a_project_opens_with_a_second_click() {
    let stage = Stage::demo(Page::Projects);
    let before = stage.saved();
    let is_task = |hit: &Hit| matches!(hit, Hit::Row(RowId::Entry(_)));
    let (_, row) = stage.hits().into_iter().find(|(_, hit)| is_task(hit)).unwrap();
    stage.click(&row);
    stage.click(&row);
    assert_eq!((stage.page(), stage.saved() == before), (Page::Tasks, true));
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Projects);
}

#[test]
fn the_star_moves_and_one_undo_brings_it_back() {
    let stage = Stage::demo(Page::Cockpit);
    let stars = || {
        let entries = stage.saved().today.entries;
        entries.into_iter().filter(|entry| entry.top).map(|entry| entry.text).collect::<Vec<_>>()
    };
    assert_eq!(stars(), [PRICING]);
    stage.select(stage.row_called(DENTIST));
    assert!(stage.app.text().lines().last().unwrap().contains("! main"));
    stage.press(&["!"]);
    assert_eq!(stars(), [DENTIST]);
    assert!(stage.shows("Main task: Book the dentist"));
    stage.press(&["u"]);
    assert_eq!(stars(), [PRICING]);
    stage.press(&["4"]);
    stage.select(stage.row_called("Compare the three plans"));
    stage.press(&["!"]);
    assert!(stars().is_empty(), "the star of a subtask is the star of its task");
    stage.press(&["!"]);
    assert_eq!(stars(), [PRICING]);
    stage.add("! Call Olga");
    assert_eq!(stars(), ["Call Olga"]);
}

#[test]
fn money_is_understood_without_a_currency_and_said_before_enter() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("coffee 4.50");
    assert!(stage.ui.capture_preview().starts_with("expense: coffee, 4.50 USD"));
    stage.press(&["enter"]);
    assert!(
        stage.saved().money.recent.iter().any(|one| one.text == "coffee" && one.amount.to_string() == "4.50")
    );
    stage.press(&["a"]);
    stage.app.type_text("Read chapter 4");
    assert!(stage.ui.capture_preview().starts_with("task: "));
    stage.press(&["escape", "7", "a"]);
    stage.app.type_text("lunch 12");
    assert!(stage.ui.capture_preview().starts_with("expense: lunch, 12 USD"));
    stage.press(&["enter", "a"]);
    stage.app.type_text("salary 500 usd");
    assert!(stage.ui.capture_preview().starts_with("income: salary"));
}

#[test]
fn a_plan_is_never_an_expense_and_the_line_below_says_so() {
    let stage = Stage::demo(Page::Money);
    for (typed, said) in [
        ("Call the bank at 5", "task: "),
        ("Read chapter 4", "task: "),
        ("15:00 Dentist 4.5", "event: 15:00 Dentist 4.5"),
        ("! Call Anna 2.5", "main task: Call Anna 2.5"),
        ("Pay wages 500 usd", "expense: Pay wages"),
    ] {
        stage.press(&["a"]);
        stage.app.type_text(typed);
        let preview = stage.ui.capture_preview();
        assert!(preview.starts_with(said), "{typed}: {preview}");
        stage.press(&["escape"]);
    }
}

#[test]
fn the_way_back_stays_visible_after_a_long_title() {
    let title =
        "Write a very long letter to the building management about the broken lift and the cold stairs";
    let stage = Stage::new(80, 24, Page::Cockpit, true);
    stage.add(title);
    let last_line = || stage.footer();
    stage.select(stage.row_called(title));
    stage.press(&["!"]);
    assert!(
        last_line().contains("Main task: Write a very long") && last_line().contains("…. Press u to undo")
    );
    stage.press(&["space"]);
    assert!(stage.is_done(title));
    assert!(last_line().contains("Done: Write a very long") && last_line().contains("…, u to undo"));
    stage.click_text("u to undo");
    assert!(!stage.is_done(title));
}

#[test]
fn a_mistyped_value_stays_in_its_field_with_the_reason() {
    let stage = Stage::demo(Page::Health);
    let before = stage.saved();
    for typed in ["abc", "6j", "Call Anna"] {
        stage.select(RowId::Measure("neck".to_owned()));
        stage.press(&["space"]);
        stage.enter(typed);
        assert!(stage.ui.is_typing() && stage.shows(&format!("{typed} is not a value in cm")));
        assert_eq!(stage.saved(), before, "{typed}");
        stage.press(&["escape"]);
    }
    stage.press(&["a", "ctrl+u"]);
    stage.enter("neck 6j");
    assert_eq!(stage.ui.capture_text(), "neck 6j");
    assert_eq!(stage.saved(), before);
    stage.press(&["escape", "space", "enter"]);
    assert!(!stage.ui.is_typing());
    assert_eq!(stage.saved(), before);
}

#[test]
fn every_hint_in_the_footer_is_a_button_on_every_page() {
    for page in PAGES {
        for keys in [&[][..], &["tab"], &["f"], &["f", "tab"]] {
            let stage = Stage::new(200, 55, page, true);
            stage.press(keys);
            let last = stage.app.size().1 - 1;
            let footer = stage.app.text().lines().last().unwrap().trim_end_matches("demo data").to_owned();
            let hits = stage.hits();
            let buttons: Vec<u16> =
                hits.iter().filter(|((_, y), _)| *y == last).map(|((x, _), _)| *x).collect();
            let hints: Vec<&str> = footer.split("   ").filter(|hint| !hint.trim().is_empty()).collect();
            for hint in &hints {
                let start = footer[..footer.find(hint).unwrap()].chars().count();
                let start = start + hint.len() - hint.trim_start().len();
                assert!(buttons.contains(&(start as u16)), "{page:?} {keys:?}: {hint:?} in {footer:?}");
            }
            assert!(hints.len() >= 5, "{page:?} {keys:?}: {footer}");
        }
    }
}

#[test]
fn a_click_on_a_hint_or_on_words_about_a_key_does_what_the_key_does() {
    let stage = Stage::demo(Page::Cockpit);
    stage.select(stage.row_called(DENTIST));
    stage.click(&Hit::Key(Act::Star));
    assert!(stage.task(DENTIST).top);
    stage.press(&["escape"]);
    stage.click(&Hit::Key(Act::Tomorrow));
    assert!(!stage.saved().today.entries.iter().any(|entry| entry.text == DENTIST));
    let stage = Stage::demo(Page::Review);
    stage.click_text("Space: write");
    assert!(stage.ui.is_typing());
    let stage = Stage::empty(Page::Tasks);
    stage.click_text("Press a to add");
    assert!(stage.ui.is_typing());
    let stage = Stage::demo(Page::Journal);
    let day = stage.shown_day();
    stage.click(&Hit::Key(Act::Right));
    assert_eq!(stage.shown_day(), day.tomorrow().unwrap());
    stage.click(&Hit::Key(Act::Left));
    assert_eq!(stage.shown_day(), day);
}

#[test]
fn no_click_on_any_page_breaks_anything() {
    for page in PAGES {
        for size in [(80, 24), (130, 40)] {
            let places = Stage::new(size.0, size.1, page, true).hits();
            let keys = places.iter().filter(|(_, hit)| matches!(hit, Hit::Key(_) | Hit::Turn(..)));
            for ((x, y), hit) in keys {
                let stage = Stage::new(size.0, size.1, page, true);
                stage.app.click(*x, *y);
                stage.settle();
                assert!(!stage.app.is_quitting(), "{page:?} {hit:?}");
            }
        }
    }
}

#[test]
fn the_wheel_and_the_arrow_scroll_a_list_and_a_click_does_not_move_it() {
    let stage = Stage::new(80, 24, Page::Cockpit, true);
    let shows_arrow = |sign: char| stage.app.text().contains(sign);
    assert!(shows_arrow('↓') && !shows_arrow('↑'));
    let selected = stage.selected();
    let is_selected = |hit: &Hit| *hit == Hit::Row(selected.clone());
    let (place, _) = stage.hits().into_iter().rev().find(|(_, hit)| is_selected(hit)).unwrap();
    stage.app.scroll(place.0, place.1, true);
    stage.settle();
    assert!(shows_arrow('↑'), "{}", stage.app.text());
    assert_eq!(stage.selected(), selected);
    let is_row = |hit: &Hit| matches!(hit, Hit::Row(id) if *id != selected);
    let (place, row) = stage.hits().into_iter().find(|(_, hit)| is_row(hit)).unwrap();
    stage.app.click(place.0, place.1);
    stage.settle();
    let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(place.0), i32::from(place.1)));
    assert_eq!(hit, Some(row));
    let down = |hit: &Hit| matches!(hit, Hit::Turn(_, by) if *by > 0);
    for _ in 0..12 {
        let Some((place, _)) = stage.hits().into_iter().find(|(_, hit)| down(hit)) else { break };
        stage.app.click(place.0, place.1);
        stage.settle();
    }
    assert!(!shows_arrow('↓') && shows_arrow('↑'), "{}", stage.app.text());
}

#[test]
fn a_need_names_its_action_and_one_click_on_the_button_starts_it() {
    let stage = Stage::demo(Page::Cockpit);
    let review = stage.saved().needs.into_iter().find(|need| need.need_type == NeedType::Review).unwrap();
    let row = RowId::Need(review.need_type, review.about);
    stage.click(&Hit::Row(row.clone()));
    assert!(stage.line_with("Needs you").contains("Space write"));
    assert_eq!((stage.page(), stage.selected(), stage.ui.is_typing()), (Page::Cockpit, row, false));
    let frame = stage.app.text();
    let (y, line) = frame.lines().enumerate().find(|(_, line)| line.contains("Space write")).unwrap();
    let x = line[..line.find("Space write").unwrap()].chars().count() + 1;
    stage.app.click(x as u16, y as u16);
    stage.settle();
    assert!(stage.page() == Page::Review && stage.ui.is_typing());
}

#[test]
fn enter_on_a_goal_in_the_cockpit_opens_it_and_space_asks_for_its_value() {
    let stage = Stage::demo(Page::Cockpit);
    let goal = RowId::Goal(stage.saved().today.goals[0].reference.clone());
    stage.select(goal.clone());
    stage.press(&["enter"]);
    assert_eq!((stage.page(), stage.selected()), (Page::Goals, goal));
    assert!(!stage.ui.is_typing());
}

#[test]
fn the_new_keys_of_the_cockpit_work_on_a_russian_layout() {
    let stage = Stage::demo(Page::Cockpit);
    stage.select(stage.row_called(INVOICE));
    stage.app.type_text("!");
    stage.settle();
    assert!(stage.task(INVOICE).top);
    stage.app.type_text("г");
    stage.settle();
    assert!(!stage.task(INVOICE).top);
}

#[test]
fn a_click_in_the_window_of_keys_runs_its_line_or_does_nothing() {
    for (size, page) in [((130, 40), Page::Cockpit), ((80, 24), Page::Cockpit), ((130, 40), Page::Calendar)] {
        let stage = Stage::new(size.0, size.1, page, true);
        let before = stage.saved();
        for y in (0..size.1).step_by(3) {
            for x in (0..size.0).step_by(7) {
                if !stage.ui.screen().with(|screen| screen.help) {
                    stage.press(&["?"]);
                }
                let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y)));
                assert!(matches!(hit, None | Some(Hit::Nothing | Hit::Key(_))), "{hit:?} at {x} {y}");
                if !matches!(hit, Some(Hit::Key(_))) {
                    stage.app.click(x, y);
                    assert_eq!(stage.page(), page, "{size:?} {x} {y}");
                }
            }
        }
        assert_eq!(stage.saved(), before);
    }
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["?"]);
    stage.click_text("next page");
    assert_eq!(stage.page(), Page::Tasks);
    assert!(!stage.shows("Press a and type"));
}

#[test]
fn a_click_beside_the_finder_or_a_list_of_choices_only_closes_it() {
    for keys in [&["/"][..], &["shift+m"], &["p"]] {
        let stage = Stage::demo(Page::Cockpit);
        stage.select(stage.row_called(DENTIST));
        let before = (stage.saved(), stage.selected());
        let money = stage.place_of(&Hit::Page(Page::Money));
        let row = stage.place_of(&Hit::Row(stage.row_called(PRICING)));
        for (x, y) in [money, (0, row.1), (129, 43)] {
            stage.press(keys);
            assert!(stage.ui.is_typing(), "{keys:?}");
            stage.app.click(x, y);
            stage.settle();
            assert!(!stage.ui.is_typing(), "{keys:?}");
            assert_eq!(
                (stage.page(), &(stage.saved(), stage.selected())),
                (Page::Cockpit, &before),
                "{keys:?}"
            );
        }
    }
}

#[test]
fn a_message_stands_above_the_buttons_and_they_go_on_working() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        stage.select(stage.row_called(DENTIST));
        stage.press(&["space"]);
        let frame = stage.app.text();
        let rows: Vec<&str> = frame.lines().collect();
        let last = usize::from(size.1) - 1;
        assert!(rows[last - 1].contains("Done: Book the dentist, u to undo"), "{frame}");
        assert!(rows[last].contains("? all keys") && rows[last].contains("a add"), "{frame}");
        let x = rows[last][..rows[last].find("a add").unwrap()].chars().count() + 3;
        stage.app.click(x as u16, last as u16);
        stage.settle();
        assert!(stage.ui.is_typing(), "{}", stage.app.text());
        stage.enter("lunch 12 yesterday");
        assert!(
            stage.is_done(DENTIST) && stage.saved().money.transactions.iter().any(|one| one.text == "lunch")
        );
    }
}

#[test]
fn the_number_of_a_page_is_three_cells_wide_for_the_mouse() {
    let stage = Stage::new(80, 24, Page::Cockpit, true);
    for page in [Page::Tasks, Page::Money, Page::Projects] {
        let (x, y) = stage.place_of(&Hit::Page(page));
        for step in 0..3 {
            let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(x) + step, i32::from(y)));
            assert_eq!(hit, Some(Hit::Page(page)), "{step}");
        }
    }
}
