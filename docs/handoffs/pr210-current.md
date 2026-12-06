# Fini / ble-gatt continuation checkpoint

## Start here

Continue Fini PR #210 on the named tracking branch `docs/sync-state-reconciliation`. Keep the PR a draft.

The SDK correction and its Fini integration now pass the software checks. Physical hot unpair and re-pair remains unverified on this source.

Android testing uses only `com.fini.app.debug`. The user rejected alternative
test identities. The previously created alternative package was uninstalled,
and its absence was verified.

The user then explicitly approved removal of the old debug app and its data.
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

## Current software checks

- Full Rust library: **147 passed, zero failed, ignored or filtered**. The parent repeated the final test-only source three times with the normal parallel runner.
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
