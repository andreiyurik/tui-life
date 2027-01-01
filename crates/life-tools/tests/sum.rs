use life_core::{Author, Change, Store, fields};
use life_tools::describe::sum_of;
use tempfile::TempDir;

#[test]
fn a_long_list_is_summed_by_what_it_does_and_by_currency() {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    let spent = |own_type: &str, amount: &str, currency: &str| {
        let day = "2026-12-27";
        Change::create(
            "transaction",
            fields! { "type": own_type, "text": "Tea", "amount": amount, "currency": currency, "day": day, "category": "food" },
        )
    };
    let saved = store.commit(Author::Me, vec![spent("expense", "9", "USD")]).unwrap();
    let changes = [
        spent("expense", "4", "USD"),
        spent("expense", "2.50", "USD"),
        spent("expense", "3", "EUR"),
        spent("income", "1000", "USD"),
        Change::set("transaction", saved[0].as_str(), fields! { "amount": "8" }),
        Change::drop("entry", "gone"),
        Change::drop("entry", "gone-too"),
    ];
    assert_eq!(
        sum_of(&changes, &store),
        "Change: 1 expense, 9 USD → 8 USD · delete: 2 entries · new: 3 expenses, 3 EUR and 6.50 USD · new: 1 income, 1 000 USD"
    );
}
