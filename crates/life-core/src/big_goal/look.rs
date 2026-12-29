pub const SIGNS: [&str; 10] =
    ["flag", "house", "motorcycle", "play", "speech", "race", "sail", "tree", "note", "book"];
pub const SHAPES: [&str; 6] = ["fuji", "horn", "shoulders", "twin", "dome", "alp"];
pub const HUES: usize = 6;

const LETTERS_OF_A_BEGINNING: usize = 4;
const WORDS: [(&str, &[&str]); 9] = [
    ("house", &["house", "home", "flat", "apartment", "mortgage", "дом", "дома", "квартир", "ипотек"]),
    ("motorcycle", &["motorcycle", "motorbike", "bike", "ride", "мотоцикл", "мотопутешеств", "проехать"]),
    (
        "play",
        &["youtube", "video", "channel", "subscriber", "ютуб", "ютюб", "канал", "подписчик", "видео", "блог"],
    ),
    (
        "speech",
        &[
            "speak",
            "language",
            "spanish",
            "english",
            "german",
            "french",
            "japanese",
            "italian",
            "язык",
            "говорить",
            "испанск",
            "английск",
            "немецк",
            "французск",
            "японск",
        ],
    ),
    ("race", &["run", "marathon", "race", "triathlon", "марафон", "забег", "пробежать", "бегать"]),
    ("sail", &["sail", "yacht", "boat", "sea", "яхт", "море", "парус"]),
    ("tree", &["tree", "garden", "orchard", "forest", "сад", "дерев", "лес"]),
    ("note", &["song", "album", "piano", "guitar", "sing", "music", "песн", "гитар", "пианино", "музык"]),
    ("book", &["book", "novel", "write", "read", "книг", "роман", "написать", "прочитать"]),
];

pub fn sign_for(title: &str) -> &'static str {
    let title = title.to_lowercase();
    let words = title.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty());
    let is_known = |word: &str, known: &str| {
        word == known || (known.chars().count() >= LETTERS_OF_A_BEGINNING && word.starts_with(known))
    };
    let sign_of = |word: &str| {
        let holds = |(_, known): &&(&str, &[&str])| known.iter().any(|known| is_known(word, known));
        WORDS.iter().find(holds).map(|(sign, _)| *sign)
    };
    words.filter_map(sign_of).next().unwrap_or(SIGNS[0])
}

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
