//! Everyday tools on the dock: a shelf for files, what was copied, the weather and system stats.

use crate::{clips::Clips, config::Config};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Clipboard,
}

impl Tool {
    pub fn key(self) -> &'static str {
        match self {
            Tool::Clipboard => "&clipboard",
        }
    }

    pub fn enabled(self, config: &Config) -> bool {
        match self {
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
}

#[derive(Default)]
pub struct Tools {
    pub clips: Clips,
}

impl Tools {
    /// In the order they stand on the dock
    pub fn ids(config: &Config) -> Vec<Tool> {
        [Tool::Clipboard].into_iter().filter(|t| t.enabled(config)).collect()
    }

    pub fn name_of(&self, tool: Tool, config: &Config) -> String {
        match tool {
            Tool::Clipboard => if config.clipboard_paused { "Clipboard, paused".into() } else { "Clipboard".into() },
        }
    }
}
