# Database access

How Fini's code reaches the SQLite database. The code follows this page; when
they differ, the code is wrong.

## The parts

Repositories use data-source ports to separate shared documents from device
data. Data ownership and per-document files are in
[`architecture/data.md`](architecture/data.md).

```text
app or CLI start
  services and commands
    repositories                 hold the ports that they need
      DbDataSource               port for device SQL data
        DieselDbDataSource       adapter
          DbPool                 pooled SQLite connections
      SpaceDocDataSource         port for synced space documents
        LoroSpaceDocDataSource    adapter; documents, files and cache
```

- **Pool** (`DbPool`, `services/db.service.rs`): the process's pool of SQLite
  connections. App and CLI each make their own pool at start. Migrations finish
  before data sources and repositories are made.
- **Data sources** (`repositories/*.data-source.rs`): ports and adapters are
  limited to the repository layer. `DieselDbDataSource` owns pool access and
  SQLite transactions. `LoroSpaceDocDataSource` alone knows the Loro documents
  and files. It gives repositories cached models, bytes and plain Rust values.
- **Repository** (`repositories/*.repository.rs`): an object with its own
  constructor and the data-source ports that it needs.
  Make each repository once in app setup
  or `CliContext::new`. Give repositories to services by constructor injection,
  to commands as Tauri managed state and to the CLI in `CliContext`.
  Repositories have no shared constructor trait.
- **Connection**: `DieselDbDataSource` takes one pooled connection for one call
  and gives it back at the end. Repositories keep the port, not a connection.
  One SQLite transaction uses one connection for all its device-row writes.

Storage conversion stays in the repository layer. The adapters own conversion
between stored values and domain models. Models, services, commands and the
frontend see no Loro type or SQL connection. See
[`code-design.md`](architecture/code-design.md#objects-own-their-state-and-their-behavior).

## Rules

1. `DbPool` opens the live database. `DieselDbDataSource` takes its connections
   from that pool; commands and services reach storage through repositories.
2. `DieselDbDataSource` takes one connection for one call and gives it back
   at the end. Keep the pool in the adapter, not a connection. Hold no
   connection across an `.await`.
3. Keep SQL in the `DieselDbDataSource` adapter. Repositories express data
   operations through the port. Commands and services call repositories.
4. Device-row writes that must be saved together use one transaction on one
   connection through `DbDataSource`. A concrete repository coordinates an
   operation that uses both ports. Follow
   [Data ownership](architecture/data.md#data-ownership) for its write order;
   Loro and SQLite cannot share a transaction.

5. A transaction that writes begins with `IMMEDIATE`, not as a plain
   `transaction`. `WriteTransaction::write_transaction` (`db.service.rs`) does this
   for code with `String` errors, and gives the closure's error back. A deferred transaction that reads first and writes later
   fails at once when another connection wrote in between (SQLite
   `SQLITE_BUSY_SNAPSHOT`); `busy_timeout` does not help it. An immediate
   transaction takes the write lock at its start, so another writer waits
   for it. The tests in `db.service.rs` (`write_lock_tests`) show both.
6. Save shared changes as durable Loro updates. Follow
   [Data ownership](architecture/data.md#data-ownership) for write order and
   cleanup. SpaceSync compares document state instead of keeping an outbox.
7. Publish events after durable writes, on `EventBus` (ADR-0010 D8).
   Repositories publish nothing. Commands and import callers publish domain
   facts; subscribers read the current state through repositories.
   The event contract is in
   [Quest events](architecture/communication.md#quest-events).

## Each connection is set up the same way

The pool sets these on each connection that it opens, in this order:

1. `PRAGMA busy_timeout = 15000`: a connection that finds the database
   locked waits up to 15 s. It comes first: the next step needs it.
2. `PRAGMA foreign_keys = ON`.
3. `PRAGMA journal_mode = WAL`: readers and one writer work at the same time.

Each pragma is its own statement. Diesel runs only the first statement of a
string with `;` in it.

The migrations run once, before the pool is shared: `db.service.rs` refuses a
database that has a migration this build does not know (a newer Fini wrote
it).

## Why a pool, not one shared connection

- Diesel's documentation shows a pool for code that runs on more than one
  thread, and Tauri's own SQL plugin keeps a pool in managed state.
- Fini works on several threads at the same time: UI commands, SpaceSync,
  the network and Bluetooth channels. With WAL they read in parallel; SQLite
  lets one of them write at a time, and the others wait (`busy_timeout`).
- A transaction needs all its writes on one connection. In Rust that is the
  connection that the transaction gives to its closure (`|conn|`), so no lock
  of our own is necessary.

One connection for the whole app (as Laravel has in one PHP request) was
considered. PHP runs one request at a time in its process; Fini does not.
One shared connection needs a lock, and a transaction across repositories
needs that lock to be re-entrant (`parking_lot::ReentrantMutex`). That was
rejected: more code of our own, and every read waits for every write.

## Schema migrations

Fini is in open alpha ([`development.md`](development.md), "No legacy in
alpha"). Treat the current schema as the only supported schema: do not add
legacy mappings, conversion paths, compatibility tables, backup
normalization, or rollback compatibility unless the user explicitly asks for
them.

Use direct SQLite schema mutations (`ALTER TABLE ... ADD COLUMN`, `DROP COLUMN`, or `RENAME COLUMN`) whenever SQLite supports the required change. Do not use replacement tables for normal Fini schema work. If a required change cannot be made with direct SQLite mutations, it needs an explicit user decision; do not silently introduce a rebuild or compatibility layer.

### New installations and upgrades

Startup selects the schema path after it gets the SQLite write lock:

- An empty database with no applied migrations loads a fixed SQL schema.
  Initial shared data is created directly as
  [space documents](architecture/data.md#cutover), not exported from SQL.
- A database with applied migrations runs its remaining migrations, even if
  its data tables are empty.
- A database with application tables but no migration history is rejected.
  Startup keeps its data unchanged.

The fixed schema and the upgrade path produce the same tables, constraints,
indexes and local defaults. The fixed schema includes the tables retained by
[the cutover contract](architecture/data.md#cutover).

Startup records every migration that the fixed schema covers. Later migrations
remain pending until they run. Keep the schema fixed at its declared migration
version; add later changes as ordinary migrations. A schema comparison test
checks the fixed schema against the final historical SQL structure.

### Migration contract

1. Define the final schema first: types, nullability, defaults, constraints, indexes, and foreign keys.
2. Implement the new contract directly; do not map old values. Use defaults for fields that are newly introduced or intentionally reset.
3. Preserve unaffected columns and relationships.
4. Decide reversibility deliberately. A migration may be explicitly irreversible; do not recreate a legacy contract merely to provide rollback.

### Boundaries

- Database migrations change persisted shape and data only; product lifecycle rules belong in services.
- Diesel persistence for critical models belongs in the repository layer.
  Follow [A model does not know about storage](architecture/code-design.md#objects-own-their-state-and-their-behavior).
- Do not create durable database objects solely for migration convenience.

### Migration tests

- A migration test upgrades a real prior-version database through the migration and asserts the final schema and defaults.
- Migrations use direct SQLite mutations only and leave no replacement, backup, shadow, `_old`, or `_backup` tables.
- Diesel schema/model code agrees with the final schema.
- Use `SimpleConnection::batch_execute` for complete migration SQL scripts in tests. Do not split SQLite migration scripts on semicolons.
