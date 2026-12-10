//! `sunrise-holograms`: DecentHolograms-parity hologram engine for Sunrise servers.
//!
//! The crate is server-agnostic. It models holograms, per-viewer sessions and the
//! packets a platform adapter has to send, so placement, visibility and click
//! handling stay pure and testable.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod action;
pub mod command;
pub mod hologram;
pub mod line;
pub mod manager;
pub mod packet;
pub mod placeholder;
pub mod sdk_plugin;

pub use sdk_plugin::{HologramService, HologramsPlugin};

/// Unique player identifier (128-bit UUID).
pub use sunrise_plugin_sdk as sdk;
pub use sunrise_plugin_sdk::identity::PlayerId as SdkPlayerId;
pub use sunrise_plugin_sdk::permission::PermissionProvider as SdkPermissionProvider;
pub use sunrise_plugin_sdk::spatial::Location as SdkLocation;

pub type PlayerId = u128;

/// Opaque entity id owned by the packet layer.
pub type EntityId = u64;

/// World position in block coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub world: String,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Position {
    pub fn new(world: impl Into<String>, x: f64, y: f64, z: f64) -> Self {
        Self {
            world: world.into(),
            x,
            y,
            z,
        }
    }

    pub fn offset_y(&self, delta: f64) -> Self {
        Self {
            y: self.y + delta,
            ..self.clone()
        }
    }

    /// Squared distance in the same world, or `None` when the worlds differ.
    pub fn distance_squared(&self, other: &Self) -> Option<f64> {
        if self.world != other.world {
            return None;
        }
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        Some(dx * dx + dy * dy + dz * dz)
    }
}

impl From<&sunrise_plugin_sdk::spatial::Location> for Position {
    fn from(loc: &sunrise_plugin_sdk::spatial::Location) -> Self {
        Self {
            world: loc.world.as_str().to_owned(),
            x: loc.x,
            y: loc.y,
            z: loc.z,
        }
    }
}

impl From<sunrise_plugin_sdk::spatial::Location> for Position {
    fn from(loc: sunrise_plugin_sdk::spatial::Location) -> Self {
        Self::from(&loc)
    }
}

impl TryFrom<&Position> for sunrise_plugin_sdk::spatial::Location {
    type Error = sunrise_plugin_sdk::error::SdkError;

    fn try_from(pos: &Position) -> std::result::Result<Self, Self::Error> {
        let world = sunrise_plugin_sdk::identity::WorldId::new(&pos.world)?;
        Ok(Self::new(world, pos.x, pos.y, pos.z, 0.0, 0.0))
    }
}

/// Core error type shared across `sunrise-holograms` subsystems.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum HologramError {
    #[error("hologram not found: {0}")]
    NotFound(String),
    #[error("hologram already exists: {0}")]
    AlreadyExists(String),
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("page {page} out of range for {name} (has {pages} pages)")]
    PageOutOfRange {
        name: String,
        page: usize,
        pages: usize,
    },
    #[error("line {line} out of range for {name} page {page} (has {lines} lines)")]
    LineOutOfRange {
        name: String,
        page: usize,
        line: usize,
        lines: usize,
    },
    #[error("storage error: {0}")]
    Storage(String),
}

pub type Result<T> = std::result::Result<T, HologramError>;

pub(crate) fn invalid_argument(message: impl Into<String>) -> HologramError {
    HologramError::InvalidArgument(message.into())
}

#[cfg(test)]
mod sdk_bridge_tests {
    use super::*;
    use crate::command::{PermissionProvider, SdkPermissionAdapter};
    use sunrise_plugin_sdk::identity::WorldId;
    use sunrise_plugin_sdk::permission::{AllowAll, DenyAll, MapPermissionProvider, Tristate};

    #[test]
    fn position_and_sdk_location_round_trip() {
        let pos = Position::new("overworld", 1.5, 64.0, -3.25);
        let loc = match SdkLocation::try_from(&pos) {
            Ok(loc) => loc,
            Err(error) => panic!("valid world id: {error}"),
        };
        let overworld = match WorldId::new("overworld") {
            Ok(world) => world,
            Err(error) => panic!("valid world id: {error}"),
        };
        assert_eq!(loc.world, overworld);
        assert_eq!(Position::from(&loc), pos);
        assert_eq!(Position::from(loc), pos);
    }

    #[test]
    fn sdk_permission_adapter_delegates_to_sdk_provider() {
        let mut perms = MapPermissionProvider::new();
        let player: PlayerId = 42;
        perms.set(SdkPlayerId::new(player), "dh.admin", Tristate::True);

        let adapter = SdkPermissionAdapter::new(player, &perms);
        assert!(adapter.has_permission("dh.admin"));
        assert!(!adapter.has_permission("dh.other"));

        assert!(SdkPermissionAdapter::new(player, &AllowAll).has_permission("dh.any"));
        assert!(!SdkPermissionAdapter::new(player, &DenyAll).has_permission("dh.any"));
    }
}
