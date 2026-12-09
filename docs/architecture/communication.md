# Communication

How the app publishes domain events, and how two devices pair, connect,
and sync their spaces. The code is in the services, repositories and commands
of `src-tauri/src/` (see "The parts").
The words are in [`docs/glossary.md`](../glossary.md).

## The standard

Two devices find each other within 10 seconds under good conditions. This
applies to Bluetooth and Network, to a new pair and to a new channel.

- **Start:** for a new pair, the second device opens Add Device. For a new
  channel, the second device switches it on.
- **Stop:** for a new pair, each device shows the other in its Add Device
  list. For a new channel, the row is green on each device.
- **Good conditions:** the devices are near each other, Bluetooth is on,
  Wi-Fi is as it is.

A device that is slower under good conditions has a defect in Fini. The steps
after the stop (the pair request, the code, the time to green) must be fast,
but have no fixed limit.

## The parts

The app start connects independent services. Each service owns its state and
uses repositories for stored data. Services publish facts through `EventBus`
instead of calling each other to control their work.

```text
Fini app
├── EventBus                    domain facts shared by subscribers
├── channels                    discovery and live DataLinks
│   ├── NetworkChannelService   iroh over IP
│   └── BluetoothChannelService iroh over ble-gatt-iroh; scanner and advertiser
├── DeviceService               Add Device, pairing and channel settings
└── SpaceSyncService            authenticated sessions and mapped-space sync
```

[Data ownership](data.md) defines what repositories store and what sync can
share. The [channel interface](../../src-tauri/src/services/channel.service.rs)
keeps framing and protocol details in one place. The frontend receives public
events through `fini-event`; stores own the displayed state.

### Frontend quest state

The quest store subscribes before its first read so that changes cannot fall
between subscription and initialization. It reads stored state after events
and keeps newer reads safe from older answers. Recently deleted reads deleted
quests only while that view is open.

The quest store reads the full selected list if the event bridge reports lost
bus events. Remaining quest IDs cannot identify the missed changes.

A move replaces the displayed identity without losing its position. Rank
changes keep other occurrence fields unchanged. An editor owns unsaved text;
events can update stored fields but cannot replace a local edit.
Closing the Focus scope choice cancels the proposed description or checklist
change without discarding unrelated title text.

The collapsed Focus card permits checklist ticks. A tick on a repeating quest
changes only the shown occurrence, not the description of every day.

## Quest events

Events describe domain facts, not UI instructions. Public quest events identify
the changed quest; they carry neither a display list nor a command to change
screens. [`Event`](../../src-tauri/src/models/event.rs) defines the public
contract. Captured reminders used for cancellation stay inside Rust.

Notification order stays inside Rust too. It separates earlier queued edits
from later edits when app backup import accepts local snoozes. Reminder import
has its own fact because device data can change without a quest change.

App writes, CLI imports and peer imports use the same selected-state contract.
Events distinguish a new identity, a deletion, a restore and other changes.
A moved-away source is deleted from the user's view. Purge means no stored copy
remains; removal of a local space means the identity left this device.
Unchanged selected state and reminders produce no quest event.
[Copy selection](data.md#moves-copies-and-local-space-deletion) determines which
quest and occurrence marks subscribers can read.

Reminder processing uses these facts to schedule eligible local reminders and
cancel obsolete notifications. Move cancellation precedes destination scheduling.
Space metadata changes and changes that need a full space read have separate
events. Quest-only imports do not require a full space read.

## Pairing

Pairing makes the trust between two devices, one time for each pair.

1. The person opens Add Device on the two devices and selects a channel. A
   device shows in the list of the other device only while it is in Add
   Device mode.
2. The person presses Pair on one device. The other device shows the request.
3. The person accepts there. Then the first device shows a code of 6 digits.
4. The person types the code on the second device. The two devices save the
   pair and pin the key of the other device.

What a device hears before the pair (an mDNS record, an advertisement) only
helps to find the device. The trust is the pair, the pinned key, and the
selected channel. Fini does not use the Bluetooth pairing of the operating
system (ADR-0006).

- After a pair over Bluetooth, the first session uses the link of the
  pairing.
- A pair has the two channels, each with a switch on each device
  ([ADR-0011](../adr/0011-a-channel-is-a-switch-on-each-device.md)). A new
  pair has the channel of its pairing `On` and the other one `Off`. There is
  no Add and no unlink for a channel: the person switches it on or off on
  each device.
- "Unlink <device>" on the Device page removes the pair on that device, ends
  its sessions, and closes its Bluetooth links.
- The identity of a device is `device.id` (a UUID that does not change) and
  `device.name`. A paired device keeps the name it had at the time of
  pairing (`display_name`). The screens show no UUIDs.

## Channels

A channel owns discovery and connections, not the meaning of the frames it
carries. Its persisted switch belongs to one pair on one device.

- **Green** means a live TLS-proven iroh connection with a session. Hearing an
  advertisement or an mDNS record is not enough.
- Both devices must have the channel on for a session. Each channel reconnects
  independently. A switch-off ends that channel's session with a bye; loss of
  the connection returns it to searching.
- A device advertises or searches when a pair needs that channel, or while Add
  Device is open. If another pair keeps the channel reachable, sessions from
  a pair with its switch off are still rejected.
- Bluetooth shares one managed `PeerLink` between plain pairing frames and
  iroh. Incoming work remains independent of outgoing connection attempts.

### Bluetooth ownership and lifetime

The managed owner outlives advertisement visibility, a page, and one session.
Hiding the advertisement preserves the server and live channels. Add Device
exit, a channel switch and Android Activity destruction do not close the owner.

Advertisement metadata and native visibility are separate writes. An uncertain
update requires a successful hide and a complete hidden update before show.
Failures stay errors; a failed hide is not a completed safety boundary.
The service retries failed updates with a bounded increasing wait. State changes
and adapter recovery can cause an earlier retry.
Before a driver exists, there is no system adapter-change watch. Recovery uses
retries and available state signals, not a guarantee of native change detection.

The scanner owns discovery and its metadata connections. Connection intent must
stop discovery before connection or pairing work starts. Started metadata work
and its acquired disconnect finish before the scanner releases the scan lock.
A stop error reaches waiting connections; only a successful stop clears it.
Pairing pauses Add Device identification, not all incoming delivery. A session
does not hold the pairing step for its full lifetime. These rules also apply on
Android, where scan-start limits require the scanner to wait before scanning
again. SDK stop completion alone does not prove complete native cleanup.

True app-owner shutdown stops new work and initialization, drains existing
uses, and attempts managed close even if a drain fails. Each step has a time
limit. Repeated shutdown returns the stored result. An error or timeout is not
proof of native teardown. Desktop app exit owns this shutdown; Android Activity
or page lifetime does not.

The [Bluetooth service](../../src-tauri/src/services/bluetooth-channel.service.rs)
and its scanner and advertiser own these boundaries. Dependency manifests select
an immutable SDK release revision, not a release-tag pin. Dependency versions
belong in those manifests, not in this architecture.

### States of a channel

The Device page shows the persisted switch separately from live state:

- **Off:** the channel is off on this device.
- **Searching or connecting (grey):** the channel is on, but no session exists.
- **Green:** an authenticated session exists on this channel.
- **Rejected (grey):** the peer has no matching pair or has its channel off.
  The channel waits before another outgoing attempt; incoming attempts remain
  available.

A lost link, silence timeout or peer bye returns a green channel to searching.
A crossing or duplicate connection leaves the surviving session unchanged.

## Who is on the other end

iroh's TLS handshake proves the key of each side. The service that takes
the connection finds the paired device by that key
(`DeviceRepository::find_by_key`). There is no auth frame.

| ALPN | Carries | Taken by |
|---|---|---|
| `fini/sync/<version>` (`SYNC_ALPN` in `services/channel.service.rs`) | a sync session; the last part is the protocol version, and the comment of `SYNC_ALPN` says what changed in each version | `SpaceSyncService` |
| `fini/peer/1` (`PEER_ALPN`) | the frames before a session: pairing, `IdentifyDevice` | `DeviceService` |

Before pairing there is no pinned key. Bluetooth Identify uses plain frames to
get the identity; pairing then proves the key through iroh on the held BLE
link. The first session can acquire that held channel.

Re-identifying an already paired device uses its pinned-key iroh path. It checks
the returned device id and key. This pairing use stays separate from a surviving
sync session; it does not read plain frames from that session's channel.

### Close codes

`SpaceSyncService` ends or rejects a session with a QUIC close code. The
other side reads it (`DataLink::close_code`).

| Code | Meaning | The other side |
|---|---|---|
| 0 | bye: the channel was switched off here (`CLOSE_BYE`) | its row is grey; it finds this device again in the usual way |
| 1 | no pair has this key | waits, then tries again |
| 2 | the channel is off here (a missing row is off) | waits, then tries again; its row is grey |
| 3 | crossing: the other connection is kept | does nothing |
| 4 | a session runs already | does nothing |

After a rejection, outgoing attempts wait before retrying. Switch-on can
connect without the usual answer-first wait so that the peer's rejection wait
does not prevent recovery. App start also starts eligible connections.

### Bluetooth links after a session

Each session or pairing exchange owns a scoped use, not every connection to an
address. Ending or failing one exchange releases only that use. The BLE core
owns native cleanup after the last use. A pairing hold lasts until the first
session acquires it or the hold expires.

A channel switch closes its session. Unpair closes the peer's uses. Canceling
one outgoing connect must preserve an incoming winner and other live users.
Cancellation does not provide an awaited cleanup boundary before authentication;
address reuse cannot assume that native retirement has completed.

### Crossing

Carrier crossing and session crossing have separate owners. The BLE core
resolves crossed carrier attempts with signed integer nonces, not device ids or
cryptographic signatures. Fini resolves crossed sessions on either channel by
keeping the connection started by the device with the smaller id.

Bluetooth gives that device the first chance to connect. The other device waits
for an incoming session, then connects if none arrives. Pairing handover and
switch-on recovery can connect without that wait. Once the crossing time ends,
a new incoming session replaces the old one as a peer restart.

## SpaceSync

`SpaceSyncService` owns authenticated sessions and exchanges document changes
for mapped spaces. It keeps at most one session per paired device and channel
kind. A session stays on its channel until it ends; it does not move channels.
Its task owns the link and serializes frames so writers cannot mix fragments.

The session receives frames while an outgoing write waits for the peer to read.
A close signal does not wait behind queued frames or blocked writes. Canceling
a partial write ends that writer; it cannot start another frame.

Traffic uses the first green channel, with the primary first. Changes remain
in durable space documents when no channel is green. There is no per-peer
outbox or acknowledgement history.

Devices compare version vectors when a session starts, after local edits
settle, and periodically while connected. They exchange missing document updates
and can relay edits received from another pair. CLI writes enter this flow
through the app's local update import; the CLI runs no sync sessions.

A space history can exceed the channel's frame limit. Updates travel in
bounded frames, including encoding overhead. A partial transfer changes no
document. After a disconnect, version comparison finds the still-missing data.

Pair or channel changes end sessions whose permission is gone and start eligible
connections. Discovery facts and session changes wake sync work. Android
Bluetooth work waits for the Activity; this is not a background-reconnect
guarantee.

Each device owns its sync permission. Enabling sync lets that device try to
connect; the peer accepts only when its own permission allows the session.
Disabling sync closes the local session. The peer keeps its own setting and
rejects attempts while sync is off there. Devices exchange data and session
results, not commands to enable or disable sync on the other device.

## Spaces that a pair syncs

A pair syncs only the spaces that the two devices map.

- A mapping is a local permission for one pair and one space. Each device
  keeps its own mapping state and checks it before sending or importing data.
- One device asks to sync a space. The other device shows the request, and
  the person approves one space at a time.
- A built-in space has the same id on the two devices. A custom space can
  need a choice: a new space, or a space that exists
  (`space_sync_resolve_custom_space_mapping`).
- A new mapping compares the space documents and sends the missing updates.
  Later comparisons send further changes in the background.
- To stop, a device ends its own mapping. The peer keeps its permission.
  Re-enabling a local mapping needs no new approval while the peer still
  permits that space. Mapping timestamps are local history, not peer ordering.
- The approval is for the pair and the space, not for a channel. A change of
  channel, a reconnect, or a tick does not ask again.

## Design limits

- Cancellation before authentication has no awaited native-cleanup boundary,
  as described in "Bluetooth links after a session". SDK ownership hooks alone
  do not establish safe address reuse.
- An already-owned inbound channel cannot refresh its readable name. Selection
  uses flags and fingerprint; a missing short name has a display fallback.
  Identify supplies the full name, device id and key.
- Held Bluetooth links use high connection priority. Low-power idle operation
  requires SDK support.
- Android background reconnection through chip-filtered scanning requires SDK
  support. Activity-dependent work is not that design.
