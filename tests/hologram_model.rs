use sunrise_holograms::Position;
use sunrise_holograms::action::{ActionEffect, ClickAction, ClickContext};
use sunrise_holograms::hologram::{Facing, Hologram, HologramSettings};
use sunrise_holograms::line::{HologramLine, LineContent};
use sunrise_holograms::manager::HologramManager;
use sunrise_holograms::placeholder::LiteralResolver;

fn line(raw: &str) -> HologramLine {
    HologramLine::parse(raw).expect("line should parse")
}

fn position() -> Position {
    Position::new("world", 10.0, 64.0, 10.0)
}

fn build_hologram(settings: HologramSettings, lines: &[&str]) -> Hologram {
    let lines = lines.iter().map(|raw| line(raw)).collect();
    Hologram::new("Spawn", position(), settings, lines).expect("hologram should build")
}

#[test]
fn multiline_layout_stacks_with_spacing_and_origin() {
    let settings = HologramSettings {
        line_spacing: 0.3,
        height_offset: 0.5,
        facing: Facing {
            yaw: 90.0,
            pitch: 15.0,
        },
        down_origin: true,
        ..HologramSettings::default()
    };
    let hologram = build_hologram(settings.clone(), &["one", "two", "three"]);

    for (index, expected) in [64.5, 64.2, 63.9].into_iter().enumerate() {
        let y = hologram.line_position(index).y;
        assert!(
            (y - expected).abs() < 1e-9,
            "line {index} should sit at y={expected}, got {y}"
        );
    }
    assert_eq!(hologram.settings.facing.yaw, 90.0);
    assert_eq!(hologram.settings.facing.pitch, 15.0);

    let upward = build_hologram(
        HologramSettings {
            down_origin: false,
            ..settings
        },
        &["one", "two", "three"],
    );
    assert!((upward.line_position(1).y - 64.8).abs() < 1e-9);
    assert!((upward.line_position(2).y - 65.1).abs() < 1e-9);
}

#[test]
fn line_prefixes_parse_into_text_icon_and_head() {
    let text = line("&aHello %player%");
    assert_eq!(text.content(), LineContent::Text("&aHello %player%".into()));
    assert_eq!(text.raw(), "&aHello %player%");

    let icon = line("#ICON:diamond_sword");
    assert_eq!(icon.content(), LineContent::Icon("diamond_sword".into()));

    let head = line("#HEAD:Notch");
    assert_eq!(head.content(), LineContent::Head("Notch".into()));
}

#[test]
fn pages_can_be_added_inserted_and_removed() {
    let mut hologram = build_hologram(HologramSettings::default(), &["first"]);

    assert_eq!(
        hologram.add_page(vec![line("second a"), line("second b")]),
        Ok(1)
    );
    assert_eq!(hologram.page_count(), 2);
    assert_eq!(hologram.insert_page(1, vec![line("inserted")]), Ok(1));
    assert_eq!(hologram.page_count(), 3);
    assert_eq!(
        hologram.page(1).expect("page exists").lines[0].raw(),
        "inserted"
    );

    let removed = hologram.remove_page(0).expect("page should be removed");
    assert_eq!(removed.lines[0].raw(), "first");
    assert_eq!(hologram.page_count(), 2);

    hologram
        .set_line(0, 0, line("#ICON:emerald"))
        .expect("line should update");
    let added = hologram
        .add_line(0, line("tail"))
        .expect("line should append");
    assert_eq!(added, 1);
    let removed_line = hologram.remove_line(0, 0).expect("line should be removed");
    assert_eq!(removed_line.raw(), "#ICON:emerald");
    assert_eq!(hologram.page(0).expect("page exists").lines.len(), 1);

    let mut single = build_hologram(HologramSettings::default(), &["only"]);
    assert!(single.remove_page(0).is_err());
    assert!(single.remove_line(0, 0).is_err());
    assert!(single.page(4).is_err());
    assert!(single.set_line(0, 9, line("nope")).is_err());
}

#[test]
fn hologram_store_round_trips_through_toml() {
    let settings = HologramSettings {
        line_spacing: 0.4,
        view_range: 32.0,
        update_interval_ticks: 40,
        down_origin: true,
        ..HologramSettings::default()
    };
    let mut manager = HologramManager::new();
    manager.default_settings = settings.clone();
    manager
        .create(
            "Spawn",
            position(),
            vec![line("&aWelcome"), line("#ICON:diamond")],
        )
        .expect("hologram should be created");
    manager
        .get_mut("spawn")
        .expect("hologram should exist")
        .set_click_actions(vec![
            ClickAction::parse("NEXT_PAGE").expect("action should parse"),
            ClickAction::parse("COMMAND:/spawn").expect("action should parse"),
        ]);
    manager
        .create("Shop", position(), vec![line("#HEAD:Notch")])
        .expect("hologram should be created");

    let document = manager.to_toml().expect("store should serialize");
    let mut reloaded = HologramManager::new();
    assert_eq!(reloaded.load_toml(&document), Ok(2));
    assert_eq!(reloaded.names(), vec!["shop", "spawn"]);

    let spawn = reloaded.get("spawn").expect("hologram should exist");
    assert_eq!(spawn.settings, settings);
    assert_eq!(
        spawn.page(0).expect("page exists").lines[0].raw(),
        "&aWelcome"
    );
    assert_eq!(
        spawn.page(0).expect("page exists").lines[1].raw(),
        "#ICON:diamond"
    );
    assert_eq!(
        spawn.click_actions,
        vec![ClickAction::NextPage, ClickAction::Command("/spawn".into())]
    );

    let click = ClickContext {
        player: 9,
        player_name: "Alice",
    };
    assert_eq!(
        spawn.click(&click, 1, &LiteralResolver),
        Ok(vec![
            ActionEffect::SwitchPage(0),
            ActionEffect::PlayerCommand("/spawn".into())
        ])
    );
}

#[test]
fn invalid_lines_and_names_are_rejected() {
    assert!(HologramLine::parse("").is_err());
    assert!(HologramLine::parse("   ").is_err());
    assert!(HologramLine::parse("#ICON:").is_err());
    assert!(HologramLine::parse("#ICON:   ").is_err());
    assert!(HologramLine::parse("#HEAD:").is_err());

    assert!(
        Hologram::new(
            "bad name",
            position(),
            HologramSettings::default(),
            vec![line("x")]
        )
        .is_err()
    );
    assert!(Hologram::new("", position(), HologramSettings::default(), vec![line("x")]).is_err());
    assert!(Hologram::new("spawn", position(), HologramSettings::default(), Vec::new()).is_err());

    assert_eq!(Hologram::normalize_name("  Spawn  "), Ok("spawn".into()));
}

#[test]
fn settings_validation_rejects_non_positive_ranges() {
    let base = HologramSettings::default();
    for broken in [
        HologramSettings {
            line_spacing: 0.0,
            ..base.clone()
        },
        HologramSettings {
            view_range: 0.0,
            ..base.clone()
        },
        HologramSettings {
            update_interval_ticks: 0,
            ..base.clone()
        },
        HologramSettings {
            height_offset: f64::NAN,
            ..base.clone()
        },
        HologramSettings {
            facing: Facing {
                yaw: f32::INFINITY,
                pitch: 0.0,
            },
            ..base.clone()
        },
    ] {
        assert!(broken.validate().is_err(), "{broken:?} should be rejected");
    }
    assert!(base.validate().is_ok());
}
