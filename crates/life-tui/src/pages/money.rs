use super::stacked;
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::flow::{Block, Course, EIGHTHS, Edge, Span, THINNEST, Weight, stack, two_tones, whole_that_fits};
use crate::keys::Act;
use crate::list::{self, Item};
use crate::panel::{big_number, compact, panel, wrapped};
use crate::river::{OnMoney, Part};
use crate::screen::{Hit, RowId, Screen};
use crate::theme::{Palette, Rgb};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::money::{
    AccountNow, Bill, CategoryNow, River, Transaction, TransactionType, amount_text, capitalized, plain,
};
use life_core::need::every_text;
use life_core::series::days_between;
use life_core::text::signed_amount;
use rust_decimal::Decimal;

const LOWER_BLOCKS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
const WIDE_FROM: i32 = 114;
const HIGH_FROM: i32 = 34;
const SMALL_FROM: (i32, i32) = (60, 17);
const HEADER: i32 = 2;
const ROWS_ABOVE_THE_BAR: i32 = 2;
const ROWS_OF_A_BIG_NUMBER: i32 = 3;

struct Shape {
    is_wide: bool,
    river: Area,
}

impl Shape {
    fn of(area: Area) -> Option<Self> {
        let is_wide = area.width >= WIDE_FROM && area.height >= HIGH_FROM;
        if !is_wide && (area.width < SMALL_FROM.0 || area.height < SMALL_FROM.1) {
            return None;
        }
        let rows = match area.height {
            height if is_wide => (height / 2).clamp(18, 24),
            ..19 => 9,
            height => (height / 2).clamp(11, 16),
        };
        Some(Self { is_wide, river: Area::new(area.x, area.y + HEADER, area.width, rows) })
    }

    fn limits(&self) -> Limits {
        if self.is_wide {
            Limits { ends: 10, sources: 4, source_name: 16, name: 20, amount: 11, block: 2, bar: 3 }
        } else {
            Limits { ends: 8, sources: 3, source_name: 12, name: 12, amount: 9, block: 1, bar: 2 }
        }
    }
}

struct Limits {
    ends: usize,
    sources: usize,
    source_name: i32,
    name: i32,
    amount: i32,
    block: i32,
    bar: i32,
}

struct Columns {
    sources: Area,
    left: i32,
    bar: i32,
    ends: i32,
    names: Area,
    name: i32,
    amount: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Source,
    FromSavings,
    Category,
    Joined,
    Unused,
    Stays,
}

struct End {
    kind: Kind,
    name: String,
    amount: Decimal,
    color: Rgb,
    budget: Option<Decimal>,
    over: usize,
    is_in_sight: bool,
    hit: Option<Hit>,
}

impl End {
    fn weight(&self, total: Decimal, has_big_number: bool) -> Weight {
        let least_rows = match self.kind {
            Kind::Source | Kind::FromSavings => 2,
            Kind::Stays if has_big_number => ROWS_OF_A_BIG_NUMBER,
            _ => 1,
        };
        Weight {
            share: (plain(self.amount) / plain(total)) as f32,
            least_rows,
            stands_apart: self.kind == Kind::Stays,
        }
    }
}

struct Plan {
    sources: Vec<(End, Block)>,
    ends: Vec<(End, Block)>,
    total: Decimal,
    whole: f32,
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let before = canvas.legible_on(Some(canvas.palette.base));
    let is_empty = screen.data.money.transactions.is_empty() && screen.rows().is_empty();
    let shape = Shape::of(area);
    let river = shape.as_ref().filter(|_| !is_empty).map(|shape| shape.river);
    screen.money.river_at.set(river.unwrap_or_default());
    match shape {
        _ if is_empty => paint_start(canvas, area, screen),
        None => {
            canvas.legible_on(before);
            paint_one_list(canvas, area, screen);
        }
        Some(shape) => {
            paint_header(canvas, area, screen, shape.is_wide);
            paint_river(canvas, &shape, screen);
            let [_, below] = stacked(area, [HEADER + shape.river.height + 1, area.height]);
            match () {
                () if screen.money.shows_worth => paint_worth(canvas, below, screen),
                () if shape.is_wide => paint_three_lists(canvas, below, screen),
                () => paint_one_part(canvas, below, screen),
            }
        }
    }
    canvas.legible_on(before);
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    const STEPS: [(&str, &str, &str); 4] = [
        ("What you have now", "balance bank 1200 usd", "balance "),
        ("What comes in", "+2500 usd salary", "+"),
        ("What goes out", "coffee 4 usd #food", ""),
        ("Optional limits and bills", "budget food 400 usd", "budget "),
    ];
    let palette = canvas.palette;
    let river_rows = (area.height - 12).min(16);
    let mut y = area.y;
    if river_rows >= 5 {
        let place = Area { height: river_rows, ..area };
        paint_pale_river(canvas, screen, place);
        canvas.centered(
            place,
            place.y + river_rows / 2,
            "Your money will flow here",
            Ink::new(palette.bright).bold(),
        );
        y = place.bottom() + 1;
    }
    let is_wide = area.width >= WIDE_FROM;
    let is_high = area.bottom() - y >= 3 * STEPS.len() as i32;
    for (index, (title, example, typed)) in STEPS.into_iter().enumerate() {
        let index = index as i32;
        let step = if is_wide { area.width / STEPS.len() as i32 } else { area.width };
        let row = if is_high { 3 } else { 2 };
        let place = if is_wide {
            Area::new(area.x + index * step, y + 2, step - 2, 2)
        } else {
            Area::new(area.x, y + index * row, step, 2)
        };
        if place.bottom() > area.bottom() {
            break;
        }
        canvas.text(place.x, place.y, &(index + 1).to_string(), Ink::new(palette.accent).bold());
        let room = place.width - 3;
        canvas.text(place.x + 3, place.y, &canvas.fit(title, room), Ink::new(palette.bright));
        let told = canvas.fit(&format!("a  {example}"), room);
        canvas.text(place.x + 3, place.y + 1, &told, Ink::new(palette.muted));
        screen.mark(place, Hit::OnMoney(OnMoney::Type(typed)));
    }
    let y = if is_wide { y + 6 } else { y + 4 * if is_high { 3 } else { 2 } };
    let text = "Once a month is enough: type the new balances and Life shows where the money went.";
    for (line, y) in wrapped(canvas, text, area.width).iter().zip(y + i32::from(is_high)..area.bottom()) {
        canvas.text(area.x, y, line, Ink::new(palette.muted));
    }
}

fn paint_pale_river(canvas: &mut Canvas<'_, '_>, screen: &Screen, area: Area) {
    let base = canvas.palette.base;
    let pale = base.mix(canvas.palette.good, 0.16);
    let height = (area.height * EIGHTHS) as f32;
    let (top, bottom) = (height * 0.2, height * 0.8);
    let (third, two_thirds) = (area.width / 3, area.width * 2 / 3);
    let middle = height * 0.42;
    let course = |from, to| Course { from, to, is_joined: false };
    let band = |from: Rgb, to: Rgb| Band { colors: (from, to), turns_by: 1.0, hit: None };
    for (x, width, courses, colors) in [
        (0, third, vec![course((top, bottom), (top, bottom))], (base, pale)),
        (third, two_thirds - third, vec![course((top, bottom), (top, bottom))], (pale, pale)),
        (
            two_thirds,
            area.width - two_thirds,
            vec![
                course((top, middle), (0.0, height * 0.2)),
                course((middle, bottom), (height * 0.5, height)),
            ],
            (pale, base),
        ),
    ] {
        let bands: Vec<Band> = courses.iter().map(|_| band(colors.0, colors.1)).collect();
        let place = Area { x: area.x + x, width, ..area };
        let paths = screen.money.paths(courses, width.max(0) as usize, Edge::Last);
        paint_streams(canvas, screen, place, &paths, &bands);
    }
}

struct Band {
    colors: (Rgb, Rgb),
    turns_by: f32,
    hit: Option<Hit>,
}

fn paint_streams(
    canvas: &mut Canvas<'_, '_>,
    screen: &Screen,
    area: Area,
    paths: &[Vec<Span>],
    bands: &[Band],
) {
    let base = canvas.palette.base;
    let height = area.height * EIGHTHS;
    let last = (area.width - 1).max(1) as f32;
    for column in 0..area.width {
        let mut colors = vec![base; height.max(0) as usize];
        let mut owners: Vec<Option<usize>> = vec![None; colors.len()];
        for (index, (path, band)) in paths.iter().zip(bands).enumerate() {
            let along = (column as f32 / last * band.turns_by).min(1.0);
            let (top, bottom) = path[column as usize];
            let (top, bottom) = (top.clamp(0, height) as usize, bottom.clamp(0, height) as usize);
            colors[top..bottom].fill(band.colors.0.mix(band.colors.1, along));
            owners[top..bottom].fill(Some(index));
        }
        for (row, (part, owners)) in
            colors.chunks(EIGHTHS as usize).zip(owners.chunks(EIGHTHS as usize)).enumerate()
        {
            let height_of = |owner: &usize| {
                let (top, bottom) = paths[*owner][column as usize];
                bottom - top
            };
            let Some(owner) = owners.iter().flatten().min_by_key(|owner| height_of(owner)) else { continue };
            let (x, y) = (area.x + column, area.y + row as i32);
            let (lower, ink, paper) = two_tones(part);
            canvas.cell(x, y, LOWER_BLOCKS[lower], ink, paper);
            if let Some(hit) = &bands[*owner].hit {
                screen.mark(Area::new(x, y, 1, 1), hit.clone());
            }
        }
    }
}

fn paint_header(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, is_wide: bool) {
    const MONTHS_NAMED: i32 = 6;
    let palette = canvas.palette;
    let (month, this_month) = (screen.money_month(), screen.this_month());
    let y = area.y;
    let (muted, faint) = (Ink::new(palette.muted), Ink::new(palette.faint));
    let mut x = area.x;
    let shows_year = screen.money.shows_year;
    let is_before = |one: Date, other: Date| {
        if shows_year { one.year() < other.year() } else { one < other }
    };
    let has_earlier = is_before(screen.first_money_month(), month);
    canvas.text(x, y, "‹", if has_earlier { muted } else { faint });
    if has_earlier {
        canvas.press(Area::new(x - 1, y, 3, 1), Act::PreviousPeriod);
    }
    let form = match shows_year {
        true => "%Y",
        false if month.year() == this_month.year() => "%B",
        false => "%B %Y",
    };
    let name = month.strftime(form).to_string();
    x = canvas.text(x + 2, y, &name, Ink::new(palette.bright).bold()) + 1;
    let has_later = is_before(month, this_month);
    canvas.text(x, y, "›", if has_later { muted } else { faint });
    if has_later {
        canvas.press(Area::new(x - 1, y, 3, 1), Act::NextPeriod);
    }
    if is_wide {
        x = area.x + 24;
        let mut year = this_month.year();
        for one in
            Some(screen.months_beside(MONTHS_NAMED)).filter(|months| months.len() > 1).into_iter().flatten()
        {
            let has_a_year = std::mem::replace(&mut year, one.year()) != one.year();
            let name = one.strftime(if has_a_year { "%b %Y" } else { "%b" }).to_string();
            let place = Area::new(x - 1, y, canvas.width_of(&name) + 2, 1);
            let is_shown = one == month && !shows_year;
            if is_shown {
                canvas.fill(place, palette.selection);
            }
            let before = canvas.legible_on(Some(if is_shown { palette.selection } else { palette.base }));
            canvas.text(x, y, &name, if is_shown { Ink::new(palette.accent).bold() } else { muted });
            canvas.legible_on(before);
            screen.mark(place, Hit::OnMoney(OnMoney::Month(one)));
            x = place.right() + 1;
        }
    }
    let money = &screen.data.money;
    if !is_wide {
        let today = if month < this_month { " today" } else { "" };
        let worth = format!("{} net worth{today}", amount_text(money.net_worth));
        let place = Area::new(x + 3, y, canvas.width_of(&worth), 1);
        if place.right() <= area.right() {
            canvas.text(place.x, y, &worth, muted);
            screen.mark(place, Hit::OnMoney(OnMoney::NetWorth));
            x = place.right();
        }
    }
    if let Some((currency, text)) = screen.river().and_then(uncounted_told) {
        let text = canvas.fit(&text, area.right() - x - 2);
        let start = canvas.right(area.right(), y, &text, Ink::new(palette.warn));
        let place = Area::new(start, y, area.right() - start, 1);
        screen.mark(place, Hit::OnMoney(OnMoney::Rate(currency)));
    } else if let Some(left) = money.budget_left_per_day.filter(|_| screen.is_now_on_money()) {
        let left = if left >= Decimal::TEN { left.floor() } else { left };
        let text = format!("{} a day left in budgets", amount_text(left));
        if x + 2 + canvas.width_of(&text) <= area.right() {
            canvas.right(area.right(), y, &text, muted);
        }
    }
}

fn sources_of(screen: &Screen, river: &River, palette: Palette, most: usize) -> Vec<End> {
    let from_savings = river.from_accounts();
    let is_short = !from_savings.is_zero();
    let room = most - usize::from(is_short);
    let named = if river.sources.len() > room { room.saturating_sub(1) } else { river.sources.len() };
    let (own, joined) = river.sources.split_at(named);
    let end = |kind: Kind, name: String, amount: Decimal, hit: Option<Hit>| End {
        kind,
        name,
        amount,
        color: if kind == Kind::FromSavings { palette.muted } else { palette.good },
        budget: None,
        over: 0,
        is_in_sight: false,
        hit,
    };
    let newest = |name: &str| screen.entry_of_source(&name.to_lowercase()).map(Hit::Row);
    let mut ends: Vec<End> = own
        .iter()
        .map(|source| end(Kind::Source, source.name.clone(), source.amount, newest(&source.name)))
        .collect();
    if let Some(first) = joined.first() {
        let sum = joined.iter().map(|source| source.amount).sum();
        ends.push(end(Kind::Source, format!("{} more", joined.len()), sum, newest(&first.name)));
    }
    if is_short {
        let hit = Hit::OnMoney(OnMoney::Part(Part::Accounts));
        ends.push(end(Kind::FromSavings, "From savings".to_owned(), from_savings, Some(hit)));
    }
    ends
}

struct Categories<'s> {
    spent: Vec<&'s CategoryNow>,
    unused: Vec<&'s CategoryNow>,
    in_sight: Option<&'s str>,
}

impl Categories<'_> {
    fn is_in_sight(&self, category: &CategoryNow) -> bool {
        self.in_sight == Some(category.category.as_str())
    }

    fn end(&self, category: &CategoryNow, kind: Kind, color: Rgb) -> End {
        End {
            kind,
            name: capitalized(&category.category),
            amount: category.spent,
            color,
            budget: category.budget,
            over: usize::from(category.is_over()),
            is_in_sight: self.is_in_sight(category),
            hit: Some(Hit::Row(RowId::Budget(category.category.clone()))),
        }
    }

    fn joined(&self, some: &[&CategoryNow], word: &str, opens: Option<&&CategoryNow>, color: Rgb) -> End {
        End {
            kind: if word == "not used" { Kind::Unused } else { Kind::Joined },
            name: format!("{} {word}", some.len()),
            amount: some.iter().map(|category| category.spent).sum(),
            color,
            budget: None,
            over: some.iter().filter(|category| category.is_over()).count(),
            is_in_sight: false,
            hit: opens.map(|category| Hit::Row(RowId::Budget(category.category.clone()))),
        }
    }

    fn unused(&self, muted: Rgb, most: usize) -> Vec<End> {
        let (own, rest): (Vec<_>, Vec<_>) = match &self.unused[..] {
            [only] => (vec![*only], Vec::new()),
            unused => unused.iter().copied().partition(|category| self.is_in_sight(category)),
        };
        let mut ends: Vec<End> = own.iter().map(|category| self.end(category, Kind::Unused, muted)).collect();
        if !rest.is_empty() {
            ends.push(self.joined(&rest, "not used", rest.first(), muted));
        }
        ends.truncate(most);
        ends
    }

    fn ends(&self, total: Decimal, room: usize, muted: Rgb, color_of: &dyn Fn(&str) -> Rgb) -> Vec<End> {
        const TINY: f64 = 0.012;
        let spent = &self.spent;
        let needs_unused = self.unused.iter().any(|category| self.is_in_sight(category));
        let unused = if needs_unused { self.unused(muted, room - 1) } else { Vec::new() };
        let room = room - unused.len();
        let is_tiny = |category: &&&CategoryNow| plain(category.spent) < plain(total) * TINY;
        let tiny = spent.iter().filter(is_tiny).count();
        let named = if tiny > 1 { spent.len() - tiny } else { spent.len() };
        let named = if named > room || named < spent.len() { named.min(room - 1) } else { named };
        let own = |category: &&CategoryNow| self.end(category, Kind::Category, color_of(&category.category));
        let at = spent.iter().position(|category| self.is_in_sight(category)).unwrap_or_default();
        let mut ends: Vec<End>;
        if at < named || spent.is_empty() {
            ends = spent[..named].iter().map(own).collect();
            if named < spent.len() {
                ends.push(self.joined(&spent[named..], "more", spent.get(named), muted));
            }
        } else {
            let size = (room.saturating_sub(2)).max(1);
            let start = named + (at - named) / size * size;
            let end = (start + size).min(spent.len());
            ends = Vec::new();
            if start > 0 {
                ends.push(self.joined(&spent[..start], "bigger", spent.get(start - 1), muted));
            }
            ends.extend(spent[start..end].iter().map(own));
            if end < spent.len() {
                ends.push(self.joined(&spent[end..], "more", spent.get(end), muted));
            }
        }
        if needs_unused {
            ends.extend(unused);
        } else if ends.len() < room {
            ends.extend(self.unused(muted, 1));
        }
        ends
    }
}

impl Plan {
    fn of(screen: &Screen, shape: &Shape, river: &River, palette: Palette, has_big_number: bool) -> Self {
        const FEWEST_ENDS: usize = 5;
        const MOST_OF_THE_HEIGHT: f32 = 0.74;
        const LEAST_OF_THE_HEIGHT: f32 = 0.5;
        let rows = shape.river.height;
        let limits = shape.limits();
        let total = river.income.max(river.spent);
        let sources = sources_of(screen, river, palette, limits.sources);
        let color_of = screen.colors_of_categories(palette);
        let (spent, unused) =
            screen.categories_by_size().into_iter().partition(|category| category.spent > Decimal::ZERO);
        let categories = Categories { spent, unused, in_sight: screen.category_in_sight() };
        let stays = river.stays();
        let weights_of = |ends: &[End]| -> Vec<Weight> {
            ends.iter().map(|end| end.weight(total, has_big_number)).collect()
        };
        let from_top = weights_of(&sources);
        let height = (rows * EIGHTHS) as f32;
        let most = (height * MOST_OF_THE_HEIGHT).min(height - (ROWS_ABOVE_THE_BAR * EIGHTHS) as f32);
        let mut room = limits.ends.min(rows as usize - 3);
        let (ends, weights, whole) = loop {
            let own = room - usize::from(!stays.is_zero());
            let mut ends = categories.ends(total, own, palette.muted, &color_of);
            if !stays.is_zero() {
                ends.push(End {
                    kind: Kind::Stays,
                    name: "Stays".to_owned(),
                    amount: stays,
                    color: palette.good,
                    budget: None,
                    over: 0,
                    is_in_sight: false,
                    hit: Some(Hit::OnMoney(OnMoney::Part(Part::Accounts))),
                });
            }
            let weights = weights_of(&ends);
            let whole = whole_that_fits(&[(&from_top, rows - ROWS_ABOVE_THE_BAR), (&weights, rows)], most);
            if whole >= height * LEAST_OF_THE_HEIGHT || room <= FEWEST_ENDS {
                break (ends, weights, whole);
            }
            room -= 1;
        };
        let blocks = stack(&weights, whole, 0, rows, true);
        let from = stack(&from_top, whole, ROWS_ABOVE_THE_BAR, rows - ROWS_ABOVE_THE_BAR, false);
        Self {
            sources: sources.into_iter().zip(from).collect(),
            ends: ends.into_iter().zip(blocks).collect(),
            total,
            whole,
        }
    }

    fn columns(&self, canvas: &Canvas<'_, '_>, shape: &Shape) -> Columns {
        const TAIL_WHEN_WIDE: i32 = 14;
        const PERCENT: i32 = 4;
        const OVER: i32 = 7;
        let (area, limits) = (shape.river, shape.limits());
        let widest = |some: &[(End, Block)], most: i32| {
            some.iter().map(|(end, _)| canvas.width_of(&end.name)).max().unwrap_or_default().min(most)
        };
        let amount_of = |some: &[(End, Block)]| {
            let widths = some
                .iter()
                .map(|(end, _)| canvas.width_of(&fitting_amount(canvas, end.amount, limits.amount)));
            widths.max().unwrap_or_default()
        };
        let sources = widest(&self.sources, limits.source_name).max(amount_of(&self.sources));
        let (name, amount) = (widest(&self.ends, limits.name), amount_of(&self.ends));
        let tail = match () {
            () if shape.is_wide => TAIL_WHEN_WIDE,
            () if self.ends.iter().any(|(end, _)| end.over > 0) => OVER,
            () => PERCENT,
        };
        let label = name + 2 + amount + 2 + tail;
        let left = area.x + sources + 1;
        let ends = area.right() - label - 1 - limits.block;
        let from = left + limits.block;
        Columns {
            sources: Area { width: sources, ..area },
            left,
            bar: from + (ends - from) * 32 / 100,
            ends,
            names: Area { x: area.right() - label, width: label, ..area },
            name,
            amount,
        }
    }
}

struct Tones {
    base: Rgb,
    at_rest: f32,
    dimmed: f32,
    lit: f32,
    is_lit: bool,
}

impl Tones {
    const DIMMED_BLOCK: f32 = 0.42;

    fn new(palette: Palette, is_lit: bool) -> Self {
        let (at_rest, dimmed, lit) = if palette.is_dark() { (0.40, 0.12, 0.62) } else { (0.38, 0.13, 0.58) };
        Self { base: palette.base, at_rest, dimmed, lit, is_lit }
    }

    fn stream(&self, color: Rgb, is_chosen: bool) -> Rgb {
        let strength = match () {
            () if is_chosen => self.lit,
            () if self.is_lit => self.dimmed,
            () => self.at_rest,
        };
        self.base.mix(color, strength)
    }

    fn block(&self, color: Rgb, is_chosen: bool) -> Rgb {
        if self.is_lit && !is_chosen { self.base.mix(color, Self::DIMMED_BLOCK) } else { color }
    }
}

fn paint_river(canvas: &mut Canvas<'_, '_>, shape: &Shape, screen: &Screen) {
    let palette = canvas.palette;
    let empty = River::default();
    let river = screen.river().unwrap_or(&empty);
    if river.is_dry() {
        paint_dry_river(canvas, shape, screen, river);
        return;
    }
    let is_chosen = |end: &End| end.is_in_sight && screen.money.category.is_some();
    let has_big_number = shape.is_wide && screen.money.category.is_none();
    let plan = Plan::of(screen, shape, river, palette, has_big_number);
    let tones = Tones::new(palette, plan.ends.iter().any(|(end, _)| is_chosen(end)));
    let columns = plan.columns(canvas, shape);
    let (area, limits) = (shape.river, shape.limits());
    let bar_top = (ROWS_ABOVE_THE_BAR * EIGHTHS) as f32;

    let bar_end = columns.bar + limits.bar;
    let right = Area { x: bar_end, width: columns.ends - bar_end, ..area };
    let mut start = bar_top;
    let mut chosen: Option<(f32, f32)> = None;
    let (mut courses, mut bands) = (Vec::new(), Vec::new());
    let hub = tones.stream(if river.income.is_zero() { palette.muted } else { palette.good }, false);
    let share_of = |amount: Decimal| (plain(amount) / plain(plan.total)) as f32 * plan.whole;
    for (end, block) in plan.ends.iter().filter(|(end, _)| !end.amount.is_zero()) {
        let from = (start, start + share_of(end.amount));
        start = from.1;
        let is_chosen = is_chosen(end);
        if is_chosen {
            chosen = Some(from);
        }
        let own = tones.stream(end.color, is_chosen);
        let (top, bottom) = block.span();
        courses.push(Course { from, to: (top as f32, bottom as f32), is_joined: false });
        let colors = if tones.is_lit { (own, own) } else { (hub, own) };
        bands.push(Band { colors, turns_by: 2.2, hit: end.hit.clone() });
    }
    let paths = screen.money.paths(courses, right.width.max(0) as usize, Edge::Last);
    paint_streams(canvas, screen, right, &paths, &bands);
    let lit_in_the_bar = plan
        .ends
        .iter()
        .filter(|(end, _)| !end.amount.is_zero())
        .zip(paths.iter())
        .find(|((end, _), _)| is_chosen(end))
        .and_then(|((end, _), path)| Some((*path.first()?, end.color)));

    let left =
        Area { x: columns.left + limits.block, width: columns.bar - columns.left - limits.block, ..area };
    let (mut courses, mut bands) = (Vec::new(), Vec::new());
    let mut start = bar_top;
    for (source, block) in &plan.sources {
        let end = start + share_of(source.amount);
        let (top, bottom) = block.span();
        let stretch = (bottom - top) as f32 / (end - start).max(f32::EPSILON);
        let part = |from: f32, to: f32, is_joined: bool| Course {
            from: (top as f32 + (from - start) * stretch, top as f32 + (to - start) * stretch),
            to: (from, to),
            is_joined,
        };
        let mut push = |course: Course, light: f32| {
            let color = tones.stream(source.color, false).mix(tones.stream(source.color, true), light);
            courses.push(course);
            bands.push(Band { colors: (color, color), turns_by: 1.0, hit: source.hit.clone() });
        };
        let within = |place: f32| start + (place - bar_top) / plan.whole * (end - start);
        let lit = chosen.map(|(from, to)| (within(from), within(to)));
        let thinnest = THINNEST as f32;
        match lit {
            Some((from, to)) if end - start > 2.0 * thinnest => {
                let to = to.max(from + thinnest).min(end);
                let from = from.min(to - thinnest);
                let has_above = from - start > 0.5;
                let from = if has_above { from } else { start };
                let has_below = end - to > 0.5;
                let to = if has_below { to } else { end };
                if has_above {
                    push(part(start, from, false), 0.0);
                }
                push(part(from, to, has_above), 1.0);
                if has_below {
                    push(part(to, end, true), 0.0);
                }
            }
            Some((from, to)) => push(part(start, end, false), (to - from) / (end - start)),
            None => push(part(start, end, false), 0.0),
        }
        start = end;
    }
    let paths = screen.money.paths(courses, left.width.max(0) as usize, Edge::First);
    paint_streams(canvas, screen, left, &paths, &bands);

    paint_bar(canvas, shape, &columns, &tones, river, &plan, lit_in_the_bar);
    paint_sources(canvas, shape, screen, &columns, &tones, &plan);
    paint_ends(canvas, shape, screen, &columns, &tones, &plan);
}

fn paint_dry_river(canvas: &mut Canvas<'_, '_>, shape: &Shape, screen: &Screen, river: &River) {
    let area = shape.river;
    let list = (area.width * 32 / 100).clamp(28, 54);
    let place = Area { width: area.width - list - 3, ..area };
    paint_pale_river(canvas, screen, place);
    let words = if shape.is_wide { "Nothing came in or went out" } else { "Nothing yet" };
    let ink = Ink::new(canvas.palette.text);
    let middle = place.y + place.height / 2;
    if let Some((currency, told)) = uncounted_told(river) {
        canvas.centered(place, middle, &canvas.fit(&told, place.width), ink);
        let line = Area { y: middle, height: 1, ..place };
        screen.mark(line, Hit::OnMoney(OnMoney::Rate(currency)));
    } else {
        canvas.centered(place, middle, words, ink);
    }
    paint_category_list(canvas, Area { x: area.right() - list, width: list, ..area }, screen);
}

fn paint_bar(
    canvas: &mut Canvas<'_, '_>,
    shape: &Shape,
    columns: &Columns,
    tones: &Tones,
    river: &River,
    plan: &Plan,
    lit: Option<(Span, Rgb)>,
) {
    let palette = canvas.palette;
    let area = shape.river;
    let place = Area { x: columns.bar, width: shape.limits().bar, ..area };
    let top = ROWS_ABOVE_THE_BAR * EIGHTHS;
    let bottom = top + plan.whole.round() as i32;
    let income = (plain(river.income) / plain(plan.total)) as f32 * plan.whole;
    let from_savings = top + income.round() as i32;
    let mut colors = vec![palette.base; (area.height * EIGHTHS) as usize];
    let mut fill = |(from, to): Span, color: Rgb| {
        colors[from.clamp(top, bottom) as usize..to.clamp(top, bottom) as usize].fill(color);
    };
    fill((top, from_savings), tones.block(palette.good, false));
    fill((from_savings, bottom), tones.block(palette.muted, false));
    if let Some((span, color)) = lit {
        fill(span, color);
    }
    for (row, part) in colors.chunks(EIGHTHS as usize).enumerate() {
        if part.iter().any(|color| *color != palette.base) {
            let (lower, ink, paper) = two_tones(part);
            for x in place.x..place.right() {
                canvas.cell(x, place.y + row as i32, LOWER_BLOCKS[lower], ink, paper);
            }
        }
    }
    let words = if river.spent > river.income { "went out" } else { "came in" };
    let room = place.right() - columns.left;
    let amount = fitting_amount(canvas, plan.total, room);
    canvas.right(place.right(), place.y, &amount, Ink::new(palette.bright).bold());
    canvas.right(place.right(), place.y + 1, words, Ink::new(palette.muted));
}

fn paint_block(canvas: &mut Canvas<'_, '_>, place: Area, block: &Block, color: Rgb) {
    let base = canvas.palette.base;
    let (top, bottom) = block.span();
    for row in block.row..block.row + block.rows {
        let edge = row * EIGHTHS;
        let (from, to) = ((top - edge).clamp(0, EIGHTHS), (bottom - edge).clamp(0, EIGHTHS));
        if from >= to {
            continue;
        }
        let (lower, ink, paper) =
            if from == 0 { (EIGHTHS - to, base, color) } else { (EIGHTHS - from, color, base) };
        for x in place.x..place.right() {
            canvas.cell(x, place.y + row, LOWER_BLOCKS[lower as usize], ink, paper);
        }
    }
}

fn paint_sources(
    canvas: &mut Canvas<'_, '_>,
    shape: &Shape,
    screen: &Screen,
    columns: &Columns,
    tones: &Tones,
    plan: &Plan,
) {
    let palette = canvas.palette;
    let place = columns.sources;
    for (source, block) in &plan.sources {
        let color = tones.block(source.color, false);
        paint_block(canvas, Area { x: columns.left, width: shape.limits().block, ..place }, block, color);
        let y = place.y + block.row + (rows_filled(block) - 2).max(0) / 2;
        canvas.text(place.x, y, &canvas.fit(&source.name, place.width), Ink::new(palette.text));
        let amount = fitting_amount(canvas, source.amount, place.width);
        canvas.text(place.x, y + 1, &amount, Ink::new(source.color).bold());
        if let Some(hit) = &source.hit {
            let height = block.rows;
            let rows =
                Area::new(place.x, place.y + block.row, place.width + 1 + shape.limits().block, height);
            screen.mark(rows, hit.clone());
        }
    }
}

fn rows_filled(block: &Block) -> i32 {
    (block.top + block.size + EIGHTHS - 1) / EIGHTHS - block.row
}

fn paint_ends(
    canvas: &mut Canvas<'_, '_>,
    shape: &Shape,
    screen: &Screen,
    columns: &Columns,
    tones: &Tones,
    plan: &Plan,
) {
    let palette = canvas.palette;
    let names = columns.names;
    let width = shape.limits().block;
    for (end, block) in &plan.ends {
        let is_chosen = end.is_in_sight && tones.is_lit;
        let place = Area { x: columns.ends, width, ..names };
        paint_block(canvas, place, block, tones.block(end.color, is_chosen));
        let rows = Area::new(columns.ends, names.y + block.row, names.right() - columns.ends, block.rows);
        if let Some(hit) = &end.hit {
            screen.mark(rows, hit.clone());
        }
        if end.kind == Kind::Stays && shape.is_wide && screen.money.category.is_none() {
            paint_big_stays(canvas, names, block, end.amount, plan.total);
            continue;
        }
        let line = Area { y: names.y + block.middle_row(), height: 1, ..names };
        let is_selected = matches!(&end.hit, Some(Hit::Row(id)) if end.is_in_sight && screen.is_selected(id));
        let paper = if is_selected || is_chosen { palette.selection } else { palette.base };
        if paper != palette.base {
            canvas.fill(Area { x: line.x - 1, width: line.width + 1, ..line }, paper);
        }
        let before = canvas.legible_on(Some(paper));
        paint_label(canvas, line, shape, columns, end, plan.total, tones.is_lit && !is_chosen);
        canvas.legible_on(before);
    }
}

fn paint_label(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    shape: &Shape,
    columns: &Columns,
    end: &End,
    total: Decimal,
    is_dimmed: bool,
) {
    let palette = canvas.palette;
    let bright = if is_dimmed { palette.muted } else { palette.bright };
    let name = match end.kind {
        Kind::Joined => Ink::new(palette.accent),
        Kind::Unused => Ink::new(palette.muted),
        Kind::Stays => Ink::new(palette.good).bold(),
        _ => Ink::new(bright).bold(),
    };
    canvas.text(line.x, line.y, &canvas.fit(&end.name, columns.name), name);
    let is_over = end.budget.is_some() && end.over > 0;
    let amount = match end.kind {
        _ if is_over => palette.alarm,
        Kind::Unused => palette.muted,
        _ => bright,
    };
    let text = fitting_amount(canvas, end.amount, shape.limits().amount);
    let x = line.x + columns.name + 2 + columns.amount;
    canvas.right(x, line.y, &text, Ink::new(amount));
    let over = match end.over {
        0 => String::new(),
        1 if is_over => "▲ over".to_owned(),
        count => format!("▲ {count} over"),
    };
    let alarm = Ink::new(palette.alarm).bold();
    let muted = Ink::new(palette.muted);
    if !shape.is_wide {
        if over.is_empty() {
            if end.kind != Kind::Unused {
                canvas.right(x + 6, line.y, &percent_of(end.amount, total), muted);
            }
        } else {
            let fits = x + 1 + canvas.width_of(&over) <= line.right();
            canvas.right(line.right(), line.y, if fits { &over } else { "▲" }, alarm);
        }
        return;
    }
    if let Some(budget) = end.budget.filter(|_| end.is_in_sight) {
        let of = format!(" of {}", amount_text(budget));
        let is_free = x + canvas.width_of(&of) + 1 + canvas.width_of(&over) <= line.right();
        let after = canvas.text(x, line.y, &of, muted);
        let mark = if is_free { over.as_str() } else { "▲" };
        if !over.is_empty() && after + canvas.width_of(mark) <= line.right() {
            canvas.right(line.right(), line.y, mark, alarm);
        }
        return;
    }
    if end.kind != Kind::Unused {
        canvas.right(x + 6, line.y, &percent_of(end.amount, total), muted);
    }
    canvas.text(x + 8, line.y, &over, alarm);
}

fn paint_big_stays(canvas: &mut Canvas<'_, '_>, names: Area, block: &Block, amount: Decimal, total: Decimal) {
    const WORD: &str = "stays";
    let good = canvas.palette.good;
    let row = (block.middle_row() - 1).max(block.row);
    let y = names.y + row.min(block.row + block.rows - ROWS_OF_A_BIG_NUMBER);
    let number = big_amount(amount, names.width - canvas.width_of(WORD) - 1);
    let after = match number {
        Some(number) => big_number(canvas, names.x, y, &number, good, good) + 1,
        None => {
            let number = fitting_amount(canvas, amount, names.width - canvas.width_of(WORD) - 1);
            canvas.text(names.x, y + 1, &number, Ink::new(good).bold()) + 1
        }
    };
    canvas.text(after, y + 1, WORD, Ink::new(good).bold());
    canvas.text(after, y + 2, &percent_of(amount, total), Ink::new(canvas.palette.muted));
}

fn fitting_amount(canvas: &Canvas<'_, '_>, amount: Decimal, room: i32) -> String {
    let whole = amount_text(amount);
    if canvas.width_of(&whole) <= room { whole } else { canvas.fit(&compact(amount), room) }
}

fn percent_of(part: Decimal, whole: Decimal) -> String {
    let share = if whole.is_zero() { 0.0 } else { plain(part) / plain(whole) * 100.0 };
    let is_exact = part.is_zero() || part == whole;
    let share = if is_exact { share } else { share.clamp(1.0, 99.0) };
    format!("{share:.0}%")
}

fn uncounted_told(river: &River) -> Option<(String, String)> {
    let currency = river.uncounted.keys().next()?.clone();
    let told = river.uncounted.iter().map(|(currency, left_out)| {
        let sides = [(left_out.income, "in"), (left_out.spent, "out")];
        let sides = sides.iter().filter(|(amount, _)| !amount.is_zero());
        let sides: Vec<String> =
            sides.map(|(amount, side)| format!("{} {currency} {side}", amount_text(*amount))).collect();
        sides.join(", ")
    });
    let told = told.collect::<Vec<_>>().join(", ");
    Some((currency, format!("{told}, no rate yet")))
}

fn month_passed(screen: &Screen) -> f64 {
    if !screen.is_now_on_money() { 1.0 } else { screen.data.money.month_passed }
}

fn category_items(screen: &Screen) -> Vec<Item<'_>> {
    let passed = month_passed(screen);
    let rows = screen.categories_by_size().into_iter().map(|category| {
        Item::row(RowId::Budget(category.category.clone()), move |canvas, line| {
            paint_category(canvas, line, category, passed);
        })
    });
    rows.collect()
}

fn paint_category_list(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen) {
    let mut items = category_items(screen);
    if items.is_empty() {
        let hint = "a  budget food 400 usd";
        items.push(Item::block(1, move |canvas, line| {
            let place = Area { width: canvas.width_of(hint).min(line.width), ..line };
            canvas.text(line.x, line.y, &canvas.fit(hint, line.width), Ink::new(canvas.palette.muted));
            screen.mark(place, Hit::OnMoney(OnMoney::Type("budget ")));
        }));
    }
    list::paint(canvas, place, screen, &items);
}

fn big_amount(amount: Decimal, room: i32) -> Option<String> {
    let fits = |text: &String| crate::bigtext::width(text).is_some_and(|width| width as i32 <= room);
    [amount_text(amount), compact(amount)].into_iter().find(fits)
}

fn paint_title(canvas: &mut Canvas<'_, '_>, line: Area, title: &str, aside: &str, is_active: bool) -> i32 {
    let palette = canvas.palette;
    let ink = Ink::new(if is_active { palette.accent } else { palette.text }).bold();
    let end = canvas.text(line.x, line.y, &canvas.fit(title, line.width), ink);
    let start = line.right() - canvas.width_of(aside);
    if !aside.is_empty() && end + 2 <= start {
        canvas.hint(start, line.y, aside, Ink::new(palette.muted));
    }
    end
}

fn part_title(screen: &Screen, part: Part) -> &'static str {
    let is_earlier = screen.money.month.is_some();
    if is_earlier && part == Part::Accounts { "Accounts today" } else { part.title() }
}

fn latest_title(screen: &Screen) -> String {
    let period = screen.money_period_told();
    match &screen.money.category {
        Some(category) => format!("{} in {period}", capitalized(category)),
        None if !screen.is_now_on_money() => format!("Written in {period}"),
        None => Part::Latest.title().to_owned(),
    }
}

fn paint_all_button(canvas: &mut Canvas<'_, '_>, end: i32, y: i32, screen: &Screen) {
    let text = "Esc: all";
    let start = canvas.right(end, y, text, Ink::new(canvas.palette.muted));
    screen.mark(Area::new(start, y, end - start, 1), Hit::OnMoney(OnMoney::EveryEntry));
}

fn items_of(screen: &Screen, part: Part) -> Vec<Item<'_>> {
    let mut items = match part {
        Part::Accounts => account_items(screen),
        Part::Payments => bill_items(screen),
        Part::Latest => recent_items(screen),
    };
    if items.is_empty() {
        let is_filtered = screen.money.category.is_some() || !screen.is_now_on_money();
        let hint = match part {
            Part::Latest if is_filtered => "Nothing written",
            _ => part.how_to_add(),
        };
        items.push(Item::Heading(hint.to_owned()));
    }
    items
}

fn budget_told(category: &CategoryNow) -> String {
    let spent = amount_text(category.spent);
    match category.budget {
        Some(budget) if category.is_over() => {
            format!("{spent} of {}, {} over", amount_text(budget), amount_text(category.spent - budget))
        }
        Some(budget) => {
            format!("{spent} of {}, {} left", amount_text(budget), amount_text(budget - category.spent))
        }
        None => format!("{spent} spent"),
    }
}

fn chosen_category(screen: &Screen) -> Option<&CategoryNow> {
    let chosen = screen.money.category.as_ref()?;
    screen.river()?.categories.iter().find(|one| one.category == *chosen)
}

fn color_of_title(canvas: &Canvas<'_, '_>, screen: &Screen, otherwise: Rgb) -> Rgb {
    let chosen = screen.money.category.as_ref();
    chosen.map_or(otherwise, |category| screen.colors_of_categories(canvas.palette)(category))
}

fn paint_budget_told(canvas: &mut Canvas<'_, '_>, line: Area, category: &CategoryNow) {
    let palette = canvas.palette;
    let color = if category.is_over() { palette.alarm } else { palette.text };
    canvas.text(line.x, line.y, &canvas.fit(&budget_told(category), line.width), Ink::new(color));
}

fn paint_payees(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen, category: &CategoryNow) {
    const WIDEST_NAME: i32 = 16;
    const LEFT_BLOCKS: [char; 9] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉', '█'];
    let palette = canvas.palette;
    let payees = screen.river().and_then(|river| river.payees.get(&category.category));
    let payees = payees.map(Vec::as_slice).unwrap_or_default();
    let room = place.height.max(0) as usize;
    if room == 0 || payees.is_empty() {
        return;
    }
    let named = if payees.len() > room { room - 1 } else { payees.len() };
    let (named, joined) = payees.split_at(named);
    let mut rows: Vec<(String, Decimal, Rgb)> =
        named.iter().map(|payee| (payee.name.clone(), payee.amount, palette.text)).collect();
    if !joined.is_empty() {
        let sum = joined.iter().map(|payee| payee.amount).sum();
        rows.push((format!("{} more", joined.len()), sum, palette.muted));
    }
    let widest_name = rows.iter().map(|(name, ..)| canvas.width_of(name)).max().unwrap_or_default();
    let names = widest_name.min(WIDEST_NAME);
    let sums = rows.iter().map(|(_, amount, _)| canvas.width_of(&amount_text(*amount))).max();
    let bars = (place.width - names - sums.unwrap_or_default() - 4).max(0);
    let color = screen.colors_of_categories(palette)(&category.category);
    for (y, (name, amount, ink)) in (place.y..).zip(rows) {
        canvas.text(place.x, y, &canvas.fit(&name, names), Ink::new(ink));
        canvas.right(place.right(), y, &amount_text(amount), Ink::new(palette.text));
        let share = plain(amount) / plain(category.spent);
        let filled = ((share * f64::from(bars * EIGHTHS)).round() as i32).clamp(1, (bars * EIGHTHS).max(1));
        for x in 0..bars.min((filled + EIGHTHS - 1) / EIGHTHS) {
            let block = LEFT_BLOCKS[(filled - x * EIGHTHS).min(EIGHTHS) as usize];
            canvas.cell(place.x + names + 2 + x, y, block, color, palette.base);
        }
    }
}

fn paint_three_lists(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    const BETWEEN: i32 = 4;
    const NET_WORTH_ROWS: i32 = 5;
    let width = (area.width - 2 * BETWEEN) / 3;
    let column = |x: i32, width: i32| Area::new(x, area.y, width, area.height);
    let latest = column(area.x, width);
    let payments = column(latest.right() + BETWEEN, width);
    let last = payments.right() + BETWEEN;
    let accounts = column(last, area.right() - last);
    let is_active = |part: Part| screen.is_pane_active(|id| part.holds(id));
    let list_of = |column: Area| Area { y: column.y + 2, height: column.height - 2, ..column };

    if screen.money.category.is_none() {
        paint_title(canvas, latest, &latest_title(screen), "", is_active(Part::Latest));
    } else {
        let color = color_of_title(canvas, screen, canvas.palette.text);
        let title = canvas.fit(&latest_title(screen), latest.width - 10);
        canvas.text(latest.x, latest.y, &title, Ink::new(color).bold());
        paint_all_button(canvas, latest.right(), latest.y, screen);
    }
    list::paint(canvas, list_of(latest), screen, &items_of(screen, Part::Latest));

    if let Some(category) = chosen_category(screen) {
        paint_budget_told(canvas, payments, category);
        paint_payees(canvas, list_of(payments), screen, category);
    } else {
        let is_earlier = screen.money.month.is_some();
        let aside = if is_earlier { "from today" } else { "Space: paid" };
        paint_title(canvas, payments, Part::Payments.title(), aside, is_active(Part::Payments));
        list::paint(canvas, list_of(payments), screen, &items_of(screen, Part::Payments));
    }

    let hint = "Space: new balance";
    paint_title(canvas, accounts, part_title(screen, Part::Accounts), hint, is_active(Part::Accounts));
    let mut items = items_of(screen, Part::Accounts);
    items.extend(untracked_told(canvas, accounts.width, screen).map(Item::Heading));
    items.extend(notes(screen));
    let place = list_of(accounts);
    let rows = list::height(&items).min(place.height - NET_WORTH_ROWS);
    list::paint(canvas, Area { height: rows, ..place }, screen, &items);
    paint_worth_in_short(canvas, Area { y: place.y + rows + 1, height: NET_WORTH_ROWS - 1, ..place }, screen);
}

fn untracked_told(canvas: &Canvas<'_, '_>, width: i32, screen: &Screen) -> Option<String> {
    let money = &screen.data.money;
    if money.untracked <= Decimal::ZERO || !screen.is_now_on_money() {
        return None;
    }
    let left = format!("{} {} left", amount_text(money.untracked), money.currency);
    let month = |form: &str| screen.this_month().strftime(form).to_string();
    let forms = [
        format!("{left} the accounts without an entry in {}", month("%B")),
        format!("{left} without an entry in {}", month("%b")),
        format!("{left} without an entry"),
    ];
    let fitting = forms.iter().find(|form| canvas.width_of(form) <= width);
    Some(fitting.cloned().unwrap_or_else(|| canvas.fit(&forms[2], width)))
}

fn notes(screen: &Screen) -> Vec<Item<'_>> {
    let money = &screen.data.money;
    let mut items = Vec::new();
    if let Some(first) = money.without_rate.first() {
        let text = format!("No rate yet for {}: set it", money.without_rate.join(", "));
        items.push(Item::Gap);
        items.push(Item::block(1, move |canvas, line| {
            let end =
                canvas.text(line.x, line.y, &canvas.fit(&text, line.width), Ink::new(canvas.palette.accent));
            let place = Area::new(line.x, line.y, end - line.x, 1);
            screen.mark(place, Hit::OnMoney(OnMoney::Rate(first.clone())));
        }));
    }
    items
}

fn counted_told(screen: &Screen) -> Option<String> {
    let days = days_between(screen.data.money.oldest_count?, screen.data.today.day);
    Some(match days {
        0 => "All counted today".to_owned(),
        1 => "Oldest count: yesterday".to_owned(),
        _ => format!("Oldest count: {days} days ago"),
    })
}

fn paint_worth_in_short(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    const TREND_ROWS: i32 = 2;
    let palette = canvas.palette;
    let money = &screen.data.money;
    let muted = Ink::new(palette.muted);
    let title = if screen.money.month.is_some() { "Net worth today" } else { "Net worth" };
    canvas.text(area.x, area.y, title, muted);
    let worth = format!("{} {}", amount_text(money.net_worth), money.currency);
    canvas.right(area.right(), area.y, &worth, Ink::new(palette.bright).bold());
    let color = palette.base.mix(palette.good, 0.55);
    let history = &money.history;
    let values = history.iter().map(|(_, value)| *value);
    let (low, high) = (values.clone().fold(0.0, f64::min), values.fold(0.0, f64::max));
    for x in 0..area.width {
        let index = (history.len() * (x + 1) as usize / area.width as usize).saturating_sub(1);
        let Some((_, value)) = history.get(index) else { continue };
        let share = if high > low { (value - low) / (high - low) } else { 0.0 };
        let filled = (share * f64::from(TREND_ROWS * EIGHTHS)).round() as i32;
        for row in 0..TREND_ROWS {
            let inside = (filled - (TREND_ROWS - 1 - row) * EIGHTHS).clamp(0, EIGHTHS);
            canvas.cell(area.x + x, area.y + 1 + row, LOWER_BLOCKS[inside as usize], color, palette.base);
        }
    }
    if let Some(counted) = counted_told(screen) {
        canvas.text(area.x, area.y + 1 + TREND_ROWS, &canvas.fit(&counted, area.width), muted);
    }
    let place = Area { height: 1 + TREND_ROWS, ..area };
    screen.mark(place, Hit::OnMoney(OnMoney::NetWorth));
}

fn paint_one_part(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let shown = Part::ALL.into_iter().find(|part| screen.is_pane_active(|id| part.holds(id)));
    let is_on_a_budget = screen.is_pane_active(|id| matches!(id, RowId::Budget(_)));
    let shown = shown.unwrap_or(if is_on_a_budget { Part::Latest } else { Part::Accounts });
    let mut x = area.x;
    for part in Part::ALL {
        let title =
            if part == Part::Latest { latest_title(screen) } else { part_title(screen, part).to_owned() };
        let title = canvas.fit(&title, area.right() - x - 2);
        let place = Area::new(x, area.y, canvas.width_of(&title) + 2, 1);
        let is_shown = part == shown;
        if is_shown {
            canvas.fill(place, palette.selection);
        }
        let before = canvas.legible_on(Some(if is_shown { palette.selection } else { palette.base }));
        let chosen = color_of_title(canvas, screen, palette.accent);
        let ink = match is_shown {
            true if part == Part::Latest => Ink::new(chosen).bold(),
            true => Ink::new(palette.accent).bold(),
            false => Ink::new(palette.muted),
        };
        canvas.text(x + 1, area.y, &title, ink);
        canvas.legible_on(before);
        screen.mark(place, Hit::OnMoney(OnMoney::Part(part)));
        x = place.right() + 1;
    }
    if screen.money.category.is_some() {
        paint_all_button(canvas, area.right(), area.y, screen);
    }
    let counted = counted_told(screen).filter(|_| screen.money.category.is_none() && shown == Part::Accounts);
    let counted = counted.map(|told| told.replace("Oldest count: ", "counted "));
    let is_on_accounts = screen.money.category.is_none() && shown == Part::Accounts;
    let untracked = is_on_accounts.then(|| untracked_told(canvas, area.right() - x - 1, screen)).flatten();
    let counted = untracked.or(counted);
    if let Some(counted) = counted.filter(|told| x + 1 + canvas.width_of(told) <= area.right()) {
        canvas.right(area.right(), area.y, &counted, Ink::new(palette.muted));
    }
    let mut items = items_of(screen, shown);
    if shown == Part::Accounts {
        items.extend(notes(screen));
    }
    let list = Area::new(area.x + 2, area.y + 2, area.width - 4, area.height - 2);
    let Some(category) = chosen_category(screen).filter(|_| shown == Part::Latest) else {
        list::paint(canvas, list, screen, &items);
        return;
    };
    let entries = (list.width - 4) * 55 / 100;
    let beside = Area { x: list.x + entries + 4, width: list.width - entries - 4, ..list };
    list::paint(canvas, Area { width: entries, ..list }, screen, &items);
    paint_budget_told(canvas, Area { y: list.y - 1, ..beside }, category);
    paint_payees(canvas, beside, screen, category);
}

fn paint_worth(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    const ROOM_FOR_BOTH: i32 = 100;
    let palette = canvas.palette;
    let money = &screen.data.money;
    let has_both = area.width >= ROOM_FOR_BOTH;
    let left = Area { width: if has_both { area.width * 6 / 10 } else { area.width }, ..area };
    let worth = format!("Net worth  {} {}", amount_text(money.net_worth), money.currency);
    let end = paint_title(canvas, left, &worth, "", true);
    let back = "w: back";
    let start = canvas.right(area.right(), area.y, back, Ink::new(palette.muted));
    screen.mark(Area::new(start, area.y, area.right() - start, 1), Hit::OnMoney(OnMoney::NetWorth));
    let color = if money.month_change < Decimal::ZERO { palette.warn } else { palette.good };
    let mut x = end + 3;
    let mut told = vec![(format!("{} this month", signed_amount(money.month_change)), color)];
    if let Some((day, first)) = money.history.first() {
        let change = Decimal::from_f64_retain((plain(money.net_worth) - first).round()).unwrap_or_default();
        told.push((format!("{} since {}", signed_amount(change), day.strftime("%B %Y")), palette.muted));
    }
    for (text, color) in told {
        if x + canvas.width_of(&text) + 2 <= left.right().min(start) {
            x = canvas.text(x, left.y, &text, Ink::new(color)) + 3;
        }
    }
    let today = screen.data.today.day;
    let from = money.history.first().map_or_else(|| today.saturating_sub(30.days()), |(day, _)| *day);
    let plot = Plot { points: &money.history, from, to: today, guide: None, level: None, color };
    let chart = Area { y: left.y + 2, height: left.height - 2, ..left };
    chart::labelled_trend(canvas, chart, &plot, |value| {
        compact(Decimal::from_f64_retain(value).unwrap_or_default())
    });
    if has_both {
        let right = Area { x: left.right() + 6, width: area.width - left.width - 6, ..area };
        let x = canvas.text(right.x, right.y, "■ ", Ink::new(palette.good));
        let x = canvas.text(x, right.y, "in", Ink::new(palette.text)) + 2;
        let x = canvas.text(x, right.y, "■ ", Ink::new(palette.warn));
        canvas.text(x, right.y, "out, by month", Ink::new(palette.text));
        let chart = Area { y: right.y + 2, height: right.height - 2, ..right };
        chart::month_columns(canvas, chart, &money.months);
    }
}

fn account_items(screen: &Screen) -> Vec<Item<'_>> {
    let accounts = screen.data.money.accounts.iter();
    accounts
        .map(|account| {
            Item::row(RowId::Account(account.name.clone()), move |canvas, line| {
                paint_account(canvas, line, account);
            })
        })
        .collect()
}

fn paint_account(canvas: &mut Canvas<'_, '_>, line: Area, account: &AccountNow) {
    let palette = canvas.palette;
    let color = if account.balance < Decimal::ZERO { palette.warn } else { palette.bright };
    let end = canvas.right(line.right(), line.y, &account.currency, Ink::new(palette.muted)) - 1;
    let end = canvas.right(end, line.y, &amount_text(account.balance), Ink::new(color)) - 2;
    let x =
        canvas.text(line.x, line.y, &canvas.fit(&account.title, end - line.x), Ink::new(palette.text)) + 2;
    let kind = account.account_type.name();
    if x + canvas.width_of(kind) <= end && !account.title.to_lowercase().contains(kind) {
        canvas.text(x, line.y, kind, Ink::new(palette.muted).italic());
    }
}

fn paint_category(canvas: &mut Canvas<'_, '_>, line: Area, category: &CategoryNow, month_passed: f64) {
    let palette = canvas.palette;
    let name = capitalized(&category.category);
    let Some(budget) = category.budget else {
        let end =
            canvas.right(line.right(), line.y, &amount_text(category.spent), Ink::new(palette.text)) - 2;
        canvas.text(line.x, line.y, &canvas.fit(&name, end - line.x), Ink::new(palette.muted));
        return;
    };
    let share = plain(category.spent) / plain(budget);
    let color = match share {
        _ if category.is_over() => palette.warn,
        _ if share > month_passed + 0.1 => palette.warn,
        _ => palette.good,
    };
    let of = format!(" of {}", amount_text(budget));
    let end = canvas.right(line.right(), line.y, &of, Ink::new(palette.muted));
    let end = canvas.right(end, line.y, &amount_text(category.spent), Ink::new(color)) - 2;
    canvas.text(line.x, line.y, &canvas.fit(&name, end - line.x), Ink::new(palette.text));
    if line.height > 1 {
        let bar = Area::new(line.x, line.y + 1, line.width, 1);
        canvas.bar(bar, share, Some(month_passed), color);
    }
}

fn bill_items(screen: &Screen) -> Vec<Item<'_>> {
    let today = screen.data.today.day;
    let bills = screen.data.money.bills.iter();
    bills
        .map(|bill| {
            Item::row(RowId::Bill(bill.reference.clone()), move |canvas, line| {
                paint_bill(canvas, line, bill, days_between(today, bill.next));
            })
        })
        .collect()
}

fn paint_bill(canvas: &mut Canvas<'_, '_>, line: Area, bill: &Bill, days: i64) {
    let palette = canvas.palette;
    let color = if days <= 3 { palette.warn } else { palette.muted };
    canvas.text(line.x, line.y, &bill.next.strftime("%-d %b").to_string(), Ink::new(color));
    let amount = format!("{} {}", amount_text(bill.amount), bill.currency);
    let end = canvas.right(line.right(), line.y, &amount, Ink::new(palette.text)) - 2;
    let x = line.x + 8;
    let x = canvas.text(x, line.y, &canvas.fit(&bill.title, end - x), Ink::new(palette.text)) + 2;
    let every = every_text(bill.every);
    if x + canvas.width_of(every) <= end {
        canvas.text(x, line.y, every, Ink::new(palette.muted).italic());
    }
}

fn recent_items(screen: &Screen) -> Vec<Item<'_>> {
    let recent = screen.entries_of_money().into_iter();
    let tells_category = screen.money.category.is_none();
    recent
        .map(|transaction| {
            Item::row(RowId::Transaction(transaction.reference.clone()), move |canvas, line| {
                paint_transaction(canvas, line, transaction, tells_category);
            })
        })
        .collect()
}

fn paint_transaction(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    transaction: &Transaction,
    tells_category: bool,
) {
    let palette = canvas.palette;
    canvas.text(line.x, line.y, &transaction.day.strftime("%-d %b").to_string(), Ink::new(palette.muted));
    let (sign, color) = match transaction.transaction_type {
        TransactionType::Income => ("+", palette.good),
        TransactionType::Expense => ("", palette.text),
        TransactionType::Transfer => ("", palette.muted),
    };
    let amount = format!("{sign}{} {}", amount_text(transaction.amount), transaction.currency);
    let end = canvas.right(line.right(), line.y, &amount, Ink::new(color)) - 2;
    let x = line.x + 8;
    let x = canvas.text(x, line.y, &canvas.fit(&transaction.text, end - x), Ink::new(palette.text)) + 2;
    if let Some(category) = transaction.category.as_ref().filter(|_| tells_category)
        && x + canvas.width_of(category) <= end
    {
        canvas.text(x, line.y, category, Ink::new(palette.muted).italic());
    }
}

fn paint_one_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let money = &screen.data.money;
    let worth = format!("{} {}", amount_text(money.net_worth), money.currency);
    let is_low = area.height < 8;
    let inner = if is_low {
        Area::new(area.x + 2, area.y, area.width - 4, area.height)
    } else {
        panel(canvas, area, "Money", &worth, true)
    };
    let spent = format!("Spent in {}", screen.money_period_told());
    let mut items = Vec::new();
    for (title, rows) in [
        ("Accounts", account_items(screen)),
        (&spent, category_items(screen)),
        ("Coming payments", bill_items(screen)),
        ("Latest", recent_items(screen)),
    ] {
        if !rows.is_empty() {
            if !items.is_empty() {
                items.push(Item::Gap);
            }
            items.push(Item::Heading(title.to_owned()));
            items.extend(rows);
        }
    }
    items.extend(untracked_told(canvas, inner.width, screen).map(Item::Heading));
    items.extend(notes(screen));
    list::paint(canvas, inner, screen, &items);
}
