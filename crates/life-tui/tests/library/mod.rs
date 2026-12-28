use super::*;
use life_core::library::{Item, ItemType};
use life_tui::bookcase::{OnLibrary, RackType, Thought};
use life_tui::theme::Rgb;

const WINDOWS: [(u16, u16); 3] = [(80, 24), (130, 40), (200, 55)];

fn thing(kind: &str, title: &str, state: &str, day: Date) -> Change {
    let mut fields =
        fields! { "type": kind, "title": title, "by": "Somebody Known", "state": state, "added": TODAY };
    if state == "done" {
        fields.extend(fields! { "finished": day, "rating": 4 });
    }
    Change::create("item", fields)
}

fn whole_library() -> Vec<Change> {
    let ago = |days: usize| TODAY.saturating_sub((days as i64).days());
    let state = |number: usize| match number {
        0 => "now",
        number if number % 5 < 3 => "want",
        _ => "done",
    };
    let of = |kind: &'static str, count: usize| {
        (0..count).map(move |number| {
            thing(kind, &format!("{kind} number {number}"), state(number), ago(number * 20))
        })
    };
    of("book", 27).chain(of("film", 20)).chain(of("article", 6)).collect()
}

impl Stage {
    fn with_things(size: (u16, u16), changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        if !changes.is_empty() {
            store.commit(Author::Me, changes).unwrap();
        }
        Self::with(folder, store, size, Page::Library, false)
    }

    fn thing(&self, title: &str) -> Item {
        let items = self.saved().library.items;
        items.into_iter().find(|item| item.title == title).unwrap_or_else(|| panic!("no {title}"))
    }

    fn id_of(&self, title: &str) -> RowId {
        RowId::Item(self.thing(title).reference)
    }

    fn row_on_screen(&self, id: &RowId) -> u16 {
        self.place_of(&Hit::Row(id.clone())).1
    }
}

#[test]
fn every_thing_of_a_whole_library_is_reached_by_keys_and_shown_with_its_title() {
    for size in WINDOWS {
        let stage = Stage::with_things(size, whole_library());
        let mut reached: Vec<RowId> = vec![stage.selected()];
        let mut next = 0;
        while next < reached.len() {
            let from = reached[next].clone();
            next += 1;
            for key in ["h", "j", "k", "l"] {
                stage.ui.screen().update(|screen| screen.select(from.clone()));
                stage.app.press(key);
                stage.app.render();
                let to = stage.selected();
                stage.row_on_screen(&to);
                if !reached.contains(&to) {
                    assert!(stage.shows(&stage.selected_title()), "{size:?} {}", stage.selected_title());
                    reached.push(to);
                }
            }
        }
        assert_eq!(reached.len(), 53, "{size:?}");
    }
}

#[test]
fn j_and_k_go_down_and_up_and_h_and_l_stay_on_the_line() {
    let stage = Stage::with_things((130, 40), whole_library());
    assert_eq!(stage.selected_title(), "book number 0");
    stage.press(&["l", "j", "j"]);
    assert_eq!(stage.selected_title(), "book number 5");
    let row = stage.row_on_screen(&stage.selected());
    stage.press(&["l"]);
    assert_eq!(stage.selected_title(), "book number 17", "{}", stage.app.text());
    assert_eq!(stage.row_on_screen(&stage.selected()), row);
    stage.press(&["h", "h"]);
    assert_eq!(stage.selected_title(), "book number 0");
    stage.press(&["h", "k"]);
    assert_eq!(stage.selected_title(), "book number 0");
    stage.press(&["j"]);
    assert_eq!(stage.selected_title(), "film number 0");
    stage.press(&["k", "tab", "tab"]);
    assert!(stage.selected_title().ends_with("number 3"), "{}", stage.selected_title());
    stage.press(&["g", "g"]);
    assert_eq!(stage.selected_title(), "book number 0");
}

#[test]
fn a_click_only_selects_and_a_second_click_at_any_pace_opens_every_field() {
    let stage = Stage::with_things((130, 40), whole_library());
    let before = stage.saved();
    let wanted = stage.id_of("book number 7");
    let hit = Hit::Row(wanted.clone());
    let place = stage.place_of(&hit);
    for pause in [Duration::from_secs(3), Duration::from_millis(50)] {
        stage.press(&["g", "g"]);
        stage.click(&Hit::Row(stage.selected()));
        assert!(!stage.ui.is_typing());
        stage.app.click(place.0, place.1);
        stage.app.idle(pause);
        assert_eq!((stage.selected(), stage.place_of(&hit)), (wanted.clone(), place));
        assert!(!stage.ui.is_typing());
        stage.app.click(place.0, place.1);
        stage.settle();
        assert!(stage.ui.is_typing() && stage.shows("Why you want it"), "{}", stage.app.text());
        stage.press(&["escape"]);
    }
    assert_eq!(stage.saved(), before);
}

fn typed_first(stage: &Stage) -> String {
    stage.app.type_text("!");
    stage.press(&["enter"]);
    stage.selected_title()
}

#[test]
fn i_begins_on_the_title_and_w_writes_the_thought_that_the_page_asks_for() {
    for size in [(80, 24), (130, 40)] {
        let mut plain = thing("book", "Dune", "want", TODAY);
        if let Change::Set { fields, .. } = &mut plain {
            fields.insert("rating".to_owned(), 4.into());
        }
        let stage = Stage::with_things(size, vec![plain]);
        assert!(stage.shows("Press w to write why"), "{}", stage.app.text());
        stage.press(&["w"]);
        stage.enter("A friend spoke of it");
        assert_eq!(stage.thing("Dune").why.as_deref(), Some("A friend spoke of it"));
        stage.press(&["space", "space", "escape"]);
        assert!(stage.shows("Press w to write one"), "{}", stage.app.text());
        stage.press(&["w"]);
        stage.enter("Plans within plans");
        assert_eq!(stage.thing("Dune").takeaway.as_deref(), Some("Plans within plans"));
        assert!(!stage.shows("Press r"));
        stage.press(&["i"]);
        assert_eq!(typed_first(&stage), "Dune!");
    }
}

#[test]
fn a_digit_right_after_r_gives_that_many_stars_and_one_undo_takes_them_back() {
    let stage = Stage::with_things((130, 40), vec![thing("book", "Dune", "done", TODAY)]);
    let rating = || stage.thing("Dune").rating;
    stage.press(&["r"]);
    assert_eq!(rating(), Some(3.0));
    stage.press(&["r", "2"]);
    assert_eq!((stage.page(), rating()), (Page::Library, Some(2.0)));
    stage.press(&["u"]);
    assert_eq!(rating(), Some(3.0));
    stage.press(&["u"]);
    assert_eq!(rating(), Some(4.0));
    stage.press(&["r", "7"]);
    assert_eq!((stage.page(), rating()), (Page::Library, Some(3.0)));
    stage.press(&["5"]);
    assert_eq!((stage.page(), rating()), (Page::Library, Some(5.0)));
    stage.press(&["r"]);
    stage.app.idle(Duration::from_secs(5));
    stage.press(&["1"]);
    assert_eq!((stage.page(), rating()), (Page::Cockpit, Some(4.0)));
    stage.press(&["8"]);
    stage.click(&Hit::Library(OnLibrary::Rate(4)));
    assert_eq!(rating(), None);
    stage.click(&Hit::Library(OnLibrary::Rate(1)));
    assert_eq!(rating(), Some(1.0));
}

#[test]
fn the_same_digit_as_before_changes_nothing_and_promises_no_undo() {
    let stage = Stage::with_things((130, 40), vec![thing("book", "Dune", "done", TODAY)]);
    let rating = || stage.thing("Dune").rating;
    let before = rating();
    assert_eq!(before, Some(4.0));
    stage.press(&["r", "4"]);
    assert_eq!(rating(), before);
    assert!(stage.shows("as before") && !stage.shows("Press u to undo"), "{}", stage.app.text());
}

#[test]
fn a_window_of_twenty_three_lines_shows_two_shelves() {
    let stage = Stage::with_things((100, 23), whole_library());
    let shown = stage.ui.screen().with(|screen| screen.bookcase().shown);
    assert_eq!(shown, 2, "{}", stage.app.text());
}

#[test]
fn finishing_asks_for_stars_only_when_the_field_is_closed_and_there_are_none() {
    let of = |rating: Option<u8>| {
        let mut fields = fields! { "type": "book", "title": "Dune", "state": "now", "added": TODAY };
        fields.extend(rating.map(|stars| ("rating".to_owned(), stars.into())));
        Stage::with_things((130, 40), vec![Change::create("item", fields)])
    };
    for (rating, asks) in [(None, true), (Some(4), false)] {
        for (typed, key) in [("", "escape"), ("", "enter"), ("Fear", "enter")] {
            let stage = of(rating);
            stage.press(&["space"]);
            assert!(stage.shows("Finished Dune") && !stage.shows("Press r"), "{}", stage.app.text());
            stage.app.type_text(typed);
            stage.press(&[key]);
            assert_eq!(stage.shows("Press r to rate it"), asks, "{typed} {key}\n{}", stage.app.text());
        }
    }
    let stage = of(None);
    stage.press(&["space", "escape", "<"]);
    assert!(stage.shows("Back to now: Dune"), "{}", stage.app.text());
}

#[test]
fn undo_after_dropping_selects_what_came_back() {
    let stage = Stage::with_things((130, 40), whole_library());
    stage.select(stage.id_of("book number 7"));
    stage.press(&["d", "d"]);
    assert_ne!(stage.selected_title(), "book number 7");
    stage.press(&["u"]);
    assert_eq!(stage.selected_title(), "book number 7");
    for page in [Page::Tasks, Page::Journal, Page::Money, Page::Goals, Page::Cockpit] {
        let stage = Stage::demo(page);
        let rows = stage.ui.screen().with(|screen| screen.rows());
        let dropped = rows.into_iter().find(|id| {
            matches!(id, RowId::Entry(_) | RowId::Leftover(_) | RowId::Goal(_) | RowId::Transaction(_))
        });
        let dropped = dropped.unwrap_or_else(|| stage.selected());
        stage.select(dropped.clone());
        stage.press(&["d", "d"]);
        assert_ne!(stage.selected(), dropped, "{page:?}");
        stage.press(&["u"]);
        assert_eq!(stage.selected(), dropped, "{page:?}\n{}", stage.app.text());
    }
}

#[test]
fn the_word_typed_after_the_ready_one_wins_and_a_link_becomes_an_article() {
    let link = "https://doi.org/10.1/abc";
    let stage = Stage::empty(Page::Library);
    for (typed, title, item_type) in [
        ("book Dune by Frank Herbert", "Dune", ItemType::Book),
        ("film Stalker by Tarkovsky", "Stalker", ItemType::Film),
        (link, link, ItemType::Article),
    ] {
        stage.press(&["a"]);
        stage.enter(typed);
        assert_eq!(stage.thing(title).item_type, item_type);
    }
    assert_eq!(stage.thing(link).link.as_deref(), Some(link));
    stage.app.paste("https://example.com/paper");
    stage.press(&["enter"]);
    assert_eq!(stage.thing("https://example.com/paper").item_type, ItemType::Article);
    stage.press(&["g", "g", "o", "ctrl+u"]);
    stage.app.type_text("film ");
    assert!(stage.ui.capture_preview().starts_with("film Stalker by Tarkovsky"));
}

#[test]
fn an_empty_shelf_adds_wherever_it_is_clicked_and_the_line_below_offers_only_what_works() {
    for size in WINDOWS {
        let stage = Stage::with_things(size, Vec::new());
        let footer = stage.app.text().lines().last().unwrap().to_owned();
        assert!(!footer.contains("Space") && !footer.contains("undo"), "{footer}");
        let plank = stage.app.text().lines().position(|line| line.contains("Books to read")).unwrap() as u16;
        for (x, y) in [(50, plank - 1), (6, plank - 6), (45, plank - 4)] {
            stage.app.click(x, y);
            stage.settle();
            assert_eq!(stage.ui.capture_text(), "book ", "{size:?} {x} {y}\n{}", stage.app.text());
            stage.press(&["escape"]);
        }
    }
}

#[test]
fn finished_things_show_whole_titles_and_their_stars_in_one_column_of_a_pile() {
    let stage = Stage::with_things((200, 55), whole_library());
    let text = stage.app.text();
    let finished = text.lines().filter(|line| line.contains('★') && line.contains("number"));
    let columns: std::collections::BTreeSet<usize> =
        finished.map(|line| line.chars().position(|one| one == '★').unwrap()).collect();
    assert_eq!(columns.len(), 1, "{text}");
    assert!(!text.contains('…'), "{text}");
}

#[test]
fn in_every_low_window_everything_stays_inside_and_can_be_clicked() {
    for width in [90, 100, 130] {
        for height in 8..28 {
            let stage = Stage::with_things((width, height), whole_library());
            let text = stage.app.text();
            let footer = text.lines().last().unwrap().to_owned();
            assert!(footer.contains("? all keys"), "{width}x{height}\n{text}");
            let (page, last) =
                stage.ui.screen().with(|screen| (screen.library.body.get(), i32::from(height) - 1));
            for (y, x) in (0..i32::from(height)).flat_map(|y| (0..i32::from(width)).map(move |x| (y, x))) {
                let hit = stage.ui.screen().with(|screen| screen.hit(x, y));
                if matches!(hit, Some(Hit::Library(_) | Hit::Row(RowId::Item(_)))) {
                    assert!(page.contains(x, y) && y < last, "{width}x{height} {x} {y} {hit:?}\n{text}");
                }
            }
            if height >= 11 {
                stage.place_of(&Hit::Library(OnLibrary::Put(ItemState::Now)));
                stage.place_of(&Hit::Library(OnLibrary::Write(Thought::Why)));
            }
        }
    }
}

#[test]
fn every_letter_on_the_shelves_is_readable_on_what_is_painted_under_it() {
    let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
    for size in [(80, 24), (100, 32), (130, 40), (200, 55)] {
        for (state, rating) in [("now", None), ("now", Some(3)), ("want", None), ("done", Some(4))] {
            let changes = (0..36).map(|number| {
                let kind = ["book", "film", "article"][number % 3];
                let title = format!("Title {}", "a".repeat(number / 3));
                let mut fields =
                    fields! { "type": kind, "title": title, "by": "Ann Lee", "state": state, "added": TODAY };
                fields.extend(rating.map(|stars| ("rating".to_owned(), stars.into())));
                Change::create("item", fields)
            });
            let stage = Stage::with_things(size, changes.collect());
            for _ in 0..4 {
                stage.press(&["l"]);
                let frame = stage.app.render();
                for y in 0..u32::from(size.1) - 1 {
                    for x in 0..u32::from(size.0) {
                        let hit = stage.ui.screen().with(|screen| screen.hit(x as i32, y as i32));
                        let cell = frame.cell(x, y).unwrap();
                        let is_letter = cell.symbol.chars().any(|one| one.is_alphanumeric() || one == '★');
                        if is_letter && matches!(hit, Some(Hit::Row(RowId::Item(_)))) {
                            let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                            assert!(contrast >= 4.5, "{size:?} {state} {x} {y} {} {contrast}", cell.symbol);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn the_buttons_put_a_thing_where_they_say_and_finishing_asks_for_a_thought() {
    for size in WINDOWS {
        let stage = Stage::with_things(size, vec![thing("book", "Dune", "want", TODAY)]);
        let put = |state| stage.click(&Hit::Library(OnLibrary::Put(state)));
        put(ItemState::Now);
        assert_eq!(stage.thing("Dune").state, ItemState::Now);
        put(ItemState::Done);
        assert!(stage.ui.capture_preview().starts_with("One thing worth remembering"));
        stage.enter("Fear is the mind-killer");
        let book = stage.thing("Dune");
        assert_eq!((book.state, book.finished), (ItemState::Done, Some(TODAY)));
        assert_eq!(book.takeaway.as_deref(), Some("Fear is the mind-killer"));
        put(ItemState::Want);
        let book = stage.thing("Dune");
        assert_eq!((book.state, book.finished), (ItemState::Want, None));
        stage.press(&["u"]);
        assert_eq!(stage.thing("Dune").state, ItemState::Done);
        stage.press(&["<", "<"]);
        assert_eq!(stage.thing("Dune").state, ItemState::Want);
    }
}

#[test]
fn stars_thoughts_and_the_link_react_to_a_click() {
    let stage = Stage::demo(Page::Library);
    let article = stage.saved().library.items.into_iter().find(|item| item.link.is_some()).unwrap();
    stage.select(RowId::Item(article.reference.clone()));
    stage.click(&Hit::Library(OnLibrary::OpenLink));
    assert_eq!(*stage.opened.borrow(), [article.link.unwrap()]);
    stage.click(&Hit::Library(OnLibrary::Rate(3)));
    assert_eq!(stage.thing(&article.title).rating, Some(3.0));
    stage.click(&Hit::Library(OnLibrary::Write(Thought::Why)));
    assert_eq!(stage.ui.capture_text(), article.why.unwrap());
    stage.press(&["ctrl+u"]);
    stage.enter("To plan better");
    assert_eq!(stage.thing(&article.title).why.as_deref(), Some("To plan better"));
    stage.click(&Hit::Library(OnLibrary::Write(Thought::Why)));
    stage.press(&["ctrl+u", "enter"]);
    assert_eq!(stage.thing(&article.title).why, None);
    stage.select(stage.id_of("Atomic Habits"));
    stage.click(&Hit::Library(OnLibrary::Write(Thought::Takeaway)));
    assert!(stage.ui.capture_text().starts_with("Make the first two minutes easy"));
}

#[test]
fn adding_from_a_shelf_starts_with_the_right_word() {
    let stage = Stage::demo(Page::Library);
    for (hit, word) in [(ItemType::Book, "book "), (ItemType::Film, "film ")] {
        stage.click(&Hit::Library(OnLibrary::Add(hit)));
        assert_eq!(stage.ui.capture_text(), word);
        stage.press(&["escape"]);
    }
    stage.press(&["g", "g", "o"]);
    assert_eq!(stage.ui.capture_text(), "book ");
    stage.press(&["escape", "j", "o"]);
    assert_eq!(stage.ui.capture_text(), "film ");
    stage.enter("Stalker by Andrei Tarkovsky");
    assert_eq!(stage.selected_title(), "Stalker");
    let crowded = Stage::with_things((80, 24), whole_library());
    crowded.click(&Hit::Library(OnLibrary::Add(ItemType::Film)));
    assert_eq!(crowded.ui.capture_text(), "film ");
}

#[test]
fn the_footer_says_what_space_will_do() {
    let stage = Stage::with_things((130, 40), vec![thing("book", "Dune", "want", TODAY)]);
    let footer = || stage.app.text().lines().last().unwrap().to_owned();
    assert!(footer().contains("Space start"), "{}", footer());
    stage.press(&["space"]);
    stage.app.idle(Duration::from_secs(5));
    stage.settle();
    assert!(footer().contains("Space finish"), "{}", footer());
    stage.press(&["space", "escape"]);
    stage.app.idle(Duration::from_secs(5));
    stage.settle();
    assert!(!footer().contains("Space") && footer().contains("back to now"), "{}", footer());
}

#[test]
fn hidden_piles_and_shelves_open_with_a_click_and_with_the_wheel() {
    let stage = Stage::with_things((80, 24), whole_library());
    let last = stage.id_of("book number 26");
    let is_shown = |id: &RowId| {
        let (width, height) = stage.app.size();
        (0..height).any(|y| {
            (0..width).any(|x| {
                let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y)));
                hit == Some(Hit::Row(id.clone()))
            })
        })
    };
    assert!(!is_shown(&last));
    stage.click(&Hit::Library(OnLibrary::Turn(RackType::Books, 1)));
    assert!(is_shown(&last), "{}", stage.app.text());
    assert_eq!(stage.selected_title(), "book number 0");
    stage.click(&Hit::Library(OnLibrary::Turn(RackType::Books, -1)));
    assert!(!is_shown(&last));
    let done = stage.id_of("book number 3");
    assert!(!is_shown(&done));
    stage.click(&Hit::Library(OnLibrary::Reveal(RackType::Finished)));
    assert!(is_shown(&done) && is_shown(&stage.selected()), "{}", stage.app.text());
    stage.click(&Hit::Library(OnLibrary::Reveal(RackType::Books)));
    for _ in 0..12 {
        stage.app.scroll(20, 7, true);
        stage.app.idle(Duration::from_millis(200));
    }
    assert!(is_shown(&stage.id_of("film number 19")) || is_shown(&done), "{}", stage.app.text());
    for _ in 0..12 {
        stage.app.scroll(20, 7, false);
        stage.app.idle(Duration::from_millis(200));
    }
    assert!(is_shown(&stage.id_of("book number 0")), "{}", stage.app.text());
}

#[test]
fn search_shows_a_thing_wherever_it_stands() {
    for size in WINDOWS {
        let stage = Stage::with_things(size, whole_library());
        for title in
            ["book number 26", "film number 19", "article number 5", "book number 23", "book number 0"]
        {
            stage.press(&["1", "/"]);
            stage.app.type_text(title);
            stage.press(&["enter"]);
            assert_eq!((stage.page(), stage.selected_title().as_str()), (Page::Library, title));
            stage.row_on_screen(&stage.selected());
        }
    }
}

#[test]
fn one_thing_nothing_and_odd_titles_look_right() {
    for size in WINDOWS {
        let stage = Stage::with_things(size, vec![thing("film", "Perfect Days", "want", TODAY)]);
        assert!(stage.shows("Perfect Days") && stage.shows("add film") && stage.shows("Books to read"));
        let long = "The unbelievably long and winding title of a book that has sixty letters";
        let odd = [
            ("book", long),
            ("film", "Сто років самотності"),
            ("article", "Donaudampfschifffahrtsgesellschaft"),
        ];
        let mut changes: Vec<Change> =
            odd.iter().map(|(kind, title)| thing(kind, title, "now", TODAY)).collect();
        changes.push(Change::create(
            "item",
            fields! { "type": "book", "title": "Nobody", "state": "done", "added": TODAY, "rating": 5 },
        ));
        let stage = Stage::with_things(size, changes);
        for (_, title) in odd {
            stage.select(stage.id_of(title));
            stage.row_on_screen(&stage.id_of(title));
        }
        stage.select(stage.id_of("Nobody"));
        assert!(stage.shows("★★★★★"));
    }
    let long = "Implementation intentions and goal achievement";
    let stage = Stage::with_things((80, 24), vec![thing("article", long, "want", TODAY)]);
    assert!(stage.shows("goal…"), "{}", stage.app.text());
    let stage = Stage::empty(Page::Library);
    for text in ["add book", "add film", "Your shelf", "film Stalker", "puts it here when you finish it"] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
    stage.press(&["h", "j", "k", "l", "g", "g", "shift+g", "space", "<", "r"]);
    stage.click(&Hit::Library(OnLibrary::Add(ItemType::Book)));
    stage.enter("Dune");
    assert_eq!(stage.selected_title(), "Dune");
}
