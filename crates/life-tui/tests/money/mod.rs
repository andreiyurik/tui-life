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
        assert!(stage.shows("Written in November") && !stage.shows("a day left to spend"));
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
        assert!(stage.shows("from your accounts") && stage.shows("went out") && !stage.shows("stays"));
        let stage = Stage::money(size, &NO_INCOME);
        assert!(stage.shows("from your accounts") && stage.shows("850"), "{}", stage.app.text());
        assert!(!stage.shows("came in"));
    }
}

#[test]
fn many_small_categories_are_joined_and_every_one_is_reached() {
    for size in [(130, 40), (80, 24), (200, 55)] {
        let stage = Stage::money(size, &MANY);
        assert_eq!(stage.shows(" more"), size.0 == 130 || size.0 == 200, "{}", stage.app.text());
        let names: Vec<String> = stage.river().categories.iter().map(|one| one.category.clone()).collect();
        assert_eq!(names.len(), 9);
        stage.select(budget(&names[0]));
        for name in &names {
            assert_eq!(stage.selected(), budget(name));
            stage.settle();
            assert!(!stage.places_of(&Hit::Row(budget(name))).is_empty(), "{name}\n{}", stage.app.text());
            stage.press(&["j"]);
        }
    }
    let stage = Stage::money((130, 40), &MANY);
    stage.click_text("6 more");
    assert!(stage.shows("Office") && !stage.shows("6 more"), "{}", stage.app.text());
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
