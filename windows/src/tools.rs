//! Everyday tools on the dock: a shelf for files, what was copied, the weather and system stats.

use crate::{clips::Clips, config::Config, stats::Stats};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Stats,
    Clipboard,
}

impl Tool {
    pub fn key(self) -> &'static str {
        match self {
            Tool::Stats => "&stats",
            Tool::Clipboard => "&clipboard",
        }
    }

    pub fn enabled(self, config: &Config) -> bool {
        match self {
            Tool::Stats => config.stats,
            Tool::Clipboard => config.clipboard,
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
}

#[derive(Default)]
pub struct Tools {
    pub stats: Stats,
    pub clips: Clips,
}

impl Tools {
    /// In the order they stand on the dock
    pub fn ids(config: &Config) -> Vec<Tool> {
        [Tool::Stats, Tool::Clipboard].into_iter().filter(|t| t.enabled(config)).collect()
    }

    pub fn name_of(&self, tool: Tool, config: &Config) -> String {
        match tool {
            Tool::Stats => self.stats.summary(),
            Tool::Clipboard => if config.clipboard_paused { "Clipboard, paused".into() } else { "Clipboard".into() },
        }
    }
}
