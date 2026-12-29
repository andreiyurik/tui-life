use super::stacked;
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::keys::Act;
use crate::list::{self, Item};
use crate::panel::{big_number, compact, panel, wrapped};
use crate::river::{self, EIGHTHS, OnMoney, Part, Stream, settle};
use crate::screen::{Hit, RowId, Screen};
use crate::theme::{Palette, Rgb};
use jiff::ToSpan;
use life_core::money::{
    AccountNow, Bill, CategoryNow, River, Transaction, TransactionType, amount_text, capitalized, plain,
};
use life_core::need::every_text;
use life_core::series::days_between;
use life_core::text::signed_amount;
use rust_decimal::Decimal;

const WIDE_FROM: i32 = 114;
const HIGH_FROM: i32 = 34;
const SMALL_FROM: (i32, i32) = (66, 17);
const HEADER: i32 = 2;
const ROWS_OF_THE_REST: i32 = 5;
const GAP: f32 = 8.0;

struct Shape {
    is_wide: bool,
    river: Area,
    sources: Area,
    trunk: (i32, i32),
    ends: Area,
    thick: f32,
}

impl Shape {
    fn of(area: Area, widest_source: i32) -> Option<Self> {
        let is_wide = area.width >= WIDE_FROM && area.height >= HIGH_FROM;
        if !is_wide && (area.width < SMALL_FROM.0 || area.height < SMALL_FROM.1) {
            return None;
        }
        let y = area.y + HEADER;
        let (names, ends, rows) = if is_wide {
            (14, (area.width * 32 / 100).clamp(38, 54), (area.height / 2).clamp(18, 24))
        } else {
            (
                widest_source.clamp(8, area.width / 6) + 1,
                (area.width * 42 / 100).clamp(28, 44),
                if area.height >= 24 { 10 } else { 8 },
            )
        };
        let ends = Area::new(area.right() - ends, y, ends, rows);
        let from = area.x + names;
        let river = Area::new(from, y, ends.x - if is_wide { 2 } else { 3 } - from, rows);
        let at = |share: i32| river.x + river.width * share / 100;
        Some(Self {
            is_wide,
            river,
            sources: Area::new(area.x, y, names - 1, rows),
            trunk: (at(35), at(59)),
            ends,
            thick: (rows * EIGHTHS) as f32 * if is_wide { 0.61 } else { 0.66 },
        })
    }

    fn height(&self) -> f32 {
        (self.river.height * EIGHTHS) as f32
    }

    fn top(&self) -> f32 {
        ((self.height() - self.thick) / 2.0).floor()
    }
}

struct Tones {
    source: Rgb,
    trunk: Rgb,
    out: Rgb,
    over: Rgb,
    stays: Rgb,
    accounts: Rgb,
}

impl Tones {
    fn of_month(palette: Palette, river: &River) -> Self {
        let tones = Self::of(palette);
        if river.income.is_zero() { Self { trunk: tones.accounts, ..tones } } else { tones }
    }

    fn of(palette: Palette) -> Self {
        let on = |color: Rgb, dark: f32, light: f32| {
            palette.base.mix(color, if palette.is_dark() { dark } else { light })
        };
        let trunk = on(palette.good, 0.72, 0.62);
        Self {
            source: on(palette.good, 0.42, 0.36),
            trunk,
            out: on(palette.warn, 0.62, 0.60),
            over: palette.base.mix(palette.lists[1], 0.88),
            stays: trunk.mix(palette.good, 0.55),
            accounts: on(palette.muted, 0.62, 0.52),
        }
    }
}

struct Inflow {
    name: String,
    amount: Decimal,
    is_from_accounts: bool,
    hit: Option<Hit>,
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let before = canvas.legible_on(Some(canvas.palette.base));
    let is_empty = screen.data.money.transactions.is_empty() && screen.rows().is_empty();
    let sources = screen.river().map(|river| &river.sources[..]).unwrap_or_default();
    let widest_source = sources.iter().map(|source| canvas.width_of(&source.name)).max().unwrap_or_default();
    match Shape::of(area, widest_source) {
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
                () if shape.is_wide => paint_three_lists(canvas, below, &shape, screen),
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
    let (third, two_thirds) = (area.x + area.width / 3, area.x + area.width * 2 / 3);
    let stream =
        |columns, start, end, colors| Stream { columns, start, end, colors, turns_by: 1.0, hit: None };
    let middle = height * 0.42;
    let streams = [
        stream((area.x, third), (top, bottom), (top, bottom), (base, pale)),
        stream((third, two_thirds), (top, bottom), (top, bottom), (pale, pale)),
        stream((two_thirds, area.right()), (top, middle), (0.0, height * 0.2), (pale, base)),
        stream((two_thirds, area.right()), (middle, bottom), (height * 0.5, height), (pale, base)),
    ];
    river::paint(canvas, screen, area, &streams);
}

fn paint_header(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, is_wide: bool) {
    const MONTHS_NAMED: i32 = 6;
    let palette = canvas.palette;
    let (month, this_month) = (screen.money_month(), screen.this_month());
    let y = area.y;
    let (muted, faint) = (Ink::new(palette.muted), Ink::new(palette.faint));
    let mut x = area.x;
    let has_earlier = month > screen.first_money_month();
    canvas.text(x, y, "‹", if has_earlier { muted } else { faint });
    if has_earlier {
        canvas.press(Area::new(x - 1, y, 3, 1), Act::PreviousPeriod);
    }
    let is_this_year = month.year() == this_month.year();
    let name = month.strftime(if is_this_year { "%B" } else { "%B %Y" }).to_string();
    x = canvas.text(x + 2, y, &name, Ink::new(palette.bright).bold()) + 1;
    let has_later = month < this_month;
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
            let is_shown = one == month;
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
    if let Some((currency, text)) = screen.river().and_then(uncounted_told).filter(|_| !is_wide) {
        let text = canvas.fit(&text, area.right() - x - 2);
        let start = canvas.right(area.right(), y, &text, Ink::new(palette.warn));
        let place = Area::new(start, y, area.right() - start, 1);
        screen.mark(place, Hit::OnMoney(OnMoney::Rate(currency)));
    } else if let Some(left) = money.budget_left_per_day.filter(|_| !has_later) {
        let left = if left >= Decimal::TEN { left.floor() } else { left };
        let text = format!("{} a day left in budgets", amount_text(left));
        if x + 2 + canvas.width_of(&text) <= area.right() {
            canvas.right(area.right(), y, &text, muted);
        }
    }
}

fn inflows(screen: &Screen, river: &River, most: usize) -> Vec<Inflow> {
    let from_accounts = river.from_accounts();
    let is_short = !from_accounts.is_zero();
    let room = most - usize::from(is_short);
    let newest = |name: &str| screen.entry_of_source(&name.to_lowercase()).map(Hit::Row);
    let named = if river.sources.len() > room { room.saturating_sub(1) } else { river.sources.len() };
    let (own, joined) = river.sources.split_at(named);
    let mut flows: Vec<Inflow> = own
        .iter()
        .map(|source| Inflow {
            name: source.name.clone(),
            amount: source.amount,
            is_from_accounts: false,
            hit: newest(&source.name),
        })
        .collect();
    if let Some(first) = joined.first() {
        flows.push(Inflow {
            name: format!("{} more", joined.len()),
            amount: joined.iter().map(|source| source.amount).sum(),
            is_from_accounts: false,
            hit: newest(&first.name),
        });
    }
    if is_short {
        flows.push(Inflow {
            name: "From accounts".to_owned(),
            amount: from_accounts,
            is_from_accounts: true,
            hit: Some(Hit::OnMoney(OnMoney::Part(Part::Accounts))),
        });
    }
    flows
}

fn paint_river(canvas: &mut Canvas<'_, '_>, shape: &Shape, screen: &Screen) {
    let palette = canvas.palette;
    let empty = River::default();
    let river = screen.river().unwrap_or(&empty);
    let tones = Tones::of_month(palette, river);
    if river.is_dry() {
        paint_pale_river(canvas, screen, shape.river);
        let words = if shape.is_wide { "Nothing came in or went out" } else { "Nothing yet" };
        let ink = Ink::new(palette.text);
        let middle = shape.river.y + shape.river.height / 2;
        if let Some((currency, told)) = uncounted_told(river) {
            canvas.centered(shape.river, middle, &canvas.fit(&told, shape.river.width), ink);
            let place = Area { y: middle, height: 1, ..shape.river };
            screen.mark(place, Hit::OnMoney(OnMoney::Rate(currency)));
        } else {
            canvas.centered(shape.river, middle, words, ink);
        }
        paint_category_list(canvas, shape, screen, river, false);
        return;
    }
    let total = river.income.max(river.spent);
    let per = shape.thick / plain(total) as f32;
    let width = |amount: Decimal| (plain(amount) as f32 * per).max(1.0);
    let mut streams = Vec::new();
    paint_sources(
        canvas,
        shape,
        &tones,
        screen,
        &inflows(screen, river, if shape.is_wide { 4 } else { 2 }),
        &width,
        &mut streams,
    );
    let trunk = (shape.top(), shape.top() + shape.thick);
    streams.push(Stream {
        columns: shape.trunk,
        start: trunk,
        end: trunk,
        colors: (tones.trunk, tones.trunk),
        turns_by: 1.0,
        hit: None,
    });
    let stays = river.stays();
    let stays_from = if stays.is_zero() {
        shape.height()
    } else {
        let size = width(stays);
        let centre = shape.height() - (ROWS_OF_THE_REST * EIGHTHS / 2) as f32;
        let from = (centre - size / 2.0).min(shape.height() - size);
        let start = trunk.1 - size;
        streams.push(Stream {
            columns: (shape.trunk.1, shape.river.right()),
            start: (start, trunk.1),
            end: (from, from + size),
            colors: (tones.trunk, tones.stays),
            turns_by: 1.0,
            hit: Some(Hit::OnMoney(OnMoney::Part(Part::Accounts))),
        });
        from - GAP
    };
    let spent = Spent { trunk: trunk.0, until: stays_from.max(EIGHTHS as f32), per };
    paint_spending(canvas, shape, &tones, screen, river, &spent, &mut streams);
    river::paint(canvas, screen, shape.river, &streams);
    paint_trunk_words(canvas, shape, &tones, river);
    paint_rest(canvas, shape, screen, river);
}

fn paint_trunk_words(canvas: &mut Canvas<'_, '_>, shape: &Shape, tones: &Tones, river: &River) {
    let is_short = river.spent > river.income;
    let amount = river.income.max(river.spent);
    let words = if is_short { "went out" } else { "came in" };
    let place = Area::new(shape.trunk.0, shape.river.y, shape.trunk.1 - shape.trunk.0, shape.river.height);
    let amount = fitting_amount(canvas, amount, place.width);
    let is_cut = canvas.width_of(words) > place.width;
    let words = if is_cut { words.rsplit(' ').next().unwrap_or(words) } else { words };
    let y = place.y + place.height / 2 - 1;
    let ink = Ink::new(canvas.palette.on(tones.trunk));
    let before = canvas.legible_on(Some(tones.trunk));
    canvas.centered(place, y, &amount, ink.bold());
    canvas.centered(place, y + 1, words, ink);
    canvas.legible_on(before);
}

fn paint_sources(
    canvas: &mut Canvas<'_, '_>,
    shape: &Shape,
    tones: &Tones,
    screen: &Screen,
    flows: &[Inflow],
    width: &impl Fn(Decimal) -> f32,
    streams: &mut Vec<Stream>,
) {
    let palette = canvas.palette;
    let count = flows.len() as f32;
    let between = ((shape.height() - shape.thick) / count).min(24.0);
    let mut start = (shape.height() - shape.thick - between * (count - 1.0)) / 2.0;
    let mut end = shape.top();
    let mut centres = Vec::new();
    for flow in flows {
        let size = width(flow.amount);
        centres.push(start + size / 2.0);
        let color = if flow.is_from_accounts { tones.accounts } else { tones.source };
        streams.push(Stream {
            columns: (shape.river.x, shape.trunk.0),
            start: (start, start + size),
            end: (end, end + size),
            colors: (color, tones.trunk),
            turns_by: 1.0,
            hit: flow.hit.clone(),
        });
        start += size + between;
        end += size;
    }
    let label = (2 * EIGHTHS) as f32;
    let rows = settle(&vec![label; flows.len()], &centres, (0.0, shape.height()), 0.0);
    for (flow, row) in flows.iter().zip(rows) {
        let y = shape.sources.y + (row / EIGHTHS as f32).round() as i32;
        let place = Area::new(shape.sources.x, y, shape.sources.width, 2);
        let name = if canvas.width_of(&flow.name) > place.width && flow.is_from_accounts {
            "Accounts"
        } else {
            flow.name.as_str()
        };
        canvas.text(place.x, y, &canvas.fit(name, place.width), Ink::new(palette.text));
        let color = if flow.is_from_accounts { palette.text } else { palette.good };
        let amount = fitting_amount(canvas, flow.amount, place.width);
        canvas.text(place.x, y + 1, &amount, Ink::new(color).bold());
        if let Some(hit) = &flow.hit {
            screen.mark(place, hit.clone());
        }
    }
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

struct Block {
    top: i32,
    height: i32,
}

struct Blocks {
    own: Vec<Block>,
    rest: Option<i32>,
}

impl Blocks {
    fn within(room: i32, categories: &[CategoryNow]) -> Self {
        let height = |category: &CategoryNow| if category.budget.is_some() { 2 } else { 1 };
        let total: i32 = categories.iter().map(height).sum();
        let gap = i32::from(total + categories.len() as i32 - 1 <= room);
        let free = if total <= room { room } else { room - 1 };
        let mut own = Vec::new();
        let mut top = 0;
        for category in categories {
            if top + height(category) > free {
                break;
            }
            own.push(Block { top, height: height(category) });
            top += height(category) + gap;
        }
        let rest = (own.len() < categories.len()).then_some(top);
        Self { own, rest }
    }
}

struct Spent {
    trunk: f32,
    until: f32,
    per: f32,
}

impl Spent {
    fn width(&self, amount: Decimal) -> f32 {
        (plain(amount) as f32 * self.per).max(1.0)
    }
}

fn tone_of(palette: Palette, tones: &Tones, category: &CategoryNow, is_chosen: bool) -> Rgb {
    let tone = if category.is_over() { tones.over } else { tones.out };
    match () {
        () if !is_chosen => tone,
        () if category.is_over() && !palette.is_dark() => palette.lists[1],
        () => tone.mix(palette.bright, 0.35),
    }
}

fn is_chosen(screen: &Screen, category: &CategoryNow) -> bool {
    screen.money.category.as_ref() == Some(&category.category)
        || screen.is_selected(&RowId::Budget(category.category.clone()))
}

fn paint_spending(
    canvas: &mut Canvas<'_, '_>,
    shape: &Shape,
    tones: &Tones,
    screen: &Screen,
    river: &River,
    spent: &Spent,
    streams: &mut Vec<Stream>,
) {
    let palette = canvas.palette;
    let categories = &river.categories;
    let blocks_of = Blocks::within(shape.ends.height - ROWS_OF_THE_REST, categories);
    let own = blocks_of.own.len();
    let is_hidden_chosen = categories[own..].iter().any(|category| is_chosen(screen, category));
    let out = (shape.trunk.1, shape.river.right());
    if !shape.is_wide || is_hidden_chosen {
        let size = spent.width(river.spent);
        let rows = paint_category_list(canvas, shape, screen, river, true);
        let centre = (rows * EIGHTHS) as f32 / 2.0;
        let mut end = settle(&[size], &[centre], (0.0, spent.until), 0.0)[0].max(0.0);
        let mut start = spent.trunk;
        let mut lit = None;
        for category in categories.iter().filter(|one| one.spent > Decimal::ZERO) {
            let size = spent.width(category.spent);
            let is_lit = is_chosen(screen, category);
            let row = EIGHTHS as f32;
            let whole_rows = ((end / row).floor() * row, ((end + size) / row).ceil() * row);
            let stream = Stream {
                columns: out,
                start: (start, start + size),
                end: if is_lit { whole_rows } else { (end, end + size) },
                colors: (tones.trunk, tone_of(palette, tones, category, is_lit)),
                turns_by: 1.5,
                hit: Some(Hit::Row(RowId::Budget(category.category.clone()))),
            };
            if is_lit {
                lit = Some(stream)
            } else {
                streams.push(stream)
            }
            start += size;
            end += size;
        }
        streams.extend(lit);
        return;
    }
    let mut blocks: Vec<(Decimal, Rgb, Hit)> = Vec::new();
    let mut centres = Vec::new();
    let passed = month_passed(screen);
    for (category, block) in categories.iter().zip(&blocks_of.own) {
        let id = RowId::Budget(category.category.clone());
        let place = Area::new(shape.ends.x, shape.ends.y + block.top, shape.ends.width, block.height);
        let around = Area::new(place.x - 1, place.y, place.width + 2, place.height);
        centres.push(((2 * block.top + block.height) * EIGHTHS) as f32 / 2.0);
        let is_selected = screen.is_selected(&id);
        let paper = if is_selected { palette.selection } else { palette.base };
        if is_selected {
            canvas.fill(around, paper);
        }
        let before = canvas.legible_on(Some(paper));
        paint_category(canvas, place, category, passed);
        canvas.legible_on(before);
        screen.mark_row(around, id.clone());
        let tone = tone_of(palette, tones, category, is_chosen(screen, category));
        blocks.push((category.spent, tone, Hit::Row(id)));
    }
    if let Some((first, top)) = categories.get(own).zip(blocks_of.rest) {
        let rest = &categories[own..];
        let sum: Decimal = rest.iter().map(|category| category.spent).sum();
        let hit = Hit::Row(RowId::Budget(first.category.clone()));
        let y = shape.ends.y + top;
        centres.push(((2 * top + 1) * EIGHTHS) as f32 / 2.0);
        let place = Area::new(shape.ends.x, y, shape.ends.width, 1);
        let end = canvas.right(place.right(), y, &amount_text(sum), Ink::new(palette.text)) - 2;
        let x = canvas.text(place.x, y, &format!("{} more", rest.len()), Ink::new(palette.accent));
        let names: Vec<String> = rest.iter().map(|category| capitalized(&category.category)).collect();
        if end - x > 8 {
            let names = canvas.fit(&names.join(", "), end - x - 2);
            canvas.text(x + 2, y, &names, Ink::new(palette.muted));
        }
        screen.mark(place, hit.clone());
        blocks.push((sum, tones.out, hit));
    }
    let sizes: Vec<f32> = blocks.iter().map(|(amount, ..)| spent.width(*amount)).collect();
    let ends = settle(&sizes, &centres, (0.0, spent.until), GAP);
    let mut start = spent.trunk;
    for (((amount, tone, hit), size), end) in blocks.into_iter().zip(sizes).zip(ends) {
        if amount <= Decimal::ZERO {
            continue;
        }
        streams.push(Stream {
            columns: out,
            start: (start, start + size),
            end: (end, end + size),
            colors: (tones.trunk, tone),
            turns_by: 1.5,
            hit: Some(hit),
        });
        start += size;
    }
}

fn month_passed(screen: &Screen) -> f64 {
    if screen.money.month.is_some() { 1.0 } else { screen.data.money.month_passed }
}

fn category_items(screen: &Screen) -> Vec<Item<'_>> {
    let passed = month_passed(screen);
    let categories = screen.river().map(|river| &river.categories[..]).unwrap_or_default();
    let rows = categories.iter().map(|category| {
        Item::row(RowId::Budget(category.category.clone()), move |canvas, line| {
            paint_category(canvas, line, category, passed);
        })
    });
    rows.collect()
}

fn paint_category_list(
    canvas: &mut Canvas<'_, '_>,
    shape: &Shape,
    screen: &Screen,
    river: &River,
    has_marks: bool,
) -> i32 {
    let palette = canvas.palette;
    let below = if shape.is_wide { ROWS_OF_THE_REST } else { 3 };
    let ends = Area { height: shape.ends.height - below, ..shape.ends };
    let mut items = category_items(screen);
    let place = Area { width: ends.width - if shape.is_wide { 0 } else { 1 }, ..ends };
    if items.is_empty() {
        let hint = "a  budget food 400 usd";
        items.push(Item::block(1, move |canvas, line| {
            let place = Area { width: canvas.width_of(hint).min(line.width), ..line };
            canvas.text(line.x, line.y, &canvas.fit(hint, line.width), Ink::new(canvas.palette.muted));
            screen.mark(place, Hit::OnMoney(OnMoney::Type("budget ")));
        }));
    }
    let rows = list::height(&items).min(ends.height);
    if has_marks {
        let tones = Tones::of(palette);
        let shows_all = river.categories.len() as i32 <= rows;
        for (y, category) in (ends.y..ends.y + rows).zip(&river.categories) {
            let color = if shows_all && category.is_over() { tones.over } else { tones.out };
            canvas.text(ends.x - 2, y, "▏", Ink::new(color));
        }
    }
    list::paint(canvas, place, screen, &items);
    rows
}

fn paint_rest(canvas: &mut Canvas<'_, '_>, shape: &Shape, screen: &Screen, river: &River) {
    let palette = canvas.palette;
    let money = &screen.data.money;
    let ends = shape.ends;
    let is_short = river.spent > river.income;
    let amount = if is_short { river.from_accounts() } else { river.stays() };
    let word = if is_short { "from your accounts" } else { "stays" };
    let color = if is_short { palette.warn } else { palette.good };
    if !shape.is_wide {
        let y = ends.bottom() - 2;
        let text = format!("{} {}", amount_text(amount), money.currency);
        let x = canvas.text(ends.x, y, &text, Ink::new(color).bold());
        let words = if x + 1 + canvas.width_of(word) <= ends.right() { word } else { "over" };
        let x = canvas.text(x + 1, y, words, Ink::new(palette.text));
        screen.mark(Area::new(ends.x, y, x - ends.x, 1), Hit::OnMoney(OnMoney::Part(Part::Accounts)));
        let today = if screen.money.month.is_some() { " today" } else { "" };
        let worth = canvas.fit(&format!("{} net worth{today}", amount_text(money.net_worth)), ends.width);
        let x = canvas.text(ends.x, y + 1, &worth, Ink::new(palette.muted));
        screen.mark(Area::new(ends.x, y + 1, x - ends.x, 1), Hit::OnMoney(OnMoney::NetWorth));
        return;
    }
    let y = ends.bottom() - ROWS_OF_THE_REST + 1;
    let number = big_amount(amount, ends.width - canvas.width_of(word) - 2);
    let to = palette.bright.mix(color, 0.5);
    let after = big_number(canvas, ends.x, y, &number, palette.bright, to) + 2;
    let told = match is_short {
        true => format!("{}, more out than in", money.currency),
        false => format!("{}, {} of it", money.currency, percent_of(amount, river.income)),
    };
    let room = ends.right() - after;
    canvas.text(after, y + 1, &canvas.fit(word, room), Ink::new(color).bold());
    let told = if canvas.width_of(&told) <= room { told } else { money.currency.clone() };
    canvas.text(after, y + 2, &canvas.fit(&told, room), Ink::new(palette.muted));
    screen.mark(Area::new(ends.x, y, ends.width, 3), Hit::OnMoney(OnMoney::Part(Part::Accounts)));
    if let Some((currency, told)) = uncounted_told(river) {
        let end = canvas.text(ends.x, y + 3, &canvas.fit(&told, ends.width), Ink::new(palette.warn));
        screen.mark(Area::new(ends.x, y + 3, end - ends.x, 1), Hit::OnMoney(OnMoney::Rate(currency)));
    }
}

fn big_amount(amount: Decimal, room: i32) -> String {
    let whole = amount_text(amount);
    let width = crate::bigtext::render(&whole).map(|rows| rows[0].chars().count() as i32);
    if width.is_some_and(|width| width <= room) { whole } else { compact(amount) }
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
    let month = screen.money_month().strftime("%B").to_string();
    match &screen.money.category {
        Some(category) => format!("{} in {month}", capitalized(category)),
        None if screen.money.month.is_some() => format!("Written in {month}"),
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
        let is_filtered = screen.money.category.is_some() || screen.money.month.is_some();
        let hint = match part {
            Part::Latest if is_filtered => "Nothing written",
            _ => part.how_to_add(),
        };
        items.push(Item::Heading(hint.to_owned()));
    }
    items
}

fn paint_three_lists(canvas: &mut Canvas<'_, '_>, area: Area, shape: &Shape, screen: &Screen) {
    const BETWEEN: i32 = 5;
    const NET_WORTH_ROWS: i32 = 5;
    let left = shape.ends.x - BETWEEN - area.x;
    let half = (left - BETWEEN + 1) / 2;
    let column = |x: i32, width: i32| Area::new(x, area.y, width, area.height);
    let latest = column(area.x, half);
    let payments = column(area.x + half + BETWEEN - 1, half);
    let accounts = column(shape.ends.x, shape.ends.width);
    let is_active = |part: Part| screen.is_pane_active(|id| part.holds(id));
    let list_of = |column: Area| Area { y: column.y + 2, height: column.height - 2, ..column };

    paint_title(canvas, latest, &latest_title(screen), "", is_active(Part::Latest));
    if screen.money.category.is_some() {
        paint_all_button(canvas, latest.right(), latest.y, screen);
    }
    list::paint(canvas, list_of(latest), screen, &items_of(screen, Part::Latest));

    let is_earlier = screen.money.month.is_some();
    let aside = if is_earlier { "from today" } else { "Space: paid" };
    paint_title(canvas, payments, Part::Payments.title(), aside, is_active(Part::Payments));
    list::paint(canvas, list_of(payments), screen, &items_of(screen, Part::Payments));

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
    if money.untracked <= Decimal::ZERO || screen.money.month.is_some() {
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
    const EIGHTH_BLOCKS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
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
            canvas.cell(area.x + x, area.y + 1 + row, EIGHTH_BLOCKS[inside as usize], color, palette.base);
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
        let ink = if is_shown { Ink::new(palette.accent).bold() } else { Ink::new(palette.muted) };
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
    list::paint(canvas, list, screen, &items);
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
    recent
        .map(|transaction| {
            Item::row(RowId::Transaction(transaction.reference.clone()), move |canvas, line| {
                paint_transaction(canvas, line, transaction);
            })
        })
        .collect()
}

fn paint_transaction(canvas: &mut Canvas<'_, '_>, line: Area, transaction: &Transaction) {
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
    if let Some(category) = &transaction.category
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
    let spent = screen.money_month().strftime("Spent in %B").to_string();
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
