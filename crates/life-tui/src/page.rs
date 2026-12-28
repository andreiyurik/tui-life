#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    #[default]
    Cockpit,
    Tasks,
    Calendar,
    Journal,
    Goals,
    Health,
    Money,
    Library,
    Review,
    Projects,
}

impl Page {
    pub const ALL: [Self; 10] = [
        Self::Cockpit,
        Self::Tasks,
        Self::Calendar,
        Self::Journal,
        Self::Goals,
        Self::Health,
        Self::Money,
        Self::Library,
        Self::Review,
        Self::Projects,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Cockpit => "Cockpit",
            Self::Tasks => "Tasks",
            Self::Calendar => "Calendar",
            Self::Journal => "Journal",
            Self::Goals => "Goals",
            Self::Health => "Health",
            Self::Money => "Money",
            Self::Library => "Library",
            Self::Review => "Review",
            Self::Projects => "Projects",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.name().eq_ignore_ascii_case(name))
    }

    pub fn key(self) -> &'static str {
        ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"][self as usize]
    }

    pub fn beside(self, by: isize) -> Self {
        let count = Self::ALL.len() as isize;
        Self::ALL[(self as isize + by).rem_euclid(count) as usize]
    }

    pub fn first_words(self) -> &'static str {
        match self {
            Self::Goals => "goal ",
            Self::Health => "weight ",
            Self::Library => "book ",
            Self::Projects => "project ",
            Self::Cockpit | Self::Tasks | Self::Calendar | Self::Journal | Self::Money | Self::Review => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_numbered_in_order_and_go_around() {
        assert_eq!(Page::ALL.map(Page::key).concat(), "1234567890");
        assert_eq!(Page::Cockpit.beside(-1), Page::Projects);
        assert_eq!(Page::Projects.beside(1), Page::Cockpit);
        assert_eq!(Page::named("money"), Some(Page::Money));
    }
}
