use crate::theme::{Palette, Rgb};
use life_tools::before_and_after::{APART, BeforeAndAfter, Does, Row};
use opentui::prelude::*;

const SIGN: u32 = 3;
const BORDER_AND_SCROLLBAR: i32 = 2;
const LEAST_FOR_TWO_COLUMNS: i32 = 56;
const ROOMY_FROM: i32 = 78;
const BAR: [char; 11] = ['▌', ' ', '▌', ' ', ' ', '▌', ' ', ' ', '▌', ' ', ' '];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    Asked,
    Understood,
    Saved,
    TakenBack,
}

pub fn paper_of_a_card(palette: Palette) -> Rgb {
    palette.raised.mix(palette.text, 0.075)
}

pub fn card(app: &App, palette: Palette) -> View {
    let card = View::new(app).column().shrink(0.0).border_sides(Sides::LEFT).border_chars(Some(BAR));
    card.bg(paper_of_a_card(palette).color())
}

fn width_of_names(width: i32) -> Option<u32> {
    match width {
        ..LEAST_FOR_TWO_COLUMNS => None,
        LEAST_FOR_TWO_COLUMNS..ROOMY_FROM => Some(24),
        _ => Some(26),
    }
}

fn between_its_parts(row: Row, room: i32) -> Vec<Row> {
    let width = |text: &str| text.chars().count() as i32;
    let mut rows = vec![Row { quiet: row.quiet, told: String::new() }];
    for part in row.told.split(APART) {
        let last = rows.len() - 1;
        let Row { quiet, told } = &mut rows[last];
        let gap = if told.is_empty() { "" } else { APART };
        let is_first = told.is_empty() && quiet.is_empty();
        if is_first || width(quiet) + width(told) + width(gap) + width(part) <= room {
            told.push_str(gap);
            told.push_str(part);
        } else {
            rows.push(Row { quiet: String::new(), told: part.to_owned() });
        }
    }
    rows
}

pub fn rows_of(
    app: &App,
    palette: Palette,
    (change, stands): (&BeforeAndAfter, Stands),
    is_whole: bool,
    width: i32,
) -> View {
    let palette = palette.on_paper(paper_of_a_card(palette));
    let is_gone = stands == Stands::TakenBack;
    let (sign, sign_ink, told_ink) = match stands {
        Stands::Asked => (" ? ", palette.warn, palette.warn),
        Stands::Understood | Stands::Saved => (" ✓ ", palette.good, palette.text),
        Stands::TakenBack => (" × ", palette.muted, palette.muted),
    };
    let told_ink = if change.does == Does::Deletes && !is_gone { palette.warn } else { told_ink };
    let name_ink = if is_gone { palette.muted } else { palette.bright };
    let told = change.in_two_columns(is_whole);
    let sign_of = |text: &str| Text::new(app, text).bold().fg(sign_ink.color()).width(SIGN).shrink(0.0);
    let name = Text::new(app, told.name).fg(name_ink.color());
    let name = if is_gone { name.strikethrough() } else { name.bold() };
    let all = View::new(app).column().shrink(0.0);
    let mut line = View::new(app).row().shrink(0.0).child(&sign_of(sign));
    let names = width_of_names(width);
    match names {
        Some(names) => line.add(&name.width(names - 1).margin_edge(Edge::Right, 1).shrink(0.0)),
        None => line.add(&name.grow(1.0).basis(0)),
    };
    let mut is_taken = names.is_none();
    let room = width - SIGN as i32 - names.unwrap_or_default() as i32 - BORDER_AND_SCROLLBAR;
    let rows = told.rows.into_iter().flat_map(|row| between_its_parts(row, room));
    for row in rows.filter(|row| !row.quiet.is_empty() || !row.told.is_empty()) {
        if is_taken {
            all.add(&line);
            line = View::new(app).row().shrink(0.0).child(&sign_of(""));
            if let Some(names) = names {
                line.add(&Text::new(app, "").width(names).shrink(0.0));
            }
        }
        let spans: Vec<Span<'_>> =
            vec![row.quiet.as_str().fg(palette.muted.color()), row.told.as_str().fg(told_ink.color())];
        line.add(&Text::new(app, spans).grow(1.0).basis(0));
        is_taken = true;
    }
    all.add(&line);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_a_change_breaks_between_its_parts() {
        let row = |quiet: &str, told: &str| Row { quiet: quiet.to_owned(), told: told.to_owned() };
        let all = row("new expense   ", "4 USD   food   account Cash");
        let broken = [row("new expense   ", "4 USD   food"), row("", "account Cash")];
        assert_eq!(between_its_parts(all.clone(), 30), broken);
        assert_eq!(between_its_parts(all.clone(), 60), [all]);
        let long = row("", "one very long part of a change   next");
        assert_eq!(between_its_parts(long, 10), [row("", "one very long part of a change"), row("", "next")]);
    }
}
