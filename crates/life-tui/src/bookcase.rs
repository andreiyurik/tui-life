mod rack;

pub use rack::{AROUND_A_RATED_TITLE, AROUND_A_TITLE, Place, Rack, RackType};

use crate::canvas::Area;
use life_core::library::{Item, ItemState, ItemType, Library};
use std::cell::Cell;

const WIDE_FROM: i32 = 90;
const DETAILS_WIDTH: i32 = 36;
const BETWEEN: i32 = 2;
const CAPTION_ROWS: i32 = 2;
const HIGH_ENOUGH_FOR_DETAILS: i32 = 18;
const ROOM_FOR_CAPTION: i32 = 5;
const BOARD: i32 = 1;
const HIGHEST_PITCH: i32 = 16;
const SIDE: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thought {
    Why,
    Takeaway,
}

impl Thought {
    pub fn field(self) -> &'static str {
        match self {
            Self::Why => "why",
            Self::Takeaway => "takeaway",
        }
    }

    pub fn of(self, item: &Item) -> Option<&str> {
        match self {
            Self::Why => item.why.as_deref(),
            Self::Takeaway => item.takeaway.as_deref(),
        }
        .filter(|text| !text.is_empty())
    }

    pub fn wanted_for(item: &Item) -> Self {
        let is_only_why_missing = Self::Takeaway.of(item).is_some() && Self::Why.of(item).is_none();
        if item.state == ItemState::Done && !is_only_why_missing { Self::Takeaway } else { Self::Why }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnLibrary {
    Put(ItemState),
    Rate(u8),
    Write(Thought),
    OpenLink,
    Add(ItemType),
    Turn(RackType, isize),
    Reveal(RackType),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Default)]
pub struct LibraryPage {
    pub body: Cell<Area>,
    first_piles: Cell<[usize; RackType::COUNT]>,
    first_rack: Cell<usize>,
}

impl LibraryPage {
    pub fn scrolled(&self) -> ([usize; RackType::COUNT], usize) {
        (self.first_piles.get(), self.first_rack.get())
    }

    pub fn scroll_to(&self, first_piles: [usize; RackType::COUNT], first_rack: usize) {
        self.first_piles.set(first_piles);
        self.first_rack.set(first_rack);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    pub pitch: i32,
    pub book: (i32, i32),
    pub film: (i32, i32),
    pub article: (i32, i32),
    pile: usize,
    least_pile: i32,
    racks: usize,
}

impl Sizes {
    fn of(height: i32) -> Self {
        const LARGE: Sizes = Sizes {
            pitch: 11,
            book: (14, 9),
            film: (19, 7),
            article: (16, 8),
            pile: 8,
            least_pile: 27,
            racks: 3,
        };
        const SMALL: Sizes = Sizes {
            pitch: 8,
            book: (13, 6),
            film: (17, 6),
            article: (16, 5),
            pile: 6,
            least_pile: 26,
            racks: 2,
        };
        let racks = |pitch: i32| (height / pitch) as usize;
        if racks(LARGE.pitch) >= LARGE.racks {
            return Self { racks: racks(LARGE.pitch), ..LARGE };
        }
        if racks(SMALL.pitch) >= 1 {
            return Self { racks: racks(SMALL.pitch), ..SMALL };
        }
        let pitch = height.max(2);
        let rows = (pitch - 1).min(SMALL.book.1);
        let lower = |(width, _): (i32, i32)| (width, rows);
        let (book, film, article) = (lower(SMALL.book), lower(SMALL.film), lower(SMALL.article));
        Self { pitch, book, film, article, pile: rows as usize, racks: 1, ..SMALL }
    }

    fn tallest_pile(&self) -> usize {
        (self.pitch - 1).max(1) as usize
    }

    pub fn of_one(&self, item_type: ItemType) -> (i32, i32) {
        match item_type {
            ItemType::Book => self.book,
            ItemType::Film => self.film,
            ItemType::Article => self.article,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frames {
    pub case: Area,
    pub details: Option<Area>,
    pub caption: Option<Area>,
}

impl Frames {
    fn of(body: Area, library: &Library) -> (Self, Sizes) {
        let is_wide = body.width >= WIDE_FROM && body.height >= HIGH_ENOUGH_FOR_DETAILS;
        let has_caption = !is_wide && body.height >= ROOM_FOR_CAPTION;
        let caption_rows = if has_caption { CAPTION_ROWS } else { 0 };
        let height = body.height - BOARD - caption_rows;
        let mut sizes = Sizes::of(height);
        let is_reading = |item: &Item| item.item_type == ItemType::Article && item.state != ItemState::Done;
        let wanted = if library.items.iter().any(is_reading) { RackType::COUNT } else { RackType::COUNT - 1 };
        sizes.racks = sizes.racks.min(wanted);
        sizes.pitch = (height / sizes.racks as i32).clamp(sizes.pitch, HIGHEST_PITCH.max(sizes.pitch));
        let width = if is_wide { body.width - DETAILS_WIDTH - BETWEEN } else { body.width };
        let case = Area::new(body.x, body.y, width, BOARD + sizes.pitch * sizes.racks as i32);
        let details = is_wide.then(|| Area::new(case.right() + BETWEEN, body.y, DETAILS_WIDTH, body.height));
        let caption = has_caption.then(|| Area::new(body.x, case.bottom(), body.width, CAPTION_ROWS));
        (Self { case, details, caption }, sizes)
    }
}

pub struct Bookcase<'a> {
    pub frames: Frames,
    pub sizes: Sizes,
    pub racks: Vec<Rack<'a>>,
    pub first: usize,
    pub shown: usize,
}

fn racks_of(library: &Library, has_room_for_articles: bool) -> Vec<Rack<'_>> {
    let waiting = |item_type: ItemType| {
        library.items.iter().filter(move |item| item.state != ItemState::Done && item.item_type == item_type)
    };
    let own_articles = has_room_for_articles && waiting(ItemType::Article).next().is_some();
    let mut films: Vec<&Item> = waiting(ItemType::Film).collect();
    if !own_articles {
        films.extend(waiting(ItemType::Article));
    }
    let mut racks = vec![
        Rack::new(RackType::Books, waiting(ItemType::Book).collect()),
        Rack::new(RackType::Films, films),
    ];
    if own_articles {
        racks.push(Rack::new(RackType::Articles, waiting(ItemType::Article).collect()));
    }
    racks.push(Rack::new(RackType::Finished, library.in_state(ItemState::Done).collect()));
    racks
}

impl LibraryPage {
    pub fn rows<'a>(&self, library: &'a Library) -> Vec<Vec<&'a Item>> {
        let has_room = Frames::of(self.body.get(), library).1.racks >= RackType::COUNT;
        racks_of(library, has_room).into_iter().map(|rack| rack.items).collect()
    }

    pub fn bookcase<'a>(&self, library: &'a Library, selected: Option<&str>) -> Bookcase<'a> {
        let (frames, sizes) = Frames::of(self.body.get(), library);
        let mut racks = racks_of(library, sizes.racks >= RackType::COUNT);
        let shown = sizes.racks;
        let mut first = self.first_rack.get().min(racks.len() - shown);
        let chosen =
            selected.and_then(|wanted| racks.iter().position(|rack| rack.position(wanted).is_some()));
        if let Some(chosen) = chosen {
            first = first.clamp((chosen + 1).saturating_sub(shown), chosen);
        }
        self.first_rack.set(first);
        let mut first_piles = self.first_piles.get();
        let room = (frames.case.x + SIDE, frames.case.right() - SIDE);
        for (index, rack) in racks.iter_mut().enumerate() {
            let plank = frames.case.y + BOARD + sizes.pitch * (index as i32 - first as i32 + 1) - 1;
            let remembered = &mut first_piles[rack.rack_type as usize];
            rack.first = *remembered;
            rack.lay_out(room, plank, &sizes);
            let at = selected.and_then(|wanted| rack.position(wanted));
            if let Some((pile, _)) = at.and_then(|at| rack.pile_and_row(at))
                && !(rack.first..rack.first + rack.shown).contains(&pile)
            {
                rack.first = rack.first.clamp((pile + 1).saturating_sub(rack.shown), pile);
                rack.places.clear();
                rack.lay_out(room, plank, &sizes);
            }
            *remembered = rack.first;
        }
        self.first_piles.set(first_piles);
        Bookcase { frames, sizes, racks, first, shown }
    }

    pub fn turn(&self, bookcase: &Bookcase<'_>, rack_type: RackType, by: isize, selected: &str) -> Turned {
        let Some(rack) = bookcase.racks.iter().find(|rack| rack.rack_type == rack_type) else {
            return Turned::Nothing;
        };
        let first = rack.first.saturating_add_signed(by).min(rack.piles - rack.shown);
        if first == rack.first {
            return Turned::Nothing;
        }
        let mut first_piles = self.first_piles.get();
        first_piles[rack_type as usize] = first;
        self.first_piles.set(first_piles);
        let from = rack.position(selected).and_then(|at| rack.pile_and_row(at));
        match from {
            Some(from @ (pile, _)) if !(first..first + rack.shown).contains(&pile) => {
                let nearest = pile.clamp(first, first + rack.shown - 1);
                Turned::Moved(rack.items[rack.across_from(from, nearest)].reference.clone())
            }
            _ => Turned::Stays,
        }
    }

    pub fn reveal(&self, bookcase: &Bookcase<'_>, rack_type: RackType, selected: &str) -> Turned {
        let Some(wanted) = bookcase.racks.iter().position(|rack| rack.rack_type == rack_type) else {
            return Turned::Nothing;
        };
        let last = bookcase.first + bookcase.shown;
        if (bookcase.first..last).contains(&wanted) {
            return Turned::Nothing;
        }
        let first = bookcase.first.clamp((wanted + 1).saturating_sub(bookcase.shown), wanted);
        self.first_rack.set(first);
        let chosen = bookcase.racks.iter().position(|rack| rack.position(selected).is_some());
        match chosen {
            Some(chosen) if !(first..first + bookcase.shown).contains(&chosen) => {
                let way = if chosen < first { Way::Down } else { Way::Up };
                match bookcase.step(selected, way, false) {
                    Some(item) => Turned::Moved(item.reference.clone()),
                    None => Turned::Stays,
                }
            }
            _ => Turned::Stays,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Turned {
    Nothing,
    Stays,
    Moved(String),
}

impl<'a> Bookcase<'a> {
    pub fn shown_racks(&self) -> &[Rack<'a>] {
        &self.racks[self.first..self.first + self.shown]
    }

    pub fn rack_above(&self) -> Option<&Rack<'a>> {
        self.racks[..self.first].iter().rev().find(|rack| !rack.items.is_empty())
    }

    pub fn rack_below(&self) -> Option<&Rack<'a>> {
        self.racks[self.first + self.shown..].iter().find(|rack| !rack.items.is_empty())
    }

    pub fn rack_at(&self, x: i32, y: i32) -> Option<&Rack<'a>> {
        let is_over = self.frames.case.contains(x, y);
        self.shown_racks().iter().find(|rack| is_over && y <= rack.plank)
    }

    pub fn holding(&self, reference: &str) -> Option<&Rack<'a>> {
        self.racks.iter().find(|rack| rack.position(reference).is_some())
    }

    pub fn step(&self, from: &str, way: Way, stays_in_pile: bool) -> Option<&'a Item> {
        let index = self.racks.iter().position(|rack| rack.position(from).is_some())?;
        let rack = &self.racks[index];
        let at = rack.position(from)?;
        if matches!(way, Way::Left | Way::Right) {
            return rack.beside(at, way).map(|at| rack.items[at]);
        }
        if stays_in_pile && let Some(at) = rack.within_pile(at, way) {
            return Some(rack.items[at]);
        }
        let place = rack.places.iter().find(|place| place.item.reference == from)?;
        let next = match way {
            Way::Up => self.racks[..index].iter().rev().find(|rack| !rack.items.is_empty()),
            _ => self.racks[index + 1..].iter().find(|rack| !rack.items.is_empty()),
        }?;
        next.nearest(place.area.x + place.area.width / 2, way)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const WINDOWS: [(i32, i32); 12] = [
        (194, 50),
        (154, 40),
        (124, 35),
        (124, 19),
        (90, 35),
        (89, 45),
        (74, 19),
        (58, 15),
        (38, 7),
        (22, 3),
        (8, 1),
        (1, 0),
    ];

    fn item(item_type: ItemType, state: ItemState, number: usize) -> Item {
        Item {
            reference: format!("{}{}{number}", item_type.name(), state as usize),
            item_type,
            title: format!("Title {number}"),
            state,
            added: date(2026, 12, 1),
            by: None,
            link: None,
            why: None,
            takeaway: None,
            rating: None,
            finished: None,
        }
    }

    fn library(counts: [(ItemType, ItemState, usize); 7]) -> Library {
        let items = counts.into_iter().flat_map(|(item_type, state, count)| {
            (0..count).map(move |number| item(item_type, state, number))
        });
        Library { items: items.collect(), finished_this_year: 0 }
    }

    fn of_size(books: usize, films: usize, articles: usize, now: usize, done: usize) -> Library {
        library([
            (ItemType::Book, ItemState::Now, now),
            (ItemType::Film, ItemState::Now, now),
            (ItemType::Book, ItemState::Want, books),
            (ItemType::Film, ItemState::Want, films),
            (ItemType::Article, ItemState::Want, articles),
            (ItemType::Book, ItemState::Done, done),
            (ItemType::Film, ItemState::Done, done / 2),
        ])
    }

    fn page(window: (i32, i32)) -> LibraryPage {
        let page = LibraryPage::default();
        page.body.set(Area::new(3, 3, window.0, window.1));
        page
    }

    fn all_places<'a>(bookcase: &Bookcase<'a>) -> Vec<Place<'a>> {
        bookcase.shown_racks().iter().flat_map(|rack| rack.places.clone()).collect()
    }

    #[test]
    fn everything_shown_stands_inside_its_shelf_and_nothing_overlaps() {
        for window in WINDOWS.into_iter().filter(|window| window.0 >= 20 && window.1 >= 3) {
            for library in [of_size(0, 0, 0, 0, 0), of_size(1, 0, 0, 1, 1), of_size(14, 11, 2, 1, 20)] {
                let bookcase = page(window).bookcase(&library, None);
                for rack in bookcase.shown_racks() {
                    let top = rack.plank - bookcase.sizes.pitch + 1;
                    for place in &rack.places {
                        let case = bookcase.frames.case;
                        assert!(place.area.x > case.x && place.area.right() < case.right(), "{window:?}");
                        assert!(place.area.y >= top && place.area.bottom() <= rack.plank, "{window:?}");
                    }
                }
                let places = all_places(&bookcase);
                for (index, one) in places.iter().enumerate() {
                    for other in &places[index + 1..] {
                        let apart = one.area.right() <= other.area.x
                            || other.area.right() <= one.area.x
                            || one.area.bottom() <= other.area.y
                            || other.area.bottom() <= one.area.y;
                        assert!(apart, "{window:?} {one:?} {other:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_chosen_thing_is_always_on_screen_and_every_thing_can_be_reached_by_steps() {
        for window in WINDOWS {
            for library in [of_size(14, 11, 2, 1, 20), of_size(0, 3, 0, 9, 0), of_size(60, 40, 9, 0, 90)] {
                let page = page(window);
                let first = page.rows(&library).concat()[0].reference.clone();
                let mut reached = vec![first];
                let mut next = 0;
                while next < reached.len() {
                    let from = reached[next].clone();
                    next += 1;
                    let bookcase = page.bookcase(&library, Some(&from));
                    let is_shown = all_places(&bookcase).iter().any(|place| place.item.reference == from);
                    assert!(is_shown, "{window:?} {from}");
                    for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
                        if let Some(to) = bookcase.step(&from, way, true)
                            && !reached.contains(&to.reference)
                        {
                            reached.push(to.reference.clone());
                        }
                    }
                }
                assert_eq!(reached.len(), library.items.len(), "{window:?}");
            }
        }
    }

    #[test]
    fn choosing_something_that_is_already_shown_moves_nothing() {
        let library = of_size(40, 30, 3, 1, 50);
        for window in WINDOWS {
            let page = page(window);
            let deep = page.rows(&library)[0][30].reference.clone();
            let before = all_places(&page.bookcase(&library, Some(&deep)));
            for chosen in &before {
                let after = all_places(&page.bookcase(&library, Some(&chosen.item.reference)));
                let areas = |places: &[Place<'_>]| {
                    places.iter().map(|place| (place.item.reference.clone(), place.area)).collect::<Vec<_>>()
                };
                assert_eq!(areas(&after), areas(&before), "{window:?}");
            }
        }
    }

    #[test]
    fn turning_a_shelf_shows_every_pile_and_takes_the_cursor_along() {
        let library = of_size(40, 0, 0, 1, 0);
        let page = page((74, 19));
        let mut selected = "book12".to_owned();
        let mut seen = Vec::new();
        loop {
            let bookcase = page.bookcase(&library, Some(&selected));
            seen.extend(all_places(&bookcase).iter().map(|place| place.item.reference.clone()));
            match page.turn(&bookcase, RackType::Books, 1, &selected) {
                Turned::Nothing => break,
                Turned::Stays => {}
                Turned::Moved(to) => selected = to,
            }
        }
        seen.retain(|reference| reference.starts_with("book"));
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 41);
        assert_ne!(selected, "book12");
    }

    #[test]
    fn a_hidden_shelf_comes_when_it_is_asked_for() {
        let library = of_size(3, 3, 0, 1, 9);
        let page = page((74, 19));
        let bookcase = page.bookcase(&library, Some("book00"));
        assert_eq!(bookcase.rack_below().map(|rack| rack.rack_type), Some(RackType::Finished));
        let Turned::Moved(to) = page.reveal(&bookcase, RackType::Finished, "book00") else { panic!() };
        assert_eq!(to, "film00");
        let bookcase = page.bookcase(&library, Some(&to));
        assert_eq!(bookcase.rack_above().map(|rack| rack.rack_type), Some(RackType::Books));
        assert!(bookcase.rack_below().is_none());
    }

    #[test]
    fn a_tall_window_gives_articles_their_own_shelf() {
        let library = of_size(3, 3, 2, 0, 1);
        let racks = |window| page(window).bookcase(&library, None).racks.len();
        assert_eq!((racks((194, 50)), racks((124, 35))), (4, 3));
        assert_eq!(page((124, 35)).bookcase(&library, None).racks[1].title(), "Films and articles");
    }
}
