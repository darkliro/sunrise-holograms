use std::sync::Arc;

use sunrise_holograms::{HologramService, HologramsPlugin};
use sunrise_plugin_sdk::actor::VecMessageSink;
use sunrise_plugin_sdk::prelude::{
    CommandActor, CommandResult, LiveServerHost, Location, PlayerId, PlayerRef, PluginManager,
    PluginState, SdkResult, WorldId,
};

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
    let plugin = HologramsPlugin::new();
    let service = plugin.service();
    let mut manager = PluginManager::new();
    manager.register(Box::new(plugin))?;

    let mut host = LiveServerHost::new();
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

    let mut delete_sink = VecMessageSink::new();
    let deleted = ok_message(host.commands().dispatch(
        &actor,
        &mut target,
        "/dh delete spawn",
        &mut delete_sink,
    )?);
    assert!(deleted.contains("Deleted hologram spawn"), "{deleted}");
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
    Ok(())
}
