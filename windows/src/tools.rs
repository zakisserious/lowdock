//! Everyday tools on the dock: a shelf for files, what was copied, the weather and system stats.

use crate::{
    clips::Clips,
    config::Config,
    stats::Stats,
    shelf::Shelf,
    weather::{self, PlaceSearch, Weather},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Weather,
    Stats,
    Clipboard,
    Shelf,
}

impl Tool {
    pub fn key(self) -> &'static str {
        match self {
            Tool::Weather => "&weather",
            Tool::Stats => "&stats",
            Tool::Clipboard => "&clipboard",
            Tool::Shelf => "&shelf",
        }
    }

    pub fn enabled(self, config: &Config) -> bool {
        match self {
            Tool::Weather => config.weather,
            Tool::Stats => config.stats,
            Tool::Clipboard => config.clipboard,
            Tool::Shelf => config.shelf,
        }
    }
}

/// What a click on something in a tool's popup or the settings does
#[derive(Clone, Debug)]
pub enum Action {
    Clip(usize),
    RemoveClip(usize),
    ClearClips,
    PauseClips,
    StatsTaskManager,
    OpenSettings,
    PlaceField,
    ChoosePlace(usize),
    ShelfFile(usize),
    RemoveShelf(usize),
    ClearShelf,
}

#[derive(Default)]
pub struct Tools {
    pub weather: Weather,
    pub place: PlaceSearch,
    pub stats: Stats,
    pub clips: Clips,
    pub shelf: Shelf,
}

impl Tools {
    /// In the order they stand on the dock
    pub fn ids(config: &Config) -> Vec<Tool> {
        [Tool::Weather, Tool::Stats, Tool::Clipboard, Tool::Shelf].into_iter().filter(|t| t.enabled(config)).collect()
    }

    pub fn name_of(&self, tool: Tool, config: &Config) -> String {
        match tool {
            Tool::Weather => {
                let Some(place) = &config.weather_place else { return "Weather".into() };
                let short = place.name.split(',').next().unwrap_or(&place.name).trim();
                match &self.weather.now {
                    Some(now) => format!("{}, {} in {short}", weather::degrees(now.warmth, config.weather_fahrenheit), weather::say(now.code).to_lowercase()),
                    None => format!("Weather in {short}"),
                }
            }
            Tool::Stats => self.stats.summary(),
            Tool::Clipboard => if config.clipboard_paused { "Clipboard, paused".into() } else { "Clipboard".into() },
            Tool::Shelf => {
                let n = self.shelf.files.len();
                if n == 0 { "Shelf".into() } else { format!("Shelf, {n} file{}", if n == 1 { "" } else { "s" }) }
            }
        }
    }
}
