use nidril_core::promotion::{plan, rollback, unannounced, Environment, Migration};

fn environment(name: &str, database: &str) -> Environment {
    Environment {
        name: name.into(),
        settings: [("database".to_string(), database.to_string())].into(),
    }
}

#[test]
fn the_same_digest_is_promoted_and_a_changed_environment_needs_a_new_plan() {
    let production = environment("production", "postgres16");
    let promotion = plan("sha256:abc", &production);
    assert_eq!(promotion.digest, "sha256:abc");
    assert!(promotion.still_fits(&production));
    assert!(!promotion.still_fits(&environment("production", "postgres17")));
    assert!(!promotion.still_fits(&environment("staging", "postgres16")));
}

#[test]
fn a_rollback_leaves_data_and_a_destructive_migration_is_announced_first() {
    let data = vec!["database".to_string()];
    let back = rollback("previous", &data);
    assert_eq!(back.release, "previous");
    assert_eq!(back.data_left_as_is, data);
    let migrations = [
        Migration {
            name: "add column".into(),
            destructive: false,
        },
        Migration {
            name: "drop table".into(),
            destructive: true,
        },
    ];
    assert_eq!(unannounced(&migrations, &[]), ["drop table"]);
    assert!(unannounced(&migrations, &["drop table".to_string()]).is_empty());
}
