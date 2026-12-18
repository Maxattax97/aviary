//! Optional function-key bindings for primary navigation and queue tools.
use crate::error::{AppError, Result};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::Deserialize;
use std::{collections::HashSet, io::Read, path::PathBuf};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeyBindings {
    inbox: Option<String>,
    notices: Option<String>,
    compose: Option<String>,
    overview: Option<String>,
    history: Option<String>,
    lookup: Option<String>,
    filter: Option<String>,
    search: Option<String>,
    resurfacing: Option<String>,
    linked_reply: Option<String>,
    clarify: Option<String>,
    defer: Option<String>,
    dismiss: Option<String>,
    inbox_reply: Option<String>,
    inbox_handle: Option<String>,
    inbox_handle_reply: Option<String>,
    inbox_read: Option<String>,
    inbox_filter: Option<String>,
    workspace: Option<String>,
}

impl KeyBindings {
    pub fn load() -> Result<Self> {
        let base = match std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            Some(base) => PathBuf::from(base),
            None => match std::env::var_os("HOME").filter(|v| !v.is_empty()) {
                Some(home) => PathBuf::from(home).join(".config"),
                None => return Ok(Self::default()),
            },
        };
        if !base.is_absolute() {
            return Err(AppError::Task(
                "keybinding configuration directory must be absolute".into(),
            ));
        }
        let path = base.join("aviary/keybindings.json");
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(error) => return Err(error.into()),
        };
        let mut data = Vec::new();
        file.take(16_385).read_to_end(&mut data)?;
        if data.len() > 16_384 {
            return Err(AppError::Task(
                "keybinding configuration exceeds 16 KiB".into(),
            ));
        }
        let config: Self = serde_json::from_slice(&data).map_err(|error| {
            AppError::Task(format!("invalid keybinding configuration: {error}"))
        })?;
        let mut used = HashSet::new();
        for (action, binding) in config.entries() {
            if let Some(binding) = binding {
                let number = binding
                    .strip_prefix('F')
                    .and_then(|n| n.parse::<u8>().ok())
                    .filter(|n| (1..=12).contains(n))
                    .filter(|n| binding == &format!("F{n}"))
                    .ok_or_else(|| {
                        AppError::Task(format!(
                            "invalid keybinding for {action}: use F1 through F12"
                        ))
                    })?;
                if !used.insert(number) {
                    return Err(AppError::Task(format!("conflicting keybinding {binding}")));
                }
            }
        }
        Ok(config)
    }

    fn entries(&self) -> [(&'static str, Option<&String>); 19] {
        [
            ("inbox", self.inbox.as_ref()),
            ("notices", self.notices.as_ref()),
            ("compose", self.compose.as_ref()),
            ("overview", self.overview.as_ref()),
            ("history", self.history.as_ref()),
            ("lookup", self.lookup.as_ref()),
            ("filter", self.filter.as_ref()),
            ("search", self.search.as_ref()),
            ("resurfacing", self.resurfacing.as_ref()),
            ("linked_reply", self.linked_reply.as_ref()),
            ("clarify", self.clarify.as_ref()),
            ("defer", self.defer.as_ref()),
            ("dismiss", self.dismiss.as_ref()),
            ("inbox_reply", self.inbox_reply.as_ref()),
            ("inbox_handle", self.inbox_handle.as_ref()),
            ("inbox_handle_reply", self.inbox_handle_reply.as_ref()),
            ("inbox_read", self.inbox_read.as_ref()),
            ("inbox_filter", self.inbox_filter.as_ref()),
            ("workspace", self.workspace.as_ref()),
        ]
    }

    pub fn label(&self, action: &str) -> &str {
        match action {
            "inbox" => self.inbox.as_deref().unwrap_or("i"),
            "notices" => self.notices.as_deref().unwrap_or("n"),
            "compose" => self.compose.as_deref().unwrap_or("m"),
            "overview" => self.overview.as_deref().unwrap_or("v"),
            "history" => self.history.as_deref().unwrap_or("H"),
            "lookup" => self.lookup.as_deref().unwrap_or("g"),
            "filter" => self.filter.as_deref().unwrap_or("F"),
            "search" => self.search.as_deref().unwrap_or("/"),
            "resurfacing" => self.resurfacing.as_deref().unwrap_or("r"),
            "linked_reply" => self.linked_reply.as_deref().unwrap_or("f"),
            "clarify" => self.clarify.as_deref().unwrap_or("C"),
            "defer" => self.defer.as_deref().unwrap_or("d"),
            "dismiss" => self.dismiss.as_deref().unwrap_or("d"),
            "inbox_reply" => self.inbox_reply.as_deref().unwrap_or("r"),
            "inbox_handle" => self.inbox_handle.as_deref().unwrap_or("D"),
            "inbox_handle_reply" => self.inbox_handle_reply.as_deref().unwrap_or("A"),
            "inbox_read" => self.inbox_read.as_deref().unwrap_or("R"),
            "inbox_filter" => self.inbox_filter.as_deref().unwrap_or("U"),
            "workspace" => self.workspace.as_deref().unwrap_or("O"),
            _ => "?",
        }
    }

    pub fn translate(
        &self,
        mut event: KeyEvent,
        decision_view: bool,
        resurfacing: bool,
        inbox_view: bool,
    ) -> Option<KeyEvent> {
        if event.modifiers != KeyModifiers::NONE {
            return Some(event);
        }
        for (action, binding) in self.entries() {
            if (action == "resurfacing" && !decision_view)
                || (action == "filter" && (!decision_view || resurfacing))
                || (action == "linked_reply" && inbox_view)
                || (action == "clarify" && !decision_view)
                || (action == "defer" && !decision_view)
                || (action == "dismiss" && (decision_view || inbox_view))
                || (action == "workspace" && !(decision_view || inbox_view))
                || (matches!(
                    action,
                    "inbox_reply"
                        | "inbox_handle"
                        | "inbox_handle_reply"
                        | "inbox_read"
                        | "inbox_filter"
                ) && !inbox_view)
            {
                continue;
            }
            let canonical = match action {
                "inbox" => 'i',
                "notices" => 'n',
                "compose" => 'm',
                "overview" => 'v',
                "history" => 'H',
                "lookup" => 'g',
                "filter" => 'F',
                "search" => '/',
                "resurfacing" => 'r',
                "linked_reply" => 'f',
                "clarify" => 'C',
                "defer" | "dismiss" => 'd',
                "inbox_reply" => 'r',
                "inbox_handle" => 'D',
                "inbox_handle_reply" => 'A',
                "inbox_read" => 'R',
                "inbox_filter" => 'U',
                "workspace" => 'O',
                _ => continue,
            };
            if let Some(binding) = binding {
                // R remains available for retrying failed reads in every view.
                if event.code == KeyCode::Char(canonical) && action != "inbox_read" {
                    return None;
                }
                if let KeyCode::F(number) = event.code {
                    if binding == &format!("F{number}") {
                        event.code = KeyCode::Char(canonical);
                        return Some(event);
                    }
                }
            }
        }
        Some(event)
    }
}
