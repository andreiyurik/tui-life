use super::{Typing, Ui};
use crate::bookcase::{OnLibrary, RackType, Thought, Turned, Way};
use crate::keys::Act;
use crate::screen::{Hit, RowId, Screen, counted};
use life_core::event::Value;
use life_core::library::{Item, ItemState, is_web};
use life_core::{Author, Change, action, fields};
use opentui::input::KeyEvent;

const MOST_STARS: u8 = 5;

pub(super) struct Rated {
    reference: String,
    before: Option<f64>,
    after: f64,
    message: u64,
    events: usize,
}

fn in_stars(rating: f64) -> String {
    counted(rating as usize, "star")
}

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
            Act::PickUp => {
                if let Some(item) = self.selected_item() {
                    self.write_thought(&item, Thought::wanted_for(&item));
                }
            }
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
            OnLibrary::Rate(stars) => self.turn_stars(stars),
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
                if is_second_click {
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
            self.offer_to_rate(&reference, thought);
            return;
        }
        let value = if text.is_empty() { Value::Null } else { Value::from(text) };
        let mut fields = fields! {};
        fields.insert(thought.field().to_owned(), value);
        if self.commit(vec![Change::set("item", &reference, fields)]).is_none() {
            return;
        }
        let is_unrated = self.is_finished_without_stars(&reference);
        self.say(match (thought, text.is_empty()) {
            (_, true) => "Taken away. Press u to undo",
            (Thought::Why, _) => "Saved why",
            (Thought::Takeaway, _) if is_unrated => "Saved to remember. Press r to rate it",
            (Thought::Takeaway, _) => "Saved to remember",
        });
    }

    fn is_finished_without_stars(&self, reference: &str) -> bool {
        let is_so = |item: &Item| item.state == ItemState::Done && item.rating.is_none();
        self.0.screen.with(|screen| screen.item(reference).is_some_and(is_so))
    }

    fn offer_to_rate(&self, reference: &str, thought: Thought) {
        if thought == Thought::Takeaway && self.is_finished_without_stars(reference) {
            self.say(&format!(
                "Finished {}. Press r to rate it",
                self.title_of(&RowId::Item(reference.into()))
            ));
        }
    }

    pub(super) fn leave_capture(&self) {
        self.keep_the_left_one();
        let left = self.0.typing.borrow().clone();
        self.close_capture();
        self.begin_to_read_again();
        if let Typing::Thought(reference, thought) = left {
            self.offer_to_rate(&reference, thought);
        } else if let Typing::Waiting(wait) = left {
            self.leave_wait(&wait);
        }
    }

    fn put_item(&self, item: &Item, state: ItemState) {
        if self.commit(vec![action::put_item(item, state, self.today())]).is_none() {
            return;
        }
        match state {
            ItemState::Want => self.say(&format!("Back on the list: {}", item.title)),
            ItemState::Now if item.state == ItemState::Done => {
                self.say(&format!("Back to now: {}", item.title));
            }
            ItemState::Now => self.say(&format!("Started {}", item.title)),
            ItemState::Done => {
                self.say(&format!("Finished {}", item.title));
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
        let most = f64::from(MOST_STARS);
        let after =
            item.rating.map_or(most, |rating| if rating <= 1.0 { most } else { rating.round() - 1.0 });
        if self.give_stars(&item, after) {
            self.say(&format!("{}: {}. 1 to 5 sets them, r is one less", item.title, in_stars(after)));
            *self.0.rated.borrow_mut() = Some(Rated {
                reference: item.reference,
                before: item.rating,
                after,
                message: self.0.message_number.get(),
                events: self.0.store.borrow().event_count(),
            });
        }
    }

    fn give_stars(&self, item: &Item, rating: f64) -> bool {
        self.commit(vec![Change::set("item", &item.reference, fields! { "rating": rating })]).is_some()
    }

    fn turn_stars(&self, stars: u8) {
        let Some(item) = self.selected_item() else { return };
        let rating = f64::from(stars);
        if item.rating.map(f64::round) != Some(rating) {
            if self.give_stars(&item, rating) {
                self.say(&format!("{}: {}", item.title, in_stars(rating)));
            }
        } else if self
            .commit(vec![Change::set("item", &item.reference, fields! { "rating": Value::Null })])
            .is_some()
        {
            self.say("Rating taken away. Press u to undo");
        }
    }

    pub(super) fn rate_with(&self, key: &KeyEvent) -> bool {
        let Some(rated) = self.0.rated.take() else { return false };
        let is_told = rated.message == self.0.message_number.get()
            && self.0.screen.with(|screen| screen.message.is_some());
        let item = self.selected_item().filter(|item| is_told && item.reference == rated.reference);
        let typed = (0..=9).find(|digit: &u8| key.matches(&digit.to_string()));
        let (Some(item), Some(stars)) = (item, typed) else { return false };
        if !(1..=MOST_STARS).contains(&stars) {
            self.say("Stars go from 1 to 5");
            *self.0.rated.borrow_mut() = Some(Rated { message: self.0.message_number.get(), ..rated });
            return true;
        }
        let rating = f64::from(stars);
        if rating != rated.after {
            let is_last = self.0.store.borrow().event_count() == rated.events;
            if is_last && let Err(error) = self.0.store.borrow_mut().undo(Author::Me) {
                self.complain(&error.not_saved());
                return true;
            }
            if is_last && rated.before == Some(rating) {
                self.reload();
                self.say(&format!("{}: {}, as before", item.title, in_stars(rating)));
                return true;
            }
            if !self.give_stars(&item, rating) {
                return true;
            }
        }
        self.say(&format!("{}: {}. Press u to undo", item.title, in_stars(rating)));
        true
    }

    pub(super) fn open_link(&self) {
        let link = self.selected_item().and_then(|item| item.link);
        match link.filter(|link| is_web(link)) {
            None => self.say("There is no web link here"),
            Some(link) => match (self.0.options.open_link)(&link) {
                Ok(()) => self.say(&format!("Opened {link}")),
                Err(error) => self.complain(&format!("Could not open the link: {error}")),
            },
        }
    }
}
