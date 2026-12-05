import { test, expect } from '@playwright/test';
import { CliClient, createCliClient } from './fixtures/cli.ts';

interface PairedDevice {
  peer_device_id: string;
  display_name: string;
  last_seen_at: string | null;
}

interface SpaceSyncStatus {
  peer_device_id: string | null;
  mapped_space_ids: string[];
}

let cli: CliClient;

test.beforeEach(() => {
  cli = createCliClient();
});

test.afterEach(() => {
  cli.close();
});

test('CLI changes paired-device records and reads sync mappings without a session', async () => {
  const saved = cli.run<PairedDevice>([
    'device', 'paired', 'save',
    '--peer-device-id', 'peer-a',
    '--display-name', 'Peer A',
  ]);
  expect(saved.peer_device_id).toBe('peer-a');

  cli.run(['device', 'paired', 'update-last-seen', '--peer-device-id', 'peer-a', '--last-seen-at', '2026-05-28T12:00:00Z']);

  const devices = cli.run<PairedDevice[]>(['device', 'paired', 'list']);
  expect(devices).toHaveLength(1);
  expect(devices[0].last_seen_at).toBe('2026-05-28T12:00:00Z');

  expect(cli.run<string[]>(['sync', 'mappings', 'list', '--peer-device-id', 'peer-a'])).toEqual([]);

  // Session-only commands are not part of the CLI (implementation plan A15).
  // A rejected mapping write must leave the local mapping state unchanged.
  expect(() =>
    cli.run<string[]>([
      'sync', 'mappings', 'update',
      '--peer-device-id', 'peer-a',
      '--mapped-space-id', '1',
    ]),
  ).toThrow("unrecognized subcommand 'update'");

  const status = cli.run<SpaceSyncStatus>(['sync', 'status', '--peer-device-id', 'peer-a']);
  expect(status.peer_device_id).toBe('peer-a');
  expect(status.mapped_space_ids).toEqual([]);

  cli.run(['device', 'paired', 'unpair', '--peer-device-id', 'peer-a']);
  expect(cli.run<PairedDevice[]>(['device', 'paired', 'list'])).toHaveLength(0);
});

test('CLI quest writes remain available to separate reader processes', async () => {
  const created = cli.run<{ id: string; title: string; space_id: string }>([
    'quest', 'create', '--title', 'sync from cli',
  ]);
  expect(created.id).toBeTruthy();
  expect(cli.run(['quest', 'get', '--id', created.id])).toMatchObject({
    id: created.id, title: 'sync from cli', space_id: created.space_id,
  });

  cli.run(['quest', 'update', '--id', created.id, '--title', 'changed by another process']);
  expect(cli.run(['quest', 'get', '--id', created.id])).toMatchObject({
    id: created.id, title: 'changed by another process', space_id: created.space_id,
  });
});

test('persistent settings core is available from CLI', async () => {
  expect(cli.run<{ mode: string }>(['settings', 'theme-get']).mode).toBe('system');
  expect(cli.run<{ mode: string }>(['settings', 'theme-set', '--mode', 'dark']).mode).toBe('dark');
  expect(cli.run<{ mode: string }>(['settings', 'theme-get']).mode).toBe('dark');
});
