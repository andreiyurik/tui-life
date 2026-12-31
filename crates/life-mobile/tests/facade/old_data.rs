use crate::phone::{TODAY, open, texts};
use jiff::ToSpan;
use life_mobile::Moment;
use std::fs;
use std::path::Path;

const OLD_FILE: &str = "events/phone-v7kxv6/2026-12.jsonl";

#[test]
fn data_from_the_first_phone_app_opens_unchanged_and_only_grows() {
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/old-phone").join(OLD_FILE);
    let before = fs::read(&old).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join(OLD_FILE);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, &before).unwrap();

    let life = open(&folder, "phone-v7kxv6");
    let day = TODAY + 3.days();
    let moment = Moment { day, minute: 870, zone: "Europe/London".to_owned(), minutes_from_greenwich: 0 };
    let panel = life.panel(day).unwrap();
    let page = life.day(day, moment.clone()).unwrap();
    life.now(moment).unwrap();
    assert_eq!(panel.health_of_data.unreadable_lines, 0);
    assert!(texts(&page).contains(&"Buy bread") && texts(&page).contains(&"The shop closes at six"));
    assert_eq!(panel.money.figure.value, "4.50 USD");
    assert_eq!(panel.money.net_worth, "900 USD");
    assert_eq!(panel.money.bills[0].title, "Rent");
    assert_eq!(panel.goals.small[0].title, "Spanish");
    assert_eq!(panel.home.habits[0].title, "Read 20 pages");
    assert_eq!(fs::read(&file).unwrap(), before);

    life.add("Buy milk".to_owned(), day, day).unwrap();
    let logs = fs::read_dir(file.parent().unwrap()).unwrap().map(|log| log.unwrap().path());
    let logs = logs.filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"));
    let after: usize = logs.map(|path| fs::read(path).unwrap().len()).sum();
    assert!(fs::read(&file).unwrap().starts_with(&before) && after > before.len());
}
