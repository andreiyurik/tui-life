use crate::theme::Rgb;

pub const EIGHTHS: i32 = 8;
pub const THINNEST: i32 = 2;
const LEAST_AIR: i32 = 3;

pub type Span = (i32, i32);

#[derive(Clone, Copy, Debug)]
pub struct Weight {
    pub share: f32,
    pub least_rows: i32,
    pub stands_apart: bool,
}

impl Weight {
    fn size(&self, whole: f32) -> i32 {
        if self.share > 0.0 { ((self.share * whole).round() as i32).max(THINNEST) } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block {
    pub row: i32,
    pub rows: i32,
    pub top: i32,
    pub size: i32,
}

impl Block {
    pub fn span(&self) -> Span {
        (self.top, self.top + self.size)
    }

    pub fn filled_rows(&self) -> i32 {
        rows_for((self.size - THINNEST).max(1))
    }

    pub fn middle_row(&self) -> i32 {
        self.row + (self.filled_rows() - 1) / 2
    }
}

fn rows_for(eighths: i32) -> i32 {
    (eighths + EIGHTHS - 1).div_euclid(EIGHTHS)
}

fn next_row(eighth: i32) -> i32 {
    rows_for(eighth) * EIGHTHS
}

fn rows_needed(weights: &[Weight], whole: f32) -> Vec<i32> {
    let rows = weights.iter().enumerate().map(|(index, weight)| {
        let size = weight.size(whole);
        let rows = weight.least_rows.max(rows_for(size));
        let Some(after) = weights.get(index + 1) else { return rows };
        let next = after.size(whole);
        let below = if size >= EIGHTHS { rows * EIGHTHS - size } else { 0 };
        let above_next = if next < EIGHTHS { EIGHTHS - next } else { 0 };
        let is_tight = size > 0 && next > 0 && below + above_next < LEAST_AIR;
        let is_beside = after.stands_apart && next >= EIGHTHS && rows * EIGHTHS - size < EIGHTHS;
        rows + i32::from(is_tight || is_beside)
    });
    rows.collect()
}

pub fn whole_that_fits(sides: &[(&[Weight], i32)], most: f32) -> f32 {
    const HALVINGS: usize = 24;
    let fits = |whole: f32| {
        sides.iter().all(|(weights, rows)| rows_needed(weights, whole).iter().sum::<i32>() <= *rows)
    };
    let (mut low, mut high) = (0.0, most);
    for _ in 0..HALVINGS {
        let middle = f32::midpoint(low, high);
        if fits(middle) { low = middle } else { high = middle }
    }
    low
}

pub fn stack(weights: &[Weight], whole: f32, first_row: i32, height: i32, is_spread: bool) -> Vec<Block> {
    let rows = rows_needed(weights, whole);
    let mut free = (height - rows.iter().sum::<i32>()).max(0);
    let mut gaps = vec![0; weights.len()];
    let mut order: Vec<usize> = (1..weights.len()).collect();
    order.sort_by_key(|index| !weights[*index].stands_apart);
    for index in order.iter().chain(order.iter().filter(|_| is_spread)) {
        if free > 0 {
            gaps[*index] += 1;
            free -= 1;
        }
    }
    let mut row = first_row + if is_spread { free / 2 } else { 0 };
    let blocks = weights.iter().zip(rows).zip(gaps).map(|((weight, rows), gap)| {
        row += gap;
        let size = weight.size(whole);
        let top = row * EIGHTHS + if size < EIGHTHS { EIGHTHS - size } else { 0 };
        let block = Block { row, rows, top, size };
        row += rows;
        block
    });
    blocks.collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Course {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub is_joined: bool,
}

impl Course {
    fn at(&self, column: usize, columns: usize) -> (f32, f32) {
        let along = (column as f32 + 0.5) / columns as f32;
        let bend = along * along * (3.0 - 2.0 * along);
        let top = self.from.0 + (self.to.0 - self.from.0) * bend;
        let bottom = self.from.1 + (self.to.1 - self.from.1) * bend;
        (top, bottom.max(top + THINNEST as f32))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    First,
    Last,
}

struct Step {
    span: Span,
    cost: f32,
    came_from: usize,
}

fn is_drawable((top, bottom): Span) -> bool {
    let is_in_one_cell = top.div_euclid(EIGHTHS) == (bottom - 1).div_euclid(EIGHTHS);
    !is_in_one_cell || top % EIGHTHS == 0 || bottom % EIGHTHS == 0
}

fn spans_near((top, bottom): (f32, f32), ceiling: i32, is_joined: bool) -> Vec<Span> {
    const AROUND: i32 = 6;
    let (middle, foot) = (top.round() as i32, bottom.round() as i32);
    let size = (bottom - top).round() as i32;
    let free_from = next_row(ceiling);
    let near = (middle - AROUND..=middle + AROUND).filter(|top| *top >= free_from && !is_joined);
    let tops = near.chain([ceiling]).chain((!is_joined).then_some(free_from));
    let mut spans: Vec<Span> = tops
        .flat_map(|top| {
            let by_size = (-1..=3).map(move |more| top + size + more);
            let by_foot = (-1..=1).map(move |more| foot + more);
            let bottoms = by_size.chain(by_foot).chain([next_row(top + THINNEST)]);
            bottoms.map(move |bottom| (top, bottom.max(top + THINNEST)))
        })
        .filter(|span| is_drawable(*span))
        .collect();
    spans.sort_unstable();
    spans.dedup();
    spans
}

pub fn paths(courses: &[Course], columns: usize, exact: Edge) -> Vec<Vec<Span>> {
    const MOST_KEPT: usize = 12;
    const FROM_ITS_PLACE: f32 = 0.06;
    const FROM_ITS_SIZE: f32 = 0.35;
    const A_HOLE: f32 = 0.25;
    const OUTSIDE: f32 = 4.0;
    const A_JUMP: f32 = 0.5;
    const A_CORNER: f32 = 60.0;
    const A_PARTING: f32 = 12.0;
    const A_LOOSE_START: f32 = 100.0;
    const A_BREAK: f32 = 1e6;
    let mut paths: Vec<Vec<Span>> = Vec::with_capacity(courses.len());
    let Some((highest, lowest)) = courses.first().zip(courses.last()) else { return paths };
    if columns == 0 {
        return vec![Vec::new(); courses.len()];
    }
    let square = |value: f32| value * value;
    for (index, course) in courses.iter().enumerate() {
        let above = index.checked_sub(1).map(|index| (&courses[index], &paths[index]));
        let mut steps: Vec<Vec<Step>> = Vec::with_capacity(columns);
        for column in 0..columns {
            let wanted = course.at(column, columns);
            let from_block = match exact {
                Edge::First => column,
                Edge::Last => columns - 1 - column,
            };
            let from_bar = (columns - 1 - from_block) as f32 / columns as f32;
            let sizes_matter = FROM_ITS_SIZE * (0.1 + 2.5 * from_bar).min(1.0);
            let ceiling = above.map_or(0, |(_, path)| path[column].1);
            let ceiling_before = above.zip(column.checked_sub(1)).map(|((_, path), before)| path[before].1);
            let hole = above.map(|(course, _)| (wanted.0 - course.at(column, columns).1).max(0.0));
            let highest = highest.at(column, columns).0.round() as i32;
            let lowest = lowest.at(column, columns).1.round() as i32;
            let before = steps.last();
            let motion = column.checked_sub(1).map(|before| {
                let before = course.at(before, columns);
                (wanted.0 - before.0, wanted.1 - before.1)
            });
            let block = match exact {
                Edge::First => course.from,
                Edge::Last => course.to,
            };
            let block = (block.0.round() as i32, block.1.round() as i32);
            let mut spans = spans_near(wanted, ceiling, course.is_joined);
            if from_block == 0 && block.0 >= ceiling && is_drawable(block) {
                spans = vec![block];
            }
            let mut spans: Vec<(f32, Span)> = spans
                .into_iter()
                .map(|span| {
                    let (top, bottom) = span;
                    let off = square(top as f32 - wanted.0) + square(bottom as f32 - wanted.1);
                    let extra = (bottom - top) as f32 - (wanted.1 - wanted.0);
                    let outside =
                        square((bottom - lowest).max(0) as f32) + square((highest - top).max(0) as f32);
                    let hole = hole.map_or(0.0, |hole| ((top - ceiling) as f32 - hole).max(0.0));
                    let is_loose_at_the_bar = above.is_some() && from_block == columns - 1 && top != ceiling;
                    let own = if is_loose_at_the_bar { A_LOOSE_START } else { 0.0 }
                        + FROM_ITS_PLACE * off
                        + sizes_matter * square(extra)
                        + OUTSIDE * outside
                        + A_HOLE * square(hole);
                    (own, span)
                })
                .collect();
            spans.sort_by(|one, two| one.0.total_cmp(&two.0));
            let least_before = before.and_then(|before| before.first()).map_or(0.0, |step| step.cost);
            let mut options: Vec<Step> = Vec::with_capacity(MOST_KEPT + 1);
            for (own, span) in spans {
                let is_full = options.len() == MOST_KEPT;
                if is_full && options.last().is_some_and(|last| own + least_before >= last.cost) {
                    break;
                }
                let (top, bottom) = span;
                let mut cheapest = (f32::INFINITY, 0);
                match before.zip(motion) {
                    None => cheapest.0 = 0.0,
                    Some((before, motion)) => {
                        for (index, step) in before.iter().enumerate() {
                            if step.cost >= cheapest.0 {
                                break;
                            }
                            let (old_top, old_bottom) = step.span;
                            let jump = square((top - old_top) as f32 - motion.0)
                                + square((bottom - old_bottom) as f32 - motion.1);
                            let shared = bottom.min(old_bottom) - top.max(old_top);
                            let apart = match shared {
                                ..0 => A_BREAK,
                                0 => A_CORNER,
                                _ => 0.0,
                            };
                            let is_parting =
                                ceiling_before.is_some_and(|before| (old_top == before) != (top == ceiling));
                            let parting = if is_parting { A_PARTING } else { 0.0 };
                            let cost = step.cost + A_JUMP * jump + apart + parting;
                            if cost < cheapest.0 {
                                cheapest = (cost, index);
                            }
                        }
                    }
                }
                let cost = cheapest.0 + own;
                let at = options.partition_point(|option| option.cost <= cost);
                options.insert(at, Step { span, cost, came_from: cheapest.1 });
                options.truncate(MOST_KEPT);
            }
            steps.push(options);
        }
        let mut path: Vec<Span> = Vec::with_capacity(columns);
        let mut at = 0;
        for options in steps.iter().rev() {
            let Step { span, came_from, .. } = &options[at];
            path.push(*span);
            at = *came_from;
        }
        path.reverse();
        paths.push(path);
    }
    part_softly(&mut paths, columns);
    if exact == Edge::First {
        keep_inside_where_they_meet(&mut paths, lowest, columns);
    }
    paths
}

fn needs_two_colors_at_most(spans: impl Iterator<Item = Span>) -> bool {
    let mut edges_in = (i32::MIN, 0);
    let mut last_edge = i32::MIN;
    for edge in spans.flat_map(|(top, bottom)| [top, bottom]) {
        if edge == last_edge || edge.rem_euclid(EIGHTHS) == 0 {
            continue;
        }
        last_edge = edge;
        let cell = edge.div_euclid(EIGHTHS);
        edges_in = if edges_in.0 == cell { (cell, edges_in.1 + 1) } else { (cell, 1) };
        if edges_in.1 > 1 {
            return false;
        }
    }
    true
}

fn part_softly(paths: &mut [Vec<Span>], columns: usize) {
    const NOT_SEEN: i32 = 3;
    let touches = |paths: &[Vec<Span>], upper: usize, column: usize| {
        paths[upper][column].1 == paths[upper + 1][column].0
    };
    for upper in 0..paths.len().saturating_sub(1) {
        for column in 1..columns {
            let (joined, parted, away) =
                match (touches(paths, upper, column - 1), touches(paths, upper, column)) {
                    (true, false) => (column - 1, column, 1),
                    (false, true) => (column, column - 1, -1),
                    _ => continue,
                };
            let jump = paths[upper + 1][parted].0 - paths[upper + 1][joined].0;
            if jump <= NOT_SEEN {
                continue;
            }
            for (first, direction) in [(joined, -away), (parted, away)] {
                for (more, distance) in (1..=jump / 2).rev().zip(0isize..) {
                    let Some(at) = first.checked_add_signed(distance * direction) else { break };
                    if at == 0 || at + 1 >= columns || touches(paths, upper, at) != (first == joined) {
                        break;
                    }
                    let (over, under) = (paths[upper][at], paths[upper + 1][at]);
                    paths[upper][at].1 += more;
                    if first == joined {
                        paths[upper + 1][at].0 += more;
                    }
                    let is_thick = paths[upper + 1][at].1 - paths[upper + 1][at].0 >= THINNEST;
                    let is_apart = paths[upper][at].1 <= paths[upper + 1][at].0;
                    if !(is_thick && is_apart && needs_two_colors_at_most(paths.iter().map(|path| path[at])))
                    {
                        (paths[upper][at], paths[upper + 1][at]) = (over, under);
                        break;
                    }
                }
            }
        }
    }
}

fn keep_inside_where_they_meet(paths: &mut [Vec<Span>], lowest: &Course, columns: usize) {
    for column in 0..columns {
        let is_one = paths.windows(2).all(|pair| pair[0][column].1 == pair[1][column].0);
        if is_one {
            let most = lowest.at(column, columns).1.round() as i32;
            for path in paths.iter_mut() {
                path[column] = (path[column].0.min(most), path[column].1.min(most));
            }
        }
    }
}

pub fn two_tones(part: &[Rgb]) -> (usize, Rgb, Rgb) {
    let (upper, lower) = (part[0], part[part.len() - 1]);
    if upper != lower {
        return (part.iter().filter(|color| **color == lower).count(), lower, upper);
    }
    match part.iter().position(|color| *color != upper) {
        Some(at) => ((part.len() - at).max(THINNEST as usize), part[at], upper),
        None => (0, lower, upper),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weights(shares: &[f32]) -> Vec<Weight> {
        let last = shares.len() - 1;
        let shares = shares.iter().enumerate();
        shares
            .map(|(index, share)| Weight { share: *share, least_rows: 1, stands_apart: index == last })
            .collect()
    }

    fn months() -> Vec<Vec<Weight>> {
        let shares: [&[f32]; 7] = [
            &[0.24, 0.065, 0.047, 0.029, 0.028, 0.027, 0.025, 0.021, 0.518],
            &[0.28, 0.1, 0.06, 0.04, 0.52],
            &[0.23, 0.12, 0.08, 0.07, 0.056, 0.046, 0.04, 0.035, 0.163, 0.16],
            &[0.94, 0.002, 0.058],
            &[0.11, 0.11, 0.1, 0.1, 0.1, 0.1, 0.38],
            &[0.9, 0.02, 0.02, 0.02, 0.02, 0.02],
            &[1.0],
        ];
        shares.iter().map(|shares| weights(shares)).collect()
    }

    fn courses(weights: &[Weight], whole: f32, blocks: &[Block]) -> Vec<Course> {
        let mut start = 2.0 * EIGHTHS as f32;
        let courses = weights.iter().zip(blocks).map(|(weight, block)| {
            let from = (start, start + weight.share * whole);
            start = from.1;
            let (top, bottom) = block.span();
            Course { from, to: (top as f32, bottom as f32), is_joined: false }
        });
        courses.collect()
    }

    #[test]
    fn every_block_is_as_high_as_its_sum_and_none_touches_the_next() {
        for weights in months() {
            for height in [11, 14, 18, 24] {
                let whole = whole_that_fits(&[(&weights, height)], (height * EIGHTHS - 16) as f32);
                let blocks = stack(&weights, whole, 0, height, true);
                for (weight, block) in weights.iter().zip(&blocks) {
                    let size = (weight.share * whole).round() as i32;
                    assert_eq!(block.size, size.max(THINNEST));
                    assert!(block.top >= block.row * EIGHTHS);
                    assert!(block.top + block.size <= (block.row + block.rows) * EIGHTHS);
                    assert!((block.row..block.row + block.rows).contains(&block.middle_row()));
                }
                for pair in blocks.windows(2) {
                    assert!(pair[1].top - pair[0].span().1 >= LEAST_AIR, "{height} {pair:?}");
                }
                assert!(blocks.last().is_some_and(|last| last.row + last.rows <= height));
            }
        }
    }

    #[test]
    fn every_stream_is_whole_in_every_column_and_no_cell_needs_three_colors() {
        for weights in months() {
            for (height, columns) in [(11, 14), (11, 23), (18, 45), (24, 100)] {
                let whole = whole_that_fits(&[(&weights, height)], (height * EIGHTHS - 16) as f32);
                let blocks = stack(&weights, whole, 0, height, true);
                let paths = paths(&courses(&weights, whole, &blocks), columns, Edge::Last);
                for (path, block) in paths.iter().zip(&blocks) {
                    assert_eq!(path[columns - 1], block.span(), "a stream ends exactly at its block");
                    for pair in path.windows(2) {
                        assert!(pair[1].0 <= pair[0].1 && pair[0].0 <= pair[1].1, "{pair:?}");
                    }
                }
                for column in 0..columns {
                    let spans: Vec<Span> = paths.iter().map(|path| path[column]).collect();
                    assert!(spans.iter().all(|span| span.1 - span.0 >= THINNEST && is_drawable(*span)));
                    for pair in spans.windows(2) {
                        assert!(pair[0].1 <= pair[1].0, "{pair:?}");
                        let is_in_one_cell = pair[0].1 < pair[1].0 && next_row(pair[0].1) > pair[1].0;
                        assert!(!is_in_one_cell, "a gap inside a cell cannot be drawn: {pair:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_large_stream_moves_without_steps() {
        let course = |from, to| Course { from, to, is_joined: false };
        let courses = [course((16.0, 40.0), (0.0, 24.0)), course((40.0, 90.0), (72.0, 122.0))];
        for path in paths(&courses, 45, Edge::Last) {
            assert!(path.windows(2).all(|pair| (pair[1].0 - pair[0].0).abs() <= 3), "{path:?}");
        }
    }

    #[test]
    fn no_stream_drops_by_a_row_at_once() {
        for weights in months() {
            for (height, columns, most) in [(11, 18, 7), (18, 46, 5), (24, 97, 5)] {
                let whole = whole_that_fits(&[(&weights, height)], (height * EIGHTHS) as f32 * 0.74);
                let blocks = stack(&weights, whole, 0, height, true);
                for path in paths(&courses(&weights, whole, &blocks), columns, Edge::Last) {
                    for pair in path.windows(2) {
                        let step = (pair[1].0 - pair[0].0).abs().max((pair[1].1 - pair[0].1).abs());
                        assert!(step <= most, "{height} {pair:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_cell_keeps_a_thin_part_between_two_of_the_same_color() {
        let (one, two) = (Rgb(200, 0, 0), Rgb(0, 200, 0));
        assert_eq!(two_tones(&[one; 8]), (0, one, one));
        assert_eq!(two_tones(&[one, one, one, two, two, two, two, two]), (5, two, one));
        assert_eq!(two_tones(&[one, one, one, one, one, one, two, one]), (2, two, one));
    }
}
