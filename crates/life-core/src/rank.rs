use crate::clock::Stamp;
use jiff::Timestamp;

const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
const MILLIS_DIGITS: usize = 9;
const COUNT_DIGITS: usize = 4;
const LONGEST: usize = 2000;

pub fn is_rank(text: &str) -> bool {
    (1..=LONGEST).contains(&text.len())
        && text.bytes().all(|byte| DIGITS.contains(&byte))
        && !text.ends_with('0')
}

pub fn of_creation(created: &Stamp) -> String {
    let millis = u64::try_from(created.millis).unwrap_or_default();
    let mut rank = in_digits(millis, MILLIS_DIGITS);
    rank.push_str(&in_digits(u64::from(created.count), COUNT_DIGITS));
    let used = rank.trim_end_matches('0').len();
    rank.truncate(used);
    if rank.is_empty() { "1".to_owned() } else { rank }
}

pub fn at_the_end(above: Option<&str>, whose: &str) -> String {
    let now = Stamp { millis: Timestamp::now().as_millisecond(), count: 0, device: String::new() };
    let now = of_creation(&now);
    match above {
        Some(above) if above >= now.as_str() => format!("{above}{}", mark_of(whose)),
        above => between(above, Some(&now), whose),
    }
}

pub fn several<'a>(
    above: Option<&str>,
    below: Option<&str>,
    whose: impl IntoIterator<Item = &'a str>,
) -> Vec<String> {
    let mut ranks: Vec<String> = Vec::new();
    for whose in whose {
        let above = ranks.last().map(String::as_str).or(above);
        ranks.push(match below {
            Some(_) => between(above, below, whose),
            None => at_the_end(above, whose),
        });
    }
    ranks
}

pub fn between(above: Option<&str>, below: Option<&str>, whose: &str) -> String {
    let mark = mark_of(whose);
    match (above, below) {
        (Some(above), Some(below)) if above < below => marked(&middle(above, Some(below)), &mark, below),
        (Some(above), _) => format!("{above}{mark}"),
        (None, Some(below)) => marked(&middle("", Some(below)), &mark, below),
        (None, None) => middle("", None),
    }
}

fn marked(rank: &str, mark: &str, below: &str) -> String {
    let marked = format!("{rank}{mark}");
    if marked.as_str() < below { marked } else { rank.to_owned() }
}

fn mark_of(whose: &str) -> String {
    let sum = whose.bytes().fold(7_u64, |sum, byte| sum.wrapping_mul(131).wrapping_add(u64::from(byte)));
    let (first, last) = (sum / 35 % 36, sum % 35 + 1);
    [first, last].map(|digit| DIGITS[digit as usize] as char).iter().collect()
}

fn in_digits(mut number: u64, count: usize) -> String {
    let mut digits = vec![b'0'; count];
    for digit in digits.iter_mut().rev() {
        *digit = DIGITS[(number % 36) as usize];
        number /= 36;
    }
    if number > 0 { "z".repeat(count) } else { digits.into_iter().map(char::from).collect() }
}

fn digit_at(rank: &str, place: usize) -> Option<usize> {
    let byte = rank.as_bytes().get(place)?;
    DIGITS.iter().position(|digit| digit == byte)
}

fn middle(above: &str, below: Option<&str>) -> String {
    let mut rank = String::new();
    let mut below = below;
    let mut place = 0;
    loop {
        let low = digit_at(above, place).unwrap_or(0);
        let high = below.map_or(DIGITS.len(), |below| digit_at(below, place).unwrap_or(0));
        if high > low + 1 {
            rank.push(DIGITS[(low + high) / 2] as char);
            return rank;
        }
        if high > low {
            if below.is_some_and(|below| below.len() > place + 1) {
                rank.push(DIGITS[high] as char);
                return rank;
            }
            below = None;
        }
        rank.push(DIGITS[low] as char);
        place += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(millis: i64, count: u32) -> Stamp {
        Stamp { millis, count, device: "desktop".to_owned() }
    }

    #[test]
    fn records_stand_in_the_order_they_were_made() {
        let stamps = [(5, 0), (5, 1), (5, 40), (6, 0), (1_798_362_723_123, 0), (1_798_362_723_123, 1296)];
        let ranks: Vec<String> =
            stamps.map(|(millis, count)| of_creation(&stamp(millis, count))).into_iter().collect();
        assert!(ranks.is_sorted() && ranks.iter().all(|rank| is_rank(rank)), "{ranks:?}");
        assert_eq!(of_creation(&stamp(0, 0)), "1");
    }

    #[test]
    fn there_is_always_a_place_between_two_neighbours() {
        for (above, below) in [
            ("a", "b"),
            ("a", "c"),
            ("a", "a1"),
            ("a", "b5"),
            ("a5", "b"),
            ("az", "b"),
            ("azzz", "b"),
            ("a01", "a02"),
            ("1", "2"),
            ("0jq5k", "0jq5k0001"),
        ] {
            for whose in ["water", "k3f9a2xq", ""] {
                let rank = between(Some(above), Some(below), whose);
                assert!(above < rank.as_str() && rank.as_str() < below, "{above} {rank} {below}");
                assert!(is_rank(&rank), "{rank}");
            }
        }
        for below in ["1", "01", "0jq5k", "a"] {
            let rank = between(None, Some(below), "water");
            assert!(rank.as_str() < below && is_rank(&rank), "{rank} {below}");
        }
    }

    #[test]
    fn a_task_moved_to_the_end_stays_above_the_ones_made_later() {
        let last = of_creation(&stamp(1_700_000_000_000, 7));
        let mut moved = vec![last];
        for step in 0..100 {
            moved.push(at_the_end(moved.last().map(String::as_str), &format!("task-{step}")));
        }
        let later = of_creation(&stamp(Timestamp::now().as_millisecond() + 1, 0));
        moved.push(later);
        assert!(moved.is_sorted_by(|one, next| one < next), "{moved:?}");
        assert!(moved.iter().all(|rank| rank.len() < 60), "{moved:?}");
    }

    #[test]
    fn a_task_of_a_device_whose_clock_is_ahead_can_still_have_one_after_it() {
        let ahead = of_creation(&stamp(Timestamp::now().as_millisecond() + 1_000_000, 0));
        assert!(at_the_end(Some(&ahead), "water") > ahead);
    }

    #[test]
    fn several_tasks_keep_their_order_in_their_new_place() {
        let ranks = several(Some("a"), Some("b"), ["one", "two", "three"]);
        let all: Vec<&str> = ["a"].into_iter().chain(ranks.iter().map(String::as_str)).chain(["b"]).collect();
        assert!(all.is_sorted_by(|one, next| one < next), "{all:?}");
    }

    #[test]
    fn many_moves_to_the_same_place_keep_the_order_and_stay_short() {
        let (first, last) = (of_creation(&stamp(1_000_000, 0)), of_creation(&stamp(1_000_001, 0)));
        let (mut above, mut below) = (first.clone(), last.clone());
        for step in 0..500 {
            let rank = between(Some(&above), Some(&below), &format!("task-{step}"));
            assert!(above < rank && rank < below && is_rank(&rank), "{above} {rank} {below}");
            if step % 2 == 0 { above = rank } else { below = rank }
        }
        assert!(above.len() < 220, "{}", above.len());
        let mut below = last;
        for step in 0..1000 {
            let rank = between(Some(&first), Some(&below), &format!("task-{step}"));
            assert!(first < rank && rank < below && is_rank(&rank), "{first} {rank} {below}");
            below = rank;
        }
        assert!(below.len() < 260, "{}", below.len());
    }

    #[test]
    fn two_devices_that_use_the_same_place_do_not_get_the_same_rank() {
        let (one, other) = (between(Some("a"), Some("c"), "water"), between(Some("a"), Some("c"), "milk"));
        assert_ne!(one, other);
        assert_eq!(one, between(Some("a"), Some("c"), "water"), "the same task gets the same place");
    }

    #[test]
    fn equal_neighbours_still_leave_a_place_after_them() {
        let rank = between(Some("a"), Some("a"), "water");
        assert!("a" < rank.as_str() && is_rank(&rank));
    }

    #[test]
    fn ranks_are_letters_and_digits_with_room_before_them() {
        assert!(is_rank("0jq5k") && is_rank("m"));
        for text in ["", "a0", "A", "a b", "ж"] {
            assert!(!is_rank(text), "{text}");
        }
    }
}
