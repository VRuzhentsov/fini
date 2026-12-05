import { test, expect } from '../test-device.ts';
import type { TestDevice } from '../test-device.ts';
import type { Quest } from '../../../../src/stores/quest.ts';
import { Deleted, QuestOrder } from '../../../../src/utils/quest.ts';
import { pairTestDevices } from '../helpers/device-sync.ts';
import { pollUntil } from '../helpers/dom.ts';
import {
  syncPersonalSpace,
  expectNoIncomingSpaceSyncDialog,
  openDeviceDetailsFromSettings,
  waitForPersonalLastSyncedLabel,
} from '../helpers/personal-sync.ts';

const PERSONAL_SPACE_ID = '1';

test('device can request Personal space sync and peer confirms it', async ({ testDeviceA, testDeviceB }) => {
  const [syncedA, syncedB] = await pairTestDevices([testDeviceA, testDeviceB], { pairInUi: true });

  await syncPersonalSpace(testDeviceA, syncedB.identity.device_id, testDeviceB, syncedA.identity.device_id);

  const [labelA, labelB] = await Promise.all([
    waitForPersonalLastSyncedLabel(testDeviceA, syncedB.identity.device_id),
    waitForPersonalLastSyncedLabel(testDeviceB, syncedA.identity.device_id),
  ]);

  expect(labelA).toContain('last synced:');
  expect(labelB).toContain('last synced:');
  await expectNoIncomingSpaceSyncDialog(testDeviceA);
  await expectNoIncomingSpaceSyncDialog(testDeviceB);
});

test('already mapped Personal space does not prompt again during automatic sync', async ({ testDeviceA, testDeviceB }) => {
  const [syncedA, syncedB] = await pairTestDevices([testDeviceA, testDeviceB], { pairInUi: true });

  await syncPersonalSpace(testDeviceA, syncedB.identity.device_id, testDeviceB, syncedA.identity.device_id);
  const title = `Personal sync ${Date.now()}`;
  const created = await testDeviceA.invoke<Quest>('quest_create', {
    input: { space_id: PERSONAL_SPACE_ID, title },
  });
  await waitForQuest(testDeviceB, created.id, title);
  await expectNoIncomingSpaceSyncDialog(testDeviceA);
  await expectNoIncomingSpaceSyncDialog(testDeviceB);

  const editedTitle = `${title} (edited on B)`;
  await testDeviceB.invoke('quest_update', { id: created.id, input: { title: editedTitle } });
  await waitForQuest(testDeviceA, created.id, editedTitle);

  await expectNoIncomingSpaceSyncDialog(testDeviceA);
  await expectNoIncomingSpaceSyncDialog(testDeviceB);
});

test('ending and re-enabling Personal sync records the end then syncs again', async ({ testDeviceA, testDeviceB }) => {
  const [syncedA, syncedB] = await pairTestDevices([testDeviceA, testDeviceB], { pairInUi: true });

  await syncPersonalSpace(testDeviceA, syncedB.identity.device_id, testDeviceB, syncedA.identity.device_id);

  await testDeviceA.invoke<string[]>('space_sync_update_mappings', {
    peerDeviceId: syncedB.identity.device_id,
    mappedSpaceIds: [],
  });
  const localStatus = await testDeviceA.invoke<{
    mapped_space_ids: string[];
    end_of_sync_at_by_space: Record<string, string | null>;
  }>('space_sync_status', { peerDeviceId: syncedB.identity.device_id });
  expect(localStatus.mapped_space_ids).not.toContain(PERSONAL_SPACE_ID);
  expect(localStatus.end_of_sync_at_by_space[PERSONAL_SPACE_ID]).toBeTruthy();

  // The open session must deliver the stored end to the peer.
  const endedStatus = await pollUntil(
    'peer records the end of Personal sync',
    async () => {
      const status = await testDeviceB.invoke<{
        mapped_space_ids: string[];
        end_of_sync_at_by_space: Record<string, string | null>;
      }>('space_sync_status', { peerDeviceId: syncedA.identity.device_id });
      if (status.mapped_space_ids.includes(PERSONAL_SPACE_ID)) {
        return false;
      }
      return status;
    },
  );
  expect(endedStatus.mapped_space_ids).not.toContain(PERSONAL_SPACE_ID);
  expect(endedStatus.end_of_sync_at_by_space[PERSONAL_SPACE_ID])
    .toBe(localStatus.end_of_sync_at_by_space[PERSONAL_SPACE_ID]);

  const title = `Personal sync resumed ${Date.now()}`;
  const created = await testDeviceA.invoke<Quest>('quest_create', {
    input: { space_id: PERSONAL_SPACE_ID, title },
  });
  expect(await testDeviceB.invoke<Quest[]>('quest_list', {
    input: {
      filter: { quest_ids: [created.id], space_ids: [PERSONAL_SPACE_ID], deleted: Deleted.Exclude },
      order_by: QuestOrder.List,
      page: null,
    },
  })).toEqual([]);

  await testDeviceA.invoke<string[]>('space_sync_update_mappings', {
    peerDeviceId: syncedB.identity.device_id,
    mappedSpaceIds: [PERSONAL_SPACE_ID],
  });
  await openDeviceDetailsFromSettings(testDeviceB, syncedA.identity.device_id);
  await testDeviceB.page.waitForSelector(
    `[data-testid="incoming-space-sync-dialog"][data-dialog-kind="approve"][data-peer-device-id="${syncedA.identity.device_id}"][data-space-id="${PERSONAL_SPACE_ID}"]`,
    60_000,
  );
  await testDeviceB.page.click('[data-testid="approve-space-sync"]');

  expect(await waitForQuest(testDeviceB, created.id, title)).toMatchObject({
    id: created.id,
    title,
    space_id: PERSONAL_SPACE_ID,
  });
  const editedTitle = `${title} (edited on B)`;
  await testDeviceB.invoke('quest_update', { id: created.id, input: { title: editedTitle } });
  await waitForQuest(testDeviceA, created.id, editedTitle);

  const [labelA, labelB] = await Promise.all([
    waitForPersonalLastSyncedLabel(testDeviceA, syncedB.identity.device_id),
    waitForPersonalLastSyncedLabel(testDeviceB, syncedA.identity.device_id),
  ]);
  expect(labelA).toContain('last synced:');
  expect(labelB).toContain('last synced:');
});

async function waitForQuest(testDevice: TestDevice, id: string, title: string): Promise<Quest> {
  return pollUntil(`${testDevice.slug} has quest ${id} with title "${title}"`, async () => {
    await expectNoIncomingSpaceSyncDialog(testDevice);
    const quests = await testDevice.invoke<Quest[]>('quest_list', {
      input: {
        filter: { space_ids: [PERSONAL_SPACE_ID], quest_ids: [id], deleted: Deleted.Exclude },
        order_by: QuestOrder.List,
        page: null,
      },
    });
    return quests.find((quest) => quest.id === id && quest.title === title) ?? false;
  }, 60_000, 1_000);
}
