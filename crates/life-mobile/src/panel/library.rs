use super::count;
use jiff::civil::Date;
use life_core::Snapshot;
use life_core::library::{Item, ItemState, ItemType, is_web};

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct LibraryPage {
    pub items: Vec<ItemLine>,
    pub finished_this_year: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum ItemKind {
    Book,
    Film,
    Article,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum Shelf {
    Now,
    Want,
    Done,
}

impl From<Shelf> for ItemState {
    fn from(shelf: Shelf) -> Self {
        match shelf {
            Shelf::Now => Self::Now,
            Shelf::Want => Self::Want,
            Shelf::Done => Self::Done,
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ItemLine {
    pub reference: String,
    pub kind: ItemKind,
    pub shelf: Shelf,
    pub title: String,
    pub by: Option<String>,
    pub why: Option<String>,
    pub takeaway: Option<String>,
    pub link: Option<String>,
    pub rating: Option<i32>,
    pub finished: Option<Date>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ReviewPage {
    pub week: Date,
    pub last_day: Date,
    pub went_well: String,
    pub change: String,
    pub focus: String,
    pub is_due: bool,
}

impl LibraryPage {
    pub(super) fn of(data: &Snapshot) -> Self {
        Self {
            items: data.library.items.iter().map(ItemLine::of).collect(),
            finished_this_year: count(data.library.finished_this_year),
        }
    }
}

impl ItemLine {
    fn of(item: &Item) -> Self {
        Self {
            reference: item.reference.clone(),
            kind: match item.item_type {
                ItemType::Book => ItemKind::Book,
                ItemType::Film => ItemKind::Film,
                ItemType::Article => ItemKind::Article,
            },
            shelf: match item.state {
                ItemState::Now => Shelf::Now,
                ItemState::Want => Shelf::Want,
                ItemState::Done => Shelf::Done,
            },
            title: item.title.clone(),
            by: item.by.clone(),
            why: item.why.clone(),
            takeaway: item.takeaway.clone(),
            link: item.link.as_ref().filter(|link| is_web(link)).cloned(),
            rating: item.rating.map(|rating| rating.round().clamp(1.0, 5.0) as i32),
            finished: item.finished,
        }
    }
}

impl ReviewPage {
    pub(super) fn of(data: &Snapshot) -> Self {
        let review = &data.review;
        let note = review.note.as_ref();
        let answer = |text: Option<&String>| text.cloned().unwrap_or_default();
        Self {
            week: review.week,
            last_day: review.last_day,
            went_well: answer(note.and_then(|note| note.went_well.as_ref())),
            change: answer(note.and_then(|note| note.change.as_ref())),
            focus: answer(note.and_then(|note| note.focus.as_ref())),
            is_due: review.is_due,
        }
    }
}
