use life_core::text::{with_escaped_controls, without_controls};
use serde_json::Value;
use std::fmt::Display;

pub fn say(text: impl Display) {
    println!("{}", without_controls(&text.to_string()));
}

pub fn say_as_it_is_laid_out(text: impl Display) {
    print!("{}", without_controls(&text.to_string()));
}

pub fn say_json_line(value: &Value) {
    println!("{}", with_escaped_controls(&value.to_string()));
}

pub fn say_json(value: &Value) {
    println!("{}", with_escaped_controls(&format!("{value:#}")));
}

pub fn complain(problem: impl Display) {
    eprintln!("life: {}", without_controls(&problem.to_string()));
}
