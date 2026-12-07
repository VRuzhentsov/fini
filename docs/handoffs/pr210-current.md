# Fini / ble-gatt continuation checkpoint

## Start here

Continue Fini PR #210 on the named tracking branch `docs/sync-state-reconciliation`. Keep the PR a draft.

The SDK correction and its Fini integration now pass the software checks. Physical hot unpair and re-pair remains unverified on this source.

Read "Review and test state (2026-12-06)" first. It holds the current
blockers, major findings, test results and the rules for the next test round.
The sections after it are earlier BLE and SDK state.

### Publication checkpoint

The owner requested a commit and push of the pending updates so another
agent can continue. Use the current head of `docs/sync-state-reconciliation`
for the source. The local checkout is `~/.cache/agents/fini-sync-adr`.
The device-test builds used the dirty fixes based on `86e5957`; the later
space-command and list refactors have compilation evidence only.

Keep the fixes and refactors below; do not reset them.
The frontend build and full lint pass in the Android Podman image.
Android and Windows debug builds, scoped Android smoke checks, and Network
sync checks ran against these fixes. Read the results and limits below;
they do not prove all review findings fixed. Keep PR #210 a draft.

Next agent:

1. Start the requested review with `VRuzhentsov/ble-gatt#46`, frozen head
   `b4a786dc690bd52a89d9d66b4d52a12ce955d3b9`. Only metadata and source history
   were fetched in this turn; that review has not started. No SDK source changed.
2. Review the Fini changes and the validation limits below. Delegate the main
   implementation work; keep integration review and verification in the parent.
3. Preserve the three upstream documentation commits when publishing this
   checkpoint. The newest fetched upstream head was `d9654d1`.
4. Keep the legacy `device_identity.json` fallback unchanged until the owner
   authorizes its removal. The read-only review identified it as historical
   compatibility, not a requirement introduced by this PR.

Owner decisions made after the pause:

- Retire the four tests for removed checklist-ID/outbox behavior and adapt
  the remaining CLI tests to the approved new behavior.
- Restore checklist ticks on the collapsed Focus card. A repeating quest's
  tick changes only its shown day. This is implemented but not runtime-verified.
- Backend M6: the owner chose a new quest id when moving to another space.
  Move the day marks and remap reminders and Focus history to that id.
  Keep the old id's deletion record for sync, but hide it from Recently
  deleted. Source changes are present; runtime verification is still pending.
- Backend M8: the owner explicitly excluded this case. Leave the current
  upgrade merge behavior unchanged. No pre-upgrade sync requirement or
  timestamp-based first-merge rule is approved. The risk is accepted for
  this scope, not proved impossible by a device test.

The review corrections keep archive decoding strict, retain raw unreadable
records, block changes to unreadable quests, recover failed writes only
from disk, and compare foreign-key violations by logical keys. Frontend
move replies update ranks only and run in order; equivalent checklist
content keeps its drafts. These corrections compile as scoped above.

The owner approved automatic recovery after an interrupted migration:
use a durable ownership record and exact file hashes, and recover only
unchanged output owned by that database and migration. Existing unrelated
folders remain untouched. Implementation and crash checks are in progress.

The owner also approved updating and running only `com.fini.app.debug` on
the Pixel with its existing test data. No removal or release-app change is
approved for this fix-validation round.

The two frontend check containers were removed after the user resumed.
`fini-pr210-linux-checks` is a temporary container from the permitted Android
image, with Linux UI development libraries installed for the exact CI-feature
compile check. Remove it after validation. No volume was created.

Before the strict Clippy cleanup, the dirty tree passed `cargo check --manifest-path src-tauri/Cargo.toml
--locked --offline --no-default-features --features cli-plane,ui-plane,desktop-updater
--tests` in that container. This covers CLI test compilation, not test execution
or linking. The first pass found the new `Quest.moved_to` field missing in one
sync test constructor; the compile-only addition fixes it. The unused helpers
behind its dead-code warnings were then removed. The existing missing desktop
Sherpa library warning remains. A strict Clippy run found more blockers;
their scoped cleanup is in progress. This is not a green CI result.

Migration recovery source was reviewed and integrated. Its ownership record
holds the canonical DB path, migration, SQL-source hash and exact tree hashes.
It rejects a changed or unrelated tree. A failed SQL commit retains published
files and the record for recovery; it does not delete a tree that a file writer
could have changed after the final hash check. Cargo updated only Fini's direct
reference to the already-locked `sha2 0.10.9`. Crash checks are still pending.
Directory flush is Unix-only, and publication uses checked `fs::rename`, not
an atomic no-replace operation. These limits remain explicit.

M6 now has source changes for new ids, retained move records, device-row
remapping, move chains, and peer/startup retry when the destination is absent.
State selection uses the same move-record precedence as the repository.
Captured old notification rows are cancelled before events schedule the new
identity. Frontend identity replacement and raw backup-count correction are
present. `npm run build` and full `npm run lint` both pass in the permitted
Android Podman image after the frontend changes. This includes the file-size
and Rust structure gates. The CLI tests have the compile-only adaptations
for boxed quest commands. Parameter-object refactoring is in progress for
argument-count violations; all such lint suppressions are prohibited.
Android smoke checks ran on the updated APK. Windows and Android Network
pairing, Personal-space sync and independent restart readback also passed,
as recorded below. Other device regression checks remain pending.

Android fix-validation smoke (actual dirty source, not the earlier APK):

The owner requested no more screenshots. Continue with the documented
one-action devtools bridge or component-based Playwright flows and DOM/state
assertions (`docs/testing.md`, "Drive the running apps").

- Built with `ui-plane,devtools` in `localhost/fini-android-build:latest`.
  Package is `com.fini.app.debug`; version name is
  `0.3.21+dev.86e5957.fixes`. APK SHA-256:
  `8b710e7e4ccc066a0bf3ab189b42388999ae279d6fa4dc6d719fc5444bc7ab40`.
  Its certificate matches the installed debug app. Updated in place and
  launched `com.fini.app.debug/com.fini.app.MainActivity` successfully.
- Backed up the stopped debug database, WAL, SHM, docs and logs to
  `~/.cache/agents/fini-android-test-2/work/fixes-debug-before.tar` first.
  The baseline UI read has 623 projected rows and 620 unique quest ids.
  A blank first frame was followed by the populated Focus/list view; the
  Activity's 537 ms timing is not a measured UI-ready time.
- USB disconnected during the round. After the owner enabled wireless
  debugging, connected to `10.0.0.16:44253` and restored port 9223 forwarding.
  A background-webview bridge timeout occurred while another app was in
  front; bringing Fini forward restored bridge replies.
- FE M1: the unsaved `Fixes Android focus DRAFT` title stayed focused and
  unchanged across an unrelated quest update. Stored title stayed unchanged.
  Restored the draft to its original value before blur.
- Collapsed Focus checklist controls render: two checkboxes on the retained
  repeating fixture. Ticking and scope cancellation are not yet verified.
- M6: moving a new test quest Alpha to Beta returned a new id, kept the
  active editor on that id, resolved the old frontend id to it, hid the old
  source from normal and Recently deleted reads, and kept reminder ids while
  remapping their quest references. Focus-history SQL and day marks still
  need separate readback. An earlier reminder setup attempt without a due
  date failed; retained that failure separately from the successful run.
- Deliberate data changes: created `Fixes Android focus` and
  `Fixes Android unrelated`; renamed the latter with ` updated`; set the
  former's due date and moved it Alpha to Beta. Own test reminders were made.
- Debug crash buffer was empty at the first capture. Production APK paths
  and hashes match the pre-update capture. This does not prove private
  production app-data equality; those data were not read.
- Evidence is under `~/.cache/agents/fini-android-test-2/evidence/`, with
  `fixes-android-*`, `fixes-release-before.txt`, `fixes-release-after.txt`,
  and `fixes-source.patch`. No Android uninstall or production launch ran.

### Android and Windows Network validation (2026-12-06)

The owner requested immediate Android and Windows testing, without screenshots.
The Pixel used `com.fini.app.debug` over USB. Windows used only
`~/.cache/agents/fini-winbuild/e2e/fini-app.exe`, with the database, app data
and WebView2 profile under `~/.cache/agents/fini-win-test/fixes-86e5957/`.
Windows binary SHA-256:
`8ca9cf178e5203493159bad950a402c39fc2dac0eb95b5838b8f17b055c3ec5d`.

Used the existing Playwright specs and physical TCP providers. No test or
automation script was added. The runner used the existing dependency volume
through its Windows UNC path. A tree comparison showed that its e2e files
and `src/utils/` matched the checkout, except for the unused BLE helper.
Both apps ran the current fixes, not the runner volume's app binaries.

Command: `node node_modules/@playwright/test/cli.js test
specs/e2e/multi-device/tests/personal-space-sync.spec.ts
specs/e2e/multi-device/tests/zz-personal-space-live-quest-sync.spec.ts
--config specs/e2e/playwright.config.ts --project=multi-device
--grep 'device can request Personal|already mapped Personal|live Personal quest|second live Personal quest'
--reporter=list,json --trace off`.
The physical target setting was
`FINI_E2E_TEST_DEVICES=desktop=windows@tcp:9224,phone=android@tcp:9223`.
Run folders, JSON reports and Playwright output were directed to the isolated
`evidence/` folder, outside the source checkout.

- Initial runs passed both selected Personal-space tests and both live UI
  tests. The flow paired through Add Device and approved Personal-space sync.
  A Windows-created quest reached Android; an Android edit reached Windows.
  UI-created quests reached the peer's Focus/list without another approval.
- Before the cold restart, two Windows processes at the approved test path
  were found and closed. Verified that no Windows Fini process or Android
  debug process remained. The final run used one Windows process.
- Started Android while Windows stayed stopped. Its three new test records
  matched the complete pre-stop API records byte for byte. Stopped Android,
  started Windows alone, and obtained the same match there. This proves
  local restart persistence without recovering the records from the peer.
- Started Android again and reran the four selected tests against the one
  Windows process. Result: **4 passed (24.8 s)**, exit 0; JSON reports zero
  skipped, unexpected or flaky results. Pairing and mappings survived restart.
- Final API snapshots contain six deliberate test quests. Complete records
  match between devices, including ids, titles, ranks and timestamps.
- Evidence: `~/.cache/agents/fini-win-test/fixes-86e5957/evidence/` holds
  `restart-sync-current.json`, `restart-sync-results/`,
  `phone-sync-before-restart.json`, `phone-sync-after-restart.json`,
  `windows-sync-before-restart.json`, `windows-sync-after-restart.json`,
  `phone-sync-final.json`, `windows-sync-final.json` and the tested source patch.
- Closed the Windows test app, saved its log, restored the original global
  `Fini.log`, and verified the backup and restored SHA-256 both equal
  `ddbe97428e62223547319e00da1489bd8faaf9023ffd5613724597c26b528ab7`.
  Removed the round's Windows build container; no round container remains.
  No new volume was created or inherited volume removed. Android debug stays
  open; no uninstall, release-app launch or device-security change ran.
- Production Android APK hashes still match the pre-update capture. This
  does not prove private production app-data equality. The crash buffer
  includes older system entries; the time-filtered current-round capture is
  separate. No screenshots were taken.

Limits: this proves the selected Network/Personal-space flows only. Bluetooth,
cross-device new-id moves, day-mark and Focus-history remapping, migration
crash recovery, performance and the other review regressions are not covered
by these four tests. The crate-wide `warnings = "deny"` change was removed
at the owner's request; keep that change out of this PR.

### Code cleanup after the Network run

The owner then approved the space-command cleanup and a refactor of
`QuestRepository::list`. Delegated implementation removed the redundant
`update_space` wrapper and unused injected dependencies. The list refactor
moved occurrence loading and day projection into `QuestRepository::read_list_rows`
and uses `HashMap::entry` for the existing per-space occurrence cache.
Filtering, projection, ordering, paging rejection and the prior fixes were
preserved in review. These changes are not in the binaries tested above.

Parent verification passed `rustfmt --check --edition 2021` on both changed
files and `git diff --check`. In `localhost/fini-winbuild:local`,
`cargo xwin check --manifest-path src-tauri/Cargo.toml
--target x86_64-pc-windows-msvc --locked --offline --no-default-features
--features cli-plane,ui-plane,desktop-updater,devtools --tests` passed.
This compiles test code; it does not run the tests or verify app behavior.
The existing missing Sherpa library warning remains.

The first offline check lacked the Git dependency cache; a locked online
retry fetched it. That retry then stopped because the injected Playwright
capability had no matching `devtools` feature. The final command above
included that feature and passed. No source fix or suppression was used
for either setup failure. No commit or push was made.
The temporary container `fini-pr210-refactor-check` was stopped after checking.
Removal was initially blocked by unattended approval policy. It was then
removed during the owner's publication request; no round container remains.

### Earlier review notes

Scope correction from the owner: Fini has no supported space-merge use case.
Do not expand M6 into space merging, hidden source spaces or retained source
mapping designs. M6 covers moving quests between spaces and their references.
The existing mapping helper is not a new work item or a blocker for this scope.

- Backend worker edits: invalid record/folder handling (M1), migration
  folder preservation and cleanup (M3), foreign-key checks (M4), checklist
  delimiter space, and vector update handling (M9).
- Frontend worker edits: M1-M4 in `src/stores/quest.ts`, `QuestEditor.vue`,
  and `FocusView/ActiveQuestPanel.vue`; communication docs also changed.
- CI worker edits: `scripts/ci-gate.mts` and
  `src-tauri/src/services/cli/tests.rs`. The CLI test diff is large; inspect
  it for preserved test intent before validation. A stop was requested for
  the last running worker. The other two workers had already ended.
- Parent edits: remove destructive cleanup from read paths (M2); narrow
  reminder SQL reads, group state reads, compare values directly, and skip
  unchanged comparison passes (M5); clear old destination day marks on
  moves (M7); skip empty outgoing updates (M9); run periodic file comparison
  on mobile too (M10). These changes need review and real checks.
- Backend M6's new-id move behavior remains to be implemented. Backend M8
  is excluded by the owner. Backup count mismatch, deferred docs/e2e work, and hand-off
  removal before merge still need assessment.

Continue by inspecting the full working diff and worker changes. Check the
12 GB free-disk gate before builds. Use only the permitted Podman images.
Preserve the production Windows and Android data. Keep PR #210 a draft.
The Android debug app still holds the migrated 620-quest test fixture and
is stopped. The completed Android round below tested the old code, not
these unverified fixes.

Test state: all known defects re-confirmed on `721e79b`, round 3 (Windows).
No defect is fixed on this head. Android round 2 now ran on the Pixel 6 Pro:
migration ran once, all 620 quest ids and 5 spaces were kept, 132 alarms
were scheduled on each start, and frontend M1 and M2 were confirmed.
See "Android round 2: device results (2026-12-06)" below.

Android testing uses only `com.fini.app.debug`. The user rejected alternative
test identities. The previously created alternative package was uninstalled,
and its absence was verified.

Current Android state: after the owner explicitly approved removal by the
agent, only `com.fini.app.debug` was removed. Android round 2 then installed
`main` `cd8fe8f`, seeded 620 quests, and updated to PR `721e79b`. The debug
app now holds migrated test data and is stopped. Mobile checks changed one
test quest title and one quest's order. All seven release APK paths and
hashes matched before removal, after removal, and after the test round.
This does not prove equal private release data bytes.

Earlier state: the user explicitly approved removal of the old debug app and its data.
That app was removed. A fresh current ARM64 debug build was installed
successfully through wireless ADB. The APK hash on the phone matches the
built APK. Release APK paths and hashes stayed unchanged before removal,
after removal and after installation. This does not prove equal private data
bytes. No app launch, wake or runtime acceptance is claimed.

The new APK used the normal frontend, Rust, Kotlin and Gradle build path,
with locked/offline Cargo dependencies and the existing debug signing key.
No signing key was generated or changed. The former original-key blocker
is resolved for this fresh installation; further key discovery is not needed.
The earlier five-key audit remains historical evidence, not a current blocker.
The [Android procedure](../android.md#packages-and-runtime) distinguishes an
update that keeps debug data from an explicitly approved fresh installation.

The SDK change is published in draft `VRuzhentsov/ble-gatt#46`. Fini's exact dependency is in the app and broker manifests and lock files:

- [App manifest](../../src-tauri/Cargo.toml) and [lock file](../../src-tauri/Cargo.lock).
- [Broker manifest](../../ble-mock-broker/Cargo.toml) and [lock file](../../ble-mock-broker/Cargo.lock).

All eight direct SDK entries select the same published change. The integration preserves the existing iroh dependency and package-lock file. Cargo changed one Windows dependency edge between packages already in the app lock; Windows execution remains unverified.

## Review and test state (2026-12-06)

### Head

- Reviewed and tested head: `721e79b`. Merge base with `main`: `cd8fe8f`.
- The backend and frontend reviews are static. Windows and Android tests ran
  debug builds of this head.

### Blockers

Paths are relative to `src-tauri/src/` for Rust.

- **CI B1:** the CLI tests do not compile with the CI features.
  `services/cli/tests.rs` (unchanged from `main`, compiled through
  `cli.service.rs:1375-1377`) calls removed functions `handle_quest`,
  `handle_space` and `handle_import`. CI uses
  `BE_FEATURES = 'cli-plane,ui-plane,desktop-updater'`
  (`scripts/ci-gate.mts:25`, `be-compile` `:298`, `be-unit` `:303`). The
  "147 passed" run below used `ui-plane,devtools`, which does not compile
  `cli` (`services/mod.rs:17-19`). Check with
  `cargo test --features cli-plane,ui-plane,desktop-updater --no-run`.
- **CI B2:** `npm run lint` fails on the custom ci-gate checks.
  `scripts/ci-gate.mts:279` (`FileNameRule`) accepts only `.repository.rs`
  in `repositories/`; `:256-260` (`ImplRule`) requires the removed
  `Repository` trait. Plan §3 "Deferred tooling cleanup" is not done.

### Major findings: backend

- **M1:** one invalid record or one stray folder stops the data source, the
  app start and every CLI command. `loro-space-doc.data-source.rs:106-125`,
  `:242-253`, `:303-327`; `lib.rs:420`.
- **M2:** orphan cleanup uses the stale in-process doc cache and deletes the
  other process's new rows. `space.repository.rs:19-35`,
  `quest.repository.rs:245-273`, `reminder.repository.rs:17-27`.
- **M3:** migration 32 deletes an existing `spaces/` folder.
  `services/db/space-docs-import.rs:190-198`.
- **M4:** the full foreign-key check at each open stops the app and the CLI on
  any old violation. `services/db.service.rs:290-327`.
- **M5:** the 1 s comparison costs a full CPU core and stalls the UI with many
  quests. `lib.rs:556-576`, `space-sync.service.rs:1139-1217`,
  `space-sync/state.rs:17-50`, `reminder.repository.rs:84`.
- **M6:** among deleted copies, the smallest `space_id` wins, so restore uses
  stale data and purge removes newer edits. `quest.repository.rs:23-37`.
- **M7:** a move between spaces keeps stale day marks in the destination.
  `quest.repository.rs:450-494`.
- **M8:** at cutover, edits and deletes not yet synced are settled by Loro
  peer order, not `updated_at`. `services/db/space-docs-import.rs:200-237`.
- **M9:** the vector exchange sends updates on any unequal vector and writes
  redundant update files. `space-sync.service.rs:1029-1053`.
- **M10:** on Android, update files are compacted only at app start.
  `lib.rs:555`.

### Major findings: frontend

- **M1:** any quest event resets unsaved text in the open Focus editor.
  `src/stores/quest.ts:222-226`, `src/components/QuestEditor.vue:44-50`.
- **M2:** a drag move snaps back; a rebalance costs 2N IPC calls.
  `src/stores/quest.ts:321-329`.
- **M3:** per-quest events are not batched; the deleted list is read on every
  event after one visit. `src/stores/quest.ts:257-299`.
- **M4:** in the Focus panel, a closed scope sheet leaves the unsaved
  checklist edit on screen. `src/components/FocusView/ActiveQuestPanel.vue:59-64`, `:274-278`.
- **M5:** the collapsed Focus card has no checklist ticks.
  `src/components/FocusView/ActiveQuestPanel.vue:225-227`.
- **M6:** architecture and feature docs are out of date.
  `docs/architecture/communication.md:51`, `specs/backup/README.md:19-37`,
  `specs/space/README.md:12`.
- **M7:** hand-off files are committed under `docs/handoffs/` (this file and
  `pr210-physical-worktree-wip.patch`). Move them out of the repository
  before merge.
- **M8:** e2e tests do not cover migration, delete against edit, peer alarm
  cancel or other-version status. `specs/e2e/`.

### Test results

Windows round 1 (`v0.3.21` CLI data, PR debug app and CLI): PASS.

- Migration 32 ran once on first start and wrote `snapshot.bin` for each
  space. A second start did not run it again.
- Quests, day marks, plain descriptions, 6 reminders and 3 Focus rows match
  the `v0.3.21` dump. The old tables are unchanged; `integrity_check` is ok.
- CLI-started migration, 5 CLIs plus the app at the same first open,
  downgrade guard (exit 5), Windows paths with spaces and accents, old
  format 3 archive: PASS.
- CLI write to app UI: 189-1039 ms. 520 CLI writes with a parallel reader
  during compaction: 0 errors.

Windows round 2 (`main` debug app data, PR debug app):

- `main` app data to PR app: PASS, 24 of 24 records equal, except the
  trailing space.
- Reminders: a migrated reminder fired; reminders of CLI-completed and
  CLI-deleted quests did not fire. PASS. The toast on screen was not checked.
- Backup export (format 4) and import into an empty data folder: PASS,
  76 of 76 records equal.
- Confirmed by running: backend M1, M2 (space and Focus rows), M3, M4, M5, M7;
  frontend M1, M2.

Windows round 3 (`main` `cd8fe8f` debug app data, PR `721e79b` debug app and
CLI). The head did not change since round 2, so no fix was expected.

| Item | Verdict |
|---|---|
| Upgrade from `main` app data to the PR app | PASS. Migration ran once; 22 of 25 records equal, the other 3 differ only by the trailing space. |
| Trailing space | CONFIRMED, on checklists made through app IPC and through the CLI |
| Backend M1 (stray folder, one invalid record) | CONFIRMED: app exit 101, CLI exit 5 |
| Backend M2 | CONFIRMED: a) 4 of 4; b) 16 of 40 spaces lost; c) 8 of 40 Focus rows lost |
| Backend M3 | CONFIRMED, both variants (older `fini.db` restored, `fini.db` deleted) |
| Backend M4 | CONFIRMED before and after migration, CLI and app |
| Backend M5 (4 930 quests) | CONFIRMED and severe. The second start is as slow as the first. |
| Backend M7 | CONFIRMED |
| Frontend M1 | CONFIRMED |
| Frontend M2 | CONFIRMED in store state, small and large data |
| Backup round trip | PASS, 97 of 97 records equal. Count mismatch CONFIRMED (50 against 49). |
| Failed migration leftover | CONFIRMED |
| Compiler warnings | Unchanged: app 16 against 1 on `main` (only the LNK4099 linker note); CLI 148 against 40 |

Backend M5, round 3 measurements:

| Measure | `main` app | PR app |
|---|---|---|
| Launch to devtools bridge answers | 2.4 s | 47.0 s (1st start), 44.2 s (2nd start) |
| Launch to quests shown | 4.2 s | 49.3 s (1st start), 46.4 s (2nd start, already migrated) |
| Idle CPU after a 20 s settle | 0 % | 95-96 % of one core; 95 % at the 2nd start |
| Working set | 56 MB | 1.11 GB at first paint; 1.49-1.53 GB idle; 1.78 GB at the 2nd start |
| `space_list` from UI (p50 / max) | 2 / 3 ms | 2 / 3 ms |
| Find Focus from UI (p50 / max) | 30 / 41 ms | 199 / 226 ms |
| Full quest list from UI | 73 ms | 244 ms |
| UI title edit | 7, 3, 3 ms | 39 368 ms, 36 706 ms |
| UI drag move (`moveQuest`) | - | 23 815 ms |
| CLI title edit to UI | no live refresh (no baseline) | 19.0 s, 19.6 s, 18.3 s (CLI itself 447-469 ms) |

New findings in round 3:

- **The slow start (46 s) is not the migration.** With 4 930 quests, the
  already migrated second start also takes 46 s. During that time the
  devtools bridge does not answer, and the log has no line between the last
  Loro export and the network listener. The cause is a step in the setup hook
  or before the first window load (for example the first reconcile or
  reminder scheduling over all quests), not migration 32.
- **`main` has no baseline for the CLI-to-app delay.** In the `main` app, a
  CLI title edit is returned by `get_quests`, but the screen still showed the
  old title after more than 100 s. The PR adds this refresh: 0.2-1 s on small
  data, about 19 s on 4 930 quests.
- **The M2 loss amount varies with timing.** M2b lost 16 of 40 spaces
  (round 2: 11). M2c lost 8 of 40 Focus rows (round 2: 3).
- **The failed migration leaves `snapshot.bin` files.** After the M4 failure,
  the SQL rolls back (`max(version)` stays `00000000000030`), but `spaces/`
  keeps 4 `snapshot.bin` files in each data folder.
- **The backup count mismatch comes from a quest with a copy in two
  spaces.** The M7 quest has a copy in space 1 and in space 3. The manifest
  and `fini import --inspect` count copies (50); `backup_import` counts ids
  (49).
- **The trailing-space fix must not trim a real double trailing space.** The
  control quest `"Line with two trailing spaces  \nnext line"` kept its double
  trailing space after migration. A fix that trims all trailing whitespace
  breaks this quest. Remove only the one space before `<!--k=`.

Not covered in round 3: CI B1 compile check; backend M6, M8, M9, M10; the M2
reminder-row case; device sync; the toast on screen; Windows ARM64.

Android round 1 (Pixel 6 Pro, `main` `cd8fe8f` to PR `721e79b`, update
install): PASS, except the trailing space.

- Migration ran once. 5 of 5 spaces and 20 of 20 quests are kept, with
  repeating days, reminders and Focus.
- After the update, the PR scheduled exactly 4 alarms, with no duplicates
  after the second start. No crash.

Android round 2 first attempt (`main` `cd8fe8f` to PR `721e79b`): NOT RUN
ON THE DEVICE. The phone (serial `19141FDEE00BBU`) did not show in
`adb devices` during a 40 min poll (40 of 40 polls "device not found").
No adb command reached the phone. The continuation below completed the
device checks. Evidence is under `~/.cache/agents/fini-android-test-2/`.

- Ready for the next try: debug APKs `apk/main-cd8fe8f.apk` (SHA-256
  `504aacbc…`) and `apk/pr-721e79b.apk` (SHA-256 `266c42ec…`), the PR Linux
  CLI `bin/fini`, and seed SQL `scripts/seed.sql` (round 1 data) plus
  `scripts/bulk.sql` (600 quests over 5 spaces, 620 quests in total).
- Off-device result (not an Android result): the PR Linux CLI migrated a copy
  of the 620-quest `main` DB (`scripts/cli-migrate.sh`,
  `evidence/cli-offline-migrate.txt`).
  - Migration once: PASS. One row each for 31 and 32; the second run did not
    make `spaces/` again.
  - Time: first command with the migration 513 ms; second command 220 ms.
  - Space order and quests: PASS. A plain double trailing space and unicode
    are kept.
  - Trailing space on checklist lines: still present (known defect).
- Unchecked on the device at the first attempt (results now follow below):
  - alarms scheduled (`dumpsys alarm`);
  - crashes in logcat;
  - startup time and `dumpsys meminfo` with 620 quests;
  - frontend M1 and M2 on mobile;
  - migration once, space order and quests on the device.
- Steps to finish the round when the phone is connected (paths relative to
  `~/.cache/agents/fini-android-test-2/`):
  1. `adb -s 19141FDEE00BBU shell pm list packages com.fini.app.debug` must
     be empty. Record the `com.fini.app` hashes (`pm path` and `sha256sum`,
     `dumpsys package` lastUpdateTime).
  2. `adb install apk/main-cd8fe8f.apk`, start the app once, stop it. Pull
     `fini.db` through `run-as`, apply `scripts/seed.sql`, then
     `scripts/bulk.sql`, push it back and compare the SHA-256.
  3. Start `main` twice. Then `adb install -r apk/pr-721e79b.apk`. Start the
     app; measure `am start -W` and `dumpsys meminfo com.fini.app.debug`;
     collect `dumpsys alarm` and the logcat crash buffer. Start it a second
     time. Pull the data and read it back with `bin/fini`.
- Leftover Podman volumes from this round (removal was blocked): the owner
  can run
  `wsl -d podman-machine-default -- podman volume rm fini-android-target fini-android-test2-src`.

#### Android round 2: continued check (2026-12-06)

At 17:40 EST, the local branch and the remote PR head were `671071b`.
The PR was open and remained a draft. The source under test is still
`721e79b`; no fixes were made.

- The owner was asked to connect the phone, accept USB debugging, and
  remove only `com.fini.app.debug` by hand.
- `~/.cache/agents/android-phone/platform-tools/adb.exe devices -l` showed
  only `List of devices attached`, with no device rows. Android round 2
  remains blocked. No install, app start, package removal, or device data
  change ran. The release package hashes could not be read without the phone.
- C: had 17,210,363,904 free bytes, above the 12 GB stop limit.
  No build ran, and no container or volume was created.
- The prepared files still exist. Their SHA-256 values are:
  - `apk/main-cd8fe8f.apk`:
    `504aacbcf1a1de3b3326933351cb0ac46c33696de4b2dcadcb076de659ea9e14`.
  - `apk/pr-721e79b.apk`:
    `266c42ecc7c187aaf3fb1e00e509b856694d0ab57f7677f522c65b672f4545b1`.
  - `bin/fini`:
    `decb350f36063ab5519d5f53aa8eea2728d5447c40a6ecac53f2146bb6d47f05`.
- `gh pr checks 210 --repo VRuzhentsov/fini` showed the app CI jobs as
  skipped, Snyk security as failed, and Snyk code as passed. These are remote
  check results, not new test runs. CI B1 and B2 were not run again.
- Backend M6, backend M8, and frontend M5 still need the owner's decisions.

At 17:42 EST, adb detected `19141FDEE00BBU` as `device` (Pixel 6 Pro).
`pm list packages com.fini.app.debug` returned `package:com.fini.app.debug`.
The test remains blocked until the owner removes the debug app by hand.
Do not install `main` over the migrated PR data. No install or removal ran.

The release package was read only. `dumpsys package com.fini.app` showed
version `0.3.21`, version code `3021`, and last update `2026-11-24 00:53:13`.
SHA-256 values before any test install:

| Release APK | SHA-256 |
|---|---|
| `base.apk` | `cb8199a22f577b1c05a04bf2d5df6d06458f568a7a6668920e6e027de7ee11af` |
| `split_config.arm64_v8a.apk` | `df775559c522c63e90a0ba05c4909ac12d43d3fc320a55fc9100008406a0f1ae` |
| `split_config.en.apk` | `1b65f3cf608514a8dde5c39a8c0fb251d7a63a8b554193741900eb4643ee2227` |
| `split_config.fr.apk` | `dc7a3088d1836412e47c50a72b408f6994385492968cd334c82d3a0bcc37eaea` |
| `split_config.uk.apk` | `7f936208b8bd82c04326807fdc2564c9e444257cda8ffb6549d38d9cbb24b01e` |
| `split_config.xxxhdpi.apk` | `c29ff1611e45bfad4305975c9fc5be9f81f5d5b93508a317576fd616d71bfe69` |
| `split_config.zh.apk` | `4d21818a819c1cf4eb02be4221e1ba94c05f786f11e9bda4c49f3b4f9b28f420` |

Read the release APK paths and hashes again before and after the device test.
These APK hashes do not prove equal private data bytes.

#### Android round 2: device results (2026-12-06)

The owner then explicitly approved removal by the agent. Only
`com.fini.app.debug` was removed, and its absence was checked. The release
APK hashes matched before and after removal. The device checks ran from
17:48 to 18:03 EST on Pixel 6 Pro `19141FDEE00BBU`, over USB.

Both APKs identify as `com.fini.app.debug`. Their versions are
`0.3.21+dev.cd8fe8f` and `0.3.21+dev.721e79b`, with version code `3021`.
Both have certificate SHA-256
`e275d84dd02ff36e04b4e13b11f7fa8cf8f23f5a4776dfbd9ae392f34ec5e517`.
The APK hashes match the prepared files recorded above.

Procedure: install `main`, start it once, stop it, and pull `fini.db` with
`run-as`. Apply `scripts/seed.sql` and `scripts/bulk.sql` to the copy in
Podman. Copy it back while the debug app is stopped. The local and phone
DB SHA-256 values both were
`e46a8b2a6e164db80d27bac49aa57e78f76c139888e69c039a954bf4611736d5`.
Start `main` twice, stop it, then install the PR APK with `adb install -r`.
Start the PR app twice. Save the stopped app's DB, WAL, SHM, space files,
and logs after each PR start. Run the PR Linux CLI on the first saved copy
inside `localhost/fini-android-build:latest`, not on the live phone data.

| Check | Result |
|---|---|
| Migration once | PASS. Version 31: `2026-12-06 22:51:56`; version 32: `2026-12-06 22:51:57`. Both timestamps are unchanged after the second start. All three saved DBs pass `integrity_check`. |
| Spaces | PASS. All 5 ids, names, and orders are kept: Personal, Family, Work, MigTest Beta, MigTest Alpha. |
| Quests | PASS for all 620 ids. Both the phone UI command and the PR Linux CLI return the same 623 rows (620 ids plus 3 completed repeating days). |
| Stored SQL | The old quest, space, and occurrence rows are unchanged after migration. Each two-way `EXCEPT` comparison returns 0 differences. |
| Non-repeating fields | All 558 quests match their old fields after the known checklist marker change and the energy/priority name conversion. The 121 checklist descriptions keep the known extra space. |
| Repeating quests | All 60 bulk repeating quests keep their non-description fields. Shown checklist ticks are day-specific, not the stored template ticks. The daily control keeps completed days 12-03 and 12-04, and its 12-05 title edit. The weekly control keeps the completed 11-29 day and active 12-06 day. |
| Trailing space | CONFIRMED. `MT one-time checklist` becomes `Pack list:\n- [x] passport \n- [ ] charger \n- [ ] snacks `. Plain double trailing spaces and `café ✓` are kept. |
| Reminders and alarms | PASS for scheduling. `main` has 136 reminder rows after startup; the PR has 132. The four removed rows belong to completed, non-repeating quests (Bulk 126, 252, 378, 504). Both PR starts have exactly 132 active debug-package alarms, not 264. |
| Panic and crash checks | No Rust panic in the collected PR logs. The crash-buffer reads for both debug process ids are empty. BLE scan permission errors are present. |
| Frontend M1 | CONFIRMED on mobile. Unsaved Focus text is lost after an unrelated quest update; see the trace below. |
| Frontend M2 | CONFIRMED in mobile store state. A move returns to the old position when the command resolves; see the trace below. |
| Release app | PASS for APK preservation. All seven APK paths and hashes are unchanged after the round. No release install, removal, launch, or private data read ran. |

PR startup and memory, with 620 quests:

| Measure | First PR start | Second PR start |
|---|---|---|
| `am start -W` Activity `TotalTime` | 410 ms | 452 ms |
| Host time to Vue root and quest text, sampled through the bridge | Not ready at 7.552 s; ready at 9.583 s | Not ready at 7.584 s; ready at 9.604 s |
| `dumpsys meminfo` total PSS | 343,813 KiB | 327,045 KiB |
| `dumpsys meminfo` total RSS | 501,976 KiB | 484,156 KiB |
| `top` process CPU sample | 0.0% | 3.3% |

The Activity time is not the time to show quests. The bridge times include
host command time and a first 4 s request timeout. They are sampled bounds,
not exact first-paint times. The CPU values are single samples, not an
average. The `main` frontend needed a diagnostic module import during the
check, so this round has no equal natural-start UI baseline for `main`.
These 620-quest measurements do not replace the Windows 4,930-quest M5 test.

Frontend M1 trace (`evidence/device-r2-fe-m1.json`):

```text
Focus title: Bulk 140
Type with no blur: Bulk 140 TYPED-NOT-SAVED; focused=true
After 3 s, no other write: same text; focused=true
Update another quest: MT no description (Android r2 edit)
After 3 s: Bulk 140; focused=true
```

Frontend M2 trace (`evidence/device-r2-fe-m2.json`):

```text
moveQuest(last, {before: first}); old position 558
900 ms: optimistic position 0
1017 ms: command resolves; position 558
1077 ms: sampled frame; position 63
2518 ms: settled position 63
```

The trace proves the store result. It does not prove a painted frame at
position 558 or a native drag gesture. The final position follows the
active display sort, not position 0.

Evidence is under `~/.cache/agents/fini-android-test-2/`:

- `evidence/device-r2-apk-identity-verified.txt`: package versions and certificates.
- `evidence/device-r2-quest-field-comparison.json`, `device-r2-data-summary.json`,
  and `device-r2-recurring-comparison.json`: field and day readback.
- `evidence/device-r2-alarms-summary.json` and the `*-alarms-debug-only.json`
  files: active alarm counts from the full dumps, not cancellation history.
  The earlier `*-alarms.txt` files are truncated views; do not count from them.
- `evidence/device-r2-pr-start1-*` and `device-r2-pr-start2-*`: launch,
  readiness, memory, CPU, and crash evidence.
- `evidence/device-r2-release-verification.json`: the seven unchanged release APK hashes.
- `work/device-r2-main-before-update.tar`, `device-r2-pr-after-start1.tar`,
  and `device-r2-pr-after-start2.tar`: stopped debug data with WAL and SHM.

Remaining limits: notification delivery and visible toast are not proved.
`POST_NOTIFICATIONS` is denied on this fresh debug install; no permission
was changed. Device sync, the 500-file compaction case, CI B1/B2, and the
owner decisions remain outside this run. No fix was made. No Windows app
ran. No build or named volume was created. The temporary phone seed copy
was removed. C: had 17,184,788,480 free bytes at the end, above the stop limit.
The debug app remains installed and stopped with the test data.

Confirmed by running, minor:

- Trailing space on each migrated checklist line:
  `services/db/space-docs-import.rs:274-286`. Windows app path, Windows CLI
  path and Android.
- A failed migration leaves written `spaces/<id>/snapshot.bin` files
  (`r2/d-m4/spaces`). With M4 the folder stays for good.
- Backup count: the export manifest says `quests: 52`, the import says
  `quests: 51`. The manifest counts copies in each space (the M7 quest has
  two); the import counts ids.
- Build warnings on the Windows MSVC target: app (`ui-plane,devtools`) 16
  against 0 on `main`; CLI (`cli-plane`) 148 against 40. Windows-only
  `unused import: File` at `repositories/loro-space-doc.data-source.rs:2`
  and `services/db/space-docs-import.rs:4`. CLI build:
  `unexpected cfg condition name: mobile` at `services/reminder.service.rs:5`.

Not reproduced:

- Backend M2 for reminder rows. 30 CLI-created dated quests all kept their
  reminder. The 1 s compare reloads docs before it reads reminders. The
  resume reconciler path needs a system resume.

Not covered:

- Backend M6, M8, M9, M10 (Android 500-file compaction was not exercised).
- Device sync over iroh or Bluetooth on this head.
- The `v0.3.21` desktop app, Windows toast on screen, Windows ARM64.
- Android data seeded through the UI or IPC, and Android UI readback.

### Evidence

Windows logs are under `~/.cache/agents/fini-win-test/` (round 2 in
`r2/logs/`, round 3 in `round3/logs/`). Android evidence is under
`~/.cache/agents/fini-android-test/` (round 2 in
`~/.cache/agents/fini-android-test-2/`). The items below are from round 2;
the round 3 confirmations follow them.

**Backend M1, stray folder.** Migrate a copy, then `mkdir spaces/tmp`.

```text
CLI (every command): missing text: name            exit 5
App: panicked … Failed to setup app: error encountered during setup hook:
     missing text: name                             exit 101
```

**Backend M1, invalid record.** With `loro-crdt@1.19.1`, write one update
that sets a quest's `energy` to `"tiny"`.

```text
CLI quest list --space-id 3 (other space): invalid quest energy   exit 5
App: setup panic                                                  exit 101
```

**Backend M2.**

- a) Run `fini space create` while the app runs, then call `space_list` in
  the app at once. 4 of 4 tries: the row is gone, `spaces/<id>` stays,
  `space update --id <id>` gives `space … not found`. Control: 3 creates with
  no app list in 2 s all stay.
- b) The app creates 40 spaces while `fini space list` runs in a loop
  (52 runs): 29 rows stay, 40 folders exist. 11 spaces are lost.
- c) The app creates 40 quests and sets Focus on each while `fini focus get`
  runs in a loop (73 runs): 37 of 40 quests keep a `focus_history` row.
  Focus then shows "M2c focus 39", not 40.

**Backend M3.** Migrate a copy with the PR CLI, then create the quest
"Written after migration" (Loro only).

- Restore an older `fini.db`: migration 32 runs again and rebuilds `spaces/`
  from SQL. The new quest and its update file are gone, with no message.
- Delete `fini.db`: 0 quests. Only Personal, Family and Work stay; the custom
  space folder and all quest docs are deleted.

**Backend M4.** In a copy of the `main` DB, with `foreign_keys=OFF`, insert
one `quest_occurrences` row for a quest id that does not exist.

```text
main CLI: exit 0
PR CLI:   database migration has 1 foreign key violations   exit 5
PR app:   setup panic                                       exit 101
```

The same failure occurs on an already migrated DB (version 32).

**Backend M5.** About 4 930 quests created with the `main` CLI in 3 spaces
(each 10th repeats daily, each 7th has a due time), then the PR app on a
migrated copy.

| Measure | `main` app | PR app |
|---|---|---|
| Idle CPU | 0 % | 98-100 % of one core, constant |
| Working set | 70 MB | 1.2-1.8 GB |
| Start until quests show | a few s | about 45 s |
| `space_list` from UI | 5 ms | 2-7 ms |
| Find Focus from UI | 31 ms | 121-189 ms |
| Full quest list from UI | 68 ms | 191 ms |
| UI title edit (`quest_update`) | - | 39 178 ms |
| UI drag move (`quest_move`) | - | 38 697 ms |
| CLI title edit to UI | - | 14.9 s, 19.0 s, 19.1 s |

With the small data set, the PR app uses 0 % idle CPU and 63 MB. A devtools
eval sent while a command waited on the lock timed out after 30 s.

**Backend M7.**

| Step | Days of the quest |
|---|---|
| Create daily quest from 12-04 in space 1 | 12-04 active @1 |
| Complete 12-04 | 12-04 completed @1, 12-05 active @1 |
| Move 1 to 3 | 12-04 completed @3, 12-05 active @3 |
| Reopen 12-04 in space 3 | 12-04 active @3 |
| Move 3 to 1 | 12-04 completed @1, 12-05 active @1 |

**Frontend M1.** Open the Focus card editor. Type " TYPED-NOT-SAVED" in the
title, with no blur. After 3 s the text is still there. Run
`fini quest update` on another quest ("Trip list"). After 3 s the input
shows "M2c focus 39" again while it has focus. The typed text is lost.

**Frontend M2.** Call the store `moveQuest(last, {before: first})` and sample
`activeQuests` on each animation frame.

- Small data: position 0 during the call, old position 45 at 10 ms after it
  resolves, position 0 at 18 ms. No painted frame caught it.
- 4 930 quests: the call took 38.7 s. A painted frame showed the old position
  4929; 35 ms later the quest was at 430, not at 0. Position 430 comes from
  the display sort (`activeOrder`).

**Trailing space.** On `v0.3.21` or `main`, run
`fini quest create --title "Pack bag" --item headphones --item charger`. Start
the PR build, then run `fini --json quest get --id <id>`.

```text
v0.3.21 / main: "- [ ] headphones <!--k=…-->\n…"
PR:             "- [ ] headphones \n- [ ] charger "
Android:        "Pack list:\n- [x] passport \n- [ ] charger \n- [ ] snacks "
```

Fix direction: remove the one space before `<!--k=`. Keep other trailing
spaces: a plain double trailing space must stay.

**Failed migration leftover.** Start the PR app on the M4 DB. Migration 32
fails and the SQL rolls back, but `spaces/<id>/snapshot.bin` stays for each
space in `r2/d-m4/spaces`.

#### Windows round 3 confirmations

Paths are relative to `~/.cache/agents/fini-win-test/round3/`. All four
debug binaries are kept in `bin/` (hashes in `logs/built-exe-sha256.txt`).
The apps ran only from `~/.cache/agents/fini-winbuild/e2e/fini-app.exe`
(`scripts/ra3.sh`), with test data folders set through `FINI_DB_PATH`,
`FINI_APP_DATA_DIR` and `WEBVIEW2_USER_DATA_FOLDER`. The owner data and
`Fini.log` hashes match before and after.

**Upgrade and trailing space** (`logs/up-diff.txt`). Start the `main` app on
an empty folder and seed it with `scripts/main-data.js` (IPC). With the `main`
CLI, add `quest create --title "Pack bag" --item headphones --item charger`
and a control quest with the description
`"Line with two trailing spaces  \nnext line"`. Stop the app, then start the
PR app two times.

```text
__diesel_schema_migrations: 31|2026-12-06 20:52:12  32|2026-12-06 20:52:12   (unchanged after the 2nd start)
run 1: 8 snapshot exports (4 migration + 4 compaction); run 2: 4 (compaction only)
PRAGMA integrity_check: ok
main:    "- [ ] headphones <!--k=18f6…-->\n- [ ] charger <!--k=740b…-->"
PR:      "- [ ] headphones \n- [ ] charger "
control: "Line with two trailing spaces  \nnext line"   (same on main and PR)
```

**Backend M1** (`logs/m1-stray.txt`, `logs/m1-badrecord.txt`). Stray folder:
copy the migrated data, then `mkdir spaces/tmp`. Invalid record:
`scripts/bad-record-run.sh` writes one update that sets `energy` to `"tiny"`.

```text
stray:  space list / quest list / focus get: missing text: name   exit=5
        app: Failed to setup app: … missing text: name            exit=101
record: quest list --space-id 3 (other space): invalid quest energy  exit=5
        app: Failed to setup app: … invalid quest energy             exit=101
```

**Backend M2** (`scripts/m2a3.sh`, `logs/m2a.txt`, `logs/m2b.txt`,
`logs/m2c.txt`). a) `fini space create`, then app `space_list` at once.
b) The app creates 40 spaces while `fini space list` runs in a loop. c) The
app creates 40 quests and sets Focus on each while `fini focus get` runs in a
loop.

```text
a) app space_list right after: Personal,Family,Work,R2 Space   (4 of 4 tries)
   after 2 s: row in CLI space list=0 folder=yes; space update: space 958088c1-… not found
b) cli space list runs=45; app created 40 spaces; rows left=24; folders=40
c) cli focus get runs=51 fails=0; new_quests_with_focus_row = 32 (of 40)
```

**Backend M3** (`scripts/m3-3.sh`, `logs/m3.txt`). Migrate with the PR CLI,
then create "Written after migration" in the custom space.

```text
older fini.db restored: 'Written after migration' present: 0   (update file gone, no message)
fini.db deleted:        quests after reset: 0; only Personal, Family, Work
```

**Backend M4 and the failed migration leftover** (`scripts/m4-3.sh`,
`logs/m4.txt`). With `foreign_keys=OFF`, insert a `quest_occurrences` row
for `'no-such-quest'`.

```text
pre-migration DB:  main CLI exit=0
                   PR CLI: database migration has 1 foreign key violations  exit=5
                   PR app: Failed to setup app: … 1 foreign key violations  exit=101
migrated DB (32):  PR CLI exit=5; PR app exit=101 (same message)
after the failure: max(version)=00000000000030; m4/spaces and m4-app/spaces keep 4 snapshot.bin each
```

**Backend M5** (`logs/m5-main.txt`, `logs/m5-pr.txt`, `logs/m5-pr-2nd.txt`,
`logs/pr-big.stdout`). Copy the round 2 data set of 4 930 quests to
`big-main` and `big-pr`. Start the `main` app on `big-main` and the PR app on
`big-pr`, then start the PR app a second time. The measurements are in "Test
results". PR startup timeline at the first start:

```text
20:57:57     launch
20:57:58-59  migration snapshot exports (Loro)
             <46 s with no log line>
20:58:45     [transport][network] listening on [0.0.0.0:45455]
```

**Backend M7** (`logs/m7.json`).

```text
completed 12-04 in space 1 -> 2026-12-04:completed@1 2026-12-05:active@1
moved 1->3                 -> 2026-12-04:completed@3 2026-12-05:active@3
reopened 12-04 in space 3  -> 2026-12-04:active@3
moved 3->1                 -> 2026-12-04:completed@1 2026-12-05:active@1   <- completed again
```

**Frontend M1** (`logs/fe-m1.txt`). Type " TYPED-NOT-SAVED" in the Focus
card title with no blur, wait 3 s, then run
`fini quest update --id <Call plumber> --title "Call plumber (CLI edit)"` on
another quest.

```text
after 3 s:          "Reminder soon TYPED-NOT-SAVED"  focused=true
3 s after CLI edit: "Reminder soon"                  focused=true
```

**Frontend M2** (`logs/fe-m2-small.json`, `logs/fe-m2-big.json`). Call the
store `moveQuest(last, {before: first})` and sample `activeQuests` on each
animation frame.

```text
small: t=0 pos 0; t=9 resolved -> pos 5 (old position); t=18 pos 0
big:   t=0 pos 0; t=23815 resolved -> pos 4929 (old position); t=23829 pos 430, wanted 0
```

**Backup count** (`logs/backup-export.json`, `logs/backup-import.json`,
`logs/backup-diff.txt`). Export all 31 spaces from the PR app, import into an
empty PR app, then compare the CLI dumps: 97 of 97 records equal.

```text
export manifest:       "counts":{"spaces":31,"quests":50,"quest_occurrences":4}
fini import --inspect: "quests": 50
backup_import result:  {"imported":true,"spaces":31,"quests":49,"quest_occurrences":4}
```

### Owner decisions

- **Backend M6:** approved: a move to another space creates a new quest id
  and remaps its dependencies. The old id remains a deletion record for
  sync and is hidden from Recently deleted. Replace the old same-id move
  behavior; do not implement the earlier newest-deleted-copy proposal.
- **Backend M8:** excluded by the owner. Leave upgrade merge behavior
  unchanged; the unsynced-upgrade case is not an acceptance requirement.
- **Frontend M5:** approved: restore collapsed Focus checklist ticks with a
  day-scoped description write for repeating quests. Source and frontend
  build/lint checks are done; runtime validation remains.

### Next round test rules

Windows:

- Run debug builds only from `~/.cache/agents/fini-winbuild/e2e/fini-app.exe`.
  The firewall rule "Fini dev build" already allows this path.
  `~/.cache/agents/fini-winbuild/scripts/build-e2e.sh:18` copies the build
  there. Never run a Fini build from a new path: Windows then adds a new
  firewall rule.
- Set `FINI_DB_PATH`, `FINI_APP_DATA_DIR` and `WEBVIEW2_USER_DATA_FOLDER`
  below `~/.cache/agents/fini-win-test/` for each run.
- Use debug builds only. A release build enables autostart
  (`lib.rs:454-463`), and the autostart entry starts without the test
  variables, so it migrates the owner's real data.
- The app always writes logs to `%LOCALAPPDATA%\fini\logs`. Before the first
  run, copy the owner's `Fini.log` and record its hash and mtime. After the
  tests, restore it and check the hash.
- Build only in Podman `localhost/fini-winbuild:local`. Stop when free disk
  space on C: is below 12 GB.

Android:

- Use only `com.fini.app.debug`. Never install, update or remove
  `com.fini.app`.
- Phone: Pixel 6 Pro, serial `19141FDEE00BBU`, over USB. adb:
  `~/.cache/agents/android-phone/platform-tools/adb.exe`.
- The auto-mode permission classifier blocks `adb uninstall` and devtools
  eval scripts. Ask the owner at the start to remove the debug app by hand.
- Seed data with SQL: stop the app, pull `fini.db` through `run-as`, apply
  the SQL, push it back and compare the SHA-256. This worked in round 1.

Leftover firewall rules (remove from an admin shell):

```text
netsh advfirewall firewall delete rule name="fini-app-pr.exe"
netsh advfirewall firewall delete rule name="fini-app-main.exe"
```

## Current software checks

- Full Rust library: **147 passed, zero failed, ignored or filtered**. The parent repeated the final test-only source three times with the normal parallel runner. This run does not compile the `cli` module; with the CI features the tests do not compile (CI B1 above).
- Scanner composition: **nine cases**, including the original two regressions. The functional correction passed five normal-parallel repetitions. The naming correction passed another normal-parallel run.
- Normal app/backend and standalone broker compile checks pass. Cargo format and diff checks pass.
- Normal ARM64 Android packaging now passes, including frontend, Rust, Kotlin and Gradle APK/AAB builds. A further build used locked/offline Cargo dependencies.
- The retained normal APK is unsigned and uses protected identity `com.fini.app`. It is build evidence only: do not install it.
- Independent full source review found no blocking functional issue. A small glossary finding in new comments and test names was corrected separately.
- The original two regression functions and their assertions remain unchanged. The thirteen earlier fixture failures remain fixed.
- Earlier frontend checks: 186 tests in 23 suites and the normal typecheck/Vite build passed. These remain earlier-source evidence, not a current Android package check.
- Existing compiler warnings remain. No CI or Snyk pass is claimed for this stage.

From the repository root, use the existing prepared dependencies and build target when available:

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo test \
  --manifest-path src-tauri/Cargo.toml --locked --offline \
  --no-default-features --features ui-plane,devtools --lib
```

The original focused selection, `--lib scanner_keeps_a_pending -- --nocapture`, now expects **two passing cases**, not the earlier intentional failures.

## Corrected behavior and limits

The [communication architecture](../architecture/communication.md#channels) describes current ownership and scan-lock rules. The SDK now supplies consuming `Discovery::stop().await`. Fini awaits it under the scan lock before outgoing Identify. Waiting connections receive its actual typed failure. A failed stop does not permit a new outgoing connection.

The scanner checks current state under the lock before it starts discovery. Pairing excludes available device identification in Add Device, but preserves delivery discovery outside Add Device. Incoming QUIC payload tasks do not retain the first-frame pairing step for their whole lifetime.

The software proof includes actual SDK metadata Connect, Read and acquired Disconnect gates, failure propagation, later successful recovery, request/accept and bidirectional payload. Tests use the actual Fini Scanner with SDK mock-driver composition, not a copied state predicate.

The SDK cannot await every native scan-stop or pending connection cleanup. Successful software checks do not prove physical radio cleanup.

The running-QUIC test `incoming_quic_payload_keeps_scanner_pairing_available`
uses actual Fini incoming routing and accepted payloads over the SDK mock radio.
While the QUIC task stays live, Scanner discovers a third peer and opens the
request link used by Identify. Test payloads pass in both directions on that
link. QUIC payloads still pass afterward. The test does not send the complete
application Identify exchange.
Holding the old pairing-step guard for the task's lifetime fails this check.
The current code passes. Only test composition and assertions were added;
production code and both original Scanner regression functions remain unchanged.

The first test attempt used the peer already carrying QUIC.
Identify timed out on the current code. Its cause remains unproved;
the log is retained as an unresolved same-peer result.
It is not the guard-lifetime RED result. The final test covers another peer,
not same-peer hot re-pair, native cleanup, Android execution or Windows execution.

## Earlier physical results

Earlier test binaries passed fresh pairing in both directions, Bluetooth-only bidirectional payload, soft deletion, mapping stop/reapproval and paired restarts. Those results used an older, now removed diagnostic package. They do not accept the new source or the authorized debug package.

Hot unpair and re-pair remained failing on those earlier binaries. One attempt timed out before the Fini session accepted the connection. A later trace showed an earlier Identify busy error, cancelled metadata work and BlueZ missing-target errors. Their physical cause remains unproved; ALPN selection alone did not prove completed TLS or an accepted app session.

## Original-host state and safety

- Active checkout: `~/projects/fini/.worktrees/pr210-scanner-regression`, on the existing named PR branch.
- The separate `pr210-physical` worktree retains temporary tracing, older test drafts and test-only identity/capability settings. Its source is not the current integration.
- [The archived physical patch](pr210-physical-worktree-wip.patch) preserves that older diagnostic state. Read its base and compare current source before using it. Do not apply its identity changes to a protected app.
- Only Android test app identity: `com.fini.app.debug`. The old debug app and its data were removed with explicit approval. Preserve the release app, new debug data and unknown records. Earlier alternative-package instructions and artifacts are obsolete; do not install them.
- Release APK paths and hashes matched across the approved debug reset. This does not assert equal private release database bytes.
- The older task readback predates the approved debug reset. Re-read live state before using any old task IDs or changing records.
- The fresh installation used authorized wireless ADB. Check current device access and listeners before runtime work; earlier process handles are historical.
- Isolated Linux data: `~/.cache/agents/fini-pr210-wireless-debug/linux-app-data`. Known test space: `0f63a845-52c5-4acb-ba0b-d3c3c5353acc`. Keep hardware fixtures away from real Personal data.
- Stop both relevant watchers before restoring package identity or capability settings. A watcher can otherwise deploy to the protected original debug package.
- No wake, unlock, native-coordinate input, screenshots or global radio/security changes. Automatic Tauri launch can send `KEYCODE_WAKEUP`; use audited preparation and wireless deployment.
- Recheck duplicate USB/wireless entries before deployment. Follow the approved debug update or reset procedure; preserve the release app.
- No cleanup authorization. Heavy commands require at least 3,758,096,384 available bytes, two Cargo jobs and incremental compilation off. Keep one writer per shared Cargo target.

## Evidence and continuation

Original-host evidence is under `~/.cache/agents/`:

- `fini-pr210-live-quic-lifetime/`: original source-only investigation, then the running-QUIC regression, guard-lifetime RED/GREEN logs and three parent full-library runs. The unresolved same-peer attempt remains separate from the final third-peer test.
- `fini-pr210-discovery-integration/`: original and corrected patches, source hashes, RED/GREEN logs, independent review and parent checks. Original reports remain unchanged. `ste-*` files describe the naming-only correction.
- `fini-pr210-android-current/`: successful normal ARM64 builds, actual Cargo arguments, source checks and APK/native-library hashes. All tracked files remained unchanged during the build.
- `fini-pr210-hardware-current/`: Linux build and earlier diagnostic build evidence. Its alternative-identity Android APK is obsolete and must not be installed. The active Android suffix settings now use `.debug`.
- `fini-pr210-package-correction/`: earlier signer audit, then the approved debug reset, normal rebuild and verified fresh installation. See `debug-reset-user-approved.json`, `debug-reinstall-build.log` and `debug-reinstall-verification.json`.
- `ble-gatt-discovery-probe-lifetime/`: SDK implementation, validation-error correction, preserved initial failed review and final successful review.
- `fini-pr210-resume/rust-fixtures/`: correction of the thirteen earlier library-fixture failures.
- `fini-pr210-frontend-specs/` and `fini-pr210-rust-specs/`: earlier frontend and fixture checks.
- `fini-pr210-scanner-regression/`: original two executed failures and source evidence.
- `fini-pr210-wireless-debug/`: earlier physical receipts, traces, owner audits, package records and capability restoration backup. Raw logs, app data and APKs remain outside the repository.

Next agent:

1. Verify PR head, branch, current device access and task data. Retain the passing regression assertions.
2. Use the exact SDK selected by the manifests; keep SDK changes in their own PR.
3. Use the installed current `com.fini.app.debug` and verify the current Linux binary with source and binary provenance. Refresh device access. Preserve the release app, new debug data and unknown records.
4. Prove fresh pairing both ways, green Bluetooth-only sessions and bidirectional payload on current binaries.
5. Repeat hot unpair and re-pair without process restarts. Check payload and preserved task data after each attempt.
6. Retain normal Android packaging evidence. Record Windows acceptance separately.

The [development skill](../../.agents/skills/dev/SKILL.md#work-on-ble-gatt) authorizes necessary SDK corrections and interface changes as part of the Fini task. Merge, release, destructive operations and device-security changes retain their own approval rules. Dependency caches remain read-only.

This session excludes Git-workflow approval gates and KDE AskPass. Ordinary Git publication to the existing PR branch is authorized. The existing authenticated gh helper supports command-scoped HTTPS without changing keys, credentials or persistent remotes.
