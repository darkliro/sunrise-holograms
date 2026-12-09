use std::collections::BTreeSet;

use serde::Deserialize;

const TEST_SOURCES: [&str; 5] = [
    include_str!("hologram_model.rs"),
    include_str!("viewers.rs"),
    include_str!("actions.rs"),
    include_str!("dh_commands.rs"),
    include_str!("parity_ledger.rs"),
];

#[derive(Deserialize)]
struct Ledger {
    topic: Vec<Topic>,
}

#[derive(Deserialize)]
struct Topic {
    id: String,
    kind: String,
    status: String,
    tests: Vec<String>,
    weight: u32,
}

fn ledger() -> Ledger {
    toml::from_str(include_str!("../PARITY_LEDGER.toml")).expect("ledger should parse")
}

#[test]
fn parity_ledger_topics_are_well_formed() {
    let ledger = ledger();
    assert!(!ledger.topic.is_empty(), "ledger needs topics");

    let mut ids = BTreeSet::new();
    for topic in &ledger.topic {
        assert!(!topic.id.is_empty(), "topic id cannot be empty");
        assert!(
            ids.insert(topic.id.clone()),
            "duplicate topic: {}",
            topic.id
        );
        assert!(
            matches!(
                topic.status.as_str(),
                "done" | "partial" | "todo" | "platform"
            ),
            "{} has an unknown status: {}",
            topic.id,
            topic.status
        );
        assert!(
            matches!(topic.weight, 1..=3),
            "{} has an invalid weight",
            topic.id
        );
        assert!(!topic.kind.is_empty(), "{} needs a kind", topic.id);
        if topic.status == "done" {
            assert!(
                !topic.tests.is_empty(),
                "{} is done but references no tests",
                topic.id
            );
        }
    }
}

#[test]
fn parity_ledger_tests_reference_existing_tests() {
    let ledger = ledger();
    let sources = TEST_SOURCES.join("\n");
    let mut referenced = BTreeSet::new();
    for topic in &ledger.topic {
        for test in &topic.tests {
            referenced.insert(test.clone());
            let needle = format!("fn {test}(");
            assert!(
                sources.contains(&needle),
                "{} references missing test {test}",
                topic.id
            );
        }
    }
    assert!(
        !referenced.is_empty(),
        "ledger should reference at least one test"
    );
}
