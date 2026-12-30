use super::Ui;
use crate::choices::{Choice, Maker, Pick};
use crate::sky::Sky;
use life_core::place::Place;

const NOT_IN_THE_LIST: &str = "Not in the list. Type coordinates, like 48.9 2.4";

impl Ui {
    pub(super) fn look_at_the_sky(&self) {
        let now = (self.0.options.clock)();
        let (day, zone) = (now.date(), now.time_zone());
        let typed = self.0.typed_place.borrow();
        let is_right = self.0.screen.with(|screen| {
            screen.cockpit.sky.as_ref().is_some_and(|sky| sky.is_still_right(typed.as_ref(), day, zone))
        });
        if !is_right {
            let sky = Sky::over(typed.as_ref(), &self.0.options.outside.cities, day, zone);
            if sky.is_some() || self.0.screen.with(|screen| screen.cockpit.sky.is_some()) {
                self.0.screen.update(|screen| screen.cockpit.sky = sky);
            }
        }
    }

    pub(super) fn turn_the_light(&self) {
        if self.0.screen.with(|screen| screen.cockpit.sky.is_none()) {
            self.choose_a_place();
            return;
        }
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.cockpit.is_light_open = !screen.cockpit.is_light_open;
        });
    }

    pub(super) fn close_the_light(&self) {
        self.0.screen.update(|screen| screen.cockpit.is_light_open = false);
    }

    pub(super) fn choose_a_place(&self) {
        let known = self.0.options.outside.cities.clone();
        let maker: Maker = Box::new(move |typed| {
            let own = Place::read(typed).map(|place| {
                Choice::new(place.to_string(), Pick::PlaceOfLight(Some(place))).aside("these coordinates")
            });
            let cities = known.find(typed).into_iter().map(|city| {
                Choice::new(city.name.clone(), Pick::PlaceOfLight(Some(city.place.clone())))
                    .aside(city.part_of_the_world.clone())
            });
            own.into_iter().chain(cities).collect()
        });
        let is_typed = self.0.typed_place.borrow().is_some();
        let guess = Choice::new("From the time zone", Pick::PlaceOfLight(None)).aside("a guess");
        self.choose("Place for sunrise and golden hour", Vec::new(), vec![guess.current(!is_typed)], None);
        self.0.chooser.search_with(maker, NOT_IN_THE_LIST);
        self.0.chooser.asks_for("A large city, or 48.9 2.4");
        self.hint_in_chooser("Stays on this computer, no assistant is told");
    }

    pub(super) fn keep_the_place(&self, place: Option<Place>) {
        let folder = self.0.screen.with(|screen| screen.tasks.views.folder().to_owned());
        if let Err(error) = Place::keep(&folder, place.as_ref()) {
            self.complain(&format!("Cannot keep the place: {error}"));
            return;
        }
        let told = match &place {
            Some(place) => format!("Place for the light of the day: {place}"),
            None => "The place comes from the time zone again".to_owned(),
        };
        *self.0.typed_place.borrow_mut() = place;
        self.look_at_the_sky();
        self.say(&told);
    }
}
