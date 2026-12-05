# Plan: ADR 0014 on the existing Fini code

Base: Fini `main` at `cd8fe8f`. Paths are from `src-tauri/src/` unless they
start with `src/`, `docs/`, `specs/` or `migrations/`. The spike references
below point to the original experiment at
`~/.cache/agents/fini-crdt-spike/`; they are not files in this repository.
See "Before implementation" for their verification status and public sources.

Every new name, file, number or UI choice that has no existing equivalent is
in the approval ledger as `A1`, `A2`, and so on. The ledger separates owner
decisions, earlier agent choices and new proposals that need an answer.

## Before implementation

This is a plan, not an implementation. The context read at `179f98f` found
only documentation changes from the base. The code still uses SQLite and
`fini/sync/6`. The later owner decisions in section 1 replace the older
ADR text where they differ. Items marked `auto` remain agent choices,
not owner decisions.

The owner requested this preparation on 2026-12-01. It changes the plan
only; it does not start the eight implementation steps.

- Naming: A19 and step 6 distinguish the Bluetooth connection method from
  its session wrapper. The endpoint method also serves paired-device
  identification with `PEER_ALPN`; its callers must keep that behavior.
- CLI imports: step 7 uses the quest events of step 3 for reminders and
  sync, not a UI reload alone. Its exit checks cover these effects.
- The old spike cache was absent on the preparation host. Its recovery is
  optional: it is not an input file for the implementation. The ADR's
  measurements remain historical results, not results verified by this work.
  Step 4 starts with the library checks below on the resolved dependency.
  Record the dependency, toolchain, commands and real results in the pull
  request. A failed check stops step 4, not the documentation work or steps
  1 to 3. No time or memory estimate in the ADR is a pass threshold.

Public sources for that verification:
- [Loro persistence](https://loro.dev/docs/tutorial/persistence): snapshot
  and update files. A snapshot excludes imports waiting for dependencies;
  keep their update bytes until durable storage can recover them.
- [Loro sync](https://loro.dev/docs/tutorial/sync): version vectors, missing
  updates and import status.
- [Loro peer ids](https://loro.dev/docs/concepts/peerid_management): a new
  random id for each document instance.
- [Loro Rust API](https://docs.rs/loro/): verify the methods against the
  resolved dependency, including `diff`, checkout and mergeable containers.

The checks in the steps below are acceptance criteria, not claims that
they have run. The owner correction of 2026-12-01 below replaces the old
A29 event payload and withdraws the proposed A32 display-list payload.
Other proposals remain proposals; this preparation does not change an ADR.

## 1. Decisions that this plan uses

- Current owner instruction: deliver a working version first. Confirm it by
  running the app and CLI and using the real features on the PC and phone.
  CI, Snyk and automated tests are outside this stage. Their results are not
  prerequisites for the working version. Keep correctness requirements;
  check behavior during implementation rather than build a test project
  before the feature works. Later automated test work needs a separate scope.
- Owner correction, 2026-12-01: quest events state domain facts, such as
  "quest X was deleted". They do not tell the frontend what to show. The
  frontend decides its response; no list of screen items travels in these
  events. This replaces the earlier A29 display-list contract and withdraws
  A32's payload proposal (steps 3 and 8).
- Owner delegation, 2026-12-01: decide obvious technical details without
  asking another approval question. Record the choice and its reason;
  do not call an agent choice a direct owner decision. This covers the
  standard event naming, scoped read filter and touched-function renames
  below. The owner separately answered A34: automatically choose one space,
  without a conflict dialog and without erasing the other copy's values.
  A later unanswered repeat does not change that submitted answer.
- Planning continuation: an explanation answers the clarification and then
  returns to the pending decision or next step. Do not treat clarification
  as a request to pause or wait for a separate "continue" message.
- Owner workflow correction: use parallel workers for independent issues.
  Decide routine technical details without questions. Recover and respect
  answers already given, including answers in clarification tool results;
  a later unanswered or timed-out prompt does not erase an earlier answer.
  Batch genuinely unresolved independent questions in one `clarify` call.
  Ask sequentially only when one answer changes the next question. This
  replaces the older one-question-at-a-time planning rule below.
- Items marked 'auto' were decided by Claude on the owner's request, not by
  the owner; the owner may change them.
- ADR 0014 D1-D16, with the user decisions of 2026-11-25:
  - `fini.db` stays for the data of the device (settings, pairs, channels,
    mappings, reminders, snoozes, focus history). This replaces the ADR's
    `<data dir>/local/` (ADR "Data model", "Migration" step 4) and step 5
    (remove the SQLite file).
  - The CLI does not sync. Only the app syncs.
  - A space delete is local: the device removes the space and its quests,
    and its mappings stop. Other devices keep the space and its quests. The
    quests do not move to Personal. The space order is local.
  - Mapping ends go to the peer at the start of the next session, with no
    queue. This removes `peer_control_outbox`.
  - "Recently deleted" (purged after 30 days, as a synced edit) and the field
    history ship with the cutover.
  - The peer id is Loro's default: each `LoroDoc` gets a new random peer id
    at each start of the app and of the CLI (Loro
    `concepts/peerid_management.mdx:31`, local copy
    `notes/peerid_management.mdx:22-27`; `notes/tips.mdx:3`, and
    `notes/tips.mdx:35`: reuse "is often unnecessary"). No `set_peer_id`
    call, no stored id, no lock. The cost: one more version-vector entry for
    each start that writes to a space; the ADR measured 8.0 KB for 2 000 CLI
    runs (ADR "Migration", last table row). This replaces ADR D10 ("one id
    for the app and one for the CLI, made once") and the lock of D11 ("a CLI
    write gets an exclusive operating-system file lock ... waits for it");
    ordinary Loro update-file writes do not wait for another writer's file
    lock. SQLite writes and startup migrations still use SQLite's existing
    transaction and busy-timeout rules. The ADR "Test strategy" lines "two CLI
    writes at the same time write one after the other" and "a stopped
    process releases the lock" do not apply.
  - Approved: the `loro` dependency.
  - The desktop app finds CLI writes by a comparison of the file names in
    each `updates/` folder every 1 s (step 7; design from lazygit).
  - The repositories keep the links between quests and the local rows, not
    SQLite foreign keys (step 2).
  - The reminder rows, the `focus_history` rows and the day marks of a
    soft-deleted quest stay until the purge, and the purge removes them
    (step 5).
  - `schedule_reminders` schedules every reminder row of the quest after
    any quest change, restore or import from a peer (step 3).
- Owner decisions of 2026-11-29:
  - All the work is one pull request: one branch, one worktree. Section 2
    gives its steps (commits) in order.
  - The pull request adds the naming rules first (step 1). The rules apply
    to new code and to every function that the pull request touches, also
    one whose body changes only at one call (A19). The pull request does not
    rename other existing names. No lint for names.
  - No custom checks of our own: only standard tools (clippy, rustfmt,
    ESLint with its recommended sets, vue-tsc/tsc). Step 1 removes the
    custom checks of names and structure, and the file-size check; the
    2500-line limit stays a written rule of `docs/code-style.md`.
  - Verbs that are not in the closed list take a listed verb by meaning:
    `tick` → `compare`, `run` → `start`, `check` → `compare` or an
    `is_`/`has_` predicate, `reconcile` → `schedule` or `update`, `reopen` →
    `update`, `handle` → `receive`.
  - The permanent removal verb is `purge` (AIP-164 `purge_time`).
  - The reminder fix ships with the cutover in this pull request; there is
    no `fini/sync/6` change (step 3).
  - The old synced tables are not dropped in this pull request: they stay
    unused for one release, only for the follow-up drop and for old backups.
    A downgrade is not supported after this pull request (owner decision;
    alpha, almost no users): there is no rollback, and the two new
    migrations are irreversible, as Fini's existing irreversible migrations
    (step 2). The drop ships in the next
    release as a separate follow-up pull request (section 11). Old backup
    archives are read from their own SQLite file.
  - A paired device on another sync version blocks only the sync with that
    peer, as one more case of the yellow status of the pair sync (step 6).
  - No new service: the Loro docs of every space stay loaded in the
    repository layer while the app runs (A1, step 4).
  - Repository architecture: composition (Atuin, SeaORM) with ports and
    adapters, the repositories only. Two ports (data-source traits, as ADR
    0001's `Transport`): `SpaceDocDataSource` for the synced docs, with the
    adapter `LoroSpaceDocDataSource`, and `DbDataSource` for the device SQL
    data, with the adapter `DieselDbDataSource` (A26). The concrete
    repositories hold the data sources as fields, each with its own
    constructor, are made once, and
    are given to services by constructor injection, to commands as managed
    state and to the CLI in `CliContext` (A3, step 4). No test adapter.
    #207's `Repository` trait is removed.
  - Quests and days are read and written field by field with Loro's own
    API, in the pattern of `autosurgeon`, with no serde round trip (A4,
    step 4).
  - Step 1 also adds `docs/planning.md` (step 1).
  - Data ownership (step 1, the new `docs/architecture/data.md`): Loro is the source of truth
    for spaces and quests; all other data belongs to the device; an
    operation that changes both writes Loro first, then the device rows in
    one SQLite transaction; a device row whose quest is not in Loro is never
    shown or scheduled and is deleted when code next reads it. No outbox, no
    repair job, and no new job in `reconciler::run`.

## 2. Steps of the pull request

Each step is one commit. Compile, run and manually check the changed flow.
First make the complete feature work; fix defects found through actual use.
The acceptance scenarios below describe required behavior, not an automated
test phase. Existing test paths are references for possible later automation.
Write and run no unit, integration or e2e test suites in this stage. Make
only test-code signature changes needed to compile the working app.
This plan does not schedule an automatic Stabilize or test phase.
Steps 4 and 5 change storage under `fini/sync/6`, so intermediate multi-device
failures are expected until step 6 connects the new storage to sync.

| Step | Content |
|---|---|
| 1 | Naming, planning and data rules: `docs/naming.md`, `docs/glossary.md`, `docs/planning.md`, `docs/architecture/code-design.md`, `docs/architecture/data.md`, `docs/db.md`, `docs/documentation.md` |
| 2 | Foreign keys: the repositories keep the links to quests and spaces |
| 3 | Quest events and reminders: the event split, `schedule_reminders`, the reminder renames |
| 4 | Space docs: quests, marks and space names in Loro docs; import of the old tables; backup |
| 5 | Soft delete, restore, purge, field history, local space delete |
| 6 | SpaceSync by version vectors (`fini/sync/7`); the yellow pair sync status for a paired device on another sync version |
| 7 | The CLI as a Loro writer; the app reads CLI writes |
| 8 | Frontend |

Working-version exit check: build and launch the actual PC and phone apps,
then use the flows below. Use the existing build and run commands from
`docs/development.md` and `docs/android.md` only as needed to run those apps.
Record the devices, commands, observed behavior and any remaining defect.
CI, Snyk, linters and automated test suites are not exit gates. Do not start,
monitor or wait for them as implementation work. Leave their configuration
unchanged; this instruction does not request disabling repository services.
A compile or cross-compile result alone does not prove that the app works.
On the PC and the phone:
- offline edits on both devices merge;
- a delete on one and an edit on the other give a quest in "Recently
  deleted" with the edit;
- the same day completed on both gives one mark;
- the PC completes a quest, and the phone's alarm does not fire;
- a CLI edit on the PC appears in the running app;
- with a build of the other sync version on one device, the new build shows
  the yellow sync queue status of that pair with the new text, and the rest
  of the app works;
- a data folder of a `main` build opens with all its quests, marks and
  spaces, and its old synced tables are still there, unused.

## 3. Step 1 - Naming and planning rules

Files: `docs/naming.md`, `docs/glossary.md`, `docs/planning.md` (new,
owner decision), `docs/architecture/code-design.md`,
`docs/architecture/data.md` (new, owner decision), `docs/db.md` (the links),
`docs/documentation.md` (the rows). No app code. Keep these changes limited
to the rules needed for implementation; they are not a separate tooling project.

### Deferred tooling cleanup

The earlier owner decisions below remain recorded, but their implementation
is outside the working-version stage. They are not step 1 prerequisites.
Change these files only in a separately agreed cleanup:
`scripts/ci-gate.mts`, `package.json`, `src-tauri/Cargo.toml` (a comment),
`docs/code-style.md`, `docs/ci.md`, and related check references in docs.

Custom checks (owner decision: no custom checks of our own; only standard
tools: clippy, rustfmt, ESLint with its recommended sets, vue-tsc/tsc):
- `scripts/ci-gate.mts`: remove the checks of names and structure,
  `ImplRule` (`:209-271`: one inherent `impl` for each type in each file,
  and `impl Repository for` each `struct …Repository`) and `FileNameRule`
  (`:273-288`), and the step `rust` that runs them (`:372-384`).
- `scripts/ci-gate.mts`: remove the file-size check too (owner decision):
  `FileSizeLimit` (`:178-207`) and the step `file-size` (`:360-370`). The
  file keeps its other steps (`fe-unit`, `be-compile`, `be-unit`, the e2e
  steps, `:290-358`), so it and its wiring stay.
- `package.json`: `lint:rust` (`:14`) and `lint:file-size` (`:13`) go, and
  `lint` (`:11`) runs only `lint:frontend` (ESLint).
- The one inherent `impl` rule stays checked by clippy
  `multiple_inherent_impl` (`src-tauri/Cargo.toml:46-47`); the comment at
  `:46` that names `npm run lint:rust` goes.
- Docs text that points to the removed checks goes: `docs/naming.md:184`
  ("`npm run lint:rust` checks it."), `docs/db.md:60-61` (the line about
  `npm run lint:rust`), `docs/code-style.md:98-99` and `:103` (the two
  sentences about `npm run lint:rust`), `docs/code-style.md:84-87` (the
  words "and `npm run lint:file-size` for the Rust and Kotlin files"; the
  2500-line rule at `:79-81` stays), `docs/ci.md:18` (the row "Size limits
  and impl rules" keeps clippy `too_many_lines` and `multiple_inherent_impl`
  and ESLint only). `docs/documentation.md` has no such text.

### Planning document

`docs/planning.md`: a new file with this text, as it is:

```markdown
# Planning

Rules for a plan of work in Fini.

## Write
- Keep each plan and each doc short. Write one fact one time.
- Use plain words and the names in `naming.md` and `glossary.md`.
- Take every word first from Fini's code, docs and glossary; then from the best-practice source of the topic. Never make up a word.
- Start with the context: the problem, the result, how to check it.
- For each step, give the files it changes and how to run and check its behavior.
- Deliver a working version first. Use real app and CLI flows for evidence. Automated tests, CI and security-service status are not prerequisites for that stage.
- End with "Needs approval" and "Open questions".

## Choose a design
1. Use what Fini has first: its code, docs and patterns. Give the file and line.
2. Then use the way the library's own docs show it (for example, Loro).
3. Then use the best practice of large open-source projects with an open licence. Give two or more of them, each with its source.
- Do not make a new mechanism when one of these gives the result.
- A design does not follow a check. Do not add a custom check unless the project owner asks for it.
- Do not make up names, numbers, timers, limits, texts or screens. Put each new item under "Needs approval" with its source.

## Choose a source
Use a project as a source only when it is maintained and trusted:
- it has an open-source licence;
- it has several maintainers and code review, not one author (OpenSSF Scorecard checks "Contributors", "Code-Review");
- it has recent releases or commits (Scorecard "Maintained");
- an organization or known projects use it.
Stars alone do not show this. Do not recommend a project that only matches the task but has no such signs.

## Decide
- Work independent issues in parallel with workers. Decide obvious technical details from existing code, library guidance and the owner's standing decisions; record the reason without calling an agent choice a direct owner decision.
- Recover answers already given before asking. An unanswered repeat does not cancel an earlier answer.
- The project owner decides unresolved product choices. Ask independent questions together in one `clarify` call; ask sequentially only when the next question depends on an answer.
- Put the recommended option first and say why, with its source.
- Write a decision into the plan only after the owner gives it.
```

`docs/architecture/code-design.md` (owner decision), section "Objects own
their state and their behavior":
- Lines `:21-22` ("Put domain parsing, validation and conversion on the value
  type or its codec, using methods or associated functions. Purity alone is
  not an exception.") change to: "Put domain parsing, validation and
  conversion between domain types on the value type or its codec, using
  methods or associated functions. Purity alone is not an exception."
- Add after them: "A model does not know about storage. The conversion for
  storage (Loro, SQLite) is in the repository."
`docs/architecture/data.md` (new file, owner decision) with the section
"Data ownership", next to `docs/architecture/communication.md`. It does not
go into `code-design.md`, which is about code design. `docs/db.md` stays
about how code reaches SQLite, and links to it from "The parts" (`:6-31`)
and from rule 6 (`:91-93`, the sync outbox rule), which step 4 replaces; its "Boundaries"
(`:149-153`, "Diesel persistence for critical models belongs in the
repository layer") links to the `code-design.md` rule "A model does not
know about storage". The text of the file:

  ```markdown
  ## Data ownership

  1. Loro is the source of truth for spaces and quests. All other data belongs to the device and is not shared: reminders, snoozes, focus history, settings, pairs, channels, mappings. It leaves the device only through a backup export and import.
  2. An operation that changes both writes Loro first (commit, then the update file), then the device rows in one SQLite transaction, in the same repository operation.
  3. A device row whose quest is not in Loro (for example after a stop between the two writes) stays. It is never shown or scheduled: device data is read only through a quest that exists in Loro. The code that next reads the device data of that quest and finds no quest deletes the row. There is no scan and no repair job. (Pat Helland, "Life beyond Distributed Transactions", CIDR 2007: alternate indices out of step; ElectricSQL compensations.)
  ```
- The rule applies to code that this pull request touches (scope rule
  above). Today the models carry Diesel derives (`Queryable`, `Selectable`,
  `Insertable`, `AsChangeset`, `#[diesel(table_name = …)]`). The derives that
  this pull request touches anyway:
  - `Quest` (`models/quest.rs:121-123`, `Queryable, Selectable` for
    `quests`): step 4 adds `deleted_at`, which has no column in the old
    `quests` table (`schema.rs:34-55`), so the derive cannot stay on `Quest`.
    The old-table reader (step 4) reads a private row type in the file of
    the data migration and gives `Quest`; the derive moves there (name:
    A24).
  - `QuestOccurrence` (`models/quest_occurrence.rs:17`, for
    `quest_occurrences`): step 4 removes `checklist_base`; the old-table
    reader reads it in the same way, and the derive moves to a private row
    type (name: A24).
  - `CreateQuestInput` (`Insertable`, `models/quest.rs:166-167`) and
    `UpdateQuestInput` (`AsChangeset`, `:283-284`): step 4 removes the
    derives, as only writes to `quests` used them and step 4 stops those
    writes (`docs/architecture/code-design.md:115-120`, "Remove what your
    change makes unused").
  - `models/sync.rs` and `models/checklist_activity.rs` go with the code
    that used them (steps 6 and 4); their tables stay until the follow-up
    (section 11).
  - The other models (`Space`, `Reminder`, `Device`, `Channel`,
    `FocusHistoryEntry`, `NotificationSnooze`, `Settings`, `SpaceMapping`)
    keep their derives; no other removal is planned.

`docs/documentation.md` lists where each document is (the table at
`:26-35`); it gets one row for `docs/planning.md` and one row for
`docs/architecture/data.md`, as the row of `docs/naming.md` (`:35`).

`docs/naming.md`, section "Change to STE" (`:135-141`): change the line
"When you change a file, change its names, comments, and text to STE too."
to "When you change code for your task, change its names, comments, and text
to STE too."

`docs/naming.md`, section "Which words to use" (`:56-83`): add after the list
of the three kinds of words (`:58-64`): "Take every word first from Fini's
code, docs and glossary; then from the best-practice source of the topic.
Never make up a word." (Owner decision; the same rule is in
`docs/planning.md`.)

`docs/naming.md`: add this section after "Module layout" (`:173-192`),
as it is:

```markdown
## Names of operations and events

This section is a closed list. Use only the verbs, event forms and suffixes in it. To use a word that is not in the list, change this file first. Get the approval of the project owner (STE rule 1.12, AIP-190).

### Which code these names apply to
- Use these names in new code.
- Use these names in code that a pull request changes for its own task. This includes a function whose body changes only at one call.
- Do not rename other names in the same pull request. Keep each pull request small.

### Standard verbs
Google gives five standard methods (AIP-121, AIP-131 to AIP-135). Fini uses them as technical verbs of computing (STE rule 1.12). They are in `glossary.md`. Use a standard verb when it gives the meaning (AIP-121, AIP-136).

| Verb | Its one meaning | Gives back | Source |
|---|---|---|---|
| `get` | Read one item by its id. An error if it is not there. | the item | AIP-131; STE GET |
| `find` | Read one item that can be missing. | `Option` | STE FIND |
| `list` | Read the items of one parent or one filter. | `Vec` | AIP-132 |
| `create` | Write one new item. | the item | AIP-133 |
| `update` | Change fields of one item. With "allow missing", create it if it is not there. | the item | AIP-134 |
| `delete` | Remove one item. If the item has `deleted_at`, set it (soft delete). | the item or `()` | AIP-135, AIP-164, AIP-190 |
| `restore` | Clear `deleted_at` of one item. | the item | AIP-164; GCS `objects.restore` |

To read by a field that is not the id, give the field as an argument (`find(DeviceFilter::PinnedKey(key))`). Or put the noun of the field after the verb (`find_address`). Do not write a preposition (AIP-190: "message names with prepositions are better represented with optional fields").

Do not use `load`, `fetch`, `refresh`, `save`, `insert`, `upsert`, `touch`, `erase` or `apply` for these meanings (STE rule 1.3; dictionary).

### Custom verbs
Use a custom verb only when no standard verb gives the meaning (AIP-136). Write the verb and then the noun.

| Verb | Its one meaning | Source |
|---|---|---|
| `add`, `remove` | Put an item into, or take it out of, a list that one item holds. | AIP-144; STE ADD, REMOVE |
| `set` | Write one field, mode or switch to a value. | STE SET |
| `move` | Change the position of an item in a list, or its parent. | STE MOVE |
| `complete` | Bring a quest or a day to an end. | STE COMPLETE |
| `abandon` | Stop a quest or a day before it is complete. | glossary (Fini term) |
| `start`, `stop` | Begin, or cause the end of, a procedure, mode or operation. | STE START, STOP |
| `open`, `close` | Open or close a link, a session, a file or the database. | STE OPEN, CLOSE |
| `connect`, `disconnect` | Open or close the connection to a device. | glossary; STE |
| `send`, `receive` | Cause a frame to go to a peer; get a frame or a signal from a peer or the system. | STE SEND, RECEIVE |
| `accept`, `reject` | Decide that a pairing step is satisfactory or not. | STE ACCEPT, REJECT |
| `compare` | Examine two versions for differences. | STE COMPARE |
| `record` | Write data to keep for later use: history, diagnostics. | STE RECORD |
| `schedule`, `cancel` | Plan a notification or a timer at a time; stop a planned one. | STE SCHEDULE, CANCEL |
| `show` | Cause a notification to be seen. | STE SHOW |
| `identify`, `pair`, `unpair`, `snooze`, `import`, `export`, `publish`, `subscribe` | The meaning in `glossary.md`. | glossary (STE rule 1.12) |

A private helper in a repository can use `read` and `write` (STE READ, WRITE). A query is a noun phrase (`code-style.md`). A predicate starts with `is_` or `has_`.

A test function name is a sentence that describes a behavior (`restore_schedules_every_reminder`); the verb and preposition rules of this section do not apply to it.

### No prepositions
Do not use a preposition in a name: not in a verb, a query, a field, a test hook or a store function (AIP-136, AIP-140, AIP-190). Give the value as an argument, or use a noun.
- `list_for_quest(id)` is wrong. Write `list(quest_id)`.
- `peers_of_space(id)` is wrong. Write `space_peers(id)`.

These are not prepositions:
- The suffix `_at` of a moment field (`deleted_at`), and the setter of that field (`set_updated_at`).
- A name of the language or of a library (`block_on`, `From::from`, `as_str`). It stays as it is.

### Names in each layer
| Layer | Form | Example |
|---|---|---|
| Repository, service | `<verb>` or `<verb>_<noun>` | `ReminderRepository::list(quest_id)` |
| Tauri command | `<service>_<verb>[_<noun>]` | `quest_create`, `device_unpair` |
| Store action | `<verb><Noun>`, with the verb of the command that it calls | `createQuest` calls `quest_create` |
| Store getter | a noun phrase (`computed`) | `channelStatuses` |

### Events
An event name is `<Resource><past participle>` (the Google event types: `firestore.document.v1.created`). Use only these:
- `Created`, `Updated`, `Deleted`, `Restored`: one item, after the standard verb.
- The past participle of a verb from the custom list: `SessionStarted`, `SessionStopped`, `QuestAbandoned`, `DeviceHeard` (STE HEAR).
- `Changed`, only after a plural noun: the list changed, read it again (`PairedDevicesChanged`; Firestore `written`).

Do not write `Changed` after a singular noun.

### Soft delete (AIP-164)
- `delete` sets `deleted_at`. The item stays.
- `list` does not give deleted items, unless its filter asks for them: the condition `deleted` is `Exclude` (the default), `Only` or `Include` (AIP-160 filtering).
- `restore` clears `deleted_at`. Its event is `<Resource>Restored`. `restore` has only this meaning.
- `purge` removes an item that has `deleted_at` for good (AIP-164 `purge_time`). Its event is `<Resource>Purged`.

### Suffixes
- Types: `…Service`, `…Repository`, `…DataSource`, the enum `Event` (its variants have no suffix), and `Create<Resource>Input` and `Update<Resource>Input` for the argument of `create` and `update` (AIP-133 and AIP-134 `…Request`; "request" is not an approved noun).
- `List<Resource>Input` is the one argument of `list`: `{ filter: <Resource>Filter, order_by: <Resource>Order, page: Option<Page> }`. `<Resource>Filter` holds the conditions, and `<Resource>Order` the order (AIP-132 `filter`, `order_by`, `page_size`, `page_token`; AIP-158 pagination; AIP-160 filtering). Use `page` only when a caller needs it.
- `…DataSource` is a port of a data source that repositories use (`SpaceDocDataSource`, `DbDataSource`). Its adapter adds the library name (`LoroSpaceDocDataSource`, `DieselDbDataSource`).
- Files: `.service.rs`, `.repository.rs`, `.data-source.rs`, `.commands.rs`, `.store.ts`. A model file is the noun only.
- Fields: a moment ends with `_at`.

### Where Fini does not do what Google does
The project owner decided these:
- A moment is `<past participle>_at` (`deleted_at`), not `_time` (AIP-142). Fini keeps one form for all fields (AIP-190).
- Fini uses `restore`, not `Undelete` (AIP-164), because names use the positive form.
- The predicates `is_` and `has_` follow Rust. AIP-140 is for fields.
```

`docs/glossary.md`: add a section "Technical verbs" before "Words
deliberately not used" (`:474`), one entry for each verb, in the form of the
other entries (meaning in bold, then an *Elsewhere* line, `glossary.md:28-30`):

| Verb | Meaning | Elsewhere |
|---|---|---|
| `create` | Write one new item. | Google AIP-133 `Create` |
| `list` | Read the items of one parent or one filter. | Google AIP-132 `List` |
| `update` | Change fields of one item; with "allow missing", create it if it is not there. | Google AIP-134 `Update` |
| `delete` | Remove one item; if it has `deleted_at`, set it. | Google AIP-135 `Delete`, AIP-164 soft delete |
| `restore` | Clear `deleted_at` of one item. | Google AIP-164 `Undelete`; GCS `objects.restore` |
| `purge` | Remove an item that has `deleted_at` for good. | Google AIP-164 `purge_time` |
| `pair` | Make the trust between two devices: the pinned key and the channel (see "Pairing", `docs/architecture/communication.md:60-88`). | Bluetooth pairing, but at the level of Fini, not of the operating system (ADR-0006) |
| `unpair` | Remove the pair on this device (`device_unpair`). | "Forget device" in Bluetooth settings |
| `snooze` | Show a notification again after a time (`notification_snoozes`). | Snooze in Android and calendar alarms |
| `import` | Read data from a file or a peer into this device: a backup, an update file, the old tables. | Loro `import`; backup import in other apps |
| `export` | Write data of this device to a file or a frame: a backup, a snapshot, updates. | Loro `export` |
| `publish` | Give an event to the event bus (`EventBus::publish`). | PubSub publish |
| `subscribe` | Get the events of the event bus (`EventBus::subscribe`). | PubSub subscribe |
| `abandon` | Stop a quest or a day before it is complete. | "Won't do" in task apps |

`docs/glossary.md`, section "Code design words" (`:32-88`): add an entry
"Data source" after "Repository" (`:53-60`), in the form of the other
entries (owner decision):

```markdown
### Data source

**The port that repositories use to reach one kind of stored data**: the
synced space docs (`SpaceDocDataSource`) or the SQL data of the device
(`DbDataSource`). Each adapter adds the name of its library
(`LoroSpaceDocDataSource`, `DieselDbDataSource`). A repository holds the
data sources that it needs, given by dependency injection; to change a
library is a new adapter, and the repositories do not change.

*Elsewhere:* a data source in the data layer of the Android guide to app
architecture, which repositories hold and get by dependency injection
(`NewsLocalDataSource`); a port in hexagonal architecture (Alistair
Cockburn).
```

`docs/naming.md`, "Module layout" (`:181-184`): the rule for the files
directly in `repositories/` is widened: such a file has the suffix
`.repository.rs` or `.data-source.rs` (owner decision).

Test: none (documents). Check the STE of the new text.

## 4. Step 2 - Foreign keys

Owner decision: the repositories keep the links between quests and the local
rows, not SQLite. The pool sets `PRAGMA foreign_keys = ON` (`docs/db.md:105`),
so without this a reminder for a quest made after step 4 fails.

- A Diesel migration (the next number after `00000000000030_quest_rank_key`;
  folder name in A19) rebuilds three tables, with the same columns, in the
  pattern of `migrations/00000000000012_focus_history_as_source_of_truth/up.sql:34-47`
  (a `__new` table, copy, drop, rename; no table is left, `docs/db.md:158`):
  - `reminders`: without the key to `quests` (`00000000000009_reminders/up.sql:3`).
  - `focus_history`: without the key to `quests` (`00000000000012_…/up.sql:36`).
  - `pair_space_mappings`: without the key to `spaces`
    (`00000000000010_sync_and_focus/up.sql:16`), because its cascade
    conflicts with the local space delete (step 5). The key to
    `paired_devices` (`:15`) stays.
  The other keys stay: `channels` to `paired_devices` and `channel_kinds`
  (`00000000000023_channels/up.sql:30-31`), `peer_control_outbox` to
  `paired_devices` (`00000000000026_peer_control_outbox/up.sql:11`) until
  step 6 removes its runtime use. The next-release migration drops that
  table (section 11).
- In this step, remove the `schema.rs` `joinable!` declarations for the
  three keys removed above (`:188`, `:191`, `:194`). Keep their table
  declarations and unrelated joins. Do not leave a declared SQL link after
  its key is gone.
- Its `down.sql` is the one of Fini's existing irreversible migrations: a
  comment that says that it is not reversible and why, and `SELECT 1;`
  (`migrations/00000000000029_reminder_moment_computed/down.sql:1-3`;
  `docs/db.md:147`: "A migration may be explicitly irreversible"). Owner
  decision: no rollback; a downgrade is not supported after this pull
  request.
- Each old key and the repository method that does its job from now on:

  | Old key | Job | Now |
  |---|---|---|
  | `reminders.quest_id` `ON DELETE CASCADE` (`00000000000009_reminders/up.sql:3`) | remove the reminders of a removed quest | `ReminderRepository::delete_quest_reminders` (old `delete_for_quest`, `repositories/reminder.repository.rs:71`), called in `SpaceRepository::delete` and in `QuestRepository::purge` (step 5) |
  | `focus_history.quest_id` `ON DELETE CASCADE` (`00000000000012_…/up.sql:36`) | remove the focus history of a removed quest | `QuestRepository::delete_focus_history(quest_id)` (A6), called in `SpaceRepository::delete` and in `QuestRepository::purge` |
  | `quest_occurrences.quest_id` `ON DELETE CASCADE` (`00000000000028_quest_occurrences/up.sql:12`) | remove the day marks of a removed quest | from step 4 the marks are keys of the `occurrences` map of the space doc; they go with the space folder in `SpaceRepository::delete`, and in `QuestRepository::purge` |
  | `pair_space_mappings.space_id` `ON DELETE CASCADE` (`00000000000010_sync_and_focus/up.sql:16`) | remove the mappings of a removed space | `SpaceMappingRepository::stop` (old `end`, `repositories/space-mapping.repository.rs:88`) in `SpaceRepository::delete` |
  | `quests.space_id` `ON DELETE SET DEFAULT` (`00000000000028_quest_occurrences/up.sql:126`) | move the quests of a removed space to Personal | stops (user decision); the key goes with the `quests` table in the follow-up of the next release (section 11) |

- A create checks the quest as the key did: `ReminderRepository::create`
  (`reminder.repository.rs:86`), `ReminderRepository::update_due_reminder`
  (old `upsert_for_quest`, `:41`) and `record_focus_history` (old
  `append_focus_history`, `repositories/quest.repository.rs:1692`, also used
  by `set_focus` `:719`) give an error when the quest is not there. Until
  step 4 they ask `QuestRepository::get`; from step 4 the quest id must be a
  key of the `quests` map of its space doc. A soft-deleted quest is still a
  key, as a row was there for the old key. `reconciler.service.rs:46-49`
  inserts into `focus_history` with SQL; it calls `record_focus_history` in
  its place.
- Renames in this step (owner list): `SpaceMappingRepository::end` →
  `stop`, `peers_of_space` → `space_peers` (`:197`, caller `:207`);
  `ReminderRepository::delete_for_quest` → `delete_quest_reminders`,
  `upsert_for_quest` → `update_due_reminder`, `get_for_quest` →
  `find_due_reminder` (`:29`), `list_for_quest` → `list(quest_id)` (`:78`),
  with their callers (`commands/quest.commands.rs:202`,
  `services/cli.service.rs:1432`, `services/reminder.service.rs:31-178`,
  `services/space-sync/apply.rs:167`, `services/space-sync.service.rs:1094`).

Manual acceptance scenarios: the migration keeps every row of the three tables and leaves only the
keys listed above (pattern of `services/db/migrations-tests.rs`); a reminder
or `focus_history` create for a quest that is not there gives an error.

## 5. Step 3 - Quest events and reminders

Defect (ADR "Defects", last row): after `tick` applies peer changes it
publishes only `Event::SpaceDataChanged` (`services/space-sync.service.rs:1290-1291`),
and the reminder service ignores it (`services/reminder.service.rs:300`).
From step 6 the import of peer updates publishes the quest events below, and
the existing reminder handler does the rest. Owner decision: the fix ships
with the cutover in this pull request; there is no `fini/sync/6` change.

`models/event.rs` (`:56-66`): `QuestChanged` is a singular noun with
`Changed`, so it goes (owner decision). The events of one quest:
- Owner correction, 2026-12-01: an event says what happened to a quest,
  not what the frontend must show. The frontend decides what to do with
  that fact. Do not send a list of display items in a quest event.
- `QuestCreated { quest_id }`: `create_quest` (`commands/quest.commands.rs:48`)
  and an import that adds a quest.
- `QuestUpdated { quest_id }`: `complete_quest_for_notification` (`:100`),
  `move_quest` (`:170`), `write_change` (`:238`) and an import that changes
  a quest.
- `QuestDeleted { quest_id, reminders }`: a local delete or import that
  changes the selected identity from live to deleted (step 5), or the
  local space-removal case there. The captured reminders stay private to Rust
  cancellation; exclude that field from serialization with `#[serde(skip)]`.
  The frontend receives only the fact and quest id, not cancellation data.
- `QuestRestored { quest_id }` (step 5): a local restore or import that
  changes the selected identity from deleted to live.
- `QuestPurged { quest_id }` (step 5): a purge that leaves no stored copy.
Apply step 5's selected-state comparison to local commands as well as
imports. A changed stored copy alone does not determine the event type.
The comments say "on this device, including a CLI import, or by a peer".

The existing `forward_events_to_ui` (`lib.rs:213-226`) sends each event as
the Tauri event `fini-event`, with the `type` tag in kebab-case
(`models/event.rs:12`): `quest-created`, `quest-updated`, `quest-deleted`,
`quest-restored`, `quest-purged`; `quest_id` is `questId` as in
`QuestDeleted` today (`:62-63`). Each public quest event carries that id;
none carries `quests`, History items or instructions for a screen.
Backend subscribers also use the explicit id and read domain state through
the repositories. Whether a repeating quest has any displayed day is not
part of its event contract. This replaces the earlier A29 payload; A32's
proposal to send `{ quest_id, quests }` is withdrawn, not approved.

`services/reminder.service.rs`:
- `follow_quest_events` (`:269-307`) → `receive_events` (owner list). It
  calls `schedule_reminders` for `QuestCreated`, `QuestUpdated` and
  `QuestRestored`, and cancels for `QuestDeleted` (`:288-299`) and
  `QuestPurged` by quest id.
- `keep_in_step` (`:314-325`) → `schedule_reminders` (owner list). Owner
  decision, as Google Calendar on Android (`CalendarContract.Reminders`: an
  event has several reminders, each scheduled) and iOS EventKit
  (`EKEvent.alarms`: each alarm fires): it schedules every reminder row of
  the quest on this device, after any quest change, restore or import from
  a peer or the CLI. One path for local, CLI and peer changes.
  - The target is found as today (`:315-320`): the quest when it is active
    with a date, or the armed day of a repeating quest (`armed_day`, `:86`).
  - With a target: `update_due_reminder` makes the due reminder if the quest
    has none, as `reconcile_with_notifications` does today (`:142`). Then for
    each row of `ReminderRepository::list(quest_id)`: cancel its scheduled
    notification (`cancel_scheduled`, `:122-127`), and when its moment is
    still to come, schedule it with `notification::schedule_reminder` and
    store the id with `set_scheduled_notification_id`, the steps of
    `create_with_notifications` (`:196-206`).
  - With no target: first distinguish a soft-deleted key from an absent or
    completed quest through the data source. For a soft-deleted quest,
    cancel notifications and snoozes but keep its reminder rows (step 5).
    Otherwise remove the reminders with their notifications, as today
    (`:323`, `delete_for_quest_with_notifications` `:173-184`). Eligibility
    comes from the repository, not a screen's current list.
  - Today only the first row is scheduled again (`reconcile_with_notifications`
    `:130-147`, through `find_due_reminder`,
    `repositories/reminder.repository.rs:29-36`); this stops.
  - Its other caller: `services/notification.service.rs:230`.
- The other names of this file that the renames of step 2 change: A19.

CLI cancellation uses the notification state that already owns the timers,
not a reminder row that another process may have removed:
- `notification::SchedulerState` (`services/notification.service.rs:31-37`)
  remains keyed by reminder id. Each value keeps `(quest_id, timer handle)`
  instead of the handle alone. This is in-memory scheduling metadata, not
  a new store or service. Every timer insertion, including snooze and
  snooze rearm (`:234-235`, `:512-517`, `:610-611`), records the quest id.
  Abort a previous timer before replacing an entry with the same reminder
  id; inserting a handle alone does not stop its old task.
- `cancel_quest_notifications` (old `cancel_for_quest_notifications`, A19)
  takes the union of the quest's current reminder ids and its timer ids.
  Remove matching handles under the scheduler lock, then abort them and
  cancel their snoozes outside the lock. Use the existing cancellation
  functions. The reminder row's stored notification id still cancels the
  mobile alarm. The phone has no CLI, so this cross-process case is desktop.
- `schedule_reminders` cancels those old timers before reading the current
  target and scheduling its current rows. The delete handler does the same
  by quest id as well as using its captured reminder payload. Purge and
  completion with no target use that cancellation too. A removed row
  is therefore not a lost cancellation handle. A soft delete still keeps
  its rows. In the app, completion cancels before removing rows. A CLI may
  already have removed them; the timer metadata covers that case.
- Desktop timer delivery reads current durable quest data and the current
  reminder row before `show_now`, not just the app cache from the last
  poll. A missing, closed or deleted target, or a changed reminder moment,
  shows nothing. The same check applies to snoozes. This covers a CLI
  completion after scheduling but before the next 1 s poll. A change after
  this last read can still race with delivery; the plan promises no
  cross-process transaction across Loro, SQLite and the desktop notifier.
  Startup and snooze rearm read through the repositories, so a CLI edit made while
  the app was closed cannot rearm a removed or inactive target.

`services/space-sync.service.rs`, `on_event` (`:393-416`; new name
`receive_event`, A19): it wakes on
`QuestCreated`, `QuestUpdated`, `QuestDeleted`, `QuestRestored` and
`QuestPurged` in place of `QuestChanged` and `QuestDeleted`, and on
`SpaceUpdated { space_id }` for a changed space (A33). The existing
`SpaceDataChanged` still covers full imports and local membership/order
changes. Step 7 uses the same events for CLI edits. The frontend reads
the quest events from step 8 on (`src/stores/device.store.ts:145-157` gets
the five types).

Manual acceptance scenarios (behavior from ADR "Test strategy" and
"Reminder tests"): `receive_events` calls
`schedule_reminders` for each of the three events and cancels for
`QuestDeleted` and `QuestPurged`; a removed CLI reminder still cancels its
timer and snooze; replacing a timer aborts its old task; a CLI completion
discovered immediately before desktop delivery suppresses that delivery;
for a quest with two or more reminder rows,
`schedule_reminders` schedules a notification for each row whose moment is
still to come and none for a row in the past, and a second call leaves one
notification for each row (the old one is cancelled first); a completed
quest has no reminder rows after it; each of the five public events
serializes with its `type` (`quest-created` …) and `questId`, and no
display list; the captured Rust reminder data is not serialized.
The existing tests of `reminder.service.rs` and `quest.commands.rs` are
references for later automation, not work in this stage. A repeating quest
with no displayed day still publishes the same
domain event with its id and reaches the correct backend subscriber.

## 6. Step 4 - Space docs

Dependency: `loro = "1"` in `Cargo.toml`; commit the resolved `Cargo.lock`.
During step 4, use that version and the existing Rust toolchains to build
and run the storage implementation against temporary data. Exercise the
APIs through the app or CLI as they become available. This is part of
making storage work, not a separate automated spike or test suite. Read the
versioned Rust API, not a local note's line number. Verify independent
migration of equal rows, mergeable quest/day maps, description-child
conflicts, unchanged writes, reverse-order update import, restart after
snapshot export, frontier diff and history checkout. Use temporary data
only. History must include a value that lost a concurrent conflict, also
after a full snapshot and restart; earlier visible states alone do not
prove D6. The acceptance scenarios below define the expected results;
record real command output in the pull request. Stop and resolve a library
mismatch before changing app data. Recovery of the old spike is optional.

Files (ADR "Data model", "Files"): `<data dir>/spaces/<space-id>/snapshot.bin`
and `<data dir>/spaces/<space-id>/updates/<peer-id>-<n>.bin`. `<data dir>` is
the parent of the resolved database path in both app and CLI, including
`FINI_DB_PATH` (`services/db.service.rs:287-300`,
`services/cli.service.rs:650-658`). Without an override, the app uses
`app_data_dir`. Each independent database needs its own parent directory:
update `temp_db_path` (`services/db.service.rs:304-310`) and its callers
and cleanup so each test owns one folder with its database and space files.
Distinct database filenames in one shared temporary folder are not enough.
The ADR file name still works with a random peer id for each start:
`<peer-id>` is `LoroDoc::peer_id()` of the doc that wrote the file, so two
processes never write to the same name, and `<n>` counts the files of that
peer id from 1. One process has a different peer id in each space doc.

Loading and writing, as the Loro docs show (`notes/persistence.mdx:20-35`):
- Open: for each space folder, `LoroDoc::new()`, `import` of the snapshot,
  `import_batch` of the update files (spike `main.rs:746`). The doc keeps
  the random peer id that `LoroDoc::new()` gave it. A reader can overlap
  app compaction: read snapshot bytes, list and read the complete update
  files, then read the snapshot again. If it changed or a listed file went
  away, retry from the snapshot. This also covers a snapshot replaced
  before the first update listing; a filename comparison alone does not.
  Keep the original bytes of files with pending dependency updates even
  when the selected quest state has not changed. The pending-data checks
  below use those bytes; a cache comparison is not proof of persistence.
- Write: within one in-process critical section for the space, read
  `oplog_vv()`, change the doc, `commit()`, then
  `export(ExportMode::updates(&vv_before))` (spike `main.rs:267`). Write the
  bytes under a temporary name in the same folder, flush to disk with
  `File::sync_all` and rename it into place (D11). Flush the parent directory
  where required for durable rename. Publish no event and give no successful
  result before durable persistence. On failure, return the error and
  reload the doc and cache from durable files before the next operation;
  an in-memory commit alone is not a saved edit. This does not lock a CLI
  process or reuse its peer id. The same coordination covers imports,
  cache publication and snapshot export; a clone is not an independent doc.
- Snapshot (only the app, D11): `export(ExportMode::Snapshot)` (D7: no
  shallow snapshot) to a temporary file in the space folder, `sync_all` it and
  atomically replace `snapshot.bin`. Keep the old snapshot on failure.
  Only then remove the exact update files whose operations are integrated
  into that snapshot. Keep files created after the captured list. If any
  received operations still wait for dependencies, keep the update files;
  a normal snapshot excludes those operations (Loro persistence docs).
  On platforms that require a directory flush for durable rename, flush
  it before deleting updates. It is the `SpaceDocDataSource` port method
  `export_snapshot_file` (owner decision, A13). When it runs: for each
  space at app start in `lib.rs` setup, and in the 1 s compare of step 7
  when the space has 500 or more update files (`>= 500`; y-indexeddb
  `PREFERRED_TRIM_SIZE = 500`, which trims at `>=`; Loro: "after a certain
  number of edits", `notes/persistence.mdx:8`).

Repository architecture (owner decision): composition, as Atuin (a common
`Sqlite { pool }` that Atuin's structs hold, `crates/atuin-common/src/db/sqlite/mod.rs:64-69`)
and SeaORM (`DatabaseConnection`, a pool that is cheap to clone,
`src/database/db_connection.rs:29-31`), and the data layer of the Android
guide to app architecture (repositories hold data sources given by
dependency injection, `NewsLocalDataSource`).
- Ports and adapters, the repositories only (owner decision; the ports are
  data-source traits, as the `Transport` port of ADR 0001,
  `docs/adr/0001-transport-neutral-peer-protocol.md:29-37`). Names (A26,
  owner decision): `SpaceDocDataSource` / `LoroSpaceDocDataSource` and
  `DbDataSource` / `DieselDbDataSource`. Files (A27, owner decision), in
  `repositories/`: `space-doc.data-source.rs`,
  `loro-space-doc.data-source.rs`, `db.data-source.rs`,
  `diesel-db.data-source.rs`.
  - `SpaceDocDataSource`, the port of the synced docs: load, commit, the
    export and import of updates and of snapshots, the version vector, the
    1 s check of `updates/` (step 7), and the cached reads of the quests and
    day marks of a space (A5, below). Its adapter
    `LoroSpaceDocDataSource` holds the
    loaded docs and the space files (a `LoroDoc` clone is a reference to the
    same doc, loro `crates/loro/src/lib.rs:142-146`), and it is the only
    place that knows Loro files. No new service (A1).
  - `DbDataSource`, the port of the device SQL data: one connection for one
    call, and the SQLite transaction (`write_transaction`,
    `services/db.service.rs:79-101`). Its adapter `DieselDbDataSource` holds the
    pool (`DbPool`, which is
    `Clone`, `services/db.service.rs:25-26`), and it is the only place that
    knows SQLite connections.
  - To replace Loro or Diesel later is a new adapter; the repositories do
    not change.
  - No test adapter. The tests use the real adapters on a temporary data
    folder, as Fini tests do today (`DbPool::open_for_test`,
    `services/db.service.rs:36-40`; `temp_db_path`, `:304`).
- The concrete repositories are structs that hold the ports they need as
  fields (`Arc<dyn SpaceDocDataSource>`, `Arc<dyn DbDataSource>`):
  `QuestRepository` holds both (`DbDataSource` for the device rows:
  `focus_history`, and the reminder rows that it removes); `SpaceRepository`
  holds both (the space docs and the `spaces` rows); `ReminderRepository`,
  `DeviceRepository`, `ChannelRepository` and `SpaceMappingRepository` hold
  `DbDataSource`. Each repository has its own constructor that takes its
  data sources.
- The adapters and the repositories are made once in the composition roots,
  after `DbPool::open` has run all migrations, the data migration of the
  import among them (below): `lib.rs` setup (`lib.rs:389-395`) and `CliContext::new`
  (`cli.service.rs:659`). They load the space docs that the migration wrote.
- Services get them by constructor injection (A3;
  `docs/architecture/code-design.md:66-69`), as they get `pool` today
  (`lib.rs:451-460`). Commands get them as Tauri managed state
  (`app.manage`, `State<…>`; Tauri's docs: managed state needs no `Arc` and
  must be `Send + Sync`). The CLI keeps them in `CliContext` next to `pool`
  (`cli.service.rs:641-645`).
- The write order of "Data ownership" (Loro first, then one SQLite
  transaction) is a method of the concrete repository that uses both ports.
- This replaces the rule of `docs/db.md` "Do not keep a connection in a
  struct field" (`:68-69`): `DieselDbDataSource` holds the pool, not a
  connection.
- #207's `Repository` trait (`repositories/mod.rs:26-31`, `fn new(conn)`)
  is removed (owner decision), with its `use` lines in the repository
  files and their callers.
- Replace the binding trait requirements in `docs/code-style.md:101-103`
  and `docs/architecture/code-design.md:56-61` with the approved composition
  and data-source rules. Removing only the lint reference would leave the
  old architecture required by those documents.
- `docs/db.md` changes in this step: "The parts" (`:6-31`) describes the
  pool, the two data sources and their adapters, and the constructor of
  each repository; the section "The Repository trait" (`:33-61`) goes; rules
  1-2 (`:65-69`) say that `DieselDbDataSource` takes one connection for one
  call.

Conversion of `Quest` (`models/quest.rs:124-164`) and `QuestOccurrence`
(`models/quest_occurrence.rs:20-37`) to and from a `LoroMap` (owner
decision, A4): Loro's own API, field by field, in the pattern of the
Automerge crate `autosurgeon` (`Hydrate` reads one field, `Reconcile` writes
one field). No serde round trip here. The models know nothing about Loro:
no `loro` import in `models/`, and no Loro type in a model, a service, a
command or the frontend. The read and the write are four private helpers of
`LoroSpaceDocDataSource`, in `repositories/loro-space-doc.data-source.rs`,
as the rule of step 1 for `docs/architecture/code-design.md` says (owner
decision, A4): `read_quest`, `write_quest`, `read_occurrence`,
`write_occurrence` (step 1: a private repository helper may use `read` and
`write`; STE READ, WRITE).
- Read: each field with a typed `LoroMap::get` for its key, into the field
  of `Quest` or `QuestOccurrence`. A missing key or `LoroValue::Null` is
  `None` for an `Option` field.
- Write: each field with `LoroMap::insert`. An insert of an equal value is
  no edit (the `insert` doc in loro `crates/loro/src/lib.rs`), so a write of
  all fields records only the fields that changed, and D5 keeps a concurrent
  edit of another field. An `Option` that is `None` is written as
  `LoroValue::Null`.
- `energy` and `priority` are written in their existing string form, the one
  that serde uses for them today (`energy_name`, `priority_name`,
  `parse_energy_name`, `parse_priority_name`, `models/quest.rs:19-45`;
  `:130-141`). `status` stays its string.
- `description` is a child `LoroText`: made once with `insert_container`,
  then written with `LoroText::update`.
- The quest map and the day map come from `ensure_mergeable_map` (layout
  below); the write gets that map.

Layout from ADR "A space doc":
- root map `quests`: `ensure_mergeable_map(quest_id)` (spike `main.rs:833`),
  the fields of ADR "Today's fields"; `description` is
  `insert_container("description", LoroText::new())` once (spike
  `main.rs:1032`), then `LoroText::update` for each edit (Loro API; not in the
  spike); `repeat_rule` is the JSON text that `RepeatRule::parse` reads
  (`models/quest.rs:393`), as one value (D9).
- root map `occurrences`: `ensure_mergeable_map("<quest_id>/<YYYY-MM-DD>")`
  (D9; date from `period_key_of`, `models/quest.rs:519`), only the set fields.
- root map `meta`: `name`, `created_at`.

The quest cache of each space (owner decision, A5): a private field of
`LoroSpaceDocDataSource`, a map from the space id to the `Quest` and
`QuestOccurrence` values of that space, built again in full from its doc
after each commit or import of that space (the `autosurgeon` pattern: a full
hydrate; ADR measured 45 ms for 10 000 quests). The port
`SpaceDocDataSource` gives the cached reads: the quests and day marks of a
space, and one quest by id (method names: A23). The repositories read
quests through the port, not by walking Loro docs. No new type and no new
name.

`Quest` model (`models/quest.rs:124-164`):
- add `deleted_at: Option<String>` (D4).
- `checklist_base` goes (ADR "Today's fields").
- `is_checklist` is computed from the text (ADR "Today's fields").
- `focus_enter_count` stays 0 and is not stored: nothing writes it (the count
  is off, `repositories/quest.repository.rs:1657-1680`,
  `services/reconciler.service.rs:56-63`) and the frontend does not read it.
  No new table.

`QuestRepository` (`repositories/quest.repository.rs`): the signatures stay;
the bodies read quests through the cached reads of `SpaceDocDataSource`
(A5) and write through the same port (the repository architecture above).
The names that this
changes and that break the naming rules are renamed: owner list
(`load_for_spaces` `:39` → `list`, below) and A19 for the
others. The methods: `load_all` `:32`, `load_for_spaces` `:39`, `get` `:73`,
`load_quest_and_space` `:81`, `get_active` `:91`, `occurrences` `:104`,
`all_occurrences` `:114`, `find_occurrence` `:125`, `save_occurrence` `:139`,
`delete_occurrence` `:154`, `count_completed_occurrences` `:161`,
`move_quests_between_spaces` `:267`, `insert` `:326`, `write_fields` `:351`,
`write_patch` `:377`, `check_placement` `:480`, `move_quest` `:497`, `all`
`:591`, `active_quests` `:611`, `focus` `:623`, `resolved` `:660`,
`reminder_occurrence` `:671`, `missed_reminder_occurrence` `:695`,
`is_repeating` `:712`, `create` `:728`, `complete` `:747`, `abandon` `:762`,
`update` `:781`, `complete_through_today` `:1086`, and the private
`close_occurrence` `:956`, `reopen_occurrence` `:988`, `stop_repeat` `:1024`.
- One `list` (owner decision, A6): `QuestRepository::list(input:
  ListQuestsInput) -> Vec<Quest>`, with `ListQuestsInput { filter:
  QuestFilter, order_by: QuestOrder, page: Option<Page> }` (AIP-132, AIP-158,
  AIP-160; Spring Data `Specification` and `Pageable`; SeaORM `Condition`;
  the name form of `CreateQuestInput`, `models/quest.rs:166-167`).
  - `QuestFilter` holds the conditions: the space ids, the status, the
    deleted condition (`Exclude`, `Only`, `Include`; step 1), and a text
    search. A35 adds optional `quest_ids` for the frontend's affected-quest
    read, using the same filtering pattern as `space_ids`.
    `page` stays `None` for every caller now; no paging is built
    until a caller needs it.
  - The rows are the ones of today's `all` (`:588-607`): a one-time quest as
    stored, a repeating quest as its oldest open day (when it is active) and
    each closed day.
  - `ListQuestsInput`, `QuestFilter`, `QuestOrder` and the enum `Deleted`
    (`Exclude`, `Only`, `Include`; `QuestFilter { deleted: Deleted::Only }`)
    go next to `CreateQuestInput` in `models/quest.rs` (owner decision,
    A30). `Page { page_size, page_token }`, as AIP-158, goes in the new file
    `models/page.rs` (approved new file), shared by all lists;
    `models/mod.rs` declares it, as it declares the other model files.
  - This one `list` replaces: `load_all` (`:32`), `load_for_spaces` (`:39`),
    `all` (`:591`) and `active_quests` (`:611`). The private `rank_list`
    (`:466`) reads through it.
  - These stay, because a filter does not give them: `get` (`:73`, one quest
    by id, an error when it is not there); `load_quest_and_space` (`:81`, the
    quest with its space); `get_active` (`:91`, one quest by id when it is
    active); `focus` (`:623`, one quest by the Focus rules); `resolved`
    (`:660`, one quest as the UI shows it); `occurrences`,
    `all_occurrences`, `find_occurrence`, `count_completed_occurrences`
    (`:104-161`, the day marks); `reminder_occurrence`,
    `missed_reminder_occurrence` (`:671`, `:695`); `is_repeating` (`:712`).
    Their new names: A19.
- `set_focus` `:719` and `record_focus_history` keep `focus_history` in
  SQLite (D13).
- Move between spaces (D2): the move of quests between spaces (old
  `move_quests_between_spaces`) creates the quest and copies all its day
  marks to the destination durably before soft-deleting the source copy.
  The quest id does not change, so
  its reminder and `focus_history` rows stay; no old key fired on a move
  (today the move only sets `quests.space_id`).
  Ordinary id-based reads prefer the live destination to the deleted
  source. Purging that source copy or deleting its space must not delete
  device rows while any copy of that id remains. A doc import compares
  the id's effective state across the loaded spaces for events; an old
  source tombstone cannot cancel a live destination's reminders or remove
  its UI rows. Multiple live copies after simultaneous moves, source
  restoration or a stop between writes use A34's automatic selection:
  prefer a live copy; among copies with the same live/deleted state, choose
  the bytewise-smallest `space_id`. This ordering is an agent technical
  choice under the owner's delegation, not the owner's exact wording or
  a guarantee that the later move wins. Keep unselected values.
  Select one copy per quest id across all loaded spaces before applying
  space, deleted, status, text or quest-id filters. Read day marks and
  field history from that selected copy. Do not select by map iteration
  order or assume Loro merges independent docs into one quest.
  An interrupted move may leave two live copies. Apply this read rule
  without an automatic repair write. There is no cross-space transaction
  and no guarantee that an interrupted operation's destination is selected.
- Removed (D8, R4): `sync_upsert_quest` `:1165`, `sync_upsert_occurrence`
  `:1182`, `emit_missing_sync_events` `:1189`, `sync_merge_occurrence_checklist`
  `:1226`, `sync_merge_quest_checklist` `:1268`, the checklist item methods
  `:1402-1590`, `set_checklist_description` `:174`, and the `external_quest`
  methods `:208-279` that only `space-sync/apply.rs` uses.

`SpaceRepository` (`repositories/space.repository.rs`): the `spaces` table
stays as the local list of spaces and their `item_order` (user decision: the
order is local). The name is in the space doc `meta` (D14). No new table.
- `list` `:19`: rows and order from the table, names from `meta`.
- A retained local row with an absent space folder is the interrupted
  delete described in step 5, not a new empty doc. During that space read,
  finish stopping its mappings and removing its local row in one SQLite
  transaction; remaining quest-owned rows use the existing lazy cleanup.
  Return no space for it. Other I/O errors are errors, not deletion. There
  is no new scan or repair task.
- `create` `:27`: the row and `meta`.
- `update` `:35`: `name` to `meta`, `item_order` to the row.
- After a changed name is durable, its command publishes
  `SpaceUpdated { space_id }` (A33), not a full-list invalidation. The
  repository still publishes nothing. An unchanged write emits nothing.
- `delete` `:47`: step 5.

Code that reads `quests` or `spaces` with SQL outside the repositories moves
to repository calls: `services/reconciler.service.rs:85-116` and
`active_quests_without_reminder`, `services/notification.service.rs`,
`services/cli.service.rs`, `services/backup.service.rs`. The SQL reads of
`queue_summary` (`services/space-sync.service.rs:1584-1627`) go in step 6
(A14).

Commands (`commands/quest.commands.rs`, `commands/space.commands.rs`):
- They get the repositories by dependency injection (A3; the repository
  architecture above).
- Remove the `OutboxRepository` calls (`quest.commands.rs:45`, `:96`, `:163`,
  `:203-210`, `:235`) and the `write_transaction` that only wrapped them.
- They publish the quest events of step 3 after the write (`docs/db.md`
  rule 7). A repository publishes nothing.
- A write to a space doc and a SQLite write cannot be in one transaction.
  Where an operation does both (`update_quest` with `record_focus_history`,
  `:141-143`), the repository operation writes Loro first (commit, then the
  update file), then the device rows in one SQLite `write_transaction`
  (owner decision, "Data ownership" of step 1).
- Checklist commands `:247-358` are removed (D8).
- The command names that this step changes: A19 (Tauri form
  `<service>_<verb>[_<noun>]`, step 1).

Import of the old tables (ADR "Migration" step 2):
- A data migration written in Rust (owner decision, A9), in place of the
  empty marker. Sources for the practice: Django `RunPython` data
  migrations, Flyway Java-based migrations, Rails data migrations.
  - Diesel 2.3 (Fini pins `diesel` 2.3.14 and `diesel_migrations` 2.3.1,
    `Cargo.lock`) has the traits for it: `diesel::migration::Migration`
    (`run`, `revert`, `metadata`, `name`) and
    `diesel::migration::MigrationSource` (`migrations()` gives a
    `Vec<Box<dyn Migration<DB>>>`); `MigrationHarness::run_pending_migrations`
    takes any `S: MigrationSource<DB>` (docs.rs `diesel` 2.3.14 and
    `diesel_migrations` 2.3.1). The docs do not show an implementation
    by user code; the traits are public and dyn compatible.
  - One struct implements `Migration<Sqlite>`: `run` reads `spaces`,
    `quests`, `quest_occurrences` with Diesel, read-only, and writes the
    space docs; `revert` does nothing and returns `Ok(())`, as the
    `down.sql` of Fini's irreversible migrations (`SELECT 1;`,
    `migrations/00000000000029_reminder_moment_computed/down.sql:1-3`;
    `docs/db.md:147`). Its version comes after the migration of step 2.
  - A migration source gives the embedded SQL migrations (`MIGRATIONS`,
    `services/db.service.rs:12`) and this migration, in the order of their
    versions.
  - Where the code is: not in `src-tauri/migrations/` (the SQL folders that
    `embed_migrations!("migrations")` reads, `:12`), but in the folder of the
    db service, `src-tauri/src/services/db/`, next to `migrations-tests.rs`
    (`docs/naming.md:181-184`: the files in the folder of one service keep
    their names). Owner decision, A9: the file
    `src-tauri/src/services/db/space-docs-import.rs`, the struct
    `SpaceDocsImport`, the version and name `00000000000032_space_docs_import`,
    and the migration source `Migrations` (it holds `MIGRATIONS` and
    `SpaceDocsImport`).
- What stays of the start: it runs in order with the SQL migrations, so
  there is no second stage and no stop before a marker. `DbPool::open`
  keeps one migration-source call at `services/db.service.rs:237`, now
  inside the outer `IMMEDIATE` transaction below, with the new source in
  place of `MIGRATIONS`. `ensure_database_schema_is_supported` (`:255-274`)
  and `embedded_migration_versions` (`:276-285`) read the versions of the
  new source, so that an applied data migration is not "unknown". The
  constant and the `DbPool` method of A22 are not needed. `docs/db.md:111-113`
  ("The migrations run once, before the pool is shared") stays true.
  It replaces `emit_missing_sync_events` (`lib.rs:461-464`).
- App and CLI can open the same old database together. Obtain SQLite write
  access with one outer `IMMEDIATE` transaction, using the existing pattern
  and busy timeout (`services/db.service.rs:74-99`), before checking pending
  versions and running the combined SQL/Rust migration source. Check again
  under that access: only a
  process that still finds migration 32 pending can reset `spaces/`.
  Keep this access through the durable file writes and migration-version
  commit. A waiting process then sees it as applied and does not reset
  the now-live docs. This is startup coordination, not a CLI peer-id lock.
- The data folder: `run` gets the path of `fini.db` (`DbPool::open`,
  `:32`); `<data dir>` is its folder (step 4, "Files").
- A stop during the run: Diesel records the version only after `run`
  returns (`MigrationHarness::run_migration` "should call `Migration::run`
  internally" and then record the version, docs.rs `diesel_migrations`
  2.3.1), so the migration stays pending and runs again at the next start.
  While this process holds startup write access and still finds the
  migration pending, no current-version process has opened repositories
  for that database. So `run` starts
  by removing `<data dir>/spaces/` if it exists, then writes all space docs
  again from the old tables (owner decision, A8). A stop leaves the
  migration pending, and the next start does the same again. The run reads
  the old tables only, so a second run gives the same data. No temporary
  folder.
- The write: each quest and day mark as in the conversion above; the
  description gets each `<!--k=…-->` token removed (format of
  `models/checklist.rs` `serialize` `:58`) and keeps `- [ ]` and `- [x]`
  lines (D8); then `export(ExportMode::Snapshot)` for each space. Publish
  and flush every snapshot durably before returning success: SQLite must
  not commit the migration version while a snapshot is only in memory or
  buffered for a later write. It
  writes with Loro directly, in its own code that does not change later,
  and does not use `LoroSpaceDocDataSource` (owner decision; Django tells
  data migrations to use the historical model from `apps.get_model()`, not
  the current model, "Data Migrations", Django docs; the Rails guides warn
  against current models in migrations). Its field-by-field write is a
  copy of the write of A4, fixed at this version.
- The migration does not change the old tables; they stay unused for one
  release, only for the follow-up drop and for old backups (owner
  decision; the drop: section 11).
- The reader of the old tables and its private row types move with the
  migration, into its file: `load_backup_spaces`, `load_backup_quests`,
  `load_backup_occurrences` (`services/backup.service.rs:810-830`). The
  import of an old backup archive uses the same reader (names: A24).
  `migrate_backup_schema` (`:656`) stays in the backup service.
  `Quest` (`models/quest.rs:121-123`) and `QuestOccurrence`
  (`models/quest_occurrence.rs:17`) lose `Queryable, Selectable`, and the
  private row types take them (step 1, `code-design.md` rule).
  `CreateQuestInput` loses `Insertable` (`models/quest.rs:166-167`) and
  `UpdateQuestInput` loses `AsChangeset` (`:283-284`): only writes to
  `quests` used them, and this step stops those writes.

Backup (`services/backup.service.rs`):
- Export: `write_zip` (`:736-758`) writes the manifest and the SQLite file
  today. Add one snapshot entry for each selected space (user decision). The
  bytes come from a `SpaceRepository` method that runs
  `export(ExportMode::Snapshot)`; the backup service sees only bytes
  (method name: A23). Owner decision, A10: each entry is
  `spaces/<space-id>/snapshot.bin`, with a constant
  `SNAPSHOT_NAME = "snapshot.bin"` next to `MANIFEST_NAME` and
  `BACKUP_DB_NAME` (`:24-25`), and the manifest `version`
  (`BackupManifest.version`, `:34`) is raised by one, so that the import
  tells a new archive from an old one.
- Import (`apply_import` `:417`): read new-archive snapshots into isolated
  docs through the repository boundary (A23). Preserve the existing space
  mappings and each `local` or `backup` conflict choice
  (`backup.service.rs:428-495`), including CLI `--force` (`:530-562`).
  Write selected values through the current repositories as new edits
  (D14). Do not merge an archive directly into a live doc: merging an older
  snapshot cannot express the user's choice to use its older field value,
  and its space id can differ from the selected destination.
  An old archive uses the historical SQL reader, then the same mapping,
  conflict and current-write path.
- Route manifest validation (`:726-733`), extraction (`:760-807`),
  inspection, counts and preflight (`:355-409`) by archive version:
  version 3 uses its two historical entries; version 4 uses the manifest,
  archive SQLite file and exactly the selected snapshot entries declared
  by the manifest. Reject missing, duplicate, undeclared and unsafe paths.
  Keep old-archive schema normalization on the extracted archive connection
  (`migrate_backup_schema`, `:656`); never open it through `DbPool::open`
  or run the destructive space-docs migration on it.
- Export only the selected spaces. Read quest data and counts from their
  current docs, not the retained old SQL quest rows. Build the archive
  SQLite file for the selected local data; do not copy the whole live
  database and its stale quest tables. Keep manifest counts consistent
  with the snapshot contents.
- A snapshot excludes imports waiting for dependencies. If a selected doc
  still has such updates, fail the backup export rather than report a
  complete backup with their bytes missing. Keep the approved archive
  layout; do not silently add an update-file archive format.
- Remove the checklist activity parts (`:693-708`, `:832-853`).

Removed: `models/checklist_activity.rs`; `models/checklist.rs` keeps `parse`,
`counts`, `reset_unchecked` without item ids, and loses `merge_3way` `:148`,
`new_item_id` `:24` and the item edit functions `:92-146`.

Docs: the `docs/db.md` changes of the repository architecture above, and
rule 6 (`:91-93`, the sync outbox rows), which links to "Data ownership"
in its place.

Manual acceptance scenarios (behavior from ADR "Test strategy"):
convergence of two and three space docs with
random edits, rule changes and day marks (equal `get_deep_value()`, a second
exchange sends nothing); the import of the same rows on two devices gives no
duplicate quest, mark, line or rule; each field of `Quest` and
`QuestOccurrence` reads back as it was written, with `None` as null; a
write of an unchanged quest leaves `oplog_vv()` as it was; the data
migration runs in order after the step 2 migration and is recorded in
`__diesel_schema_migrations`; a second start does not run it; a stop
during `run` leaves a partial `spaces/` and the migration pending, and the
next start removes the partial `spaces/`, runs it again and records it;
the same recovery holds after the last snapshot is flushed but before
the outer transaction commits the migration version;
`ensure_database_schema_is_supported` accepts a
database where the data migration ran; a new, empty database runs it for
its built-in spaces once (pattern of `services/db/migrations-tests.rs`);
after the import the old
tables are unchanged (rows and schema); `list` gives the same rows
as today's `all` for the default filter, and each condition of
`QuestFilter` (space ids, quest ids, status, deleted, text) narrows them;
repository reads and writes work on a temporary data folder, with the
existing `quest.repository.rs` tests as references for later automation;
backup round trip;
old archive import; a failed update-file write followed by another edit
loses neither a saved edit nor the correct starting vector; a CLI load
overlapping snapshot replacement/removal retries to a complete state;
pending out-of-order imports survive snapshot, file cleanup and restart;
simultaneous app/CLI first opens run the data migration once; independent
test databases cannot delete each other's space files; old and new archive
validation, selected-space export, mappings and each conflict choice work,
including an explicit choice of an older backup value; pending dependency
updates cause an incomplete backup export to fail, not report success.

## 7. Step 5 - Soft delete, restore, purge, field history, space delete

`QuestRepository`:
- `delete` `:437` sets `deleted_at` (D4). `list` leaves out deleted quests,
  unless its filter asks for them: `deleted: Only` for "Recently deleted",
  `deleted: Include` for both (step 1; AIP-160).
- The reminder rows, the `focus_history` rows and the day marks of a
  soft-deleted quest stay until the purge (user decision).
  - At the soft delete, capture the reminders and compare the selected
    states before and after (the rule below). Publish `QuestDeleted` only
    when the selected identity changes from live to deleted. If another
    live copy becomes selected, publish `QuestUpdated` for its changed
    state and schedule against it. An unchanged selected state gives no
    quest event. The `QuestDeleted` handler
    (`services/reminder.service.rs:288-299`) cancels each
    scheduled notification and in-process timer (`cancel_scheduled`,
    `:122-127`) and removes each snooze row (`cancel_snooze_with_conn`,
    `services/notification.service.rs:642-648`). No alarm fires for a
    deleted selected identity.
  - Public eligibility reads apply A34's selection first. When the
    selected identity is deleted or absent, `QuestRepository::get` gives
    an error. Neither `schedule_reminders` (`reminder.service.rs:314-325`)
    nor `reconciler::run` (`services/reconciler.service.rs:24-30`, `:70-82`)
    fires or schedules its reminders. When a live copy survives, read and
    schedule against that selected copy instead. A source tombstone
    alone does not make `get` fail.
- Device rows whose quest is not in Loro (owner decision, "Data ownership"
  of step 1; for example after a stop between the Loro write and the SQLite
  transaction): they stay, and nothing shows or schedules them, because
  device data is read only through a quest that exists in Loro. The code
  that next reads the device data of one quest and finds no key for that
  quest id in any space doc (a soft-deleted quest is still a key) deletes
  those rows in the same call: `schedule_reminders` (step 3) with
  `ReminderRepository::delete_quest_reminders`, the past-due reminders of
  `reconciler::run` (`services/reconciler.service.rs:85-116`, an existing
  job) with the same method, and the reads of `focus_history` in
  `QuestRepository` (`focus`, `:623`; `last_set_focus_at`, `:645`) with
  `QuestRepository::delete_focus_history(quest_id)`. No scan and no repair
  job.
- `restore` (D4; step 1): clears `deleted_at`. The restore command (A6)
  uses the selected-state comparison below. Publish `QuestRestored` for
  an effective deleted-to-live transition, `QuestUpdated` for other changed
  selected state, and no quest event for unchanged selected state.
  `receive_events` calls `schedule_reminders` (step 3) against the selected
  quest; the command has no loop of its own. A restore from a peer or CLI
  uses the same comparison and subscriber path.
- `purge` (owner decision, step 1): removes for good each quest whose
  `deleted_at` is more than 30 days ago (user decision; written as
  `chrono::Duration::days(30)`, as `cleanup_old_tombstones`,
  `services/space-sync/apply.rs:279-281`). In the repository, as the old
  keys did: `ReminderRepository::delete_quest_reminders`,
  `QuestRepository::delete_focus_history(quest_id)` (A6), and the keys
  `"<quest_id>/<YYYY-MM-DD>"` of the `occurrences` map with the quest key.
  Loro first (the keys, commit, update file), then the device rows in one
  SQLite `write_transaction` ("Data ownership" of step 1). It is a synced
  edit. It runs at app start in `lib.rs` setup, after the event bus is made
  (`lib.rs:450`), as the snapshot of step 4 does; no new timer, and
  `reconciler::run` gets no new job. Removing a stored copy removes its
  day marks, but shared device rows are deleted only when no copy of that
  id remains, including no deleted copy. The setup publishes events from
  the selected states before and after, not an unconditional purge event
  for removal of one copy.
- For an affected quest id, compare selected domain state and day marks
  before and after the operation. Publish `QuestPurged` only when a purge
  leaves no copy. A live-to-deleted change gives `QuestDeleted`; a
  deleted-to-live change gives `QuestRestored`. A changed selected copy
  with unchanged live/deleted state gives `QuestUpdated`; unchanged
  selected state gives no quest event. A new selected identity gives
  `QuestCreated`. The local space-removal case below keeps its existing
  `QuestDeleted` meaning when the quest leaves this device. These rules
  also govern peer and CLI imports; a removed unselected source cannot
  cancel a live destination's reminders.
- Field history (D6): a list of up to 10 earlier values of one field from
  Loro's history (checkout or diff). The person picks one value, and the app
  writes it with `update`, as a new edit (owner decision: not a restore).
  `QuestRepository` reads the history through `SpaceDocDataSource`, which
  gives each value as a `Quest` of that earlier version (read with the
  private `read_quest` of `LoroSpaceDocDataSource`, A4), so the command and
  the frontend see no Loro type. Use an independent historical doc view,
  not checkout of the live doc or its shared clone. Reading history must
  change no live cache, vector or file. Include a concurrent losing value,
  not just values that were once visible at the current tip. Prove this
  in the early resolved-Loro check of step 4, including snapshot and
  restart. If the library cannot give it, stop and resolve the design;
  do not add a custom history store. Names: A6.
- Names (owner decision, A6): `QuestRepository::restore`, `purge`,
  `list_history(quest_id, field)`, `delete_focus_history(quest_id)`; Tauri
  commands `quest_restore`, `quest_list_history`, and `quest_list`, which
  takes `ListQuestsInput` (step 4); the "Recently deleted" screen calls
  `quest_list` with `deleted: Only`.

`SpaceRepository::delete` `:47` (user decision: a local delete of the space
with its quests). Today the foreign key moves the quests of the space to
Personal (`ON DELETE SET DEFAULT`, `migrations/00000000000028_quest_occurrences/up.sql:126`);
this stops. `SpaceRepository::delete` does these steps, Loro first and then
the device rows in one `write_transaction` ("Data ownership" of step 1;
`docs/db.md` rule 4), and gives back the reminders of each removed quest:
1. Read every stored quest key through
   `SpaceDocDataSource::list_quests(space_id)`, including deleted keys.
   Do not enumerate through the UI list: one repeating quest can have
   several displayed days or none (`quest.repository.rs:591-606`).
   Deduplicate quest ids, capture their selected states, and read their
   reminders with `ReminderRepository::list(quest_id)` (`:78`).
2. Remove the folder `spaces/<id>/` and its doc from the loaded docs.
Then, in one `write_transaction`:
3. For each quest id with no remaining copy, remove its reminder rows with
   `ReminderRepository::delete_quest_reminders` (`reminder.repository.rs:71`),
   as the old key did (`migrations/00000000000009_reminders/up.sql:3`).
4. For those same quest ids, remove the `focus_history` rows with
   `QuestRepository::delete_focus_history(quest_id)` (A6), as the old key
   did (`migrations/00000000000012_focus_history_as_source_of_truth/up.sql:36`).
5. Stop each mapping of the space with `SpaceMappingRepository::stop`
   (`space-mapping.repository.rs:88`) for each peer of `space_peers`
   (`:197`). The rows stay with `end_of_sync_at`, so the next session sends
   the existing `PeerFrame::SpaceSyncEnd` (step 6). The old key
   (`migrations/00000000000010_sync_and_focus/up.sql:16`) removed these rows,
   and the peer was never told; step 2 removed that key.
6. Remove the `spaces` row.
A stop between item 2 and the transaction leaves device rows whose quests
are not in Loro; they are removed by the lazy cleanup ("Data ownership").
The next local space read also completes the stopped mappings and removes
the retained space row, as specified in step 4. In items 1, 3 and 4 and
the events below, keep shared device rows while any copy remains, including
a soft-deleted copy. Compare each id's selected state before and after to
determine events and notification changes. A deleted survivor keeps its
rows but has no eligible notification target; a live survivor keeps its
eligible reminders. Removing one source does not delete the whole identity.

The space delete command (`commands/space.commands.rs:38-41`; name in A19)
then publishes, in the pattern of the quest delete command
(`commands/quest.commands.rs:194-219`), the selected-state events above and
`SpaceDataChanged`. When no copy remains after this local space removal,
publish `QuestDeleted { quest_id, reminders }`; the captured reminders stay
private to Rust as in step 3. Do not emit it for every stored copy removed.
The existing handler
(`reminder.service.rs:288-299`) cancels each scheduled notification and
removes each snooze row (`cancel_snooze_with_conn`,
`notification.service.rs:642-648`); `notification_snoozes` has no foreign key
(`migrations/00000000000016_notification_snoozes/up.sql:1-5`), so nothing
changes for it. The CLI `SpaceCommand::Delete` (`cli.service.rs:1272`) calls
the same `SpaceRepository::delete`; the app tells the peers at its next
session.

Manual acceptance scenarios: a reminder row and a `focus_history` row whose quest id is in no
space doc are not shown and not scheduled, and the next read of that quest
id deletes them; the rows of a soft-deleted quest are not deleted by this;
a stop after the Loro write and before the SQLite transaction (of an
update, a purge, a space delete) keeps durable Loro changes; orphan device
rows are neither shown nor scheduled. A still-existing quest is not an
orphan merely because its later SQL write failed. For a quest with one
copy, a soft delete cancels its notifications and snoozes and
keeps its reminder, `focus_history` and day-mark data; `list` leaves out the
quest, `list` with `deleted: Only` gives only it, and `deleted: Include`
gives it with the others; a restore of a quest with two
or more reminder rows, made here or imported from a peer, schedules a
notification again for each row whose moment is still to come; the purge removes the quest, its reminder rows,
`focus_history` rows and day marks after 30 days, and not before; device
rows stay if another copy of that quest id remains in any loaded space;
move then purge of the old copy, and move then deletion of its old space,
keep the destination, its day marks, reminders and focus history;
concurrent moves, a restored source copy and an interrupted move choose
one effective copy per id before all filters, regardless of load/import
order, restart or snapshot. Unselected values remain stored. A surviving
deleted copy keeps device rows but schedules nothing; removal of an
unchanged unselected source emits no quest event. Deleting a selected copy
while another live copy survives keeps `get` valid and schedules against
the survivor, with `QuestUpdated` rather than `QuestDeleted`. Restoring a
source emits `QuestRestored` only for an effective deleted-to-live change;
an unchanged selected state gives no quest event. The field history gives
the earlier values, and an `update` with one of them is a new
edit; a space delete removes the space folder, its quests, their reminder,
snooze and `focus_history` rows when no copy survives, publishes the
selected-state quest events,
moves no quest to Personal, and leaves the space and its quests on a second
device; the mapping rows of the space have `end_of_sync_at`; convergence with
soft deletes and restores (ADR "Test strategy").

## 8. Step 6 - SpaceSync by version vectors (`fini/sync/7`)

- `services/channel.service.rs:496`: `SYNC_ALPN = b"fini/sync/7"`; its comment
  gets the line for version 7.
- `PeerFrame` (`:805-859`): remove `SyncEvent`, `Ack`, `BootstrapStart`,
  `BootstrapEnd`; remove `SyncEventEnvelope` (`:702-733`). Add two frames
  (owner decision, A11), with serde renames in the style of the existing
  frames (`#[serde(rename = "space_mapping_update")]`, `:826-833`):
  ```rust
  #[serde(rename = "space_version_vector")]
  SpaceVersionVector { space_id: String, version_vector: String },
  #[serde(rename = "space_updates")]
  SpaceUpdates { space_id: String, updates: String },
  ```
  `version_vector` holds the bytes of `oplog_vv().encode()` and `updates`
  the bytes of `export(ExportMode::updates(&peer_vv))`, each as base64 in
  the JSON frame (`base64` is a dependency, `Cargo.toml:64`).
- SpaceSync sees no Loro type. `SpaceRepository` gives it bytes and plain
  Rust values, with four methods (names: A23):
  - the version vector of a space: `oplog_vv().encode()` (spike
    `main.rs:224`), as bytes;
  - the comparison of a peer's version vector with the space doc:
    `VersionVector::decode`, then Loro's partial order of the two vectors,
    given as `Option<std::cmp::Ordering>` (`None`: each side has edits that
    the other does not have);
  - the updates that a peer's version vector does not have:
    `export(ExportMode::updates(&peer_vv))` (spike `main.rs:267`), as bytes;
  - the import of a peer's updates: `import`, the bytes written as an update
    file, the quest cache of the space built again (A5), and the changed quests given back as pairs
    of `Quest` before and after (before `None` for a new quest). The changed
    quests come from `diff` of the doc frontiers before and after the import
    (Loro API, named in ADR D6; not in the spike, so check it in the `loro`
    1.x docs first).
    Also report whether `meta` changed; quest pairs cannot represent a
    name-only change. Interpret duplicate quest ids as in step 4 and A34.
- The exchange, as Loro's sync example (`notes/sync.mdx:56-57`, `:84-100`):
  - At the start of a session and on each trigger, send the version vector of
    each space of `SpaceMappingRepository::active` (`repositories/space-mapping.repository.rs:24`).
  - On a version vector of a space that `is_active` (`:64`): from the
    comparison, if this doc has edits that the vector does not have, send
    them; if the vector has edits that this doc does not have, send this
    doc's vector. When the two are equal, nothing is sent.
  - On updates of an active space: the import of `SpaceRepository`, then
    `record_synced(peer, space, utc_now())` (`:155`), then, from the pairs
    before and after, the selected-state quest events of step 5. Capture
    reminder cancellation data before removing any device rows; its Rust
    event field stays private as in step 3. A deleted source copy does not
    mean the selected identity is deleted, and removing one key is not
    `QuestPurged` while another copy remains. Step 7 uses the same rules.
    SpaceSync publishes them;
    the repository publishes nothing (`docs/db.md` rule 7).
  - `SpaceDataChanged` (a full read again of the space in the UI) by the
    kind of change, with no number (owner decision, A28): after a backup
    import (`services/backup.service.rs:417`, step 4) and after the first
    import of a space from a peer (this device had no edit of that space
    before the import). A28 currently allows only quest events on every
    later peer import. The owner's A33 decision adds
    `SpaceUpdated { space_id }` for a later import that changes `meta`,
    including a name-only import. It says which space changed, not what
    to show. A later quest-only import emits no space event. A first import
    still emits the existing `SpaceDataChanged`; do not also emit
    `SpaceUpdated` for that same initial read. Step 7 uses the same rules.
    Today `tick` publishes it for any applied change
    (`services/space-sync.service.rs:1290-1291`); this stops.
  - Frames of a space that is not active are ignored.
- Triggers (D3): a local edit already wakes SpaceSync (`receive_event`, old `on_event`,
  `space-sync.service.rs:409-413`). Owner decision, A12: the ADR's wait of
  about 2 s with no more edits is `EDIT_SETTLE` (2 s), and the comparison
  every 30 s while a session runs (in the `start_session` loop, old
  `run_session`, `:764-807`) is `COMPARE_INTERVAL` (30 s), two constants of
  `SpaceSyncService` next to `KEEPER_SETTLE` and `TICK_INTERVAL`
  (`:75-79`). The inbound frames go to `receive_frame` (old `handle_inbound`,
  `:831`), and one pass of sync is `compare` (old `tick`, `:1053`).
- A durable change in an unselected copy still changes that space's vector.
  The app caller uses the existing `SpaceSyncService::wake` path (`:292`)
  and publishes the queue change below even when the selected-state
  comparison produces no quest event. This covers commands and the CLI
  import task; peer imports already run in SpaceSync. Startup writes made
  before service creation are covered by the first session comparison.
  Repositories still publish no events. Keep peer-vector comparison
  separate from selected quest comparison: hidden values must reach peers.
- Mapping ends without a queue (user decision): today an end goes through
  `OutboxRepository::keep_in` (`:1355-1364`) and `send_kept_frames`
  (`:820-829`). Now, at the start of a session, send the existing
  `PeerFrame::SpaceSyncEnd { space_id, ended_at }` (`:832-833`) for each row
  of `SpaceMappingRepository::rows` (`:47`) with `end_of_sync_at`. The
  receiver uses the existing path (`compare`, old `tick`, `:1082-1099`,
  `SpaceMappingRepository::stop`) only when `ended_at` is later than its own
  `enabled_at`, so a new start of the mapping wins. `rows` also returns
  `enabled_at` for this.
- Removed: the outbox loop of `compare` (old `tick`) `:1101-1132`, the bootstrap loop
  `:1134-1148`, the apply loop and acks `:1150-1264`, `may_send`, `note_sent`,
  `sent_at` (`:1035-1049`, `:226`), `outbox_kept` (`:236-238`, `:328-332`),
  `EVENT_RESEND_COOLDOWN`, `MAX_EVENTS_PER_PEER_PER_TICK`, `BOOTSTRAP_RETRY`
  (`:84-91`), `incoming_sync_events`, `incoming_sync_acks` (`:205-206`),
  `IncomingSyncAck` (`:1726`), `apply::apply_sync_event` and its helpers,
  `cleanup_old_tombstones`, `models/sync.rs`, `repositories/outbox.repository.rs`
  and its lines in `repositories/mod.rs`, `SpaceMappingRepository::never_synced`
  and `set_last_synced` when nothing else calls them.
- `space-sync/apply.rs` keeps the mapping functions that `update_mappings`,
  `apply_remote_mappings` and `resolve_custom_space_mapping` call.
  `merge_local_space_into_remote_id` (`:535`) moves the quests with the
  quest move between spaces of step 4.
- `SpaceSyncStatus` (`:120-131`): the outbox, ack, seen and tombstone counts
  go.
- The sync queue of the Device page (ADR "Consequences", last line; owner
  decision, A14) shows ONLY a status, "Everything synced" or "Changes
  waiting", and the last sync time. No list of entries.
  - `SyncQueueSummary` (`:144-154`) keeps only these fields:
    `peer_device_id: String` (as today); `synced: bool` (the name of the
    existing computed value, `SyncQueueSection.vue:20`);
    `last_synced_at: Option<String>` (the name of
    `SpaceSyncStatus.last_synced_at`, `:123`), the newest `last_synced_at`
    of the active mappings of the pair (`record_synced`,
    `repositories/space-mapping.repository.rs:155`); and the field of the
    other sync version (A20, auto).
  - Removed in this step: `pending_count`, `entries`, `last_acked_at`,
    `SyncQueueEntry` (`:133-142`), `SYNC_QUEUE_ENTRY_LIMIT` (`:156-157`),
    and the body of `queue_summary` (`:1579-1634`: the outbox query, the
    per-entity titles read with SQL from `quests` and `spaces`, the
    `sync_acks` read).
  - `synced` is true when, for each active space of the pair
    (`SpaceMappingRepository::active`, `:24`), the last version vector that
    the peer sent compares equal with the space doc (`SpaceRepository`
    comparison, A23). A pair whose peer sent no vector since the app
    started is not synced. `SpaceSyncService` keeps the last vector of each
    peer and space in memory, in `Sessions` next to
    `incoming_space_sync_ends` (`:200-209`); name: A31 (auto).
  - `Event::SyncQueueChanged` (`models/event.rs:40-42`; today published
    only at `:1288`) is published when a peer's vector is kept and after
    each local commit or CLI import that changes an active space. The
    frontend reads the summary again (`src/stores/space-sync.store.ts:335-338`).
  - The frontend parts go in step 8.
- A paired device on another sync version (ADR "Migration" step 3: devices
  on the two versions do not connect). Owner decisions: it ships in this pull
  request (alpha, almost no users, so old builds need no notice); it blocks
  only the sync with that peer, never the app; it is one more case of the
  existing yellow status of the pair sync.
  - What the yellow status is today: the "Sync queue" section of the Device
    page (`src/components/settings/device/SyncQueueSection.vue:41-97`) shows
    the sync of one pair with a dot: green `bg-success` "Everything synced"
    (`:46-54`); yellow `bg-warning` "N changes waiting" / "Sending now" when
    changes wait and a channel is connected; grey `bg-[var(--fg-5)]`
    "Nothing can reach <peer> until a channel connects" when none is
    (`:64-76`). Its data is `SyncQueueSummary`
    (`services/space-sync.service.rs:144-154`, `queue_summary` `:1579-1634`;
    `src/stores/space-sync.store.ts:31`), read again on
    `Event::SyncQueueChanged` (`src/stores/space-sync.store.ts:335-338`).
    "Yellow" is the daisyUI `warning` colour (`daisyui` `^5.5.19`,
    `package.json:39`; `src/style.css:2`); no class in `src/` is named
    "yellow". The same `bg-warning` also draws a channel row with a problem
    (`ChannelColor.Orange`, `src/components/settings/device/ChannelRow.vue:43`),
    an incoming pair request (`src/components/settings/DevicesSettingsSection.vue:123`)
    and the custom-space notice (`src/views/settings/DeviceView.vue:268-270`).
  - Today a device on another version shares no ALPN, and the TLS handshake
    fails (`services/channel.service.rs:490-496`). The dialer records it as a
    connect failure like any other (`services/network-channel.service.rs:536-546`).
  - Detection, on the dialer: the connect of a session
    (`services/network-channel.service.rs:581`,
    `services/bluetooth-channel.service.rs:1004`) fails with
    `ConnectionError::ConnectionClosed` and `error_code ==
    TransportErrorCode::crypto(0x78)` (0x178, the TLS alert
    `no_application_protocol`; quinn-proto `src/crypto/rustls.rs:110-112`,
    rustls `error/mod.rs:77`, `:105`). There is no variant for this case, so
    the match is on the code. The acceptor sees only a failed handshake and
    does nothing. Both devices connect to each other (Network at once;
    Bluetooth after `ANSWER_FIRST_WAIT`, `docs/architecture/communication.md:253-261`),
    so each device finds the mismatch as a dialer.
    Inspect the typed error before its conversion to `String`: Network's
    `connect_link` (`services/network-channel.service.rs:249-252`) and
    Bluetooth's endpoint `connect_session` (renamed `connect`, A19;
    `services/bluetooth-channel/endpoint.rs:206-210`). Record the mismatch
    there for the paired peer, only for a `SYNC_ALPN` attempt. Keep the
    existing string result for callers; do not parse its text or mark a
    pairing/identify failure as a sync-version mismatch.
  - The smallest change:
    1. The channel service records the peer of the mismatch, next to the
       wait it records after a failure (`network-channel.service.rs:536`;
       Bluetooth the same), and clears the record when a session with that
       peer starts. On each change it publishes the existing
       `Event::SyncQueueChanged` (`models/event.rs:40-42`), which makes the
       frontend read the sync queue of each pair again
       (`src/stores/space-sync.store.ts:335-338`).
    2. `SyncQueueSummary` (`services/space-sync.service.rs:148-154`) gets one
       field (A20). `queue_summary` (`:1579`) sets it from the record of the
       channel services, which `SpaceSyncService` holds (`network`,
       `bluetooth`, `:215-216`). The interface in
       `src/stores/space-sync.store.ts:31` gets the field.
    3. `SyncQueueSection.vue` shows the yellow dot (`bg-warning`, `:64-67`)
       with the text of the case (A21) while the field is set, also when no
       change waits. The text has the next step of
       `unsupported_schema_guidance_for(detect_install_channel())`
       (`services/update-recovery.service.rs:26`, `:57-77`).
  - The channel rows do not change colour for this case.
  - The app stays usable; only the sync with that peer stops. The
    "Update required" start blocker (`StartupRecovery`, `lib.rs:94-129`;
    `src/App.vue:37-43`) does not change.
- The names of this file that this step changes: A19.
- Bluetooth names (A19): the private wrapper `connect_for_session`
  (`services/bluetooth-channel.service.rs:996`) becomes `connect_session`.
  First rename the existing endpoint `connect_session(peer_id, address,
  alpn)` (`services/bluetooth-channel/endpoint.rs:180`) to `connect`, as
  `NetworkChannelService::connect` (`services/network-channel.service.rs:224`).
  It opens a link for either ALPN; the wrapper manages only sync attempts.
  Update the wrapper call and `DeviceService::identify_paired_device`
  (`services/device.service.rs:427`) together. Keep the existing timeout,
  channel-off cancellation, pinned-key check and `PEER_ALPN` identify path.
  These are methods of the same type; Rust cannot overload their names.
- Docs: `docs/architecture/communication.md` ("SpaceSync", "Spaces that a
  pair syncs", "Close codes"), `docs/glossary.md` `PeerFrame` (`:222-224`).

Manual acceptance scenarios: an empty version vector gets the full state; equal vectors send
nothing; the Bluetooth wrapper and endpoint have distinct names and both
the sync and paired-device identify paths compile and keep their behavior;
a space that is not active is ignored; an end reaches the peer at
the next session start and a later start wins; an import publishes one
quest event of step 3 for each changed quest and none for an unchanged
quest; the first import of a space from a peer publishes one
`SpaceDataChanged`, a later quest-only import publishes none, and a
backup import publishes one; a later metadata-only import publishes
`SpaceUpdated` with its space id and no `SpaceDataChanged`, updates names
with Focus unmounted, and does not reload quests; a completed or
soft-deleted quest from a peer
cancels its notification (ADR "Test strategy", "Reminder tests"); a connect
error with code 0x178 records the peer, and any other connect error records
nothing; a session with the peer clears the record; `queue_summary` of that
pair has the new field set, and of other pairs not; `queue_summary` gives
`synced` true when the peer's last vector of each active space is equal,
false after a local commit or when no vector came, and `last_synced_at` as
the newest `last_synced_at` of the active mappings (A14);
in `SyncQueueSection.vue`, the yellow dot and the text with the
field set, also with no change waiting; green "Everything synced" with the
last sync time when `synced`, "Changes waiting" with no count when not, and
no toggle and no list of entries (A14);
with an installed build of the other sync version, the device shows the yellow
sync queue status and the text (`data-testid="sync-queue-section"`,
`SyncQueueSection.vue:42`), and the rest of the app works.
Later automation references from ADR "Test strategy": `personal-space-sync.spec.ts`,
`zz-personal-space-live-quest-sync.spec.ts`, `peer-sync-over-ble.spec.ts`,
`device-page.spec.ts`. The previously approved different-ALPN devtools hook
is deferred with that automation; it is not needed for this manual flow.

## 9. Step 7 - The CLI as a Loro writer; the app reads CLI writes

CLI (`services/cli.service.rs`):
- `CliContext` (`:641-697`) keeps `pool`, gets the repositories by dependency
  injection (each doc with its own random peer id; the repository
  architecture of step 4), and loses `NetworkChannelService`,
  `BluetoothChannelService`, `SpaceSyncService`, `DeviceService` and
  `start_discovery` (`:666-682`): the CLI does not sync.
- The subcommands that need a session are removed: `SyncCommand::Tick`
  (`:1618`), `DeviceCommand::AddMode`, `Pair`, `Discovery`, `Presence`,
  `Updates` (`:1465-1513`). `SyncCommand::Mappings` reads and `Status` stay.
  The exact list is A15 (auto).
- `write_change` (`:770-790`): remove `OutboxRepository::record_change`.
  Its `update_reminders` distinguishes a soft-deleted stored key from an
  absent or completed quest. Keep reminder rows for soft deletion; remove
  them for absence or completion. The CLI writes data only and performs no
  notification delivery. The running app handles timer cancellation below.
- Checklist subcommands (`:148-165`, handlers `:949-1030`) are removed (D8).

How the running desktop app reads a CLI write (user decision; design from
lazygit, `pkg/commands/git_commands/status.go:170-192` and
`docs/Config.md:595-607`: it builds a fingerprint of the data every
`externalChangeCheckInterval` seconds and compares it byte for byte, with
no modification time):
- While the desktop app runs, every `UPDATES_COMPARE_INTERVAL` (1 s), it
  makes the list of file names in each `spaces/<id>/updates/` folder and
  compares it with the previous list. The task starts in `lib.rs` setup (the
  app only) and calls the `SpaceDocDataSource` port method
  `compare_update_files`, which `LoroSpaceDocDataSource` implements (owner
  decision, A12).
- A new name: `import_batch` of the new files, then rebuild the cache and
  return affected stored quest ids. Compare their selected states before
  and after, as in steps 5 and 6; an imported unselected copy is not itself
  a changed effective quest.
  The task in `lib.rs` publishes the quest events of step 3 after the
  update bytes are durable; the data source publishes nothing.
  - Use the same event rules as peer imports: created, updated, deleted,
    restored and purged. Read the reminder cancellation data before it is
    removed. Publish the domain fact and quest id, not its open and closed
    days (the owner's corrected A29).
  - The reminder subscriber schedules or cancels through step 3. SpaceSync
    hears the same events, waits `EDIT_SETTLE` and compares mapped spaces.
    The task also uses step 6's wake and `SyncQueueChanged` path after a
    changed active-space vector, including a change to an unselected copy
    with no quest event. A peer's previously equal vector no longer shows
    green. Keep pending dependency bytes even with no selected-state change.
  - A quest-only CLI import does not publish `SpaceDataChanged`. The quest
    events update its UI rows without a full read (step 8). A CLI change to
    the local space list publishes `SpaceDataChanged`; a changed name
    publishes `SpaceUpdated { space_id }`. SpaceSync hears both to compare
    mapped spaces and update queue status.
  - An unchanged file list, or imported bytes with no state change,
    produces no quest event. The separate local-row comparison below still
    runs. A filename change alone does not mean a quest changed.
- In that same desktop task, compare the local space rows and reminder
  rules with their previous values through `DbDataSource` and the existing
  repositories. These CLI writes can change SQLite without creating an
  update file (`services/cli.service.rs:1427-1451`); the file check alone
  cannot detect them. Use values, not modification times: space ids/order,
  and each reminder's id, quest id, kind, offset and absolute moment.
  Exclude `scheduled_notification_id` and computed moments from the
  comparison, so the app's own scheduling does not trigger a loop.
  - New or removed space rows add or remove loaded docs before the quest
    comparison. A CLI-created doc is already durable when its local row
    appears (step 4's write order). Include every stored quest id of the
    added or removed doc, including deleted keys, in the selected-state
    comparison. Use step 5's shared-row and notification rules, even if a
    CLI space deletion produced no new update file. Retry a failed read
    without advancing the previous values. The `spaces` rows remain local,
    not synced data.
  - Reminder-only changes call the same `schedule_reminders` for affected
    quest ids, using the timer metadata of step 3 to cancel removed rows.
    If a quest event in this pass already covers the id, let that event do
    the work once. Local reminder changes do not mark a pair unsynced.
  - A local space-list or order change publishes `SpaceDataChanged`. A name
    change comes from the doc import as `SpaceUpdated`. Queue status still compares doc
    vectors; a local order or reminder change cannot make it unsynced.
  There is no new timer, table, queue, watcher or job in the reconciler.
- In the same compare, a space with 500 or more update files gets a
  snapshot with `export_snapshot_file` (step 4, A13).
- No modification times, no signal file, no `notify` crate, no OS file
  events, no daemon, no local server. It works the same on Windows, macOS
  and Linux.
- The phone has no CLI and does not run this check.

Manual acceptance scenarios (later automation reference:
`services/cli/tests.rs`): two CLI runs at the same time write two
update files with two different peer ids and no shared peer-id lock, and a fresh load has
both edits; a new update file is imported by the running app at the next 1 s
check. With the app running, a CLI create or due-date edit schedules each
reminder; a completion or soft delete cancels the existing notifications
and snoozes, also when the CLI changed local reminder rows before the app
read the file; restore schedules them again. A CLI edit makes the mapped
pair's queue unsynced and reaches a connected peer through the app, while
the CLI starts no network service. Repeating rows update from one quest
event followed by the frontend's affected-quest read (A35), without a full
read. A CLI space-name change wakes comparison and
updates the UI. CLI reminder create, update and delete are observed with no
new Loro file, and a removed row's timer and snooze are cancelled. A local
space create or delete updates the running app's loaded docs and list.
With unchanged file and local-row values, or a duplicate update with no
state change, no change event or duplicate notification is produced.
After selecting the same quest from two spaces, an edit to the unselected
copy emits no quest event but changes queue status and reaches a peer.
CLI space removal checks zero-day repeating quests and deleted keys once
per id, keeps rows for surviving copies, and cancels ineligible timers.
For later automation, `specs/e2e/feature-plane-cli.spec.ts` must stop reading
`outbox_event_count` (ADR "Test strategy"). This is deferred test work.

## 10. Step 8 - Frontend

- `src/stores/quest.ts`: remove the checklist calls (`:297-343`); add
  `restoreQuest` (`quest_restore`) and `listQuestHistory`
  (`quest_list_history`) (owner decision, A6). `listQuests` (old
  `fetchQuests`, `:212`) calls `quest_list` with a `ListQuestsInput`: the
  quest lists with the default filter (`deleted: Exclude`), the "Recently
  deleted" screen with `deleted: Only`. A TypeScript type for
  `ListQuestsInput` goes next to the other input types of the store (one
  name for each field across the Tauri bridge, `docs/naming.md:211-214`).
  The other store actions that this step changes take the form
  `<verb><Noun>` with the verb of the command (step 1); names in A19.
- `src/stores/quest.ts`, the changed quests only (owner decision; sources:
  loro-mirror keeps unchanged objects identical; Vue docs, "List Rendering"
  `key` and "Reactivity" `shallowRef`):
  - The store hears `fini-event` with `onFiniEvent`, as the other stores do
    (`src/stores/device.store.ts:335-340`). `quest-created`,
    `quest-updated`, `quest-restored` identify the affected quest; they do
    not contain replacement screen items. The frontend then reads that
    quest's current data and updates its lists. Use `quest_list` with
    `QuestFilter.quest_ids` as specified in A35; add no new RPC.
    A read with no displayed items removes the old items of that id.
    `quest-deleted`, `quest-purged`: the store removes the items with that
    id from its ordinary list. "Recently deleted" handles the deletion
    fact with its own deleted filter. This is subscriber behavior, not a
    list that the publisher orders the frontend to show.
    `space-data-changed`: read all again with the list read (`listQuests`,
    old `fetchQuests`, `:212-223`).
  - The store actions stop the full read after their own write
    (`:227`, `:240`, `:263`, `:269`, `:276`): the event identifies the changed
    quest; the frontend's affected-quest read then updates its lists.
  - After quest-event replacement or removal, call the existing Focus-only
    read (`findFocus`, old `fetchActiveQuest`, `:208`): Focus selection
    depends on all candidates and local focus history, not just the changed
    row. Keep the explicit Focus read after `setFocus` (`:267`), which has
    no quest event. This does not read the full quest list again.
  - `quests` (`:190`, `ref<Quest[]>`) becomes `shallowRef<Quest[]>` (Vue docs
    for large data). A change then gives a new array (for example
    `quests.value = quests.value.with(idx, quest)`), because a
    `shallowRef` does not see a change inside the array.
  - The rows use the existing `questRowKey` (`src/stores/quest.ts:83`),
    including the day for repeating quests. Use that key for Vue rows,
    expansion and DOM refs where multiple days can appear; a quest id alone
    cannot identify its several History rows. Backend mutations still use
    the quest id and, when needed, the period key.
- `src/components/ChecklistEditor.vue` edits the task lines of the text, with
  no item ids (D8). `src/utils/checklist.ts` counts without ids. Remove the
  ticks from `src/components/QuestsView/QuestListItem.vue`,
  `src/components/FocusView/ActiveQuestPanel.vue`,
  `src/components/QuestsView/RecurrenceScopeSheet.vue` where they use item ids.
- `src/components/settings/device/SyncQueueSection.vue` and
  `src/stores/space-sync.store.ts` take the new `SpaceSyncStatus` and the
  new `SyncQueueSummary` of step 6 (owner decision, A14):
  - `space-sync.store.ts`: the `SyncQueueSummary` interface (`:31-37`) has
    the fields of step 6; `SyncQueueEntry` (`:22-29`) goes.
  - `SyncQueueSection.vue`: green "Everything synced" when `synced`;
    otherwise the yellow or grey dot as today (`:64-67`) with "Changes
    waiting" (no count) and its small line as today (`:70-76`). The small
    line of the green case shows `last_synced_at` with `relativeTime`, in
    place of `last_acked_at` (`:22-25`, `:50-52`). Removed: the toggle
    button and its chevron (`:57-63`, `:78`), the list of entries and
    "+ more" (`:81-94`), and `open`, `named`, `remaining`, `pending`
    (`:17-19`, `:27-38`), with the imports that only they use.
- `src/components/settings/device/SyncQueueSection.vue` and
  `src/stores/space-sync.store.ts`: the yellow case for a paired device on
  another sync version (step 6).
- The screens for "Recently deleted" and the field history: A18.
- `src/stores/space.ts` subscribes to `space-data-changed` and
  `space-updated` and runs its existing `listSpaces`, independently of the
  current view. This small existing space read needs no new RPC. The quest
  store does not reload for `space-updated`; the event carries only
  `spaceId` and the frontend owns this read. Add the event to the bridge's
  TypeScript event union. Remove the full-list sync watcher
  from `FocusView.vue:20-27` once the stores own those event subscriptions;
  keep its separate mount and time-based behavior. Do not retain both
  paths and read all quests twice.

Manual acceptance scenarios for the changed stores and components: a quest event
identifies the changed quest, the store reads its current data and updates
that quest's items in one new array, removes the ordinary-list items for
`quest-deleted` and `quest-purged`, and keeps
the rows of the other quests the same objects; a repeating quest that
closes a day gets its new History item and next open day after one event
and affected-quest read; two closed days have distinct Vue keys, refs and
expansion state; an affected-quest read with no displayed items removes
that id's old items; completing or deleting Focus selects
the next candidate without a full quest read; `setFocus` still refreshes
Focus; `space-data-changed` refreshes both stores with Focus unmounted;
`space-updated` refreshes names without a full quest read; an
action does not read all again after its write; `listQuests` sends the
`ListQuestsInput` of each screen; checklist, delete, restore and history work
in the UI; an edit on one device changes that one row on the other, with no
full read. `specs/e2e/ui/**` is a reference for later automation, not work
required for this stage.

## 11. Next release: drop the old synced tables (follow-up pull request)

Owner decision: not in this pull request. The old synced tables stay
unused for one release, only for this drop and for old backups; a
downgrade is not supported (owner decision). A separate pull
request drops them in the next release. An old backup
archive is still read, from the archive's own SQLite file (step 4).

- A Diesel migration drops `quests`, `quest_occurrences`,
  `checklist_activity`, `sync_outbox`, `sync_acks`, `sync_seen`,
  `tombstones`, `peer_control_outbox`. `spaces` stays (step 4). The
  migration is irreversible (`docs/db.md:147`). After step 2 of this pull
  request no local table has a key to `quests`.
- The drop migration comes after the data migration of this pull request
  (step 4). A device that skips this release (it comes from a `main` build
  with the old tables and no import yet) then needs nothing more: the
  migrations run in order, the data migration first, then the drop. A
  device that ran this release runs the drop as an ordinary migration.
- `schema.rs` (the entries stay in this pull request): remove `checklist_activity` (`:56-66`), `sync_outbox`
  (`:128-142`), `sync_acks` (`:143-150`), `sync_seen` (`:151-157`),
  `tombstones` (`:158-166`), `peer_control_outbox` (`:175-185`), the
  `joinable!` lines that point to a dropped table (`:190`, `:195`; step 2
  already removed `:188`, `:191`, `:194`), and their names in
  `allow_tables_to_appear_in_same_query!` (`:197`). Keep `quests` (`:34-55`)
  and `quest_occurrences` (`:17-33`): the old-archive reader reads them from
  the archive's file and the import of step 4 reads them.
- The reader of the old tables and its row types stay (step 4).
- Docs: `docs/db.md` (the tables of each repository, `:40-49`).

Acceptance scenarios of the follow-up (outside this stage; later automation
reference: `services/db/migrations-tests.rs`): an
upgrade of a data folder of a `main` build (this release skipped): the
data migration runs before the drop, and the space docs hold the old rows;
an upgrade of a data folder of this release: the drop runs with no import;
a second open has no pending migration; an old backup archive still
imports after the drop.

## 12. Decision ledger

### Owner decisions already recorded

These are not new approval requests. The dated owner correction in A29
replaces its earlier display-list payload. A32 is withdrawn. A33 is the
owner's explicit event choice. A34's automatic behavior was also answered.
Its exact ordering, A35 and the additional A19 renames are agent choices
under the owner's delegation, not separate owner approvals. A34 keeps D2's
separate space docs; it defines the app read when the same id is in several.

| # | Item | Why it is needed |
|---|---|---|
| A1 | Decided by the owner: no new service; `LoroSpaceDocDataSource` holds the loaded docs and the space files while the app runs (step 4) | — |
| A2 | Decided by the user: Loro's default random peer id for each `LoroDoc` at each start (section 1). Nothing to approve | — |
| A3 | Decided by the owner: composition, ports and adapters, and dependency injection (`docs/architecture/code-design.md:66-69`): the concrete repositories hold the two ports as fields (`Arc<dyn …>`), are made once, and are given to services by constructor injection, to commands as managed state, and to the CLI in `CliContext` (step 4) | — |
| A26 | Decided by the owner: port `SpaceDocDataSource` with Loro adapter `LoroSpaceDocDataSource`; port `DbDataSource` with Diesel adapter `DieselDbDataSource`; the suffix `…DataSource` and the glossary entry "Data source" (step 1; source: the data layer of the Android guide to app architecture) | — |
| A27 | Decided by the owner: the file suffix `.data-source.rs` (kebab-case of the role, as `.repository.rs`); the files `space-doc.data-source.rs`, `loro-space-doc.data-source.rs`, `db.data-source.rs`, `diesel-db.data-source.rs` in `repositories/`; the file rule of `docs/naming.md:181-184` widened to `.data-source.rs` (step 1) | — |
| A28 | Decided by the owner: by the kind of change, no number: `SpaceDataChanged` after a backup import and after the first import of a space from a peer; every other import publishes only the selected-state quest events, except metadata changes covered by A33 (step 6) | — |
| A33 | Decided by the owner, 2026-12-01: publish `SpaceUpdated { space_id }` for a changed space name/meta, including a later peer or CLI import. The public event is `space-updated` with `spaceId`. This is a fact about one space, not a display instruction. It extends A28 for metadata changes without using its full-list event. | Follows the same resource/event form as `QuestUpdated`; the frontend updates spaces without rereading quests. |
| A34 | Decided by the owner, 2026-12-01: automatically choose one space when concurrent moves leave several copies of a quest id, with no conflict dialog and without losing the other copy's values. The submitted answer remains valid; later repeated prompts timed out. | The question stated that this does not guarantee that the later move wins. The exact ordering below is an agent technical choice, not the owner's exact wording. |
| A29 | Owner correction, 2026-12-01: quest events state what happened and identify the quest; they do not tell the frontend what to show. Public `QuestCreated`, `QuestUpdated`, `QuestDeleted`, `QuestRestored` and `QuestPurged` carry `quest_id`, not display lists. The frontend decides its response. This supersedes the earlier `quests: Vec<Quest>` payload. The targeted read API is the agent's A35 choice under the owner's delegation; it adds no new command. | — |
| A4 | Decided by the owner: the private helpers `read_quest`, `write_quest`, `read_occurrence`, `write_occurrence` of `LoroSpaceDocDataSource`, in `repositories/loro-space-doc.data-source.rs` (step 1: a private repository helper may use `read`/`write`; STE READ, WRITE) | — |
| A5 | Decided by the owner: the per-space quest and day cache is a private field of `LoroSpaceDocDataSource` (a map from the space id to the quests and day marks), rebuilt after each commit or import; the port `SpaceDocDataSource` gives the cached reads; repositories read quests through the port; no new type and no new name (step 4) | — |
| A6 | Decided by the owner: `QuestRepository::restore`, `purge`, `list_history(quest_id, field)`, `delete_focus_history(quest_id)`; Tauri `quest_restore`, `quest_list_history`; Pinia `restoreQuest`, `listQuestHistory`; no `show_deleted`: one `QuestRepository::list(input: ListQuestsInput) -> Vec<Quest>` with `ListQuestsInput { filter: QuestFilter, order_by: QuestOrder, page: Option<Page> }`, the deleted condition `Exclude`/`Only`/`Include` in `QuestFilter`; `quest_list` takes the same input (steps 1, 4, 5, 8). The `QuestOrder` variants follow the existing orders `Quest::list_order` and `Quest::rank_order` (`models/quest.rs:249`, `:258`): `List`, `Rank`; the `Page` fields follow AIP-158: `page_size`, `page_token`; the `QuestFilter` fields: `space_ids` (as `load_for_spaces(space_ids)`, `repositories/quest.repository.rs:39`), `status` (`Quest::status`), `deleted`, `text` | — |
| A30 | Decided by the owner: the deleted condition is the enum `Deleted` (`Exclude`, `Only`, `Include`; `QuestFilter { deleted: Deleted::Only }`); `Page { page_size, page_token }` as AIP-158, in the new file `models/page.rs` (approved), shared by all lists (step 4) | — |
| A7 | Decided by the user: the repositories keep the links (step 2) | — |
| A8 | Decided by the owner: replaced by the data migration of A9: no settings row, no empty marker and no temporary folder; `run` removes `<data dir>/spaces/` if it exists and writes all space docs again, and Diesel records the migration only after `run` returns (step 4) | — |
| A9 | Decided by the owner: the import of the old tables is a data migration written in Rust, not a repository method; file `src-tauri/src/services/db/space-docs-import.rs`, struct `SpaceDocsImport`, version and name `00000000000032_space_docs_import`, migration source `Migrations` (step 4) | — |
| A10 | Decided by the owner: backup zip entries `spaces/<space-id>/snapshot.bin`, constant `SNAPSHOT_NAME = "snapshot.bin"`, manifest `version` raised by one (step 4) | — |
| A11 | Decided by the owner: frames `SpaceVersionVector { space_id, version_vector }` and `SpaceUpdates { space_id, updates }`, serde renames `space_version_vector` and `space_updates`, bytes as base64 in JSON (step 6) | — |
| A12 | Decided by the owner: `EDIT_SETTLE` (2 s) and `COMPARE_INTERVAL` (30 s) in `SpaceSyncService`; `UPDATES_COMPARE_INTERVAL` (1 s) and the `SpaceDocDataSource` port method `compare_update_files` (steps 6 and 7) | — |
| A13 | Decided by the owner: a snapshot of a space at app start, and in the 1 s compare when the space has 500 or more update files (y-indexeddb `PREFERRED_TRIM_SIZE = 500`, `>=`); the `SpaceDocDataSource` port method `export_snapshot_file` (steps 4 and 7) | — |
| A14 | Decided by the owner: the sync queue shows only a status, "Everything synced" or "Changes waiting", and the last sync time; no list of entries; `SyncQueueSummary` keeps `peer_device_id`, `synced`, `last_synced_at` and the A20 field; `pending_count`, `entries`, `last_acked_at`, `SyncQueueEntry` and `SYNC_QUEUE_ENTRY_LIMIT` go with their frontend parts (steps 6 and 8) | — |

### Agent choices, not separate owner approval

The earlier `auto` choices stay visible as such. They are not new owner
decisions. Additional A19 renames and A35 are technical choices made under
the owner's delegation of 2026-12-01, as is A34's ordering below.

| # | Item | Why it is needed |
|---|---|---|
| A15 | Decided: auto (Claude, not the owner) — remove the CLI subcommands that need a session: `device add-mode`, `device discovery`, `device presence`, all `device pair …`, `device updates consume-space-mapping`, `device debug status`, `sync tick`, `sync mappings update`, `sync mappings apply-remote`, `sync mappings resolve-custom`; keep `device identity`, `device paired list`, `save`, `update-last-seen`, `unpair`, `sync mappings list`, `sync status` (step 7; `services/cli.service.rs:1465-1513`, `:1577`, `:1618`) | — |
| A18 | Decided: auto (Claude, not the owner) — "Recently deleted" is an item after the spaces in the space list, with the text "Quests here are deleted after 30 days."; field history is a "History" action in `QuestEditor.vue`, with "Restore" on each earlier value, written with `update` (steps 5 and 8) | — |
| A19 | Agent choices: the original renames and `00000000000031_local_links`, plus the additional notification renames under the owner's 2026-12-01 delegation. Rows marked "owner" remain direct owner decisions. | The additional names use the existing closed verb list and remove prepositions from touched functions; they need no new naming rule. |
| A20 | Decided: auto (Claude, not the owner) — `SyncQueueSummary.other_version: Option<String>`, the next-step text, `None` when the versions match; the channel services record `other_version_peers`, read with `ChannelService::has_other_version(peer)` (step 6) | — |
| A21 | The two lines of the yellow case in `SyncQueueSection.vue` (pattern: the title and the small line of the existing yellow case, "N changes waiting" / "Sending now", `:68-76`; content from ADR "Migration" step 3 and the next steps of `unsupported_schema_guidance_for`, `services/update-recovery.service.rs:57-77`). The next step depends on the install channel, which only the backend knows (`detect_install_channel`, `:26`): whether the field of A20 carries the next-step text. Decided: auto (Claude, not the owner) — the title "<peer> cannot sync: it uses a different version of Fini"; the small line is the `other_version` text of A20 (step 6) | — |
| A22 | Not needed: the data migration runs in order with the SQL migrations, so there is no stop before a marker, no constant of its version and no second `DbPool` method (step 4) | — |
| A23 | Earlier choice: auto (Claude, not the owner) — `SpaceRepository`: `version_vector`, `compare_version_vector`, `export_updates`, `import_updates`, `export_snapshot`, `import_snapshot`; `SpaceDocDataSource` cached reads: `list_quests(space_id)`, `list_occurrences(space_id)`, `get_quest(id)`. The backup `import_snapshot` reads an isolated doc and writes values selected by the existing mappings and conflict choices; it does not merge an archive into a live doc (step 4). `get_quest` is an internal stored-key read, including deleted keys; public eligibility reads still exclude soft-deleted quests (step 5). | — |
| A24 | Decided: auto (Claude, not the owner) — private row types `QuestRow` and `QuestOccurrenceRow`; reader functions `list_old_spaces`, `list_old_quests`, `list_old_occurrences` in `services/db/space-docs-import.rs` (step 4) | — |
| A31 | Decided: auto (Claude, not the owner) — `peer_version_vectors: HashMap<(String, String), Vec<u8>>` in `Sessions` of `SpaceSyncService` (step 6) | — |
| A34 rule | Agent choice under delegation: prefer a live copy; among copies with the same live/deleted state, choose the bytewise-smallest `space_id`. Select across all loaded spaces before filters. Use that copy for id reads, list rows, day marks, field history and effective event comparisons. Keep unselected values and shared device rows while any copy remains. | This uses existing ids and adds no stored field, timer or service. It is not "latest move wins"; removing the selected copy can reveal another copy. Shared move metadata is an alternative, but changes the approved data layout and is not selected. Loro orders conflicts inside a doc, not across the separate docs of D2. |
| A35 | Agent choice under the owner's 2026-12-01 delegation: add optional `quest_ids` to the existing `QuestFilter`, following its `space_ids` pattern, and use the approved `quest_list` command with that filter. Add no new RPC. | After `QuestUpdated { quest_id }`, the frontend reads just that quest's current list items under the current screen's filter. An absent or empty id list means no id restriction; a nonempty one narrows the read. The store decides how the result changes its display. This keeps domain events free of display data and avoids a full quest-list read, at the cost of one read after an event. A dedicated read command would add an unnecessary RPC and another repeating-day contract. |

### Withdrawn proposal

| # | Proposal | Example and tradeoff |
|---|---|---|
| A32 | Withdrawn after the owner's correction of A29 on 2026-12-01. Do not implement `{ quest_id, quests }`. | Screen items do not belong in these events. The public fact carries the quest id; consumers decide what to read or change. |

A19, the names to rename (owner list already applied: `keep_in_step`,
`follow_quest_events`, `get_for_quest`, `upsert_for_quest`, `delete_for_quest`,
`list_for_quest`, `peers_of_space`, `load_for_spaces`, `end`):

Scope (owner decision): every function that this pull request touches,
also one whose body changes only at one call. Verbs that are not in the
closed list take a listed verb by meaning (owner decision): `tick` →
`compare`, `run` → `start`, `check` → `compare` or an `is_`/`has_`
predicate, `reconcile` → `schedule` or `update`, `reopen` → `update`,
`handle` → `receive`. A name that already follows the rules stays. The
table lists only the names that change. Owner-list names are marked
"owner"; the other rows are agent technical choices, including the
notification renames chosen under the owner's delegation.

The repository architecture of step 4 changes the constructor of every
repository, so every repository method (its body uses a port, not
`self.conn`) and every function that makes a repository is touched; their
names that break the rules are in this table. Test functions keep their
sentence names (step 1).

| File | Old (line) | New | Rule |
|---|---|---|---|
| `models/event.rs` | `QuestChanged` (`:58`) | `QuestCreated`, `QuestUpdated`, `QuestRestored` (owner) | `Changed` after a singular noun |
| `repositories/reminder.repository.rs` | `get_for_quest` (`:29`) | `find_due_reminder` (owner) | preposition; gives `Option` |
| | `upsert_for_quest` (`:41`) | `update_due_reminder` (owner) | `upsert`; preposition |
| | `delete_for_quest` (`:71`) | `delete_quest_reminders` (owner) | preposition |
| | `list_for_quest` (`:78`) | `list(quest_id)` (owner) | preposition |
| `repositories/space-mapping.repository.rs` | `end` (`:88`) | `stop` (owner) | verb not in the list |
| | `peers_of_space` (`:197`) | `space_peers` (owner) | preposition |
| | `never_synced` (`:77`), `set_last_synced` (`:179`) | removed (step 6) | — |
| `repositories/quest.repository.rs` | `load_all` (`:32`), `load_for_spaces` (`:39`), `all` (`:591`), `active_quests` (`:611`) | replaced by one `list(input: ListQuestsInput)` (owner, A6) | `load`; preposition; one `list` for one resource |
| | `insert_export_quest` (`:47`) | removed (step 4) | — |
| | `load_quest_and_space` (`:81`) | `get_quest_space` | `load` |
| | `get_active` (`:91`) | `find_active` | `get` for an `Option` |
| | `save_occurrence` (`:139`) | `update_occurrence` | `save` |
| | `count_completed_occurrences` (`:161`) | `completed_occurrence_count` | `count` not in the list; a query is a noun phrase |
| | `set_checklist_description` (`:174`), `touch` (`:190`), `find_external_quest` … `upsert_external_quest` (`:208-279`) | removed (step 4) | — |
| | `move_quests_between_spaces` (`:267`) | `move_space_quests` | preposition |
| | `insert` (`:326`) | removed: its job (write a new quest) goes to the private `write_quest` of `LoroSpaceDocDataSource` (A4), and its callers call `create` (`:728`) | `insert` |
| | `write_fields` (`:351`), `write_patch` (`:377`) | private, names kept | `write` only for a private repository helper |
| | `check_placement` (`:480`) | `is_placement_valid` | `check` → predicate |
| | `rebalance` (`:545`) | `write_rank_keys` (private) | verb not in the list |
| | `reopen_occurrence` (`:988`) | `update_occurrence_status` (private) | `reopen` → `update` |
| | `complete_through_today` (`:1086`) | `complete_open_days` | preposition |
| | `finish_repeating` (`:1118`) | `complete_repeat` (private) | `finish` not in the list |
| | `reject_prose_patch_on_checklist` (`:1155`), the checklist methods (`:1311-1590`), `log_checklist_activity` (`:1728`), the `sync_*` methods and `emit_missing_sync_events` (`:1165-1307`) | removed (steps 4, 6) | — |
| | `append_focus_history` (`:1692`) | `record_focus_history` | `append` not in the list |
| `services/reminder.service.rs` | `reconcile` (`:29`) | `update_reminders` | `reconcile` → `update` (the CLI path has no notifications) |
| | `upsert_for_quest` (`:37`) | `update_due_reminder` (owner) | `upsert`; preposition |
| | `delete_for_quest` (`:42`) | `delete_quest_reminders` (owner) | preposition |
| | `list_for_quest` (`:53`) | `list(quest_id)` (owner) | preposition |
| | `reconcile_with_notifications` (`:130`) | `schedule_due_reminder` | `reconcile` → `schedule`; preposition |
| | `reconcile_with_notifications_for_quest` (`:150`) | `schedule_quest_due_reminder` | `reconcile` → `schedule`; prepositions |
| | `cancel_for_quest_notifications` (`:161`) | `cancel_quest_notifications` | preposition |
| | `delete_for_quest_with_notifications` (`:173`) | `delete_reminders(quest_id)` | prepositions |
| | `create_with_notifications_for_quest` (`:210`) | `create_quest_reminder` | prepositions |
| | `update_with_notifications_for_reminder` (`:245`) | `update_scheduled_reminder` | prepositions |
| | `follow_quest_events` (`:269`) | `receive_events` (owner) | `follow` not in the list |
| | `keep_in_step` (`:314`) | `schedule_reminders` (owner) | preposition |
| | free `upsert_reminder_for_quest` (`:330`) | free `schedule_due_reminder` | `upsert`; preposition |
| | command `get_reminders` (`:342`) | `reminder_list` | Tauri form |
| | command `create_reminder` (`:349`) | `reminder_create` | Tauri form |
| | command `update_reminder` (`:360`) | `reminder_update` | Tauri form |
| | command `cancel_quest_notifications` (`:374`) | `reminder_cancel_notifications` | Tauri form |
| `services/reconciler.service.rs` | `run` (`:18`) | `start` | `run` → `start` |
| | `active_quests_without_reminder` | `unscheduled_quests` (the local name at `:70`) | preposition |
| `services/notification.service.rs` | — (`schedule_reminder` `:144`, `snooze_body` `:521` follow the rules) | — | — |
| | `rearm_snoozed_reminders` (`:552`) | `schedule_snoozed_reminders` (agent choice) | touched by step 3; `schedule` is the approved verb |
| | `cancel_in_process` (`:631`) | `cancel_timer` (agent choice) | touched scheduler values; no preposition |
| | `cancel_snooze_with_conn` (`:642`) | `cancel_snooze` (agent choice; keep the connection argument) | touched cancellation call; no preposition |
| `commands/quest.commands.rs` | `get_quests` (`:29`) | `quest_list(input: ListQuestsInput)` (owner, A6) | Tauri form |
| | `create_quest` (`:36`) | `quest_create` | Tauri form |
| | `complete_quest_for_notification` (`:59`) | `complete_quest` | preposition |
| | `get_active_focus` (`:107`) | `quest_find_focus` | Tauri form; `get` for an `Option` |
| | `set_focus` (`:114`) | `quest_set_focus` | Tauri form |
| | `update_quest` (`:123`) | `quest_update` | Tauri form |
| | `move_quest` (`:153`) | `quest_move` | Tauri form |
| | `complete_quest_through_today` (`:180`) | `quest_complete_open_days` | Tauri form; preposition |
| | `delete_quest` (`:194`) | `quest_delete` | Tauri form |
| | `write_change` (`:225`) | `update_quest` | `write` outside a repository |
| | the checklist commands (`:247-363`) | removed (step 4) | — |
| | `update_quest_in_db` (`:371`) | `update_quest_row` | preposition |
| `commands/space.commands.rs` | `get_spaces` (`:13`), `create_space` (`:20`), `update_space` (`:27`), `delete_space` (`:38`) | `space_list`, `space_create`, `space_update`, `space_delete` | Tauri form |
| `commands/space-sync.commands.rs` | `space_sync_apply_remote_mappings` (`:40`) | `space_sync_accept_remote_mappings` | `apply` |
| | `space_sync_resolve_custom_space_mapping` (`:52`) | `space_sync_set_custom_space_mapping` | `resolve` not in the list |
| | `space_sync_tick` (`:81`) | `space_sync_compare` | `tick` → `compare` |
| `services/space-sync.service.rs` | `on_event` (`:393`) | `receive_event` | preposition |
| | `run_session` (`:737`) | `start_session` | `run` → `start` |
| | `send_kept_frames` (`:820`), `may_send` (`:1037`), `note_sent` (`:1044`), `outbox_kept` (`:328`) | removed (step 6) | — |
| | `handle_inbound` (`:831`) | `receive_frame` | `handle` → `receive` |
| | `tick` (`:1053`) | `compare` | `tick` → `compare` |
| | `SpaceSyncTickResult` (`:170`), `SpaceSyncTickPeer` (`:160`) | `SpaceSyncComparison`, `SpaceSyncPeerComparison` | the noun of `tick` |
| | `apply_remote_mappings` (`:1391`) | `accept_remote_mappings` | `apply` |
| | `resolve_custom_space_mapping` (`:1416`) | `set_custom_space_mapping` | `resolve` not in the list |
| `services/space-sync/apply.rs` | the module `apply` | `mapping` (`space-sync/mapping.rs`) | `apply`; a module for one concept has the concept's name (`docs/naming.md:186-187`) |
| | `ensure_spaces_exist` (`:37`) | `create_missing_spaces` | `ensure` not in the list |
| | `load_custom_space_descriptors` (`:102`) | `custom_space_descriptors` | `load` |
| | `apply_mappings` (`:140`) | `set_mappings` | `apply` |
| | `create_space_with_id` (`:518`) | `create_space` | preposition |
| | `merge_local_space_into_remote_id` (`:535`) | `move_space` | `merge` not in the list; preposition |
| | `apply_sync_event` and its helpers (`:172-506`), `cleanup_old_tombstones` (`:278`) | removed (step 6) | — |
| `services/network-channel.service.rs` | `exchange_with` (`:562`) | `connect_session` | preposition; `exchange` not in the list |
| `services/bluetooth-channel.service.rs` | `connect_for_session` (`:996`) | `connect_session` | preposition; first rename the endpoint method below (step 6) |
| `services/bluetooth-channel/endpoint.rs` | `connect_session` (`:180`) | `connect` | opens a link for either ALPN, as `NetworkChannelService::connect`; update the wrapper and paired-device identify caller (step 6) |
| `services/cli.service.rs` | `device_id` (`:690`) | removed (step 7) | — |
| | `write_change` (`:770`) | `update_quest_change` | `write` outside a repository |
| | `refresh_cli_reminder` (`:795`) | `update_reminders` | `refresh` |
| | `handle_focus` (`:811`), `handle_quest` (`:839`), `handle_space` (`:1239`), `handle_backup` (`:1281`), `handle_export` (`:1296`), `handle_import` (`:1324`), `handle_reminder` (`:1427`), `handle_device` (`:1462`), `handle_sync` (`:1577`) | `receive_focus`, `receive_quest`, `receive_space`, `receive_backup`, `receive_export`, `receive_import`, `receive_reminder`, `receive_device`, `receive_sync` | `handle` → `receive` |
| | `handle_device_pair` (`:1523`) | removed (step 7) | — |
| | `normalize_cli_checklist` (`:1060`), `normalize_future_template` (`:1070`) | removed (step 4, D8) | — |
| | `update_quest_from_cli` (`:1101`) | `update_quest` | preposition |
| | `sync_reminder_rows` (`:1235`) | removed: `update_reminders` does its job | `sync` not in the list |
| `services/backup.service.rs` | command `backup_preflight_import` (`:206`) | `backup_compare_import` | `preflight` not in the list |
| | command `backup_apply_import` (`:227`) | `backup_import` | `apply` |
| | `preflight_import` (`:355`) | `compare_import` | `preflight` not in the list |
| | `inspect_backup` (`:382`) | `open_backup` | `inspect` not in the list |
| | `apply_import` (`:417`) | `import_backup` | `apply` |
| | `write_zip` (`:736`) | `export_zip` | `write` outside a repository |
| | `extract_backup` (`:760`) | `open_zip` | `extract` not in the list |
| | `collect_conflicts` (`:927`) | `list_conflicts` | `collect` not in the list |
| | `resolve_space_map` (`:887`) | `space_map` | `resolve` not in the list; a query is a noun phrase |
| | `insert_space`, `insert_occurrence`, `insert_quest` (`:1010-1059`), `upsert_occurrence_for_import`, `upsert_quest_for_import` (`:1101-1171`), the checklist activity functions (`:693`, `:832-859`, `:1060-1100`, `:1231`) | removed: the import writes the space docs through the repositories (step 4) | — |
| `lib.rs` | `run` (`:264`) | `start` | `run` → `start` |
| `src/stores/quest.ts` | `fetchActiveQuest` (`:208`), `fetchQuests` (`:212`), `completeThroughToday` (`:261`), `setFocusQuest` (`:267`) | `findFocus`, `listQuests`, `completeOpenDays`, `setFocus` | store form: the verb of the command |
| | the checklist actions (`:297-345`) | removed (step 8) | — |
| `src/stores/space.ts` | `fetchSpaces` (`:42`) | `listSpaces` | store form |
| `src/stores/reminder.ts` | `getReminders` (`:31`) | `listReminders` | store form |
| `src/stores/backup.ts` | `preflightImport` (`:64`), `applyImport` (`:68`) | `compareImport`, `importBackup` | store form |
| `src/stores/space-sync.store.ts` | `approvePendingSpaceSyncRequest` (`:195`), `resolveCustomSpaceMapping` (`:171`), `runSpaceSyncTick` (`:260`) | `acceptPendingSpaceSyncRequest`, `setCustomSpaceMapping`, `compareSpaceSync` | store form; verbs not in the list |
| `repositories/device.repository.rs` | `load_or_create_identity` (`:42`) | `update_identity` | `load`; `update` with "allow missing" (step 1) |
| | `load_or_create_secret_key` (`:79`) | `update_secret_key` (private) | `load` |
| | `save` (`:143`) | `update` (allow missing) | `save` |
| | `remove` (`:180`) | `delete` | `remove` is for a list that one item holds (step 1) |
| | `find_by_key` (`:207`) | `find(DeviceFilter::PinnedKey(key))` (the example of step 1) | preposition |
| | `key_matches` (`:217`) | `has_pinned_key` | a predicate starts with `is_`/`has_` |
| `repositories/channel.repository.rs` | `configure` (`:50`) | `update` | `configure` not in the list |
| | `note_address` (`:130`) | `record_address` | `note` (glossary "Words deliberately not used": note → record) |
| | `peers_with_channel_enabled` (`:142`) | `enabled_channel_peers` | preposition |
| `services/channel.service.rs` | `ChannelService::keep_serving` (trait; `network-channel.service.rs:677`, `bluetooth-channel.service.rs:411`) | `connect_paired_devices` | `keep` not in the list |
| `services/network-channel.service.rs` | `run_discovery` (`:310`) | `start_discovery_task` (`start_discovery`, `:659`, exists) | `run` → `start` |
| `services/bluetooth-channel.service.rs` | `run_exchange` (`:1043`) | `start_link_exchange` (`start_exchange`, `:767`, exists) | `run` → `start` |
| | `refresh_advertising` (`:1083`) | `set_advertising` | `refresh` |
| `services/device.service.rs` | `with_conn` (`:154`) | removed: the repositories are fields | preposition |
| | `save_paired_device` (`:1030`) | `update_paired_device` | `save` |
| | `refresh_network_lookup` (`:1126`) | `set_network_lookup` | `refresh` |
| `services/space-sync.service.rs` | `with_conn` (`:284`) | removed: the repositories are fields | preposition |
| | `close_sessions_without_channel` (`:419`) | `close_switched_off_sessions` | preposition |
| | `peer_reachable_now` (`:1491`) | `is_peer_reachable` | a predicate starts with `is_` |
| `commands/device.commands.rs` | `device_save_paired_device` (`:163`) | `device_update_paired_device` | `save` |
| | `device_channel_statuses` (`:207`) | `device_list_channel_statuses` | Tauri form |
| `services/cli.service.rs` | `open_db` (`:694`) | removed: the repositories are in `CliContext` | — |
| `src/stores/device.store.ts` | `savePairedDevice` (`:243`), `refreshChannelStatuses` (`:264`), `refreshAllChannelStatuses` (`:325`) | `updatePairedDevice`, `listChannelStatuses`, `listAllChannelStatuses` | store form |
| step 2 migration | folder name | `<number>_local_links` | the folder name of a migration (`00000000000030_quest_rank_key`) |

## 13. Open questions

The missing historical spike is not a start dependency. Its correctness
checks run at the start of step 4. CLI cancellation is specified in step 3
and local-row discovery in step 7. Their acceptance checks remain to be
executed during implementation; they are not open design questions.

The owner's domain-event correction resolves the event/display boundary;
A32 is withdrawn, A33 is decided, and A34's automatic choice was answered.
A34's exact ordering, A35 and the additional A19 renames are technical
choices under the owner's delegation. No unanswered product decision
remains in this polishing pass. The plan can proceed to implementation;
this document does not claim that implementation or validation has run.
The resolved-Loro behavior, migrations, pending-update persistence, backup
and cross-space selection remain correctness requirements. Check them with
temporary data while making the actual app and CLI work. Before using a
real user data folder, confirm migration and recovery on a disposable copy.
These are real-use checks, not a prerequisite automated test suite or a
CI/Snyk status. The working-version exit is the actual PC/phone/CLI flow
in section 2; no automated test phase is part of this stage.

## 14. Implementation record — 2026-12-02

The implementation is on this PR branch. The results below distinguish code
changes from actual runtime checks. They do not change the approval ledger.
Keep the PR a draft while the device-to-device checks remain incomplete.

### Actual working paths

- Both locked native builds succeeded on Linux x86_64:
  `cargo build --manifest-path src-tauri/Cargo.toml --locked --features cli-plane --bin fini`
  and
  `cargo build --manifest-path src-tauri/Cargo.toml --locked --features ui-plane,desktop-updater,devtools --bin fini-app`.
  Both builds reported warnings.
- All runtime writes used separate, disposable data folders with an explicit
  `FINI_DB_PATH`. Real user data was not used.
- Separate CLI processes created, changed, moved, completed, deleted and
  restored quests. They also changed and deleted spaces. Each write had a
  get or list readback.
- Repeating-day changes survived restore, move and source-space deletion.
  The checked days were November 30, December 1 and December 2, 2026.
- A running desktop showed CLI title changes, deletion, restoration and a
  space-name change without a restart.
- Description history first showed partial text operations. The corrected
  implementation reads complete changes and keeps their commit boundaries.
  Real CLI writes of `First description`, `Second description`,
  `Third description` and null returned complete earlier values.
- The final desktop startup compacted 15 update files into a full snapshot.
  A new CLI process still returned all three earlier description values.
  The final desktop also showed a later CLI title change without a restart.
- Real backup export, inspection, import and repeated import succeeded.
  The checked archive retained live and deleted quests, local reminders and
  Focus history. Repeated import did not add duplicate rows or document edits.
- A live repeating quest was exported from space `2`, moved and changed in
  space `1`, then imported with `--force`. The rebuilt CLI returned the backup
  title in space `2`, with the completed day still closed.

### Review corrections

Startup now calls purge through the selected-state comparison and writes a
snapshot for each loaded space. It keeps reminder rows for cancellation
before purge removes device rows. Orphan cleanup reads persisted alarm ids
before a repository read can remove those rows. Startup schedules snoozes
after that cleanup.

Backup import uses the shared comparison lock and advances the reminder
rules already scheduled by the app. An explicit live backup choice writes
the target before soft-deleting other known live copies. Source values,
day marks and Loro history remain stored.

The checklist editor resets its draft when the scope sheet closes or a
deferred write fails. The export dialog explicitly reads all spaces for its
counts. These two interaction fixes have source-review evidence only.

### Limits and checks not completed

- Two real desktop processes started with separate data and Network ports.
  Their devtools bridge timed out on returned evaluations, including a
  constant expression. Pairing did not complete. No authenticated session,
  bidirectional sync or equal peer vectors was demonstrated.
- Android tooling and a phone were unavailable. Bluetooth and persisted
  Android-alarm cancellation remain unverified on hardware.
- A deleted backup copy cannot become selected in a larger space id while
  another stored copy remains in a smaller id. Import now reports this
  conflict before writing that quest. It preserves A34 and the stored copies
  instead of reporting a false successful choice. This case is not supported.
- Startup snapshot compaction was exercised. The 30-day purge timing was
  not exercised with an aged quest. Historical archive import and the final
  concurrent losing-value history cases also remain unverified.
- The normal frontend typecheck still includes old test-source references
  to removed APIs. Those sources and the check configuration stay unchanged.
  A later direct bundle-build attempt was blocked by the tool's dependency
  scan size limit. The limit was not bypassed.
- CI, Snyk and automated test suites were not run for this stage. Scripts,
  skills and build orchestration were not changed. Two existing Rust test
  callers received only the constructor rename; their tests were not run.

## 15. Authorized local e2e follow-up

After the implementation record above, the owner requested local e2e runs,
kept the service-first command names, and approved fixes for the failures.
CI and Snyk remained outside this work.

The selected CLI, backup UI and Network tests now use the current commands.
The CLI rejects session-only mapping writes, as A15 requires. Its removed
outbox-count assertion was replaced with create/update readbacks from
separate CLI processes. Network delivery has its own two-app test; CLI
readback alone is not claimed as proof of peer delivery.

The shared helpers no longer call a sync tick. They wait for sessions and
state with read-only queries. The Network test pairs through Add Device,
approves Personal mapping, creates a quest on A and reads it on B, then
edits it on B and reads the change on A. It checks the id, title,
description and space, rejects duplicate selected rows, and confirms a
Network session on both apps. It does not force a comparison to make the
data arrive.

With a devtools-capability desktop build, the CLI build, Vite and Xvfb,
the final local runner command was:

```sh
npx --no-install playwright test \
  feature-plane-cli.spec.ts reminder-bridge.spec.ts backup-flow.spec.ts \
  channel-order.spec.ts two-test-devices.spec.ts \
  --config specs/e2e/playwright.config.ts \
  --project cli --project ui --project multi-device \
  --workers=1 --retries=0 --global-timeout=240000 \
  --output "$FINI_E2E_ROOT/test-results" --reporter=list,json
```

The run started at `2026-12-03T04:36:43Z`. The observed result was exit 0:
**16 passed, 0 failed, 0 skipped, 0 flaky**. This is the selected set,
not the full suite. Its JSON report and the earlier failed-run logs were
retained outside the repository. No production source changed during this
test follow-up, and the command names were not rolled back.

### Android on the requested VM

The Android app-start and Bluetooth specs now use the current read commands.
Playwright successfully listed their four platform/scenario cases. Listing
is not Android runtime evidence.

The requested local machine is a Hetzner Cloud VM. Read-only inspection
found no `/dev/kvm`, no AMD `svm` CPU flag, and no loaded KVM module.
A local container device-passthrough check returned exit 125 with:

```text
Error: stat /dev/kvm: no such file or directory
```

The existing Android runner requires this device before its two virtual
phones can run. No Android image build, APK install or emulator run was
started after this prerequisite failed. No other host or physical phone
was used. Android-to-Android e2e remains blocked, not passed or skipped
as a successful check.

### Full local suite and fixes

The owner then requested the full local suite and fixes for its failures.
The first full run on December 4 found **28 passed, 14 failed and 4
skipped**. The first blockers were seven `get_quests` calls, two
`create_quest` calls and five `space_sync_tick` calls.

The remaining specs now use the current commands and explicit quest-list
inputs. They observe automatic sync through read-only queries and the open
UI. They do not force a comparison or reopen Focus to make changes appear.
The notification checks keep the quest list open before each action. They
read durable snooze rows and check their 30-minute and one-day moments.

The next full run exposed a production defect: ending a mapping persisted
its end locally but did not send it through an existing session.
`SpaceSyncService::update_mappings` now forwards each removed mapping's
stored `SpaceSyncEnd` through `queue_for_peer`. The durable session-start
resend remains. The test checks the same end moment on both devices, new
approval, delivery of a quest created while sync was stopped, and a return
edit. It does not reconnect the devices to hide the defect.

Both native binaries were rebuilt successfully. The desktop build used the
devtools-capability wrapper. The complete runner used all configured
projects and spec files:

```sh
dbus-run-session -- npx --no-install playwright test \
  --config specs/e2e/playwright.config.ts \
  --workers=1 --retries=0 --max-failures=0 \
  --reporter=list,json --output "${FINI_E2E_ROOT}-results"
```

The environment selected the rebuilt CLI, desktop and Bluetooth mock broker
with `FINI_CLI_BINARY`, `FINI_APP_BINARY` and
`FINI_BLE_MOCK_BROKER_BINARY`. Vite and Xvfb supplied the desktop UI.
`FINI_E2E_VIRTUAL_PLATFORMS=linux` matched the platforms available on this
VM. Each app used disposable data; no production database was used.

The final full run started at `2026-12-04T06:21:40Z`. It returned exit 0:
**42 passed, 0 failed, 4 skipped, 0 flaky**, across 46 tests in 18 files:

- CLI: 11 passed.
- UI: 15 passed.
- Multi-device: 15 passed, 1 skipped.
- Device support: 1 passed, 3 skipped.

The four existing skips are Android app start, Windows app start, Android
Bluetooth pairing, and Bluetooth off/on with two real platform stacks.
The Linux Bluetooth mock-radio flow passed, including same-id delivery in
both directions. It does not prove a hardware radio or the Android stack.

The JSON counts agree with the runner totals. Reports, build logs and
Playwright artifacts are outside the repository in
`$HOME/.cache/agents/fini-full-e2e-dec04/` (`fix2.json`, `fix2.log` and
`fix2-results/`). CI, Snyk, unit suites and physical devices were not run.
No test was removed or newly skipped.

The existing mapping timestamp rule remains: a received end must be newer
than the local enabled moment. Equal whole-second timestamps preserve the
start. Equal-time stop/start, clock skew and concurrent re-enabling were
not validated or changed here. Direct peer-vector equality, Android alarms
and the other implementation limits recorded above remain unverified.
