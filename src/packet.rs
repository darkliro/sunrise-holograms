//! Per-viewer visibility culling and packet diffs.

use std::collections::BTreeMap;

use crate::hologram::Hologram;
use crate::line::RenderedLine;
use crate::placeholder::PlaceholderResolver;
use crate::{EntityId, HologramError, PlayerId, Position, Result};

/// A packet a platform adapter has to send to one viewer.
#[derive(Debug, Clone, PartialEq)]
pub enum Packet {
    SpawnLine {
        entity_id: EntityId,
        line: usize,
        appearance: RenderedLine,
        position: Position,
        yaw: f32,
        pitch: f32,
    },
    UpdateLine {
        entity_id: EntityId,
        line: usize,
        appearance: RenderedLine,
    },
    MoveLine {
        entity_id: EntityId,
        line: usize,
        position: Position,
    },
    DespawnLine {
        entity_id: EntityId,
        line: usize,
    },
}

/// Viewer data needed to render a hologram.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerContext<'a> {
    pub player: PlayerId,
    pub position: &'a Position,
}

#[derive(Debug, Clone, PartialEq)]
struct SpawnedLine {
    entity_id: EntityId,
    appearance: RenderedLine,
    position: Position,
}

/// Per-viewer state: active page and what is currently spawned.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewerState {
    page: usize,
    spawned: BTreeMap<usize, SpawnedLine>,
    last_text_update_tick: Option<u64>,
}

impl ViewerState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page(&self) -> usize {
        self.page
    }

    pub fn set_page(&mut self, page: usize, page_count: usize) -> Result<()> {
        if page_count == 0 {
            return Err(HologramError::InvalidArgument(
                "hologram has no pages".into(),
            ));
        }
        if page >= page_count {
            return Err(HologramError::InvalidArgument(format!(
                "page {} out of range (hologram has {page_count} pages)",
                page + 1
            )));
        }
        self.page = page;
        Ok(())
    }

    pub fn spawned_lines(&self) -> usize {
        self.spawned.len()
    }
}

/// Owns entity ids and produces packet diffs for every viewer.
#[derive(Debug, Clone)]
pub struct HologramRuntime {
    next_entity_id: EntityId,
}

impl Default for HologramRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl HologramRuntime {
    pub fn new() -> Self {
        Self { next_entity_id: 1 }
    }

    fn allocate(&mut self) -> EntityId {
        let id = self.next_entity_id;
        self.next_entity_id += 1;
        id
    }

    /// Computes the packets that move `viewer` from its current state to the
    /// rendered hologram state. Culling despawns everything when the viewer is
    /// out of range or in another world. Text refreshes respect the hologram's
    /// update interval; spawns, moves and despawns are immediate.
    pub fn render(
        &mut self,
        hologram: &Hologram,
        viewer: &mut ViewerState,
        context: &ViewerContext<'_>,
        resolver: &dyn PlaceholderResolver,
        tick: u64,
    ) -> Vec<Packet> {
        let mut packets = Vec::new();
        if !hologram.is_in_view(context.position) {
            self.despawn_all(viewer, &mut packets);
            return packets;
        }
        if hologram.pages.is_empty() {
            self.despawn_all(viewer, &mut packets);
            return packets;
        }

        if viewer.page >= hologram.pages.len() {
            viewer.page = hologram.pages.len() - 1;
        }
        let page = &hologram.pages[viewer.page];
        let interval = u64::from(hologram.settings.update_interval_ticks);
        let refresh = viewer
            .last_text_update_tick
            .is_none_or(|last| tick.saturating_sub(last) >= interval);

        let stale: Vec<usize> = viewer
            .spawned
            .keys()
            .copied()
            .filter(|line| *line >= page.lines.len())
            .collect();
        for line in stale {
            if let Some(spawned) = viewer.spawned.remove(&line) {
                packets.push(Packet::DespawnLine {
                    entity_id: spawned.entity_id,
                    line,
                });
            }
        }

        let mut refreshed = false;
        for (line, content) in page.lines.iter().enumerate() {
            let appearance = content.render(resolver, context.player);
            let position = hologram.line_position(line);
            let yaw = hologram.settings.facing.yaw;
            let pitch = hologram.settings.facing.pitch;
            match viewer.spawned.get(&line).cloned() {
                None => {
                    let entity_id = self.allocate();
                    packets.push(Packet::SpawnLine {
                        entity_id,
                        line,
                        appearance: appearance.clone(),
                        position: position.clone(),
                        yaw,
                        pitch,
                    });
                    viewer.spawned.insert(
                        line,
                        SpawnedLine {
                            entity_id,
                            appearance,
                            position,
                        },
                    );
                    refreshed = true;
                }
                Some(spawned) if !same_kind(&spawned.appearance, &appearance) => {
                    packets.push(Packet::DespawnLine {
                        entity_id: spawned.entity_id,
                        line,
                    });
                    let entity_id = self.allocate();
                    packets.push(Packet::SpawnLine {
                        entity_id,
                        line,
                        appearance: appearance.clone(),
                        position: position.clone(),
                        yaw,
                        pitch,
                    });
                    viewer.spawned.insert(
                        line,
                        SpawnedLine {
                            entity_id,
                            appearance,
                            position,
                        },
                    );
                    refreshed = true;
                }
                Some(spawned) => {
                    if spawned.position != position {
                        packets.push(Packet::MoveLine {
                            entity_id: spawned.entity_id,
                            line,
                            position: position.clone(),
                        });
                        if let Some(entry) = viewer.spawned.get_mut(&line) {
                            entry.position = position;
                        }
                    }
                    if spawned.appearance != appearance && refresh {
                        packets.push(Packet::UpdateLine {
                            entity_id: spawned.entity_id,
                            line,
                            appearance: appearance.clone(),
                        });
                        if let Some(entry) = viewer.spawned.get_mut(&line) {
                            entry.appearance = appearance;
                        }
                        refreshed = true;
                    }
                }
            }
        }

        if refreshed {
            viewer.last_text_update_tick = Some(tick);
        }
        packets
    }

    fn despawn_all(&mut self, viewer: &mut ViewerState, packets: &mut Vec<Packet>) {
        for (line, spawned) in std::mem::take(&mut viewer.spawned) {
            packets.push(Packet::DespawnLine {
                entity_id: spawned.entity_id,
                line,
            });
        }
        viewer.last_text_update_tick = None;
    }
}

fn same_kind(left: &RenderedLine, right: &RenderedLine) -> bool {
    matches!(
        (left, right),
        (RenderedLine::Text(_), RenderedLine::Text(_))
            | (RenderedLine::Item(_), RenderedLine::Item(_))
            | (RenderedLine::Head(_), RenderedLine::Head(_))
    )
}
