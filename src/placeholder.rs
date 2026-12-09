//! Placeholder resolution seam used by lines and click actions.

use std::collections::BTreeMap;

use crate::PlayerId;

/// Resolves placeholders such as `%player%` or `%server_online%` for a viewer.
pub trait PlaceholderResolver {
    fn resolve(&self, player: PlayerId, text: &str) -> String;
}

/// Resolver that leaves text untouched.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LiteralResolver;

impl PlaceholderResolver for LiteralResolver {
    fn resolve(&self, _player: PlayerId, text: &str) -> String {
        text.to_string()
    }
}

/// Deterministic literal replacement resolver, mainly for configuration reloads
/// and tests.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MapResolver {
    entries: BTreeMap<String, String>,
}

impl MapResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, placeholder: impl Into<String>, value: impl Into<String>) -> Self {
        self.entries.insert(placeholder.into(), value.into());
        self
    }

    pub fn insert(&mut self, placeholder: impl Into<String>, value: impl Into<String>) {
        self.entries.insert(placeholder.into(), value.into());
    }
}

impl PlaceholderResolver for MapResolver {
    fn resolve(&self, _player: PlayerId, text: &str) -> String {
        let mut rendered = text.to_string();
        for (placeholder, value) in &self.entries {
            rendered = rendered.replace(placeholder, value);
        }
        rendered
    }
}
