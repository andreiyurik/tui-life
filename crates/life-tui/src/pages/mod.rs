pub mod calendar;
pub mod cockpit;
pub mod focus;
pub mod goals;
pub mod health;
pub mod journal;
pub mod library;
pub mod money;
pub mod preview;
pub mod projects;
pub mod review;
pub mod small_month;
pub mod statistics;
pub mod tasks;

use crate::canvas::Area;

pub const TWO_COLUMNS_FROM: i32 = 90;
pub const THREE_COLUMNS_FROM: i32 = 160;
const GAP: i32 = 2;

fn side_by_side<const COUNT: usize>(area: Area, shares: [i32; COUNT]) -> [Area; COUNT] {
    let whole: i32 = shares.iter().sum();
    let room = area.width - GAP * (COUNT as i32 - 1);
    let mut x = area.x;
    let mut index = 0;
    shares.map(|share| {
        index += 1;
        let width = if index == COUNT { area.right() - x } else { room * share / whole };
        let column = Area::new(x, area.y, width, area.height);
        x = column.right() + GAP;
        column
    })
}

fn stacked<const COUNT: usize>(area: Area, heights: [i32; COUNT]) -> [Area; COUNT] {
    let mut y = area.y;
    heights.map(|height| {
        let height = height.clamp(0, (area.bottom() - y).max(0));
        let part = Area::new(area.x, y, area.width, height);
        y = part.bottom();
        part
    })
}
