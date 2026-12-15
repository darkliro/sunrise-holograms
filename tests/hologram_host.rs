use std::path::{Path, PathBuf};
use std::sync::Arc;

use sunrise_holograms::line::HologramLine;
use sunrise_holograms::manager::HologramManager;
use sunrise_holograms::{HologramService, HologramsPlugin, Position};
use sunrise_plugin_sdk::admin::{BanList, OperatorList, Whitelist};
use sunrise_plugin_sdk::capabilities::BatchHost;
use sunrise_plugin_sdk::command::{
    CommandDispatcher, CommandHandler, CommandOwner, CommandSpec, TabCompleter,
};
use sunrise_plugin_sdk::component::Component;
use sunrise_plugin_sdk::config::ConfigStore;
use sunrise_plugin_sdk::entity::EntityId;
use sunrise_plugin_sdk::error::{SdkError, SdkResult};
use sunrise_plugin_sdk::event::EventBus;
use sunrise_plugin_sdk::feedback::FeedbackSink;
use sunrise_plugin_sdk::folia::{
    AsyncScheduler, EntityScheduler, FoliaHost, FoliaSchedulerHandle, GlobalRegionScheduler,
    RegionScheduler,
};
use sunrise_plugin_sdk::hologram::{
    HologramEngine, HologramHost, HologramPacket, TextDisplayHandle,
};
use sunrise_plugin_sdk::identity::{PlayerId, PlayerRef, WorldId};
use sunrise_plugin_sdk::lifecycle::PluginLogger;
use sunrise_plugin_sdk::manager::{PluginManager, PluginState};
use sunrise_plugin_sdk::permission::PermissionProvider;
use sunrise_plugin_sdk::player::{OfflinePlayer, Player};
use sunrise_plugin_sdk::plugin::ServiceRegistry;
use sunrise_plugin_sdk::prelude::{LiveServerHost, Location, MockPlayer};
use sunrise_plugin_sdk::recipe::RecipeRegistry;
use sunrise_plugin_sdk::scoreboard::Scoreboard;
use sunrise_plugin_sdk::server::{CommandHost, DynScheduler, PluginHost, ServerContext, TickPhase};
use sunrise_plugin_sdk::world::{ContainerWorld, World};

struct TestHost {
    inner: LiveServerHost,
    holograms: HologramEngine,
    host_enabled: bool,
}

impl TestHost {
    fn new() -> Self {
        Self {
            inner: LiveServerHost::new(),
            holograms: HologramEngine::new(),
            host_enabled: true,
        }
    }

    fn set_hologram_host_enabled(&mut self, enabled: bool) {
        self.host_enabled = enabled;
    }

    fn inner_mut(&mut self) -> &mut LiveServerHost {
        &mut self.inner
    }

    fn holograms(&self) -> &HologramEngine {
        &self.holograms
    }

    fn holograms_mut(&mut self) -> &mut HologramEngine {
        &mut self.holograms
    }
}

impl ServerContext for TestHost {
    fn with_world(&mut self, id: &WorldId, f: &mut dyn FnMut(&mut dyn World)) -> bool {
        ServerContext::with_world(&mut self.inner, id, f)
    }

    fn with_container_world(
        &mut self,
        id: &WorldId,
        f: &mut dyn FnMut(&mut dyn ContainerWorld),
    ) -> bool {
        ServerContext::with_container_world(&mut self.inner, id, f)
    }

    fn batch_host(&mut self) -> Option<&mut dyn BatchHost> {
        None
    }

    fn chunk_world_host(
        &mut self,
    ) -> Option<&mut dyn sunrise_plugin_sdk::chunk_world::ChunkWorldHost> {
        ServerContext::chunk_world_host(&mut self.inner)
    }

    fn display_host(&mut self) -> Option<&mut dyn sunrise_plugin_sdk::display::DisplayHost> {
        None
    }

    fn inventory_tx_host(
        &mut self,
    ) -> Option<&mut dyn sunrise_plugin_sdk::inventory_tx::InventoryTxHost> {
        None
    }

    fn network_host(&mut self) -> Option<&mut dyn sunrise_plugin_sdk::network::NetworkHost> {
        None
    }

    fn custom_entity_host(
        &mut self,
    ) -> Option<&mut dyn sunrise_plugin_sdk::custom_entity::CustomEntityHost> {
        None
    }

    fn effect_host(&mut self) -> Option<&mut dyn sunrise_plugin_sdk::effect::EffectHost> {
        None
    }

    fn hologram_host(&mut self) -> Option<&mut dyn HologramHost> {
        self.host_enabled.then_some(&mut self.holograms as &mut dyn HologramHost)
    }

    fn player_by_entity(&self, id: EntityId) -> Option<PlayerId> {
        ServerContext::player_by_entity(&self.inner, id)
    }

    fn is_primary_thread(&self) -> bool {
        true
    }

    fn tick_phase(&self) -> TickPhase {
        TickPhase::Idle
    }

    fn world_ids(&self) -> Vec<WorldId> {
        ServerContext::world_ids(&self.inner)
    }

    fn online_players(&self) -> Vec<PlayerRef> {
        ServerContext::online_players(&self.inner)
    }

    fn with_player(&mut self, id: PlayerId, f: &mut dyn FnMut(&mut dyn Player)) -> bool {
        ServerContext::with_player(&mut self.inner, id, f)
    }

    fn player_by_name(&self, name: &str) -> Option<PlayerId> {
        ServerContext::player_by_name(&self.inner, name)
    }

    fn online_player_ids(&self) -> Vec<PlayerId> {
        ServerContext::online_player_ids(&self.inner)
    }

    fn offline_player(&self, id: PlayerId) -> Option<&dyn OfflinePlayer> {
        ServerContext::offline_player(&self.inner, id)
    }

    fn offline_player_by_name(&self, name: &str) -> Option<&dyn OfflinePlayer> {
        ServerContext::offline_player_by_name(&self.inner, name)
    }

    fn broadcast(&mut self, msg: &Component) {
        ServerContext::broadcast(&mut self.inner, msg);
    }

    fn send_plugin_message(
        &mut self,
        player: PlayerId,
        channel: &str,
        data: &[u8],
    ) -> SdkResult<()> {
        ServerContext::send_plugin_message(&mut self.inner, player, channel, data)
    }

    fn feedback_mut(&mut self) -> &mut dyn FeedbackSink {
        ServerContext::feedback_mut(&mut self.inner)
    }

    fn permissions(&self) -> &dyn PermissionProvider {
        ServerContext::permissions(&self.inner)
    }

    fn permissions_mut(&mut self) -> &mut dyn PermissionProvider {
        ServerContext::permissions_mut(&mut self.inner)
    }

    fn config(&self) -> &dyn ConfigStore {
        ServerContext::config(&self.inner)
    }

    fn logger(&self) -> &dyn PluginLogger {
        ServerContext::logger(&self.inner)
    }

    fn data_dir(&self) -> &Path {
        ServerContext::data_dir(&self.inner)
    }

    fn folia_handle(&self) -> FoliaSchedulerHandle {
        ServerContext::folia_handle(&self.inner)
    }

    fn scheduler_mut(&mut self) -> &mut dyn DynScheduler {
        ServerContext::scheduler_mut(&mut self.inner)
    }

    fn services(&self) -> &ServiceRegistry {
        ServerContext::services(&self.inner)
    }

    fn services_mut(&mut self) -> &mut ServiceRegistry {
        ServerContext::services_mut(&mut self.inner)
    }

    fn scoreboard(&self) -> &Scoreboard {
        ServerContext::scoreboard(&self.inner)
    }

    fn scoreboard_mut(&mut self) -> &mut Scoreboard {
        ServerContext::scoreboard_mut(&mut self.inner)
    }

    fn ban_list_mut(&mut self) -> &mut BanList {
        ServerContext::ban_list_mut(&mut self.inner)
    }

    fn whitelist_mut(&mut self) -> &mut Whitelist {
        ServerContext::whitelist_mut(&mut self.inner)
    }

    fn operators_mut(&mut self) -> &mut OperatorList {
        ServerContext::operators_mut(&mut self.inner)
    }

    fn register_command(
        &mut self,
        owner: CommandOwner<'_>,
        spec: CommandSpec,
        handler: CommandHandler,
    ) -> SdkResult<()> {
        ServerContext::register_command(&mut self.inner, owner, spec, handler)
    }

    fn register_command_with_completer(
        &mut self,
        owner: CommandOwner<'_>,
        spec: CommandSpec,
        handler: CommandHandler,
        completer: TabCompleter,
    ) -> SdkResult<()> {
        ServerContext::register_command_with_completer(
            &mut self.inner,
            owner,
            spec,
            handler,
            completer,
        )
    }

    fn recipes_mut(&mut self) -> &mut RecipeRegistry {
        ServerContext::recipes_mut(&mut self.inner)
    }

    fn event_bus(&self) -> &EventBus {
        ServerContext::event_bus(&self.inner)
    }

    fn event_bus_mut(&mut self) -> &mut EventBus {
        ServerContext::event_bus_mut(&mut self.inner)
    }

    fn global_scheduler_mut(&mut self) -> &mut dyn GlobalRegionScheduler {
        ServerContext::global_scheduler_mut(&mut self.inner)
    }

    fn region_scheduler_mut(&mut self) -> &mut dyn RegionScheduler {
        ServerContext::region_scheduler_mut(&mut self.inner)
    }

    fn entity_scheduler_mut(&mut self) -> &mut dyn EntityScheduler {
        ServerContext::entity_scheduler_mut(&mut self.inner)
    }

    fn async_scheduler_mut(&mut self) -> &mut dyn AsyncScheduler {
        ServerContext::async_scheduler_mut(&mut self.inner)
    }

    fn dispatch_depth(&self) -> usize {
        ServerContext::dispatch_depth(&self.inner)
    }

    fn enter_dispatch(&mut self) -> SdkResult<()> {
        ServerContext::enter_dispatch(&mut self.inner)
    }

    fn exit_dispatch(&mut self) {
        ServerContext::exit_dispatch(&mut self.inner);
    }
}

impl CommandHost for TestHost {
    fn commands_mut(&mut self) -> &mut CommandDispatcher {
        CommandHost::commands_mut(&mut self.inner)
    }
}

impl FoliaHost for TestHost {
    fn cancel_plugin(&mut self, plugin: &str) -> usize {
        FoliaHost::cancel_plugin(&mut self.inner, plugin)
    }
}

impl PluginHost for TestHost {
    fn cancel_plugin_tasks(&mut self, name: &str) -> usize {
        PluginHost::cancel_plugin_tasks(&mut self.inner, name)
    }

    fn revoke_plugin_generations(&mut self, name: &str) {
        PluginHost::revoke_plugin_generations(&mut self.inner, name);
    }
}

fn plugin_error(error: impl std::fmt::Display) -> SdkError {
    SdkError::PluginError(error.to_string())
}

fn write_store(path: &Path, location: &Position, line: &str) -> SdkResult<()> {
    let mut manager = HologramManager::new();
    let parsed = HologramLine::parse(line).map_err(plugin_error)?;
    manager
        .create("spawn", location.clone(), vec![parsed])
        .map_err(plugin_error)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(plugin_error)?;
    }
    std::fs::write(path, manager.to_toml().map_err(plugin_error)?).map_err(plugin_error)
}

fn plain_lines(host: &TestHost, handle: u64) -> Vec<String> {
    host.holograms()
        .text_display(TextDisplayHandle(handle))
        .expect("display exists")
        .lines
        .iter()
        .map(Component::to_plain_text)
        .collect()
}

#[test]
fn plugin_syncs_text_displays_through_hologram_host() -> SdkResult<()> {
    let dir = tempfile::tempdir().map_err(plugin_error)?;
    let world = WorldId::new("overworld")?;
    let near = Position::new("overworld", 1.5, 70.0, -3.0);
    let far = Position::new("overworld", 500.0, 70.0, -3.0);

    let mut manager = HologramManager::new();
    let line = HologramLine::parse("hello").map_err(plugin_error)?;
    manager
        .create("spawn", near.clone(), vec![line])
        .map_err(plugin_error)?;
    let service = Arc::new(HologramService::with_manager(manager));
    let plugin = HologramsPlugin::with_service(Arc::clone(&service));
    let mut plugins = PluginManager::new();
    plugins.register(Box::new(plugin))?;

    let mut host = TestHost::new();
    host.inner_mut().server_mut().set_data_dir(dir.path());
    host.inner_mut().server_mut().add_player(MockPlayer::new(
        PlayerId::new(7),
        "Steve",
        Location::at(world, 1.5, 70.0, -3.0),
    ));

    assert_eq!(plugins.enable_all(&mut host)?, vec![HologramsPlugin::NAME]);
    assert_eq!(
        plugins.state(HologramsPlugin::NAME),
        Some(&PluginState::Enabled)
    );

    service.tick(&mut host);
    host.holograms_mut().flush();
    let handle = host
        .holograms()
        .packets()
        .iter()
        .find_map(|packet| match packet {
            HologramPacket::SpawnTextDisplay { handle, .. } => Some(handle.0),
            _ => None,
        })
        .expect("spawn packet emitted");
    assert_eq!(host.holograms().display_count(), 1);
    assert_eq!(
        host.holograms()
            .text_display_owner(TextDisplayHandle(handle)),
        Some(HologramsPlugin::NAME)
    );
    assert_eq!(plain_lines(&host, handle), vec!["hello"]);
    let snapshot = host
        .holograms()
        .text_display(TextDisplayHandle(handle))
        .expect("display exists");
    assert_eq!(snapshot.location.x, 1.5);
    assert_eq!(snapshot.location.y, 70.0);
    assert_eq!(snapshot.location.z, -3.0);
    host.holograms_mut().take_packets();

    let saved: PathBuf = dir
        .path()
        .join(HologramsPlugin::NAME)
        .join("holograms.toml");
    write_store(&saved, &near, "updated")?;
    service.reload_file().map_err(plugin_error)?;
    service.tick(&mut host);
    host.holograms_mut().flush();
    let update_handle = host
        .holograms()
        .packets()
        .iter()
        .find_map(|packet| match packet {
            HologramPacket::UpdateTextDisplay { handle, .. } => Some(handle.0),
            _ => None,
        });
    assert_eq!(update_handle, Some(handle));
    assert_eq!(plain_lines(&host, handle), vec!["updated"]);
    assert_eq!(host.holograms().display_count(), 1);
    host.holograms_mut().take_packets();

    write_store(&saved, &far, "updated")?;
    service.reload_file().map_err(plugin_error)?;
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(
        host.holograms().display_count(),
        0,
        "out-of-range hologram is removed from the host"
    );

    write_store(&saved, &near, "updated")?;
    service.reload_file().map_err(plugin_error)?;
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 1);

    service.clear();
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 0);

    service.load_file().map_err(plugin_error)?;
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 1);

    plugins.disable_all(&mut host)?;
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 0);
    assert_eq!(
        plugins.state(HologramsPlugin::NAME),
        Some(&PluginState::Disabled)
    );
    assert!(service.is_empty());
    assert_eq!(service.viewer_count(), 0);
    Ok(())
}


#[test]
fn multi_page_and_item_head_holograms_fall_back_to_packet_renderer() -> SdkResult<()> {
    let dir = tempfile::tempdir().map_err(plugin_error)?;
    let world = WorldId::new("overworld")?;
    let near = Position::new("overworld", 1.5, 70.0, -3.0);

    let mut manager = HologramManager::new();
    let line = HologramLine::parse("hello").map_err(plugin_error)?;
    manager
        .create("spawn", near.clone(), vec![line])
        .map_err(plugin_error)?;
    let service = Arc::new(HologramService::with_manager(manager));
    let plugin = HologramsPlugin::with_service(Arc::clone(&service));
    let mut plugins = PluginManager::new();
    plugins.register(Box::new(plugin))?;

    let mut host = TestHost::new();
    host.inner_mut().server_mut().set_data_dir(dir.path());
    host.inner_mut().server_mut().add_player(MockPlayer::new(
        PlayerId::new(7),
        "Steve",
        Location::at(world, 1.5, 70.0, -3.0),
    ));
    assert_eq!(plugins.enable_all(&mut host)?, vec![HologramsPlugin::NAME]);

    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 1);
    host.holograms_mut().take_packets();

    let saved = dir
        .path()
        .join(HologramsPlugin::NAME)
        .join("holograms.toml");
    let mut pages = HologramManager::new();
    pages
        .create(
            "spawn",
            near.clone(),
            vec![HologramLine::parse("hello").map_err(plugin_error)?],
        )
        .map_err(plugin_error)?;
    pages
        .add_page(
            "spawn",
            vec![HologramLine::parse("second").map_err(plugin_error)?],
        )
        .map_err(plugin_error)?;
    std::fs::write(&saved, pages.to_toml().map_err(plugin_error)?).map_err(plugin_error)?;
    service.reload_file().map_err(plugin_error)?;
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(
        host.holograms().display_count(),
        0,
        "multi-page hologram must despawn host display"
    );
    host.holograms_mut().take_packets();

    pages
        .remove_page("spawn", 1)
        .map_err(plugin_error)?;
    std::fs::write(&saved, pages.to_toml().map_err(plugin_error)?).map_err(plugin_error)?;
    service.reload_file().map_err(plugin_error)?;
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 1);
    host.holograms_mut().take_packets();

    let mut item_head = HologramManager::new();
    item_head
        .create(
            "spawn",
            near.clone(),
            vec![
                HologramLine::parse("#ICON:diamond").map_err(plugin_error)?,
                HologramLine::parse("#HEAD:Steve").map_err(plugin_error)?,
                HologramLine::parse("text").map_err(plugin_error)?,
            ],
        )
        .map_err(plugin_error)?;
    std::fs::write(&saved, item_head.to_toml().map_err(plugin_error)?).map_err(plugin_error)?;
    service.reload_file().map_err(plugin_error)?;
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(
        host.holograms().display_count(),
        0,
        "item/head hologram must despawn host display"
    );
    for packet in host.holograms().packets() {
        if let HologramPacket::SpawnTextDisplay { lines, .. }
        | HologramPacket::UpdateTextDisplay { lines, .. } = packet
        {
            for line in lines {
                let text = line.to_plain_text();
                assert!(
                    !text.contains("#ICON:") && !text.contains("#HEAD:"),
                    "literal marker emitted: {text}"
                );
            }
        }
    }
    host.holograms_mut().take_packets();
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 0);
    Ok(())
}

#[test]
fn missing_hologram_host_falls_back_cleanly() -> SdkResult<()> {
    let dir = tempfile::tempdir().map_err(plugin_error)?;
    let world = WorldId::new("overworld")?;
    let near = Position::new("overworld", 1.5, 70.0, -3.0);

    let mut manager = HologramManager::new();
    let line = HologramLine::parse("hello").map_err(plugin_error)?;
    manager
        .create("spawn", near.clone(), vec![line])
        .map_err(plugin_error)?;
    let service = Arc::new(HologramService::with_manager(manager));
    let plugin = HologramsPlugin::with_service(Arc::clone(&service));
    let mut plugins = PluginManager::new();
    plugins.register(Box::new(plugin))?;

    let mut host = TestHost::new();
    host.set_hologram_host_enabled(false);
    host.inner_mut().server_mut().set_data_dir(dir.path());
    host.inner_mut().server_mut().add_player(MockPlayer::new(
        PlayerId::new(7),
        "Steve",
        Location::at(world, 1.5, 70.0, -3.0),
    ));
    assert_eq!(plugins.enable_all(&mut host)?, vec![HologramsPlugin::NAME]);
    service.tick(&mut host);
    host.holograms_mut().flush();
    assert_eq!(host.holograms().display_count(), 0);
    assert_eq!(service.viewer_count(), 1);
    Ok(())
}
