use sunrise_holograms::PlayerId;
use sunrise_holograms::action::{ActionEffect, ClickAction, ClickContext};
use sunrise_holograms::placeholder::{LiteralResolver, MapResolver};

const PLAYER: PlayerId = 42;

fn context<'a>(name: &'a str) -> ClickContext<'a> {
    ClickContext {
        player: PLAYER,
        player_name: name,
    }
}

#[test]
fn click_actions_parse_all_prefixes() {
    assert_eq!(ClickAction::parse("NEXT_PAGE"), Ok(ClickAction::NextPage));
    assert_eq!(ClickAction::parse("prev_page"), Ok(ClickAction::PrevPage));
    assert_eq!(ClickAction::parse("PAGE:3"), Ok(ClickAction::Page(3)));
    assert_eq!(
        ClickAction::parse("COMMAND:/spawn"),
        Ok(ClickAction::Command("/spawn".into()))
    );
    assert_eq!(
        ClickAction::parse("CONSOLE:say hi"),
        Ok(ClickAction::Console("say hi".into()))
    );
    assert_eq!(
        ClickAction::parse("MESSAGE:&aHello"),
        Ok(ClickAction::Message("&aHello".into()))
    );
}

#[test]
fn next_and_prev_page_wrap_around() {
    let context = context("Alice");
    let resolver = LiteralResolver;

    assert_eq!(
        ClickAction::NextPage.execute(&context, 3, 2, &resolver),
        Ok(vec![ActionEffect::SwitchPage(0)])
    );
    assert_eq!(
        ClickAction::PrevPage.execute(&context, 3, 0, &resolver),
        Ok(vec![ActionEffect::SwitchPage(2)])
    );
    assert_eq!(
        ClickAction::NextPage.execute(&context, 1, 0, &resolver),
        Ok(vec![ActionEffect::SwitchPage(0)])
    );
    assert!(
        ClickAction::NextPage
            .execute(&context, 0, 0, &resolver)
            .is_err()
    );
    assert!(
        ClickAction::PrevPage
            .execute(&context, 0, 0, &resolver)
            .is_err()
    );
}

#[test]
fn page_click_rejects_out_of_range_target() {
    let context = context("Alice");
    let resolver = LiteralResolver;

    assert_eq!(
        ClickAction::Page(2).execute(&context, 3, 0, &resolver),
        Ok(vec![ActionEffect::SwitchPage(1)])
    );
    assert!(
        ClickAction::Page(4)
            .execute(&context, 3, 0, &resolver)
            .is_err()
    );
    assert!(
        ClickAction::Page(0)
            .execute(&context, 3, 0, &resolver)
            .is_err()
    );
    assert!(
        ClickAction::Page(1)
            .execute(&context, 0, 0, &resolver)
            .is_err()
    );
}

#[test]
fn command_and_message_actions_resolve_placeholders() {
    let context = context("Alice");
    let resolver = MapResolver::new().with("%server%", "survival");

    assert_eq!(
        ClickAction::Command("warp %player% %server%".into()).execute(&context, 1, 0, &resolver),
        Ok(vec![ActionEffect::PlayerCommand(
            "warp Alice survival".into()
        )])
    );
    assert_eq!(
        ClickAction::Console("say %player% joined %server%".into())
            .execute(&context, 1, 0, &resolver),
        Ok(vec![ActionEffect::ConsoleCommand(
            "say Alice joined survival".into()
        )])
    );
    assert_eq!(
        ClickAction::Message("&aWelcome %player% to %server%".into())
            .execute(&context, 1, 0, &resolver),
        Ok(vec![ActionEffect::Message(
            "&aWelcome Alice to survival".into()
        )])
    );
}

#[test]
fn unknown_click_actions_are_rejected() {
    for raw in [
        "",
        "   ",
        "NEXT",
        "NEXT_PAGE:1",
        "PAGE",
        "PAGE:x",
        "PAGE:0",
        "COMMAND:",
        "CONSOLE:   ",
        "MESSAGE:",
        "TELEPORT:spawn",
    ] {
        assert!(
            ClickAction::parse(raw).is_err(),
            "{raw:?} should be rejected"
        );
    }
}
