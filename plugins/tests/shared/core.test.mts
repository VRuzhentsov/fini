import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import type { TestContext } from 'node:test';
import { DatabaseSync } from 'node:sqlite';
import { Command, RelationCommand, execute } from '../../agent/shared/core.mts';
import { SqliteRelationsRepository } from '../../agent/shared/store.mts';

const CLI = fileURLToPath(new URL('../../agent/shared/cli.mts', import.meta.url));
const uuid = '60eba7ee-1dd7-48fb-969d-e68a263ed0a0';
function fixture(t: TestContext) {
  assert.ok(process.env.TMPDIR);
  const home = mkdtempSync(join(process.env.TMPDIR, 'fini-core-'));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const env: NodeJS.ProcessEnv = { ...process.env, HOME: home, HERMES_HOME: join(home, 'hermes'),
    XDG_DATA_HOME: join(home, 'data'), XDG_CONFIG_HOME: join(home, 'config'),
    FINI_AGENT_SESSIONS_DB: join(home, '.fini', 'agent-sessions.db') };
  const quests = ['first', 'second'].map(title => {
    const p = spawnSync('fini', ['quest', 'create', '--title', title, '--json'], { env, encoding: 'utf8' });
    assert.equal(p.status, 0, p.stderr); return JSON.parse(p.stdout).id as string;
  });
  const current = { agent: 'hermes', session_id: 'runtime-a' };
  function call(command: string, raw_args: string, identity: unknown = current, extra = {}, environment = env) {
    const p = spawnSync(process.execPath, [CLI], { env: environment, input: JSON.stringify({
      command, raw_args, current: identity, ...extra,
    }), encoding: 'utf8', timeout: 20_000 });
    assert.equal(p.status, 0, p.stderr); return JSON.parse(p.stdout);
  }
  return { home, env, quests, call, path: env.FINI_AGENT_SESSIONS_DB! };
}
// The session IDs of an agent group, without the folder and resume fields.
type Item = { session_id: string };
type Group = { agent: string; primary: Item | null; related: Item[] };
const ids = ({ agent, primary, related }: Group) => ({ agent, primary: primary?.session_id ?? null,
  related: related.map(item => item.session_id) });

test('many-to-many relations and primary lifecycle through the real Fini CLI', t => {
  const { call, quests: [q, other], path } = fixture(t);
  assert.ok(q && other);
  assert.equal(call(Command.Link, q).changed, true);
  call(Command.Link, `${q} --agent hermes --session runtime-b`);
  call(Command.Link, `${q} --agent claude --session ${uuid}`);
  call(Command.Link, other);
  assert.equal(call(Command.Link, q).changed, false);
  assert.deepEqual(call(Command.Relations, `--quest ${q}`).agents.map(ids), [
    { agent: 'claude', primary: uuid, related: [] },
    { agent: 'hermes', primary: 'runtime-a', related: ['runtime-b'] },
  ]);
  assert.equal(call(Command.Relations, '').quests.length, 2);
  assert.equal(call(Command.Relations, `--agent claude --session ${uuid}`).quests.length, 1);
  call(Command.Link, `${q} --agent hermes --session runtime-b --primary`);
  assert.equal(call(Command.Link, q).changed, false);
  assert.equal(call(Command.Relations, `--quest ${q}`).agents[1].primary.session_id, 'runtime-b');
  // An unlink of the primary leaves no primary; a later link does not take it.
  call(Command.Unlink, `${q} --agent hermes --session runtime-b`);
  call(Command.Link, `${q} --agent hermes --session runtime-c`);
  assert.deepEqual(ids(call(Command.Relations, `--quest ${q}`).agents[1]), {
    agent: 'hermes', primary: null, related: ['runtime-a', 'runtime-c'],
  });
  call(Command.Link, `${q} --primary`);
  call(Command.Unlink, q);
  assert.equal(call(Command.Unlink, q).changed, false);
  assert.equal(call(Command.Relations, `--quest ${q}`).agents[1].primary, null);
  assert.equal(call(Command.Relations, '').quests.length, 1);
  const db = new DatabaseSync(path, { readOnly: true });
  assert.deepEqual({ ...db.prepare('PRAGMA integrity_check').get() }, { integrity_check: 'ok' }); db.close();
});

test('missing quest, CLI errors and malformed arguments change no links', t => {
  const { call, home, path, env, quests: [q] } = fixture(t);
  assert.ok(q);
  assert.ok(call(Command.Link, 'missing').error);
  assert.equal(existsSync(path), false);
  for (const [command, args] of [
    [Command.Link, ''], [Command.Link, `${q} extra`], [Command.Link, `${q} --agent hermes`],
    [Command.Link, `${q} --session s`], [Command.Link, `${q} --agent hermes --agent claude --session s`],
    [Command.Link, `${q} --clear`], [Command.Link, `${q} --agent claude --session bad`],
    [Command.Link, `${q} --unknown x`], [Command.Link, `${q} --session=a`], [Command.Link, '"open'],
    [Command.Unlink, `${q} --primary`], [Command.Relations, q], [Command.Relations, '--primary'],
    [Command.Relations, `--quest ${q} --agent hermes --session s`], [Command.Relations, '--clear'],
  ]) assert.ok(call(command!, args!, null).error, `${command} ${args}`);
  assert.equal(existsSync(path), false);
  call(Command.Link, q);
  const before = readFileSync(path);
  assert.ok(call(Command.Link, 'missing').error);
  assert.deepEqual(readFileSync(path), before);
  const bin = join(home, 'bin'); mkdirSync(bin);
  for (const script of ['#!/bin/sh\nexit 1\n', '#!/bin/sh\nprintf not-json\n', '#!/bin/sh\nprintf \'{"id":"different"}\'\n']) {
    writeFileSync(join(bin, 'fini'), script, { mode: 0o700 });
    assert.ok(call(Command.Link, q, undefined, {}, { ...env, PATH: `${bin}:${env.PATH}` }).error);
    assert.deepEqual(readFileSync(path), before);
  }
});

test('parsed IDs remain exact; runtime and explicit identities stay separate', () => {
  const current = { agent: 'hermes', session_id: ' Current / 漢字 ' };
  const c = new RelationCommand(Command.Link, "' 001 / 漢字 \"quest\" ' --agent other --session ' 00ABC '", current);
  assert.equal(c.quest, ' 001 / 漢字 "quest" ');
  assert.deepEqual(c.session, { agent: 'other', session_id: ' 00ABC ' });
  assert.deepEqual(new RelationCommand(Command.Link, '001', current).session, current);
  assert.equal(new RelationCommand(Command.Link, '001 --primary', current).primary, true);
  for (const session_id of [null, '', ' ', 'a\n', 'a\0']) {
    assert.throws(() => new RelationCommand(Command.Link, '001', { agent: 'hermes', session_id }));
  }
  assert.throws(() => new RelationCommand(Command.Link, '001 --agent Hermes --session a', current));
  assert.equal((execute({ command: Command.Link, raw_args: '001', current, db_path: 'relative' }) as { error: string }).error,
    'Database path must be an absolute file path.');
});

test('SQLite constraints preserve unique links and at most one primary per quest and agent', t => {
  const { path } = fixture(t), repository = new SqliteRelationsRepository(path);
  repository.link('001', { agent: 'hermes', session_id: 'a' });
  repository.link('001', { agent: 'hermes', session_id: 'b' });
  repository.close();
  const db = new DatabaseSync(path); t.after(() => db.close());
  assert.throws(() => db.prepare('INSERT INTO relations (quest_id, agent, session_id, is_primary) VALUES (?, ?, ?, ?)').run('001', 'hermes', 'a', null), /UNIQUE/);
  assert.throws(() => db.prepare('UPDATE relations SET is_primary=1 WHERE session_id=?').run('b'), /UNIQUE/);
  assert.throws(() => db.prepare('UPDATE relations SET is_primary=0').run(), /CHECK/);
  db.prepare('INSERT INTO relations (quest_id, agent, session_id, is_primary) VALUES (?, ?, ?, ?)').run('001', 'claude', uuid, 1);
  assert.deepEqual({ ...db.prepare('SELECT count(*) AS n FROM relations').get() }, { n: 3 });
});

test('independent SQLite writers retain all links and one first primary', async t => {
  const { env, quests: [quest], call } = fixture(t);
  assert.ok(quest);
  const workers = Array.from({ length: 12 }, (_, i) => {
    const child = spawn(process.execPath, [CLI], { env, stdio: ['pipe', 'pipe', 'pipe'] });
    let out = '', err = ''; child.stdout.on('data', v => { out += v; }); child.stderr.on('data', v => { err += v; });
    const done = once(child, 'close').then(([code]) => {
      assert.equal(code, 0, err); assert.equal(JSON.parse(out).error, undefined, out);
    });
    child.stdin.end(JSON.stringify({ command: Command.Link, raw_args: quest,
      current: { agent: i % 2 ? 'hermes' : 'other', session_id: `s-${i % 8}` } }));
    return done;
  });
  await Promise.all(workers);
  const result = call(Command.Relations, `--quest ${quest}`);
  assert.equal(result.agents.length, 2);
  for (const group of result.agents) {
    assert.ok(group.primary); assert.equal(group.related.length, 3);
  }
});

test('session relations expand each quest one level and stop', t => {
  const { call, env, quests: [q, other] } = fixture(t);
  assert.ok(q && other);
  // Two sessions share two quests: a recursive expansion would loop between them.
  call(Command.Link, q); call(Command.Link, other);
  call(Command.Link, `${q} --agent claude --session ${uuid}`);
  call(Command.Link, `${other} --agent claude --session ${uuid}`);
  const listed = call(Command.Relations, '');
  assert.deepEqual(listed.quests.map((quest: { agents: Group[] }) => ({ ...quest, agents: quest.agents.map(ids) })),
    [q, other].sort().map(id => ({
    quest_id: id, title: id === q ? 'first' : 'second', is_primary: true,
    agents: [{ agent: 'claude', primary: uuid, related: [] },
      { agent: 'hermes', primary: 'runtime-a', related: [] }],
  })));
  // A session has no quest list inside an agent group, at any depth.
  for (const quest of listed.quests) {
    for (const group of quest.agents) {
      assert.deepEqual(Object.keys(group).sort(), ['agent', 'primary', 'related']);
      for (const item of [group.primary, ...group.related]) {
        assert.deepEqual(Object.keys(item).sort().filter(key => key !== 'note'), ['cwd', 'resume', 'session_id']);
      }
    }
  }
  // The other direction also stops: a quest lists sessions, not their quests.
  assert.equal(JSON.stringify(call(Command.Relations, `--quest ${q}`)).includes('"quests"'), false);
  // A quest that Fini no longer has keeps its link and shows a null title.
  assert.equal(spawnSync('fini', ['quest', 'delete', '--id', other], { env }).status, 0);
  const after = call(Command.Relations, '').quests.find((row: { quest_id: string }) => row.quest_id === other);
  assert.equal(after.title, null);
  assert.equal(after.agents.length, 2);
});

test('link --primary takes the primary and keeps the former one related', t => {
  const { call, env, quests: [q] } = fixture(t);
  assert.ok(q);
  call(Command.Link, q);
  call(Command.Link, `${q} --agent hermes --session runtime-b`);
  const promoted = call(Command.Link, `${q} --agent hermes --session runtime-b --primary`);
  assert.equal(promoted.changed, true);
  assert.deepEqual(promoted.agents.map(ids), [{ agent: 'hermes', primary: 'runtime-b', related: ['runtime-a'] }]);
  assert.equal(call(Command.Link, `${q} --agent hermes --session runtime-b --primary`).changed, false);
  assert.ok(call(Command.Unlink, `${q} --primary`).error);
  // The model tools send the same option as the true/false field primary.
  const p = spawnSync(process.execPath, [CLI], { env, encoding: 'utf8', input: JSON.stringify({ command: Command.Link,
    input: { quest_id: q, primary: true }, current: { agent: 'hermes', session_id: 'runtime-a' } }) });
  assert.equal(JSON.parse(p.stdout).agents[0].primary.session_id, 'runtime-a');
});

test('relations give a resume command for each Claude and Hermes session', t => {
  const { call, quests: [q] } = fixture(t);
  assert.ok(q);
  const other = '70eba7ee-1dd7-48fb-969d-e68a263ed0a0';
  const claude = (session_id: string, cwd?: string) => ({ agent: 'claude', session_id, ...(cwd === undefined ? {} : { cwd }) });
  call(Command.Link, q, claude(uuid, "/home/a/it's here"));
  call(Command.Link, q, claude(other));
  call(Command.Link, q);
  call(Command.Link, `${q} --agent hermes --session 'odd id'`);
  // The folder applies only to the current session: an explicit target gets none.
  call(Command.Link, `${q} --agent other --session s-1`, claude(uuid, '/home/a'));
  // A link again without a folder keeps the folder; a link with a folder replaces it.
  assert.equal(call(Command.Link, q, claude(uuid)).changed, false);
  assert.equal(call(Command.Link, q, claude(other, '/srv/b')).changed, false);
  assert.equal(call(Command.Link, q, claude(other, 'relative')).changed, false);
  assert.deepEqual(call(Command.Relations, `--quest ${q}`).agents, [
    { agent: 'claude', primary: { session_id: uuid, cwd: "/home/a/it's here",
      resume: `cd '/home/a/it'"'"'s here' && claude --resume ${uuid}` },
    related: [{ session_id: other, cwd: '/srv/b', resume: `cd /srv/b && claude --resume ${other}` }] },
    { agent: 'hermes', primary: { session_id: 'runtime-a', cwd: null, resume: 'hermes --resume runtime-a' },
      related: [{ session_id: 'odd id', cwd: null, resume: "hermes --resume 'odd id'" }] },
    { agent: 'other', primary: { session_id: 's-1', cwd: null, resume: null }, related: [] },
  ]);
  call(Command.Unlink, q, claude(other));
  call(Command.Link, q, claude(other));
  assert.deepEqual(call(Command.Relations, `--quest ${q}`).agents[0].related, [{ session_id: other, cwd: null,
    resume: `claude --resume ${other}`,
    note: 'The folder of this session is unknown. Run this command in the project folder of the session.' }]);
});

test('a database from before the cwd column gets the column and keeps its links', t => {
  const { call, path, quests: [q] } = fixture(t);
  assert.ok(q);
  mkdirSync(dirname(path), { recursive: true });
  const old = new DatabaseSync(path);
  old.exec(`CREATE TABLE relations (quest_id TEXT NOT NULL, agent TEXT NOT NULL, session_id TEXT NOT NULL,
    is_primary INTEGER CHECK (is_primary IS NULL OR is_primary = 1), PRIMARY KEY (quest_id, agent, session_id))`);
  old.prepare('INSERT INTO relations VALUES (?, ?, ?, ?)').run(q, 'claude', uuid, 1);
  old.close();
  assert.deepEqual(call(Command.Relations, `--quest ${q}`).agents[0].primary,
    { session_id: uuid, cwd: null, resume: `claude --resume ${uuid}`,
      note: 'The folder of this session is unknown. Run this command in the project folder of the session.' });
  call(Command.Link, q, { agent: 'claude', session_id: uuid, cwd: '/srv/a' });
  assert.equal(call(Command.Relations, `--quest ${q}`).agents[0].primary.resume, `cd /srv/a && claude --resume ${uuid}`);
  const db = new DatabaseSync(path, { readOnly: true });
  assert.deepEqual((db.prepare('PRAGMA table_info(relations)').all() as { name: string }[]).map(column => column.name),
    ['quest_id', 'agent', 'session_id', 'is_primary', 'cwd']);
  db.close();
});
