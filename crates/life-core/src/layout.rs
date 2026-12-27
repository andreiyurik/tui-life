const RUSSIAN_KEYS: &str = "йцукенгшщзхъфывапролджэячсмитьбюёЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮЁ";
const US_KEYS: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>~";

pub fn us_key(typed: char) -> Option<char> {
    RUSSIAN_KEYS.chars().zip(US_KEYS.chars()).find(|(russian, _)| *russian == typed).map(|(_, us)| us)
}

pub fn on_us_layout(typed: &str) -> String {
    let marked = match typed.chars().next() {
        Some('"') => typed.replacen('"', "@", 1),
        Some('№') => typed.replacen('№', "#", 1),
        _ => typed.to_owned(),
    };
    marked.chars().map(|character| us_key(character).unwrap_or(character)).collect()
}

pub fn on_russian_layout(typed: &str) -> String {
    let russian = |typed: char| US_KEYS.chars().position(|us| us == typed);
    typed
        .chars()
        .map(|typed| russian(typed).and_then(|key| RUSSIAN_KEYS.chars().nth(key)).unwrap_or(typed))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_russian_letter_has_a_key_in_both_cases() {
        assert_eq!(RUSSIAN_KEYS.chars().count(), US_KEYS.chars().count());
        for letter in
            ('а'..='я').chain(['ё']).flat_map(|letter| [letter].into_iter().chain(letter.to_uppercase()))
        {
            assert!(us_key(letter).is_some_and(|us| us.is_ascii()), "{letter}");
        }
    }

    #[test]
    fn a_word_typed_on_the_russian_layout_becomes_the_intended_one() {
        assert_eq!(on_us_layout("цушпре"), "weight");
        assert_eq!(on_us_layout("\"ещьщккщц"), "@tomorrow");
        assert_eq!(on_us_layout("№ащщв"), "#food");
        assert_eq!(on_us_layout("weight"), "weight");
        assert_eq!(on_russian_layout("hf,jnf"), "работа");
        assert_eq!(on_russian_layout("Работа 24"), "Работа 24");
    }
}
