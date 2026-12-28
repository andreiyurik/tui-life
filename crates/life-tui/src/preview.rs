use calamine::{Data, Reader, open_workbook_auto};
use encoding_rs::WINDOWS_1251;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use life_core::files::FileType;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

const LARGEST_PICTURE: u32 = 1_200;
const LARGEST_TABLE: u64 = 20_000_000;
const MOST_MEMORY: u64 = 1 << 30;
const MOST_ROWS: usize = 200;
const MOST_COLUMNS: usize = 40;
const MOST_LINES: usize = 400;
const MOST_BYTES: u64 = 400_000;
const TEXTS: &[&str] = &["md", "txt", "rst", "org", "tex", "canvas"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub own_size: (u32, u32),
    pub pixels: Arc<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub name: Option<String>,
    pub others: usize,
    pub rows: Vec<Vec<String>>,
    pub all_rows: usize,
    pub all_columns: usize,
    pub has_more: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    Picture(Picture),
    Sheet(Sheet),
    Text(Vec<String>),
    Nothing(&'static str),
}

fn ending(path: &Path) -> String {
    path.extension().map(|ending| ending.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn can_be_shown(path: &Path) -> bool {
    match FileType::of(path) {
        FileType::Table | FileType::Photo => true,
        FileType::Document => TEXTS.contains(&ending(path).as_str()),
        _ => false,
    }
}

impl Preview {
    pub fn read(path: &Path) -> Self {
        let shown = match FileType::of(path) {
            FileType::Photo => picture(path),
            FileType::Table => sheet(path),
            _ if can_be_shown(path) => text(path),
            _ => None,
        };
        shown.unwrap_or(Self::Nothing("Enter opens it in its program"))
    }
}

fn picture(path: &Path) -> Option<Preview> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(MOST_MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turned) = turned {
        image.apply_orientation(turned);
    }
    let own_size = (image.width(), image.height());
    if own_size.0.max(own_size.1) > LARGEST_PICTURE {
        image = image.thumbnail(LARGEST_PICTURE, LARGEST_PICTURE);
    }
    let pixels = image.into_rgba8();
    let (width, height) = pixels.dimensions();
    Some(Preview::Picture(Picture { width, height, own_size, pixels: Arc::new(pixels.into_raw()) }))
}

fn sheet(path: &Path) -> Option<Preview> {
    if fs::metadata(path).ok()?.len() > LARGEST_TABLE {
        return Some(Preview::Nothing("It is too large to show here. Enter opens it"));
    }
    let sheet = match ending(path).as_str() {
        "csv" | "tsv" => separated(path),
        _ => workbook(path),
    };
    sheet.map(Preview::Sheet)
}

fn workbook(path: &Path) -> Option<Sheet> {
    let mut book = open_workbook_auto(path).ok()?;
    let names = book.sheet_names();
    let mut sheets = names.iter().filter_map(|name| Some((name, book.worksheet_range(name).ok()?)));
    let (name, range) = sheets.find(|(_, range)| !range.is_empty())?;
    let rows = range.rows().take(MOST_ROWS);
    Some(Sheet {
        name: Some(name.clone()),
        others: names.len() - 1,
        rows: rows.map(|row| row.iter().take(MOST_COLUMNS).map(told).collect()).collect(),
        all_rows: range.height(),
        all_columns: range.width(),
        has_more: false,
    })
}

fn told(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::Float(number) => number_told(*number),
        Data::DateTime(moment) if moment.is_datetime() => {
            let (year, month, day, hour, minute, ..) = moment.to_ymd_hms_milli();
            let time =
                if (hour, minute) == (0, 0) { String::new() } else { format!(" {hour:02}:{minute:02}") };
            format!("{year}-{month:02}-{day:02}{time}")
        }
        other => in_one_line(&other.to_string()),
    }
}

fn number_told(number: f64) -> String {
    let rounded = format!("{number:.2}");
    if rounded.contains('.') {
        rounded.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        rounded
    }
}

fn in_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn beginning_of(path: &Path) -> Option<(String, bool)> {
    let mut bytes = Vec::new();
    File::open(path).ok()?.take(MOST_BYTES + 1).read_to_end(&mut bytes).ok()?;
    let is_cut = bytes.len() as u64 > MOST_BYTES;
    if is_cut {
        let end = bytes.iter().rposition(|byte| *byte == b'\n').unwrap_or(bytes.len());
        bytes.truncate(end);
    }
    let text = match str::from_utf8(&bytes) {
        Ok(text) => text.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => WINDOWS_1251.decode(&bytes).0.into_owned(),
    };
    Some((text, is_cut))
}

fn separator_in(text: &str) -> u8 {
    let first = text.lines().next().unwrap_or_default();
    let count = |separator: u8| first.bytes().filter(|byte| *byte == separator).count();
    b"|\t;,".iter().copied().max_by_key(|separator| count(*separator)).unwrap_or(b',')
}

fn separated(path: &Path) -> Option<Sheet> {
    let (text, is_cut) = beginning_of(path)?;
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(if ending(path) == "tsv" { b'\t' } else { separator_in(&text) })
        .from_reader(text.as_bytes());
    let mut sheet = Sheet { has_more: is_cut, ..Sheet::default() };
    for record in reader.records().map_while(Result::ok) {
        sheet.all_rows += 1;
        sheet.all_columns = sheet.all_columns.max(record.len());
        if sheet.rows.len() < MOST_ROWS {
            sheet.rows.push(record.iter().take(MOST_COLUMNS).map(in_one_line).collect());
        }
    }
    Some(sheet)
}

fn text(path: &Path) -> Option<Preview> {
    let (text, _) = beginning_of(path)?;
    let body = text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")).map(|(_, body)| body);
    let lines = body.unwrap_or(&text).trim().lines().take(MOST_LINES);
    Some(Preview::Text(lines.map(|line| line.trim_end().replace('\t', "    ")).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::fs;

    fn sheet_of(name: &str, bytes: &[u8]) -> Sheet {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        fs::write(&path, bytes).unwrap();
        match Preview::read(&path) {
            Preview::Sheet(sheet) => sheet,
            _ => panic!("{name} is not a sheet"),
        }
    }

    #[test]
    fn text_tables_are_read_with_any_separator_and_in_old_russian_letters() {
        let sheet = sheet_of("a.csv", b"Plan;Price\n\"Team; big\";29,5\n");
        assert_eq!(sheet.rows, [["Plan", "Price"], ["Team; big", "29,5"]]);
        let (bytes, ..) = WINDOWS_1251.encode("Город,Цена\nМинск,5\n");
        assert_eq!(sheet_of("b.csv", &bytes).rows[1], ["Минск", "5"]);
        assert_eq!(sheet_of("c.tsv", b"a\tb, c\n").rows, [["a", "b, c"]]);
    }

    #[test]
    fn a_long_table_tells_how_much_there_is() {
        let text: String = (0..1_000).map(|row| format!("{row},x\n")).collect();
        let sheet = sheet_of("long.csv", text.as_bytes());
        assert_eq!((sheet.rows.len(), sheet.all_rows, sheet.all_columns), (MOST_ROWS, 1_000, 2));
        assert!(!sheet.has_more);
        let endless = "1,2\n".repeat(200_000);
        assert!(sheet_of("endless.csv", endless.as_bytes()).has_more);
    }

    #[test]
    fn a_large_picture_is_made_smaller_and_keeps_its_shape() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("wide.png");
        RgbaImage::from_pixel(3_000, 1_000, Rgba([9, 8, 7, 255]))
            .save_with_format(&path, ImageFormat::Png)
            .unwrap();
        let Preview::Picture(picture) = Preview::read(&path) else { panic!("no picture") };
        assert_eq!((picture.width, picture.height, picture.own_size), (1_200, 400, (3_000, 1_000)));
        assert_eq!(picture.pixels.len(), 1_200 * 400 * 4);
        assert_eq!(&picture.pixels[..4], [9, 8, 7, 255]);
    }

    #[test]
    fn a_damaged_or_missing_file_gives_a_sentence_and_not_an_error() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "b.xlsx", "c.heic", "d.pdf", "e.svg"] {
            let path = folder.path().join(name);
            assert!(matches!(Preview::read(&path), Preview::Nothing(_)), "{name}");
            fs::write(&path, "not what it says").unwrap();
            assert!(matches!(Preview::read(&path), Preview::Nothing(_)), "{name}");
        }
    }

    #[test]
    fn a_note_is_shown_without_its_properties() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("note.md");
        fs::write(&path, "---\ntags: x\n---\n\n# Title\n\ttext  \n").unwrap();
        assert!(Preview::read(&path) == Preview::Text(vec!["# Title".into(), "    text".into()]));
    }

    #[test]
    fn numbers_are_told_as_in_the_table() {
        let told = [12.0, 0.1 + 0.2, 1240.5, -3.25, 100.0].map(number_told);
        assert_eq!(told, ["12", "0.3", "1240.5", "-3.25", "100"]);
    }
}
