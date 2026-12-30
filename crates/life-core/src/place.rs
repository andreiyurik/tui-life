use crate::error::{Error, Result};
use crate::layout::on_us_layout;
use crate::location::replace_file;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::iter;
use std::path::Path;

const FILE: &str = "place.json";
const STEPS_IN_A_DEGREE: f64 = 10.0;
const MOST_FOUND: usize = 8;
const MOST_LINKS_IN_A_ROW: usize = 4;
pub const ASKED_FOR: &str = "A large city, or 48.9 2.4";
pub const NOTHING_FOUND: &str = "Not in the list. Type coordinates, like 48.9 2.4";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Written")]
pub struct Place {
    name: Option<String>,
    latitude: f64,
    longitude: f64,
}

#[derive(Deserialize)]
struct Written {
    name: Option<String>,
    latitude: f64,
    longitude: f64,
}

impl TryFrom<Written> for Place {
    type Error = &'static str;

    fn try_from(written: Written) -> std::result::Result<Self, Self::Error> {
        let place = Self::at(written.latitude, written.longitude).ok_or("not a place on the Earth")?;
        Ok(Self { name: written.name, ..place })
    }
}

fn rounded(degrees: f64) -> f64 {
    (degrees * STEPS_IN_A_DEGREE).round() / STEPS_IN_A_DEGREE + 0.0
}

fn degrees_of(word: &str) -> Option<(f64, Option<char>)> {
    let word = word.replace('°', "").to_ascii_uppercase();
    let side = word.chars().next_back().filter(|last| "NSEW".contains(*last));
    let number = word.trim_end_matches(['N', 'S', 'E', 'W']);
    let is_a_number = number.chars().all(|sign| sign.is_ascii_digit() || "+-.".contains(sign));
    let degrees = number.parse::<f64>().ok().filter(|_| is_a_number)?;
    match side {
        Some('S' | 'W') => (degrees >= 0.0).then_some((-degrees, side)),
        _ => Some((degrees, side)),
    }
}

fn words_of_coordinates(typed: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in typed.split_whitespace().map(|word| word.trim_end_matches(',')) {
        let is_a_side = word.len() == 1 && "NSEWnsew".contains(word);
        match words.last_mut().filter(|_| is_a_side) {
            Some(last) => last.push_str(word),
            None => words.push(word.to_owned()),
        }
    }
    match words.as_slice() {
        [one] => one.split(',').map(str::to_owned).collect(),
        _ => words.iter().map(|word| word.replace(',', ".")).collect(),
    }
}

fn degrees_in_the_table(digits: &str) -> Option<f64> {
    let (sign, digits) = (if digits.starts_with('-') { -1.0 } else { 1.0 }, digits.get(1..)?);
    let (degrees, rest) = match digits.len() {
        4 | 6 => digits.split_at(2),
        5 | 7 => digits.split_at(3),
        _ => return None,
    };
    let part = |text: &str| text.parse::<u32>().ok().map(f64::from);
    let seconds = rest.get(2..).filter(|text| !text.is_empty()).map_or(Some(0.0), part)?;
    Some(sign * (part(degrees)? + part(rest.get(..2)?)? / 60.0 + seconds / 3600.0))
}

impl Place {
    pub fn at(latitude: f64, longitude: f64) -> Option<Self> {
        let is_on_earth = (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude);
        is_on_earth.then(|| Self { name: None, latitude: rounded(latitude), longitude: rounded(longitude) })
    }

    pub fn read(typed: &str) -> Option<Self> {
        let words = words_of_coordinates(&on_us_layout(typed));
        let [first, second] = words.as_slice() else { return None };
        match (degrees_of(first)?, degrees_of(second)?) {
            ((latitude, None | Some('N' | 'S')), (longitude, None | Some('E' | 'W'))) => {
                Self::at(latitude, longitude)
            }
            ((longitude, Some('E' | 'W')), (latitude, Some('N' | 'S'))) => Self::at(latitude, longitude),
            _ => None,
        }
    }

    fn of_the_table(digits: &str) -> Option<Self> {
        let second = digits.get(1..)?.find(['+', '-'])? + 1;
        Self::at(degrees_in_the_table(&digits[..second])?, degrees_in_the_table(&digits[second..])?)
    }

    pub fn latitude(&self) -> f64 {
        self.latitude
    }

    pub fn longitude(&self) -> f64 {
        self.longitude
    }

    pub fn load(folder: &Path) -> Option<Self> {
        serde_json::from_str(&fs::read_to_string(folder.join(FILE)).ok()?).ok()?
    }

    pub fn keep(folder: &Path, place: Option<&Self>) -> Result<()> {
        fs::create_dir_all(folder).map_err(Error::io(folder))?;
        let text = serde_json::to_string_pretty(&place).map_err(Error::Encode)?;
        replace_file(folder, FILE, &text)
    }
}

impl fmt::Display for Place {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            return formatter.write_str(name);
        }
        let north = if self.latitude < 0.0 { 'S' } else { 'N' };
        let east = if self.longitude < 0.0 { 'W' } else { 'E' };
        write!(formatter, "{} {north} {} {east}", self.latitude.abs(), self.longitude.abs())
    }
}

#[derive(Clone, Debug, PartialEq)]
struct City {
    place: Place,
    name: String,
    part_of_the_world: String,
    zone: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub place: Place,
    pub aside: String,
}

impl City {
    fn read(line: &str) -> Option<Self> {
        let mut columns = line.split('\t').skip(1);
        let (digits, zone) = (columns.next()?, columns.next()?);
        let name = zone.rsplit('/').next()?.replace('_', " ");
        Some(Self {
            place: Place { name: Some(name.clone()), ..Place::of_the_table(digits)? },
            name,
            part_of_the_world: zone.split('/').next()?.to_owned(),
            zone: zone.to_owned(),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cities {
    cities: Vec<City>,
    zones_by_old_name: HashMap<String, String>,
}

fn read_link(line: &str) -> Option<(String, String)> {
    let mut words = line.strip_prefix("L ")?.split_whitespace();
    let (zone, old_name) = (words.next()?, words.next()?);
    Some((old_name.to_owned(), zone.to_owned()))
}

fn plain(name: &str) -> String {
    name.to_lowercase().replace(['-', '_', '\''], " ").trim().to_owned()
}

impl Cities {
    pub fn read(table_of_zones: &str, links: &str) -> Self {
        let lines = table_of_zones.lines().filter(|line| !line.starts_with('#'));
        Self {
            cities: lines.filter_map(City::read).collect(),
            zones_by_old_name: links.lines().filter_map(read_link).collect(),
        }
    }

    pub fn of_the_zone(&self, zone: &str) -> Option<&Place> {
        let newer = |name: &&str| self.zones_by_old_name.get(*name).map(String::as_str);
        let mut names = iter::successors(Some(zone), newer).take(MOST_LINKS_IN_A_ROW);
        names.find_map(|name| self.cities.iter().find(|city| city.zone == name)).map(|city| &city.place)
    }

    pub fn find(&self, typed: &str) -> Vec<Found> {
        let typed_place =
            Place::read(typed).map(|place| Found { place, aside: "these coordinates".to_owned() });
        let cities = self.cities_called(typed).into_iter();
        let cities =
            cities.map(|city| Found { place: city.place.clone(), aside: city.part_of_the_world.clone() });
        typed_place.into_iter().chain(cities).collect()
    }

    fn cities_called(&self, typed: &str) -> Vec<&City> {
        let as_typed = self.named(&plain(typed));
        if as_typed.is_empty() { self.named(&plain(&on_us_layout(typed))) } else { as_typed }
    }

    fn named(&self, wanted: &str) -> Vec<&City> {
        if wanted.is_empty() {
            return Vec::new();
        }
        let has_it = |city: &&City| plain(&city.name).contains(wanted);
        let mut found: Vec<&City> = self.cities.iter().filter(has_it).collect();
        found.sort_by_key(|city| !plain(&city.name).starts_with(wanted));
        found.truncate(MOST_FOUND);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "#codes\tcoordinates\tTZ\n\
        GB\t+513030-0000731\tEurope/London\n\
        AU\t-3352+15113\tAustralia/Sydney\tNew South Wales\n\
        VN\t+1045+10640\tAsia/Ho_Chi_Minh\n\
        CA\t+4906-11631\tAmerica/Creston\n\
        XX\tnot a place\tEurope/Nowhere\n";

    const LINKS: &str = "# version 2026b\n\
        Z Europe/London -0:1:15 - LMT 1847 D\n\
        L Europe/London GB\n\
        L GB GB-Eire\n\
        L Asia/Ho_Chi_Minh Asia/Saigon\n\
        L Round/About About/Round\n\
        L About/Round Round/About\n";

    fn coordinates(place: &Place) -> (f64, f64) {
        (place.latitude(), place.longitude())
    }

    #[test]
    fn a_time_zone_names_a_city_and_about_where_it_is() {
        let cities = Cities::read(TABLE, LINKS);
        let place = |zone: &str| cities.of_the_zone(zone).map(coordinates);
        assert_eq!(place("Europe/London"), Some((51.5, -0.1)));
        assert_eq!(place("Australia/Sydney"), Some((-33.9, 151.2)));
        assert_eq!([place("UTC"), place("Europe/Nowhere")], [None, None]);
        assert_eq!(cities.of_the_zone("Asia/Ho_Chi_Minh").unwrap().to_string(), "Ho Chi Minh");
    }

    #[test]
    fn an_old_name_of_a_time_zone_leads_to_the_place_of_the_new_one() {
        let cities = Cities::read(TABLE, LINKS);
        let name = |zone: &str| cities.of_the_zone(zone).map(ToString::to_string);
        assert_eq!(name("GB").as_deref(), Some("London"));
        assert_eq!(name("GB-Eire").as_deref(), Some("London"));
        assert_eq!(name("Asia/Saigon").as_deref(), Some("Ho Chi Minh"));
        assert_eq!([name("About/Round"), name("UTC")], [None, None]);
    }

    #[test]
    fn a_city_is_found_by_a_part_of_its_name_on_both_layouts() {
        let cities = Cities::read(TABLE, LINKS);
        let names =
            |typed: &str| cities.find(typed).iter().map(|found| found.place.to_string()).collect::<Vec<_>>();
        assert_eq!(names("lon"), ["London"]);
        assert_eq!(names("дщтвщт"), ["London"]);
        assert_eq!(names("ho-chi"), ["Ho Chi Minh"]);
        assert_eq!(names("on"), ["London", "Creston"]);
        assert_eq!(cities.find("lon")[0].aside, "Europe");
        assert_eq!(names("48.9 2.4"), ["48.9 N 2.4 E"]);
        assert!(names("Atlantis").is_empty() && names("  ").is_empty());
    }

    #[test]
    fn coordinates_are_read_as_people_write_them_and_kept_to_about_ten_kilometres() {
        for typed in [
            "51.5074 -0.1278",
            "51.5074, -0.1278",
            "51.5074,-0.1278",
            "51.5074N 0.1278W",
            "51.5074° N, 0.1278° W",
            "0.1278 W 51.5074 N",
            "51,5074 -0,1278",
            "51ю5074 -0ю1278",
        ] {
            assert_eq!(Place::read(typed).as_ref().map(coordinates), Some((51.5, -0.1)), "{typed}");
        }
        assert_eq!(Place::read("-33.87 151.21").unwrap().to_string(), "33.9 S 151.2 E");
        for typed in ["", "51.5", "91 0", "0 181", "London", "1 2 3", "nan inf", "10 E 20 E", "-5S 10E"] {
            assert_eq!(Place::read(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_kept_place_is_read_back_and_a_broken_file_is_no_place() {
        let folder = tempfile::tempdir().unwrap();
        let london = Cities::read(TABLE, LINKS).of_the_zone("Europe/London").unwrap().clone();
        Place::keep(folder.path(), Some(&london)).unwrap();
        assert_eq!(Place::load(folder.path()), Some(london));
        Place::keep(folder.path(), None).unwrap();
        assert_eq!(Place::load(folder.path()), None);
        for text in ["{", r#"{"name":null,"latitude":200.0,"longitude":0.0}"#] {
            fs::write(folder.path().join(FILE), text).unwrap();
            assert_eq!(Place::load(folder.path()), None, "{text}");
        }
        let exact = r#"{"name":null,"latitude":51.50853,"longitude":-0.12574}"#;
        fs::write(folder.path().join(FILE), exact).unwrap();
        assert_eq!(Place::load(folder.path()).as_ref().map(coordinates), Some((51.5, -0.1)));
    }
}
