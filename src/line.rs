//! Hologram line contents: plain text, `#ICON:<item>` and `#HEAD:<player>`.

use serde::{Deserialize, Serialize};

use crate::placeholder::PlaceholderResolver;
use crate::{HologramError, PlayerId, Result};

/// A single raw line as stored in configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HologramLine {
    raw: String,
}

/// Parsed meaning of a raw line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineContent {
    Text(String),
    Icon(String),
    Head(String),
}

/// What a viewer should see for a resolved line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedLine {
    /// Text display, possibly containing legacy color codes.
    Text(String),
    /// Item stack rendered as a floating icon.
    Item(String),
    /// Player head rendered from a name.
    Head(String),
}

impl HologramLine {
    pub fn parse(raw: impl Into<String>) -> Result<Self> {
        let raw = raw.into();
        if raw.trim().is_empty() {
            return Err(HologramError::InvalidArgument(
                "hologram line cannot be empty".into(),
            ));
        }
        if let Some(item) = raw.trim().strip_prefix("#ICON:")
            && item.trim().is_empty()
        {
            return Err(HologramError::InvalidArgument(
                "#ICON requires an item id".into(),
            ));
        }
        if let Some(player) = raw.trim().strip_prefix("#HEAD:")
            && player.trim().is_empty()
        {
            return Err(HologramError::InvalidArgument(
                "#HEAD requires a player name".into(),
            ));
        }
        Ok(Self { raw })
    }

    pub fn raw(&self) -> &str {
        &self.raw
    }

    pub fn content(&self) -> LineContent {
        if let Some(item) = self.raw.strip_prefix("#ICON:") {
            return LineContent::Icon(item.trim().to_string());
        }
        if let Some(player) = self.raw.strip_prefix("#HEAD:") {
            return LineContent::Head(player.trim().to_string());
        }
        LineContent::Text(self.raw.clone())
    }

    /// Resolves placeholders and maps the parsed content to its render form.
    pub fn render(&self, resolver: &dyn PlaceholderResolver, player: PlayerId) -> RenderedLine {
        match self.content() {
            LineContent::Text(text) => RenderedLine::Text(resolver.resolve(player, &text)),
            LineContent::Icon(item) => RenderedLine::Item(resolver.resolve(player, &item)),
            LineContent::Head(name) => RenderedLine::Head(resolver.resolve(player, &name)),
        }
    }
}
