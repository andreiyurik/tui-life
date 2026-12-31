use super::task::clock_time;

const AFTERNOON_UNTIL: u32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PartOfDay {
    Morning,
    Afternoon,
    Evening,
    Night,
    BeforeNoon,
    AfterNoon,
}

const PARTS: [(&[&str], PartOfDay); 12] = [
    (&["in", "the", "morning"], PartOfDay::Morning),
    (&["in", "the", "afternoon"], PartOfDay::Afternoon),
    (&["in", "the", "evening"], PartOfDay::Evening),
    (&["at", "night"], PartOfDay::Night),
    (&["am"], PartOfDay::BeforeNoon),
    (&["a.m."], PartOfDay::BeforeNoon),
    (&["pm"], PartOfDay::AfterNoon),
    (&["p.m."], PartOfDay::AfterNoon),
    (&["утра"], PartOfDay::Morning),
    (&["дня"], PartOfDay::Afternoon),
    (&["вечера"], PartOfDay::Evening),
    (&["ночи"], PartOfDay::Night),
];
const ALSO_COUNTED: [&str; 2] = ["дня", "ночи"];
const HOURS: [&str; 4] = ["o'clock", "часов", "часа", "час"];

impl PartOfDay {
    fn hour(self, typed: u32) -> Option<u32> {
        match (self, typed) {
            (Self::Morning, 1..=11) | (Self::BeforeNoon, 1..=11) | (Self::Night, 1..=5) => Some(typed),
            (Self::BeforeNoon, 12) => Some(0),
            (Self::Afternoon, 12..=18) | (Self::Evening, 16..=23) | (Self::AfterNoon, 12) => Some(typed),
            (Self::Afternoon, 1..=6)
            | (Self::Evening, 4..=11)
            | (Self::Night, 8..=11)
            | (Self::AfterNoon, 1..=11) => Some(typed + 12),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct HourInWords {
    pub time: String,
    pub used: usize,
    pub needs_a_day: bool,
    pub is_led: bool,
}

pub(super) fn is_before_a_time(word: &str) -> bool {
    matches!(word.to_lowercase().as_str(), "at" | "в" | "во")
}

fn typed_time(word: &str) -> Option<(u32, &str)> {
    let (hour, minute) = word.split_once(':').unwrap_or((word, "00"));
    let is_short = matches!(hour.len(), 1 | 2) && hour.bytes().all(|byte| byte.is_ascii_digit());
    is_short.then(|| Some((hour.parse().ok()?, minute))).flatten()
}

pub(super) fn read(words: &[&str]) -> Option<HourInWords> {
    let is_led = words.first().is_some_and(|word| is_before_a_time(word));
    let mut used = usize::from(is_led);
    let (typed, minute) = typed_time(words.get(used)?)?;
    used += 1;
    let next: Vec<String> = words[used..].iter().take(4).map(|word| word.to_lowercase()).collect();
    let is_hours = next.first().is_some_and(|word| HOURS.contains(&word.as_str()));
    let next = &next[usize::from(is_hours)..];
    used += usize::from(is_hours);
    let part = PARTS.iter().find(|(names, _)| {
        next.len() >= names.len() && next.iter().zip(*names).all(|(word, name)| word == name)
    });
    let (hour, needs_a_day) = match part {
        Some((names, _)) if !is_led && ALSO_COUNTED.contains(&names[0]) => return None,
        Some((names, part)) => {
            used += names.len();
            (part.hour(typed)?, false)
        }
        None if !is_led || words[1].contains(':') => return None,
        None => match typed {
            1..=AFTERNOON_UNTIL => (typed + 12, true),
            7..=23 => (typed, true),
            _ => return None,
        },
    };
    let time = clock_time(&format!("{hour}:{minute}"))?;
    Some(HourInWords { time, used, needs_a_day, is_led })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_hour_is_read_with_its_part_of_the_day() {
        for (typed, time, used, needs_a_day) in [
            ("at 10", "10:00", 2, true),
            ("at 5", "17:00", 2, true),
            ("в 7", "07:00", 2, true),
            ("at 23 ~work", "23:00", 2, true),
            ("at 10 o'clock", "10:00", 3, true),
            ("в 5 утра", "05:00", 3, false),
            ("в 10 часов утра", "10:00", 4, false),
            ("в 7:30 вечера", "19:30", 3, false),
            ("в 2 дня", "14:00", 3, false),
            ("в 2 ночи", "02:00", 3, false),
            ("10 in the morning", "10:00", 4, false),
            ("at 12 in the afternoon", "12:00", 5, false),
            ("at 11 at night", "23:00", 4, false),
            ("10 утра", "10:00", 2, false),
            ("7 PM", "19:00", 2, false),
            ("at 12 am", "00:00", 3, false),
        ] {
            let words: Vec<&str> = typed.split(' ').collect();
            let read = read(&words).unwrap_or_else(|| panic!("{typed}"));
            assert_eq!(
                (read.time.as_str(), read.used, read.needs_a_day),
                (time, used, needs_a_day),
                "{typed}"
            );
        }
        for typed in [
            "10",
            "at",
            "at 24",
            "at 0",
            "at 6:30",
            "3 дня",
            "3 ночи",
            "15 in the morning",
            "at 100",
            "at ten",
            "10 in the park",
        ] {
            let words: Vec<&str> = typed.split(' ').collect();
            assert_eq!(read(&words), None, "{typed}");
        }
    }
}
