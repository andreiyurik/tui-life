use super::{Typing, Ui};
use crate::keys::Act;
use crate::river::{OnMoney, Part};
use crate::screen::{RowId, Screen};
use jiff::ToSpan;
use jiff::civil::Date;

impl Ui {
    pub(super) fn act_on_money(&self, act: Act) -> bool {
        if !self.0.screen.with(Screen::is_on_money) {
            return false;
        }
        match act {
            Act::PreviousPeriod => self.step_money(-1),
            Act::NextPeriod => self.step_money(1),
            Act::PickUp => {
                self.0.screen.update(|screen| screen.money.shows_worth = !screen.money.shows_worth)
            }
            Act::OpenFolder => self.0.screen.update(Screen::turn_money_year),
            Act::Today => {
                self.jump();
                self.0.screen.update(|screen| screen.money.shows_year = false);
                self.show_money_of(self.0.screen.with(Screen::this_month));
            }
            Act::Toggle | Act::Open | Act::Edit | Act::EditAll | Act::Drop if self.shows_worth() => {
                self.perform(Act::PickUp);
            }
            Act::Close => return self.close_on_money(),
            _ => return false,
        }
        true
    }

    fn shows_worth(&self) -> bool {
        self.0.screen.with(|screen| screen.money.shows_worth)
    }

    fn close_on_money(&self) -> bool {
        let has_something = self.0.screen.with(|screen| {
            let money = &screen.money;
            let is_changed = money.shows_worth || money.category.is_some() || money.shows_year;
            screen.message.is_none() && is_changed && !self.0.chat.is_open()
        });
        if has_something {
            self.0.screen.update(|screen| {
                if screen.money.shows_worth {
                    screen.money.shows_worth = false;
                } else if screen.money.category.is_some() {
                    screen.money.category = None;
                } else {
                    screen.turn_money_year();
                }
            });
        }
        has_something
    }

    fn step_money(&self, by: i32) {
        let (month, step) = self.0.screen.with(|screen| (screen.money_month(), screen.months_of_a_step()));
        self.show_money_of(month.saturating_add((by * step).months()));
    }

    fn show_money_of(&self, month: Date) {
        let (first, last, shows_year) = self
            .0
            .screen
            .with(|screen| (screen.first_money_month(), screen.this_month(), screen.money.shows_year));
        let is_inside = |bound: Date| shows_year && month.year() == bound.year();
        let month = if is_inside(first) || is_inside(last) { month.clamp(first, last) } else { month };
        if month < first {
            self.say(&first.strftime("Nothing is written before %B %Y").to_string());
        } else if month > last {
            self.say(if shows_year { "That year is still ahead" } else { "That month is still ahead" });
        } else {
            self.0.screen.update(|screen| screen.show_money_of(month));
        }
    }

    pub(super) fn wheel_on_money(&self, x: i32, y: i32, by: isize) -> bool {
        let next = self.0.screen.with(|screen| {
            let is_over = screen.is_on_money() && screen.money.river_at.get().contains(x, y);
            is_over.then(|| screen.category_beside(by))
        });
        if let Some(Some(category)) = &next {
            self.select(Some(RowId::Budget(category.clone())));
        }
        next.is_some()
    }

    pub(super) fn do_on_money(&self, what: OnMoney) {
        match what {
            OnMoney::Month(month) => {
                self.0.screen.update(|screen| screen.money.shows_year = false);
                self.show_money_of(month);
            }
            OnMoney::NetWorth => self.perform(Act::PickUp),
            OnMoney::EveryEntry => self.0.screen.update(|screen| screen.money.category = None),
            OnMoney::Type(typed) => self.open_capture(Typing::New, typed),
            OnMoney::Part(part) => self.show_part(part),
            OnMoney::Rate(currency) => self.ask_value(&format!("rate {}", currency.to_lowercase())),
        }
    }

    fn show_part(&self, part: Part) {
        let first = self.0.screen.with(|screen| {
            let is_inside = |id: &RowId| part.holds(id);
            screen.rows().into_iter().find(is_inside)
        });
        match first {
            Some(id) => self.select(Some(id)),
            None => self.say(&format!("Nothing here yet. {}", part.how_to_add())),
        }
    }
}
