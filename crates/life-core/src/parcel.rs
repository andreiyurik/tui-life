use crate::clock::{Stamp, is_device_name};
use crate::error::{Error, Result};
use crate::event::Event;
use crate::location::locked;
use crate::store::{append_lines, log_paths};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    pub device: String,
    pub month: String,
    pub length: u64,
    pub print: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parcel {
    pub device: String,
    pub month: String,
    pub lines: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub added: usize,
    pub bytes: u64,
    pub clashes: usize,
}

impl std::ops::AddAssign for Taken {
    fn add_assign(&mut self, other: Self) {
        self.added += other.added;
        self.bytes += other.bytes;
        self.clashes += other.clashes;
    }
}

struct Page {
    device: String,
    month: String,
    bytes: Vec<u8>,
}

pub fn bytes_held(root: &Path) -> Result<u64> {
    let mut bytes = 0;
    for path in log_paths(root)? {
        bytes += fs::metadata(&path).map_err(Error::io(&path))?.len();
    }
    Ok(bytes)
}

pub fn held(root: &Path) -> Result<Vec<Held>> {
    let held = pages(root)?.into_iter().map(|Page { device, month, bytes }| Held {
        device,
        month,
        length: bytes.len() as u64,
        print: print_of(&bytes),
    });
    Ok(held.collect())
}

pub fn parcels_for(root: &Path, theirs: &[Held]) -> Result<Vec<Parcel>> {
    let mut parcels = Vec::new();
    for Page { device, month, bytes } in pages(root)? {
        let known = theirs.iter().find(|held| held.device == device && held.month == month);
        let already = known.map_or(0, |held| shared_start(&bytes, held));
        let lines = String::from_utf8_lossy(&bytes[already..]).into_owned();
        if !lines.trim().is_empty() {
            parcels.push(Parcel { device, month, lines });
        }
    }
    Ok(parcels)
}

pub fn take_in(root: &Path, parcel: &Parcel) -> Result<Taken> {
    if !is_device_name(&parcel.device) {
        return Err(Error::DeviceName(parcel.device.clone()));
    }
    if !is_month(&parcel.month) {
        return Err(Error::invalid(format!("\"{}\" is not a month like 2026-12", parcel.month)));
    }
    let folder = root.join("events").join(&parcel.device);
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    let _lock = locked(&folder.join(".lock"))?;
    let path = folder.join(format!("{}.jsonl", parcel.month));
    let mut known = events_in(&read(&path)?);
    let (mut taken, mut lines) = (Taken::default(), String::new());
    for line in parcel.lines.lines() {
        let Some(event) = event_in(line).filter(|event| event.id.device == parcel.device) else { continue };
        match known.get(&event.id) {
            Some(same) if *same == event => {}
            Some(_) => taken.clashes += 1,
            None => {
                lines.push_str(line);
                lines.push('\n');
                taken.added += 1;
                known.insert(event.id.clone(), event);
            }
        }
    }
    if taken.added > 0 {
        taken.bytes = append_lines(&path, lines.as_bytes())?;
    }
    Ok(taken)
}

fn shared_start(bytes: &[u8], held: &Held) -> usize {
    let start = usize::try_from(held.length).ok().and_then(|length| bytes.get(..length));
    start.filter(|start| print_of(start) == held.print).map_or(0, <[u8]>::len)
}

fn pages(root: &Path) -> Result<Vec<Page>> {
    let mut pages = Vec::new();
    for path in log_paths(root)? {
        let Some((device, month)) = place_of(&path) else { continue };
        let mut bytes = read(&path)?;
        bytes.truncate(bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |last| last + 1));
        pages.push(Page { device, month, bytes });
    }
    Ok(pages)
}

fn place_of(path: &Path) -> Option<(String, String)> {
    let device = path.parent()?.file_name()?.to_str().filter(|name| is_device_name(name))?;
    let month = path.file_stem()?.to_str().filter(|month| is_month(month))?;
    Some((device.to_owned(), month.to_owned()))
}

fn is_month(text: &str) -> bool {
    text.len() == 7
        && text.bytes().enumerate().all(
            |(index, byte)| {
                if index == 4 { byte == b'-' } else { byte.is_ascii_digit() }
            },
        )
}

fn read(path: &Path) -> Result<Vec<u8>> {
    match fs::read(path) {
        Ok(bytes) => Ok(bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(Error::io(path)(error)),
    }
}

fn event_in(line: &str) -> Option<Event> {
    serde_json::from_str(line).ok()
}

fn events_in(bytes: &[u8]) -> BTreeMap<Stamp, Event> {
    let text = String::from_utf8_lossy(bytes);
    text.lines().filter_map(event_in).map(|event| (event.id.clone(), event)).collect()
}

fn print_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}
