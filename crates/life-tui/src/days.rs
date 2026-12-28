use jiff::civil::Date;
use life_core::lifetime::{BORN, CHORES, MOST_YEARS, Plan, SLEEP, WORK, YEARS, birth_date};
use life_core::schema::{MOST_MINUTES, minutes_from_text};
use life_core::text::{length_text, short_length};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DaysPart {
    Born,
    Years,
    Sleep,
    Work,
    Chores,
}

impl DaysPart {
    pub const ALL: [Self; 5] = [Self::Born, Self::Years, Self::Sleep, Self::Work, Self::Chores];

    pub fn title(self) -> &'static str {
        match self {
            Self::Born => "Birth date",
            Self::Years => "Years to plan for",
            Self::Sleep => "Sleep a day",
            Self::Work => "Work a day, weekends too",
            Self::Chores => "Meals, chores and the way a day",
        }
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Born => BORN,
            Self::Years => YEARS,
            Self::Sleep => SLEEP,
            Self::Work => WORK,
            Self::Chores => CHORES,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Born => "Type it with the year, like 1990-05-31 or 31.05.1990",
            Self::Years => "Enter picks, or type a number",
            _ => "Enter picks, or type a length like 7h30m",
        }
    }

    pub fn told(self, plan: &Plan) -> String {
        match self {
            Self::Born => plan.born.map_or_else(|| "not set".to_owned(), told_date),
            Self::Years => plan.years.to_string(),
            Self::Sleep => length_text(plan.sleep),
            Self::Work => length_text(plan.work),
            Self::Chores => length_text(plan.chores),
        }
    }

    pub fn usual_values(self) -> Vec<(String, String)> {
        let hours: &[u32] = match self {
            Self::Born => return Vec::new(),
            Self::Years => {
                return [70, 75, 80, 85, 90, 100].map(|years| (years.to_string(), years.to_string())).into();
            }
            Self::Sleep => &[6, 7, 8, 9],
            Self::Work => &[4, 5, 6, 8, 10],
            Self::Chores => &[2, 3, 4, 5],
        };
        hours.iter().map(|hours| (length_text(hours * 60), short_length(hours * 60))).collect()
    }

    pub fn read(self, typed: &str, today: Date) -> Option<(String, String)> {
        match self {
            Self::Born => birth_date(typed, today).map(|born| (told_date(born), born.to_string())),
            Self::Years => {
                let years =
                    typed.trim().parse::<i16>().ok().filter(|years| (1..=MOST_YEARS).contains(years))?;
                Some((years.to_string(), years.to_string()))
            }
            _ => {
                let length = minutes_from_text(typed).filter(|length| *length <= MOST_MINUTES)?;
                Some((length_text(length), short_length(length)))
            }
        }
    }
}

fn told_date(date: Date) -> String {
    date.strftime("%-d %B %Y").to_string()
}
