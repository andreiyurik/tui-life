use super::*;
use life_core::library::{Item, ItemType};
use life_tui::bookcase::{OnLibrary, RackType, Thought};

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
fn a_click_selects_and_changes_nothing_and_a_double_click_edits() {
    let stage = Stage::with_things((130, 40), whole_library());
    let before = stage.saved();
    let wanted = stage.id_of("book number 7");
    let hit = Hit::Row(wanted.clone());
    let place = stage.place_of(&hit);
    for _ in 0..3 {
        stage.click(&hit);
        stage.app.idle(Duration::from_secs(1));
        assert_eq!((stage.selected(), stage.place_of(&hit)), (wanted.clone(), place));
        assert!(!stage.ui.is_typing());
    }
    assert_eq!(stage.saved(), before);
    stage.app.click(place.0, place.1);
    stage.app.click(place.0, place.1);
    stage.settle();
    assert!(stage.ui.is_typing() && stage.shows("Why you want it"), "{}", stage.app.text());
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
    for text in ["add book", "add film", "Your shelf", "film Arrival", "puts it here when you finish it"] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
    stage.press(&["h", "j", "k", "l", "g", "g", "shift+g", "space", "<", "r"]);
    stage.click(&Hit::Library(OnLibrary::Add(ItemType::Book)));
    stage.enter("Dune");
    assert_eq!(stage.selected_title(), "Dune");
}
