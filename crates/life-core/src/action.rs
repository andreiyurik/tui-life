use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::library::{Item, ItemState};
use crate::money::Bill;
use crate::today::{Entry, EntryState, EntryType, HabitToday};
use jiff::civil::Date;

pub fn on_day(day: Date) -> Fields {
    fields! { "day": day, "month": Value::Null }
}

pub fn finish_or_reopen(entry: &Entry, today: Date) -> Vec<Change> {
    if entry.entry_type == EntryType::Note {
        return Vec::new();
    }
    let done = entry.state != EntryState::Done;
    let mut fields = fields! { "state": if done { "done" } else { "open" } };
    let is_only_a_step = !entry.stands_alone();
    if done && !is_only_a_step && entry.day.is_none_or(|planned| planned > today) {
        fields.extend(on_day(today));
    }
    let mut changes = if done { finish_subtasks(entry) } else { Vec::new() };
    changes.push(Change::set("entry", &entry.reference, fields));
    changes
}

pub fn finish_leftover(entry: &Entry, today: Date) -> Vec<Change> {
    let mut fields = on_day(today);
    fields.extend(fields! { "state": "done" });
    let mut changes = finish_subtasks(entry);
    changes.push(Change::set("entry", &entry.reference, fields));
    changes
}

fn finish_subtasks(entry: &Entry) -> Vec<Change> {
    let open = entry.subtasks.iter().filter(|subtask| subtask.is_open_task());
    open.map(|subtask| Change::set("entry", &subtask.reference, fields! { "state": "done" })).collect()
}

pub fn check_or_uncheck(habit: &HabitToday, day: Date) -> Change {
    Change::create("check", fields! { "habit": habit.reference, "day": day, "done": !habit.done_today })
}

pub fn pay(bill: &Bill, today: Date) -> Vec<Change> {
    let mut payment = fields! {
        "type": "expense", "text": bill.title, "amount": bill.amount.to_string(),
        "currency": bill.currency, "day": today,
    };
    if let Some(category) = &bill.category {
        payment.extend(fields! { "category": category });
    }
    if let Some(account) = &bill.account {
        payment.extend(fields! { "account": account });
    }
    vec![
        Change::create("transaction", payment),
        Change::set("bill", &bill.reference, fields! { "next": bill.after_payment() }),
    ]
}

pub fn put_item(item: &Item, state: ItemState, today: Date) -> Change {
    let mut fields = fields! { "state": state };
    match state {
        ItemState::Done => fields.extend(fields! { "finished": today }),
        ItemState::Now | ItemState::Want if item.finished.is_some() => {
            fields.extend(fields! { "finished": Value::Null });
        }
        ItemState::Now | ItemState::Want => {}
    }
    Change::set("item", &item.reference, fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Snapshot, Store};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn store_with(changes: Vec<Change>) -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "phone").unwrap();
        store.commit(Author::Me, changes).unwrap();
        (folder, store)
    }

    fn entry(kind: &str, day: Date, state: &str) -> Change {
        Change::create("entry", fields! { "type": kind, "text": "Write", "day": day, "state": state })
    }

    fn shown(store: &Store, day: Date) -> Vec<Entry> {
        Snapshot::of(store, TODAY, day).journal.entries
    }

    #[test]
    fn a_task_finished_early_moves_to_today_and_can_be_reopened() {
        let ahead = date(2026, 12, 30);
        let (_folder, mut store) = store_with(vec![entry("task", ahead, "open")]);
        store.commit(Author::Me, finish_or_reopen(&shown(&store, ahead)[0], TODAY)).unwrap();
        let finished = shown(&store, TODAY)[0].clone();
        assert_eq!((finished.state, finished.day), (EntryState::Done, Some(TODAY)));
        store.commit(Author::Me, finish_or_reopen(&finished, TODAY)).unwrap();
        assert_eq!(shown(&store, TODAY)[0].state, EntryState::Open);
    }

    #[test]
    fn a_task_of_the_past_stays_on_its_day_unless_it_was_left_over() {
        let before = date(2026, 12, 20);
        let (_folder, store) = store_with(vec![entry("task", before, "open")]);
        let task = &shown(&store, before)[0];
        let fields = |changes: Vec<Change>| match changes.into_iter().next_back() {
            Some(Change::Set { fields, .. }) => fields,
            _ => Fields::new(),
        };
        assert!(!fields(finish_or_reopen(task, TODAY)).contains_key("day"));
        assert_eq!(fields(finish_leftover(task, TODAY))["day"], "2026-12-27");
    }

    #[test]
    fn a_note_cannot_be_finished() {
        let (_folder, store) = store_with(vec![entry("note", TODAY, "open")]);
        assert_eq!(finish_or_reopen(&shown(&store, TODAY)[0], TODAY), Vec::new());
    }

    #[test]
    fn a_finished_task_finishes_its_subtasks_and_a_finished_subtask_stays_inside() {
        let task = |reference: &str, more: Fields| {
            let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
            fields.extend(more);
            Change::set("entry", reference, fields)
        };
        let (_folder, mut store) = store_with(vec![
            task("trip", fields! { "day": TODAY }),
            task("tickets", fields! { "parent": "trip" }),
            task("hotel", fields! { "parent": "trip" }),
        ]);
        let trip = shown(&store, TODAY)[0].clone();
        store.commit(Author::Me, finish_or_reopen(&trip.subtasks[0], TODAY)).unwrap();
        assert_eq!(shown(&store, TODAY).len(), 1, "a finished subtask gets no day of its own");
        assert_eq!(shown(&store, TODAY)[0].subtasks_done_and_total(), (1, 2));
        store.commit(Author::Me, finish_or_reopen(&shown(&store, TODAY)[0], TODAY)).unwrap();
        assert_eq!(shown(&store, TODAY)[0].subtasks_done_and_total(), (2, 2));
        store.undo(Author::Me).unwrap();
        assert_eq!(shown(&store, TODAY)[0].subtasks_done_and_total(), (1, 2));
    }

    #[test]
    fn an_item_put_back_on_the_list_is_no_longer_finished() {
        let (_folder, mut store) = store_with(vec![Change::create(
            "item",
            fields! { "type": "book", "title": "Dune", "state": "want", "added": TODAY },
        )]);
        for (state, finished) in
            [(ItemState::Now, None), (ItemState::Done, Some(TODAY)), (ItemState::Want, None)]
        {
            let item = Snapshot::of(&store, TODAY, TODAY).library.items[0].clone();
            store.commit(Author::Me, vec![put_item(&item, state, TODAY)]).unwrap();
            let item = Snapshot::of(&store, TODAY, TODAY).library.items[0].clone();
            assert_eq!((item.state, item.finished), (state, finished));
        }
    }
}
