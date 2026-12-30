use life_core::big_goal::SIGNS;
use std::cell::Cell;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignFor {
    NewGoal,
    Goal(String),
    Form(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug)]
pub struct SignPicker {
    pub target: SignFor,
    pub title: String,
    pub hue: usize,
    pub proposed: String,
    pub at: usize,
    pub columns: Cell<usize>,
}

fn place_of(sign: &str) -> usize {
    SIGNS.iter().position(|known| *known == sign).unwrap_or_default()
}

impl SignPicker {
    pub fn new(target: SignFor, title: &str, hue: usize, (now, proposed): (&str, &str)) -> Self {
        let (title, proposed) = (title.to_owned(), proposed.to_owned());
        Self { target, title, hue, proposed, at: place_of(now), columns: Cell::new(1) }
    }

    pub fn sign(&self) -> &'static str {
        SIGNS[self.at]
    }

    pub fn sign_of(&self, goal: &str) -> Option<&'static str> {
        let is_about_it = matches!(&self.target, SignFor::Goal(own) | SignFor::Form(own) if own == goal);
        is_about_it.then(|| self.sign())
    }

    pub fn is_proposed(&self) -> bool {
        self.sign() == self.proposed
    }

    pub fn step(&mut self, step: Step) {
        let columns = self.columns.get().max(1);
        let next = match step {
            Step::Left => self.at.checked_sub(1),
            Step::Right => Some(self.at + 1),
            Step::Up => self.at.checked_sub(columns),
            Step::Down => Some(self.at + columns),
        };
        self.at = next.filter(|at| *at < SIGNS.len()).unwrap_or(self.at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn req_sign_003_steps_stay_among_the_signs() {
        let mut picker = SignPicker::new(SignFor::NewGoal, "Open a bakery", 0, ("flag", "shop"));
        picker.columns.set(10);
        picker.step(Step::Up);
        picker.step(Step::Left);
        assert_eq!((picker.sign(), picker.is_proposed()), ("flag", false));
        (0..9).for_each(|_| picker.step(Step::Down));
        assert_eq!(picker.at, 20);
        (0..40).for_each(|_| picker.step(Step::Right));
        assert_eq!(picker.sign(), SIGNS[SIGNS.len() - 1]);
    }
}
