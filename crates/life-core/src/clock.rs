use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

const DAY_MILLIS: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stamp {
    pub millis: i64,
    pub count: u32,
    pub device: String,
}

impl Stamp {
    pub fn day(&self) -> Option<Date> {
        let at = Timestamp::from_millisecond(self.millis).ok()?;
        Some(at.to_zoned(TimeZone::system()).date())
    }

    pub fn next(now_millis: i64, latest: Option<&Stamp>, device: &str) -> Self {
        let (millis, count) = match latest {
            Some(latest) if latest.millis >= now_millis => {
                latest.count.checked_add(1).map_or((latest.millis + 1, 0), |count| (latest.millis, count))
            }
            _ => (now_millis, 0),
        };
        Self { millis, count, device: device.to_owned() }
    }

    pub(crate) fn far_after(now_millis: i64, latest: Option<&Stamp>, device: &str, leap: u32) -> Self {
        let next = Self::next(now_millis, latest, device);
        match next.count.checked_add(leap) {
            Some(count) => Self { count, ..next },
            None => Self { millis: next.millis + 1, count: leap, ..next },
        }
    }

    pub(crate) fn is_too_far_ahead(&self, now_millis: i64) -> bool {
        self.millis > now_millis + DAY_MILLIS
    }

    pub(crate) fn month(&self) -> Result<String, jiff::Error> {
        let time = Timestamp::from_millisecond(self.millis)?;
        Ok(time.to_zoned(TimeZone::UTC).strftime("%Y-%m").to_string())
    }

    pub fn short_code(&self) -> String {
        const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
        const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
        let hash = self
            .to_string()
            .bytes()
            .fold(FNV_OFFSET, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME));
        let mixed = hash ^ (hash >> 32);
        (0..8).map(|index| ALPHABET[(mixed >> (index * 5) & 31) as usize] as char).collect()
    }
}

impl fmt::Display for Stamp {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let time = Timestamp::from_millisecond(self.millis).map_err(|_| fmt::Error)?;
        write!(formatter, "{time:.3}/{}/{}", self.count, self.device)
    }
}

impl FromStr for Stamp {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || format!("\"{text}\" is not an event id like 2026-12-27T09:12:03.123Z/0/desktop");
        let mut parts = text.splitn(3, '/');
        let (Some(time), Some(count), Some(device)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(invalid());
        };
        if !is_device_name(device) {
            return Err(invalid());
        }
        Ok(Self {
            millis: time.parse::<Timestamp>().map_err(|_| invalid())?.as_millisecond(),
            count: count.parse().map_err(|_| invalid())?,
            device: device.to_owned(),
        })
    }
}

impl Serialize for Stamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Stamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?.parse().map_err(serde::de::Error::custom)
    }
}

pub fn is_device_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

pub fn device_name_from(text: &str) -> Option<String> {
    let name: String = text
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() { character } else { '-' })
        .take(40)
        .collect();
    let name = name.trim_matches('-').to_owned();
    is_device_name(&name).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_survives_a_round_trip_through_text() {
        let stamp = Stamp { millis: 1_798_362_723_123, count: 4, device: "desk-top".into() };
        assert_eq!(stamp.to_string().parse::<Stamp>().unwrap(), stamp);
    }

    #[test]
    fn next_stamp_stays_ahead_when_the_clock_goes_backwards() {
        let latest = Stamp { millis: 5_000, count: 2, device: "phone".into() };
        let next = Stamp::next(1_000, Some(&latest), "desktop");
        assert!(next > latest);
    }

    #[test]
    fn a_full_count_goes_on_in_the_next_millisecond() {
        let latest = Stamp { millis: 5_000, count: u32::MAX, device: "phone".into() };
        let next = Stamp::next(1_000, Some(&latest), "desktop");
        assert_eq!((next.millis, next.count), (5_001, 0));
        assert!(next > latest && Stamp::next(1_000, Some(&next), "desktop") > next);
    }

    #[test]
    fn malformed_stamps_are_rejected() {
        for text in ["", "yesterday/0/desktop", "2026-12-27T09:12:03Z", "2026-12-27T09:12:03Z/0/../etc"] {
            assert!(text.parse::<Stamp>().is_err(), "{text}");
        }
    }

    #[test]
    fn device_names_are_made_safe_for_folders() {
        assert_eq!(device_name_from("My Laptop!\n").as_deref(), Some("my-laptop"));
        assert_eq!(device_name_from("../.."), None);
    }
}
