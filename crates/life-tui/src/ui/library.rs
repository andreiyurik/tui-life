use super::{Typing, Ui};
use crate::bookcase::{OnLibrary, RackType, Thought, Turned, Way};
use crate::keys::Act;
use crate::screen::{Hit, RowId, Screen};
use life_core::event::Value;
use life_core::library::{Item, ItemState};
use life_core::{Change, action, fields};
use std::time::Duration;

const DOUBLE_CLICK: Duration = Duration::from_millis(400);

impl Ui {
    fn is_on_library(&self) -> bool {
        self.0.screen.with(Screen::is_on_library)
    }

    fn selected_item(&self) -> Option<Item> {
        self.0.screen.with(|screen| screen.selected_item().cloned())
    }

    pub(super) fn act_on_library(&self, act: Act) -> bool {
        if !self.is_on_library() {
            return false;
        }
        match act {
            Act::Left => self.step_on_shelf(Way::Left),
            Act::Right => self.step_on_shelf(Way::Right),
            Act::Up => self.step_on_shelf(Way::Up),
            Act::Down => self.step_on_shelf(Way::Down),
            Act::NoDay => self.put_item_back(),
            Act::AddList => {
                let word = self.0.screen.with(|screen| {
                    let item = screen.selected_item()?;
                    screen.bookcase().holding(&item.reference)?.rack_type.takes()
                });
                let word = word.map_or("book", |taken| taken.name());
                self.open_capture(Typing::New, &format!("{word} "));
            }
            _ => return false,
        }
        true
    }

    fn step_on_shelf(&self, way: Way) {
        let next = self.0.screen.with(|screen| {
            let item = screen.selected_item()?;
            let next = screen.bookcase().step(&item.reference, way, true)?;
            Some(next.reference.clone())
        });
        self.select(next.map(RowId::Item));
    }

    pub(super) fn do_on_library(&self, what: OnLibrary) {
        match what {
            OnLibrary::Put(state) => {
                if let Some(item) = self.selected_item().filter(|item| item.state != state) {
                    self.put_item(&item, state);
                }
            }
            OnLibrary::Rate(stars) => self.give_stars(f64::from(stars)),
            OnLibrary::Write(thought) => {
                if let Some(item) = self.selected_item() {
                    self.write_thought(&item, thought);
                }
            }
            OnLibrary::OpenLink => self.open_link(),
            OnLibrary::Add(item_type) => self.open_capture(Typing::New, &format!("{} ", item_type.name())),
            OnLibrary::Turn(rack_type, pages) => {
                let shown = self.0.screen.with(|screen| {
                    let bookcase = screen.bookcase();
                    let rack = bookcase.racks.iter().find(|rack| rack.rack_type == rack_type);
                    rack.map_or(0, |rack| rack.shown_piles() as isize)
                });
                self.turn_shelf_of_books(rack_type, pages * shown);
            }
            OnLibrary::Reveal(rack_type) => {
                self.move_the_view(|screen, chosen| {
                    screen.library.reveal(&screen.bookcase(), rack_type, chosen)
                });
            }
        }
    }

    fn move_the_view(&self, view: impl Fn(&Screen, &str) -> Turned) -> bool {
        let turned = self.0.screen.with(|screen| {
            let chosen = screen.selected_item().map(|item| item.reference.as_str());
            view(screen, chosen.unwrap_or_default())
        });
        match turned {
            Turned::Nothing => return false,
            Turned::Stays => self.0.screen.update(|_| {}),
            Turned::Moved(to) => self.select(Some(RowId::Item(to))),
        }
        true
    }

    fn turn_shelf_of_books(&self, rack_type: RackType, piles: isize) -> bool {
        self.move_the_view(|screen, chosen| screen.library.turn(&screen.bookcase(), rack_type, piles, chosen))
    }

    pub(super) fn wheel_on_library(&self, x: i32, y: i32, by: isize, is_sideways: bool) -> bool {
        if !self.is_on_library() {
            return false;
        }
        if self.is_soon_after_a_wheel() {
            return true;
        }
        let (over, beyond) = self.0.screen.with(|screen| {
            let bookcase = screen.bookcase();
            let beyond = if by > 0 { bookcase.rack_below() } else { bookcase.rack_above() };
            (bookcase.rack_at(x, y).map(|rack| rack.rack_type), beyond.map(|rack| rack.rack_type))
        });
        let has_turned = over.is_some_and(|rack_type| self.turn_shelf_of_books(rack_type, by));
        if let Some(rack_type) = beyond.filter(|_| !has_turned && !is_sideways) {
            self.do_on_library(OnLibrary::Reveal(rack_type));
        }
        true
    }

    pub(super) fn click_on_library(&self, hit: &Hit, is_second_click: bool) -> bool {
        match hit {
            Hit::Library(what) => self.do_on_library(*what),
            Hit::Row(RowId::Item(_)) => {
                let now = self.0.app.now();
                let last = self.0.clicked_at.replace(Some(now));
                let is_double = last.is_some_and(|last| now.duration_since(last) < DOUBLE_CLICK);
                if is_second_click && is_double {
                    self.open_with_a_click();
                }
            }
            _ => return false,
        }
        true
    }

    fn write_thought(&self, item: &Item, thought: Thought) {
        let text = thought.of(item).unwrap_or_default();
        self.open_capture(Typing::Thought(item.reference.clone(), thought), text);
    }

    pub(super) fn save_thought(&self, reference: String, thought: Thought, text: &str) {
        let before = self.0.screen.with(|screen| {
            screen.item(&reference).and_then(|item| thought.of(item)).unwrap_or_default().to_owned()
        });
        if before == text {
            return;
        }
        let value = if text.is_empty() { Value::Null } else { Value::from(text) };
        let mut fields = fields! {};
        fields.insert(thought.field().to_owned(), value);
        if self.commit(vec![Change::set("item", reference, fields)]).is_some() {
            self.say(match (thought, text.is_empty()) {
                (_, true) => "Taken away. Press u to undo",
                (Thought::Why, _) => "Saved why",
                (Thought::Takeaway, _) => "Saved to remember",
            });
        }
    }

    fn put_item(&self, item: &Item, state: ItemState) {
        if self.commit(vec![action::put_item(item, state, self.today())]).is_none() {
            return;
        }
        match state {
            ItemState::Want => self.say(&format!("Back on the list: {}", item.title)),
            ItemState::Now => self.say(&format!("Started {}", item.title)),
            ItemState::Done => {
                self.say(&format!("Finished {}. Press r to rate it", item.title));
                self.write_thought(item, Thought::Takeaway);
            }
        }
    }

    fn put_item_back(&self) {
        let Some(item) = self.selected_item() else { return };
        match item.state {
            ItemState::Done => self.put_item(&item, ItemState::Now),
            ItemState::Now => self.put_item(&item, ItemState::Want),
            ItemState::Want => self.say("It is on your list already"),
        }
    }

    pub(super) fn advance_item(&self, reference: &str) {
        let Some(item) = self.0.screen.with(|screen| screen.item(reference).cloned()) else { return };
        match item.state {
            ItemState::Want => self.put_item(&item, ItemState::Now),
            ItemState::Now => self.put_item(&item, ItemState::Done),
            ItemState::Done => self.perform(Act::Edit),
        }
    }

    pub(super) fn rate(&self) {
        let Some(item) = self.selected_item() else {
            self.say("Only books, films and articles have a rating");
            return;
        };
        let lower = |rating: f64| if rating <= 1.0 { 5.0 } else { rating.round() - 1.0 };
        self.give_stars(item.rating.map_or(5.0, lower));
    }

    fn give_stars(&self, rating: f64) {
        if let Some(item) = self.selected_item().filter(|item| item.rating != Some(rating)) {
            self.commit(vec![Change::set("item", item.reference, fields! { "rating": rating })]);
        }
    }

    pub(super) fn open_link(&self) {
        let link = self.selected_item().and_then(|item| item.link);
        let is_web = |link: &String| link.starts_with("https://") || link.starts_with("http://");
        match link.filter(is_web) {
            None => self.say("There is no web link here"),
            Some(link) => match (self.0.options.open_link)(&link) {
                Ok(()) => self.say(&format!("Opened {link}")),
                Err(error) => self.complain(&format!("Could not open the link: {error}")),
            },
        }
    }
}
