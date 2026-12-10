//! Hologram store, CRUD operations and TOML persistence.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::hologram::{Hologram, HologramSettings};
use crate::line::HologramLine;
use crate::{HologramError, Position, Result};

pub const FORMAT_VERSION: u32 = 1;

fn default_format_version() -> u32 {
    FORMAT_VERSION
}

/// Serialized shape of a hologram configuration file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HologramStore {
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    #[serde(default)]
    pub holograms: BTreeMap<String, Hologram>,
}

impl Default for HologramStore {
    fn default() -> Self {
        Self {
            format_version: FORMAT_VERSION,
            holograms: BTreeMap::new(),
        }
    }
}

/// Owns every hologram on the server and the settings used for new ones.
#[derive(Debug, Clone)]
pub struct HologramManager {
    store: HologramStore,
    source: Option<String>,
    pub default_settings: HologramSettings,
}

impl Default for HologramManager {
    fn default() -> Self {
        Self::new()
    }
}

impl HologramManager {
    pub fn new() -> Self {
        Self {
            store: HologramStore::default(),
            source: None,
            default_settings: HologramSettings::default(),
        }
    }

    pub fn len(&self) -> usize {
        self.store.holograms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.store.holograms.is_empty()
    }

    pub fn names(&self) -> Vec<String> {
        self.store.holograms.keys().cloned().collect()
    }

    pub fn get(&self, name: &str) -> Result<&Hologram> {
        let key = Hologram::normalize_name(name)?;
        self.store
            .holograms
            .get(&key)
            .ok_or(HologramError::NotFound(key))
    }

    pub fn get_mut(&mut self, name: &str) -> Result<&mut Hologram> {
        let key = Hologram::normalize_name(name)?;
        self.store
            .holograms
            .get_mut(&key)
            .ok_or(HologramError::NotFound(key))
    }

    pub fn contains(&self, name: &str) -> Result<bool> {
        let key = Hologram::normalize_name(name)?;
        Ok(self.store.holograms.contains_key(&key))
    }

    pub fn create(
        &mut self,
        name: &str,
        location: Position,
        lines: Vec<HologramLine>,
    ) -> Result<String> {
        let hologram = Hologram::new(name, location, self.default_settings.clone(), lines)?;
        if self.store.holograms.contains_key(&hologram.name) {
            return Err(HologramError::AlreadyExists(hologram.name));
        }
        let name = hologram.name.clone();
        self.store.holograms.insert(name.clone(), hologram);
        Ok(name)
    }

    pub fn delete(&mut self, name: &str) -> Result<Hologram> {
        let key = Hologram::normalize_name(name)?;
        self.store
            .holograms
            .remove(&key)
            .ok_or(HologramError::NotFound(key))
    }

    pub fn move_to(&mut self, name: &str, location: Position) -> Result<()> {
        self.get_mut(name)?.location = location;
        Ok(())
    }

    pub fn set_line(
        &mut self,
        name: &str,
        page: usize,
        line: usize,
        content: HologramLine,
    ) -> Result<()> {
        self.get_mut(name)?.set_line(page, line, content)
    }

    pub fn add_line(&mut self, name: &str, page: usize, content: HologramLine) -> Result<usize> {
        self.get_mut(name)?.add_line(page, content)
    }

    pub fn remove_line(&mut self, name: &str, page: usize, line: usize) -> Result<HologramLine> {
        self.get_mut(name)?.remove_line(page, line)
    }

    pub fn add_page(&mut self, name: &str, lines: Vec<HologramLine>) -> Result<usize> {
        self.get_mut(name)?.add_page(lines)
    }

    pub fn insert_page(
        &mut self,
        name: &str,
        index: usize,
        lines: Vec<HologramLine>,
    ) -> Result<usize> {
        self.get_mut(name)?.insert_page(index, lines)
    }

    pub fn remove_page(&mut self, name: &str, index: usize) -> Result<()> {
        self.get_mut(name)?.remove_page(index)?;
        Ok(())
    }

    pub fn to_toml(&self) -> Result<String> {
        toml::to_string_pretty(&self.store)
            .map_err(|error| HologramError::Storage(error.to_string()))
    }

    /// Replaces the store with a parsed document and remembers it for `reload`.
    pub fn load_toml(&mut self, document: &str) -> Result<usize> {
        let store: HologramStore =
            toml::from_str(document).map_err(|error| HologramError::Storage(error.to_string()))?;
        if store.format_version != FORMAT_VERSION {
            return Err(HologramError::Storage(format!(
                "unsupported format version {} (expected {FORMAT_VERSION})",
                store.format_version
            )));
        }
        for (key, hologram) in &store.holograms {
            hologram.validate()?;
            if key != &hologram.name {
                return Err(HologramError::Storage(format!(
                    "hologram key {key} does not match stored name {}",
                    hologram.name
                )));
            }
        }
        let count = store.holograms.len();
        self.store = store;
        self.source = Some(document.to_string());
        Ok(count)
    }

    /// Drops every hologram and any loaded configuration source.
    pub fn clear(&mut self) {
        self.store = HologramStore::default();
        self.source = None;
    }

    /// Re-reads the last loaded document, mirroring `/dh reload`.
    pub fn reload(&mut self) -> Result<usize> {
        let source = self.source.clone().ok_or_else(|| {
            HologramError::InvalidArgument("no configuration source has been loaded".into())
        })?;
        self.load_toml(&source)
    }
}
