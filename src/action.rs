//! Click actions attached to holograms, plus their resolved effects.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::placeholder::PlaceholderResolver;
use crate::{HologramError, PlayerId, Result};

/// Action triggered when a viewer clicks a hologram line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickAction {
    NextPage,
    PrevPage,
    /// Target page, stored 1-based as written in configuration.
    Page(usize),
    Command(String),
    Console(String),
    Message(String),
}

impl ClickAction {
    /// Canonical configuration spelling, e.g. `PAGE:2` or `COMMAND:/spawn`.
    pub fn as_str(&self) -> String {
        match self {
            Self::NextPage => "NEXT_PAGE".to_string(),
            Self::PrevPage => "PREV_PAGE".to_string(),
            Self::Page(page) => format!("PAGE:{page}"),
            Self::Command(command) => format!("COMMAND:{command}"),
            Self::Console(command) => format!("CONSOLE:{command}"),
            Self::Message(message) => format!("MESSAGE:{message}"),
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(HologramError::InvalidArgument(
                "click action cannot be empty".into(),
            ));
        }
        if raw.eq_ignore_ascii_case("NEXT_PAGE") {
            return Ok(Self::NextPage);
        }
        if raw.eq_ignore_ascii_case("PREV_PAGE") {
            return Ok(Self::PrevPage);
        }
        let Some((kind, payload)) = raw.split_once(':') else {
            return Err(HologramError::InvalidArgument(format!(
                "unknown click action: {raw}"
            )));
        };
        let payload = payload.trim();
        match kind.trim().to_ascii_uppercase().as_str() {
            "PAGE" => {
                let page: usize = payload.parse().map_err(|_| {
                    HologramError::InvalidArgument(format!("PAGE needs a number, got: {payload}"))
                })?;
                if page == 0 {
                    return Err(HologramError::InvalidArgument(
                        "PAGE indexes are 1-based".into(),
                    ));
                }
                Ok(Self::Page(page))
            }
            "COMMAND" => non_empty(Self::Command, payload, "COMMAND"),
            "CONSOLE" => non_empty(Self::Console, payload, "CONSOLE"),
            "MESSAGE" => non_empty(Self::Message, payload, "MESSAGE"),
            other => Err(HologramError::InvalidArgument(format!(
                "unknown click action: {other}"
            ))),
        }
    }

    /// Resolves the action for one click. Page actions return a page switch,
    /// the rest return commands or a chat message.
    pub fn execute(
        &self,
        context: &ClickContext<'_>,
        page_count: usize,
        current_page: usize,
        resolver: &dyn PlaceholderResolver,
    ) -> Result<Vec<ActionEffect>> {
        let effects = match self {
            Self::NextPage => {
                if page_count == 0 {
                    return Err(HologramError::InvalidArgument(
                        "hologram has no pages".into(),
                    ));
                }
                vec![ActionEffect::SwitchPage((current_page + 1) % page_count)]
            }
            Self::PrevPage => {
                if page_count == 0 {
                    return Err(HologramError::InvalidArgument(
                        "hologram has no pages".into(),
                    ));
                }
                let previous = if current_page == 0 {
                    page_count - 1
                } else {
                    current_page - 1
                };
                vec![ActionEffect::SwitchPage(previous)]
            }
            Self::Page(page) => {
                let target = page.checked_sub(1).ok_or_else(|| {
                    HologramError::InvalidArgument("PAGE indexes are 1-based".into())
                })?;
                if target >= page_count {
                    return Err(HologramError::InvalidArgument(format!(
                        "page {page} out of range (hologram has {page_count} pages)"
                    )));
                }
                vec![ActionEffect::SwitchPage(target)]
            }
            Self::Command(command) => vec![ActionEffect::PlayerCommand(resolve_text(
                resolver, context, command,
            ))],
            Self::Console(command) => vec![ActionEffect::ConsoleCommand(resolve_text(
                resolver, context, command,
            ))],
            Self::Message(message) => vec![ActionEffect::Message(resolve_text(
                resolver, context, message,
            ))],
        };
        Ok(effects)
    }
}

fn non_empty(make: fn(String) -> ClickAction, payload: &str, kind: &str) -> Result<ClickAction> {
    if payload.is_empty() {
        return Err(HologramError::InvalidArgument(format!(
            "{kind} needs a payload"
        )));
    }
    Ok(make(payload.to_string()))
}

/// Viewer data available while executing a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClickContext<'a> {
    pub player: PlayerId,
    pub player_name: &'a str,
}

/// Result of a click that the platform adapter has to carry out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionEffect {
    /// Switch the clicking viewer to a zero-based page.
    SwitchPage(usize),
    /// Run a command as the player.
    PlayerCommand(String),
    /// Run a command from the console.
    ConsoleCommand(String),
    /// Send a chat message to the player.
    Message(String),
}

fn resolve_text(
    resolver: &dyn PlaceholderResolver,
    context: &ClickContext<'_>,
    text: &str,
) -> String {
    resolver
        .resolve(context.player, text)
        .replace("%player%", context.player_name)
}

impl Serialize for ClickAction {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.as_str())
    }
}

impl<'de> Deserialize<'de> for ClickAction {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}
