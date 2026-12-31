mod side;

use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::backup::{Copy, Origin, Why, make};
use life_core::clock::Stamp;
use life_core::restore::{self, Source};
use life_core::{Author, Change, Store, fields, schema};
use life_sync::{Company, Post};
use side::{Device, task};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

struct Pair {
    desktop: Device,
    phone: Device,
    backups: TempDir,
    _desk: Arc<Post>,
    hand: Arc<Post>,
}

impl Pair {
    async fn joined(desktop: Device) -> Self {
        let phone = Device::new("phone");
        let (desk, _news) = desktop.stay().await;
        let hand = phone.post().await;
        hand.join(&desktop.invite().code, Company::One).await.unwrap().first.unwrap();
        Self { desktop, phone, backups: TempDir::new().unwrap(), _desk: desk, hand }
    }

    async fn sync(&self) {
        let known = self.phone.state().devices().unwrap().remove(0);
        for _ in 0..2 {
            let met = self.hand.sync_with(&known).await.unwrap();
            assert_eq!(met.clashes, 0, "{met:?}");
        }
    }

    fn copy(&self) -> Copy {
        let root = self.desktop.root();
        let origin = Origin { root: &root, device: "desktop", settings: &[] };
        make(origin, self.backups.path(), Why::Asked, &Zoned::now()).unwrap().copy
    }

    fn restore(&self, copy: &Copy) -> Option<Copy> {
        let root = self.desktop.root();
        let origin = Origin { root: &root, device: "desktop", settings: &[] };
        let source = Source::Checked(copy.clone());
        let restored = restore::perform(origin, &source, self.backups.path(), &Zoned::now()).unwrap();
        restored.aside.map(|made| made.copy)
    }

    fn assert_both_are_as(&self, expected: &Store) {
        for device in [&self.desktop, &self.phone] {
            let store = device.store();
            assert_eq!(store.issues(), [], "{}", device.name);
            for kind in schema::KINDS {
                let of = |store: &Store| store.records(kind.name).cloned().collect::<Vec<_>>();
                assert_eq!(of(&store), of(expected), "{} on {}", kind.name, device.name);
            }
        }
    }
}

fn lines_of(root: &Path) -> BTreeMap<Stamp, BTreeSet<String>> {
    let mut lines: BTreeMap<Stamp, BTreeSet<String>> = BTreeMap::new();
    let folders = fs::read_dir(root.join("events")).unwrap().map(|entry| entry.unwrap().path());
    let files = folders.flat_map(|folder| fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()));
    let logs: Vec<PathBuf> =
        files.filter(|path| path.extension().is_some_and(|end| end == "jsonl")).collect();
    for line in logs
        .iter()
        .flat_map(|log| fs::read_to_string(log).unwrap().lines().map(str::to_owned).collect::<Vec<_>>())
    {
        let said: serde_json::Value = serde_json::from_str(&line).unwrap();
        lines.entry(said["id"].as_str().unwrap().parse().unwrap()).or_default().insert(line);
    }
    lines
}

fn assert_no_id_has_two_contents(roots: &[PathBuf]) {
    let mut all: BTreeMap<Stamp, BTreeSet<String>> = BTreeMap::new();
    for (id, lines) in roots.iter().flat_map(|root| lines_of(root)) {
        all.entry(id).or_default().extend(lines);
    }
    let shared: Vec<_> = all.iter().filter(|(_, lines)| lines.len() > 1).collect();
    assert!(shared.is_empty(), "{shared:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_reaches_the_other_device_and_no_sync_takes_it_back() {
    let pair = Pair::joined(Device::new("desktop")).await;
    let kept = pair.desktop.store().commit(Author::Me, vec![task("Kept")]).unwrap().remove(0);
    pair.phone.add("From the phone");
    pair.sync().await;
    let copy = pair.copy();
    let changed = vec![Change::set("entry", &kept, fields! { "text": "Changed" }), task("Added")];
    pair.desktop.store().commit(Author::Me, changed).unwrap();
    pair.sync().await;
    pair.phone.store().commit(Author::Me, vec![Change::drop("entry", &kept)]).unwrap();
    pair.phone.add("Later on the phone");
    pair.phone.store().undo(Author::Me).unwrap();
    pair.phone.add("Much later on the phone");
    pair.sync().await;
    let latest = pair.phone.store();

    let aside = pair.restore(&copy).unwrap();
    for _ in 0..3 {
        pair.sync().await;
        pair.assert_both_are_as(&Store::open(copy.data(), "desktop").unwrap());
    }
    assert_eq!(pair.phone.texts(), ["From the phone", "Kept"]);

    pair.restore(&aside);
    pair.sync().await;
    pair.assert_both_are_as(&latest);
    assert_no_id_has_two_contents(&[pair.desktop.root(), pair.phone.root(), aside.data()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_other_device_had_not_sent_yet_comes_after_a_restore_and_stays() {
    let pair = Pair::joined(Device::new("desktop")).await;
    pair.desktop.add("In the copy");
    pair.sync().await;
    let copy = pair.copy();
    pair.desktop.add("Taken back");
    pair.phone.add("Not sent yet");
    pair.restore(&copy);
    assert_eq!(pair.desktop.texts(), ["In the copy"]);
    pair.sync().await;
    assert_eq!(pair.desktop.texts(), ["In the copy", "Not sent yet"]);
    assert_eq!(pair.phone.texts(), pair.desktop.texts());
}

#[tokio::test(flavor = "multi_thread")]
async fn after_a_lost_folder_the_newest_changes_come_back_from_the_other_device() {
    let pair = Pair::joined(Device::new("desktop")).await;
    pair.desktop.add("In the copy");
    pair.sync().await;
    let copy = pair.copy();
    pair.desktop.add("After the copy");
    pair.sync().await;
    fs::remove_dir_all(pair.desktop.root()).unwrap();
    assert!(pair.restore(&copy).is_none());
    assert_eq!(pair.desktop.texts(), ["In the copy"]);
    pair.desktop.add("After the restore");
    pair.sync().await;
    assert_eq!(pair.desktop.texts(), ["After the copy", "After the restore", "In the copy"]);
    assert_eq!(pair.phone.texts(), pair.desktop.texts());
}

fn an_hour_ahead() -> Timestamp {
    static MOMENT: std::sync::OnceLock<Timestamp> = std::sync::OnceLock::new();
    *MOMENT.get_or_init(|| Timestamp::now() + SignedDuration::from_hours(1))
}

#[tokio::test(flavor = "multi_thread")]
async fn ids_the_other_device_saw_are_never_used_again_for_something_else() {
    let pair = Pair::joined(Device::new("desktop")).await;
    pair.phone.store().with_clock(an_hour_ahead).commit(Author::Me, vec![task("Ahead")]).unwrap();
    pair.sync().await;
    let copy = pair.copy();
    for number in 0..5 {
        pair.desktop.add(&format!("Before {number}"));
    }
    pair.sync().await;
    let seen = lines_of(&pair.phone.root());
    let own =
        seen.keys().filter(|id| id.device == "desktop" && id.millis == an_hour_ahead().as_millisecond());
    assert_eq!(own.count(), 5, "the ids follow the clock of the phone, so only their counts differ");

    fs::remove_dir_all(pair.desktop.root()).unwrap();
    pair.restore(&copy);
    for number in 0..5 {
        pair.desktop.add(&format!("After {number}"));
    }
    assert_no_id_has_two_contents(&[pair.desktop.root(), pair.phone.root()]);
    pair.sync().await;
    assert_eq!(pair.desktop.texts().len(), 11);
    assert_eq!(pair.phone.texts(), pair.desktop.texts());
}
