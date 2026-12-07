use std::sync::Arc;

use clap::{ArgAction, ArgGroup, Args, Parser, Subcommand};
use serde_json::{json, Value};

use crate::models::{
    CreateQuestInput, CreateReminderInput, CreateSpaceInput, Deleted, EditScope, ListQuestsInput,
    QuestPlacement, QuestUpdatePatch, UpdateQuestInput, UpdateSpaceInput,
};
use crate::repositories::quest_repository::QuestChange;
use crate::repositories::{
    ChannelRepository, DbDataSource, DeviceRepository, DieselDbDataSource, LoroSpaceDocDataSource,
    QuestRepository, ReminderRepository, SpaceDocDataSource, SpaceMappingRepository,
    SpaceRepository,
};
use crate::services::backup;
use crate::services::cli_update::{maybe_auto_update, run_update, UpdateOptions};
use crate::services::db::{db_default_path, DbPool};
use crate::services::reminder::ReminderService;
use crate::services::settings::{self, ThemeMode};

const EXIT_SUCCESS: i32 = 0;
const EXIT_NOT_FOUND: i32 = 3;
const EXIT_INVALID_STATE: i32 = 4;
const EXIT_RUNTIME: i32 = 5;

#[derive(Parser)]
#[command(name = "fini", version, about = "Fini CLI")]
pub struct Cli {
    #[arg(long, global = true, help = "Use structured JSON output")]
    json: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Download and install the latest standalone Fini CLI release")]
    Update(UpdateArgs),
    Focus {
        #[command(subcommand)]
        command: FocusCommand,
    },
    Quest {
        #[command(subcommand)]
        command: Box<QuestCommand>,
    },
    Space {
        #[command(subcommand)]
        command: SpaceCommand,
    },
    Backup {
        #[command(subcommand)]
        command: BackupCommand,
    },
    #[command(about = "Export selected spaces to a backup archive")]
    Export(BackupExportArgs),
    #[command(about = "Read a backup archive without changing local data")]
    Import(BackupInspectArgs),
    Reminder {
        #[command(subcommand)]
        command: ReminderCommand,
    },
    Device {
        #[command(subcommand)]
        command: DeviceCommand,
    },
    Sync {
        #[command(subcommand)]
        command: SyncCommand,
    },
    Settings {
        #[command(subcommand)]
        command: SettingsCommand,
    },
}

#[derive(Args)]
struct UpdateArgs {
    #[arg(
        long,
        help = "Print the release and install paths without changing files"
    )]
    dry_run: bool,
    #[arg(
        long,
        help = "Override FINI_UPDATE_ENDPOINT or the default CLI manifest"
    )]
    endpoint: Option<String>,
    #[arg(long, help = "Override FINI_UPDATE_PUBKEY or the build-time key")]
    pubkey: Option<String>,
    #[arg(long, help = "Override the cli-<platform>-<arch> updater target")]
    target: Option<String>,
    #[arg(long, hide = true)]
    executable_path: Option<std::path::PathBuf>,
}

#[derive(Subcommand)]
enum FocusCommand {
    Get,
    Set(FocusSetArgs),
}

#[derive(Args)]
struct FocusSetArgs {
    #[arg(long)]
    quest_id: String,
    #[arg(long)]
    trigger: Option<String>,
}

#[derive(Subcommand)]
enum QuestCommand {
    List(QuestListArgs),
    Get(IdArg),
    Create(QuestCreateArgs),
    Update(QuestUpdateArgs),
    Complete(IdArg),
    Abandon(IdArg),
    Delete(IdArg),
    Restore(IdArg),
    #[command(about = "Purge quest copies deleted more than 30 days ago")]
    Purge,
    #[command(about = "List closed quests, or earlier values of one quest field")]
    History(QuestHistoryArgs),
    #[command(
        name = "complete-through-today",
        alias = "complete-open-days",
        about = "Complete every open day dated today or before"
    )]
    CompleteOpenDays(IdArg),
}

#[derive(Args)]
struct QuestListArgs {
    #[arg(long)]
    status: Option<String>,
    #[arg(long)]
    space_id: Option<String>,
    #[arg(long, value_parser = ["exclude", "only", "include"], default_value = "exclude")]
    deleted: String,
    #[arg(long)]
    text: Option<String>,
}

#[derive(Args)]
struct QuestHistoryArgs {
    #[arg(long, requires = "field")]
    id: Option<String>,
    #[arg(long, requires = "id")]
    field: Option<String>,
}

#[derive(Args)]
struct QuestCreateArgs {
    #[arg(long)]
    title: String,
    #[arg(long)]
    space_id: Option<String>,
    #[arg(long)]
    description: Option<String>,
    #[arg(long)]
    due: Option<String>,
    #[arg(long)]
    due_time: Option<String>,
    #[arg(long, value_parser = ["small", "medium", "large"], default_value = "medium", help = "Quest effort estimate")]
    energy: String,
    #[arg(long, value_parser = ["low", "medium", "high"], default_value = "medium", help = "Quest urgency/importance")]
    priority: String,
    #[arg(long)]
    repeat_rule: Option<String>,
    #[arg(
        long,
        value_parser = ["daily", "weekdays", "weekly", "monthly", "yearly", "null"],
        conflicts_with = "repeat_rule"
    )]
    repeat: Option<String>,
    #[arg(
        long,
        conflicts_with = "description",
        help = "Task-list text for the description"
    )]
    checklist: Option<String>,
    #[arg(
        long = "item",
        action = ArgAction::Append,
        conflicts_with_all = ["checklist", "description"],
        help = "Add an unchecked task line; repeat for each item"
    )]
    items: Vec<String>,
}

#[derive(Args)]
struct QuestUpdateArgs {
    #[arg(long)]
    id: String,
    #[arg(long)]
    title: Option<String>,
    #[arg(long, help = "Text, or literal null to clear; omit to preserve")]
    description: Option<String>,
    #[arg(long)]
    status: Option<String>,
    #[arg(long)]
    space_id: Option<String>,
    #[arg(long, help = "Text, or literal null to clear; omit to preserve")]
    due: Option<String>,
    #[arg(long, help = "Text, or literal null to clear; omit to preserve")]
    due_time: Option<String>,
    #[arg(long, value_parser = ["small", "medium", "large"], help = "Quest effort estimate; omit to preserve")]
    energy: Option<String>,
    #[arg(long, value_parser = ["low", "medium", "high"], help = "Quest urgency/importance; omit to preserve")]
    priority: Option<String>,
    #[arg(long, help = "Text, or literal null to clear; omit to preserve")]
    repeat_rule: Option<String>,
    #[arg(
        long,
        value_parser = ["daily", "weekdays", "weekly", "monthly", "yearly", "null"],
        conflicts_with = "repeat_rule"
    )]
    repeat: Option<String>,
    #[arg(
        long,
        value_name = "ID",
        group = "placement",
        help = "Move directly before this quest in list order"
    )]
    before: Option<String>,
    #[arg(
        long,
        value_name = "ID",
        group = "placement",
        help = "Move directly after this quest in list order"
    )]
    after: Option<String>,
    #[arg(long, group = "placement", action = ArgAction::SetTrue, help = "Move the quest to the top of the list")]
    top: bool,
    #[arg(long, group = "placement", action = ArgAction::SetTrue, help = "Move the quest to the bottom of the list")]
    bottom: bool,
    #[arg(long, action = ArgAction::SetTrue)]
    set_focus: bool,
    #[arg(long, action = ArgAction::SetTrue)]
    trigger_reminder_focus: bool,
}

#[derive(Subcommand)]
enum SpaceCommand {
    List,
    Create(SpaceCreateArgs),
    Update(SpaceUpdateArgs),
    Delete(IdArg),
}

#[derive(Args)]
struct SpaceCreateArgs {
    #[arg(long)]
    name: String,
}

#[derive(Args)]
struct SpaceUpdateArgs {
    #[arg(long)]
    id: String,
    #[arg(long)]
    name: Option<String>,
}

#[derive(Subcommand)]
enum BackupCommand {
    Export(BackupExportArgs),
    Import(BackupImportArgs),
}

#[derive(Args)]
struct BackupExportArgs {
    #[arg(long, help = "Destination backup archive path")]
    path: String,
    #[arg(
        long = "space-id",
        help = "Space ID to export; repeat for multiple spaces"
    )]
    space_id: Vec<String>,
    #[arg(long, action = ArgAction::SetTrue, help = "Export every space")]
    all_spaces: bool,
}

#[derive(Args)]
struct BackupImportArgs {
    #[arg(long)]
    path: String,
    #[arg(long, action = ArgAction::SetTrue)]
    force: bool,
}

#[derive(Args)]
#[command(group(
    ArgGroup::new("preflight_mode")
        .args(["verify", "dry_run"])
        .multiple(false)
))]
struct BackupInspectArgs {
    #[arg(long, help = "Backup archive path")]
    path: String,
    #[arg(long, action = ArgAction::SetTrue, conflicts_with_all = ["verify", "dry_run"], help = "Validate the archive and list its contents")]
    inspect: bool,
    #[arg(long, action = ArgAction::SetTrue, conflicts_with_all = ["inspect", "dry_run"], help = "Compare the archive with local data without changing either")]
    verify: bool,
    #[arg(long, action = ArgAction::SetTrue, conflicts_with_all = ["inspect", "verify"], help = "Create a read-only archive import plan")]
    dry_run: bool,
    #[arg(
        long = "map-space",
        requires = "preflight_mode",
        help = "BACKUP_ID=create_new or BACKUP_ID=use_existing:LOCAL_ID; repeat for multiple spaces"
    )]
    map_space: Vec<String>,
}

#[derive(Subcommand)]
enum ReminderCommand {
    List(QuestIdArg),
    Create(ReminderCreateArgs),
    Delete(IdArg),
}

#[derive(Args)]
struct ReminderCreateArgs {
    #[arg(long)]
    quest_id: String,
    #[arg(long = "type")]
    kind: String,
    #[arg(long)]
    mm_offset: Option<i64>,
    #[arg(long)]
    due_at_utc: Option<String>,
}

#[derive(Subcommand)]
enum DeviceCommand {
    Identity,
    Paired {
        #[command(subcommand)]
        command: DevicePairedCommand,
    },
}

#[derive(Subcommand)]
enum DevicePairedCommand {
    List,
    Save(DevicePairedSaveArgs),
    UpdateLastSeen(DevicePairedLastSeenArgs),
    Unpair(PeerDeviceIdArg),
}

#[derive(Args)]
struct DevicePairedSaveArgs {
    #[arg(long)]
    peer_device_id: String,
    #[arg(long)]
    display_name: String,
    /// The peer's iroh key to pin for the pair.
    #[arg(long)]
    endpoint_id: Option<String>,
}

#[derive(Args)]
struct DevicePairedLastSeenArgs {
    #[arg(long)]
    peer_device_id: String,
    #[arg(long)]
    last_seen_at: String,
}

#[derive(Subcommand)]
enum SyncCommand {
    Mappings {
        #[command(subcommand)]
        command: SyncMappingsCommand,
    },
    Status {
        #[arg(long)]
        peer_device_id: Option<String>,
    },
}

#[derive(Subcommand)]
enum SyncMappingsCommand {
    List(PeerDeviceIdArg),
}

#[derive(Subcommand)]
#[allow(
    clippy::enum_variant_names,
    reason = "the variants are CLI command names"
)]
enum SettingsCommand {
    ThemeGet,
    ThemeSet(SettingsThemeSetArgs),
    ThemeHint,
}

#[derive(Args)]
struct SettingsThemeSetArgs {
    #[arg(long)]
    mode: String,
}

#[derive(Args)]
struct IdArg {
    #[arg(long)]
    id: String,
}

#[derive(Args)]
struct QuestIdArg {
    #[arg(long)]
    quest_id: String,
}

#[derive(Args)]
struct PeerDeviceIdArg {
    #[arg(long)]
    peer_device_id: String,
}

struct CliError {
    code: i32,
    message: String,
}

impl CliError {
    fn runtime(message: impl Into<String>) -> Self {
        Self {
            code: EXIT_RUNTIME,
            message: message.into(),
        }
    }

    fn from_string(message: String) -> Self {
        let lower = message.to_ascii_lowercase();
        let code = if lower.contains("not found") {
            EXIT_NOT_FOUND
        } else if lower.contains("invalid") || lower.contains("cannot") {
            EXIT_INVALID_STATE
        } else {
            EXIT_RUNTIME
        };
        Self { code, message }
    }
}

type CliResult<T> = Result<T, CliError>;

struct CliContext {
    pool: DbPool,
    docs: Arc<dyn SpaceDocDataSource>,
    quests: Arc<QuestRepository>,
    spaces: Arc<SpaceRepository>,
    reminders: Arc<ReminderRepository>,
    devices: Arc<DeviceRepository>,
    channels: Arc<ChannelRepository>,
    mappings: Arc<SpaceMappingRepository>,
    app_data_dir: std::path::PathBuf,
}

impl CliContext {
    /// Make the data sources and repositories after startup migrations.
    fn new() -> CliResult<Self> {
        let db_path = db_default_path();
        let app_data_dir = db_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."))
            .to_path_buf();
        std::fs::create_dir_all(&app_data_dir)
            .map_err(|err| CliError::runtime(format!("cannot create data folder: {err}")))?;
        let pool = DbPool::open(&db_path).map_err(CliError::runtime)?;
        Self::from_pool(pool, app_data_dir)
    }

    fn read_only() -> CliResult<Self> {
        let path = db_default_path();
        if !path.is_file() {
            return Err(CliError::runtime(format!(
                "local database does not exist: {}",
                path.display()
            )));
        }
        let data_dir = path
            .parent()
            .ok_or_else(|| CliError::runtime("database has no parent folder"))?
            .to_path_buf();
        let pool = DbPool::open_read_only(&path).map_err(CliError::runtime)?;
        Self::from_pool(pool, data_dir)
    }

    fn from_pool(pool: DbPool, app_data_dir: std::path::PathBuf) -> CliResult<Self> {
        let docs: Arc<dyn SpaceDocDataSource> =
            Arc::new(LoroSpaceDocDataSource::new(&app_data_dir).map_err(CliError::runtime)?);
        let db: Arc<dyn DbDataSource> = Arc::new(DieselDbDataSource::new(pool.clone()));
        Ok(Self {
            quests: Arc::new(QuestRepository::new(docs.clone(), db.clone())),
            spaces: Arc::new(SpaceRepository::new(docs.clone(), db.clone())),
            reminders: Arc::new(ReminderRepository::new(db.clone(), docs.clone())),
            devices: Arc::new(DeviceRepository::new(db.clone())),
            channels: Arc::new(ChannelRepository::new(db.clone())),
            mappings: Arc::new(SpaceMappingRepository::new(db)),
            pool,
            docs,
            app_data_dir,
        })
    }

    fn reminder_service(&self) -> ReminderService {
        ReminderService::new(
            self.reminders.clone(),
            self.quests.clone(),
            self.docs.clone(),
            self.pool.clone(),
        )
    }
}

pub fn start(args: Vec<String>) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(err) => {
            let code = err.exit_code();
            let _ = err.print();
            return code;
        }
    };
    match execute(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("{}", err.message);
            err.code
        }
    }
}

fn execute(cli: Cli) -> CliResult<i32> {
    if let Some(Command::Update(args)) = cli.command {
        let value = run_update(UpdateOptions {
            dry_run: args.dry_run,
            endpoint: args.endpoint,
            pubkey: args.pubkey,
            target: args.target,
            executable_path: args.executable_path,
        })
        .map_err(CliError::runtime)?;
        print_output(&value, cli.json).map_err(CliError::runtime)?;
        return Ok(EXIT_SUCCESS);
    }
    if let Some(Command::Import(args)) = &cli.command {
        let value = receive_import(args)?;
        print_output(&value, cli.json).map_err(CliError::runtime)?;
        return Ok(EXIT_SUCCESS);
    }
    if should_run_auto_update() {
        maybe_auto_update();
    }
    let ctx = CliContext::new()?;
    let value = match cli.command {
        None => receive_focus(&ctx, FocusCommand::Get)?,
        Some(Command::Update(_)) => unreachable!("update runs before database startup"),
        Some(Command::Focus { command }) => receive_focus(&ctx, command)?,
        Some(Command::Quest { command }) => receive_quest(&ctx, *command)?,
        Some(Command::Space { command }) => receive_space(&ctx, command)?,
        Some(Command::Backup { command }) => receive_backup(&ctx, command)?,
        Some(Command::Export(args)) => receive_export(&ctx, args, "export")?,
        Some(Command::Import(_)) => unreachable!("archive reads run before database startup"),
        Some(Command::Reminder { command }) => receive_reminder(&ctx, command)?,
        Some(Command::Device { command }) => receive_device(&ctx, command)?,
        Some(Command::Sync { command }) => receive_sync(&ctx, command)?,
        Some(Command::Settings { command }) => receive_settings(&ctx, command)?,
    };
    print_output(&value, cli.json).map_err(CliError::runtime)?;
    Ok(EXIT_SUCCESS)
}

fn should_run_auto_update() -> bool {
    !cfg!(debug_assertions) && std::env::var_os("FINI_DISABLE_AUTO_UPDATE").is_none()
}

/// The repository persists Loro first, then device rows. The CLI starts no notifications.
fn update_quest_change(
    ctx: &CliContext,
    change: impl FnOnce(&QuestRepository) -> Result<QuestChange, String>,
) -> CliResult<Value> {
    let quest = change(&ctx.quests).map_err(CliError::from_string)?.quest;
    update_reminders(ctx, &quest.id)?;
    to_json(quest)
}

fn update_reminders(ctx: &CliContext, quest_id: &str) -> CliResult<()> {
    ctx.reminder_service()
        .update_reminders(quest_id)
        .map_err(|err| {
            CliError::runtime(format!(
                "quest {quest_id} changed, but its reminder update failed: {err}"
            ))
        })
}

fn receive_focus(ctx: &CliContext, command: FocusCommand) -> CliResult<Value> {
    match command {
        FocusCommand::Get => to_json(
            ctx.quests
                .focus(chrono::Utc::now())
                .map_err(CliError::runtime)?,
        ),
        FocusCommand::Set(args) => {
            let trigger = if args.trigger.as_deref() == Some("reminder") {
                "reminder"
            } else {
                "manual"
            };
            to_json(
                ctx.quests
                    .set_focus(&args.quest_id, trigger)
                    .map_err(CliError::from_string)?,
            )
        }
    }
}

fn receive_quest(ctx: &CliContext, command: QuestCommand) -> CliResult<Value> {
    match command {
        QuestCommand::List(args) => {
            let mut input = ListQuestsInput::default();
            input.filter.status = args
                .status
                .or_else(|| (args.deleted == "exclude").then(|| "active".to_string()));
            input.filter.space_ids = args.space_id.into_iter().collect();
            input.filter.text = args.text;
            input.filter.deleted = match args.deleted.as_str() {
                "only" => Deleted::Only,
                "include" => Deleted::Include,
                _ => Deleted::Exclude,
            };
            let quests = ctx.quests.list(input).map_err(CliError::from_string)?;
            Ok(json!({ "quests": quests }))
        }
        QuestCommand::Get(args) => to_json(
            ctx.quests
                .resolved(&args.id)
                .map_err(CliError::from_string)?,
        ),
        QuestCommand::Create(args) => {
            let description = if !args.items.is_empty() {
                Some(
                    args.items
                        .iter()
                        .map(|item| format!("- [ ] {item}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            } else {
                args.checklist.or(args.description)
            };
            let is_checklist = description
                .as_deref()
                .is_some_and(|text| !crate::models::checklist::parse(text).is_empty());
            let quest = ctx
                .quests
                .create(CreateQuestInput {
                    space_id: args.space_id.unwrap_or_else(|| "1".to_string()),
                    title: args.title,
                    description,
                    energy: crate::models::parse_energy_name(&args.energy)
                        .expect("clap restricts energy"),
                    priority: crate::models::parse_priority_name(&args.priority)
                        .expect("clap restricts priority"),
                    due: args.due,
                    due_time: args.due_time,
                    repeat_rule: args
                        .repeat
                        .as_deref()
                        .filter(|repeat| *repeat != "null")
                        .map(normalize_repeat_alias)
                        .or(args.repeat_rule),
                    order_rank: None,
                    is_checklist,
                })
                .map_err(CliError::from_string)?;
            update_reminders(ctx, &quest.id)?;
            to_json(quest)
        }
        QuestCommand::Update(args) => update_quest(ctx, args),
        QuestCommand::Complete(args) => update_quest_status(ctx, args.id, "completed"),
        QuestCommand::Abandon(args) => update_quest_status(ctx, args.id, "abandoned"),
        QuestCommand::Delete(args) => {
            ctx.quests.delete(&args.id).map_err(CliError::from_string)?;
            // The service reads the stored key and keeps a soft-deleted quest's reminder rows.
            update_reminders(ctx, &args.id)?;
            Ok(json!({ "deleted": true, "id": args.id }))
        }
        QuestCommand::Restore(args) => {
            ctx.quests
                .restore(&args.id)
                .map_err(CliError::from_string)?;
            update_reminders(ctx, &args.id)?;
            to_json(
                ctx.quests
                    .resolved(&args.id)
                    .map_err(CliError::from_string)?,
            )
        }
        QuestCommand::Purge => {
            let purged = ctx.quests.purge().map_err(CliError::from_string)?;
            for id in &purged {
                update_reminders(ctx, id)?;
            }
            Ok(json!({ "purged": purged }))
        }
        QuestCommand::History(args) => {
            if let (Some(id), Some(field)) = (args.id, args.field) {
                let history = ctx
                    .quests
                    .list_history(&id, &field)
                    .map_err(CliError::from_string)?;
                return Ok(json!({ "quest_id": id, "field": field, "history": history }));
            }
            let mut quests: Vec<_> = ctx
                .quests
                .list(ListQuestsInput::default())
                .map_err(CliError::from_string)?
                .into_iter()
                .filter(|quest| quest.status != "active")
                .collect();
            quests.sort_by(|a, b| {
                b.updated_at
                    .cmp(&a.updated_at)
                    .then_with(|| a.id.cmp(&b.id))
            });
            Ok(json!({ "quests": quests }))
        }
        QuestCommand::CompleteOpenDays(args) => {
            update_quest_change(ctx, |quests| quests.complete_open_days(&args.id, None))
        }
    }
}

fn parse_nullable_quest_patch(value: Option<String>) -> crate::models::QuestFieldPatch<String> {
    match value {
        None => crate::models::QuestFieldPatch::Unchanged,
        Some(value) if value == "null" => crate::models::QuestFieldPatch::Clear,
        Some(value) => crate::models::QuestFieldPatch::Set(value),
    }
}

fn normalize_repeat_alias(value: &str) -> String {
    match value {
        preset @ ("daily" | "weekdays" | "weekly" | "monthly" | "yearly") => {
            json!({ "preset": preset }).to_string()
        }
        "null" => "null".to_string(),
        _ => unreachable!("clap restricts repeat presets"),
    }
}

fn update_quest(ctx: &CliContext, args: QuestUpdateArgs) -> CliResult<Value> {
    let placement = args.placement();
    if let Some(placement) = &placement {
        ctx.quests
            .is_placement_valid(&args.id, placement)
            .map_err(CliError::from_string)?;
    }
    let patch = QuestUpdatePatch {
        input: UpdateQuestInput {
            space_id: args.space_id,
            title: args.title,
            description: None,
            status: args.status.clone(),
            energy: args.energy.as_deref().map(|value| {
                crate::models::parse_energy_name(value).expect("clap restricts energy")
            }),
            priority: args.priority.as_deref().map(|value| {
                crate::models::parse_priority_name(value).expect("clap restricts priority")
            }),
            due: None,
            due_time: None,
            repeat_rule: None,
            is_checklist: None,
        },
        description: parse_nullable_quest_patch(args.description),
        due: parse_nullable_quest_patch(args.due),
        due_time: parse_nullable_quest_patch(args.due_time),
        repeat_rule: parse_nullable_quest_patch(
            args.repeat
                .as_deref()
                .map(normalize_repeat_alias)
                .or(args.repeat_rule),
        ),
    };
    let change = ctx
        .quests
        .update(&args.id, patch, EditScope::All, None, None)
        .map_err(CliError::from_string)?;
    // These are separate durable edits, not one SQLite transaction over a space doc.
    // Update reminders before any later operation that can fail.
    update_reminders(ctx, &change.quest.id)?;
    if args.trigger_reminder_focus {
        ctx.quests
            .record_focus_history(&change.quest.id, &change.quest.space_id, "reminder", None)
            .map_err(CliError::from_string)?;
    } else if args.set_focus
        || args.status.as_deref() == Some("active")
        || change.restore_should_focus
    {
        ctx.quests
            .record_focus_history(&change.quest.id, &change.quest.space_id, "manual", None)
            .map_err(CliError::from_string)?;
    }
    let mut quest = change.quest;
    if let Some(placement) = &placement {
        ctx.quests
            .move_quest(&quest.id, placement)
            .map_err(CliError::from_string)?;
        quest.order_rank = ctx
            .quests
            .get(&quest.id)
            .map_err(CliError::from_string)?
            .order_rank;
    }
    to_json(quest)
}

impl QuestUpdateArgs {
    fn placement(&self) -> Option<QuestPlacement> {
        if let Some(id) = &self.before {
            return Some(QuestPlacement::Before(id.clone()));
        }
        if let Some(id) = &self.after {
            return Some(QuestPlacement::After(id.clone()));
        }
        if self.top {
            return Some(QuestPlacement::Top);
        }
        self.bottom.then_some(QuestPlacement::Bottom)
    }
}

fn update_quest_status(ctx: &CliContext, id: String, status: &str) -> CliResult<Value> {
    update_quest(
        ctx,
        QuestUpdateArgs {
            id,
            title: None,
            description: None,
            status: Some(status.to_string()),
            space_id: None,
            due: None,
            due_time: None,
            energy: None,
            priority: None,
            repeat_rule: None,
            repeat: None,
            before: None,
            after: None,
            top: false,
            bottom: false,
            set_focus: false,
            trigger_reminder_focus: false,
        },
    )
}

fn receive_space(ctx: &CliContext, command: SpaceCommand) -> CliResult<Value> {
    match command {
        SpaceCommand::List => {
            Ok(json!({ "spaces": ctx.spaces.list().map_err(CliError::from_string)? }))
        }
        SpaceCommand::Create(args) => {
            let item_order = ctx.spaces.list().map_err(CliError::from_string)?.len() as i64;
            to_json(
                ctx.spaces
                    .create(CreateSpaceInput {
                        name: args.name,
                        item_order,
                    })
                    .map_err(CliError::from_string)?,
            )
        }
        SpaceCommand::Update(args) => to_json(
            ctx.spaces
                .update(
                    &args.id,
                    UpdateSpaceInput {
                        name: args.name,
                        item_order: None,
                    },
                )
                .map_err(CliError::from_string)?,
        ),
        SpaceCommand::Delete(args) => {
            let quest_ids: std::collections::BTreeSet<_> = ctx
                .docs
                .list_quests(&args.id)
                .map_err(CliError::from_string)?
                .into_iter()
                .map(|quest| quest.id)
                .collect();
            ctx.spaces.delete(&args.id).map_err(CliError::from_string)?;
            for id in quest_ids {
                update_reminders(ctx, &id)?;
            }
            Ok(json!({ "deleted": true, "id": args.id }))
        }
    }
}

fn receive_backup(ctx: &CliContext, command: BackupCommand) -> CliResult<Value> {
    match command {
        BackupCommand::Export(args) => receive_export(ctx, args, "backup export"),
        BackupCommand::Import(args) => to_json(
            backup::import_cli(
                &ctx.spaces,
                &ctx.quests,
                std::path::Path::new(&args.path),
                args.force,
            )
            .map_err(CliError::from_string)?,
        ),
    }
}

fn receive_export(
    ctx: &CliContext,
    args: BackupExportArgs,
    command_name: &str,
) -> CliResult<Value> {
    if args.all_spaces && !args.space_id.is_empty() {
        return Err(CliError::from_string(
            "cannot combine --all-spaces with --space-id".to_string(),
        ));
    }
    let space_ids = if args.all_spaces {
        ctx.spaces
            .list()
            .map_err(CliError::from_string)?
            .into_iter()
            .map(|space| space.id)
            .collect()
    } else if args.space_id.is_empty() {
        return Err(CliError::from_string(format!(
            "{command_name} requires --space-id or --all-spaces"
        )));
    } else {
        args.space_id
    };
    to_json(
        backup::export_backup(&ctx.spaces, std::path::Path::new(&args.path), &space_ids)
            .map_err(CliError::from_string)?,
    )
}

fn receive_import(args: &BackupInspectArgs) -> CliResult<Value> {
    if !args.map_space.is_empty() && !args.verify && !args.dry_run {
        return Err(CliError::from_string(
            "--map-space requires --verify or --dry-run".to_string(),
        ));
    }
    if args.inspect {
        return to_json(
            backup::open_backup(std::path::Path::new(&args.path)).map_err(CliError::from_string)?,
        );
    }
    if args.verify || args.dry_run {
        let ctx = CliContext::read_only()?;
        let mappings = parse_backup_space_mappings(&args.map_space)?;
        let preflight = backup::compare_import(
            &ctx.spaces,
            &ctx.quests,
            std::path::Path::new(&args.path),
            &mappings,
        )
        .map_err(CliError::from_string)?;
        return if args.dry_run {
            to_json(backup::BackupImportDryRunPlan::from_preflight(preflight))
        } else {
            to_json(preflight)
        };
    }
    Err(CliError::from_string(
        "import requires --inspect, --verify, or --dry-run; use backup import to write data"
            .to_string(),
    ))
}

fn parse_backup_space_mappings(
    values: &[String],
) -> CliResult<Vec<backup::BackupSpaceMappingInput>> {
    let mut backup_space_ids = std::collections::HashSet::new();
    let mut mappings = Vec::with_capacity(values.len());
    for value in values {
        let (backup_space_id, mapping) = value.split_once('=').ok_or_else(|| {
            CliError::from_string(
                "--map-space must be BACKUP_ID=create_new or BACKUP_ID=use_existing:LOCAL_ID"
                    .to_string(),
            )
        })?;
        if backup_space_id.is_empty() {
            return Err(CliError::from_string(
                "--map-space backup space ID must not be empty".to_string(),
            ));
        }
        if !backup_space_ids.insert(backup_space_id) {
            return Err(CliError::from_string(format!(
                "--map-space backup space ID is duplicated: {backup_space_id}"
            )));
        }
        if mapping == "create_new" {
            mappings.push(backup::BackupSpaceMappingInput {
                backup_space_id: backup_space_id.to_string(),
                mode: mapping.to_string(),
                local_space_id: None,
            });
            continue;
        }
        let local_space_id = mapping.strip_prefix("use_existing:").ok_or_else(|| {
            CliError::from_string(
                "--map-space must be BACKUP_ID=create_new or BACKUP_ID=use_existing:LOCAL_ID"
                    .to_string(),
            )
        })?;
        if local_space_id.is_empty() {
            return Err(CliError::from_string(
                "--map-space local space ID must not be empty".to_string(),
            ));
        }
        mappings.push(backup::BackupSpaceMappingInput {
            backup_space_id: backup_space_id.to_string(),
            mode: "use_existing".to_string(),
            local_space_id: Some(local_space_id.to_string()),
        });
    }
    Ok(mappings)
}

fn receive_reminder(ctx: &CliContext, command: ReminderCommand) -> CliResult<Value> {
    let reminders = ctx.reminder_service();
    match command {
        ReminderCommand::List(args) => to_json(
            reminders
                .list(&args.quest_id)
                .map_err(CliError::from_string)?,
        ),
        ReminderCommand::Create(args) => to_json(
            reminders
                .create(CreateReminderInput {
                    quest_id: args.quest_id,
                    kind: args.kind,
                    mm_offset: args.mm_offset,
                    due_at_utc: args.due_at_utc,
                })
                .map_err(CliError::from_string)?,
        ),
        ReminderCommand::Delete(args) => {
            reminders.delete(&args.id).map_err(CliError::from_string)?;
            Ok(json!({ "deleted": true, "id": args.id }))
        }
    }
}

fn to_json<T: serde::Serialize>(value: T) -> CliResult<Value> {
    serde_json::to_value(value).map_err(|err| CliError::runtime(err.to_string()))
}

fn receive_device(ctx: &CliContext, command: DeviceCommand) -> CliResult<Value> {
    match command {
        DeviceCommand::Identity => to_json(
            ctx.devices
                .update_identity(&ctx.app_data_dir)
                .map_err(CliError::from_string)?,
        ),
        DeviceCommand::Paired { command } => match command {
            DevicePairedCommand::List => {
                to_json(ctx.devices.list().map_err(CliError::from_string)?)
            }
            DevicePairedCommand::Save(args) => {
                let device = ctx
                    .devices
                    .update(
                        &args.peer_device_id,
                        &args.display_name,
                        args.endpoint_id.as_deref(),
                    )
                    .map_err(CliError::from_string)?;
                ctx.channels
                    .update(
                        &args.peer_device_id,
                        crate::models::channel::ChannelKind::Network,
                        true,
                        None,
                    )
                    .map_err(CliError::from_string)?;
                if ctx
                    .channels
                    .find(
                        &args.peer_device_id,
                        crate::models::channel::ChannelKind::Bluetooth,
                    )
                    .is_none()
                {
                    ctx.channels
                        .update(
                            &args.peer_device_id,
                            crate::models::channel::ChannelKind::Bluetooth,
                            false,
                            None,
                        )
                        .map_err(CliError::from_string)?;
                }
                to_json(device)
            }
            DevicePairedCommand::UpdateLastSeen(args) => {
                ctx.devices
                    .set_last_seen(&args.peer_device_id, &args.last_seen_at)
                    .map_err(CliError::from_string)?;
                Ok(json!({ "ok": true }))
            }
            DevicePairedCommand::Unpair(args) => {
                ctx.devices
                    .delete(&args.peer_device_id)
                    .map_err(CliError::from_string)?;
                Ok(json!({ "ok": true }))
            }
        },
    }
}

/// Read local mapping state only. The CLI cannot report the app's live peer vectors.
fn receive_sync(ctx: &CliContext, command: SyncCommand) -> CliResult<Value> {
    match command {
        SyncCommand::Mappings {
            command: SyncMappingsCommand::List(args),
        } => to_json(
            ctx.mappings
                .active(&args.peer_device_id)
                .map_err(CliError::from_string)?,
        ),
        SyncCommand::Status { peer_device_id } => {
            let mut mapped_space_ids = Vec::new();
            let mut last_synced_at_by_space = std::collections::BTreeMap::new();
            let mut end_of_sync_at_by_space = std::collections::BTreeMap::new();
            if let Some(peer_id) = &peer_device_id {
                for (space_id, synced_at, ended_at, _enabled_at) in
                    ctx.mappings.rows(peer_id).map_err(CliError::from_string)?
                {
                    if ended_at.is_none() {
                        mapped_space_ids.push(space_id.clone());
                        last_synced_at_by_space.insert(space_id, synced_at);
                    } else {
                        end_of_sync_at_by_space.insert(space_id, ended_at);
                    }
                }
            }
            let last_synced_at = last_synced_at_by_space.values().flatten().max().cloned();
            Ok(json!({
                "peer_device_id": peer_device_id,
                "mapped_space_ids": mapped_space_ids,
                "last_synced_at": last_synced_at,
                "last_synced_at_by_space": last_synced_at_by_space,
                "end_of_sync_at_by_space": end_of_sync_at_by_space,
            }))
        }
    }
}

fn receive_settings(ctx: &CliContext, command: SettingsCommand) -> CliResult<Value> {
    let mut conn = ctx.pool.get().map_err(CliError::runtime)?;
    match command {
        SettingsCommand::ThemeGet => {
            let mode = settings::theme_mode(&mut conn).map_err(CliError::from_string)?;
            Ok(json!({ "mode": mode.as_str() }))
        }
        SettingsCommand::ThemeSet(args) => {
            let mode = ThemeMode::parse(&args.mode).ok_or_else(|| {
                CliError::from_string("mode must be system, light, or dark".to_string())
            })?;
            let mode = settings::set_theme_mode(&mut conn, mode).map_err(CliError::from_string)?;
            Ok(json!({ "mode": mode.as_str() }))
        }
        SettingsCommand::ThemeHint => Ok(json!({ "theme": settings::theme_hint(&mut conn) })),
    }
}

#[allow(clippy::print_stdout, reason = "the CLI writes its result to stdout")]
fn print_output(value: &Value, json: bool) -> Result<(), String> {
    if json {
        let text = serde_json::to_string_pretty(value).map_err(|err| err.to_string())?;
        println!("{text}");
    } else {
        println!("{}", format_human_output(value));
    }
    Ok(())
}

fn format_human_output(value: &Value) -> String {
    format_human_output_lines(value).join("\n")
}

fn format_human_output_lines(value: &Value) -> Vec<String> {
    match value {
        Value::Null => vec!["No active Focus quest.".to_string()],
        Value::Object(map) if map.contains_key("deleted") => {
            let id = map.get("id").and_then(Value::as_str).unwrap_or("unknown");
            vec![format!("Deleted: {id}")]
        }
        Value::Object(map) if map.get("ok").and_then(Value::as_bool) == Some(true) => {
            vec!["OK.".to_string()]
        }
        Value::Object(map) if map.contains_key("purged") => {
            let items = map.get("purged").and_then(Value::as_array);
            match items {
                Some(items) if !items.is_empty() => items
                    .iter()
                    .map(|id| format!("Purged copy: {}", format_scalar(id)))
                    .collect(),
                _ => vec!["No quest copies to purge.".to_string()],
            }
        }
        Value::Object(map) if map.contains_key("history") => {
            let field = map
                .get("field")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let items = map.get("history").and_then(Value::as_array);
            match items {
                Some(items) if !items.is_empty() => items
                    .iter()
                    .map(|quest| {
                        let value = quest
                            .get(field)
                            .map(format_scalar)
                            .unwrap_or_else(|| "unknown".to_string());
                        let at = quest
                            .get("updated_at")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown");
                        format!("- {field}={value} ({at})")
                    })
                    .collect(),
                _ => vec![format!("No earlier values for {field}.")],
            }
        }
        Value::Object(map) if map.contains_key("quests") => {
            let items = map
                .get("quests")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if items.is_empty() {
                vec!["No quests.".to_string()]
            } else {
                items
                    .iter()
                    .map(|item| format_quest_summary(item, "-"))
                    .collect()
            }
        }
        Value::Object(map) if map.contains_key("spaces") => {
            let items = map
                .get("spaces")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if items.is_empty() {
                vec!["No spaces.".to_string()]
            } else {
                items
                    .iter()
                    .map(|item| format_space_summary(item, "-"))
                    .collect()
            }
        }
        Value::Object(map) if is_quest_object(map) => vec![format_quest_summary(value, "Quest:")],
        Value::Object(map) if is_space_object(map) => vec![format_space_summary(value, "Space:")],
        Value::Object(map) if map.contains_key("mode") => vec![format!(
            "Theme mode: {}",
            map.get("mode")
                .map(format_scalar)
                .unwrap_or_else(|| "unknown".to_string())
        )],
        Value::Object(map) if map.contains_key("theme") => vec![format!(
            "Theme hint: {}",
            map.get("theme")
                .map(format_scalar)
                .unwrap_or_else(|| "unknown".to_string())
        )],
        Value::Array(items) => {
            if items.is_empty() {
                vec!["No results.".to_string()]
            } else {
                items.iter().map(format_generic_summary).collect()
            }
        }
        _ => vec![format_generic_summary(value)],
    }
}

fn is_quest_object(map: &serde_json::Map<String, Value>) -> bool {
    map.contains_key("id") && map.contains_key("title") && map.contains_key("status")
}

fn is_space_object(map: &serde_json::Map<String, Value>) -> bool {
    map.contains_key("id") && map.contains_key("name") && map.contains_key("item_order")
}

fn format_quest_summary(value: &Value, prefix: &str) -> String {
    let id = value.get("id").and_then(Value::as_str).unwrap_or("?");
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("(untitled)");
    let status = value.get("status").and_then(Value::as_str).unwrap_or("?");
    format!("{prefix} [{status}] {title} ({id})")
}

fn format_space_summary(value: &Value, prefix: &str) -> String {
    let id = value.get("id").and_then(Value::as_str).unwrap_or("?");
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("(unnamed)");
    format!("{prefix} {name} ({id})")
}

fn format_generic_summary(value: &Value) -> String {
    match value {
        Value::Null => "No result.".to_string(),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => format_scalar(value),
        Value::Array(items) => format_count("result", items.len()),
        Value::Object(map) => {
            let fields: Vec<_> = map
                .iter()
                .map(|(key, value)| match value {
                    Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
                        format!("{key}={}", format_scalar(value))
                    }
                    Value::Array(items) => format!("{key}={}", format_count("item", items.len())),
                    Value::Object(nested) => format!("{key}={} fields", nested.len()),
                })
                .take(4)
                .collect();
            if fields.is_empty() {
                format!("Result: {} fields.", map.len())
            } else {
                format!("Result: {}.", fields.join(", "))
            }
        }
    }
}

fn format_count(noun: &str, count: usize) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

fn format_scalar(value: &Value) -> String {
    match value {
        Value::Null => "none".to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => value.to_string(),
        Value::String(value) if value.is_empty() => "(empty)".to_string(),
        Value::String(value) => value.clone(),
        Value::Array(items) => format_count("item", items.len()),
        Value::Object(map) => format!("{} fields", map.len()),
    }
}

#[cfg(test)]
#[path = "cli/tests.rs"]
mod tests;
