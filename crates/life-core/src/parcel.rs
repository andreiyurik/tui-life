use crate::clock::{Stamp, is_device_name};
use crate::error::{Error, Result};
use crate::location::locked;
use crate::store::{LogLine, append_lines, log_paths};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::Path;

const PIECE_BYTES: usize = 256 * 1024;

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

pub type LeftOut = BTreeMap<String, usize>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub added: usize,
    pub bytes: u64,
    pub clashes: usize,
    pub too_far_ahead: LeftOut,
}

impl std::ops::AddAssign for Taken {
    fn add_assign(&mut self, other: Self) {
        self.added += other.added;
        self.bytes += other.bytes;
        self.clashes += other.clashes;
        for (device, count) in other.too_far_ahead {
            *self.too_far_ahead.entry(device).or_default() += count;
        }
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

pub fn latest_of(root: &Path, device: &str) -> Result<Option<Stamp>> {
    let own = pages(root)?.into_iter().filter(|page| page.device == device);
    let last = own.max_by(|one, other| one.month.cmp(&other.month));
    Ok(last.and_then(|page| lines_by_stamp(&page.bytes, device).into_keys().next_back()))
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

pub(crate) fn changes_held(root: &Path) -> Result<usize> {
    let pages = pages(root)?;
    Ok(pages.iter().map(|page| lines_by_stamp(&page.bytes, &page.device).len()).sum())
}

pub(crate) fn whole_logs(root: &Path) -> Result<Vec<Parcel>> {
    let mut logs = Vec::new();
    for path in log_paths(root)? {
        let Some((device, month)) = place_of(&path) else { continue };
        let lines = String::from_utf8_lossy(&read(&path)?).into_owned();
        logs.push(Parcel { device, month, lines });
    }
    Ok(logs)
}

pub fn parcels_for(root: &Path, theirs: &[Held]) -> Result<Vec<Parcel>> {
    let mut parcels = Vec::new();
    for Page { device, month, bytes } in pages(root)? {
        let known = theirs.iter().find(|held| held.device == device && held.month == month);
        let already = known.map_or(0, |held| shared_start(&bytes, held));
        for piece in pieces_of(&String::from_utf8_lossy(&bytes[already..])) {
            parcels.push(Parcel { device: device.clone(), month: month.clone(), lines: piece });
        }
    }
    Ok(parcels)
}

fn pieces_of(lines: &str) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    for line in lines.split_inclusive('\n').filter(|line| !line.trim().is_empty()) {
        match pieces.last_mut() {
            Some(piece) if piece.len() + line.len() <= PIECE_BYTES => piece.push_str(line),
            _ => pieces.push(line.to_owned()),
        }
    }
    pieces
}

pub fn take_in(root: &Path, parcel: &Parcel, now: Timestamp) -> Result<Taken> {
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
    let bytes = read(&path)?;
    drop_a_half_written_end(&path, &bytes, &parcel.device)?;
    let mut known = lines_by_stamp(&bytes, &parcel.device);
    let (mut taken, mut lines) = (Taken::default(), String::new());
    for line in parcel.lines.lines() {
        let Some((id, said)) = stamped(line, &parcel.device) else { continue };
        match known.get(&id) {
            Some(same) if *same == said => {}
            Some(_) => taken.clashes += 1,
            None if id.is_too_far_ahead(now.as_millisecond()) => {
                *taken.too_far_ahead.entry(id.device).or_default() += 1;
            }
            None => {
                lines.push_str(line);
                lines.push('\n');
                taken.added += 1;
                known.insert(id, said);
            }
        }
    }
    if taken.added > 0 {
        taken.bytes = append_lines(&path, lines.as_bytes())?;
    }
    Ok(taken)
}

fn drop_a_half_written_end(path: &Path, bytes: &[u8], device: &str) -> Result<()> {
    let end = &bytes[whole_lines(bytes)..];
    if end.is_empty() || !matches!(LogLine::read(end, device), LogLine::Damaged(_)) {
        return Ok(());
    }
    let whole = (bytes.len() - end.len()) as u64;
    let log = OpenOptions::new().write(true).open(path);
    log.and_then(|log| log.set_len(whole)).map_err(Error::io(path))
}

fn whole_lines(bytes: &[u8]) -> usize {
    bytes.iter().rposition(|byte| *byte == b'\n').map_or(0, |last| last + 1)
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
        bytes.truncate(whole_lines(&bytes));
        pages.push(Page { device, month, bytes });
    }
    Ok(pages)
}

pub(crate) fn place_of(path: &Path) -> Option<(String, String)> {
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

fn stamped(line: &str, device: &str) -> Option<(Stamp, Value)> {
    let id = LogLine::read(line.as_bytes(), device).stamp()?;
    Some((id, serde_json::from_str(line).ok()?))
}

fn lines_by_stamp(bytes: &[u8], device: &str) -> BTreeMap<Stamp, Value> {
    String::from_utf8_lossy(bytes).lines().filter_map(|line| stamped(line, device)).collect()
}

pub fn print_of(bytes: &[u8]) -> String {
    in_hex(&Sha256::digest(bytes))
}

pub(crate) fn in_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
