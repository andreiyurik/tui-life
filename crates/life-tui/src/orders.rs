use life_agent::agent::Agent;
use life_agent::session::Models;
use life_core::complete::{Completion, Suggestion};
use life_core::layout::on_us_layout;

const MOST_MODELS_SHOWN: usize = 8;
const MARK: char = '/';
const MARK_ON_THE_RUSSIAN_LAYOUT: char = '.';

const MORNING: &str = "Help me plan today. Look at today, my goals and what needs attention. Suggest at most three \
tasks, the most important first, and tie them to a goal that is behind if there is one. Say what can wait. Don't change \
anything until I agree. Use the language we spoke before.";
const WEEK: &str = "Let's look back at the week. Start with what the numbers say, in a few lines. Then ask me the \
three review questions one at a time. When I have answered them, save my answers as this week's review. Use the language \
we spoke before.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Ask(&'static str),
    StartAgain,
    Agent(Option<Agent>),
    Model(Option<String>),
    Settings,
    AboutYou,
}

const ORDERS: &[(&str, &str)] = &[
    ("morning", "plan today in three steps"),
    ("week", "look back at the week"),
    ("new", "start a new conversation"),
    ("agent", "choose who answers"),
    ("model", "choose the model"),
    ("about", "the note about you that it gets"),
    ("settings", "keys, services and local models"),
];

fn after_mark(text: &str) -> Option<String> {
    if let Some(rest) = text.strip_prefix(MARK) {
        return Some(on_us_layout(rest).to_lowercase());
    }
    let rest = text.strip_prefix(MARK_ON_THE_RUSSIAN_LAYOUT)?;
    let intended = on_us_layout(rest).to_lowercase();
    let word = intended.split(' ').next().unwrap_or_default();
    (intended != rest && ORDERS.iter().any(|(order, _)| order.starts_with(word))).then_some(intended)
}

pub fn suggest(text: &str, now: Agent, models: Option<&Models>) -> Completion {
    let Some(typed) = after_mark(text) else { return Completion::default() };
    let suggestion = |text: String, about: &str| Suggestion { text, about: about.to_owned() };
    let choice = |id: &str, name: &str, is_now: bool| {
        suggestion(id.to_owned(), &if is_now { format!("{name}, now") } else { name.to_owned() })
    };
    let Some((word, wanted)) = typed.split_once(' ') else {
        let fits = ORDERS.iter().filter(|(word, _)| word.starts_with(&typed));
        let suggestions = fits.map(|(word, about)| suggestion(format!("{MARK}{word}"), about)).collect();
        return Completion { start: 0, suggestions };
    };
    let start = text.find(' ').map_or(text.len(), |space| space + 1);
    let holds = |text: &str| text.to_lowercase().contains(wanted.trim());
    let current = models.map(|models| models.current.as_str()).unwrap_or_default();
    let mut suggestions: Vec<Suggestion> = match word {
        "agent" => Agent::ALL
            .into_iter()
            .filter(|agent| holds(agent.id()))
            .map(|agent| choice(agent.id(), agent.name(), agent == now))
            .collect(),
        "model" => models
            .into_iter()
            .flat_map(|models| &models.choices)
            .filter(|model| holds(&model.id) || holds(&model.name))
            .map(|model| choice(&model.id, &model.name, model.id == current))
            .collect(),
        _ => Vec::new(),
    };
    let first = match wanted.trim() {
        "" if word == "agent" => now.id(),
        "" => current,
        wanted => wanted,
    };
    suggestions.sort_by_key(|suggestion| !suggestion.text.eq_ignore_ascii_case(first));
    suggestions.truncate(MOST_MODELS_SHOWN);
    if suggestions.len() == 1 && suggestions[0].text == wanted.trim() {
        suggestions.clear();
    }
    Completion { start, suggestions }
}

pub fn read(text: &str) -> Option<Order> {
    let typed = after_mark(text)?;
    let (word, _) = typed.split_once(' ').unwrap_or((&typed, ""));
    let choice = text.split_once(' ').map(|(_, choice)| choice.trim()).filter(|choice| !choice.is_empty());
    let (order, _) = ORDERS.iter().find(|(order, _)| !word.is_empty() && order.starts_with(word))?;
    Some(match *order {
        "morning" => Order::Ask(MORNING),
        "week" => Order::Ask(WEEK),
        "new" => Order::StartAgain,
        "agent" => Order::Agent(choice.and_then(Agent::named)),
        "settings" => Order::Settings,
        "about" => Order::AboutYou,
        _ => Order::Model(choice.map(str::to_owned)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use life_agent::session::Model;

    fn models() -> Models {
        let model = |id: &str, name: &str| Model {
            id: id.to_owned(),
            name: name.to_owned(),
            note: String::new(),
            is_in_the_cloud: None,
        };
        Models {
            setting: "model".to_owned(),
            current: "default".to_owned(),
            choices: vec![model("default", "Default (Opus)"), model("haiku", "Claude Haiku")],
            place: None,
        }
    }

    fn offered(text: &str) -> Vec<String> {
        let models = models();
        suggest(text, Agent::Claude, Some(&models))
            .suggestions
            .into_iter()
            .map(|suggestion| suggestion.text)
            .collect()
    }

    #[test]
    fn a_slash_lists_the_orders_and_letters_narrow_them() {
        assert_eq!(offered("/").len(), ORDERS.len());
        assert_eq!(offered("/m"), ["/morning", "/model"]);
        assert_eq!(offered("/model ha"), ["haiku"]);
        assert_eq!(offered("/model opus"), ["default"]);
        assert_eq!(offered("/agent "), ["claude", "opencode", "claude-api", "api", "local"]);
        assert_eq!(offered("hello / there"), Vec::<String>::new());
    }

    #[test]
    fn orders_are_read_from_their_first_letters_on_both_layouts() {
        assert_eq!(read("/new"), Some(Order::StartAgain));
        assert_eq!(read("/ne"), Some(Order::StartAgain));
        assert_eq!(read(".туц"), Some(Order::StartAgain));
        assert_eq!(offered(".ьщв"), ["/model"]);
        assert_eq!(read("/agent opencode"), Some(Order::Agent(Some(Agent::OpenCode))));
        assert_eq!(
            read("/model opencode-go/GLM-5"),
            Some(Order::Model(Some("opencode-go/GLM-5".to_owned())))
        );
        assert_eq!(read("/model"), Some(Order::Model(None)));
        assert_eq!(read("/a"), Some(Order::Agent(None)));
        assert_eq!(read("/about"), Some(Order::AboutYou));
        assert_eq!(read(".фищге"), Some(Order::AboutYou));
        assert_eq!(read(".ыуе"), Some(Order::Settings));
    }

    #[test]
    fn ordinary_messages_are_not_orders() {
        for text in ["", "/", "/nothing", "new task", "...", ".5 kg less", ".net course"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
