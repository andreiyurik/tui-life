mod details;
mod pieces;

use crate::bookcase::{Bookcase, OnLibrary, Rack, RackType};
use crate::canvas::{Area, Canvas, Ink};
use crate::panel::{panel, wrapped};
use crate::screen::{Hit, RowId, Screen};
use details::{paint_caption, paint_details};
use life_core::library::ItemType;
use pieces::{Materials, paint_empty_place, paint_frame, paint_lying, paint_standing};

const SIDE: i32 = 2;
const ROOM_TO_TURN: i32 = 12;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    screen.library.body.set(area);
    let bookcase = screen.bookcase();
    let selected = screen.selected_item();
    paint_case(canvas, bookcase.frames.case);
    for rack in bookcase.shown_racks() {
        paint_rack(canvas, (bookcase.frames.case, bookcase.sizes.pitch), screen, rack);
    }
    if let Some(area) = bookcase.frames.caption {
        paint_caption(canvas, area, screen, &bookcase, selected);
    }
    match (bookcase.frames.details, selected) {
        (Some(area), Some(item)) => paint_details(canvas, area, screen, &bookcase, item),
        (Some(area), None) => paint_start(canvas, area),
        _ => {}
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area) {
    let inner = panel(canvas, area, "Your shelf", "", false);
    let palette = canvas.palette;
    let mut y = inner.y;
    for (text, color) in [
        ("Press a, or click an empty shelf, and type:", palette.text),
        ("", palette.text),
        ("book Dune by Frank Herbert", palette.bright),
        ("film Stalker by Tarkovsky", palette.bright),
        ("article https://doi.org/...", palette.bright),
        ("", palette.text),
        ("Space moves it from want to now to finished, and asks for one thing to remember.", palette.text),
    ] {
        for line in wrapped(canvas, text, inner.width) {
            if y < inner.bottom() {
                canvas.hint(inner.x, y, &line, Ink::new(color));
            }
            y += 1;
        }
        y += i32::from(text.is_empty());
    }
}

fn paint_case(canvas: &mut Canvas<'_, '_>, case: Area) {
    let light_wood = Materials::of(&canvas.palette).light_wood;
    canvas.fill(case, canvas.palette.raised);
    let board = Area::new(case.x, case.y, case.width, 1);
    canvas.fill(board, canvas.palette.base);
    canvas.text(board.x, board.y, &"▄".repeat(board.width.max(0) as usize), Ink::new(light_wood));
}

fn add_words(item_type: ItemType) -> String {
    format!("add {}", item_type.name())
}

fn paint_rack(canvas: &mut Canvas<'_, '_>, (case, pitch): (Area, i32), screen: &Screen, rack: &Rack<'_>) {
    for place in &rack.places {
        let id = RowId::Item(place.item.reference.clone());
        let is_selected = screen.is_selected(&id);
        if place.lies {
            paint_lying(canvas, place.area, place.item, is_selected);
        } else {
            paint_standing(canvas, place.area, place.item);
        }
        screen.mark_row(place.area, id);
    }
    if let Some(place) = rack.places.iter().find(|place| {
        !place.lies
            && matches!(screen.selected(), Some(RowId::Item(chosen)) if *chosen == place.item.reference)
    }) {
        paint_frame(canvas, place.area);
    }
    if let (Some(area), Some(taken)) = (rack.empty_place, rack.rack_type.takes()) {
        paint_empty_place(canvas, area, &add_words(taken));
        screen.mark(area, Hit::Library(OnLibrary::Add(taken)));
        if rack.items.is_empty() {
            let bare = Area::new(case.x, rack.plank - pitch + 1, case.width, pitch - 1);
            screen.mark(bare, Hit::Library(OnLibrary::Add(taken)));
        }
    }
    if rack.rack_type == RackType::Finished && rack.items.is_empty() {
        let text =
            canvas.fit("Space on a book or film puts it here when you finish it", case.width - 2 * SIDE);
        canvas.text(case.x + SIDE, rack.plank - 2, &text, Ink::new(canvas.palette.muted));
    }
    paint_plank(canvas, Area::new(case.x, rack.plank, case.width, 1), screen, rack);
}

fn paint_plank(canvas: &mut Canvas<'_, '_>, plank: Area, screen: &Screen, rack: &Rack<'_>) {
    let palette = canvas.palette;
    let wood = Materials::of(&palette).wood;
    canvas.fill(plank, wood);
    let ink = Ink::new(palette.text.legible_on(wood, 6.0));
    let aside = Ink::new(palette.muted.legible_on(wood, 4.5));
    let room = plank.width - 2 * SIDE;
    let mut x = canvas.text(plank.x + SIDE, plank.y, &canvas.fit(rack.title(), room), ink.bold()) + 2;
    let mut end = plank.right() - SIDE;
    let mut button = |canvas: &mut Canvas<'_, '_>, text: String, what: OnLibrary, least: i32| {
        let start = end - canvas.width_of(&text);
        if start < least {
            return;
        }
        canvas.text(start, plank.y, &text, ink);
        screen.mark(Area::new(start, plank.y, end - start, 1), Hit::Library(what));
        end = start - 3;
    };
    let count = rack.items.len().to_string();
    let least = x + canvas.width_of(&count) + 1;
    if let Some(taken) = rack.rack_type.takes().filter(|_| rack.empty_place.is_none()) {
        let least = if rack.before() + rack.after() > 0 { least + ROOM_TO_TURN } else { least };
        button(canvas, format!("+ {}", add_words(taken)), OnLibrary::Add(taken), least);
    }
    if rack.after() > 0 {
        button(canvas, format!("{} more ›", rack.after()), OnLibrary::Turn(rack.rack_type, 1), least);
    }
    if rack.before() > 0 {
        button(canvas, format!("‹ {}", rack.before()), OnLibrary::Turn(rack.rack_type, -1), least);
    }
    if rack.items.is_empty() || x + canvas.width_of(&count) > end {
        return;
    }
    x = canvas.text(x, plank.y, &count, aside) + 3;
    let this_year = screen.data.library.finished_this_year;
    let note = match (rack.rack_type, rack.now()) {
        (RackType::Finished, _) if this_year > 0 => format!("{this_year} this year"),
        (_, 0) => return,
        (_, now) => format!("{now} now"),
    };
    if x + canvas.width_of(&note) <= end {
        canvas.text(x, plank.y, &note, aside);
    }
}

impl Screen {
    pub fn is_on_library(&self) -> bool {
        self.page == crate::page::Page::Library && !self.is_focused
    }

    pub fn selected_item(&self) -> Option<&life_core::library::Item> {
        match self.selected() {
            Some(RowId::Item(reference)) => self.item(reference),
            _ => None,
        }
    }

    pub fn bookcase(&self) -> Bookcase<'_> {
        let selected = self.selected_item().map(|item| item.reference.as_str());
        self.library.bookcase(&self.data.library, selected)
    }
}
