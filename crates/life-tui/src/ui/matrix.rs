use super::Ui;
use crate::choices::{Choice, Maker, Pick, RulePart, RuleValue};
use crate::pages::tasks::{lists_told, title_of_list};
use crate::screen::{RowId, Screen, counted};
use jiff::civil::Date;
use life_core::arrange::{GroupKey, Sorting};
use life_core::event::Value;
use life_core::matrix::{INBOX_NAME, Level, Near, Quarter, Rule, back_to_usual, changed};
use life_core::money::capitalized;
use life_core::tasks::INBOX;
use life_core::{Fields, fields};

const DAYS_OFFERED: [u16; 5] = [0, 1, 2, 3, 7];

pub(super) fn fields_told(screen: &Screen, fields: &Fields) -> Vec<String> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let mut told = Vec::new();
    for (name, value) in fields {
        told.extend(match name.as_str() {
            "priority" => {
                Some(text(value).map_or("no priority".to_owned(), |level| format!("{level} priority")))
            }
            "top" if value.as_bool() == Some(true) => Some("a top task".to_owned()),
            "top" => Some("not a top task".to_owned()),
            "day" => {
                let day = text(value).and_then(|day| day.parse::<Date>().ok());
                Some(day.map_or("without a date".to_owned(), |day| day.strftime("on %a %-d %b").to_string()))
            }
            "list" => Some(format!("in {}", title_of_list(screen, text(value).as_deref()))),
            "tags" => {
                let tags = value.as_array().and_then(|tags| tags.last()).and_then(Value::as_str);
                tags.map(|tag| format!("#{tag}"))
            }
            _ => None,
        });
    }
    told
}

pub(super) fn turned<T: Clone + PartialEq>(all: &[T], one: &T) -> Vec<T> {
    let mut all = all.to_vec();
    let count = all.len();
    all.retain(|own| own != one);
    if all.len() == count {
        all.push(one.clone());
    }
    all
}

impl Ui {
    fn rule(&self, quarter: Quarter) -> Rule {
        self.0.screen.with(|screen| screen.data.tasks.matrix.rule(quarter).clone())
    }

    pub(super) fn choose_rule(&self) {
        let chosen = self.0.screen.with(|screen| screen.tasks.chosen_group().cloned());
        match chosen {
            Some(GroupKey::Quarter(Some(quarter))) => self.choose_part_of_a_rule(quarter, RulePart::Whole),
            _ => {
                let choices = Quarter::ALL.map(|quarter| {
                    let Rule { title, date, .. } = self.rule(quarter);
                    Choice::new(title, Pick::Rule(quarter, RulePart::Whole)).aside(date.told())
                });
                self.choose("Rules of the matrix", Vec::new(), choices.into(), None);
            }
        }
    }

    pub(super) fn choose_part_of_a_rule(&self, quarter: Quarter, part: RulePart) {
        match part {
            RulePart::Whole => self.choose_whole_rule(quarter),
            RulePart::Priorities => self.choose_levels(quarter, None),
            RulePart::Date => self.choose_nearness(quarter),
            RulePart::Lists => self.choose_lists_of_a_rule(quarter, None),
            RulePart::Tags => self.choose_tags_of_a_rule(quarter, None),
        }
    }

    fn choose_whole_rule(&self, quarter: Quarter) {
        let rule = self.rule(quarter);
        let (lists, sort) = self.0.screen.with(|screen| {
            (lists_told(screen, &rule).join(", "), screen.tasks.arrangement(&screen.data.tasks).sort)
        });
        let or_any = |told: String, any: &str| if told.is_empty() { any.to_owned() } else { told };
        let tags = rule.tags.iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(", ");
        let part = |label: &str, part: RulePart, aside: String| {
            Choice::new(label, Pick::Rule(quarter, part)).aside(aside)
        };
        let mut choices = vec![
            part("Priority", RulePart::Priorities, rule.levels_told()),
            part("Date", RulePart::Date, rule.date.told()),
            part("Lists", RulePart::Lists, or_any(lists, "every list")),
            part("Tags", RulePart::Tags, or_any(tags, "with or without")),
            Choice::new("Name", Pick::RuleValue(quarter, RuleValue::Name)).aside(rule.title.as_str()),
        ];
        if !rule.is_usual() {
            choices.push(Choice::new("Back to the usual rule", Pick::RuleValue(quarter, RuleValue::Usual)));
        }
        choices.extend(Sorting::ALL.map(|one| {
            let title = match one {
                Sorting::Hand => "Order by hand".to_owned(),
                one => format!("Sort by {}", one.title().to_lowercase()),
            };
            Choice::new(title, Pick::Sort(one)).current(one == sort)
        }));
        self.choose(&format!("Rule of {}", rule.title), Vec::new(), choices, None);
        self.stand_in_chooser(&Pick::Rule(quarter, RulePart::Priorities));
    }

    fn choose_levels(&self, quarter: Quarter, stand_on: Option<&Pick>) {
        let rule = self.rule(quarter);
        let choices = Level::ALL.map(|level| {
            Choice::new(level.title(), Pick::RuleValue(quarter, RuleValue::Level(level)))
                .current(rule.takes(level))
        });
        self.choose_what_to_turn(&format!("Priority in {}", rule.title), choices.into(), stand_on);
    }

    fn choose_nearness(&self, quarter: Quarter) {
        let rule = self.rule(quarter);
        let choice = move |near: Near| {
            Choice::new(capitalized(&near.told()), Pick::RuleValue(quarter, RuleValue::Date(near)))
        };
        let within = DAYS_OFFERED.map(Near::Within);
        let later = DAYS_OFFERED.map(Near::LaterThan);
        let all = within.into_iter().chain(later).chain([Near::Any]);
        let choices = all.map(|near| choice(near).current(near == rule.date)).collect();
        let maker: Maker = Box::new(move |typed| {
            let days = |days: &str| [format!("within {days} days"), format!("later than {days} days")];
            let number = typed.parse::<u16>().ok().map(|_| days(typed));
            let told = number.into_iter().flatten().chain([typed.to_owned()]);
            told.filter_map(|told| Near::parse(&told)).map(choice).collect()
        });
        self.choose(&format!("Date in {}", rule.title), Vec::new(), choices, Some(maker));
        self.hint_in_chooser("Enter picks, or type a number of days");
    }

    fn choose_lists_of_a_rule(&self, quarter: Quarter, stand_on: Option<&Pick>) {
        let rule = self.rule(quarter);
        let choices =
            self.0.screen.with(|screen| {
                let choice = |list: &str, title: &str| {
                    let pick = Pick::RuleValue(quarter, RuleValue::List(list.to_owned()));
                    Choice::new(title, pick).current(rule.lists.iter().any(|own| own == list))
                };
                let mut choices = vec![choice(INBOX_NAME, INBOX).marked("▽", screen.palette.muted)];
                let lists = screen.data.tasks.lists.iter().filter(|list| list.is_active());
                choices.extend(lists.map(|list| {
                    choice(&list.reference, &list.title).marked("●", screen.palette.of_list(list))
                }));
                choices
            });
        self.choose_what_to_turn(&format!("Lists in {}", rule.title), choices, stand_on);
        self.hint_in_chooser("Enter turns it on or off. None means every list");
    }

    fn choose_tags_of_a_rule(&self, quarter: Quarter, stand_on: Option<&Pick>) {
        let rule = self.rule(quarter);
        let mut tags: Vec<String> =
            self.0.screen.with(|screen| screen.data.tasks.tags.keys().cloned().collect());
        tags.extend(rule.tags.iter().filter(|tag| !tags.contains(tag)).cloned().collect::<Vec<_>>());
        if tags.is_empty() {
            self.say("There are no tags yet. Press # on a task to add one");
            return;
        }
        let choice = |tag: &String| {
            let pick = Pick::RuleValue(quarter, RuleValue::Tag(tag.clone()));
            Choice::new(format!("#{tag}"), pick).current(rule.tags.contains(tag))
        };
        let choices = tags.iter().map(choice).collect();
        self.choose_what_to_turn(&format!("Tags in {}", rule.title), choices, stand_on);
        self.hint_in_chooser("Enter turns it on or off. None means any task");
    }

    pub(super) fn change_rule(&self, quarter: Quarter, value: RuleValue) {
        let rule = self.rule(quarter);
        let change = match &value {
            RuleValue::Name => {
                self.rename(RowId::Group(GroupKey::Quarter(Some(quarter))));
                return;
            }
            RuleValue::Level(level) => {
                let has: Vec<Level> = Level::ALL.into_iter().filter(|level| rule.takes(*level)).collect();
                let mut levels = turned(&has, level);
                levels.sort_unstable();
                if levels.is_empty() {
                    self.say("A field takes at least one of them");
                    self.choose_levels(quarter, Some(&Pick::RuleValue(quarter, value)));
                    return;
                }
                changed(quarter, fields! { "priorities": levels })
            }
            RuleValue::Date(near) => changed(quarter, fields! { "date": near }),
            RuleValue::List(list) => changed(quarter, fields! { "lists": turned(&rule.lists, list) }),
            RuleValue::Tag(tag) => changed(quarter, fields! { "tags": turned(&rule.tags, tag) }),
            RuleValue::Usual => back_to_usual(quarter),
        };
        if self.commit(vec![change]).is_none() {
            return;
        }
        self.say(&self.rule_told(quarter));
        let pick = Pick::RuleValue(quarter, value.clone());
        match value {
            RuleValue::Level(_) => self.choose_levels(quarter, Some(&pick)),
            RuleValue::List(_) => self.choose_lists_of_a_rule(quarter, Some(&pick)),
            RuleValue::Tag(_) => self.choose_tags_of_a_rule(quarter, Some(&pick)),
            _ => {}
        }
    }

    fn rule_told(&self, quarter: Quarter) -> String {
        self.0.screen.with(|screen| {
            let rule = screen.data.tasks.matrix.rule(quarter);
            let told = format!("{}: {}, {}", rule.title, rule.levels_told(), rule.date.told());
            match &screen.tasks.hidden {
                Some((GroupKey::Quarter(None), count)) => {
                    format!("{told}. {} in no field, z shows them", counted(*count, "task"))
                }
                _ => format!("{told}. Press u to undo"),
            }
        })
    }
}
