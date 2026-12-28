use crate::store::{Record, Store};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemType {
    Book,
    Film,
    Article,
}

pub fn is_web(link: &str) -> bool {
    link.starts_with("https://") || link.starts_with("http://")
}

impl ItemType {
    pub fn name(self) -> &'static str {
        match self {
            Self::Book => "book",
            Self::Film => "film",
            Self::Article => "article",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemState {
    Now,
    Want,
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(rename = "ref", default)]
    pub reference: String,
    #[serde(rename = "type")]
    pub item_type: ItemType,
    pub title: String,
    pub state: ItemState,
    pub added: Date,
    pub by: Option<String>,
    pub link: Option<String>,
    pub why: Option<String>,
    pub takeaway: Option<String>,
    pub rating: Option<f64>,
    pub finished: Option<Date>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Library {
    pub items: Vec<Item>,
    pub finished_this_year: usize,
}

impl Library {
    pub fn of(store: &Store, today: Date) -> Self {
        let mut records: Vec<&Record> = store.records("item").collect();
        records.sort_by(|left, right| left.created.cmp(&right.created));
        let mut items: Vec<Item> = records
            .into_iter()
            .filter_map(|record| Some(Item { reference: record.reference.clone(), ..record.read::<Item>()? }))
            .collect();
        items.sort_by_key(|item| {
            let newest_first = item.finished.map(std::cmp::Reverse);
            (item.state, (item.state == ItemState::Want).then_some(item.item_type), newest_first)
        });
        let finished_this_year = items
            .iter()
            .filter(|item| item.state == ItemState::Done)
            .filter(|item| item.finished.is_some_and(|day| day.year() == today.year()))
            .count();
        Self { items, finished_this_year }
    }

    pub fn in_state(&self, state: ItemState) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |item| item.state == state)
    }
}
