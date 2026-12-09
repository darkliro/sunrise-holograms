use std::cell::RefCell;

use sunrise_holograms::hologram::{Hologram, HologramSettings};
use sunrise_holograms::line::HologramLine;
use sunrise_holograms::packet::{HologramRuntime, Packet, ViewerContext, ViewerState};
use sunrise_holograms::placeholder::{LiteralResolver, PlaceholderResolver};
use sunrise_holograms::{PlayerId, Position};

const PLAYER: PlayerId = 7;

fn line(raw: &str) -> HologramLine {
    HologramLine::parse(raw).expect("line should parse")
}

fn settings() -> HologramSettings {
    HologramSettings {
        update_interval_ticks: 1,
        ..HologramSettings::default()
    }
}

fn hologram(settings: HologramSettings, pages: &[&[&str]]) -> Hologram {
    let mut pages = pages.iter().map(|lines| {
        lines
            .iter()
            .map(|raw| line(raw))
            .collect::<Vec<HologramLine>>()
    });
    let first = pages.next().expect("at least one page");
    let mut hologram = Hologram::new(
        "Spawn",
        Position::new("world", 10.0, 64.0, 10.0),
        settings,
        first,
    )
    .expect("hologram should build");
    for page in pages {
        hologram.add_page(page).expect("page should be added");
    }
    hologram
}

fn context(position: &Position) -> ViewerContext<'_> {
    ViewerContext {
        player: PLAYER,
        position,
    }
}

#[test]
fn viewer_culls_by_world_and_range() {
    let hologram = hologram(settings(), &[&["line"]]);
    let mut runtime = HologramRuntime::new();
    let mut viewer = ViewerState::new();

    let near = Position::new("world", 10.0, 64.0, 20.0);
    let packets = runtime.render(&hologram, &mut viewer, &context(&near), &LiteralResolver, 0);
    assert_eq!(packets.len(), 1);
    assert!(matches!(packets[0], Packet::SpawnLine { line: 0, .. }));
    assert_eq!(viewer.spawned_lines(), 1);

    let far = Position::new("world", 200.0, 64.0, 10.0);
    let packets = runtime.render(&hologram, &mut viewer, &context(&far), &LiteralResolver, 1);
    assert_eq!(packets.len(), 1);
    assert!(matches!(packets[0], Packet::DespawnLine { line: 0, .. }));
    assert_eq!(viewer.spawned_lines(), 0);

    let other_world = Position::new("nether", 10.0, 64.0, 10.0);
    assert!(
        runtime
            .render(
                &hologram,
                &mut viewer,
                &context(&other_world),
                &LiteralResolver,
                2
            )
            .is_empty()
    );
    assert_eq!(viewer.spawned_lines(), 0);
}

#[test]
fn page_switch_diff_rebuilds_lines() {
    let hologram = hologram(settings(), &[&["page one a", "page one b"], &["page two"]]);
    let mut runtime = HologramRuntime::new();
    let mut viewer = ViewerState::new();
    let position = Position::new("world", 10.0, 64.0, 10.0);

    let packets = runtime.render(
        &hologram,
        &mut viewer,
        &context(&position),
        &LiteralResolver,
        0,
    );
    assert_eq!(packets.len(), 2);
    assert!(matches!(packets[0], Packet::SpawnLine { line: 0, .. }));
    assert!(matches!(packets[1], Packet::SpawnLine { line: 1, .. }));

    viewer
        .set_page(1, hologram.page_count())
        .expect("page should switch");
    let packets = runtime.render(
        &hologram,
        &mut viewer,
        &context(&position),
        &LiteralResolver,
        1,
    );
    assert_eq!(packets.len(), 2);
    assert!(matches!(packets[0], Packet::DespawnLine { line: 1, .. }));
    assert!(matches!(
        &packets[1],
        Packet::UpdateLine {
            line: 0,
            appearance: sunrise_holograms::line::RenderedLine::Text(text),
            ..
        } if text == "page two"
    ));
    assert_eq!(viewer.spawned_lines(), 1);

    viewer
        .set_page(0, hologram.page_count())
        .expect("page should switch");
    let packets = runtime.render(
        &hologram,
        &mut viewer,
        &context(&position),
        &LiteralResolver,
        2,
    );
    assert_eq!(packets.len(), 2);
    assert!(matches!(
        &packets[0],
        Packet::UpdateLine {
            line: 0,
            appearance: sunrise_holograms::line::RenderedLine::Text(text),
            ..
        } if text == "page one a"
    ));
    assert!(matches!(packets[1], Packet::SpawnLine { line: 1, .. }));
}

struct SwappingResolver(RefCell<String>);

impl PlaceholderResolver for SwappingResolver {
    fn resolve(&self, _player: PlayerId, text: &str) -> String {
        text.replace("%v%", &self.0.borrow())
    }
}

#[test]
fn text_updates_respect_update_interval() {
    let hologram = hologram(
        HologramSettings {
            update_interval_ticks: 20,
            ..HologramSettings::default()
        },
        &[&["%v%"]],
    );
    let resolver = SwappingResolver(RefCell::new("one".into()));
    let mut runtime = HologramRuntime::new();
    let mut viewer = ViewerState::new();
    let position = Position::new("world", 10.0, 64.0, 10.0);

    let packets = runtime.render(&hologram, &mut viewer, &context(&position), &resolver, 0);
    assert_eq!(packets.len(), 1);

    *resolver.0.borrow_mut() = "two".into();
    for tick in [5, 19] {
        let packets = runtime.render(&hologram, &mut viewer, &context(&position), &resolver, tick);
        assert!(packets.is_empty(), "tick {tick} should not refresh yet");
    }

    let packets = runtime.render(&hologram, &mut viewer, &context(&position), &resolver, 20);
    assert_eq!(packets.len(), 1);
    assert!(matches!(
        &packets[0],
        Packet::UpdateLine {
            appearance: sunrise_holograms::line::RenderedLine::Text(text),
            ..
        } if text == "two"
    ));
}

#[test]
fn diff_spawns_moves_and_despawns_lines() {
    let mut hologram = hologram(settings(), &[&["first", "second"]]);
    let mut runtime = HologramRuntime::new();
    let mut viewer = ViewerState::new();
    let position = Position::new("world", 10.0, 64.0, 10.0);

    let packets = runtime.render(
        &hologram,
        &mut viewer,
        &context(&position),
        &LiteralResolver,
        0,
    );
    assert_eq!(packets.len(), 2);
    let first_id = match packets[0] {
        Packet::SpawnLine { entity_id, .. } => entity_id,
        _ => panic!("expected spawn"),
    };

    hologram.location = hologram.location.offset_y(2.0);
    let packets = runtime.render(
        &hologram,
        &mut viewer,
        &context(&position),
        &LiteralResolver,
        1,
    );
    assert_eq!(packets.len(), 2);
    for packet in &packets {
        assert!(matches!(packet, Packet::MoveLine { .. }));
    }
    assert!(matches!(
        packets[0],
        Packet::MoveLine { entity_id, .. } if entity_id == first_id
    ));

    hologram
        .add_line(0, line("third"))
        .expect("line should append");
    let packets = runtime.render(
        &hologram,
        &mut viewer,
        &context(&position),
        &LiteralResolver,
        2,
    );
    assert_eq!(packets.len(), 1);
    assert!(matches!(packets[0], Packet::SpawnLine { line: 2, .. }));

    hologram.remove_line(0, 2).expect("line should be removed");
    let packets = runtime.render(
        &hologram,
        &mut viewer,
        &context(&position),
        &LiteralResolver,
        3,
    );
    assert_eq!(packets.len(), 1);
    assert!(matches!(packets[0], Packet::DespawnLine { line: 2, .. }));
    assert_eq!(viewer.spawned_lines(), 2);
}

#[test]
fn per_viewer_pages_are_independent() {
    let hologram = hologram(settings(), &[&["first"], &["second"]]);
    let mut runtime = HologramRuntime::new();
    let mut alice = ViewerState::new();
    let mut bob = ViewerState::new();
    let position = Position::new("world", 10.0, 64.0, 10.0);

    runtime.render(
        &hologram,
        &mut alice,
        &context(&position),
        &LiteralResolver,
        0,
    );
    runtime.render(
        &hologram,
        &mut bob,
        &context(&position),
        &LiteralResolver,
        0,
    );

    alice.set_page(1, 2).expect("alice should switch");
    let packets = runtime.render(
        &hologram,
        &mut alice,
        &context(&position),
        &LiteralResolver,
        1,
    );
    assert_eq!(packets.len(), 1);
    assert!(matches!(
        &packets[0],
        Packet::UpdateLine {
            appearance: sunrise_holograms::line::RenderedLine::Text(text),
            ..
        } if text == "second"
    ));

    let packets = runtime.render(
        &hologram,
        &mut bob,
        &context(&position),
        &LiteralResolver,
        1,
    );
    assert!(packets.is_empty());
    assert_eq!(alice.page(), 1);
    assert_eq!(bob.page(), 0);
    assert!(alice.set_page(2, 2).is_err());
}
