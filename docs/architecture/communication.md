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

The architecture of the app is in [ADR-0010](../adr/0010-app-architecture.md).
Each part uses only the parts above it in this tree. The app start builds
them in this order (`lib.rs`) and registers each one with `app.manage`.
Paths are from `src-tauri/src/`.

```
app start (composition root)    lib.rs
├── Identity                    models/device.rs: id, name, iroh key
├── EventBus                    services/event-bus.service.rs
├── channels                    services/channel.service.rs: the
│   │                             ChannelService interface, DataLink
│   ├── NetworkChannelService   services/network-channel.service.rs:
│   │                             iroh over IP, iroh mDNS lookup
│   └── BluetoothChannelService services/bluetooth-channel.service.rs:
│                                 iroh over ble-gatt-iroh, scanner,
│                                 advertiser
├── SpaceSyncService            services/space-sync.service.rs: sessions,
│                                 sync, takes SYNC_ALPN links
├── DeviceService               services/device.service.rs: pairing, Add
│                                 Device, the channel switches, takes
│                                 fini/peer/1 links
└── link handlers               set on each channel last
```

The repositories (`repositories/`) read and write the stored data:
`DeviceRepository`, `ChannelRepository`, `SpaceMappingRepository`,
`SpaceRepository` and `QuestRepository`. Space documents hold the synced data;
the [data architecture](data.md) describes their ownership and storage.
`SpaceSyncService` and `DeviceService` hear each other
only through the event bus. The UI gets every event as the Tauri event
`fini-event`; its stores include `device.store.ts`, `space-sync.store.ts`
and `quest.ts`.

### Frontend quest state

The quest store subscribes before its first list read. It collects quest ids
from events. Each batch uses one filtered `quest_list` call for non-deleted quests.
A batch reads Focus once. Events that arrive during a read form the next batch.
`SpaceDataChanged` replaces the batch with a full list read.
Read generations prevent an older answer from replacing a newer filter's data.
The store reads deleted quests after events only while Recently deleted is open.

A move keeps its displayed position until the store merges the returned rows.
The store merges all returned rank keys together, including a rebalance.
An older event read repeats if a move completed during that read.
Other occurrences keep their own fields when only their rank changes.

An unchanged Focus answer keeps the same object. `QuestEditor` owns local text
until the person submits it or changes the quest or occurrence.
Changed stored fields reach an editor field only while it has no local edit.
Closing the Focus scope sheet restores the displayed description and checklist
from the quest, without changing local title text.

The screens: `SettingsView.vue` (devices, pair requests),
`DeviceSetupDialog.vue` (Add Device), `DeviceView.vue` (one
paired device: channel switches, spaces, sync queue, Unlink), and
`IncomingSpaceResolutionDialog.vue` (a request to sync a space).

## Quest events

`Event` has `QuestCreated`, `QuestUpdated`, `QuestDeleted`, `QuestRestored`
and `QuestPurged`. Each public event carries `questId` and its kebab-case
`type` through `fini-event`. No quest event carries a display list or tells
the frontend what to show. The frontend decides its response.
`QuestDeleted` also captures reminders for Rust cancellation only;
`#[serde(skip)]` keeps them out of the public event.

Compare selected domain state and day marks before and after each local write,
CLI import or peer import. Use `QuestCreated` for a new identity,
`QuestDeleted` for live to deleted, and `QuestRestored` for deleted to live.
Use `QuestUpdated` for another changed selected state. Use `QuestPurged` only
when a purge leaves no copy. An unchanged selected state gives no quest event.
Local space removal gives `QuestDeleted` when the identity leaves this device.
The selection rule is in [`data.md`](data.md#moves-copies-and-local-space-deletion).

`ReminderService::schedule_reminders` schedules every eligible reminder row
after create, update or restore, including imports. Delete and purge cancel
notifications by quest id. A space-name change uses `SpaceUpdated { space_id }`.
The existing `SpaceDataChanged` covers full imports and local membership/order
changes, not each later quest-only import.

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

A channel is a pipe. It holds one live connection to each paired device that
has the channel on. It does not know what goes through the connection.

- **Green** is a live iroh connection that TLS proved, with a session on it
  (`SpaceSyncService::has_session_on`). A device that was only heard is not
  green.
- Each channel connects by itself to each paired device that has the channel
  on and has no session (`ChannelService::keep_serving`). Bluetooth uses one
  shared `PeerLink` for plain frames and iroh. It accepts incoming attempts
  independently of outgoing attempts. BLE compares signed `i32` nonces for
  crossed attempts, not device UUIDs. The nonce is not a signature.
  The first session after a pairing uses a held `PeerChannel`.
- `ChannelService::is_on` tells if the channel is on for a device. A
  Bluetooth connect stops when the channel goes off during it.
- A connection that hears nothing for 15 s ends: the channel turns grey.
- A session needs the channel on on the two devices. A device that has the
  channel off for every pair is not reachable on it: Bluetooth does not
  advertise (`refresh_advertising`), and Network does not run its mDNS
  lookup (`NetworkChannelService::set_any_pair_on`), unless Add Device is
  open. A device that has the channel on for another pair stays reachable,
  and it rejects the session (code 2).
- A channel switched off ends its session with a bye (code 0). The other
  device turns grey at once. It does not wait: it finds the device again in
  the usual way when that device advertises again, as after a link that
  was lost out of range.
- Managed advertising visibility and channel lifetime are separate. Hiding
  the advertisement must preserve the server and its live channels.
- `BluetoothChannelService::run_server` watches Add Device and wanted state.
  It subscribes to these watches and the event bus before reading state.
  While wanted is true and it has no owner, `AdapterChanged` wakes it after recovery.
  Shared owner publication sends this event, also when the scanner initializes first.
  An event bus overrun makes it read owner and adapter state again.
  Before a `Driver` exists, this path does not watch the system
  for adapter changes. Recovery needs an existing availability event
  or a later call to `peer_link()`.
  `Advertiser::update` sends the flags,
  fingerprint and full name through `PeerLink::update_advertisement`.
  The core retains its own service data. Native advertisement and readable
  metadata writes are separate operations, not one atomic change.
  A failed write or visibility change reports its error and attempts a hide
  fence. The next update must complete a hidden update before show.
  A failed hide is not a completed fence. While an update has failed,
  `run_server` tries the update again after 1 s, doubles the wait after each
  failure up to 30 s (`advertising_retry_wait`), and tries again at once on
  `AdapterChanged` or an event bus overrun. A change of the Add Device or
  wanted state also tries again at once. A successful update stops the
  retries.
- Desktop `RunEvent::Exit` calls `BluetoothChannelService::shutdown`.
  Shutdown stops new work and lazy initialization. It drains only existing
  endpoint and held uses, then attempts managed owner close even after a
  drain error. Each step has a time limit. Repeated calls return the stored
  result. A timeout or error does not prove native teardown.
  Add Device exit, a channel switch and Android Activity or page destruction
  do not close the whole owner.
- `Scanner::acquire_connect` records connection intent before it waits for the scan lock.
  The scanner holds that lock while it awaits `Discovery::stop()`.
  Metadata work already started and its acquired disconnect must finish before the lock is released.
  A stop error reaches waiting connections before Identify can open a new connection.
  Only a later successful discovery stop clears the stored error.
  The scanner checks current connection, pairing, Add Device and wanted state under the lock before discovery starts.
  A pairing step stops available device identification while Add Device is open; delivery outside Add Device remains available.
  Incoming first-frame routing holds a pairing step. A plain pairing handler keeps it until the handler returns.
  A QUIC payload task does not keep that step for its whole lifetime.
  These rules apply on Android too. SDK stop completion does not prove all native scan or pending connection cleanup.
- Android lets an app start 5 scans in 30 s, and a scan above that hears
  nothing without an error. The scanner counts its starts and waits for a
  free one (`ANDROID_SCAN_STARTS`). The Bluetooth check that runs when a
  person switches a channel on uses no scan while the limit is used.

### States of a channel

One channel of one pair, as one device sees it. The colour is the colour of
the row on the Device page. Both devices can connect on either channel. On
Bluetooth, the device with the larger device id answers first: before each
connect it waits up to 8 s (`ANSWER_FIRST_WAIT`) for the session that the
peer opens, and connects only when no session came (see "Crossing").

```mermaid
stateDiagram-v2
    state "Off (empty circle)" as Off
    state "Searching (grey)" as Searching
    state "Connecting (grey)" as Connecting
    state "Green: a session" as Green
    state "Rejected (grey)" as Rejected

    [*] --> Off
    Off --> Searching: switched on here
    Searching --> Connecting: the peer is heard (or it connects to this device)
    Connecting --> Green: TLS proves the key, the gate accepts
    Connecting --> Searching: the connect fails (link closed, again after 2 s)
    Connecting --> Rejected: close code 1 or 2
    Rejected --> Searching: after REJECTED_WAIT_TIME (30 s)
    Rejected --> Connecting: the peer switched on, and connects to this device once
    Green --> Searching: the link is lost, 15 s of silence, or a bye (code 0) from the peer
    Searching --> Off: switched off here
    Connecting --> Off: switched off here
    Rejected --> Off: switched off here
    Green --> Off: switched off here (bye, code 0, to the peer)
```

A crossing (code 3) or a session that runs already (code 4) changes
nothing: the other connection carries the session.

## Who is on the other end

iroh's TLS handshake proves the key of each side. The service that takes
the connection finds the paired device by that key
(`DeviceRepository::find_by_key`). There is no auth frame.

| ALPN | Carries | Taken by |
|---|---|---|
| `fini/sync/<version>` (`SYNC_ALPN` in `services/channel.service.rs`) | a sync session; the last part is the protocol version, and the comment of `SYNC_ALPN` says what changed in each version | `SpaceSyncService` |
| `fini/peer/1` (`PEER_ALPN`) | the frames before a session: pairing, `IdentifyDevice` | `DeviceService` |

Before pairing there is no pinned key. Over Bluetooth, the identify step
uses a plain link (`BleDataLink`) and gets the key. The pair request then
uses an iroh connection on that same BLE link (`keep_identify_link`): the
accepting side gives the link to iroh when the first QUIC packet comes
(`BleDataLink::recv`). When Add Device identifies a paired device again,
`DeviceService::identify_paired_device` uses the existing iroh `PEER_ALPN`
path and pinned key. It checks the returned device ID and key, then holds a
scoped channel for pairing. It does not close a surviving sync session or
read plain frames from that session's channel.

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

After code 1 or 2, the next Bluetooth connect waits `REJECTED_WAIT_TIME`
(Network: `FAILURE_COOLDOWN`).

After a recent code 2 rejection, switch-on starts a connect here
(`BluetoothChannelService::connect_once_after_switch_on`). The peer can
still be in its rejection wait, and then it does not connect. So this
connect does not wait `ANSWER_FIRST_WAIT`, also on the device that answers
first. App start also starts eligible exchanges.

### Bluetooth links after a session

- Endpoint hooks track each iroh user. Ending one session releases only
  that use, rather than every user of its address.
- `PeerChannel::release` ends one scoped use. The core owns native cleanup
  for the last use. A pairing holds a real channel until the first session
  acquires it or the pairing hold expires.
- A failed pairing exchange drops its own `IrohDataLink`. The stream drain
  and endpoint hooks release that iroh user. They do not close all links
  for its key. Real unpair keeps its peer-level close; a channel switch
  keeps its session close.
- A canceled outgoing connect drops its future without a peer-wide close.
  This does not provide an awaited pre-handshake retirement barrier. The
  application retains its delivery and rejection wait times.

### Crossing

The BLE core resolves crossed carrier attempts. The separate Fini session
rule applies to both channels: each device keeps
the connection that the device with the smaller id started. A device's own
connection counts while it is made and for 3 s after its session starts
(`CROSSING_WINDOW`). On Bluetooth, only the session connect counts, not an
exchange that searches or waits. A connection from the peer after that time
means the peer started again: the new session replaces the old one.

On Bluetooth, two connects that cross ended each other on hardware, so
only one device connects first (`BluetoothChannelService::answers_first`):

- The device with the smaller device id connects at once.
- The device with the larger device id answers first. Before each connect
  of an exchange it waits up to `ANSWER_FIRST_WAIT` (8 s) for a session
  that the peer opens. The `SessionChanged` event ends the wait at once.
  When a session came, this device does not connect. When none came (the
  peer has no work, or does not hear this device), it connects itself.
- The connect after switch-on (`connect_once_after_switch_on`) and the
  first session over the link of a pairing do not wait.

## SpaceSync

`SpaceSyncService` sends the changes of mapped spaces.

- A local change, a frame received, a new session, or an event of a
  channel (`DeviceHeard`, `ConnectChanged`) wakes it.
- The keeper runs a tick when woken. On Android, the Bluetooth parts wait
  for the Activity.
- A frame goes over the first green channel, the primary first.
- Durable space documents keep changes for a device with no green channel.
  SpaceSync compares version vectors when a session starts and during later comparisons.
  It sends missing document updates through `SpaceVersionVector` and `SpaceUpdates`.
- A pair or a channel that changes (`PairedDevicesChanged`,
  `ChannelsChanged`) ends the sessions whose channel is not on any more, and
  wakes the keeper: a channel that is on now gets its session.

A session owns its link. The session slot keeps a sender (`SessionCommand`)
to the session's task, not the link, so that two writers cannot mix the
fragments of two frames.

## Spaces that a pair syncs

A pair syncs only the spaces that the two devices map.

- A mapping is for one pair and one space. The two devices keep the same
  mapping state.
- One device asks to sync a space. The other device shows the request, and
  the person approves one space at a time.
- A built-in space has the same id on the two devices. A custom space can
  need a choice: a new space, or a space that exists
  (`space_sync_resolve_custom_space_mapping`).
- A new mapping compares the space documents and sends the missing updates.
  Later comparisons send further changes in the background.
- To stop, one device ends the mapping. The two devices write
  `end_of_sync_at`.
- The approval is for the pair and the space, not for a channel. A change of
  channel, a reconnect, or a tick does not ask again.

## Not done yet

- Fini pins ble-gatt to a release tag in `src-tauri/Cargo.toml` (the broker
  in `ble-mock-broker/Cargo.toml`). Consumer compilation is not runtime proof. Advertisement changes, initialization during shutdown,
  pairing failure with another user, re-identify during a sync session and
  real app BLE delivery still need manual proof.
- `PeerLink` cancels a dropped managed request. The iroh transport starts
  acquisition from packet demand. Its public hooks expose connection start
  and authenticated users, not an awaited cancellation handle for each
  pre-handshake connect. Determine the sole-user retirement boundary before
  claiming address reuse after cancellation. Preserve an incoming winner or
  another user while checking this case.
- Readable name refresh is unavailable for an already-owned inbound channel.
  Available device selection uses flags and fingerprint. A missing short name has
  a display fallback; Identify supplies the full name, device ID and key.

- A held Bluetooth link uses high connection priority. It should use low
  power while idle. This needs a ble-gatt change.
- Android should reconnect from the background scan that the Bluetooth chip
  filters. This needs a ble-gatt change.
