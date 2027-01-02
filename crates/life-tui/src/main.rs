use jiff::Zoned;
use life_agent::agent::Connector;
use life_agent::answerer::Answerer;
use life_agent::garmin::Garmin;
use life_agent::keys::Keys;
use life_agent::on_this_computer::{OnThisComputer, requests_of_phones};
use life_core::location::{Location, state_folder};
use life_core::remind::{Told, notify_desktop};
use life_core::timer::Keeper;
use life_core::views::Views;
use life_core::{Store, demo};
use life_tools::tools::Tools;
use life_tui::outside::{Outside, start_apart};
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::theme::Palette;
use life_tui::ui::{Assistant, Options, Ui};
use life_tui::voxtype::Voxtype;
use opentui::native::KittyKeyboard;
use opentui::prelude::{App, AppOptions};
use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::thread;

const USAGE: &str =
    "life-tui [--demo] [--page cockpit|tasks|calendar|journal|goals|health|money|library|review|projects]";

struct Arguments {
    is_demo: bool,
    page: Page,
}

fn arguments() -> Option<Arguments> {
    let mut found = Arguments { is_demo: false, page: Page::default() };
    let mut words = env::args().skip(1);
    while let Some(word) = words.next() {
        match word.as_str() {
            "--demo" => found.is_demo = true,
            "--page" => found.page = Page::named(&words.next()?)?,
            _ => return None,
        }
    }
    Some(found)
}

fn open_link(link: &str) -> io::Result<()> {
    let mut opener = Command::new("xdg-open");
    opener.arg(link);
    start_apart(opener)
}

fn notify_in_background(title: &str, text: &str) {
    let (title, text) = (title.to_owned(), text.to_owned());
    thread::spawn(move || notify_desktop(&title, &text));
}

fn connector(folder: PathBuf) -> Arc<Connector> {
    Arc::new(Connector { folder, keys: Arc::new(Keys::keyring()) })
}

fn answer_the_phone(ui: &Ui, location: Location) -> io::Result<()> {
    let connector = connector(state_folder());
    ui.answer_the_phone(Answerer {
        connect: Arc::new(move |agent, tools| connector.connect(agent, tools)),
        shelf: requests_of_phones(),
        folder: state_folder(),
        location,
        program: env::current_exe()?,
        clock: Zoned::now,
    });
    Ok(())
}

fn assistant(folder: PathBuf) -> io::Result<Assistant> {
    let connector = connector(folder.clone());
    let keys = connector.keys.clone();
    let asked = connector.clone();
    Ok(Assistant {
        connect: Box::new(move |agent, tools| connector.connect(agent, tools)),
        standing: Arc::new(move |agent| asked.standing(agent)),
        keys,
        program: env::current_exe()?,
        folder,
    })
}

fn serve_tools() -> Result<(), Box<dyn Error>> {
    Ok(life_agent::server::serve(io::stdin().lock(), io::stdout(), Tools::from_environment()?)?)
}

fn outside(demo_folder: Option<&Path>) -> Outside {
    let home = env::home_dir().unwrap_or_default();
    let config = env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    Outside::of_this_computer(demo_folder.map_or(home, demo::home), config)
}

fn run(arguments: &Arguments) -> Result<(), Box<dyn Error>> {
    let today = Zoned::now().date();
    let demo_folder = arguments.is_demo.then(tempfile::tempdir).transpose()?;
    let mut watch = None;
    let mut at_home = None;
    let store = match &demo_folder {
        Some(folder) => {
            let mut store = Store::open(folder.path(), "demo")?;
            demo::fill(&mut store, today)?;
            demo::fill_home(&demo::home(folder.path()), today)?;
            store
        }
        None => {
            let location = Location::from_environment()?;
            let (root, device) = (location.root.clone(), location.device.clone());
            at_home = Some(location.clone());
            watch = Some(Arc::new(Garmin::new(state_folder(), root, device, Arc::new(Keys::keyring()))));
            Store::open(location.root, &location.device)?
        }
    };
    let mut look = AppOptions::default().with_title("Life");
    look.host.terminal.kitty_keyboard = look.host.terminal.kitty_keyboard | KittyKeyboard::EVENT_TYPES;
    let app = App::new(look)?;
    let state = demo_folder.as_ref().map_or_else(state_folder, |folder| folder.path().into());
    let options = Options {
        clock: Box::new(Zoned::now),
        palette: Box::new(Palette::current),
        open_link: Box::new(open_link),
        notify: if arguments.is_demo { Box::new(|_, _| {}) } else { Box::new(notify_in_background) },
        told: Told::in_folder(state.clone()),
        page: arguments.page,
        views: Views::in_folder(state.clone()),
        keeper: Keeper::in_folder(state),
        squares: Squares::for_terminal(&env::var("TERM").unwrap_or_default()),
        outside: outside(demo_folder.as_ref().map(tempfile::TempDir::path)),
        is_demo: arguments.is_demo,
        assistant: assistant(state_folder())?,
        watch,
        voxtype: Voxtype::of_this_computer(),
    };
    let ui = Ui::new(&app, store, options);
    if let Some(location) = at_home {
        answer_the_phone(&ui, location)?;
    }
    let end = app.run();
    ui.keep_what_is_typed();
    ui.stop_answering_the_phone();
    end?;
    Ok(())
}

fn main() -> ExitCode {
    let done = if env::args().nth(1).as_deref() == Some("tools") {
        serve_tools()
    } else if let Some(arguments) = arguments() {
        run(&arguments)
    } else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "life-tui: {error}");
            ExitCode::FAILURE
        }
    }
}
