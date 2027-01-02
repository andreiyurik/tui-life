use jiff::civil::{Date, date};
use life_mobile::{
    Assistant, CameFrom, DayPage, EntryLine, Life, Link, Moment, NowPage, Panel, Reading, Said,
};
use life_sync::Reach;
use std::sync::Arc;

pub const TODAY: Date = date(2026, 12, 27);
pub const DEVICE: &str = "phone-test";

const ZONES: &str = "GB\t+513030-0000731\tEurope/London\nAU\t-3352+15113\tAustralia/Sydney\n\
    UA\t+5026+03031\tEurope/Kyiv\n";
const OLD_ZONES: &str = "L Europe/Kyiv Europe/Kiev\n";

pub fn moment_in(zone: &str, hour: i32, minute: i32) -> Moment {
    Moment { day: TODAY, minute: hour * 60 + minute, zone: zone.to_owned(), minutes_from_greenwich: 0 }
}

pub struct Phone {
    pub folder: tempfile::TempDir,
    pub life: Arc<Life>,
}

impl Phone {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let life = open(&folder, DEVICE);
        Self { folder, life }
    }

    pub fn with_samples() -> Self {
        let phone = Self::new();
        phone.life.fill_with_samples(TODAY).unwrap();
        phone
    }

    pub fn link(&self) -> Arc<Link> {
        let text = |path: &std::path::Path| path.to_str().unwrap().to_owned();
        Link::reaching(Reach::Nearby, text(self.folder.path()), DEVICE.to_owned(), text(&self.state()))
    }

    pub fn read(&self, line: &str) -> Reading {
        let assistant = Assistant::of(self.life.clone(), self.link());
        assistant.understand(line.to_owned(), CameFrom::Speak, TODAY, TODAY).unwrap()
    }

    pub fn add(&self, text: &str) -> String {
        self.add_on(text, TODAY)
    }

    pub fn add_on(&self, text: &str, day: Date) -> String {
        self.life.add(text.to_owned(), day, TODAY).unwrap().text
    }

    pub fn undo(&self) -> Said {
        self.life.undo(None).unwrap()
    }

    pub fn panel(&self) -> Panel {
        self.life.panel(TODAY).unwrap()
    }

    pub fn day(&self, day: Date) -> DayPage {
        self.life.day(day, moment_in("Europe/London", 14, 20)).unwrap()
    }

    pub fn now(&self, hour: i32, minute: i32) -> NowPage {
        self.life.now(moment_in("Europe/London", hour, minute)).unwrap()
    }

    pub fn state(&self) -> std::path::PathBuf {
        self.folder.path().join("state")
    }

    pub fn keep_state(&self) {
        let state = self.state().to_str().unwrap().to_owned();
        self.life.keep_state_in(state, ZONES.to_owned(), OLD_ZONES.to_owned());
    }

    pub fn entry(&self, text: &str) -> EntryLine {
        let home = self.panel().home;
        let offered = home.offers.into_iter().map(|offer| (offer.reference, offer.text));
        let listed = home.one.into_iter().chain(home.others).map(|line| (line.reference, line.text));
        let shown = offered.chain(listed).find(|(_, shown)| shown == text);
        let (reference, _) = shown.unwrap_or_else(|| panic!("{text} is not shown"));
        self.life.entry(reference, TODAY).unwrap()
    }
}

pub fn open(folder: &tempfile::TempDir, device: &str) -> Arc<Life> {
    Life::open(folder.path().to_str().unwrap().to_owned(), device.to_owned()).unwrap()
}

pub fn texts(page: &DayPage) -> Vec<&str> {
    page.entries.iter().map(|entry| entry.text.as_str()).collect()
}
