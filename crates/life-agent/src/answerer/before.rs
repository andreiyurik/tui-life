use crate::talk::memory::{Exchange, Memory};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, Zoned};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::errands::shelf::Errand;
use life_tools::errands::{CardState, Stage};

const A_WHILE: SignedDuration = SignedDuration::from_mins(5);

fn told(shown: &[BeforeAndAfter]) -> Vec<String> {
    shown.iter().map(BeforeAndAfter::for_an_assistant).collect()
}

fn exchange(errand: &Errand) -> Exchange {
    let of = |state: CardState| {
        let cards = errand.cards.iter().filter(move |card| card.state == state);
        cards.flat_map(|card| told(&card.shown)).collect::<Vec<_>>()
    };
    let mut answer = errand.text.clone();
    for (state, begins) in [(CardState::Refused, "They refused"), (CardState::Open, "Waits for their yes")] {
        let lines = of(state);
        if !lines.is_empty() {
            answer.push_str(&format!("\n{begins}: {}", lines.join("; ")));
        }
    }
    Exchange {
        said: errand.asked.id.clone(),
        at: errand.received,
        with: errand.with.clone(),
        you: errand.asked.words.clone(),
        answer,
        saved: [told(&errand.saved), of(CardState::Saved), errand.facts.clone()].concat(),
        is_finished: errand.stage == Stage::Done,
        at_work: None,
        is_forgotten: false,
    }
}

pub(super) fn what_was_said(all: &[Errand], now: &Errand, with: &str) -> Option<String> {
    let mut memory = Memory::default();
    let earlier = all.iter().filter(|errand| {
        errand.from == now.from
            && errand.asked.id != now.asked.id
            && errand.stage.is_over()
            && !errand.asked.words.is_empty()
            && !errand.with.is_empty()
    });
    earlier.for_each(|errand| memory.add(exchange(errand)));
    memory.told_before(&now.asked.id, with)
}

pub(super) fn whereabouts(said_at: &Zoned, planned: Option<Date>, now: Timestamp) -> String {
    let when = |at: &Zoned| at.strftime("%A %Y-%m-%d, %H:%M").to_string();
    let zone = said_at.time_zone().iana_name().unwrap_or("their time");
    let later = match now.duration_since(said_at.timestamp()).abs() > A_WHILE {
        true => {
            let now = now.to_zoned(said_at.time_zone().clone());
            format!(" It is answered later: now it is {}.", when(&now))
        }
        false => String::new(),
    };
    let page = planned.map(|day| {
        let day = day.strftime("%A %Y-%m-%d");
        format!(" They wrote it on the page of {day}: that is the day they mean when they name none.")
    });
    let page = page.unwrap_or_default();
    format!(
        "[The person says this on their phone, {} ({zone}). Today, tomorrow and now mean that moment, in your tools too.{later}{page} No page is open for them: tell what matters in a few words.]",
        when(said_at)
    )
}
