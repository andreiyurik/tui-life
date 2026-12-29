use crate::need::counted;
use crate::text::{one_line, with_plain_ends};

const LETTERS_OF_A_NOTE: usize = 70;
const STEPS_OF_A_CUT: usize = 6;
const LEAST_LETTERS: usize = 200;
const LEAST_LINES: usize = 3;
const LEAST_ROWS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Size {
    pub letters: usize,
    pub lines: usize,
}

impl Size {
    pub fn of(text: &str) -> Self {
        Self { letters: text.chars().count(), lines: text.lines().count() }
    }

    pub fn beyond(self, most: Self) -> Self {
        Self {
            letters: self.letters.saturating_sub(most.letters),
            lines: self.lines.saturating_sub(most.lines),
        }
    }

    fn at_most(self, most: Self) -> Self {
        Self { letters: self.letters.min(most.letters), lines: self.lines.min(most.lines) }
    }

    pub fn is_nothing(self) -> bool {
        self == Self::default()
    }

    pub fn share_of(self, room: Self) -> usize {
        let share = |part: usize, whole: usize| part.saturating_mul(1_000).checked_div(whole).unwrap_or(0);
        share(self.letters, room.letters).max(share(self.lines, room.lines))
    }
}

#[derive(Clone, Debug)]
pub(super) enum Tail {
    Text { text: String, kept: usize, in_lines: bool },
    Rows { rows: Vec<String>, kept: usize, what: &'static str },
}

fn end_of(text: &str, letters: usize) -> usize {
    text.char_indices().nth(letters).map_or(text.len(), |(end, _)| end)
}

fn letters_of_a_row(row: &str) -> usize {
    row.chars().count() + 3
}

fn kept_within(text: &str, most: Size, in_lines: bool) -> usize {
    let (mut letters, mut lines, mut last_line) = (0, 1, 0);
    for (at, letter) in text.char_indices() {
        letters += 1;
        if in_lines && letter == '\n' {
            if lines >= most.lines {
                return at;
            }
            (letters, lines, last_line) = (letters + 2, lines + 1, at);
        }
        if letters > most.letters {
            return if last_line > 0 && at - last_line < LEAST_LETTERS { last_line } else { at };
        }
    }
    text.len()
}

impl Tail {
    pub fn text(text: &str, letters: usize) -> Self {
        let kept = end_of(text, letters);
        Self::Text { text: text.to_owned(), kept, in_lines: false }
    }

    pub fn lines_of(text: &str) -> Self {
        let text = with_plain_ends(text);
        Self::Text { kept: text.len(), text, in_lines: true }
    }

    pub fn rows(rows: Vec<String>, what: &'static str) -> Self {
        Self::Rows { kept: rows.len(), rows, what }
    }

    fn is_cut(&self) -> bool {
        match self {
            Self::Text { text, kept, .. } => *kept < text.len(),
            Self::Rows { rows, kept, .. } => *kept < rows.len(),
        }
    }

    fn told(&self) -> String {
        match self {
            Self::Text { text, kept, in_lines: false } => {
                let shown = one_line(&text[..*kept]);
                match text[*kept..].chars().count() {
                    0 => shown,
                    left => format!("{shown}… (left out here: {})", counted(left as i64, "letter")),
                }
            }
            Self::Text { text, kept, in_lines: true } => {
                let (shown, left) = text.split_at(*kept);
                let told: String = shown.lines().map(|line| format!("\n  {}", one_line(line))).collect();
                if left.is_empty() {
                    return told;
                }
                let left = left.strip_prefix('\n').unwrap_or(left);
                let lines = counted(left.lines().count() as i64, "line");
                format!(
                    "{told}\n  … left out here: {lines}, {}",
                    counted(left.chars().count() as i64, "letter")
                )
            }
            Self::Rows { rows, kept, what } => {
                let told: String = rows[..*kept].iter().map(|row| format!("\n  {row}")).collect();
                match rows.len() - kept {
                    0 => told,
                    left => format!("{told}\n  … left out here: {}", counted(left as i64, what)),
                }
            }
        }
    }

    fn size_of_the_shown(&self) -> Size {
        match self {
            Self::Text { text, kept, in_lines } => {
                let shown = &text[..*kept];
                let breaks = if *in_lines { shown.matches('\n').count() } else { 0 };
                Size { letters: shown.chars().count() + 2 * breaks, lines: breaks + 1 }
            }
            Self::Rows { rows, kept, .. } => {
                let letters: usize = rows[..*kept].iter().map(|row| letters_of_a_row(row)).sum();
                Size { letters, lines: *kept }
            }
        }
    }

    fn cut_by(&mut self, over: Size) -> bool {
        let shown = self.size_of_the_shown();
        let note =
            if self.is_cut() { Size::default() } else { Size { letters: LETTERS_OF_A_NOTE, lines: 1 } };
        let less = |now: usize, over: usize, note: usize, least: usize| match over {
            0 => usize::MAX,
            over => now.saturating_sub(over + note).max(least),
        };
        let most = Size {
            letters: less(shown.letters, over.letters, note.letters, LEAST_LETTERS),
            lines: less(shown.lines, over.lines, note.lines, LEAST_LINES),
        };
        match self {
            Self::Text { text, kept, in_lines } => {
                let least = kept_within(&text[..*kept], most, *in_lines);
                std::mem::replace(kept, least) > least
            }
            Self::Rows { rows, kept, .. } => {
                let (before, mut size) = (*kept, shown);
                while *kept > LEAST_ROWS && !size.beyond(most).is_nothing() {
                    *kept -= 1;
                    size.letters -= letters_of_a_row(&rows[*kept]);
                    size.lines -= 1;
                }
                *kept < before
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Piece {
    pub head: String,
    pub tails: Vec<(String, Tail)>,
}

impl From<String> for Piece {
    fn from(head: String) -> Self {
        Self { head, tails: Vec::new() }
    }
}

impl Piece {
    pub fn told(&self) -> String {
        let tails = self.tails.iter().map(|(label, tail)| format!("{label}{}", tail.told()));
        self.head.clone() + &tails.collect::<String>()
    }

    pub fn is_cut(&self) -> bool {
        self.tails.iter().any(|(_, tail)| tail.is_cut())
    }

    pub fn cut_by(&mut self, over: Size, least: Size) -> bool {
        let now = Size::of(&self.told());
        let some =
            Size { letters: now.letters.div_ceil(STEPS_OF_A_CUT), lines: now.lines.div_ceil(STEPS_OF_A_CUT) };
        let over = over.at_most(now.beyond(least)).at_most(some);
        if over.is_nothing() {
            return false;
        }
        let mut order: Vec<&mut Tail> = self.tails.iter_mut().map(|(_, tail)| tail).collect();
        order.sort_by_key(|tail| std::cmp::Reverse(Size::of(&tail.told()).share_of(over)));
        order.into_iter().any(|tail| tail.cut_by(over))
    }
}
