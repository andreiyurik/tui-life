use crate::canvas::Area;
use crate::projects::Section;
use crate::screen::{RowId, Screen};
use life_core::files::FileType;
use std::path::PathBuf;

const LEAST: (i32, i32) = (60, 17);
const WIDE_FROM: (i32, i32) = (104, 30);
const WIDTH_OF_A_PILE: i32 = 11;
const WIDTH_OF_A_NAMED_PILE: i32 = 17;
const WIDTH_BESIDE: i32 = 13;
const WIDTH_OF_VIEW_NAMES: i32 = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Folders,
    Things,
    Note,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnDesk {
    NewProject,
    Versions(PathBuf),
}

impl Zone {
    pub fn of(id: &RowId) -> Self {
        match id {
            RowId::Project(_) | RowId::Collection(_) => Self::Folders,
            RowId::Entry(_) | RowId::Goal(_) => Self::Note,
            _ => Self::Things,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    pub folder: (i32, i32),
    folder_step: i32,
    pub sheet: (i32, i32),
    pub name: i32,
    step: i32,
    gap: i32,
    pub is_wide: bool,
}

impl Sizes {
    const WIDE: Self =
        Self { folder: (17, 6), folder_step: 19, sheet: (12, 7), name: 14, step: 17, gap: 2, is_wide: true };
    const SMALL: Self =
        Self { folder: (13, 3), folder_step: 14, sheet: (8, 4), name: 10, step: 12, gap: 1, is_wide: false };

    pub fn height_of_a_thing(&self) -> i32 {
        self.sheet.1 + 2
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folders {
    pub places: Vec<(String, Area)>,
    pub before: Option<(usize, String)>,
    pub after: Option<(usize, String)>,
    pub beside: Option<Area>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub id: Option<RowId>,
    pub x: i32,
    pub top: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desk {
    pub sizes: Sizes,
    pub folders: Folders,
    pub piles: Vec<(FileType, Area)>,
    pub names: Area,
    pub heading: Area,
    pub grid: Area,
    pub things: Vec<Thing>,
    pub months: Vec<(i32, String)>,
    pub rows: i32,
    pub tools: Area,
    pub note: Option<Area>,
    pub facts: Area,
}

fn folders_in(room: Area, sizes: Sizes, lists: &[String], chosen: usize) -> Folders {
    let fitting = ((room.width - WIDTH_BESIDE) / sizes.folder_step).max(1) as usize;
    let place = |at: usize| {
        let x = room.x + at as i32 * sizes.folder_step;
        Area::new(x, room.y, sizes.folder.0, sizes.folder.1)
    };
    let shown = lists.len().min(fitting);
    let first = (chosen + 1).saturating_sub(shown);
    let end = (first + shown).min(lists.len());
    let places = lists[first..end].iter().enumerate().map(|(at, list)| (list.clone(), place(at))).collect();
    let beside = Area { width: WIDTH_BESIDE, ..place(shown) };
    Folders {
        places,
        before: first.checked_sub(1).map(|at| (first, lists[at].clone())),
        after: lists.get(end).map(|next| (lists.len() - end, next.clone())),
        beside: (beside.right() <= room.right()).then_some(beside),
    }
}

fn piles_in(row: Area, sizes: Sizes, collections: &[FileType]) -> Vec<(FileType, Area)> {
    let place = |at: usize| {
        if sizes.is_wide {
            let from = row.right() - (collections.len() - at) as i32 * WIDTH_OF_A_PILE;
            return Area::new(from, row.y, WIDTH_OF_A_PILE, row.height);
        }
        Area::new(row.right() - WIDTH_OF_A_NAMED_PILE, row.y + at as i32, WIDTH_OF_A_NAMED_PILE, 1)
    };
    collections.iter().enumerate().map(|(at, file_type)| (*file_type, place(at))).collect()
}

struct Laid {
    things: Vec<Thing>,
    months: Vec<(i32, String)>,
    rows: i32,
}

fn lay(sections: Vec<Section>, sizes: Sizes, width: i32, can_attach: bool) -> Laid {
    let columns = ((width + sizes.step - sizes.name) / sizes.step).max(1);
    let pitch = sizes.height_of_a_thing() + sizes.gap;
    let margin = (sizes.name - sizes.sheet.0) / 2;
    let mut laid = Laid { things: Vec::new(), months: Vec::new(), rows: 0 };
    let last = sections.len().saturating_sub(1);
    let mut top = 0;
    for (at, section) in sections.into_iter().enumerate() {
        if !section.title.is_empty() {
            laid.months.push((top, section.title));
            top += 2;
        }
        let attach = (can_attach && at == last).then_some(None);
        let mut count = 0;
        for id in section.rows.into_iter().map(Some).chain(attach) {
            let x = margin + count % columns * sizes.step;
            laid.things.push(Thing { id, x, top: top + count / columns * pitch });
            count += 1;
        }
        top += (count + columns - 1) / columns * pitch;
    }
    laid.rows = (top - sizes.gap).max(0);
    laid
}

impl Desk {
    pub fn fits(body: Area) -> bool {
        body.width >= LEAST.0 && body.height >= LEAST.1
    }

    pub fn of(body: Area, screen: &Screen) -> Option<Self> {
        if !Self::fits(body) || screen.data.projects.all.is_empty() {
            return None;
        }
        let is_wide = body.width >= WIDE_FROM.0 && body.height >= WIDE_FROM.1;
        let sizes = if is_wide { Sizes::WIDE } else { Sizes::SMALL };
        let row = Area::new(body.x, body.y + i32::from(is_wide), body.width, sizes.folder.1);
        let piles = piles_in(row, sizes, &screen.collections());
        let until = piles.iter().map(|(_, area)| area.x).min().unwrap_or(body.right() + 1);
        let lists: Vec<String> = screen.data.projects.all.iter().map(|one| one.list.clone()).collect();
        let chosen = screen.project().and_then(|one| lists.iter().position(|list| *list == one.list));
        let room = Area { width: until - 1 - row.x, ..row };
        let folders = folders_in(room, sizes, &lists, chosen.unwrap_or_default());
        let top = row.bottom() + if is_wide { 2 } else { 1 };
        let aside =
            (body.width * 26 / 100).clamp(if is_wide { 32 } else { 25 }, if is_wide { 60 } else { 36 });
        let right = Area::new(body.right() - aside, top, aside, body.bottom() - top);
        let width = right.x - body.x - 3;
        let beside_names = if is_wide { width } else { width - WIDTH_OF_VIEW_NAMES - 1 };
        let heading = Area::new(body.x, top, beside_names, 1);
        let names_end = if is_wide { body.right() } else { body.x + width };
        let names_line = if is_wide { body.y } else { top };
        let names = Area::new(names_end - WIDTH_OF_VIEW_NAMES, names_line, WIDTH_OF_VIEW_NAMES, 1);
        let under = top + if is_wide { 2 } else { 1 };
        let grid = Area::new(body.x, under, width, body.bottom() - under);
        let notes = screen.lines_of_the_note();
        let has_note = screen.collection().is_none();
        let beneath = Area::new(right.x, under, aside, body.bottom() - under);
        let around = if is_wide { 4 } else { 3 };
        let most = if is_wide { beneath.height / 2 } else { beneath.height - 4 };
        let height = (notes.max(2) + around).min(most);
        let note = has_note.then_some(Area { height, ..beneath });
        let facts_from = note.map_or(beneath.y, Area::bottom) + if is_wide || !has_note { 1 } else { 0 };
        let laid = lay(screen.sections(), sizes, width, screen.collection().is_none());
        Some(Self {
            sizes,
            folders,
            piles,
            names,
            heading,
            grid,
            things: laid.things,
            months: laid.months,
            rows: laid.rows,
            tools: Area { height: 1, ..right },
            note,
            facts: Area { y: facts_from, height: body.bottom() - facts_from, ..beneath },
        })
    }

    pub fn place_of(&self, id: &RowId) -> Option<&Thing> {
        self.things.iter().find(|thing| thing.id.as_ref() == Some(id))
    }

    fn nearest(&self, top: Option<i32>, x: i32) -> Option<RowId> {
        let rows = self.things.iter().filter(|thing| Some(thing.top) == top && thing.id.is_some());
        rows.min_by_key(|thing| (thing.x - x).abs())?.id.clone()
    }

    pub fn step(&self, screen: &Screen, way: Way) -> Option<RowId> {
        let selected = screen.selected()?;
        match Zone::of(selected) {
            Zone::Folders => self.step_over_folders(screen, selected, way),
            Zone::Note => self.step_in_the_note(screen, selected, way),
            Zone::Things => self.step_over_things(screen, selected, way),
        }
    }

    fn step_over_folders(&self, screen: &Screen, selected: &RowId, way: Way) -> Option<RowId> {
        let rows = screen.project_rows();
        let at = rows.iter().position(|row| row == selected)?;
        match way {
            Way::Left => rows.get(at.checked_sub(1)?).cloned(),
            Way::Right => rows.get(at + 1).cloned(),
            Way::Up => None,
            Way::Down => {
                let place = self
                    .folders
                    .places
                    .iter()
                    .find(|(list, _)| matches!(selected, RowId::Project(chosen) if chosen == list));
                let x = place.map_or(0, |(_, area)| area.x - self.grid.x);
                let first = self.things.first().map(|thing| thing.top);
                self.nearest(first, x).or_else(|| screen.note_rows().first().cloned())
            }
        }
    }

    fn step_in_the_note(&self, screen: &Screen, selected: &RowId, way: Way) -> Option<RowId> {
        let rows = screen.note_rows();
        let at = rows.iter().position(|row| row == selected)?;
        match way {
            Way::Up if at == 0 => screen.chosen_row(),
            Way::Up => rows.get(at - 1).cloned(),
            Way::Down => rows.get(at + 1).cloned(),
            Way::Left => self.nearest(self.things.first().map(|thing| thing.top), self.grid.width),
            Way::Right => None,
        }
    }

    fn step_over_things(&self, screen: &Screen, selected: &RowId, way: Way) -> Option<RowId> {
        let from = self.place_of(selected)?;
        let real = self.things.iter().filter(|thing| thing.id.is_some());
        let tops = real.clone().map(|thing| thing.top);
        let mut beside = real.filter(|thing| thing.top == from.top);
        match way {
            Way::Left => beside.rfind(|thing| thing.x < from.x)?.id.clone(),
            Way::Right => match beside.filter(|thing| thing.x > from.x).nth(0) {
                Some(next) => next.id.clone(),
                None => screen.note_rows().first().cloned(),
            },
            Way::Up => match tops.filter(|top| *top < from.top).max() {
                Some(above) => self.nearest(Some(above), from.x),
                None => screen.chosen_row(),
            },
            Way::Down => self.nearest(tops.filter(|top| *top > from.top).min(), from.x),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists(count: usize) -> Vec<String> {
        (0..count).map(|number| format!("list {number}")).collect()
    }

    #[test]
    fn the_row_of_folders_always_holds_the_chosen_one_and_counts_the_rest() {
        let room = Area::new(3, 4, 80, 6);
        let few = folders_in(room, Sizes::WIDE, &lists(3), 0);
        assert_eq!((few.places.len(), few.before, few.after), (3, None, None));
        assert!(few.beside.is_some());
        for chosen in 0..9 {
            let many = folders_in(room, Sizes::WIDE, &lists(9), chosen);
            assert!(many.places.iter().any(|(list, _)| *list == format!("list {chosen}")));
            let count = |side: &Option<(usize, String)>| side.as_ref().map_or(0, |(count, _)| *count);
            assert_eq!(count(&many.before) + many.places.len() + count(&many.after), 9);
            assert!(many.places.iter().all(|(_, area)| area.right() <= room.right()));
        }
    }

    #[test]
    fn months_stand_over_their_things_and_the_last_place_attaches() {
        let section = |title: &str, count: usize| Section {
            title: title.to_owned(),
            rows: (0..count).map(|at| RowId::File(PathBuf::from(format!("{title}{at}")))).collect(),
        };
        let laid = lay(vec![section("May", 4), section("April", 1)], Sizes::SMALL, 34, false);
        assert_eq!(laid.months, [(0, "May".to_owned()), (16, "April".to_owned())]);
        let places: Vec<(i32, i32)> = laid.things.iter().map(|thing| (thing.x, thing.top)).collect();
        assert_eq!(places, [(1, 2), (13, 2), (25, 2), (1, 9), (1, 18)]);
        assert_eq!(laid.rows, 24);
        let laid = lay(vec![section("", 1)], Sizes::WIDE, 86, true);
        assert_eq!(laid.things.iter().map(|thing| thing.id.is_some()).collect::<Vec<_>>(), [true, false]);
    }
}
