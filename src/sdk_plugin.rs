//! `sunrise-plugin-sdk v8.0.0 host binding for the hologram engine.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use sunrise_plugin_sdk::prelude::{
    ApiVersion, ArgSpec, ArgumentType, CommandActor, CommandResult, CommandSpec, FoliaTaskId,
    Plugin, PluginContext, PluginMeta, SdkError, SdkResult, ServerContext,
};

use sunrise_plugin_sdk::component::Component;
use sunrise_plugin_sdk::hologram::{HologramOwner, TextDisplayHandle};
use sunrise_plugin_sdk::spatial::Location as SdkLocation;

use crate::command::{CommandContext, DhCommand, PermissionProvider};
use crate::hologram::Hologram;
use crate::line::RenderedLine;
use crate::manager::HologramManager;
use crate::packet::{HologramRuntime, ViewerContext, ViewerState};
use crate::placeholder::LiteralResolver;
use crate::sdk::permission::PermissionProvider as SdkPermissionProvider;
use crate::{HologramError, PlayerId, Position};

const TICK_DELAY_TICKS: u64 = 1;
const TICK_PERIOD_TICKS: u64 = 20;

#[derive(Default)]
struct RenderState {
    runtime: HologramRuntime,
    viewers: BTreeMap<(PlayerId, String), ViewerState>,
    online: BTreeSet<PlayerId>,
    ticks: u64,
}

struct HostDisplay {
    handle: TextDisplayHandle,
    location: SdkLocation,
    lines: Vec<Component>,
}

struct HostState {
    owner: Option<HologramOwner>,
    displays: BTreeMap<String, HostDisplay>,
}

impl Default for HostState {
    fn default() -> Self {
        Self {
            owner: None,
            displays: BTreeMap::new(),
        }
    }
}

/// Thread-safe facade over [`HologramManager`] shared between the service registry and commands.
pub struct HologramService {
    manager: Mutex<HologramManager>,
    path: Mutex<Option<PathBuf>>,
    render: Mutex<RenderState>,
    host: Mutex<HostState>,
}

impl HologramService {
    pub fn new() -> Self {
        Self::with_manager(HologramManager::new())
    }

    pub fn with_manager(manager: HologramManager) -> Self {
        Self {
            manager: Mutex::new(manager),
            path: Mutex::new(None),
            render: Mutex::new(RenderState::default()),
            host: Mutex::new(HostState::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HologramManager> {
        match self.manager.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn path_lock(&self) -> MutexGuard<'_, Option<PathBuf>> {
        match self.path.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn render_lock(&self) -> MutexGuard<'_, RenderState> {
        match self.render.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn host_lock(&self) -> MutexGuard<'_, HostState> {
        match self.host.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    pub fn names(&self) -> Vec<String> {
        self.lock().names()
    }

    pub fn get(&self, name: &str) -> crate::Result<Hologram> {
        self.lock().get(name).cloned()
    }

    pub fn clear(&self) {
        self.lock().clear();
        *self.render_lock() = RenderState::default();
    }

    pub fn set_path(&self, path: PathBuf) {
        *self.path_lock() = Some(path);
    }

    pub fn set_hologram_owner(&self, owner: Option<HologramOwner>) {
        self.host_lock().owner = owner;
    }

    pub fn detach_hologram_host(&self, server: &mut dyn ServerContext) {
        let mut state = self.host_lock();
        let owner = state.owner.take();
        let displays = std::mem::take(&mut state.displays);
        if let (Some(owner), Some(host)) = (owner.as_ref(), server.hologram_host()) {
            for (_, display) in displays {
                let _ = host.remove_text_display(owner, display.handle);
            }
        }
    }

    /// Loads holograms from the configured storage path, replacing the in-memory store.
    pub fn load_file(&self) -> crate::Result<usize> {
        let path = self.storage_path()?;
        let text = std::fs::read_to_string(&path)
            .map_err(|error| HologramError::Storage(format!("read {}: {error}", path.display())))?;
        self.lock().load_toml(&text)
    }

    /// Writes every hologram to the configured storage path.
    pub fn save_file(&self) -> crate::Result<()> {
        let path = self.storage_path()?;
        let text = self.lock().to_toml()?;
        std::fs::write(&path, text)
            .map_err(|error| HologramError::Storage(format!("write {}: {error}", path.display())))
    }

    /// Re-reads the storage file, mirroring `/dh reload`.
    pub fn reload_file(&self) -> crate::Result<usize> {
        self.load_file()
    }

    fn storage_path(&self) -> crate::Result<PathBuf> {
        self.path_lock()
            .clone()
            .ok_or_else(|| HologramError::Storage("no hologram storage path configured".into()))
    }

    pub fn viewer_count(&self) -> usize {
        self.render_lock().online.len()
    }

    pub fn spawned_lines(&self, player: PlayerId) -> usize {
        self.render_lock()
            .viewers
            .iter()
            .filter(|((viewer, _), _)| *viewer == player)
            .map(|(_, state)| state.spawned_lines())
            .sum()
    }

    /// Renders every hologram for each online viewer, tracking packet-layer state.
    pub fn tick(&self, server: &mut dyn ServerContext) {
        let mut present = BTreeSet::new();
        let mut online_viewers = Vec::new();
        for player in server.online_players() {
            let id = player.id;
            let mut location = None;
            server.with_player(id, &mut |view| {
                location = Some(Position::from(view.location()));
            });
            let Some(position) = location else {
                continue;
            };
            let player_id = id.as_u128();
            present.insert(player_id);
            online_viewers.push((player_id, position));
        }

        let holograms: Vec<Hologram> = {
            let manager = self.lock();
            manager
                .names()
                .iter()
                .filter_map(|name| manager.get(name).ok().cloned())
                .collect()
        };
        let resolver = LiteralResolver;
        let mut state = self.render_lock();
        let RenderState {
            runtime,
            viewers,
            online,
            ticks,
        } = &mut *state;
        *online = present;
        viewers.retain(|(player, _), _| online.contains(player));
        *ticks = ticks.saturating_add(1);
        let tick = *ticks;
        for (player, position) in &online_viewers {
            let context = ViewerContext {
                player: *player,
                position,
            };
            for hologram in &holograms {
                let viewer_state = viewers.entry((*player, hologram.name.clone())).or_default();
                let _packets = runtime.render(hologram, viewer_state, &context, &resolver, tick);
            }
        }
        self.sync_hologram_host(server, &holograms, &online_viewers);
    }

    fn sync_hologram_host(
        &self,
        server: &mut dyn ServerContext,
        holograms: &[Hologram],
        online_viewers: &[(PlayerId, Position)],
    ) {
        let mut state = self.host_lock();
        let Some(owner) = state.owner.clone() else {
            return;
        };
        let Some(host) = server.hologram_host() else {
            state.displays.clear();
            return;
        };
        let resolver = LiteralResolver;
        let mut desired: BTreeMap<String, (SdkLocation, Vec<Component>)> = BTreeMap::new();
        for hologram in holograms {
            if !online_viewers
                .iter()
                .any(|(_, position)| hologram.is_in_view(position))
            {
                continue;
            }
            if hologram.pages.len() != 1 {
                continue;
            }
            let Some(page) = hologram.pages.first() else {
                continue;
            };
            let Ok(mut location) = SdkLocation::try_from(&hologram.location) else {
                continue;
            };
            location.yaw = hologram.settings.facing.yaw;
            location.pitch = hologram.settings.facing.pitch;
            let viewer = online_viewers.first().map_or(0, |(id, _)| *id);
            let mut lines = Vec::with_capacity(page.lines.len());
            let mut plain = true;
            for line in &page.lines {
                match line.render(&resolver, viewer) {
                    RenderedLine::Text(text) => lines.push(Component::from_legacy(&text)),
                    RenderedLine::Item(_) | RenderedLine::Head(_) => {
                        plain = false;
                        break;
                    }
                }
            }
            if !plain {
                continue;
            }
            desired.insert(hologram.name.clone(), (location, lines));
        }

        let stale: Vec<String> = state
            .displays
            .keys()
            .filter(|name| !desired.contains_key(*name))
            .cloned()
            .collect();
        for name in stale {
            if let Some(display) = state.displays.remove(&name) {
                let _ = host.remove_text_display(&owner, display.handle);
            }
        }

        for (name, (location, lines)) in desired {
            let needs_respawn = state
                .displays
                .get(&name)
                .is_none_or(|display| display.location != location);
            if !needs_respawn {
                let changed = state
                    .displays
                    .get(&name)
                    .is_some_and(|display| display.lines != lines);
                if changed {
                    let handle = match state.displays.get(&name) {
                        Some(display) => display.handle,
                        None => continue,
                    };
                    if host.update_text_display(&owner, handle, &lines).is_ok() {
                        if let Some(display) = state.displays.get_mut(&name) {
                            display.lines = lines;
                        }
                    } else {
                        let _ = host.remove_text_display(&owner, handle);
                        state.displays.remove(&name);
                    }
                }
                continue;
            }
            if let Some(display) = state.displays.remove(&name) {
                let _ = host.remove_text_display(&owner, display.handle);
            }
            if let Ok(handle) = host.spawn_text_display(&owner, &location.world, &location, &lines)
            {
                state.displays.insert(
                    name,
                    HostDisplay {
                        handle,
                        location,
                        lines,
                    },
                );
            }
        }
    }
}

impl Default for HologramService {
    fn default() -> Self {
        Self::new()
    }
}

/// `sunrise-plugin-sdk v8.0.0 host binding for `sunrise-holograms`.
pub struct HologramsPlugin {
    meta: PluginMeta,
    service: Arc<HologramService>,
    tick_task: Option<FoliaTaskId>,
}

impl HologramsPlugin {
    pub const NAME: &'static str = "sunrise-holograms";

    pub fn new() -> Self {
        Self::with_service(Arc::new(HologramService::new()))
    }

    pub fn with_service(service: Arc<HologramService>) -> Self {
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION"))
                .with_api_version(ApiVersion::new(8, 0)),
            service,
            tick_task: None,
        }
    }

    pub fn service(&self) -> Arc<HologramService> {
        Arc::clone(&self.service)
    }
}

impl Default for HologramsPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl Plugin for HologramsPlugin {
    fn meta(&self) -> &PluginMeta {
        &self.meta
    }

    fn on_enable(&mut self, ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        let data_dir = ctx.data_dir();
        std::fs::create_dir_all(&data_dir).map_err(|error| {
            SdkError::PluginError(format!("create {}: {error}", data_dir.display()))
        })?;
        let path = data_dir.join("holograms.toml");
        self.service.set_path(path.clone());
        if path.exists() {
            self.service
                .load_file()
                .map_err(|error| SdkError::PluginError(error.to_string()))?;
        }

        let owner = ctx.hologram_owner();
        let has_hologram_host = ctx.server().hologram_host().is_some();
        self.service
            .set_hologram_owner(has_hologram_host.then_some(owner));

        ctx.register_service(Arc::clone(&self.service))?;

        let tick_service = Arc::clone(&self.service);
        let owner = ctx.folia_owner();
        let task = ctx.server().global_scheduler_mut().run_at_fixed_rate(
            &owner,
            TICK_DELAY_TICKS,
            TICK_PERIOD_TICKS,
            Box::new(move |server, _handle| tick_service.tick(server)),
        )?;
        self.tick_task = Some(task);

        let service = Arc::clone(&self.service);
        ctx.register_command(
            CommandSpec::new("hologram")
                .alias("dh")
                .alias("hd")
                .description("Manage sunrise-holograms holograms")
                .usage("/hologram <create|delete|info|list|movehere|line|page|reload>")
                .arg(ArgSpec::optional("action"))
                .arg(ArgSpec::optional("arguments").with_type(ArgumentType::GreedyString)),
            Box::new(move |context, server, _sink| {
                dispatch(&service, context.actor, server, context.args)
            }),
        )
    }

    fn on_disable(&mut self, ctx: &mut PluginContext<'_>) -> SdkResult<()> {
        if let Some(task) = self.tick_task.take() {
            let owner = ctx.folia_owner();
            let _ = ctx.server().global_scheduler_mut().cancel(&owner, task);
        }
        if let Err(error) = self.service.save_file() {
            ctx.logger()
                .warn(Self::NAME, &format!("failed to save holograms: {error}"));
        }
        self.service.detach_hologram_host(ctx.server());
        self.service.clear();
        Ok(())
    }
}

/// Bridges the SDK actor/permission pair onto the engine's `/dh` router.
struct ActorPermissions<'a> {
    actor: &'a CommandActor,
    provider: &'a dyn SdkPermissionProvider,
}

impl PermissionProvider for ActorPermissions<'_> {
    fn has_permission(&self, node: &str) -> bool {
        self.actor.has_permission(self.provider, node)
    }
}

fn dispatch(
    service: &HologramService,
    actor: &CommandActor,
    server: &dyn ServerContext,
    args: &[String],
) -> CommandResult {
    if args
        .first()
        .is_some_and(|arg| arg.eq_ignore_ascii_case("info"))
    {
        return info(service, args.get(1));
    }

    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    let command = match DhCommand::parse(&borrowed) {
        Ok(command) => command,
        Err(error) => return error_result(error),
    };
    if matches!(command, DhCommand::Create { .. }) && actor.location().is_none() {
        return CommandResult::Usage("hologram create must be run by a player".to_owned());
    }
    if matches!(command, DhCommand::Reload) {
        return match service.reload_file() {
            Ok(count) => CommandResult::Ok(Some(format!("Reloaded {count} hologram(s)."))),
            Err(error) => error_result(error),
        };
    }

    let position = actor
        .location()
        .map_or_else(|| Position::new("world", 0.0, 0.0, 0.0), Position::from);
    let permissions = ActorPermissions {
        actor,
        provider: server.permissions(),
    };
    let context = CommandContext {
        sender: actor.player_id().map_or(0, PlayerId::from),
        sender_name: actor.name(),
        sender_position: &position,
        permissions: &permissions,
    };

    match service.lock().execute(&command, &context) {
        Ok(response) => CommandResult::Ok(Some(response.messages.join("\n"))),
        Err(error) => error_result(error),
    }
}

fn info(service: &HologramService, name: Option<&String>) -> CommandResult {
    let Some(name) = name else {
        return CommandResult::Usage("/hologram info <name>".to_owned());
    };
    let hologram = match service.get(name) {
        Ok(hologram) => hologram,
        Err(error) => return error_result(error),
    };
    let lines = hologram.page(0).map_or(0, |page| page.lines.len());
    CommandResult::Ok(Some(format!(
        "{}: {} page(s), {lines} line(s) on page 1 at {} {} {} {}",
        hologram.name,
        hologram.page_count(),
        hologram.location.world,
        hologram.location.x,
        hologram.location.y,
        hologram.location.z,
    )))
}

fn error_result(error: HologramError) -> CommandResult {
    match &error {
        HologramError::PermissionDenied(node) => {
            CommandResult::Denied(format!("missing permission: {node}"))
        }
        HologramError::InvalidArgument(_)
        | HologramError::PageOutOfRange { .. }
        | HologramError::LineOutOfRange { .. } => CommandResult::Usage(error.to_string()),
        _ => CommandResult::Error(error.to_string()),
    }
}
