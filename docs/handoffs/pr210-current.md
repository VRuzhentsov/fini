# Fini / ble-gatt continuation checkpoint

## Start here

Continue Fini PR #210 (`docs/sync-state-reconciliation`). This is a **work-in-progress handoff, not a successful hot re-pair fix**. The user resumed implementation on December 5. Use the named tracking branch; the earlier detached checkout is no longer the active branch state.

The original code checkpoint was `48146e915017cc39659250e1ee5481ad40215ad8`, following:

- `20d0924406cf25875670588ba880700df5d27cc5`: Focus checklist editor-only fix and frontend test migration.
- `8a5f474c4e160e3a8ec62ce53bed11394e9bdd8b`: Rust test-fixture migration; production regions unchanged.
- `48146e915017cc39659250e1ee5481ad40215ad8`: **two intentionally failing Scanner owner regressions**.

These commits were pushed to this PR using the existing authenticated GitHub CLI credential helper with a command-scoped HTTPS push. SSH had failed with `Permission denied (publickey)`. No keys, credentials or persistent remote configuration were changed. Fetch the existing PR branch to obtain the checkpoint plus this handoff commit; an offline source bundle is no longer required.

## Verified gates

- Frontend: 186 tests / 23 suites pass; normal typecheck and Vite build pass; independent review PASS. The production change is only `ActiveQuestPanel.vue`: collapsed progress, no editable checkboxes outside the existing editor; scope behavior retained.
- Rust fixture migration: Quest39 / SpaceSync8 / Channel5 = 52 affected cases pass; independent review PASS. Only existing test regions changed in the three files.
- Current full library: **139 executed, 137 passed / exactly two intended Scanner failures**, in two author runs and an independent parent rerun, with normal parallel execution and no ignored cases. All thirteen historical failures now pass. Independent source review PASS.
- The thirteen historical failures were fixture defects: SQL-only rollback did not know custom migration32, and distinct database filenames shared the parent-derived document directory. Test-only historical setup now runs real ordered migrations through the required prior version; exact migration30 up/down assertions are retained. Pair and ordinary Bluetooth fixtures now use unique database parents. Production bytes, SQL migrations, locks, original assertions and Scanner regression code are unchanged. Affected DB/pair selection:26/26 passes; pair suite10/10 in four runs. No new cleanup or serialization.
- New Scanner regressions: both actually execute and fail the intended pending-connect preservation assertion. They were repeated individually and in normal parallel execution; parent independently reran 0 pass / 2 fail. Both owners close successfully. Do not skip or weaken them to manufacture a green checkpoint.
- Earlier qualified physical passes: fresh pairing in both directions; actual Bluetooth-only bidirectional payload and soft deletion; mapping stop/reapproval; paired Linux and test-phone restart/reconnect with new payload. **Those are evidence for earlier binaries, not this final source checkpoint.**
- No normal full packaged Android Gradle-target PASS. Latest diagnostic packaging reused verified fresh native bytes with staged packaging. The frontend fix and final test commits were not integrated into the phone artifact. Windows remains unverified. Post-publication CI and a full review-feedback watch are not acceptance claims for this handoff.

## Reproduce the actual RED

From `src-tauri/`, after checking available disk space:

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 cargo test --locked --offline \
  --no-default-features --features ui-plane,devtools \
  --lib scanner_keeps_a_pending -- --nocapture
```

Expected current result: exit101, two intended assertion failures. The tests use real `BluetoothChannelService`, actual `Scanner::run`/`connect_heard_device`, injected `PeerLink::with_driver`, a controlled live scan stream and a gated native-connect future, not a copied Boolean predicate. Each fixture has its own temporary database parent.

Observed sequence: native metadata connect enters → Identify starts → discovery drops → pending native-connect future is cancelled instead of completing. The no-bypass native-connect count stays one. Initial/unnamed metadata and fast-record/completion variants both fail. The completion variant does not isolate which of two competing cancellation routes wins.

## Owner boundary and missing coverage

`Scanner` drops its managed discovery receiver before releasing `scan_lock`. Releasing that lock does **not** await SDK probe/native cleanup. The locked SDK's `probe_metadata` selects `output.closed()` and drops the pending metadata/native-connect future. SDK `request` can independently cancel a completion read before returning busy. `candidate_probe` does not cover autonomous managed probes.

The pinned public interface has no scoped stop-admission plus await-existing-probe/cleanup completion operation. Keeping the receiver alive permits more admission; whole-owner close would affect server and other peers. A PairingStep/scan-wanted predicate alone is not a complete correction. No SDK API or production transport fix was made.

Still needed: acquired-disconnect completion, actual metadata/payload success baseline, another peer/inbound preservation, automatic scan resume, stale-admission race, and independent completion-read preemption coverage. The checked-in RED proves an integration contract mismatch, **not** physical BlueZ causality.

Physical failures must remain separate:

1. Older hot attempt: authenticated phone acceptance timed out before Fini LinkAcceptor. ALPN selection did not establish completed TLS.
2. Latest instrumented attempt: earlier pre-TLS Identify busy, cancellation/quarantine and subsequent BlueZ missing-target errors. About399s elapsed after unpair, so this is hot-process coverage, not immediate-unpair timing. Cleanup calls Disconnect, not RemoveDevice; target-removal causality is unproved.

## SDK / design scope

Locked `ble-gatt`, `ble-gatt-iroh` and Tauri plugin: **0.2.2**, revision `77676daffcab157197be6c40e25e908952dec341`; iroh **1.3.0**. Do not confuse this with older PR38 verification pins.

`VRuzhentsov/ble-gatt` PR #38 is MERGED, head `94d3ef96cb892a9c8a49861dd726ed3c0ba804c1`, not an open publication target or the current lock revision.

The user authorized SDK dependency fixes through a separate pull request on December5. This includes the necessary interface change and verified Fini integration. The standing process is in the Fini [dev skill](../../.agents/skills/dev/SKILL.md#work-on-ble-gatt). Treat required dependency work as the same authorized task. Follow the existing ADR12 architecture and meaningful owners; preserve wire format, other users and native bounds. Merge, release, destructive operations and device-security changes retain their separate approval rules. Never modify dependency/vendor caches.

For Fini fixture semantics, ADR0014 and the current implementation plan supersede removed item IDs/activity/outbox/Ack/old SQL quest APIs.

## Original-host state and safety

The active checkout is `~/projects/fini/.worktrees/pr210-scanner-regression`, named branch `docs/sync-state-reconciliation` tracking its origin branch. A separate `pr210-physical` worktree remains at base `ad56e44903a8ca232b830c55798471875c02cf4a` with temporary tracing, older test drafts and test-only identity/capability overlays.

`pr210-physical-worktree-wip.patch` beside this document preserves that full local source delta. It is **diagnostic material against ad56**, not production configuration: do not blindly apply it to the newer checkpoint or deploy its identity changes to protected apps. Refined Scanner tests are already committed in the checkpoint.

- Only test app identity: `com.fini.app.debug.e2e`. Preserve original release/debug apps and all user data/pairings. Last protected package APK/metadata comparisons matched.
- Last task data readbacks: authorized pair unpaired; three task quests unchanged; preserve unknown new user records. At the December5 resumption, ADB enumerates no devices and old debug/HMR listeners are absent. Earlier retained process handles are historical, not live ownership claims. Recheck availability before hardware work; software work can continue.
- Isolated Linux data: `~/.cache/agents/fini-pr210-wireless-debug/linux-app-data`. Known test space: `0f63a845-52c5-4acb-ba0b-d3c3c5353acc`. Never run unchanged hardware fixtures against real Personal data.
- **Stop both relevant watchers before restoring package suffix/capability overlays**, or restoration can trigger deployment to the protected original debug package.
- No wake/unlock/native-coordinate input/screenshots/global radio/security changes. Automatic Tauri launch can issue `KEYCODE_WAKEUP`; historical no-wake cannot be asserted. Use audited preparation/manual wireless deployment. Duplicate USB/wireless enumeration can bypass assumptions about `ANDROID_SERIAL`.
- No cleanup authorization. Heavy commands require at least3,758,096,384 available bytes; jobs2, incremental0; prefer locked/offline checks. One writer per shared Cargo target.

## Evidence and next actions

Original-host evidence roots under `~/.cache/agents/`:

- `fini-pr210-frontend-specs/`: final source/build/test evidence and independent review.
- `fini-pr210-rust-specs/`: complete fixture mapping, manifests, logs, independent review and retained full-suite RED.
- `fini-pr210-scanner-regression/`: executed-test report, exact patches, eight retained command logs and `parent-scanner-red.log`.
- `fini-pr210-resume/rust-fixtures/`: reviewed four-file fixture patch, source/log hashes, original and intermediate RED, final full/affected runs, `parent-full-lib.log` and `independent-review.md`.
- `fini-pr210-wireless-debug/`: physical/reverse/restart receipts, `hottrace-report.md`, owner audits, artifacts/provenance and `separate-debug-capability-original.json` restoration backup. Raw logs, app data and APKs are not committed.

Next agent:

1. Verify branch/head and current runtime/data state; retain the failing regressions.
2. Implement the smallest scoped SDK ownership capability, or prove equivalent existing composition, with actual RED→GREEN and all preservation/cleanup/admission cases. SDK dependency work through its own PR is authorized by the dev skill.
3. Integrate the verified dependency update into Fini; rerun repeated hot unpair→re-pair without restarting, native Bluetooth sessions and bidirectional payload with source/binary provenance.
4. Obtain normal packaged-build coverage and qualify native/Windows acceptance separately. Apart from the two intentional Scanner regressions, the previously failing library cases now pass.

Suggested skills: repository dev/test, systematic-debugging, TDD, independent code review and handoff. This session excludes Git-workflow approval gates and KDE AskPass; ordinary Git operations are authorized. Work resumed on December5; check current local task/process status rather than treating the prior shutdown checkpoint as live state.
