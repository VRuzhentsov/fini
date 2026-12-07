# SettingsView

Route: `/settings`. Tab: Settings. See [[App.md]].

## Concept

Configuration screen with inline sections and drill-down routes for device flows. The overview is a computed `renderLists.settingsSections` registry rendered with `<component :is>`; each entry owns one Settings section component.

Search is client-side and scoped to the Settings overview route. When a query is present, it replaces the overview with Android-style result cards: matching rows are grouped under their Settings section and show a concise title, descriptive secondary line, and drill-in affordance. The section groups and result rows are rendered from computed lists with `v-for`, so the result layout stays data-driven. It indexes visible labels and useful descriptive copy, including Spaces, Devices, Theme/Appearance, Updates when present, Backup, and About. Device search includes display names plus `Online`/`Offline`, but not device UUIDs or storage identities. Empty search restores the full overview; no matches show a clear empty state.

Device routes:

- `/settings/device/:id` -> [[DeviceView]]

Pairing has no route of its own. It is [[DeviceSetupDialog]] on this page — a short two-person ceremony you come back from, not a place you navigate to. A path for it would be a URL that renders Settings and then opens something on top: a second way to describe one screen, and one the back button would have to be taught about. The Settings search entry for "Add device" is therefore an action rather than a destination.

## Sections

### Spaces
Manage named contexts that quests can belong to. See [Spaces](../../../docs/architecture/data.md#spaces).

- List all spaces with inline edit and delete (built-ins `1/2/3` cannot be deleted)
- Add new space by name
- Space rows use [[SettingsListItem]]: name/input in `start`, actions/add controls in `end`

Notes:
- Spaces management lives only in Settings (no dedicated Spaces tab)
- Settings search indexes this section by visible section and row text, including space names but not hidden ids

### Devices

Device connection entry point. See [Communication](../../../docs/architecture/communication.md).

- `DeviceList` is visible inline on `/settings`
- Device rows navigate to [[DeviceView]]
- `Add device` row is always last and opens [[DeviceSetupDialog]]
- Incoming pair requests surface here, not only inside the pairing flow: a request that expires unseen because the user was on another screen is the worst outcome of the ceremony
- Device status uses green/gray presence indicator
- Device rows show display name plus a plain-language summary line ("Network · connected", "Not connected · pixel-8 isn't nearby"); UUIDs stay out of visible Settings list rows
- Device detail view owns mapped-space configuration and visible sync status per paired device

### Updates

Desktop automatic update behavior.

- Rendered inline on `/settings` using [[SettingsListGroup]] and [[SettingsListItem]] only when startup desktop updates are supported by the current build
- `Automatic updates` toggle is enabled by default to preserve existing startup updater behavior
- Toggle state persists in the app settings table
- When disabled, the next app restart skips startup automatic update install/check
- UI copy must say disabling automatic updates prevents automatic install on the next restart

### Backup

Portable backup import/export. See [Backups](../../../docs/architecture/data.md#backups).

- Rendered inline on `/settings` using [[SettingsListGroup]] and [[SettingsListItem]]
- `Export backup` opens a selected-space checklist dialog with no spaces checked by default
- `Import backup` opens a native `.zip` picker and validates before applying changes
- Import uses one-space-at-a-time custom space mapping, then [[MergeConflictDialog]] for item conflicts
- Backup files contain quest data; UI copy must say this before export

### About

App metadata and project link.

- Rendered by [[AboutCard]]
- Show the current app version
- Link to the project source code

## Settings Rows

- Grouped rows use [[SettingsListGroup]] plus [[SettingsListItem]]
- Row content is either one-column or `start`/`end` two-column
- `end` is right-aligned and capped at `50%`; it is not a fixed 50/50 split
- Fixed chrome such as status dots, plus signs, and chevrons lives outside the content columns
- Theme styling uses DaisyUI/Tailwind tokens and the global `data-theme`; Settings templates should not branch on light/dark/system

### Voice Model
Manages the on-device ASR model (`sherpa-onnx-streaming-zipformer-small-en`, ~60 MB).

| State | UI |
|---|---|
| Not downloaded | Amber "Not downloaded" badge + enabled Download button |
| Downloading | Progress bar + label (`file (N/M) pct%`) + disabled button |
| Downloaded | Green "Ready" badge + disabled "Downloaded" button |

Progress label format: `Downloading <filename> (<file_index+1>/<file_count>) <pct>%`. When percent is `-1` (unknown), shows `…`.

## Dependencies

| Dep | Role |
|---|---|
| [[useModelDownload]] | Download state, progress, error, start/check |
| [[space.ts]] | Space lists and management |
| [[backup.ts]] | backup export, import preflight, import apply |
| [Device store](../../stores/device.store.ts) | Paired devices list, presence state, and pairing actions |
| [SpaceSync store](../../stores/space-sync.store.ts) | Mapping state, document comparison, and sync status |

## Future sections

### Theme

MVP stores a theme-ready architecture contract (token JSON + CSS variables, including typography tokens) even if user-facing custom theme import UI is added later.
