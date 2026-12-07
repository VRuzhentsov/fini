use super::*;
use clap::CommandFactory;
use diesel::prelude::*;
use std::path::Path;

fn assert_not_raw_json(text: &str) {
    let trimmed = text.trim_start();
    assert!(
        !trimmed.starts_with('{') && !trimmed.starts_with('['),
        "default CLI output must be human-readable, got: {text}"
    );
}

fn seed_unknown_schema_migration_db(db_path: &Path) {
    let mut conn = SqliteConnection::establish(db_path.to_str().expect("valid temp db path"))
        .expect("open db path");

    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS __diesel_schema_migrations (
                version VARCHAR(50) PRIMARY KEY NOT NULL,
                run_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
    )
    .execute(&mut conn)
    .expect("create migrations metadata table");
    diesel::sql_query("INSERT INTO __diesel_schema_migrations (version) VALUES ('99999999999999')")
        .execute(&mut conn)
        .expect("seed unknown future migration version");
}

static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn with_cli_env(test: impl FnOnce()) {
    let guard = ENV_LOCK.lock().expect("lock env");
    let saved = [
        "FINI_DB_PATH",
        "FINI_DISABLE_AUTO_UPDATE",
        "FINI_INSTALL_CHANNEL",
    ]
    .map(|name| (name, std::env::var_os(name)));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(test));
    for (name, value) in saved {
        match value {
            Some(value) => std::env::set_var(name, value),
            None => std::env::remove_var(name),
        }
    }
    drop(guard);
    if let Err(error) = result {
        std::panic::resume_unwind(error);
    }
}

#[test]
fn quest_metadata_parser_accepts_named_values_uses_create_defaults_and_rejects_invalid_values() {
    let create_default = Cli::try_parse_from(["fini", "quest", "create", "--title", "Default"])
        .expect("parse create defaults");
    let create_named = Cli::try_parse_from([
        "fini",
        "quest",
        "create",
        "--title",
        "Named",
        "--energy",
        "large",
        "--priority",
        "high",
    ])
    .expect("parse named create metadata");
    let update_named = Cli::try_parse_from([
        "fini",
        "quest",
        "update",
        "--id",
        "quest-1",
        "--energy",
        "small",
        "--priority",
        "low",
    ])
    .expect("parse named update metadata");

    let Some(Command::Quest { command }) = create_default.command else {
        panic!("expected quest create defaults");
    };
    let QuestCommand::Create(args) = *command else {
        panic!("expected quest create defaults");
    };
    assert_eq!(args.energy, "medium");
    assert_eq!(args.priority, "medium");

    let Some(Command::Quest { command }) = create_named.command else {
        panic!("expected named quest create");
    };
    let QuestCommand::Create(args) = *command else {
        panic!("expected named quest create");
    };
    assert_eq!(args.energy, "large");
    assert_eq!(args.priority, "high");

    let Some(Command::Quest { command }) = update_named.command else {
        panic!("expected named quest update");
    };
    let QuestCommand::Update(args) = *command else {
        panic!("expected named quest update");
    };
    assert_eq!(args.energy.as_deref(), Some("small"));
    assert_eq!(args.priority.as_deref(), Some("low"));

    for command in [
        vec![
            "fini", "quest", "create", "--title", "Bad", "--energy", "tiny",
        ],
        vec![
            "fini",
            "quest",
            "create",
            "--title",
            "Bad",
            "--priority",
            "urgent",
        ],
        vec![
            "fini", "quest", "update", "--id", "quest-1", "--energy", "high",
        ],
        vec![
            "fini",
            "quest",
            "update",
            "--id",
            "quest-1",
            "--priority",
            "4",
        ],
    ] {
        assert!(Cli::try_parse_from(command).is_err());
    }
}

#[test]
fn quest_metadata_handler_serializes_named_values_for_create_and_update() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        std::env::set_var("FINI_DB_PATH", &db_path);

        let ctx = CliContext::new()
            .unwrap_or_else(|error| panic!("initialize isolated CLI database: {}", error.message));
        let create = Cli::try_parse_from([
            "fini",
            "quest",
            "create",
            "--title",
            "Ship release",
            "--energy",
            "large",
            "--priority",
            "high",
        ])
        .expect("parse metadata create");
        let create_command = match create.command {
            Some(Command::Quest { command }) => *command,
            _ => panic!("expected quest create command"),
        };
        let created = receive_quest(&ctx, create_command)
            .unwrap_or_else(|error| panic!("create quest with metadata: {}", error.message));
        assert_eq!(created["energy"], "large");
        assert_eq!(created["priority"], "high");
        let id = created["id"].as_str().expect("created id").to_string();

        let update = Cli::try_parse_from([
            "fini",
            "quest",
            "update",
            "--id",
            &id,
            "--energy",
            "small",
            "--priority",
            "low",
        ])
        .expect("parse metadata update");
        let update_command = match update.command {
            Some(Command::Quest { command }) => *command,
            _ => panic!("expected quest update command"),
        };
        let updated = receive_quest(&ctx, update_command)
            .unwrap_or_else(|error| panic!("update quest metadata: {}", error.message));
        assert_eq!(updated["energy"], "small");
        assert_eq!(updated["priority"], "low");

        drop(ctx);
        std::env::remove_var("FINI_DB_PATH");
        let _ = std::fs::remove_file(db_path);
    });
}

#[test]
fn quest_metadata_help_lists_named_values_defaults_and_update_preservation() {
    let mut create = Cli::command();
    let create_help = create
        .find_subcommand_mut("quest")
        .expect("quest command")
        .find_subcommand_mut("create")
        .expect("quest create command")
        .render_long_help()
        .to_string();
    assert!(create_help.contains("--energy <ENERGY>"));
    assert!(create_help.contains("[default: medium]"));
    assert!(create_help.contains("small"));
    assert!(create_help.contains("large"));
    assert!(create_help.contains("--priority <PRIORITY>"));
    assert!(create_help.contains("low"));
    assert!(create_help.contains("high"));

    let mut update = Cli::command();
    let update_help = update
        .find_subcommand_mut("quest")
        .expect("quest command")
        .find_subcommand_mut("update")
        .expect("quest update command")
        .render_long_help()
        .to_string();
    assert!(update_help.contains("--energy <ENERGY>"));
    assert!(update_help.contains("--priority <PRIORITY>"));
    assert!(update_help.contains("omit to preserve"));
}

#[test]
fn nullable_update_argument_distinguishes_omitted_text_empty_and_literal_null() {
    use crate::models::QuestFieldPatch;

    assert_eq!(parse_nullable_quest_patch(None), QuestFieldPatch::Unchanged);
    assert_eq!(
        parse_nullable_quest_patch(Some("notes".to_string())),
        QuestFieldPatch::Set("notes".to_string())
    );
    assert_eq!(
        parse_nullable_quest_patch(Some(String::new())),
        QuestFieldPatch::Set(String::new())
    );
    assert_eq!(
        parse_nullable_quest_patch(Some("null".to_string())),
        QuestFieldPatch::Clear
    );
}

#[test]
fn repeat_alias_parser_accepts_only_supported_presets_for_create_and_update() {
    for command in [
        vec!["fini", "quest", "create", "--title", "Pay rent"],
        vec!["fini", "quest", "update", "--id", "quest-1"],
    ] {
        for repeat in ["daily", "weekdays", "weekly", "monthly", "yearly", "null"] {
            let mut args = command.clone();
            args.extend(["--repeat", repeat]);
            Cli::try_parse_from(args)
                .unwrap_or_else(|err| panic!("parse --repeat {repeat} for {}: {err}", command[2]));
        }

        let mut invalid = command;
        invalid.extend(["--repeat", "hourly"]);
        assert!(
            Cli::try_parse_from(invalid).is_err(),
            "unsupported repeat aliases must fail"
        );
    }
}

#[test]
fn repeat_alias_normalizes_presets_to_canonical_repeat_rules() {
    for (alias, expected) in [
        ("daily", r#"{"preset":"daily"}"#),
        ("weekdays", r#"{"preset":"weekdays"}"#),
        ("weekly", r#"{"preset":"weekly"}"#),
        ("monthly", r#"{"preset":"monthly"}"#),
        ("yearly", r#"{"preset":"yearly"}"#),
    ] {
        assert_eq!(normalize_repeat_alias(alias), expected);
    }
    assert_eq!(normalize_repeat_alias("null"), "null");
}

#[test]
fn create_repeat_null_creates_a_non_repeating_quest_without_day_marks() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        std::env::set_var("FINI_DB_PATH", &db_path);

        let ctx = CliContext::new()
            .unwrap_or_else(|err| panic!("initialize isolated CLI database: {}", err.message));
        let cli = Cli::try_parse_from([
            "fini",
            "quest",
            "create",
            "--title",
            "One-time task",
            "--repeat",
            "null",
        ])
        .expect("parse quest create --repeat null");
        let command = match cli.command {
            Some(Command::Quest { command }) => *command,
            _ => panic!("expected quest create command"),
        };

        let created = receive_quest(&ctx, command)
            .unwrap_or_else(|err| panic!("create non-repeating quest: {}", err.message));
        assert_eq!(created["repeat_rule"], Value::Null);

        let marks = ctx
            .quests
            .all_occurrences()
            .expect("count occurrence marks");
        assert_eq!(
            marks.len(),
            0,
            "--repeat null makes a one-time quest, with no day rows"
        );

        drop(ctx);
        std::env::remove_var("FINI_DB_PATH");
        let _ = std::fs::remove_file(db_path);
    });
}

#[test]
fn quest_create_stores_raw_cli_checklist_and_updates_its_check() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        std::env::set_var("FINI_DB_PATH", &db_path);

        let ctx = CliContext::new()
            .unwrap_or_else(|err| panic!("initialize isolated CLI database: {}", err.message));
        let create_cli = Cli::try_parse_from([
            "fini",
            "quest",
            "create",
            "--title",
            "Pack bag",
            "--checklist=- [ ] headphones",
        ])
        .expect("parse checklist create");
        let create_command = match create_cli.command {
            Some(Command::Quest { command }) => *command,
            _ => panic!("expected quest create command"),
        };
        let created = receive_quest(&ctx, create_command)
            .unwrap_or_else(|err| panic!("create checklist quest: {}", err.message));
        let quest_id = created["id"]
            .as_str()
            .expect("created quest id")
            .to_string();

        let stored_quest = ctx
            .quests
            .get(&quest_id)
            .expect("load created checklist quest");
        let stored_checklist = stored_quest
            .description
            .as_deref()
            .expect("created checklist text");
        let items = crate::models::checklist::parse(stored_checklist);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].text, "headphones");
        assert_eq!(stored_checklist, "- [ ] headphones");
        let check_cli = Cli::try_parse_from([
            "fini",
            "quest",
            "update",
            "--id",
            &quest_id,
            "--description=- [x] headphones",
        ])
        .expect("parse checklist description update");
        let check_command = match check_cli.command {
            Some(Command::Quest { command }) => *command,
            _ => panic!("expected quest update command"),
        };
        let checked = receive_quest(&ctx, check_command)
            .unwrap_or_else(|err| panic!("check listed checklist item: {}", err.message));
        let checked_items = crate::models::checklist::parse(
            checked["description"]
                .as_str()
                .expect("checked checklist text"),
        );
        assert_eq!(checked_items[0].text, "headphones");
        assert!(checked_items[0].checked);

        drop(ctx);
        std::env::remove_var("FINI_DB_PATH");
        let _ = std::fs::remove_file(db_path);
    });
}

#[test]
fn quest_update_stores_raw_cli_checklist_in_the_quest_template() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        std::env::set_var("FINI_DB_PATH", &db_path);

        let ctx = CliContext::new()
            .unwrap_or_else(|err| panic!("initialize isolated CLI database: {}", err.message));
        let create_cli = Cli::try_parse_from([
            "fini", "quest", "create", "--title", "Pack bag", "--repeat", "daily", "--item",
            "old item",
        ])
        .expect("parse recurring checklist create");
        let create_command = match create_cli.command {
            Some(Command::Quest { command }) => *command,
            _ => panic!("expected quest create command"),
        };
        let created = receive_quest(&ctx, create_command)
            .unwrap_or_else(|err| panic!("create recurring checklist: {}", err.message));
        let quest_id = created["id"]
            .as_str()
            .expect("created quest id")
            .to_string();

        let set_template_cli = Cli::try_parse_from([
            "fini",
            "quest",
            "update",
            "--id",
            &quest_id,
            "--description=- [ ] headphones",
        ])
        .expect("parse quest template update");
        let set_template_command = match set_template_cli.command {
            Some(Command::Quest { command }) => *command,
            _ => panic!("expected quest update command"),
        };
        receive_quest(&ctx, set_template_command)
            .unwrap_or_else(|err| panic!("set checklist template: {}", err.message));

        // The CLI edits the quest template.
        let stored_quest = ctx.quests.get(&quest_id).expect("load updated quest");

        {
            let stored_checklist = stored_quest
                .description
                .as_deref()
                .expect("quest checklist md");
            let items = crate::models::checklist::parse(stored_checklist);
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].text, "headphones");
            assert_eq!(stored_checklist, "- [ ] headphones");
        }

        drop(ctx);
        std::env::remove_var("FINI_DB_PATH");
        let _ = std::fs::remove_file(db_path);
    });
}

#[test]
fn repeat_alias_conflicts_with_legacy_repeat_rule_and_preserves_update_null_clear() {
    let legacy = Cli::try_parse_from([
        "fini",
        "quest",
        "create",
        "--title",
        "Pay rent",
        "--repeat-rule",
        r#"{"preset":"weekly"}"#,
    ])
    .expect("legacy --repeat-rule remains accepted");
    let Some(Command::Quest { command }) = legacy.command else {
        panic!("expected quest create command");
    };
    let QuestCommand::Create(args) = *command else {
        panic!("expected quest create command");
    };
    let legacy_rule = args.repeat_rule;
    assert_eq!(legacy_rule.as_deref(), Some(r#"{"preset":"weekly"}"#));

    let conflict = Cli::try_parse_from([
        "fini",
        "quest",
        "create",
        "--title",
        "Pay rent",
        "--repeat",
        "monthly",
        "--repeat-rule",
        r#"{"preset":"weekly"}"#,
    ]);
    assert!(
        conflict.is_err(),
        "--repeat and --repeat-rule cannot be combined"
    );

    assert_eq!(
        parse_nullable_quest_patch(Some(normalize_repeat_alias("null"))),
        crate::models::QuestFieldPatch::Clear,
        "--repeat null must retain update clear semantics"
    );
}

#[test]
fn export_parser_preserves_repeated_space_ids() {
    let cli = Cli::try_parse_from([
        "fini",
        "export",
        "--path",
        "backup.zip",
        "--space-id",
        "space-a",
        "--space-id",
        "space-b",
    ])
    .expect("parse top-level export");

    let args = match cli.command {
        Some(Command::Export(args)) => args,
        _ => panic!("expected top-level export command"),
    };

    assert_eq!(args.path, "backup.zip");
    assert_eq!(args.space_id, ["space-a", "space-b"]);
    assert!(!args.all_spaces);
}

#[test]
fn top_level_import_inspect_emits_manifest_json_without_mutating_target_db() {
    with_cli_env(|| {
        let source_dir = tempfile::tempdir().expect("create source data folder");
        let target_dir = tempfile::tempdir().expect("create target data folder");
        let source_db_path = source_dir.path().join("fini.db");
        let target_db_path = target_dir.path().join("fini.db");
        let backup_path = source_db_path.with_extension("zip");
        let source = CliContext::from_pool(
            DbPool::open(&source_db_path).expect("open source database"),
            source_dir.path().to_path_buf(),
        )
        .unwrap_or_else(|err| panic!("create source context: {}", err.message));
        source
            .spaces
            .create_space(&crate::models::Space {
                id: "inspect-space".to_string(),
                name: "Inspectable space".to_string(),
                item_order: 10,
                created_at: crate::services::db::utc_now(),
            })
            .expect("seed source database");
        backup::export_backup(&source.spaces, &backup_path, &["inspect-space".to_string()])
            .expect("create backup archive");
        drop(source);

        // One test connection closes and checkpoints the WAL before the file comparison.
        // A larger pool can still close a connection on a worker after this context drops.
        let target = CliContext::from_pool(
            DbPool::open_for_test(&target_db_path),
            target_dir.path().to_path_buf(),
        )
        .unwrap_or_else(|err| panic!("create target context: {}", err.message));
        target
            .spaces
            .create_space(&crate::models::Space {
                id: "target-space".to_string(),
                name: "Untouched target space".to_string(),
                item_order: 10,
                created_at: crate::services::db::utc_now(),
            })
            .expect("seed target database");
        drop(target);
        assert!(!target_db_path.with_extension("db-wal").exists());
        assert!(!target_db_path.with_extension("db-shm").exists());
        let target_before =
            std::fs::read(&target_db_path).expect("read target database before inspect");

        std::env::set_var("FINI_DB_PATH", &target_db_path);
        let inspection = receive_import(&BackupInspectArgs {
            path: backup_path.to_string_lossy().into_owned(),
            inspect: true,
            verify: false,
            dry_run: false,
            map_space: vec![],
        })
        .unwrap_or_else(|err| panic!("inspect backup without a local database: {}", err.message));
        let execute_result = execute(Cli {
            json: true,
            command: Some(Command::Import(BackupInspectArgs {
                path: backup_path.to_string_lossy().into_owned(),
                inspect: true,
                verify: false,
                dry_run: false,
                map_space: vec![],
            })),
        });
        std::env::remove_var("FINI_DB_PATH");

        assert_eq!(
            execute_result.unwrap_or_else(|err| panic!("execute import inspect: {}", err.message)),
            EXIT_SUCCESS
        );
        let output = serde_json::to_string(&inspection).expect("serialize inspection as JSON");
        let parsed: Value = serde_json::from_str(&output).expect("inspection output is valid JSON");
        assert_eq!(parsed["valid"], true);
        assert_eq!(parsed["manifest"]["counts"]["spaces"], 1);
        assert_eq!(parsed["manifest"]["spaces"][0]["id"], "inspect-space");
        assert!(!target_db_path.with_extension("db-wal").exists());
        assert!(!target_db_path.with_extension("db-shm").exists());
        let target_after =
            std::fs::read(&target_db_path).expect("read target database after inspect");
        assert_eq!(
            target_after, target_before,
            "inspection must not mutate the target database"
        );

        let _ = std::fs::remove_file(backup_path);
        let _ = std::fs::remove_file(source_db_path);
        let _ = std::fs::remove_file(target_db_path);
    });
}

#[test]
fn top_level_import_verify_parses_repeated_space_mappings() {
    let cli = Cli::try_parse_from([
        "fini",
        "import",
        "--path",
        "backup.zip",
        "--verify",
        "--map-space",
        "backup-new=create_new",
        "--map-space",
        "backup-existing=use_existing:local-space",
    ])
    .expect("parse top-level verify mappings");
    let args = match cli.command {
        Some(Command::Import(args)) => args,
        _ => panic!("expected top-level import command"),
    };
    let mappings = match parse_backup_space_mappings(&args.map_space) {
        Ok(mappings) => mappings,
        Err(err) => panic!("parse repeated space mapping values: {}", err.message),
    };

    assert!(args.verify);
    assert_eq!(mappings.len(), 2);
    assert_eq!(mappings[0].backup_space_id, "backup-new");
    assert_eq!(mappings[0].mode, "create_new");
    assert_eq!(mappings[1].backup_space_id, "backup-existing");
    assert_eq!(mappings[1].mode, "use_existing");
    assert_eq!(mappings[1].local_space_id.as_deref(), Some("local-space"));
}

#[test]
fn top_level_import_verify_rejects_duplicate_backup_space_mappings() {
    let mappings = vec![
        "backup-space=create_new".to_string(),
        "backup-space=use_existing:local-space".to_string(),
    ];

    let err = parse_backup_space_mappings(&mappings)
        .expect_err("duplicate backup space mappings must be rejected");

    assert_eq!(
        err.message,
        "--map-space backup space ID is duplicated: backup-space"
    );
}

#[test]
fn top_level_import_verify_reports_missing_custom_space_mapping_without_mutating_target_db() {
    with_cli_env(|| {
        let source_dir = tempfile::tempdir().expect("create source data folder");
        let target_dir = tempfile::tempdir().expect("create target data folder");
        let source_db_path = source_dir.path().join("fini.db");
        let target_db_path = target_dir.path().join("fini.db");
        let backup_path = source_db_path.with_extension("zip");
        let source = CliContext::from_pool(
            DbPool::open(&source_db_path).expect("open source database"),
            source_dir.path().to_path_buf(),
        )
        .unwrap_or_else(|err| panic!("create source context: {}", err.message));
        source
            .spaces
            .create_space(&crate::models::Space {
                id: "custom-verify-space".to_string(),
                name: "Custom verify space".to_string(),
                item_order: 10,
                created_at: crate::services::db::utc_now(),
            })
            .expect("seed source database");
        backup::export_backup(
            &source.spaces,
            &backup_path,
            &["custom-verify-space".to_string()],
        )
        .expect("create backup archive");
        drop(source);

        let target = CliContext::from_pool(
            DbPool::open(&target_db_path).expect("open target database"),
            target_dir.path().to_path_buf(),
        )
        .unwrap_or_else(|err| panic!("create target context: {}", err.message));
        target
            .spaces
            .create_space(&crate::models::Space {
                id: "target-space".to_string(),
                name: "Untouched target space".to_string(),
                item_order: 10,
                created_at: crate::services::db::utc_now(),
            })
            .expect("seed target database");
        drop(target);
        let target_before =
            std::fs::read(&target_db_path).expect("read target database before verify");

        std::env::set_var("FINI_DB_PATH", &target_db_path);
        let verification = receive_import(&BackupInspectArgs {
            path: backup_path.to_string_lossy().into_owned(),
            inspect: false,
            verify: true,
            dry_run: false,
            map_space: vec![],
        })
        .unwrap_or_else(|err| panic!("verify backup: {}", err.message));
        std::env::remove_var("FINI_DB_PATH");

        assert_eq!(
            verification["manifest"]["spaces"][0]["id"],
            "custom-verify-space"
        );
        assert_eq!(
            verification["required_space_mappings"][0]["backup_space_id"],
            "custom-verify-space"
        );
        assert_eq!(verification["conflicts"], json!([]));
        let target_after =
            std::fs::read(&target_db_path).expect("read target database after verify");
        assert_eq!(
            target_after, target_before,
            "verification must not mutate the target database"
        );

        let _ = std::fs::remove_file(backup_path);
        let _ = std::fs::remove_file(source_db_path);
        let _ = std::fs::remove_file(target_db_path);
    });
}

#[test]
fn top_level_import_dry_run_emits_a_non_mutating_ready_plan() {
    with_cli_env(|| {
        let source_dir = tempfile::tempdir().expect("create source data folder");
        let target_dir = tempfile::tempdir().expect("create target data folder");
        let source_db_path = source_dir.path().join("fini.db");
        let target_db_path = target_dir.path().join("fini.db");
        let backup_path = source_db_path.with_extension("zip");
        let source = CliContext::from_pool(
            DbPool::open(&source_db_path).expect("open source database"),
            source_dir.path().to_path_buf(),
        )
        .unwrap_or_else(|err| panic!("create source context: {}", err.message));
        source
            .spaces
            .create_space(&crate::models::Space {
                id: "dry-run-space".to_string(),
                name: "Dry run space".to_string(),
                item_order: 10,
                created_at: crate::services::db::utc_now(),
            })
            .expect("seed source database");
        backup::export_backup(&source.spaces, &backup_path, &["dry-run-space".to_string()])
            .expect("create backup archive");
        drop(source);

        let target = crate::services::db::open_db_at_path(&target_db_path);
        drop(target);
        let target_before =
            std::fs::read(&target_db_path).expect("read target database before dry run");

        std::env::set_var("FINI_DB_PATH", &target_db_path);
        let plan = receive_import(&BackupInspectArgs {
            path: backup_path.to_string_lossy().into_owned(),
            inspect: false,
            verify: false,
            dry_run: true,
            map_space: vec!["dry-run-space=create_new".to_string()],
        })
        .unwrap_or_else(|err| panic!("dry run backup: {}", err.message));
        std::env::remove_var("FINI_DB_PATH");

        assert_eq!(plan["dry_run"], true);
        assert_eq!(plan["ready_to_apply"], true);
        assert_eq!(plan["no_apply_or_recovery_action_occurred"], true);
        assert_eq!(plan["manifest"]["spaces"][0]["id"], "dry-run-space");
        assert_eq!(plan["required_space_mappings"], json!([]));
        assert_eq!(plan["conflicts"], json!([]));

        std::env::set_var("FINI_DB_PATH", &target_db_path);
        let exit_code = execute(Cli {
            json: true,
            command: Some(Command::Import(BackupInspectArgs {
                path: backup_path.to_string_lossy().into_owned(),
                inspect: false,
                verify: false,
                dry_run: true,
                map_space: vec!["dry-run-space=create_new".to_string()],
            })),
        })
        .unwrap_or_else(|err| panic!("execute dry run: {}", err.message));
        std::env::remove_var("FINI_DB_PATH");
        assert_eq!(exit_code, EXIT_SUCCESS);
        assert_eq!(
            std::fs::read(&target_db_path).expect("read target database after dry run"),
            target_before,
            "dry run must not mutate the target database"
        );

        let _ = std::fs::remove_file(backup_path);
        let _ = std::fs::remove_file(source_db_path);
        let _ = std::fs::remove_file(target_db_path);
    });
}

#[test]
fn top_level_import_dry_run_reports_unresolved_mapping_as_not_ready() {
    with_cli_env(|| {
        let source_dir = tempfile::tempdir().expect("create source data folder");
        let target_dir = tempfile::tempdir().expect("create target data folder");
        let source_db_path = source_dir.path().join("fini.db");
        let target_db_path = target_dir.path().join("fini.db");
        let backup_path = source_db_path.with_extension("zip");
        let source = CliContext::from_pool(
            DbPool::open(&source_db_path).expect("open source database"),
            source_dir.path().to_path_buf(),
        )
        .unwrap_or_else(|err| panic!("create source context: {}", err.message));
        source
            .spaces
            .create_space(&crate::models::Space {
                id: "unmapped-dry-run-space".to_string(),
                name: "Unmapped dry run space".to_string(),
                item_order: 10,
                created_at: crate::services::db::utc_now(),
            })
            .expect("seed source database");
        backup::export_backup(
            &source.spaces,
            &backup_path,
            &["unmapped-dry-run-space".to_string()],
        )
        .expect("create backup archive");
        drop(source);
        let target = crate::services::db::open_db_at_path(&target_db_path);
        drop(target);

        std::env::set_var("FINI_DB_PATH", &target_db_path);
        let plan = receive_import(&BackupInspectArgs {
            path: backup_path.to_string_lossy().into_owned(),
            inspect: false,
            verify: false,
            dry_run: true,
            map_space: vec![],
        })
        .unwrap_or_else(|err| panic!("dry run backup: {}", err.message));
        std::env::remove_var("FINI_DB_PATH");

        assert_eq!(plan["dry_run"], true);
        assert_eq!(plan["ready_to_apply"], false);
        assert_eq!(plan["no_apply_or_recovery_action_occurred"], true);
        assert_eq!(
            plan["required_space_mappings"][0]["backup_space_id"],
            "unmapped-dry-run-space"
        );
        assert_eq!(plan["conflicts"], json!([]));

        let _ = std::fs::remove_file(backup_path);
        let _ = std::fs::remove_file(source_db_path);
        let _ = std::fs::remove_file(target_db_path);
    });
}

#[test]
fn top_level_import_requires_read_only_mode_and_rejects_incompatible_or_unsupported_flags() {
    let path_only = Cli::try_parse_from(["fini", "import", "--path", "backup.zip"])
        .expect("path-only import parses so execution can explain the unavailable mutation mode");
    let err = execute(path_only).expect_err("path-only import must be rejected");
    assert_eq!(
        err.message,
        "import requires --inspect, --verify, or --dry-run; use backup import to write data"
    );

    let incompatible = Cli::try_parse_from([
        "fini",
        "import",
        "--path",
        "backup.zip",
        "--inspect",
        "--verify",
    ]);
    assert!(
        incompatible.is_err(),
        "import must reject combining inspect with verify"
    );

    let dry_run_with_mappings = Cli::try_parse_from([
        "fini",
        "import",
        "--path",
        "backup.zip",
        "--dry-run",
        "--map-space",
        "backup-one=create_new",
        "--map-space",
        "backup-two=use_existing:local-space",
    ]);
    assert!(
        dry_run_with_mappings.is_ok(),
        "dry run must allow repeated space mappings"
    );

    let inspect_with_mappings = Cli::try_parse_from([
        "fini",
        "import",
        "--path",
        "backup.zip",
        "--inspect",
        "--map-space",
        "backup-one=create_new",
    ]);
    assert!(
        inspect_with_mappings.is_err(),
        "space mappings must only be accepted for verify or dry run"
    );

    let unsupported = Cli::try_parse_from([
        "fini",
        "import",
        "--path",
        "backup.zip",
        "--verify",
        "--force",
    ]);
    assert!(
        unsupported.is_err(),
        "import must reject unsupported mutation flags"
    );
}

#[test]
fn top_level_export_rejects_missing_scope() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        std::env::set_var("FINI_DB_PATH", &db_path);

        let result = execute(Cli {
            json: true,
            command: Some(Command::Export(BackupExportArgs {
                path: db_path.with_extension("zip").to_string_lossy().into_owned(),
                space_id: vec![],
                all_spaces: false,
            })),
        });

        std::env::remove_var("FINI_DB_PATH");
        let _ = std::fs::remove_file(&db_path);

        let err = result.expect_err("export without a scope must fail");
        assert_eq!(err.code, EXIT_RUNTIME);
        assert_eq!(err.message, "export requires --space-id or --all-spaces");
    });
}

#[test]
fn top_level_export_accepts_all_spaces_and_writes_json_result() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        let export_path = db_path.with_extension("zip");
        std::env::set_var("FINI_DB_PATH", &db_path);

        let ctx = match CliContext::new() {
            Ok(ctx) => ctx,
            Err(err) => panic!("initialize isolated CLI database: {}", err.message),
        };
        receive_space(
            &ctx,
            SpaceCommand::Create(SpaceCreateArgs {
                name: "Exported space".to_string(),
            }),
        )
        .unwrap_or_else(|err| panic!("seed isolated database with a space: {}", err.message));
        drop(ctx);

        let result = execute(Cli {
            json: true,
            command: Some(Command::Export(BackupExportArgs {
                path: export_path.to_string_lossy().into_owned(),
                space_id: vec![],
                all_spaces: true,
            })),
        });

        std::env::remove_var("FINI_DB_PATH");
        let _ = std::fs::remove_file(&db_path);

        assert_eq!(
            result.unwrap_or_else(|err| panic!("export all spaces: {}", err.message)),
            EXIT_SUCCESS
        );
        assert!(export_path.exists(), "export should write a backup archive");
        let _ = std::fs::remove_file(export_path);
    });
}

#[test]
fn cli_help_describes_json_as_structured_opt_in() {
    let help = Cli::command().render_help().to_string();

    assert!(help.contains("--json"));
    assert!(help.contains("Use structured JSON output"));
}

#[test]
fn default_focus_output_is_human_readable_when_no_quest_is_active() {
    let output = format_human_output(&Value::Null);

    assert_eq!(output, "No active Focus quest.");
    assert_not_raw_json(&output);
}

#[test]
fn representative_default_outputs_are_human_readable() {
    let quest_list = format_human_output(&json!({
        "quests": [{
            "id": "quest-1",
            "title": "Write issue regression",
            "status": "active"
        }]
    }));
    let space_list = format_human_output(&json!({
        "spaces": [{
            "id": "1",
            "name": "Personal",
            "item_order": 0
        }]
    }));
    let generic_object_fallback = format_human_output(&json!({
        "sent_events": 1,
        "applied_events": 0,
        "received_acks": 2,
        "peers": [{ "peer_device_id": "peer-1" }],
        "nested": { "ok": true }
    }));
    let generic_array_fallback = format_human_output(&json!([{
        "request_id": "request-1",
        "from_device_id": "device-1",
        "payload": { "code": "123456" }
    }]));

    assert_eq!(quest_list, "- [active] Write issue regression (quest-1)");
    assert_eq!(space_list, "- Personal (1)");
    assert!(generic_object_fallback.contains("Result:"));
    assert!(generic_array_fallback.contains("Result:"));
    for output in [
        quest_list,
        space_list,
        generic_object_fallback,
        generic_array_fallback,
    ] {
        assert_not_raw_json(&output);
        assert!(
            !output.contains("\n{"),
            "must not print pretty JSON: {output}"
        );
    }
}

#[test]
fn json_output_path_still_serializes_structured_json() {
    let value = json!({
        "quests": [{
            "id": "quest-1",
            "title": "Keep automation structured",
            "status": "active"
        }]
    });
    let text = serde_json::to_string_pretty(&value).expect("serialize JSON output");

    assert!(serde_json::from_str::<Value>(&text).is_ok());
    assert!(text.trim_start().starts_with('{'));
}

#[test]
fn cli_auto_update_is_disabled_for_debug_test_builds() {
    with_cli_env(|| {
        std::env::remove_var("FINI_DISABLE_AUTO_UPDATE");

        assert!(!should_run_auto_update());
    });
}

#[test]
fn cli_auto_update_respects_disable_env() {
    with_cli_env(|| {
        std::env::set_var("FINI_DISABLE_AUTO_UPDATE", "1");

        assert!(!should_run_auto_update());

        std::env::remove_var("FINI_DISABLE_AUTO_UPDATE");
    });
}

#[test]
fn cli_execute_rejects_unknown_schema_migration_before_device_state_creation() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        seed_unknown_schema_migration_db(&db_path);
        std::env::set_var("FINI_DB_PATH", &db_path);
        std::env::set_var("FINI_INSTALL_CHANNEL", "appimage");

        let result = execute(Cli {
            json: true,
            command: Some(Command::Space {
                command: SpaceCommand::List,
            }),
        });
        std::env::remove_var("FINI_DB_PATH");
        std::env::remove_var("FINI_INSTALL_CHANNEL");

        let err = match result {
            Ok(_) => panic!("CLI execute must reject database with unknown migration"),
            Err(err) => err,
        };

        assert_eq!(err.code, EXIT_RUNTIME);
        assert!(
            err.message
                .contains("database schema is not supported by this Fini binary"),
            "error should explain unsupported schema, got: {}",
            err.message
        );
        assert!(
            err.message.contains("Update required (AppImage)"),
            "error should include next step, got: {}",
            err.message
        );
        assert!(
            err.message.contains("latest Fini AppImage"),
            "error should include AppImage guidance, got: {}",
            err.message
        );

        let _ = std::fs::remove_file(db_path);
    });
}

/// One `fini quest ...` command, from its arguments after `fini quest`.
fn run_quest_command(ctx: &CliContext, args: &[&str]) -> CliResult<Value> {
    let cli = Cli::try_parse_from(["fini", "quest"].iter().chain(args))
        .unwrap_or_else(|error| panic!("parse quest command {args:?}: {error}"));
    match cli.command {
        Some(Command::Quest { command }) => receive_quest(ctx, *command),
        _ => panic!("expected a quest command"),
    }
}

/// `fini quest update` checks the move before it writes fields.
/// An invalid move leaves the title and the repeating day unchanged.
#[test]
fn a_failed_move_leaves_no_field_change() {
    with_cli_env(|| {
        let data_dir = tempfile::tempdir().expect("create test data folder");
        let db_path = data_dir.path().join("fini.db");
        std::env::set_var("FINI_DB_PATH", &db_path);
        let ctx = CliContext::new()
            .unwrap_or_else(|error| panic!("initialize isolated CLI database: {}", error.message));
        let today = chrono::Local::now()
            .date_naive()
            .format("%Y-%m-%d")
            .to_string();

        let one_time = run_quest_command(&ctx, &["create", "--title", "one time"])
            .unwrap_or_else(|error| panic!("create a quest: {}", error.message));
        let one_time_id = one_time["id"].as_str().expect("an id").to_string();
        let daily = run_quest_command(
            &ctx,
            &[
                "create", "--title", "daily", "--repeat", "daily", "--due", &today,
            ],
        )
        .unwrap_or_else(|error| panic!("create a repeating quest: {}", error.message));
        let daily_id = daily["id"].as_str().expect("an id").to_string();

        let missing = run_quest_command(
            &ctx,
            &[
                "update",
                "--id",
                &one_time_id,
                "--title",
                "changed",
                "--before",
                "missing",
            ],
        );
        assert!(missing.is_err(), "a move before a missing quest fails");
        let itself = run_quest_command(
            &ctx,
            &[
                "update",
                "--id",
                &daily_id,
                "--status",
                "completed",
                "--after",
                &daily_id,
            ],
        );
        assert!(itself.is_err(), "a move next to the quest itself fails");

        let one_time = run_quest_command(&ctx, &["get", "--id", &one_time_id])
            .unwrap_or_else(|error| panic!("get the quest: {}", error.message));
        assert_eq!(one_time["title"], "one time", "the title did not change");
        let daily = run_quest_command(&ctx, &["get", "--id", &daily_id])
            .unwrap_or_else(|error| panic!("get the repeating quest: {}", error.message));
        assert_eq!(daily["status"], "active", "the day was not completed");
        assert_eq!(
            daily["due"],
            today.as_str(),
            "the oldest open day is still today"
        );

        let moved = run_quest_command(
            &ctx,
            &[
                "update",
                "--id",
                &daily_id,
                "--title",
                "daily moved",
                "--top",
            ],
        )
        .unwrap_or_else(|error| panic!("change and move the quest: {}", error.message));
        assert_eq!(moved["title"], "daily moved");
        let listed = run_quest_command(&ctx, &["list"])
            .unwrap_or_else(|error| panic!("list the quests: {}", error.message));
        assert_eq!(
            listed["quests"][0]["id"],
            daily_id.as_str(),
            "the moved quest is first"
        );

        drop(ctx);
        std::env::remove_var("FINI_DB_PATH");
        let _ = std::fs::remove_file(db_path);
    });
}
