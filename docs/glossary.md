# Glossary

What Fini's words mean. When a word here conflicts with what the code says,
this file wins and the code is wrong.

For *how* Fini writes — STE, the dictionary check, and how names are
formed — see [`naming.md`](naming.md). This file is about meaning, that one
is about writing.

**STE company glossary.** Fini writes in STE (see [`naming.md`](naming.md)). This
file is the company glossary that STE rules 1.5 to 1.13 refer to: the list
of Fini's technical nouns and technical verbs. A technical term that is not
in this file is not approved. Add a term only after you get the approval
of the project owner.

### Project owner

The person who makes the decisions for Fini. New terms and new files need
the approval of the project owner.

**Parentheses convention.** Where Fini's word for something has a more
familiar synonym elsewhere in the industry, documentation writes it as
`Term (Synonym)` on first mention — `channel (transport)`,
`DataLink (Connection)`. The synonym is there so a reader arriving with
other vocabulary lands in the right place; it is not a second name. After
the first mention, and everywhere in code, only the first word is used.

**Elsewhere line.** Each term ends with an *Elsewhere* line: the nearest
equivalent in other systems or designs, and how it is different. A reader
who knows the other design then knows where the term fits.

## Code design words

The roles from [`code-design.md`](architecture/code-design.md).

### Object-oriented programming (OOP)

**Code organized around objects that own state and behavior.** A class defines
such objects. Rust uses structs or enums with `impl` blocks for this purpose.

*Elsewhere:* OOP in TypeScript and other object-oriented languages; methods
and associated functions on Rust types.

### Service

**An object that does one job and owns the state of that job**, for example
a channel or SpaceSync. Other parts call it through its interface. It does
the work; it is not a place where data is stored.

*Elsewhere:* a service in Spring, NestJS and Android; a manager in older
designs.

### Repository

**The object that reads and writes one kind of stored data**, for
example quests or pairs. A service gets data from a repository, not
from storage. A repository holds the data sources that it needs.

*Elsewhere:* a repository in DDD and Android; a DAO (data access object); a
store in the Matrix SDK; a registry in Home Assistant.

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

### Model

**The data of one thing, with no behavior that uses other parts**, for
example `Device` or `Quest`. A repository reads and writes models.

*Elsewhere:* an entity in DDD and in JPA; a record or a row.

### Command

**A request from the UI to do one thing**, with a name and arguments: a
Tauri command, for example `device_unpair`. It gives back one
answer. Only the webview
calls Tauri commands (the UI, and the e2e tests through the devtools
bridge). The CLI and background tasks call the services directly.

*Elsewhere:* a controller action in MVC; an endpoint in a web API; a remote
procedure call (RPC). It is not PubSub: a command has one receiver and an
answer, and an event has many subscribers and no answer.

### Event

**A message that tells that a state changed**, for example a connection is
up. A service publishes it on the event bus. Each part that needs it
subscribes. The publisher does not know the subscribers.

*Elsewhere:* an event in PubSub, Syncthing's `lib/events`, Home Assistant's
event bus; a signal in Qt.

## Two devices reaching each other

These five are the ones most often confused, because several of them sound
like "a connection". They are not interchangeable.

### Channel (transport)

**The configured path between two specific devices.** What a pair *has*, and
the only one of these words a person ever sees.

One concept, two words. "Transport" is the older networking term for it,
written in parentheses on first mention so both readings land —
`channel (transport)`. Everything after that says *channel*: interfaces,
commands, tables, events, UI copy and prose.

A channel is per-pair, not per-app. A row in `channels` is keyed
`(device_id, channel_kind)`, so A↔B's Network channel and A↔C's Network
channel are separate things, separately switched on and off, separately
chosen as primary. It is persisted, it survives restarts, and it exists
whether or not anything is connected right now.

### Channel kind

**Which channel it is:** `network` or `bluetooth`, later `wifi_direct` or
`lora`. Seeded as rows in `channel_kinds`, so adding one is an `INSERT`
rather than a migration.

### Protocol

**What is spoken over a channel** — QUIC over iroh today (ADR-0009; it was
WebSocket until then), something else later, *without the channel
changing*. A person chose "Network"; they did not choose "Network over
QUIC", and swapping the
protocol must not look to them like losing a channel and gaining a different
one.

Not in the schema yet: there is only one protocol per channel kind today,
and a column with a single possible value is one nobody can get right.
It becomes a column on `channels` when a second protocol exists.

### DataLink (Connection)

**One open connection to one peer.** The byte pipe: two methods, `send` and
`recv`, whole payloads, boundaries preserved.

Named for the **OSI data link layer** (layer 2), which is exactly this job:
carrying frames between two directly connected nodes, independent of what
physically carries them — copper, fibre or radio. That independence is the
one property this abstraction needs, which is why the layer's own name is
the right one.

`DataLink` is a trait, so it holds **no data of its own**. Each
implementation stores whatever its own connection code requires, and they
have nothing in common — `IrohDataLink` keeps a QUIC stream and the
peer's proven key, `BleDataLink` keeps a GATT handle and a MAC. The commonality is the
*capability*, not the state.

Deliberately **not** called `Socket`: a BLE characteristic is not a socket,
and one of the implementations is exactly that.

### Session

**An authenticated conversation with a known device**, running on top of one
`DataLink`.

The difference from a `DataLink` is **identity, not connectivity**. A
`DataLink` is already connected when it exists — the TCP handshake or the
GATT subscription has completed. What is unknown is *who* is on the far end.
An IP address is not an identity; anything on the LAN can dial that port.

The proof they are different things: a `DataLink` can exist with no session
at all, and routinely does. A stranger dials in, sends `PairStart`, gets an
answer, and the pipe closes. That is the ordinary pairing path, and it needs
a working pipe *before* anyone is authenticated.

The identity comes from the TLS handshake: iroh proves the key of each side,
and `SpaceSyncService` finds the paired device whose pinned key it is. There
is no auth message. A session runs only on the ALPN `fini/sync/<version>`.

A device has at most one session with a paired device on each channel kind
(`SpaceSyncService`). A session stays on the channel that it started on until
it ends; it does not move to a different channel.

### Secure channel

**The encryption seam between the `PeerFrame` codec and a `DataLink`**
(`services/channel.service.rs`, `SecureChannel`). `PlaintextChannel` gives the bytes
through without a change, and it is the only implementation. The frame
envelope records the scheme (`enc`), so a real encryption scheme can be added
later without a change that breaks the wire format.

### Link

**The radio connection between the Bluetooth chips of two devices** (a BLE
link). One link carries one `DataLink`, or the iroh connection of a session.
The link and the iroh connection on it can end at different times: Fini
closes the link itself when it does not need it (`close_links_to`). Two chips
can hold only one link between them. ble-gatt uses the same word
(`BleGattTransport::close_link`).


### Green

**A channel is green for a device while it holds a live connection with a
session to that device** (`SpaceSyncService::has_session_on`). A device that
was only heard — an mDNS record, a Bluetooth advertisement — is not green.
When the connection ends, the channel turns grey and connects again by
itself.

### SpaceSync

**The service that carries the changes of mapped spaces to paired devices,
and the feature itself** (`SpaceSyncService`). It runs the sessions on the
links that the channels hold, and sends each change over the first green
channel of the pair (the primary first). Work for a device with no green
channel waits.

*Elsewhere:* the sync engine in Syncthing (`lib/model`).

### How they read together

```
channel      A and B agreed to talk over the network        (a row, persisted)
protocol     ...speaking QUIC                               (which dialect)
DataLink     ...and one is open right now to 10.0.0.7       (live, anonymous)
session      ...carrying an authenticated conversation      (live, identified)
```

## The messages themselves

### PeerFrame

**One message two devices send each other:** `PairStart`, `SpaceVersionVector`,
`SpaceUpdates`, `SpaceMappingUpdate`. The application protocol, identical over every
channel — one copy of it, which is the whole reason `DataLink` exists.

### Messages that find and pair devices

Each message name is a technical noun of the Fini protocol.

| Message | Sent by | Tells the other device |
|---|---|---|
| `IdentifyDevice` | A device in Add Device mode | "This is my identity. Tell me yours." |
| `DeviceIdentified` | The device that received `IdentifyDevice` | "This is my identity." |
| `PairStart` | The device on which the person pushes Pair | "Pair with me." |
| `PairAccept` | The other device | "I accept the pair." |
| `PairComplete` | The other device | "The code agrees. The pair is complete." |

## Finding and connecting to a device

### Adapter

The Bluetooth radio of this device, as the `ble-gatt` library gives it
(`ble_gatt::Adapter`). Fini gets the adapter from `adapter()`. In
`ble-gatt`, the part for one platform is the *driver*.

### Scanner

The part of Fini that receives Bluetooth advertisements. One scanner runs
for the whole app. It also keeps what it heard: the devices that are
available now, and when and where each paired device was last heard.

### Advertiser

The part of Fini that sends this device's Bluetooth advertisement, so that
other devices can find it.

### Add Device mode

The time when the Add Device screen is open. In this mode the device
advertises a flag that tells other devices it is in Add Device mode. In
code: `add_device_mode`.

### Available device

A device that you can pair with now: it is near, it is in Add Device mode,
and it has sent its identity. The Add Device screen shows available
devices. In code: `AvailableDevice`.

### Identify

To connect to a device in Add Device mode and get its identity
(`IdentifyDevice` and `DeviceIdentified`). In code: `identify_device`.

### Connect

To open a connection to a device. Fini does not use "dial".

### Pairing step

One part of a pairing: the start, the accept, or the complete. While a
pairing step runs, the scanner does not scan. In code: `PairingStep`.

### Connect guard

A value that holds the radio while a connection opens. When the program
releases the guard, the scanner can scan again. In code: `ConnectGuard`.

### Scan lock

The lock that lets only one scan run at a time. In code: `scan_lock`.

### Frame envelope

The versioned wrapper around an encoded `PeerFrame`: `{ v, enc, payload }`.
It exists so switching real encryption on later is additive rather than
breaking — every frame ever sent already carries `v: 1` and `enc: none`, so
an older device can say "I don't know that scheme" instead of choking on
what looks like garbage.

### Framing

**Where one blob ends** on a raw byte pipe: a 4-byte length prefix, or BLE's
fragments. Unrelated to `PeerFrame` despite the shared spelling, and the
distance between them is not academic — one ~400-byte `SyncEvent`, a single
`PeerFrame`, once landed on BLE as 238 fragments taking 20+ seconds.

## Sync words

The words of [ADR-0014](adr/0014-sync-by-state-reconciliation.md).

### Space doc

The Loro document that holds the synced data of one space.

*Elsewhere:* a Yjs `Y.Doc`; an Automerge document.

### Peer id

The 64-bit id that one document instance puts on its edits. Loro gives each
document a new random id at each app or CLI start.

*Elsewhere:* a Yjs client id; an Automerge actor id.

### Version vector

The count of edits a device has from each peer id. Devices compare them to
find what the other is missing.

*Elsewhere:* a Yjs state vector; the vector clocks of Dynamo and Riak.

### Update file

An append-only file with one writer's edits to a space doc.

*Elsewhere:* the append-only file (AOF) of Redis; a SQLite WAL file.

### Snapshot

A file with the full state of a space doc.

*Elsewhere:* a Redis RDB snapshot; a saved Automerge document.

### Shallow snapshot

A snapshot without the history before a given point.

*Elsewhere:* a Git shallow clone.

### Mergeable container

A part of a space doc that two devices created on their own but that Loro
merges into one.

*Elsewhere:* a Yjs shared type fetched by name (`doc.getMap("quests")`),
which every client resolves to the same object.

### Soft delete

Marking a quest as deleted with `deleted_at` instead of removing it, so it can
be restored.

*Elsewhere:* Laravel's `SoftDeletes`; the trash of a file manager.

## Other words

### Backend

The Rust part of the Tauri app, in `src-tauri/`. The frontend (`src/`) calls
it through Tauri commands. In short form: BE.

*Elsewhere:* the Rust core of a Tauri app in the Tauri documents; a server in
a client-server app, but the Fini backend runs in the same app as the UI.

### Primary

The channel the person chose to carry a pair's traffic. A **setting, not a
live state**: it persists, it governs the next reconnect, and the page shows
it whether or not that channel is connected at this moment. `is_primary` in
SQL only because `primary` is a keyword.

### Install channel

Unrelated to everything above: the app-update track (stable/beta).

### Occurrence

One date of a repeating quest, computed from the quest's `repeat_rule`
(ADR-0012). It has no row of its own until a person acts on it. Its key is
(`quest_id`, `period_key`); `period_key` is its date, `YYYY-MM-DD`.

### Occurrence mark

The stored data of an occurrence that a person closed (completed or
abandoned) or changed (a tick, a "This day" edit), in the space doc's
`occurrences` map.
Its fields override the quest's fields for that day; an empty field takes
the quest's value.

### Rank

The manual order of the quests: the place that a person gives each quest in
the list.

### Rank key

The text that stores the rank of one quest (`quests.order_rank`). Keys
compare byte by byte, and there is always a key between two different keys.

### Rebalance

A move that gives all quests new rank keys in their current order, because
no short key is between the two neighbours.

### Reminder

A stored record that says when Fini reminds a person about a quest (table
`reminders`). A relative reminder keeps an offset: it fires at the quest's
due + due_time minus the offset, and that moment is computed when it is read
(for a repeating quest, from its next open day). An absolute reminder keeps
a moment of its own. A quest's due date makes a relative reminder at the due
time (offset 0). It is data; it does nothing by itself.

*Elsewhere:* an alarm in a calendar event (iCalendar `VALARM`); a reminder in
Todoist.

### Notification

The message that the operating system shows to the person at a reminder's
moment, with the buttons Complete and Snooze. Showing it, its buttons and its
snooze are the work of the notification service.

*Elsewhere:* a notification on Android and in desktop notification daemons;
the delivery of an alarm, not the alarm.

## Test words

### TestDevice

**One running Fini app that an e2e test drives** (ADR-0013). A test device is
a platform (`TestDevicePlatform`: Linux, Android), and it has a *source*. The
fixture `testDevices` gives the test its test devices by slug:
`testDevices.a`, `testDevices.b` (`docs/e2e.md`). A `TestDevice` is not a Fini
*device*: a Fini device is a paired peer.

*Elsewhere:* an `AndroidDevice` with a label in a Mobly testbed; an
`AndroidDevice` in Playwright `_android`; a session in Appium.

### Source (of a test device)

**Where a test device comes from** (`TestDeviceSource`, ADR-0013 D4).
*Virtual*: the harness starts it, as a `fini-app` process on Linux or on a
virtual phone on Android. *Physical*: it runs already, on any platform, and
the harness only connects to its TCP port (`a=android@tcp:9223` in
`FINI_E2E_TEST_DEVICES`).

*Elsewhere:* `avd` (an emulator) against `udid` (an attached device) in
Appium; `android.emulator` against `android.attached` in Detox.

### Phone tool

**The tool that starts and stops virtual phones** for the e2e tests: the
Android Emulator (ADR-0013 D1). In code: `PhoneTool`.

*Elsewhere:* a device provider in Mobly; virtual device management in
OmniLab ATS.

### Xvfb

X virtual framebuffer: an X display server that draws into memory, not on a
screen. The e2e container starts one Xvfb (`DISPLAY=:99`) for the whole lane,
and every test app draws on it, headless. A local `make e2e` draws on the real
screen, headful.

*Elsewhere:* the headless display of most Linux CI for GUI tests.

## Technical verbs

### Create

**Write one new item.**

*Elsewhere:* Google AIP-133 `Create`.

### List

**Read the items of one parent or one filter.**

*Elsewhere:* Google AIP-132 `List`.

### Update

**Change fields of one item; with "allow missing", create it if it is not there.**

*Elsewhere:* Google AIP-134 `Update`.

### Delete

**Remove one item; if it has `deleted_at`, set it.**

*Elsewhere:* Google AIP-135 `Delete`, AIP-164 soft delete.

### Restore

**Clear `deleted_at` of one item.**

*Elsewhere:* Google AIP-164 `Undelete`; GCS `objects.restore`.

### Purge

**Remove an item that has `deleted_at` for good.**

*Elsewhere:* Google AIP-164 `purge_time`.

### Pair

**Make the trust between two devices: the pinned key and the channel.** See
[Pairing](architecture/communication.md#pairing).

*Elsewhere:* Bluetooth pairing, but at the level of Fini, not of the operating system (ADR-0006).

### Unpair

**Remove the pair on this device** (`device_unpair`).

*Elsewhere:* "Forget device" in Bluetooth settings.

### Snooze

**Show a notification again after a time** (`notification_snoozes`).

*Elsewhere:* Snooze in Android and calendar alarms.

### Import

**Read data from a file or a peer into this device: a backup, an update file, the old tables.**

*Elsewhere:* Loro `import`; backup import in other apps.

### Export

**Write data of this device to a file or a frame: a backup, a snapshot, updates.**

*Elsewhere:* Loro `export`.

### Publish

**Give an event to the event bus** (`EventBus::publish`).

*Elsewhere:* PubSub publish.

### Subscribe

**Get the events of the event bus** (`EventBus::subscribe`).

*Elsewhere:* PubSub subscribe.

### Abandon

**Stop a quest or a day before it is complete.**

*Elsewhere:* "Won't do" in task apps.

## Words deliberately not used

| Not used | Why |
|---|---|
| **socket** | a BLE characteristic is not one, and one `DataLink` is exactly that |
| **stream** | implies a byte stream; ADR-0001 chose datagrams, because WebSocket, BLE and LoRa are all message-shaped (`IrohDataLink` frames its QUIC stream to keep that contract) |
| **peering**, **route** | structurally accurate but router-engineer jargon, and a channel appears in a settings screen |
| **transport**, as a separate layer | retired — it is simply the older word for *channel* |
| **arbiter** (`RadioArbiter`) | jargon (STE rule 1.10); the object is the *scanner* |
| **directory** (`PeerDirectory`) | means a file folder; the data belongs to the *scanner* |
| **backend**, for the Bluetooth layer | Fini uses *adapter*, and *driver* for the part of `ble-gatt` for one platform; *backend* is the Rust part of the app (see *Backend*) |
| **probe** | not an approved word; Fini uses *identify* |
| **candidate** (`AddModeCandidate`) | not an approved word; Fini uses *available device* |
| **dial** | not an approved word; Fini uses *connect* |
| **series** (`quest_series`) | a repeating quest is one quest (ADR-0012); its dates are *occurrences* |
| **leg** (`PairingLeg`) | jargon; Fini uses *pairing step* |
| **lease** (scan lease) | jargon; Fini uses *scan lock* |
| **hello** (`Hello`, `DiscoveryHello`) | not an approved word; the message is `IdentifyDevice` |
| **request** (`PairRequest`) | not an approved noun; the message is `PairStart` |
| **note** (verb) | not an approved verb; Fini uses *record* |
| **refuse**, **refusal** | not in the STE dictionary; Fini uses *reject*, *rejection* |
| **take** | not an approved verb; Fini uses *remove* (or *read*, *get*) |
| **within** | not an approved preposition; Fini uses *in* |
| **delay** (noun) | not an approved noun; Fini uses *time* |
| **cooldown** | not in the STE dictionary; Fini uses *wait time* |
| **window** (a time) | not in the STE dictionary; Fini uses *time* |
| **Peer Protocol** | the older name for the frames between two devices; Fini says *`PeerFrame`* and *session* |
| **Connection Manager** | an informal name for the session claim and the channel order; no object has this name |
| **gate** (`Gate`) | more than one meaning; the service that owns a protocol takes its connections (ADR-0010 D6) |
| **setup** (`ChannelSetup`), **unlink** (of a channel) | there is no setup and no unlink: a channel is a switch on each device (ADR-0011) |
| **`DeviceConnectionState`** | read as a state or an enum; the services are built and registered one by one (ADR-0010 D5) |
| **sticky handoff**, **transport selection** | older names for the rule of one session for each channel (see *Session*) and for the channel order (see *Primary*) |
| **`Auth`**, **`AuthOk`**, **`AuthFail`** | removed frames; the TLS handshake proves the key (see *Session*) |
| **actor**, **external** (e2e) | older e2e names; Fini uses *TestDevice*, and the *physical* source for a test device that a person connects (ADR-0013 D4) |
| **desktop process**, **android phone**, **physical device** (as a test device kind) | older e2e kinds; a test device is a platform (`TestDevicePlatform`) with a source (`TestDeviceSource`) (ADR-0013 D4) |

### Radio

How the Bluetooth channel reaches a peer, injected into
`BluetoothChannelService` rather than reached for. `GattRadio`, via
`ble-gatt`, is the only one.

There was a second — a TCP stand-in on `127.0.0.1`, called "Sim" and then
`LoopbackRadio` — for CI, which has no hardware. It is gone. Renaming it
never fixed what was wrong with it: it still read as a third kind of channel
beside Network and Bluetooth, it still had to be carried through every
switch and table that talks about channels, and it still invited the
question "which one am I on" that the whole channels model exists to remove.

`ble-gatt`'s **mock broker** covers CI properly, and one layer deeper: it
fakes the radio underneath `ble`, so the dial loop, the peripheral accept,
the session claim and the GATT roles above it are all the real code. That is
a better proof than a stand-in channel was, and it costs nothing in the
product.
