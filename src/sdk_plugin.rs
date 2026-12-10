//! `sunrise-plugin-sdk` v3.3.0 host binding for the hologram engine.

use std::sync::{Arc, Mutex, MutexGuard};

use sunrise_plugin_sdk::prelude::{
    ArgSpec, ArgumentType, CommandActor, CommandResult, CommandSpec, Plugin, PluginContext,
    PluginMeta, SdkResult, ServerContext,
};

use crate::command::{CommandContext, DhCommand, PermissionProvider};
use crate::hologram::Hologram;
use crate::manager::HologramManager;
use crate::sdk::permission::PermissionProvider as SdkPermissionProvider;
use crate::{HologramError, PlayerId, Position};

/// Thread-safe facade over [`HologramManager`] shared between the service registry and commands.
pub struct HologramService {
    manager: Mutex<HologramManager>,
}

impl HologramService {
    pub fn new() -> Self {
        Self::with_manager(HologramManager::new())
    }

    pub fn with_manager(manager: HologramManager) -> Self {
        Self {
            manager: Mutex::new(manager),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HologramManager> {
        match self.manager.lock() {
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
    }
}

impl Default for HologramService {
    fn default() -> Self {
        Self::new()
    }
}

/// `sunrise-plugin-sdk` v3.3.0 host binding for `sunrise-holograms`.
pub struct HologramsPlugin {
    meta: PluginMeta,
    service: Arc<HologramService>,
}

impl HologramsPlugin {
    pub const NAME: &'static str = "sunrise-holograms";

    pub fn new() -> Self {
        Self::with_service(Arc::new(HologramService::new()))
    }

    pub fn with_service(service: Arc<HologramService>) -> Self {
        Self {
            meta: PluginMeta::new(Self::NAME, env!("CARGO_PKG_VERSION")),
            service,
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
        ctx.register_service(Arc::clone(&self.service))?;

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

    fn on_disable(&mut self, _ctx: &mut PluginContext<'_>) -> SdkResult<()> {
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
