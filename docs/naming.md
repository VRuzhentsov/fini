# Naming and writing

How Fini writes: which English it uses, how to choose each word, and how to
write a name in code. What a word *means* is in
[`glossary.md`](glossary.md).

When a rule here and the code do not agree, this file is correct and the code
has a defect.

## The English Fini uses: STE

Fini writes in ASD-STE100 Simplified Technical English (STE). STE is a
controlled language. It makes text easy to read and gives each word one
meaning.

ASD (the Aerospace, Security and Defence Industries Association of Europe)
makes STE and keeps it up to date. The standard has two parts:

- **Part 1, writing rules.** 53 rules in 9 sections: words (section 1),
  multi-word nouns (2), verbs (3), sentences (4), procedural writing (5),
  descriptive writing (6), safety instructions (7), punctuation and word
  count (8), and writing practices (9).
- **Part 2, dictionary.** Approximately 900 approved words. Each approved
  word has one part of speech and one meaning. The dictionary also lists
  words that are not approved, and the approved words to use in their
  place.

Fini follows the edition of January 2025. ASD publishes a new edition
approximately every three years. When a new edition comes out, read its list
of changes and update this file.

### Get the standard

The standard is free. ASD has the copyright, so the repository does not
contain a copy. Each person gets a copy:

1. Fill in the form on the
   [ASD download page](https://www.asd-europe.org/standards-specifications/simplified-technical-english/download-asd-ste-100).
2. Keep the PDF on your computer, outside the repository.
3. For word searches, make a text copy of the PDF.

### What STE applies to

STE is written for technical documentation. Fini also applies it to code and
to talk:

- Names in code: files, modules, types, functions, methods, fields,
  constants, commands, and test hooks.
- Comments in code and log messages.
- Documents in `docs/` and `specs/`, and agent instructions (skills,
  `CLAUDE.md`, `AGENTS.md`).
- Text on the screens of the app.
- Pull request titles and descriptions, and commit messages.
- How agents talk to the person they work with.

### Which words to use

Use a word only when it is one of these (rule 1.1):

1. **An approved word from the dictionary**, used as its part of speech and
   with its meaning (rules 1.2 to 1.4).
2. **A technical noun** of our subject field (rules 1.5 to 1.11): a name for
   a thing in Bluetooth, networks, computing, or Fini itself.
3. **A technical verb** of our subject field (rules 1.12 and 1.13).

Take every word first from Fini's code, docs and glossary; then from the best-practice source of the topic. Never make up a word.

[`glossary.md`](glossary.md) is Fini's list of technical nouns and technical
verbs. STE calls this list the company glossary. A technical noun or verb that
is not in the glossary is not approved yet.

Do not use jargon or invented words (rule 1.10). Use one technical noun for
one item (rule 1.11). Do not give the same item a second name in a different
file.

When you need a word that is not approved:

1. Look for the word in the dictionary. Its entry often gives the approved
   word to use in its place.
2. If no approved word gives the meaning, find a technical noun or verb that
   people in Bluetooth, networks, or computing know.
3. Tell the project owner the new term. Give the term, its one meaning, and
   why no approved word gives this meaning.
4. Add the term to the glossary only after you get the approval of the
   project owner.

### Look up a word

The dictionary shows each word as an entry. The case of the entry tells you
the status of the word:

- **UPPERCASE entry: an approved word.** Use it only as the part of speech and
  with the meaning that the entry gives.
- **Lowercase entry: a word that is not approved.** The second column gives
  the approved words to use in its place.
- **No entry: the word is not in the dictionary.** It is not approved.

A word can be approved as one part of speech and not as another. Look at the
part of speech in the entry, not only at the word.

Search the text copy of the dictionary for the entry that starts with the
word, in uppercase and in lowercase. The glossary's list "Words deliberately
not used" gives the words that Fini replaced, with their replacements.

### Check a name before you write it

Do this check for each new name, before you write it in the code:

1. Divide the name into its words.
2. Look up each word in the dictionary.
3. Keep a word that has an uppercase entry with the part of speech that the
   name uses.
4. Keep a word that is a term in the glossary.
5. Keep a word of the language or of a library that Fini uses.
6. Replace each other word with the approved word from its entry.
7. If no approved word gives the meaning, stop. Ask the project owner for a
   new glossary term (see "Which words to use").

Do the same check for each new comment and each log message. Before you
commit, read your diff for the words in the glossary's list "Words
deliberately not used".

### How to write sentences

- Write procedures (steps to do) in sentences of 20 words or fewer
  (rule 5.1). Write one instruction in each sentence (rule 5.2). Use the
  command form (rule 5.3).
- Write descriptions in sentences of 25 words or fewer (rule 6.3). Give
  information step by step (rule 6.1).
- Use the active voice (rule 3.6).
- Use a vertical list for complex text (rule 4.3).
- Do not omit words. Do not use contractions (rule 4.2).
- Use American English spelling (rule 1.14).

### Change to STE

Fini started to use STE in October 2026. During the change to STE:

- All new text and code follows STE.
- When you change code for your task, change its names, comments, and text to STE too.
- Text and code that nobody changes stay as they are until somebody changes
  them.

## Names in code

Make each name from approved words and glossary terms, after the check
above.

Give a name the positive form: name the state that is, not the state that is
not. Use words such as "not", "no", "non" and "un" in a name only when no
positive word gives the meaning. Write comments and log messages in the
positive form too, where you can. Keep the words of the language (Rust, TypeScript, and Vue keywords)
and the names from libraries that Fini uses as they are. A wire message name
is a technical noun of the Fini protocol.

New files and new terms need the approval of the project owner before you
make them.

### Names tell the role

- The name of a type ends with its role from
  [`code-design.md`](architecture/code-design.md): `…Service`,
  `…Repository`, `…DataSource`, and the enum `Event` (its variants have no suffix).
- A model is one noun, with no role word: `Device`, `Quest`.
- An interface is the role or the general noun: `Service`, `Scanner`. Each
  implementation adds the word that makes it different: `BluetoothService`,
  `NetworkScanner`.
- A file name is `<name>.<role>.<extension>`: `device.service.rs`,
  `device.repository.rs`, `device.commands.rs`, `device.store.ts`. A model
  file is the noun only: `device.rs`. In Rust, the module of such a file is
  declared with `#[path]`.
- A Tauri command name starts with the name of its service:
  `device_unpair`.

### Module layout

The code is in role folders (ADR-0010 D3): `commands/`, `models/`,
`repositories/`, `services/`. A file has the name of its class and a dotted
role suffix: `device.service.rs`, `channel.repository.rs`,
`device.commands.rs`, `device.store.ts`. How two devices reach each other is
in [`docs/architecture/communication.md`](architecture/communication.md).

Give each file directly in `services/` the suffix `.service.rs`
(`reminder.service.rs`), and each file directly in `repositories/` the suffix
`.repository.rs` or `.data-source.rs`; `mod.rs` and the files in the folder of one service
(`services/cli/tests.rs`) keep their names. `npm run lint:rust` checks it.

The existing custom check does not yet accept the new data-source suffix.
Its cleanup is deferred; keep its wiring unchanged during the working-version stage.

Give a module the name of the concept that it owns, not the name of the trait
that it exports.

ADRs 0001 to 0009 are older than this layout. They refer to old paths such as
`services/communication/{pairing,channel,sync}/` and
`services/{transport,space_sync,device_connection}/`. They are records of the
decisions as they were made, so they stay as they are.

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

### Plurals

- **A table has a plural name** when a row is one item that you can count. A
  table keeps its name when the name is a mass noun or an activity log.
- **A directory that holds many items has a plural name.**
- **A module for one concept has a singular name.**
- **A folder that groups the parts of a screen has a singular name**: the
  name of the item that the parts belong to.
- **A type has a singular name.** A type for a collection says that it is a
  collection.

### Case

- **Files**: kebab-case where the framework allows it. Vue single-file
  components use `PascalCase.vue`, and Rust modules use `snake_case.rs`, as
  their tools expect.
- **Rust**: `snake_case` items, `PascalCase` types, `SCREAMING_SNAKE_CASE`
  constants.
- **TypeScript**: `camelCase` local names and functions, `PascalCase` types.
  A field that goes across the Tauri bridge keeps the Rust spelling on the two
  sides: one name for each field.
- **DOM hooks**: `data-testid` and `data-*` attributes are kebab-case. They
  give the name of the item, not its position.
- **Tauri commands**: `snake_case`, with the name of their service as the
  prefix (`device_*`, `channel_*`, `space_sync_*`).
