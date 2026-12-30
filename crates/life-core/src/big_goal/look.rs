pub const SHAPES: [&str; 6] = ["fuji", "horn", "shoulders", "twin", "dome", "alp"];
pub const HUES: usize = 6;

pub fn number_of(reference: &str) -> usize {
    reference.bytes().fold(7, |sum: usize, byte| sum.wrapping_mul(31).wrapping_add(usize::from(byte))) % 9973
}

pub fn free_look<'a>(taken: impl IntoIterator<Item = (&'a str, usize)>) -> (&'static str, usize) {
    let taken: Vec<(&str, usize)> = taken.into_iter().collect();
    let least =
        |count: &dyn Fn(usize) -> usize, all: usize| (0..all).min_by_key(|at| count(*at)).unwrap_or(0);
    let shape = least(&|at| taken.iter().filter(|(shape, _)| *shape == SHAPES[at]).count(), SHAPES.len());
    let hue = least(&|at| taken.iter().filter(|(_, hue)| *hue == at).count(), HUES);
    (SHAPES[shape], hue)
}
