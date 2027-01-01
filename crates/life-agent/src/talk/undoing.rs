#[derive(Debug, Default)]
pub struct Undoing {
    done: Vec<String>,
    undone: Vec<String>,
}

impl Undoing {
    pub fn saved(&mut self, said: &str) {
        self.done.retain(|known| known != said);
        self.done.push(said.to_owned());
        self.undone.clear();
    }

    pub fn to_take_back(&self) -> Option<&str> {
        self.done.last().map(String::as_str)
    }

    pub fn to_do_again(&self) -> Option<&str> {
        self.undone.last().map(String::as_str)
    }

    pub fn step(&mut self, is_done_again: bool) {
        let (from, to) = match is_done_again {
            true => (&mut self.undone, &mut self.done),
            false => (&mut self.done, &mut self.undone),
        };
        to.extend(from.pop());
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_goes_back_one_request_at_a_time_and_follows_a_simple_model() {
        let mut seed: u64 = 11;
        let mut random = |most: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        let mut undoing = Undoing::default();
        let (mut model, mut at) = (Vec::<String>::new(), 0);
        for step in 0..20_000 {
            match random(5) {
                0 => {
                    let said = match model[..at].last().filter(|_| random(2) == 0) {
                        Some(last) => last.clone(),
                        None => step.to_string(),
                    };
                    undoing.saved(&said);
                    model.truncate(at);
                    if model.last() != Some(&said) {
                        model.push(said);
                    }
                    at = model.len();
                }
                1 | 2 => {
                    undoing.step(false);
                    at = at.saturating_sub(1);
                }
                3 => {
                    undoing.step(true);
                    at = (at + 1).min(model.len());
                }
                _ if random(200) == 0 => {
                    undoing.forget();
                    model.clear();
                    at = 0;
                }
                _ => {}
            }
            let before = at.checked_sub(1).map(|at| model[at].as_str());
            assert_eq!(undoing.to_take_back(), before, "step {step}");
            assert_eq!(undoing.to_do_again(), model.get(at).map(String::as_str), "step {step}");
        }
    }
}
