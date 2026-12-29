use super::*;
use life_core::event::Value;

const TYPED: &str = "dd drop";
const SIZES: [(u16, u16); 4] = [(200, 55), (130, 40), (100, 30), (80, 24)];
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

fn with_typed_names(size: (u16, u16), page: Page) -> Stage {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
    demo::fill(&mut store, TODAY).unwrap();
    demo::fill_home(&demo::home(folder.path()), TODAY).unwrap();
    let names = ["text", "title", "details", "note", "cue", "section", "folder", "unit", "remember", "why"];
    let mut changes = Vec::new();
    for kind in
        ["entry", "habit", "goal", "countdown", "bill", "item", "list", "transaction", "focus", "account"]
    {
        for (at, record) in store.records(kind).enumerate() {
            let known = names.iter().filter(|name| record.fields.get(**name).is_some_and(Value::is_string));
            let fields: life_core::Fields = known
                .map(|name| ((*name).to_owned(), Value::from(format!("{TYPED} or u undo {at}"))))
                .collect();
            if !fields.is_empty() {
                changes.push(Change::set(kind, &record.reference, fields));
            }
        }
    }
    store.commit(Author::Me, changes).unwrap();
    Stage::with(folder, store, size, page, true)
}

impl Stage {
    fn typed_words_are_no_buttons(&self, told: &str) -> usize {
        let frame = self.app.text();
        let footer = usize::from(self.app.size().1) - 1;
        let mut seen = 0;
        for (y, line) in frame.lines().take(footer).enumerate() {
            for (at, _) in line.match_indices(TYPED) {
                let x = line[..at].chars().count();
                let hit = self.ui.screen().with(|screen| screen.hit(x as i32, y as i32));
                assert!(!matches!(hit, Some(Hit::Key(_))), "{told} {x} {y} {hit:?}\n{frame}");
                seen += 1;
            }
        }
        seen
    }
}

#[test]
fn nothing_the_person_typed_is_ever_a_button() {
    for page in PAGES {
        let mut seen = 0;
        for size in SIZES {
            let stage = with_typed_names(size, page);
            for keys in [&[][..], &["j"], &["tab"], &["j"], &["tab"], &["tab"], &["l"], &["h", "h"], &["f"]] {
                stage.press(keys);
                seen += stage.typed_words_are_no_buttons(&format!("{page:?} {size:?} {keys:?}"));
            }
        }
        assert!(seen > 0 || page == Page::Health, "{page:?}");
    }
}

#[test]
fn a_message_about_a_typed_title_has_only_its_own_keys() {
    let stage = Stage::new(130, 40, Page::Cockpit, false);
    stage.add("Press dd to drop it");
    stage.typed_words_are_no_buttons("added");
    let told = stage.app.size().1 - 2;
    let key_at = |text: &str| {
        let line = stage.app.text().lines().nth(usize::from(told)).unwrap().to_owned();
        let x = line[..line.find(text).unwrap_or_else(|| panic!("{text} {line}"))].chars().count();
        stage.ui.screen().with(|screen| screen.hit(x as i32, i32::from(told)))
    };
    stage.press(&["space"]);
    assert_eq!(key_at("dd to drop"), Some(Hit::Nothing));
    assert_eq!(key_at("u to undo"), Some(Hit::Key(Act::Undo)));
    stage.press(&["space"]);
    assert!(stage.shows("Open again: Press dd to drop it"));
    assert_eq!(key_at("Press dd"), Some(Hit::Nothing));
}
