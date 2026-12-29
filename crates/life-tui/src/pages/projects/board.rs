use super::color_of_project;
use super::pieces::{Materials, paint_on};
use crate::board::{Board, Column, OnBoard, Place, date_told};
use crate::canvas::{Area, Canvas, Ink};
use crate::panel::{panel, wrapped};
use crate::screen::{Hit, RowId, Screen, counted};
use crate::theme::{Palette, Rgb};
use life_core::brief::{Brief, Line as BriefLine, Reader, Role};
use life_core::project::{Project, Stage};
use life_core::text::length_text;
use life_core::views::ProjectsView;

const CELLS_OF_A_BAR: usize = 8;
const ROOM_TO_JOIN: i32 = 40;
const INDENT: i32 = 2;
const LOW: i32 = 7;
const ROWS_OF_A_LONG_STEP: usize = 2;
const QUIET: f32 = 0.05;
const LIT: f32 = 0.24;
const BETWEEN: &str = "  ·  ";
const ROOM_FOR_THE_REST: i32 = 24;
const WIDEST_BRIEF: i32 = 110;

struct Fact {
    text: String,
    color: Rgb,
    is_bold: bool,
    hit: Option<OnBoard>,
}

struct Line {
    left: Vec<Fact>,
    right: Option<Fact>,
}

struct Facts {
    title: Fact,
    step: Option<Fact>,
    purpose: Option<Fact>,
    when: Option<Fact>,
    quiet: Option<Fact>,
    bar: Option<Fact>,
    time: Option<Fact>,
    goal: Option<Fact>,
}

pub(super) fn color_of(stage: Stage, palette: Palette) -> Rgb {
    match stage {
        Stage::Idea => palette.cool,
        Stage::Active => palette.accent,
        Stage::Waiting => palette.warn,
        Stage::Done => palette.good,
    }
}

fn fact(text: impl Into<String>, color: Rgb) -> Fact {
    Fact { text: text.into(), color, is_bold: false, hit: None }
}

fn bar_told(project: &Project) -> Option<String> {
    let (done, all) = (project.tasks_done, project.tasks_to_finish);
    let full = (done * CELLS_OF_A_BAR + all / 2).checked_div(all)?;
    let full = if done < all { full.min(CELLS_OF_A_BAR - 1) } else { full };
    let full = if done > 0 { full.max(1) } else { full };
    Some(format!("{}{}  {done} of {all}", "▰".repeat(full), "▱".repeat(CELLS_OF_A_BAR - full)))
}

fn in_rows(canvas: &Canvas<'_, '_>, fact: Option<Fact>, room: i32, most: usize) -> Vec<Fact> {
    let Some(fact) = fact else { return Vec::new() };
    if most < 2 || canvas.width_of(&fact.text) <= room {
        return vec![fact];
    }
    let parts = wrapped(canvas, &fact.text, room - INDENT);
    let last = most.min(parts.len()) - 1;
    let row = |at: usize| match at {
        0 if last > 0 => parts[0].clone(),
        at => format!("  {}", canvas.fit(&parts[at..].join(" "), room - INDENT)),
    };
    (0..=last).map(|at| Fact { text: row(at), hit: fact.hit.clone(), ..fact }).collect()
}

impl Facts {
    fn of(palette: Palette, screen: &Screen, project: &Project) -> Self {
        let today = screen.data.today.day;
        let stage = project.state.unwrap_or(Stage::Active);
        let is_open = matches!(stage, Stage::Idea | Stage::Active);
        let goal = |goal: &String| screen.data.today.goals.iter().find(|open| open.reference == *goal);
        let goal = project.goals.iter().find_map(goal);
        let step = match stage {
            Stage::Waiting => {
                project.waiting_for.as_ref().map(|reason| fact(format!("waits for {reason}"), palette.text))
            }
            Stage::Done => Some(match project.since {
                Some(since) => fact(format!("finished on {}", since.strftime("%-d %b")), palette.muted),
                None => fact("finished", palette.muted),
            }),
            _ if project.lacks_a_step() => Some(fact("no next step", palette.warn)),
            _ => screen.next_step_of(project).map(|step| fact(format!("→ {}", step.text), palette.text)),
        };
        let when = match stage {
            Stage::Waiting => project.asks_again(today).map(|asks| Fact {
                hit: Some(OnBoard::AskOn(project.list.clone())),
                ..fact(
                    asks,
                    if project.ask_on.is_some_and(|day| day <= today) {
                        palette.warn
                    } else {
                        palette.accent
                    },
                )
            }),
            Stage::Done => None,
            _ => project.nearest_date.map(|day| {
                fact(date_told(day, today), if day < today { palette.warn } else { palette.accent })
            }),
        };
        let purpose = project.purpose.as_ref().and_then(|purpose| purpose.lines().next());
        let quiet = project
            .is_quiet()
            .then(|| fact(format!("quiet {}", counted(project.quiet_days as usize, "day")), palette.warn));
        let time = match stage {
            Stage::Active if project.focus_minutes_this_week > 0 => {
                let told = length_text(project.focus_minutes_this_week);
                Some(fact(format!("{told} this week"), palette.muted))
            }
            Stage::Done => {
                let tasks = (project.tasks_done > 0).then(|| counted(project.tasks_done, "task"));
                let hours = (project.focus_minutes_in_all >= 60)
                    .then(|| length_text(project.focus_minutes_in_all / 60 * 60));
                let told: Vec<String> = tasks.into_iter().chain(hours).collect();
                (!told.is_empty()).then(|| fact(told.join(", "), palette.muted))
            }
            _ => None,
        };
        Self {
            title: Fact { is_bold: true, ..fact(project.title.clone(), palette.bright) },
            step,
            purpose: purpose
                .filter(|_| stage == Stage::Idea)
                .map(|purpose| fact(purpose.trim(), palette.muted)),
            when,
            quiet,
            bar: bar_told(project)
                .filter(|_| stage != Stage::Done && (is_open || project.tasks_done > 0))
                .map(|told| fact(told, if stage == Stage::Active { palette.good } else { palette.muted })),
            time,
            goal: goal
                .filter(|_| stage == Stage::Active)
                .map(|goal| fact(format!("for {}", goal.title), palette.muted)),
        }
    }

    fn lines(self, canvas: &Canvas<'_, '_>, shape: Shape, room: i32, rows_of_a_step: usize) -> Vec<Line> {
        let alone = |fact: Fact| Line { left: vec![fact], right: None };
        let Self { title, step, purpose, when, quiet, bar, time, goal } = self;
        match shape {
            Shape::Low => [Some(title), step.or(when)].into_iter().flatten().map(alone).collect(),
            Shape::Across => {
                let mut asides = [when.or(quiet), goal, time].into_iter().flatten();
                let own = [Some(title), step.or(purpose), bar];
                let mut lines: Vec<Line> = own
                    .into_iter()
                    .flatten()
                    .map(|left| Line { left: vec![left], right: asides.next() })
                    .collect();
                let Some(last) = lines.last_mut() else { return lines };
                last.left.extend(asides);
                lines
            }
            Shape::Narrow => {
                let step = in_rows(canvas, step.or(purpose), room, rows_of_a_step);
                let rest = [when, quiet, bar, time, goal].into_iter().flatten();
                std::iter::once(title).chain(step).chain(rest).map(alone).collect()
            }
            Shape::Joined => {
                let pair = |canvas: &Canvas<'_, '_>, facts: [Option<Fact>; 3]| -> Vec<Line> {
                    let mut lines: Vec<Line> = Vec::new();
                    let mut width = 0;
                    for fact in facts.into_iter().flatten() {
                        let own = canvas.width_of(&fact.text);
                        let joined = width + canvas.width_of(BETWEEN) + own;
                        match lines.last_mut().filter(|_| joined <= room) {
                            Some(line) => {
                                line.left.push(fact);
                                width = joined;
                            }
                            None => {
                                lines.push(alone(fact));
                                width = own;
                            }
                        }
                    }
                    lines
                };
                let mut lines = vec![alone(title)];
                let is_finished = bar.is_none() && when.is_none();
                let (beside, below) = if is_finished { (time, None) } else { (None, time) };
                let mut step = in_rows(canvas, step, room, rows_of_a_step);
                let last = if step.len() > 1 { None } else { step.pop() };
                lines.extend(step.into_iter().map(alone));
                lines.extend(pair(canvas, [last, when, quiet.or(beside)]));
                lines.extend(pair(canvas, [bar, below, None]));
                lines.extend(goal.or(purpose).map(alone));
                lines
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Low,
    Across,
    Narrow,
    Joined,
}

fn shape_of(board: &Board, cards: Area) -> Shape {
    match () {
        () if cards.height < LOW => Shape::Low,
        () if !board.is_wide && cards.width >= ROOM_TO_JOIN => Shape::Across,
        () if cards.width >= ROOM_TO_JOIN => Shape::Joined,
        () => Shape::Narrow,
    }
}

pub(super) fn paint_names(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen) -> i32 {
    let palette = canvas.palette;
    let shown = screen.tasks.views.projects();
    let mut end = line.right();
    for view in ProjectsView::ALL.into_iter().rev() {
        let name = format!(" {} ", view.name());
        end -= canvas.width_of(&name);
        let area = Area::new(end, line.y, canvas.width_of(&name), 1);
        let is_shown = view == shown;
        let paper = is_shown.then_some(palette.selection);
        let before = paper.and_then(|paper| {
            canvas.fill(area, paper);
            canvas.legible_on(Some(paper))
        });
        let ink = if is_shown { Ink::new(palette.accent).bold() } else { Ink::new(palette.muted) };
        canvas.text(end, line.y, &name, ink);
        if is_shown {
            canvas.legible_on(before);
        }
        screen.mark(area, Hit::OnBoard(OnBoard::Turn(view)));
    }
    end
}

fn lit(screen: &Screen, place: Place) -> bool {
    screen.board.carried.as_ref().is_some_and(|carried| carried.over == Some(place))
}

fn paint_title(canvas: &mut Canvas<'_, '_>, column: &Column, screen: &Screen) {
    let palette = canvas.palette;
    let line = column.title;
    let count = screen.data.projects.in_stage(Some(column.stage)).len();
    let ink = Ink::new(color_of(column.stage, palette)).bold();
    let end = canvas.text(line.x + 1, line.y, column.stage.title(), ink);
    if count > 0 {
        canvas.text(end + 1, line.y, &count.to_string(), Ink::new(palette.muted));
    }
    canvas.right(line.right() - 1, line.y, "+", Ink::new(palette.muted));
    screen.mark(Area::new(line.right() - 3, line.y, 3, 1), Hit::OnBoard(OnBoard::New(column.stage)));
    let rule = "─".repeat(line.width.max(0) as usize);
    canvas.text(line.x, line.y + 1, &rule, Ink::new(palette.base.mix(palette.muted, 0.45)));
}

fn paint_stage_names(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, shown: Stage) {
    let palette = canvas.palette;
    let told = |stage: Stage| {
        let count = screen.data.projects.in_stage(Some(stage)).len();
        let count = if count > 0 { format!(" {count}") } else { String::new() };
        format!(" {}{count} ", stage.title())
    };
    let whole: i32 = Stage::ALL.map(|stage| canvas.width_of(&told(stage))).iter().sum();
    let has_every_name = whole + 4 <= line.width;
    let mut x = line.x;
    for stage in Stage::ALL.into_iter().filter(|stage| has_every_name || *stage == shown) {
        let name = told(stage);
        let area = Area::new(x, line.y, canvas.width_of(&name), 1);
        let paper = match () {
            () if lit(screen, Place::In(stage)) => Some(palette.base.mix(palette.accent, 0.4)),
            () if stage == shown => Some(palette.selection),
            () => None,
        };
        let color = if stage == shown { color_of(stage, palette) } else { palette.muted };
        let ink = if stage == shown { Ink::new(color).bold() } else { Ink::new(color) };
        let title = format!(" {} ", stage.title());
        let count = name[title.len()..].trim_end();
        let asks = stage != shown && screen.has_something_to_look_at(stage);
        let before = paper.map(|paper| {
            canvas.fill(area, paper);
            canvas.legible_on(Some(paper))
        });
        canvas.text(x, line.y, &title, ink);
        let ink = if asks { Ink::new(palette.warn).bold() } else { ink };
        canvas.text(x + canvas.width_of(&title), line.y, count, ink);
        if let Some(before) = before {
            canvas.legible_on(before);
        }
        screen.mark(area, Hit::OnBoard(OnBoard::Name(stage)));
        x = area.right();
    }
    if x + 3 <= line.right() {
        canvas.text(x + 1, line.y, "+", Ink::new(palette.muted));
        screen.mark(Area::new(x, line.y, 3, 1), Hit::OnBoard(OnBoard::New(shown)));
    }
}

fn paint_fact(
    canvas: &mut Canvas<'_, '_>,
    (x, y): (i32, i32),
    fact: &Fact,
    room: i32,
    screen: &Screen,
) -> i32 {
    let ink = Ink::new(fact.color);
    let ink = if fact.is_bold { ink.bold() } else { ink };
    let end = canvas.text(x, y, &canvas.fit(&fact.text, room), ink);
    if let Some(hit) = &fact.hit {
        screen.mark(Area::new(x, y, end - x, 1), Hit::OnBoard(hit.clone()));
    }
    end
}

fn paint_card(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    materials: Materials,
    screen: &Screen,
    (project, lines): (&Project, &[Line]),
) {
    let palette = materials.palette;
    let id = RowId::Project(project.list.clone());
    let is_chosen = screen.is_selected(&id);
    let is_carried = screen.board.carried.as_ref().is_some_and(|carried| carried.list == project.list);
    let paper = match () {
        () if is_carried => materials.desk.mix(palette.raised, 0.5),
        () if is_chosen => palette.selection,
        () => palette.raised,
    };
    let color = color_of_project(palette, screen, &project.list);
    paint_on(canvas, paper, |canvas| {
        canvas.fill(area, paper);
        for y in area.y..area.bottom() {
            canvas.text(area.x, y, if is_chosen { "▌" } else { "┃" }, Ink::new(color));
        }
        let muted = palette.on_paper(paper).muted;
        for (y, line) in (area.y..area.bottom()).zip(lines) {
            let mut end = area.right() - 1;
            if let Some(right) = &line.right {
                let width = canvas.width_of(&right.text).min(area.width / 2);
                paint_fact(canvas, (end - width, y), right, width, screen);
                end -= width + 2;
            }
            let mut x = area.x + 2;
            for (at, fact) in line.left.iter().enumerate() {
                if at > 0 {
                    x = canvas.text(x, y, &canvas.fit(BETWEEN, end - x), Ink::new(muted));
                }
                if x < end {
                    x = paint_fact(canvas, (x, y), fact, end - x, screen);
                }
            }
        }
    });
    screen.mark_row(area, id);
}

fn paint_cards(
    canvas: &mut Canvas<'_, '_>,
    board: &Board,
    column: &Column,
    materials: Materials,
    screen: &Screen,
) {
    let palette = canvas.palette;
    let area = column.cards;
    if area.height < 1 {
        return;
    }
    let shape = shape_of(board, area);
    let (projects, older) = screen.cards_in(column.stage);
    let gap = i32::from(shape != Shape::Low);
    let lines_of = |canvas: &Canvas<'_, '_>, rows_of_a_step: usize| -> Vec<Vec<Line>> {
        let facts = projects.iter().map(|project| Facts::of(materials.palette, screen, project));
        facts.map(|facts| facts.lines(canvas, shape, area.width - 3, rows_of_a_step)).collect()
    };
    let has_foot = screen.has_older() && column.stage == Stage::Done;
    let room = area.height + gap - i32::from(has_foot);
    let mut cards = lines_of(canvas, 1);
    let mut spare = room - cards.iter().map(|lines| lines.len() as i32 + gap).sum::<i32>();
    for (card, full) in cards.iter_mut().zip(lines_of(canvas, ROWS_OF_A_LONG_STEP)) {
        let more = full.len() as i32 - card.len() as i32;
        if more <= spare {
            spare -= more;
            *card = full;
        }
    }
    let height_of = |at: usize| cards.get(at).map_or(1, |lines| lines.len() as i32 + gap);
    let chosen = screen.project().and_then(|own| projects.iter().position(|card| card.list == own.list));
    let shelves = &screen.board.shelves;
    let first = shelves.settled(&column.stage, cards.len(), chosen, room, height_of);
    let bottom = area.y + room - gap;
    let mut y = area.y;
    let mut painted = 0;
    for (project, lines) in projects.iter().zip(&cards).skip(first) {
        let mut own = Area::new(area.x, y, area.width, lines.len() as i32);
        if own.bottom() > bottom {
            if painted > 0 {
                break;
            }
            own.height = (bottom - own.y).max(1);
        }
        paint_card(canvas, own, materials, screen, (project, lines));
        painted += 1;
        y = own.bottom() + gap;
    }
    let muted = Ink::new(palette.muted);
    let ink_for = |hidden: &[&Project]| {
        let asks = hidden.iter().any(|project| screen.needs_a_look(project));
        if asks { Ink::new(palette.warn).bold() } else { muted }
    };
    if first > 0 {
        canvas.right(area.right(), area.y - 1, &format!(" ↑ {first}"), ink_for(&projects[..first]));
    }
    let hidden = &projects[first + painted..];
    if !hidden.is_empty() {
        let below = format!(" ↓ {}", hidden.len());
        canvas.right(area.right(), area.bottom() - 1, &below, ink_for(hidden));
    }
    if has_foot && y < area.bottom() {
        let told = if older > 0 { format!("{older} earlier") } else { "show fewer".to_owned() };
        let end = canvas.text(area.x + 2, y, &told, muted);
        let key = canvas.text(end + 2, y, "z", Ink::new(palette.accent).bold());
        screen.mark(Area::new(area.x, y, key - area.x, 1), Hit::OnBoard(OnBoard::Older));
    }
}

fn paint_others(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    if lit(screen, Place::OtherLists) {
        canvas.fill(line, canvas.palette.base.mix(palette.accent, LIT));
    }
    let others = screen.data.projects.in_stage(None);
    let names: Vec<String> = others
        .iter()
        .map(|list| {
            let title = canvas.fit(&list.title, ROOM_FOR_THE_REST);
            if list.open_tasks > 0 { format!("{title} {}", list.open_tasks) } else { title }
        })
        .collect();
    let chosen = screen.project().and_then(|own| others.iter().position(|list| list.list == own.list));
    let mut x = canvas.text(line.x + 1, line.y, "Other lists", muted) + 2;
    let widths: Vec<i32> = names.iter().map(|name| canvas.width_of(name) + 3).collect();
    let room = line.right() - x - ROOM_FOR_THE_REST / 2;
    let mut first = 0;
    while chosen.is_some_and(|at| first < at && (first..=at).map(|at| widths[at]).sum::<i32>() > room) {
        first += 1;
    }
    if first > 0 {
        x = canvas.text(x, line.y, &format!("‹ {first}"), muted) + 1;
    }
    for (at, (list, name)) in others.iter().zip(&names).enumerate().skip(first) {
        let is_last = at + 1 == others.len();
        let needed = widths[at] + if is_last { 0 } else { ROOM_FOR_THE_REST / 2 };
        if x + needed > line.right() && at > first {
            canvas.text(x, line.y, &format!("{} more ›", others.len() - at), muted);
            break;
        }
        let own = Area::new(x, line.y, widths[at].min(line.right() - x), 1);
        let is_chosen = chosen == Some(at);
        let color = color_of_project(palette, screen, &list.list);
        let paper = is_chosen.then_some(palette.selection);
        if let Some(paper) = paper {
            canvas.fill(own, paper);
            paint_on(canvas, paper, |canvas| {
                canvas.text(own.x, own.y, "▌", Ink::new(color));
                canvas.text(own.x + 1, own.y, name, Ink::new(palette.on_paper(paper).bright).bold());
            });
        } else {
            canvas.text(own.x + 1, own.y, &canvas.fit(name, own.width - 1), Ink::new(palette.text));
        }
        screen.mark_row(own, RowId::Project(list.list.clone()));
        x = own.right();
    }
    screen.mark(line, Hit::OnBoard(OnBoard::Others));
}

fn paint_first_words(canvas: &mut Canvas<'_, '_>, area: Area, has_others: bool) {
    let palette = canvas.palette;
    let (text, muted) = (Ink::new(palette.text), Ink::new(palette.muted));
    let lines: &[(&str, Ink)] = &[
        ("Nothing is on the board yet.", text),
        ("Press a and type  project Website", muted),
        ("or press > on a list below, or drag it into a column.", muted),
    ];
    let shown = if has_others { lines } else { &lines[..2] };
    for (y, (line, ink)) in (area.y..area.bottom()).zip(shown) {
        canvas.hint(area.x, y, &canvas.fit(line, area.width), *ink);
    }
}

pub(super) fn paint(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen) {
    let materials = Materials::of(canvas.palette);
    let ground = Area::new(0, body.y, body.right() + body.x, body.height);
    canvas.fill(ground, materials.desk);
    let edge = "▀".repeat(ground.width.max(0) as usize);
    canvas.text(0, ground.bottom(), &edge, Ink::new(materials.edge));
    paint_on(canvas, materials.desk, |canvas| paint_board(canvas, body, materials, screen));
}

fn paint_board(canvas: &mut Canvas<'_, '_>, body: Area, materials: Materials, screen: &Screen) {
    let palette = canvas.palette;
    let board = Board::of(body, screen);
    let end = paint_names(canvas, board.header, screen);
    let before_names = Area { width: end - board.header.x - 1, ..board.header };
    let limit = screen.too_many_active();
    let mut told = before_names;
    if !board.is_wide {
        paint_stage_names(canvas, before_names, screen, screen.shown_stage());
        told = Area { y: body.y + 1, width: body.width, ..before_names };
    }
    if let Some(limit) = limit {
        canvas.text(told.x + 1, told.y, &canvas.fit(&limit, told.width - 8), Ink::new(palette.text));
    }
    let shown = &screen.board.shelves.shown;
    shown.borrow_mut().clear();
    for column in &board.columns {
        let whole = column.whole();
        if board.is_wide {
            let tint = if lit(screen, Place::In(column.stage)) { LIT } else { QUIET };
            let paper = materials.desk.mix(color_of(column.stage, materials.palette), tint);
            canvas.fill(whole, paper);
            paint_on(canvas, paper, |canvas| {
                paint_title(canvas, column, screen);
                paint_cards(canvas, &board, column, materials, screen);
            });
        } else {
            paint_cards(canvas, &board, column, materials, screen);
        }
        screen.mark(whole, Hit::OnBoard(OnBoard::Column(column.stage)));
        shown.borrow_mut().push((column.stage, whole));
    }
    if !screen.has_cards()
        && let Some(cards) = board.columns.first().map(|column| column.cards)
    {
        let from = cards.y + if cards.height > 8 { 2 } else { 0 };
        let words = Area::new(body.x + 1, from, body.width - 2, cards.bottom() - from);
        paint_first_words(canvas, words, board.others.is_some());
    }
    if let Some(others) = board.others {
        paint_others(canvas, others, screen);
    }
}

pub(super) fn paint_brief(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, project: &Project) {
    paint_on(canvas, canvas.palette.raised, |canvas| paint_sheet(canvas, area, screen, project));
}

fn paint_sheet(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, project: &Project) {
    let palette = canvas.palette;
    let stage = project.state.map_or("not on the board", Stage::title);
    let width = area.width.min(WIDEST_BRIEF);
    let sheet = Area::new(area.x + (area.width - width) / 2, area.y, width, area.height);
    let inner = panel(canvas, sheet, &project.title, stage, true);
    let brief = Brief::of(&screen.data, project, false).lines(Reader::Person);
    let mut lines: Vec<(String, Ink, i32)> = Vec::new();
    for BriefLine { role, depth, text } in brief {
        let ink = match role {
            Role::Title | Role::Heading => Ink::new(palette.accent).bold(),
            Role::Purpose => Ink::new(palette.bright),
            Role::Item | Role::Blank => Ink::new(palette.text),
            Role::State | Role::Details | Role::Hint => Ink::new(palette.muted),
        };
        let marker = if role == Role::Item { "- " } else { "" };
        let (indent, hang) = (depth as i32 * 2, canvas.width_of(marker));
        let parts = wrapped(canvas, &text, (inner.width - indent - hang).max(1));
        if parts.is_empty() {
            lines.push((String::new(), ink, 0));
        }
        for (at, part) in parts.into_iter().enumerate() {
            match at {
                0 => lines.push((format!("{marker}{part}"), ink, indent)),
                _ => lines.push((part, ink, indent + hang)),
            }
        }
    }
    let most = (lines.len() as i32 - inner.height).max(0);
    let from = screen.board.scrolled.get().clamp(0, most);
    screen.board.scrolled.set(from);
    for (y, (text, ink, indent)) in (inner.y..inner.bottom()).zip(lines.iter().skip(from as usize)) {
        canvas.text(inner.x + indent, y, text, *ink);
    }
    if from < most {
        let below = format!(" ↓ {}", most - from);
        canvas.right(inner.right(), inner.bottom() - 1, &below, Ink::new(palette.muted));
    }
    screen.mark(sheet, Hit::OnBoard(OnBoard::Brief));
}
