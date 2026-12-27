#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    #[default]
    Cockpit,
    Tasks,
    Journal,
    Goals,
    Health,
    Money,
    Library,
    Review,
}

impl Page {
    pub const ALL: [Self; 8] = [
        Self::Cockpit,
        Self::Tasks,
        Self::Journal,
        Self::Goals,
        Self::Health,
        Self::Money,
        Self::Library,
        Self::Review,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Cockpit => "Cockpit",
            Self::Tasks => "Tasks",
            Self::Journal => "Journal",
            Self::Goals => "Goals",
            Self::Health => "Health",
            Self::Money => "Money",
            Self::Library => "Library",
            Self::Review => "Review",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.name().eq_ignore_ascii_case(name))
    }

    pub fn number(self) -> usize {
        self as usize + 1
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
            Self::Cockpit | Self::Tasks | Self::Journal | Self::Money | Self::Review => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_numbered_in_order_and_go_around() {
        assert_eq!(Page::ALL.map(Page::number), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(Page::Cockpit.beside(-1), Page::Review);
        assert_eq!(Page::Review.beside(1), Page::Cockpit);
        assert_eq!(Page::named("money"), Some(Page::Money));
    }
}
