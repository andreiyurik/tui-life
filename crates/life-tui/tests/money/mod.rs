use super::*;
use life_core::money::River;
use life_tui::river::{OnMoney, Part};
use life_tui::theme::Rgb;

const MANY: [&str; 13] = [
    "balance bank 9000 usd",
    "+4000 usd Salary",
    "+10 usd Refund",
    "budget food 400 usd",
    "Rent 850 usd #home",
    "Food 300 usd #food",
    "Fuel 90 usd #car",
    "Pens 5 usd #office",
    "Dentist 200 usd #health",
    "Shoes 80 usd #clothes",
    "Bus 20 usd #transport",
    "Course 60 usd #study",
    "Gift 25 usd #gifts",
];
const OVERSPENT: [&str; 4] =
    ["balance bank 3000 usd", "+900 usd Acme", "Rent 1250 usd #home", "Flight 420 usd #trips"];
const MORE: [&str; 9] = [
    "Tea 5 usd #tea",
    "Milk 6 usd #milk",
    "Yoga 7 usd #yoga",
    "Golf 8 usd #golf",
    "Chess 9 usd #chess",
    "Snack 11 usd #snacks",
    "Paint 12 usd #paint",
    "Post 13 usd #post",
    "Wood 14 usd #wood",
];
const NO_INCOME: [&str; 2] = ["balance bank 3000 usd", "Rent 850 usd #home"];

fn budget(name: &str) -> RowId {
    RowId::Budget(name.to_owned())
}

impl Stage {
    fn money(size: (u16, u16), lines: &[&str]) -> Self {
        let stage = Self::new(size.0, size.1, Page::Money, false);
        lines.iter().for_each(|line| stage.add(line));
        stage.press(&["escape"]);
        stage
    }

    fn latest(&self) -> Vec<String> {
        self.ui.screen().with(|screen| {
            screen.entries_of_money().iter().map(|entry| entry.text.clone()).collect::<Vec<_>>()
        })
    }

    fn month(&self) -> Date {
        self.ui.screen().with(|screen| screen.money_month())
    }

    fn river(&self) -> River {
        self.ui.screen().with(|screen| screen.river().cloned().unwrap_or_default())
    }

    fn categories(&self) -> Vec<String> {
        self.ui.screen().with(|screen| {
            screen.categories_by_size().iter().map(|one| one.category.clone()).collect::<Vec<_>>()
        })
    }

    fn places_of(&self, wanted: &Hit) -> Vec<(u16, u16)> {
        let hits = self.hits().into_iter().filter(|(_, hit)| hit == wanted);
        hits.map(|(place, _)| place).collect()
    }
}

#[test]
fn a_stream_selects_its_budget_and_its_entries_and_esc_shows_all_again() {
    let stage = Stage::new(130, 40, Page::Money, true);
    let every = stage.latest().len();
    let on_the_river = |stage: &Stage, name: &str| {
        let places = stage.places_of(&Hit::Row(budget(name)));
        places.into_iter().find(|(x, _)| (17..85).contains(x)).unwrap()
    };
    let (x, y) = on_the_river(&stage, "food");
    stage.app.click(x, y);
    stage.settle();
    assert_eq!(stage.selected(), budget("food"));
    assert!(stage.shows("Food in December") && stage.latest().iter().all(|text| text == "Groceries"));
    assert!(!stage.ui.is_typing());
    stage.press(&["escape"]);
    assert_eq!((stage.page(), stage.latest().len()), (Page::Money, every));
    assert!(!stage.shows("Food in December"));
    let (x, y) = on_the_river(&stage, "car");
    stage.app.click(x, y);
    stage.press(&["tab"]);
    assert!(matches!(stage.selected(), RowId::Transaction(_)) && stage.shows("Car in December"));
    stage.click(&Hit::OnMoney(OnMoney::EveryEntry));
    assert_eq!(stage.latest().len(), every);
    stage.app.click(x, y);
    stage.app.click(x, y);
    stage.settle();
    assert!(stage.ui.is_typing(), "a second click opens the budget");
}

#[test]
fn brackets_and_names_change_the_month_and_its_streams_work_too() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Money, true);
        stage.press(&["]"]);
        assert!(stage.shows("That month is still ahead"));
        stage.press(&["["]);
        assert_eq!(stage.month(), date(2026, 11, 1));
        assert!(stage.shows("Written in November") && !stage.shows("a day left in budgets"));
        stage.click(&Hit::Row(budget("food")));
        assert!(stage.shows("Food in November") && stage.latest().iter().all(|text| text == "Groceries"));
        stage.press(&["["]);
        assert!(stage.shows("Food in October"));
        for _ in 0..12 {
            stage.press(&["["]);
        }
        assert!(stage.shows("Nothing is written before"), "{}", stage.app.text());
        stage.press(&["]"]);
        if size.0 > 100 {
            stage.click(&Hit::OnMoney(OnMoney::Month(stage.month().saturating_add(1.month()))));
        }
        stage.select(RowId::Account("bank".to_owned()));
        assert!(stage.month() < date(2026, 12, 1), "accounts do not change the month");
    }
}

#[test]
fn a_month_over_its_income_takes_the_difference_from_the_accounts() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::money(size, &OVERSPENT);
        let river = stage.river();
        assert_eq!(river.from_accounts(), "770".parse().unwrap());
        assert!(stage.shows("From savings") && stage.shows("770") && stage.shows("went out"));
        assert!(!stage.shows("tays"), "{}", stage.app.text());
        let stage = Stage::money(size, &NO_INCOME);
        assert!(stage.shows("From savings") && stage.shows("850"), "{}", stage.app.text());
        assert!(!stage.shows("came in"));
    }
}

#[test]
fn many_small_categories_are_joined_and_every_one_is_reached() {
    for size in [(130, 40), (80, 24), (200, 55)] {
        let stage = Stage::money(size, &[&MANY[..], &MORE[..]].concat());
        assert!(stage.shows(" more"), "{}", stage.app.text());
        let names = stage.categories();
        assert_eq!(names.len(), 18);
        stage.select(budget(&names[0]));
        for name in &names {
            assert_eq!(stage.selected(), budget(name));
            stage.settle();
            assert!(!stage.places_of(&Hit::Row(budget(name))).is_empty(), "{name}\n{}", stage.app.text());
            stage.press(&["j"]);
        }
    }
    let stage = Stage::money((130, 40), &MANY);
    assert!(stage.shows("Study") && !stage.shows("Office") && stage.shows("3 more"), "{}", stage.app.text());
    let stage = Stage::money((130, 40), &[&MANY[..], &MORE[..]].concat());
    stage.click_text(" more");
    assert!(stage.shows(" bigger") && stage.shows(" more"), "{}", stage.app.text());
    let first = stage.selected();
    stage.click_text(" bigger");
    let before =
        stage.categories().into_iter().map(|name| budget(&name)).take_while(|id| *id != first).last();
    assert_eq!(Some(stage.selected()), before);
}

#[test]
fn income_is_clicked_by_its_stream_name_and_amount_even_beside_a_chosen_budget() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::money(size, &MANY);
        let salary = stage.ui.screen().with(|screen| screen.entry_of_source("salary")).unwrap();
        let is_of_salary = |(x, y): &(u16, u16)| {
            let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
            hit == Some(Hit::Row(salary.clone()))
        };
        let place_in = |columns: std::ops::Range<u16>| {
            (4..18).flat_map(|y| columns.clone().map(move |x| (x, y))).find(is_of_salary)
        };
        let on_the_name = place_in(3..6);
        let on_the_river = place_in(if size.0 > 100 { 14..24 } else { 13..18 });
        for place in [on_the_name, on_the_river] {
            let (x, y) = place.unwrap_or_else(|| panic!("{size:?}\n{}", stage.app.text()));
            stage.select(budget("food"));
            assert!(stage.shows("Food in December"));
            stage.app.click(x, y);
            stage.settle();
            assert_eq!(stage.selected(), salary, "{size:?}");
            assert!(!stage.shows("Food in December"));
        }
    }
}

#[test]
fn money_without_a_rate_is_told_beside_the_river_and_a_click_asks_the_rate() {
    for size in [(130, 40), (80, 24)] {
        for lines in [
            &["balance bank 100 usd", "+900 usd Acme", "Taxi 500 uah #car"][..],
            &["balance bank 100 usd", "Taxi 500 uah #car"],
        ] {
            let stage = Stage::money(size, lines);
            assert!(stage.shows("500 UAH out, no rate yet"), "{size:?}\n{}", stage.app.text());
            stage.click(&Hit::OnMoney(OnMoney::Rate("UAH".to_owned())));
            assert_eq!(stage.ui.capture_text(), "rate uah ");
            assert!(stage.shows("like 1.08 usd"));
        }
    }
}

#[test]
fn money_that_left_without_an_entry_stands_with_the_accounts() {
    let stage = Stage::new(130, 40, Page::Money, true);
    assert!(stage.shows("USD left without an entry in Dec"), "{}", stage.app.text());
    let wide = Stage::new(200, 55, Page::Money, true);
    assert!(wide.shows("USD left the accounts without an entry in December"), "{}", wide.app.text());
    let small = Stage::new(80, 24, Page::Money, true);
    assert!(small.shows("USD left without an entry"), "{}", small.app.text());
    small.click(&Hit::OnMoney(OnMoney::Part(Part::Payments)));
    assert!(!small.shows("without an entry"));
}

#[test]
fn small_sums_are_never_rounded_and_large_ones_are_never_cut() {
    let stage = Stage::money((80, 24), &["+3000 usd Salary", "Coffee 10.50 usd #food"]);
    assert!(!stage.shows("100%"));
    let stage = Stage::money((130, 40), &["+3000 usd Salary", "Coffee 10.50 usd #food"]);
    assert!(stage.shows("99%") && !stage.shows("100%"), "{}", stage.app.text());
    let stage = Stage::money((80, 24), &["Coffee 4.50 usd #food"]);
    assert!(stage.shows("From savings") && stage.shows("4.50"), "{}", stage.app.text());
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::money(size, &["+12345678 usd Sale", "Yacht 22345678 usd #sea"]);
        assert!(!stage.shows("12 34…") && !stage.shows("22 34…"), "{}", stage.app.text());
    }
}

#[test]
fn an_earlier_month_says_what_is_of_today_and_t_comes_back() {
    let stage = Stage::new(130, 40, Page::Money, true);
    stage.press(&["[", "[", "["]);
    assert_eq!(stage.month(), date(2026, 9, 1));
    for text in ["Accounts today", "Net worth today", "from today", "Dec", "t this month"] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
    stage.press(&["t"]);
    assert_eq!(stage.month(), date(2026, 12, 1));
    assert!(!stage.shows("Accounts today"));
}

#[test]
fn an_open_net_worth_promises_and_does_nothing_to_hidden_rows() {
    let stage = Stage::new(130, 40, Page::Money, true);
    stage.press(&["w"]);
    assert!(!stage.footer().contains("dd drop") && !stage.footer().contains("Space"), "{}", stage.footer());
    let count = stage.latest().len();
    stage.press(&["d", "d"]);
    assert!(stage.latest().len() == count && !stage.shows("w: back"));
}

#[test]
fn in_a_small_window_a_chosen_category_lights_its_own_part_of_the_stream() {
    let stage = Stage::new(80, 24, Page::Money, true);
    let colors = || {
        let frame = stage.app.render();
        let cells = (5..15).flat_map(|y| (38..42).map(move |x| (x, y)));
        let cells = cells.map(|(x, y)| frame.cell(x, y).unwrap());
        cells.map(|cell| (Rgb(cell.fg.r, cell.fg.g, cell.fg.b), cell.symbol.to_string())).collect::<Vec<_>>()
    };
    let mut seen = vec![colors()];
    for name in ["home", "food", "eating-out", "car"] {
        stage.select(budget(name));
        assert!(!seen.contains(&colors()), "{name}\n{}", stage.app.text());
        assert!(stage.places_of(&Hit::Row(budget(name))).len() > 1, "{name} is clicked in the river too");
        seen.push(colors());
    }
}

#[test]
fn net_worth_is_opened_by_a_key_and_by_a_click_and_esc_goes_back() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Money, true);
        stage.press(&["w"]);
        assert!(stage.shows("w: back") && stage.shows("this month"), "{}", stage.app.text());
        stage.press(&["escape"]);
        assert!(!stage.shows("w: back") && stage.page() == Page::Money);
        stage.click(&Hit::OnMoney(OnMoney::NetWorth));
        assert!(stage.shows("w: back"));
        stage.click(&Hit::OnMoney(OnMoney::NetWorth));
        assert!(!stage.shows("w: back"));
    }
}

#[test]
fn a_small_window_has_its_three_parts_behind_their_names() {
    let stage = Stage::new(80, 24, Page::Money, true);
    assert!(stage.shows("Main bank") && !stage.shows("Hosting"));
    stage.click(&Hit::OnMoney(OnMoney::Part(Part::Payments)));
    assert!(stage.shows("Hosting") && matches!(stage.selected(), RowId::Bill(_)));
    stage.click(&Hit::OnMoney(OnMoney::Part(Part::Latest)));
    assert!(stage.shows("Coffee") && matches!(stage.selected(), RowId::Transaction(_)));
    let few = Stage::money((80, 24), &NO_INCOME);
    few.click(&Hit::OnMoney(OnMoney::Part(Part::Payments)));
    assert!(few.shows("Nothing here yet. Press a: bill Rent 800 usd @01-05"), "{}", few.app.text());
}

#[test]
fn an_empty_page_has_four_steps_that_open_the_line() {
    for size in [(130, 40), (80, 24), (60, 20)] {
        let stage = Stage::money(size, &[]);
        assert_eq!(stage.shows("Your money will flow here"), size.1 > 20);
        for (step, typed) in [("What you have now", "balance "), ("What comes in", "+")] {
            stage.click_text(step);
            assert_eq!(stage.ui.capture_text(), typed);
            stage.press(&["escape"]);
        }
    }
}

#[test]
fn nothing_of_money_is_marked_outside_the_page_at_odd_sizes() {
    for lines in [&[][..], &MANY, &OVERSPENT, &NO_INCOME] {
        let stage = Stage::money((130, 40), lines);
        for (width, height) in
            [(300, 80), (200, 55), (200, 28), (118, 30), (120, 36), (100, 9), (80, 24), (60, 20), (40, 12)]
        {
            stage.app.resize(width, height);
            stage.settle();
            let is_outside = |(_, y): (u16, u16)| y < 3 || y >= height - 1;
            let of_the_page = |hit: &Hit| {
                matches!(
                    hit,
                    Hit::OnMoney(_) | Hit::Row(RowId::Budget(_) | RowId::Account(_) | RowId::Transaction(_))
                )
            };
            let wrong = stage.hits().into_iter().find(|(place, hit)| of_the_page(hit) && is_outside(*place));
            assert!(wrong.is_none(), "{width}x{height} {wrong:?}\n{}", stage.app.text());
        }
    }
}

#[test]
fn every_text_of_money_is_readable_in_both_themes() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in [(130, 40), (80, 24)] {
            for lines in [&[][..], &MANY, &OVERSPENT, &NO_INCOME] {
                let stage = Stage::money(size, lines);
                for keys in [&[][..], &["l"], &["j", "j", "j", "j", "j"], &["w"]] {
                    stage.press(keys);
                    let frame = stage.app.render();
                    let cells =
                        (3..u32::from(size.1) - 1).flat_map(|y| (0..u32::from(size.0)).map(move |x| (x, y)));
                    for (x, y) in cells {
                        let cell = frame.cell(x, y).unwrap();
                        if cell.symbol.chars().any(char::is_alphanumeric) {
                            let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                            assert!(
                                contrast >= 4.5,
                                "{size:?} {keys:?} {x} {y} {contrast}\n{}",
                                stage.app.text()
                            );
                        }
                    }
                }
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn a_dropped_entry_of_a_filtered_list_comes_back_selected() {
    let stage = Stage::new(130, 40, Page::Money, true);
    stage.select(budget("food"));
    stage.press(&["tab", "j"]);
    let chosen = stage.selected();
    let count = stage.latest().len();
    stage.press(&["d", "d"]);
    assert_eq!(stage.latest().len(), count - 1);
    assert!(stage.shows("Food in December"));
    stage.press(&["u"]);
    assert_eq!((stage.latest().len(), stage.selected()), (count, chosen));
}

#[test]
fn the_example_of_a_rate_names_the_main_currency_and_is_accepted() {
    let stage = Stage::money((130, 40), &["currency uah", "balance bank 100 uah", "Taxi 5 usd #car"]);
    stage.click(&Hit::OnMoney(OnMoney::Rate("USD".to_owned())));
    assert!(stage.shows("like 1.08 uah"), "{}", stage.app.text());
    stage.enter("1.08 uah");
    assert!(!stage.shows("no rate yet"), "{}", stage.app.text());
}

#[test]
fn a_day_soon_to_come_is_this_year_for_an_expense() {
    let stage = Stage::money((130, 40), &["balance bank 100 usd", "Hotel 120 usd @31-12"]);
    let days: Vec<String> = stage.saved().money.transactions.iter().map(|one| one.day.to_string()).collect();
    assert_eq!(days, ["2026-12-31"]);
}

#[test]
fn the_months_of_another_year_show_their_year() {
    let stage = Stage::with_tasks((130, 40), &["balance bank 900 usd", "Old coffee 4 usd @2025-11-20"]);
    stage.press(&["7"]);
    assert!(!stage.shows("Dec 2026"), "{}", stage.app.text());
    for _ in 0..11 {
        stage.press(&["["]);
    }
    assert!(stage.shows("Nov 2025  Dec  Jan 2026  Feb"), "{}", stage.app.text());
}

#[test]
fn names_stand_in_order_of_size_and_what_stays_is_the_last() {
    for size in [(130, 40), (80, 24), (200, 55)] {
        let stage = Stage::money(
            size,
            &["+3000 usd Salary", "Tea 5 usd #tea", "Rent 850 usd #home", "Bus 90 usd #car"],
        );
        let line_of = |text: &str| {
            let shown = stage.app.text();
            shown.lines().position(|line| line.contains(text)).unwrap_or_else(|| panic!("{text}\n{shown}"))
        };
        assert!(line_of("Home ") < line_of("Car ") && line_of("Car ") < line_of("Tea "));
        assert!(line_of("Tea ") < line_of("tays"), "{}", stage.app.text());
    }
}

#[test]
fn over_budget_is_told_by_a_mark_and_a_word_and_the_budget_only_for_the_chosen_one() {
    for size in [(130, 40), (80, 24), (72, 24)] {
        let stage = Stage::money(
            size,
            &[
                "+3000 usd Salary",
                "budget food 400 usd",
                "budget car 200 usd",
                "Market 527 usd #food",
                "Fuel 90 usd #car",
            ],
        );
        assert!(stage.line_with("Food ").contains("▲ over"), "{size:?}\n{}", stage.app.text());
        assert!(
            !stage.line_with("Car ").contains("over") && !stage.shows("of 400") && !stage.shows("of 200")
        );
        stage.select(budget("food"));
        assert!(stage.shows("527 of 400, 127 over"), "{}", stage.app.text());
        stage.select(budget("car"));
        assert!(stage.shows("90 of 200, 110 left"), "{}", stage.app.text());
    }
}

#[test]
fn a_chosen_category_lights_its_way_and_shows_its_payees() {
    for size in [(130, 40), (80, 24)] {
        let lines =
            ["+3000 usd Salary", "Market 300 usd #food", "Bakery 40 usd #food", "market 20 usd #food"];
        let stage = Stage::money(size, &lines);
        assert!(!stage.shows("360 spent"));
        stage.select(budget("food"));
        assert!(stage.shows("360 spent"), "{}", stage.app.text());
        let shown = stage.app.text();
        let row = |name: &str| {
            let is_a_bar = |line: &&str| line.contains(name) && line.contains("█");
            shown.lines().position(|line| is_a_bar(&line)).unwrap_or_else(|| panic!("{name}\n{shown}"))
        };
        assert!(row("Bakery") > shown.lines().position(|line| line.contains("360 spent")).unwrap());
        assert!(
            shown.lines().any(|line| line.contains("arket") && line.contains("█") && line.contains("320"))
        );
        stage.press(&["escape"]);
        assert!(!stage.shows("360 spent"));
    }
}

#[test]
fn a_budget_without_spending_is_still_reached() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::money(
            size,
            &[
                "balance bank 9 usd",
                "+3000 usd Salary",
                "Rent 850 usd #home",
                "budget gifts 50 usd",
                "budget sport 60 usd",
            ],
        );
        stage.select(RowId::Account("bank".to_owned()));
        assert!(stage.shows("2 not used"), "{}", stage.app.text());
        stage.click_text("2 not used");
        assert!(matches!(stage.selected(), RowId::Budget(_)));
        for name in ["gifts", "sport"] {
            stage.select(budget(name));
            assert!(!stage.places_of(&Hit::Row(budget(name))).is_empty(), "{name}\n{}", stage.app.text());
            assert!(stage.shows("0 of "), "{}", stage.app.text());
        }
    }
}

#[test]
fn a_category_keeps_its_color_when_a_new_one_comes_and_in_the_year() {
    let stage = Stage::money((130, 40), &["+3000 usd Salary", "Rent 850 usd #home", "Bus 20 usd #car"]);
    let color_of =
        |name: &str| stage.ui.screen().with(|screen| screen.colors_of_categories(Palette::default())(name));
    let (home, car) = (color_of("home"), color_of("car"));
    assert_ne!(home, car);
    stage.add("Laptop 1900 usd #work");
    stage.press(&["escape"]);
    assert_eq!((color_of("home"), color_of("car")), (home, car));
    assert!(![home, car].contains(&color_of("work")));
    stage.press(&["y"]);
    assert_eq!((color_of("home"), color_of("car")), (home, car));
}

#[test]
fn back_restores_the_category_the_month_and_the_opened_group() {
    let stage = Stage::money((130, 40), &[&MANY[..], &MORE[..]].concat());
    stage.click_text(" more");
    let (chosen, left) = (stage.selected(), stage.app.text());
    assert!(stage.shows(" bigger"));
    stage.press(&["2"]);
    stage.back();
    assert_eq!((stage.page(), stage.selected()), (Page::Money, chosen));
    assert!(stage.app.text() == left, "{left}\n{}", stage.app.text());
}

#[test]
fn y_shows_the_whole_year_and_every_way_leads_back_to_the_month() {
    for size in [(130, 40), (80, 24)] {
        let lines = [
            "+3000 usd Salary",
            "Rent 850 usd #home",
            "Rent 800 usd #home @2026-11-20",
            "Old 7 usd #home @2025-11-20",
        ];
        let stage = Stage::with_tasks(size, &[&["balance bank 9000 usd"][..], &lines].concat());
        stage.press(&["7", "y"]);
        assert!(stage.shows("‹ 2026 ›") && stage.shows("1 650"), "{}", stage.app.text());
        stage.select(budget("home"));
        assert!(stage.shows("Home in 2026") && stage.latest().len() == 2, "{}", stage.app.text());
        stage.press(&["["]);
        assert!(stage.shows("‹ 2025 ›") && stage.shows("Home in 2025") && stage.latest() == ["Old"]);
        stage.press(&["["]);
        assert!(stage.shows("Nothing is written before"));
        stage.press(&["]", "escape", "escape"]);
        assert!(stage.shows("‹ 2026 ›") && !stage.shows("Home in"), "{}", stage.app.text());
        stage.press(&["escape"]);
        assert!(stage.shows("‹ December ›"), "{}", stage.app.text());
        stage.press(&["y", "y"]);
        assert!(stage.shows("‹ December ›"));
        stage.press(&["y", "t"]);
        assert!(stage.shows("‹ December ›"));
        stage.back();
        assert!(stage.shows("‹ 2026 ›"), "{}", stage.app.text());
        stage.forward();
        assert!(stage.shows("‹ December ›"));
    }
}

#[test]
fn the_page_opens_at_rest_also_without_an_account() {
    for size in [(130, 40), (80, 24)] {
        let lines =
            ["+3000 usd Salary", "Rent 850 usd #home", "Fuel 90 usd #car", "Old 7 usd #tea @2026-11-20"];
        let stage = Stage::with_tasks(size, &lines);
        stage.press(&["7"]);
        let is_at_rest = || {
            let screen = stage.ui.screen();
            screen.with(|screen| screen.selected().is_none() && screen.money.category.is_none())
        };
        assert!(is_at_rest(), "{}", stage.app.text());
        assert!(stage.shows("Coming payments") && !stage.shows("Home in"), "{}", stage.app.text());
        stage.press(&["["]);
        assert!(is_at_rest(), "{}", stage.app.text());
        stage.press(&["]", "j"]);
        assert_eq!(stage.selected(), budget("home"));
        stage.press(&["["]);
        assert!(is_at_rest(), "home is not in November\n{}", stage.app.text());
    }
}

#[test]
fn the_wheel_over_the_river_goes_through_the_categories_and_scrolls_the_lists_below() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Money, true);
        let names = stage.categories();
        let on_the_names = (size.0 - 20, 8);
        let on_a_stream = (size.0 / 2 - 10, 9);
        for (place, name) in [on_the_names, on_a_stream, on_the_names].into_iter().zip(&names) {
            stage.wheel(true, place);
            assert_eq!(stage.selected(), budget(name), "{size:?}\n{}", stage.app.text());
        }
        stage.wheel(false, on_a_stream);
        assert_eq!(stage.selected(), budget(&names[1]));
        for _ in 0..names.len() + 2 {
            stage.wheel(true, on_a_stream);
        }
        assert_eq!(stage.selected(), budget(names.last().unwrap()));
        stage.press(&["escape"]);
        let newest = stage.ui.screen().with(|screen| screen.entries_of_money()[0].reference.clone());
        stage.select(RowId::Transaction(newest));
        let (chosen, before) = (stage.selected(), stage.app.text());
        stage.wheel(true, (10, size.1 - 4));
        assert_eq!(stage.selected(), chosen);
        assert_ne!(stage.app.text(), before, "the list scrolls");
    }
}

#[test]
fn a_very_large_sum_that_stays_keeps_its_word_and_the_year_is_named_in_the_footer() {
    for sum in ["980000000", "245000000"] {
        let line = format!("+{sum} usd Sale");
        let stage = Stage::money((130, 40), &[&line, "Tea 5 usd #tea"]);
        assert!(stage.shows("came in"), "{line}");
        assert!(stage.shows("stays") && stage.shows("99%"), "{}", stage.app.text());
    }
    let stage = Stage::new(130, 40, Page::Money, true);
    stage.press(&["y", "w"]);
    assert!(stage.footer().contains("[ ] year"), "{}", stage.footer());
}
