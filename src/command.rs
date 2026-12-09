//! `/dh` command router for creating and editing holograms.

use std::collections::BTreeSet;

use crate::line::HologramLine;
use crate::manager::HologramManager;
use crate::{PlayerId, Position, Result, invalid_argument};

/// Parsed `/dh` subcommand. All user-facing indexes stay 1-based until execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DhCommand {
    Create {
        name: String,
    },
    Delete {
        name: String,
    },
    MoveHere {
        name: String,
    },
    Line {
        name: String,
        page: usize,
        line: usize,
        text: String,
    },
    LineAdd {
        name: String,
        page: usize,
        text: String,
    },
    LineRemove {
        name: String,
        page: usize,
        line: usize,
    },
    PageAdd {
        name: String,
        line: String,
    },
    PageInsert {
        name: String,
        index: usize,
        line: String,
    },
    PageRemove {
        name: String,
        index: usize,
    },
    List,
    Reload,
}

impl DhCommand {
    pub fn parse(args: &[&str]) -> Result<Self> {
        let head = args
            .first()
            .copied()
            .filter(|arg| !arg.trim().is_empty())
            .ok_or_else(|| {
                invalid_argument("usage: /dh <create|delete|movehere|line|page|list|reload>")
            })?;
        match head.to_ascii_lowercase().as_str() {
            "create" => Ok(Self::Create {
                name: require(args, 1, "create <name>")?.to_string(),
            }),
            "delete" | "del" | "remove" => Ok(Self::Delete {
                name: require(args, 1, "delete <name>")?.to_string(),
            }),
            "movehere" | "move" => Ok(Self::MoveHere {
                name: require(args, 1, "movehere <name>")?.to_string(),
            }),
            "line" => parse_line(args),
            "page" => parse_page(args),
            "list" => Ok(Self::List),
            "reload" => Ok(Self::Reload),
            other => Err(invalid_argument(format!("unknown /dh subcommand: {other}"))),
        }
    }

    /// The permission node guarding this subcommand.
    pub fn permission_node(&self) -> &'static str {
        match self {
            Self::Create { .. } => "dh.command.create",
            Self::Delete { .. } => "dh.command.delete",
            Self::MoveHere { .. } => "dh.command.movehere",
            Self::Line { .. } | Self::LineAdd { .. } | Self::LineRemove { .. } => "dh.command.line",
            Self::PageAdd { .. } | Self::PageInsert { .. } | Self::PageRemove { .. } => {
                "dh.command.page"
            }
            Self::List => "dh.command.list",
            Self::Reload => "dh.command.reload",
        }
    }
}

fn parse_line(args: &[&str]) -> Result<DhCommand> {
    let first = require(args, 1, "line <name> <page> <line> <text>")?;
    match first.to_ascii_lowercase().as_str() {
        "add" => Ok(DhCommand::LineAdd {
            name: require(args, 2, "line add <name> <page> <text>")?.to_string(),
            page: index(args, 3, "line add <name> <page> <text>")?,
            text: tail(args, 4, "line add <name> <page> <text>")?,
        }),
        "remove" => Ok(DhCommand::LineRemove {
            name: require(args, 2, "line remove <name> <page> <line>")?.to_string(),
            page: index(args, 3, "line remove <name> <page> <line>")?,
            line: index(args, 4, "line remove <name> <page> <line>")?,
        }),
        _ => Ok(DhCommand::Line {
            name: first.to_string(),
            page: index(args, 2, "line <name> <page> <line> <text>")?,
            line: index(args, 3, "line <name> <page> <line> <text>")?,
            text: tail(args, 4, "line <name> <page> <line> <text>")?,
        }),
    }
}

fn parse_page(args: &[&str]) -> Result<DhCommand> {
    let name = require(args, 1, "page <name> add|insert|remove ...")?.to_string();
    let operation = require(args, 2, "page <name> add|insert|remove ...")?;
    match operation.to_ascii_lowercase().as_str() {
        "add" => Ok(DhCommand::PageAdd {
            name,
            line: tail(args, 3, "page <name> add <text>")?,
        }),
        "insert" => Ok(DhCommand::PageInsert {
            name,
            index: index(args, 3, "page <name> insert <index> <text>")?,
            line: tail(args, 4, "page <name> insert <index> <text>")?,
        }),
        "remove" => Ok(DhCommand::PageRemove {
            name,
            index: index(args, 3, "page <name> remove <index>")?,
        }),
        other => Err(invalid_argument(format!(
            "unknown page operation: {other} (expected add, insert or remove)"
        ))),
    }
}

fn require<'a>(args: &'a [&str], position: usize, usage: &str) -> Result<&'a str> {
    args.get(position)
        .copied()
        .filter(|arg| !arg.trim().is_empty())
        .ok_or_else(|| invalid_argument(format!("usage: /dh {usage}")))
}

/// Parses a 1-based index and converts it to a zero-based internal index.
fn index(args: &[&str], position: usize, usage: &str) -> Result<usize> {
    let raw = require(args, position, usage)?;
    let parsed: usize = raw
        .parse()
        .map_err(|_| invalid_argument(format!("{raw:?} is not a number; usage: /dh {usage}")))?;
    if parsed == 0 {
        return Err(invalid_argument("indexes are 1-based"));
    }
    Ok(parsed - 1)
}

fn tail(args: &[&str], from: usize, usage: &str) -> Result<String> {
    if from >= args.len() {
        return Err(invalid_argument(format!("usage: /dh {usage}")));
    }
    let text = args[from..].join(" ");
    if text.trim().is_empty() {
        return Err(invalid_argument(format!("usage: /dh {usage}")));
    }
    Ok(text)
}

/// Caller identity and in-memory grants for `/dh` authorization.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Actor {
    pub name: String,
    pub admin: bool,
    pub permissions: BTreeSet<String>,
}

impl Actor {
    pub fn console() -> Self {
        Self {
            name: "console".to_owned(),
            admin: true,
            permissions: BTreeSet::new(),
        }
    }

    pub fn player(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            admin: false,
            permissions: BTreeSet::new(),
        }
    }

    pub fn grant(mut self, node: impl Into<String>) -> Self {
        self.permissions.insert(node.into());
        self
    }

    /// Admins and `*` holders bypass checks; everyone else needs the exact node.
    pub fn allowed(&self, node: &str) -> bool {
        self.admin || self.permissions.contains("*") || self.permissions.contains(node)
    }
}

/// Permission lookup used by the `/dh` router. Server adapters back this with
/// their real permission system.
pub trait PermissionProvider {
    fn has_permission(&self, node: &str) -> bool;
}

impl PermissionProvider for Actor {
    fn has_permission(&self, node: &str) -> bool {
        self.allowed(node)
    }
}

pub struct SdkPermissionAdapter<'a, P: ?Sized> {
    player: sunrise_plugin_sdk::identity::PlayerId,
    provider: &'a P,
}

impl<'a, P: ?Sized> SdkPermissionAdapter<'a, P> {
    pub fn new(player: impl Into<sunrise_plugin_sdk::identity::PlayerId>, provider: &'a P) -> Self {
        Self {
            player: player.into(),
            provider,
        }
    }
}

impl<P: sunrise_plugin_sdk::permission::PermissionProvider + ?Sized> PermissionProvider
    for SdkPermissionAdapter<'_, P>
{
    fn has_permission(&self, node: &str) -> bool {
        self.provider.has_permission(self.player, node)
    }
}

/// Who is running a `/dh` command and where they stand.
#[derive(Clone, Copy)]
pub struct CommandContext<'a> {
    pub sender: PlayerId,
    pub sender_name: &'a str,
    pub sender_position: &'a Position,
    pub permissions: &'a dyn PermissionProvider,
}

/// Human-readable result of a `/dh` command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandResponse {
    pub messages: Vec<String>,
}

impl CommandResponse {
    fn message(message: impl Into<String>) -> Self {
        Self {
            messages: vec![message.into()],
        }
    }
}

impl HologramManager {
    pub fn execute(
        &mut self,
        command: &DhCommand,
        context: &CommandContext<'_>,
    ) -> Result<CommandResponse> {
        let node = command.permission_node();
        if !context.permissions.has_permission(node) {
            return Err(crate::HologramError::PermissionDenied(node.to_owned()));
        }
        match command {
            DhCommand::Create { name } => {
                let line = HologramLine::parse("New hologram")?;
                let stored = self.create(name, context.sender_position.clone(), vec![line])?;
                Ok(CommandResponse::message(format!(
                    "Created hologram {stored}."
                )))
            }
            DhCommand::Delete { name } => {
                let removed = self.delete(name)?;
                Ok(CommandResponse::message(format!(
                    "Deleted hologram {}.",
                    removed.name
                )))
            }
            DhCommand::MoveHere { name } => {
                self.move_to(name, context.sender_position.clone())?;
                Ok(CommandResponse::message(format!(
                    "Moved hologram {name} here."
                )))
            }
            DhCommand::Line {
                name,
                page,
                line,
                text,
            } => {
                self.set_line(name, *page, *line, HologramLine::parse(text.clone())?)?;
                Ok(CommandResponse::message(format!(
                    "Updated line {} on page {} of {name}.",
                    line + 1,
                    page + 1
                )))
            }
            DhCommand::LineAdd { name, page, text } => {
                let index = self.add_line(name, *page, HologramLine::parse(text.clone())?)?;
                Ok(CommandResponse::message(format!(
                    "Added line {} to page {} of {name}.",
                    index + 1,
                    page + 1
                )))
            }
            DhCommand::LineRemove { name, page, line } => {
                self.remove_line(name, *page, *line)?;
                Ok(CommandResponse::message(format!(
                    "Removed line {} from page {} of {name}.",
                    line + 1,
                    page + 1
                )))
            }
            DhCommand::PageAdd { name, line } => {
                let index = self.add_page(name, vec![HologramLine::parse(line.clone())?])?;
                Ok(CommandResponse::message(format!(
                    "Added page {} to {name}.",
                    index + 1
                )))
            }
            DhCommand::PageInsert { name, index, line } => {
                let inserted =
                    self.insert_page(name, *index, vec![HologramLine::parse(line.clone())?])?;
                Ok(CommandResponse::message(format!(
                    "Inserted page {} into {name}.",
                    inserted + 1
                )))
            }
            DhCommand::PageRemove { name, index } => {
                self.remove_page(name, *index)?;
                Ok(CommandResponse::message(format!(
                    "Removed page {} from {name}.",
                    index + 1
                )))
            }
            DhCommand::List => {
                if self.is_empty() {
                    return Ok(CommandResponse::message("No holograms defined."));
                }
                let mut messages = Vec::with_capacity(self.len());
                for name in self.names() {
                    let hologram = self.get(&name)?;
                    messages.push(format!(
                        "{}: {} page(s), {} line(s) on page 1",
                        hologram.name,
                        hologram.page_count(),
                        hologram.page(0)?.lines.len()
                    ));
                }
                Ok(CommandResponse { messages })
            }
            DhCommand::Reload => {
                let count = self.reload()?;
                Ok(CommandResponse::message(format!(
                    "Reloaded {count} hologram(s)."
                )))
            }
        }
    }
}
