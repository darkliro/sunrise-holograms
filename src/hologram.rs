//! Hologram model: settings, pages, lines and line placement.

use serde::{Deserialize, Serialize};

use crate::action::{ActionEffect, ClickAction, ClickContext};
use crate::line::HologramLine;
use crate::placeholder::PlaceholderResolver;
use crate::{HologramError, Position, Result};

/// Look direction applied to every line of a hologram.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Facing {
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for Facing {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
        }
    }
}

/// Per-hologram placement and refresh configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HologramSettings {
    /// Vertical distance between two lines, in blocks.
    #[serde(default = "default_line_spacing")]
    pub line_spacing: f64,
    /// Vertical offset applied to the first line relative to the base location.
    #[serde(default)]
    pub height_offset: f64,
    #[serde(default)]
    pub facing: Facing,
    /// Maximum distance at which the hologram is sent to a viewer.
    #[serde(default = "default_view_range")]
    pub view_range: f64,
    /// Minimum ticks between text refreshes for a viewer.
    #[serde(default = "default_update_interval")]
    pub update_interval_ticks: u32,
    /// When true, additional lines stack downwards from the base location.
    #[serde(default)]
    pub down_origin: bool,
}

fn default_line_spacing() -> f64 {
    0.25
}

fn default_view_range() -> f64 {
    48.0
}

fn default_update_interval() -> u32 {
    20
}

impl Default for HologramSettings {
    fn default() -> Self {
        Self {
            line_spacing: default_line_spacing(),
            height_offset: 0.0,
            facing: Facing::default(),
            view_range: default_view_range(),
            update_interval_ticks: default_update_interval(),
            down_origin: false,
        }
    }
}

impl HologramSettings {
    pub fn validate(&self) -> Result<()> {
        if !self.line_spacing.is_finite() || self.line_spacing <= 0.0 {
            return Err(HologramError::InvalidArgument(
                "line spacing must be a positive number".into(),
            ));
        }
        if !self.height_offset.is_finite() {
            return Err(HologramError::InvalidArgument(
                "height offset must be finite".into(),
            ));
        }
        if !self.facing.yaw.is_finite() || !self.facing.pitch.is_finite() {
            return Err(HologramError::InvalidArgument(
                "facing angles must be finite".into(),
            ));
        }
        if !self.view_range.is_finite() || self.view_range <= 0.0 {
            return Err(HologramError::InvalidArgument(
                "view range must be a positive number".into(),
            ));
        }
        if self.update_interval_ticks == 0 {
            return Err(HologramError::InvalidArgument(
                "update interval must be at least one tick".into(),
            ));
        }
        Ok(())
    }
}

/// One page of lines. Pages are switched per viewer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    #[serde(default)]
    pub lines: Vec<HologramLine>,
}

impl Page {
    pub fn new(lines: Vec<HologramLine>) -> Result<Self> {
        if lines.is_empty() {
            return Err(HologramError::InvalidArgument(
                "a page needs at least one line".into(),
            ));
        }
        Ok(Self { lines })
    }

    pub fn from_raw(lines: &[&str]) -> Result<Self> {
        let lines = lines
            .iter()
            .map(|line| HologramLine::parse(*line))
            .collect::<Result<Vec<_>>>()?;
        Self::new(lines)
    }
}

/// A multi-line, multi-page hologram anchored at a world position.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hologram {
    pub name: String,
    pub location: Position,
    #[serde(default)]
    pub settings: HologramSettings,
    #[serde(default)]
    pub pages: Vec<Page>,
    #[serde(default)]
    pub click_actions: Vec<ClickAction>,
}

impl Hologram {
    pub fn new(
        name: impl Into<String>,
        location: Position,
        settings: HologramSettings,
        lines: Vec<HologramLine>,
    ) -> Result<Self> {
        let name = Self::normalize_name(&name.into())?;
        settings.validate()?;
        let page = Page::new(lines)?;
        Ok(Self {
            name,
            location,
            settings,
            pages: vec![page],
            click_actions: Vec::new(),
        })
    }

    pub fn normalize_name(name: &str) -> Result<String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(HologramError::InvalidArgument(
                "hologram name cannot be empty".into(),
            ));
        }
        if !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(HologramError::InvalidArgument(format!(
                "hologram name may only contain letters, digits, '_' and '-': {trimmed}"
            )));
        }
        Ok(trimmed.to_ascii_lowercase())
    }

    pub fn validate(&self) -> Result<()> {
        if Self::normalize_name(&self.name)? != self.name {
            return Err(HologramError::InvalidArgument(format!(
                "hologram name is not normalized: {}",
                self.name
            )));
        }
        self.settings.validate()?;
        if self.pages.is_empty() {
            return Err(HologramError::InvalidArgument(
                "a hologram needs at least one page".into(),
            ));
        }
        if self.pages.iter().any(|page| page.lines.is_empty()) {
            return Err(HologramError::InvalidArgument(
                "every page needs at least one line".into(),
            ));
        }
        Ok(())
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    pub fn page(&self, page: usize) -> Result<&Page> {
        self.pages
            .get(page)
            .ok_or_else(|| HologramError::PageOutOfRange {
                name: self.name.clone(),
                page: page + 1,
                pages: self.pages.len(),
            })
    }

    pub fn page_mut(&mut self, page: usize) -> Result<&mut Page> {
        let pages = self.pages.len();
        self.pages
            .get_mut(page)
            .ok_or_else(|| HologramError::PageOutOfRange {
                name: self.name.clone(),
                page: page + 1,
                pages,
            })
    }

    /// Position of a line on the active page. Lines stack up by default and
    /// downwards when `down_origin` is set.
    pub fn line_position(&self, line: usize) -> Position {
        let direction = if self.settings.down_origin { -1.0 } else { 1.0 };
        let offset =
            self.settings.height_offset + direction * self.settings.line_spacing * line as f64;
        self.location.offset_y(offset)
    }

    pub fn is_in_view(&self, position: &Position) -> bool {
        position
            .distance_squared(&self.location)
            .is_some_and(|distance| distance <= self.settings.view_range * self.settings.view_range)
    }

    pub fn set_click_actions(&mut self, actions: Vec<ClickAction>) {
        self.click_actions = actions;
    }

    pub fn add_click_action(&mut self, action: ClickAction) {
        self.click_actions.push(action);
    }

    /// Runs every click action attached to the hologram for one viewer.
    pub fn click(
        &self,
        context: &ClickContext<'_>,
        viewer_page: usize,
        resolver: &dyn PlaceholderResolver,
    ) -> Result<Vec<ActionEffect>> {
        let mut effects = Vec::new();
        for action in &self.click_actions {
            effects.extend(action.execute(context, self.pages.len(), viewer_page, resolver)?);
        }
        Ok(effects)
    }

    pub fn set_line(&mut self, page: usize, line: usize, content: HologramLine) -> Result<()> {
        let name = self.name.clone();
        let page_ref = self.page_mut(page)?;
        let lines = page_ref.lines.len();
        let slot = page_ref
            .lines
            .get_mut(line)
            .ok_or_else(|| HologramError::LineOutOfRange {
                name,
                page: page + 1,
                line: line + 1,
                lines,
            })?;
        *slot = content;
        Ok(())
    }

    pub fn add_line(&mut self, page: usize, content: HologramLine) -> Result<usize> {
        let page_ref = self.page_mut(page)?;
        page_ref.lines.push(content);
        Ok(page_ref.lines.len() - 1)
    }

    pub fn remove_line(&mut self, page: usize, line: usize) -> Result<HologramLine> {
        let name = self.name.clone();
        let page_ref = self.page_mut(page)?;
        if page_ref.lines.len() <= 1 {
            return Err(HologramError::InvalidArgument(
                "a page needs at least one line".into(),
            ));
        }
        let lines = page_ref.lines.len();
        if line >= lines {
            return Err(HologramError::LineOutOfRange {
                name,
                page: page + 1,
                line: line + 1,
                lines,
            });
        }
        Ok(page_ref.lines.remove(line))
    }

    pub fn add_page(&mut self, lines: Vec<HologramLine>) -> Result<usize> {
        let page = Page::new(lines)?;
        self.pages.push(page);
        Ok(self.pages.len() - 1)
    }

    pub fn insert_page(&mut self, index: usize, lines: Vec<HologramLine>) -> Result<usize> {
        if index > self.pages.len() {
            return Err(HologramError::PageOutOfRange {
                name: self.name.clone(),
                page: index + 1,
                pages: self.pages.len(),
            });
        }
        let page = Page::new(lines)?;
        self.pages.insert(index, page);
        Ok(index)
    }

    pub fn remove_page(&mut self, index: usize) -> Result<Page> {
        if self.pages.len() <= 1 {
            return Err(HologramError::InvalidArgument(
                "a hologram needs at least one page".into(),
            ));
        }
        if index >= self.pages.len() {
            return Err(HologramError::PageOutOfRange {
                name: self.name.clone(),
                page: index + 1,
                pages: self.pages.len(),
            });
        }
        Ok(self.pages.remove(index))
    }
}
