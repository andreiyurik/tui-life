use crate::event::Change;
use crate::fields;
use crate::library::is_web;
use crate::store::{Record, Store};
use crate::text::{is_unprintable, one_line};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const LINK: &str = "link";
pub const MOST_LINKS: usize = 3;
pub const ADDRESS_WANTED: &str = "A link is a web address that begins with https://";
pub const TOO_MANY: &str = "3 links are the most for one: take one away first";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner<'a> {
    List(&'a str),
    BigGoal(&'a str),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Link {
    #[serde(rename = "ref", default)]
    pub reference: String,
    pub url: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    list: Option<String>,
    #[serde(default)]
    big_goal: Option<String>,
}

impl Serialize for Link {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let told = serde_json::json!({ "ref": self.reference, "name": self.name, "host": self.host() });
        told.serialize(serializer)
    }
}

impl Link {
    pub fn host(&self) -> String {
        host_of(&self.url).unwrap_or_default()
    }

    pub fn label(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.host())
    }

    pub fn told(&self) -> String {
        match (&self.name, self.host()) {
            (Some(name), host) if *name != host => format!("{name} ({host})"),
            (_, host) => host,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Links {
    of_lists: BTreeMap<String, Vec<Link>>,
    of_big_goals: BTreeMap<String, Vec<Link>>,
}

impl Links {
    pub fn of(store: &Store) -> Self {
        let mut records: Vec<&Record> = store.records(LINK).collect();
        records.sort_by(|one, other| one.created.cmp(&other.created));
        let mut links = Self::default();
        for record in records {
            let Some(link) = record.read::<Link>() else { continue };
            let link = Link { reference: record.reference.clone(), ..link };
            match (link.list.clone(), link.big_goal.clone()) {
                (Some(list), _) => links.of_lists.entry(list).or_default().push(link),
                (None, Some(goal)) => links.of_big_goals.entry(goal).or_default().push(link),
                (None, None) => {}
            }
        }
        links
    }

    pub fn on(&self, owner: Owner<'_>) -> &[Link] {
        let found = match owner {
            Owner::List(list) => self.of_lists.get(list),
            Owner::BigGoal(goal) => self.of_big_goals.get(goal),
        };
        found.map_or(&[], Vec::as_slice)
    }
}

pub fn is_web_address(text: &str) -> bool {
    let is_plain = |letter: char| !letter.is_whitespace() && !is_unprintable(letter);
    is_web(text) && text.chars().all(is_plain) && host_of(text).is_some()
}

pub fn host_of(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#', '\\']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = host.strip_prefix("www.").unwrap_or(host).to_lowercase();
    (!host.is_empty()).then_some(host)
}

pub fn told_to_an_assistant(change: &Change, told: &str) -> String {
    if change.kind() == LINK { without_addresses(told) } else { told.to_owned() }
}

fn without_addresses(line: &str) -> String {
    let hidden = |word: &str| {
        let plain = word.trim_end_matches([',', ';', '.', ')']);
        let begins = plain.find("https://").or_else(|| plain.find("http://"))?;
        let host = host_of(&plain[begins..])?;
        Some(format!("{}{host}{}", &plain[..begins], &word[plain.len()..]))
    };
    let words = line.split(' ').map(|word| hidden(word).unwrap_or_else(|| word.to_owned()));
    words.collect::<Vec<_>>().join(" ")
}

pub fn read(typed: &str) -> Option<(String, Option<String>)> {
    let typed = one_line(typed);
    let (urls, name): (Vec<&str>, Vec<&str>) = typed.split(' ').partition(|word| is_web_address(word));
    let [url] = urls.as_slice() else { return None };
    let name = name.join(" ");
    let name = name.trim_matches([':', ' ']);
    Some(((*url).to_owned(), (!name.is_empty()).then(|| name.to_owned())))
}

pub fn add(store: &Store, owner: Owner<'_>, typed: &str) -> Result<Vec<Change>, String> {
    let (url, name) = read(typed).ok_or(ADDRESS_WANTED)?;
    let links = Links::of(store);
    let known = links.on(owner);
    if let Some(same) = known.iter().find(|link| link.url == url) {
        let renames = name.filter(|name| same.name.as_ref() != Some(name));
        return Ok(renames
            .map(|name| Change::set(LINK, &same.reference, fields! { "name": name }))
            .into_iter()
            .collect());
    }
    if known.len() >= MOST_LINKS {
        return Err(TOO_MANY.to_owned());
    }
    let mut fields = match owner {
        Owner::List(list) => fields! { "list": list },
        Owner::BigGoal(goal) => fields! { "big_goal": goal },
    };
    fields.extend(fields! { "url": url });
    if let Some(name) = name {
        fields.extend(fields! { "name": name });
    }
    Ok(vec![Change::create(LINK, fields)])
}

pub fn drop_all(store: &Store, owner: Owner<'_>) -> Vec<Change> {
    Links::of(store).on(owner).iter().map(|link| Change::drop(LINK, &link.reference)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::drop_list;
    use crate::{Author, Error};

    fn home() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let list = fields! { "title": "Channel", "state": "active" };
        store.commit(Author::Me, vec![Change::set("list", "channel", list)]).unwrap();
        (folder, store)
    }

    const CHANNEL: Owner<'_> = Owner::List("channel");

    #[test]
    fn a_link_is_told_by_its_name_or_by_its_short_host() {
        assert_eq!(read("https://www.youtube.com/@me").unwrap().1, None);
        let named = read("My channel: https://t.me/me").unwrap();
        assert_eq!(named, ("https://t.me/me".to_owned(), Some("My channel".to_owned())));
        assert_eq!(host_of("https://www.youtube.com/@me").as_deref(), Some("youtube.com"));
        assert_eq!(host_of("https://youtube.com@evil.example/x").as_deref(), Some("evil.example"));
    }

    #[test]
    fn only_a_plain_web_address_is_a_link() {
        for wrong in ["file:///etc/passwd", "javascript:alert(1)", "https://", "-h", "https://a.b\u{1b}[2J"] {
            assert!(!is_web_address(wrong), "{wrong:?}");
        }
        let (_folder, mut store) = home();
        let change = Change::create(LINK, fields! { "list": "channel", "url": "file:///etc/passwd" });
        assert!(matches!(store.commit(Author::Me, vec![change]), Err(Error::Invalid(_))));
        assert_eq!(add(&store, CHANNEL, "two words"), Err(ADDRESS_WANTED.to_owned()));
    }

    #[test]
    fn three_links_are_the_most_and_the_same_address_only_gets_a_name() {
        let (_folder, mut store) = home();
        for number in 1..=3 {
            let changes = add(&store, CHANNEL, &format!("https://a.example/{number}")).unwrap();
            store.commit(Author::Me, changes).unwrap();
        }
        assert_eq!(add(&store, CHANNEL, "https://a.example/4"), Err(TOO_MANY.to_owned()));
        let forced = Change::create(LINK, fields! { "list": "channel", "url": "https://a.example/4" });
        assert!(store.commit(Author::Me, vec![forced]).is_err());
        let renamed = add(&store, CHANNEL, "https://a.example/2 Studio").unwrap();
        store.commit(Author::Me, renamed).unwrap();
        let links = Links::of(&store);
        let told: Vec<String> = links.on(CHANNEL).iter().map(Link::told).collect();
        assert_eq!(told, ["a.example", "Studio (a.example)", "a.example"]);
        store.undo(Author::Me).unwrap();
        assert_eq!(Links::of(&store).on(CHANNEL)[1].label(), "a.example");
    }

    #[test]
    fn a_dropped_list_takes_its_links_along_and_undo_brings_them_back() {
        let (_folder, mut store) = home();
        let added = add(&store, CHANNEL, "https://t.me/me").unwrap();
        store.commit(Author::Me, added).unwrap();
        store.commit(Author::Me, drop_list(&store, "channel")).unwrap();
        assert!(Links::of(&store).on(CHANNEL).is_empty());
        store.undo(Author::Me).unwrap();
        assert_eq!(Links::of(&store).on(CHANNEL).len(), 1);
    }
}
