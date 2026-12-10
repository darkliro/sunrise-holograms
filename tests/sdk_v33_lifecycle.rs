use std::sync::Arc;

use sunrise_holograms::line::HologramLine;
use sunrise_holograms::manager::HologramManager;
use sunrise_holograms::{HologramService, HologramsPlugin, Position};
use sunrise_plugin_sdk::actor::VecMessageSink;
use sunrise_plugin_sdk::prelude::{
    CommandActor, CommandResult, LiveServerHost, Location, MockPlayer, PlayerId, PlayerRef,
    PluginManager, PluginState, SdkError, SdkResult, WorldId,
};

fn plugin_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::PluginError(error.to_string())
}

fn player_actor() -> CommandActor {
    let world = match WorldId::new("overworld") {
        Ok(world) => world,
        Err(error) => panic!("valid world id: {error}"),
    };
    CommandActor::player(
        PlayerRef::new(PlayerId::new(7), "Steve"),
        Some(Location::at(world, 1.5, 70.0, -3.0)),
    )
}

fn ok_message(result: CommandResult) -> String {
    match result {
        CommandResult::Ok(Some(message)) => message,
        other => panic!("expected command success, got {other:?}"),
    }
}

#[test]
fn holograms_plugin_boots_and_tears_down_in_live_host() -> SdkResult<()> {
    let dir = tempfile::tempdir().map_err(plugin_error)?;
    let world = WorldId::new("overworld")?;
    let player = PlayerId::new(7);

    let plugin = HologramsPlugin::new();
    let service = plugin.service();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;

    let mut host = LiveServerHost::new();
    host.server_mut().set_data_dir(dir.path());
    host.server_mut().add_player(MockPlayer::new(
        player,
        "Steve",
        Location::at(world, 1.5, 70.0, -3.0),
    ));
    assert_eq!(manager.enable_all(&mut host)?, vec![HologramsPlugin::NAME]);
    assert_eq!(
        manager.state(HologramsPlugin::NAME),
        Some(&PluginState::Enabled)
    );

    let registered = host.services().require::<HologramService>()?;
    assert!(Arc::ptr_eq(&registered, &service));
    assert!(service.is_empty());

    let actor = player_actor();
    let mut target = LiveServerHost::new();
    let mut sink = VecMessageSink::new();
    let created = ok_message(host.commands().dispatch(
        &actor,
        &mut target,
        "/hologram create spawn",
        &mut sink,
    )?);
    assert!(created.contains("Created hologram spawn"), "{created}");
    assert_eq!(service.len(), 1);

    let hologram = match service.get("spawn") {
        Ok(hologram) => hologram,
        Err(error) => panic!("spawn should exist: {error}"),
    };
    assert_eq!(hologram.location.world, "overworld");
    assert_eq!(hologram.location.x, 1.5);
    assert_eq!(hologram.location.y, 70.0);
    assert_eq!(hologram.location.z, -3.0);

    host.tick_folia();
    assert_eq!(service.viewer_count(), 1);
    assert_eq!(service.spawned_lines(player.as_u128()), 1);

    let mut list_sink = VecMessageSink::new();
    let listed =
        ok_message(
            host.commands()
                .dispatch(&actor, &mut target, "/dh list", &mut list_sink)?,
        );
    assert!(listed.contains("spawn"), "{listed}");

    let mut info_sink = VecMessageSink::new();
    let info = ok_message(host.commands().dispatch(
        &actor,
        &mut target,
        "/hd info spawn",
        &mut info_sink,
    )?);
    assert!(info.contains("1 page(s)"), "{info}");
    assert!(info.contains("1.5 70 -3"), "{info}");

    manager.disable_all(&mut host)?;
    assert_eq!(
        manager.state(HologramsPlugin::NAME),
        Some(&PluginState::Disabled)
    );
    assert!(host.services().is_empty());
    assert!(host.services().get::<HologramService>().is_none());
    assert_eq!(host.commands().command_count(), 0);
    assert_eq!(host.event_bus().listener_count(), 0);
    assert!(host.folia().folia_handle().is_empty());
    assert!(service.is_empty());
    assert_eq!(service.viewer_count(), 0);

    let saved = dir
        .path()
        .join(HologramsPlugin::NAME)
        .join("holograms.toml");
    assert!(saved.exists(), "holograms should be persisted on disable");

    assert_eq!(manager.enable_all(&mut host)?, vec![HologramsPlugin::NAME]);
    assert_eq!(
        service.len(),
        1,
        "holograms should survive disable -> enable"
    );
    assert!(service.get("spawn").is_ok());
    host.tick_folia();
    assert_eq!(service.viewer_count(), 1);
    assert_eq!(service.spawned_lines(player.as_u128()), 1);

    let mut disk = HologramManager::new();
    let line = HologramLine::parse("reloaded line").map_err(plugin_error)?;
    disk.create(
        "reloaded",
        Position::new("overworld", 1.5, 70.0, -3.0),
        vec![line],
    )
    .map_err(plugin_error)?;
    std::fs::write(&saved, disk.to_toml().map_err(plugin_error)?).map_err(plugin_error)?;

    let mut reload_sink = VecMessageSink::new();
    let reloaded = ok_message(host.commands().dispatch(
        &actor,
        &mut target,
        "/dh reload",
        &mut reload_sink,
    )?);
    assert!(reloaded.contains("Reloaded 1 hologram(s)"), "{reloaded}");
    assert_eq!(service.len(), 1);
    assert!(service.get("reloaded").is_ok(), "{:?}", service.names());

    let mut delete_sink = VecMessageSink::new();
    let deleted = ok_message(host.commands().dispatch(
        &actor,
        &mut target,
        "/dh delete reloaded",
        &mut delete_sink,
    )?);
    assert!(deleted.contains("Deleted hologram reloaded"), "{deleted}");
    assert!(service.is_empty());

    manager.disable_all(&mut host)?;
    assert_eq!(
        manager.state(HologramsPlugin::NAME),
        Some(&PluginState::Disabled)
    );
    assert!(host.services().is_empty());
    assert!(host.services().get::<HologramService>().is_none());
    assert_eq!(host.commands().command_count(), 0);
    assert_eq!(host.event_bus().listener_count(), 0);
    assert!(host.folia().folia_handle().is_empty());
    assert!(service.is_empty());
    assert_eq!(service.viewer_count(), 0);
    Ok(())
}
