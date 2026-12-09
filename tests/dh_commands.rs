use sunrise_holograms::command::{Actor, CommandContext, DhCommand, PermissionProvider};
use sunrise_holograms::manager::HologramManager;
use sunrise_holograms::{HologramError, PlayerId, Position};

const SENDER: PlayerId = 3;

struct AllowAll;

impl PermissionProvider for AllowAll {
    fn has_permission(&self, _node: &str) -> bool {
        true
    }
}

static ALLOW_ALL: AllowAll = AllowAll;

fn parse(args: &[&str]) -> DhCommand {
    DhCommand::parse(args).expect("command should parse")
}

fn context(position: &Position) -> CommandContext<'_> {
    CommandContext {
        sender: SENDER,
        sender_name: "Admin",
        sender_position: position,
        permissions: &ALLOW_ALL,
    }
}

fn manager_with_spawn() -> (HologramManager, Position) {
    let mut manager = HologramManager::new();
    let position = Position::new("world", 1.0, 70.0, 2.0);
    let command = parse(&["create", "Spawn"]);
    manager
        .execute(&command, &context(&position))
        .expect("create should succeed");
    (manager, position)
}

#[test]
fn dh_router_creates_deletes_and_moves_holograms() {
    let (mut manager, position) = manager_with_spawn();
    assert!(manager.contains("spawn").expect("name should normalize"));
    assert_eq!(
        manager.get("spawn").expect("hologram exists").location,
        position
    );
    assert_eq!(manager.len(), 1);

    let moved = Position::new("world", 5.0, 71.0, 6.0);
    manager
        .execute(&parse(&["movehere", "spawn"]), &context(&moved))
        .expect("movehere should succeed");
    assert_eq!(
        manager.get("spawn").expect("hologram exists").location,
        moved
    );

    let response = manager
        .execute(&parse(&["delete", "spawn"]), &context(&moved))
        .expect("delete should succeed");
    assert!(response.messages[0].contains("Deleted"));
    assert!(manager.is_empty());
    assert_eq!(
        manager.execute(&parse(&["delete", "spawn"]), &context(&moved)),
        Err(HologramError::NotFound("spawn".into()))
    );
}

#[test]
fn dh_line_and_page_commands_edit_content() {
    let (mut manager, position) = manager_with_spawn();
    let context = context(&position);

    manager
        .execute(
            &parse(&["line", "spawn", "1", "1", "Hello", "%player%"]),
            &context,
        )
        .expect("line set should succeed");
    let hologram = manager.get("spawn").expect("hologram exists");
    assert_eq!(
        hologram.page(0).expect("page exists").lines[0].raw(),
        "Hello %player%"
    );

    manager
        .execute(&parse(&["line", "add", "spawn", "1", "Second"]), &context)
        .expect("line add should succeed");
    assert_eq!(
        manager
            .get("spawn")
            .expect("hologram exists")
            .page(0)
            .expect("page exists")
            .lines
            .len(),
        2
    );

    manager
        .execute(&parse(&["line", "remove", "spawn", "1", "2"]), &context)
        .expect("line remove should succeed");
    assert_eq!(
        manager
            .get("spawn")
            .expect("hologram exists")
            .page(0)
            .expect("page exists")
            .lines
            .len(),
        1
    );

    manager
        .execute(&parse(&["page", "spawn", "add", "Page two"]), &context)
        .expect("page add should succeed");
    assert_eq!(
        manager.get("spawn").expect("hologram exists").page_count(),
        2
    );

    manager
        .execute(
            &parse(&["page", "spawn", "insert", "1", "Inserted"]),
            &context,
        )
        .expect("page insert should succeed");
    let hologram = manager.get("spawn").expect("hologram exists");
    assert_eq!(hologram.page_count(), 3);
    assert_eq!(
        hologram.page(0).expect("page exists").lines[0].raw(),
        "Inserted"
    );

    manager
        .execute(&parse(&["page", "spawn", "remove", "2"]), &context)
        .expect("page remove should succeed");
    let hologram = manager.get("spawn").expect("hologram exists");
    assert_eq!(hologram.page_count(), 2);
    assert_eq!(
        hologram.page(0).expect("page exists").lines[0].raw(),
        "Inserted"
    );
}

#[test]
fn dh_list_and_reload_report_store_state() {
    let (mut manager, position) = manager_with_spawn();
    let context = context(&position);
    manager
        .execute(&parse(&["create", "Shop"]), &context)
        .expect("second create should succeed");

    let response = manager
        .execute(&parse(&["list"]), &context)
        .expect("list should succeed");
    assert_eq!(response.messages.len(), 2);
    assert!(response.messages[0].starts_with("shop:"));
    assert!(response.messages[1].starts_with("spawn:"));

    let document = manager.to_toml().expect("store should serialize");
    manager
        .load_toml(&document)
        .expect("store should reload from document");
    manager
        .execute(&parse(&["delete", "shop"]), &context)
        .expect("delete should succeed");
    assert!(!manager.contains("shop").expect("name should normalize"));

    let response = manager
        .execute(&parse(&["reload"]), &context)
        .expect("reload should succeed");
    assert!(response.messages[0].contains('2'));
    assert!(manager.contains("shop").expect("name should normalize"));

    let mut empty = HologramManager::new();
    assert_eq!(
        empty.execute(&parse(&["reload"]), &context),
        Err(HologramError::InvalidArgument(
            "no configuration source has been loaded".into()
        ))
    );
}

#[test]
fn dh_commands_reject_bad_arguments_and_missing_names() {
    assert!(DhCommand::parse(&[]).is_err());
    assert!(DhCommand::parse(&["fly"]).is_err());
    assert!(DhCommand::parse(&["line"]).is_err());
    assert!(DhCommand::parse(&["line", "spawn", "0", "1", "x"]).is_err());
    assert!(DhCommand::parse(&["line", "spawn", "1", "1"]).is_err());
    assert!(DhCommand::parse(&["page", "spawn", "add"]).is_err());
    assert!(DhCommand::parse(&["page", "spawn", "remove", "zero"]).is_err());
    assert!(DhCommand::parse(&["create", "bad name"]).is_ok());

    let (mut manager, position) = manager_with_spawn();
    let context = context(&position);
    assert_eq!(
        manager.execute(&parse(&["create", "spawn"]), &context),
        Err(HologramError::AlreadyExists("spawn".into()))
    );
    assert!(matches!(
        manager.execute(&parse(&["line", "spawn", "1", "5", "x"]), &context),
        Err(HologramError::LineOutOfRange { .. })
    ));
    assert!(matches!(
        manager.execute(&parse(&["page", "spawn", "remove", "1"]), &context),
        Err(HologramError::InvalidArgument(_))
    ));
    assert!(matches!(
        manager.execute(&parse(&["create", "bad name"]), &context),
        Err(HologramError::InvalidArgument(_))
    ));
    assert_eq!(
        manager.execute(&parse(&["movehere", "ghost"]), &context),
        Err(HologramError::NotFound("ghost".into()))
    );
}

#[test]
fn dh_commands_are_gated_by_permission_nodes() {
    let position = Position::new("world", 1.0, 70.0, 2.0);
    let mut manager = HologramManager::new();
    let bob = Actor::player("Bob");
    let denied = CommandContext {
        sender: 4,
        sender_name: "Bob",
        sender_position: &position,
        permissions: &bob,
    };

    assert_eq!(
        manager.execute(&parse(&["create", "Spawn"]), &denied),
        Err(HologramError::PermissionDenied("dh.command.create".into()))
    );
    assert!(manager.is_empty());
    assert_eq!(
        manager.execute(&parse(&["list"]), &denied),
        Err(HologramError::PermissionDenied("dh.command.list".into()))
    );

    let creator = bob.clone().grant("dh.command.create");
    let granted = CommandContext {
        permissions: &creator,
        ..denied
    };
    manager
        .execute(&parse(&["create", "Spawn"]), &granted)
        .expect("granted create should succeed");
    assert!(manager.contains("spawn").expect("name normalizes"));

    let admin = Actor::console();
    let console = CommandContext {
        sender: 0,
        sender_name: "console",
        sender_position: &position,
        permissions: &admin,
    };
    manager
        .execute(&parse(&["delete", "spawn"]), &console)
        .expect("console delete should succeed");
    assert!(manager.is_empty());

    assert_eq!(
        parse(&["del", "spawn"]).permission_node(),
        "dh.command.delete"
    );
    assert_eq!(
        parse(&["page", "spawn", "add", "x"]).permission_node(),
        "dh.command.page"
    );
}
