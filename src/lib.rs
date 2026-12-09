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

/// Unique player identifier (128-bit UUID).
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
