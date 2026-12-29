use super::Ui;
use crate::choices::{Choice, Maker, Pick};
use crate::days::DaysPart;
use life_core::lifetime::Plan;
use life_core::{Change, fields};

impl Ui {
    fn plan_of_days(&self) -> Plan {
        Plan::of(&self.0.store.borrow())
    }

    pub(super) fn choose_days(&self, stand_on: Option<DaysPart>) {
        let plan = self.plan_of_days();
        let choice = |part: DaysPart| Choice::new(part.title(), Pick::Days(part)).aside(part.told(&plan));
        self.choose("Days of your life", Vec::new(), DaysPart::ALL.map(choice).into(), None);
        let left = plan.lifetime(self.today()).map(|life| life.free_days_left());
        self.hint_in_chooser(&match left {
            Some(days) => format!("{} free a day, {days} free days left. Esc closes", plan.told_free()),
            None => "Enter changes it, Esc closes".to_owned(),
        });
        self.stand_in_chooser(&Pick::Days(stand_on.unwrap_or(DaysPart::Born)));
    }

    pub(super) fn choose_days_value(&self, part: DaysPart) {
        let now = part.told(&self.plan_of_days());
        let choice = move |(told, saved): (String, String)| Choice::new(told, Pick::DaysValue(part, saved));
        let usual = part.usual_values().into_iter().map(|value| {
            let is_now = value.0 == now;
            choice(value).current(is_now)
        });
        let today = self.today();
        let maker: Maker = Box::new(move |typed| part.read(typed, today).map(choice).into_iter().collect());
        if part == DaysPart::Born {
            self.choose(part.title(), Vec::new(), Vec::new(), None);
            self.0.chooser.search_with(maker, "Day, month and year");
            self.0.chooser.asks_for("31.05.1990");
        } else {
            self.choose(part.title(), Vec::new(), usual.collect(), Some(maker));
        }
        self.hint_in_chooser(part.hint());
    }

    pub(super) fn change_days(&self, part: DaysPart, value: String) {
        let name = part.setting();
        let saved = self.commit(vec![Change::set("setting", name, fields! { "name": name, "value": value })]);
        if saved.is_some() && part == DaysPart::Born && self.is_on_review() {
            let born = part.told(&self.plan_of_days());
            self.say(&format!("Saved: your birth date is {born}. Press u to undo"));
        } else if saved.is_some() {
            self.choose_days(Some(part));
        }
    }
}
