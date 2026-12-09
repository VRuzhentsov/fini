import { test, expect } from '../test-device.ts';
import type { TestDevice } from '../test-device.ts';
import { pairTestDevices } from '../helpers/device-sync.ts';
import { syncPersonalSpace } from '../helpers/personal-sync.ts';
import { pollUntil } from '../helpers/dom.ts';
import { ChannelKind } from '../../../../src/utils/channel.ts';
import { Deleted, QuestOrder } from '../../../../src/utils/quest.ts';
import type { Quest } from '../../../../src/stores/quest.ts';

/**
 * Proves the Network part of the channel order on two running apps.
 * The apps pair through Add Device, map Personal, and sync a quest in both
 * directions without a sync command. Each device must report a Network session.
 * The Bluetooth part is in `peer-sync-over-ble.spec.ts`.
 */
test('an exchange between paired test devices on one network runs over the network channel', async ({
  testDeviceA,
  testDeviceB,
}) => {
  const [syncedA, syncedB] = await pairTestDevices([testDeviceA, testDeviceB], { pairInUi: true });

  await syncPersonalSpace(testDeviceA, syncedB.identity.device_id, testDeviceB, syncedA.identity.device_id);
  const title = `network exchange ${Date.now()}`;
  const created = await testDeviceA.invoke<Quest>('quest_create', {
    input: { title, description: 'Created on A', space_id: '1', is_checklist: false },
  });
  expect(created.id).toBeTruthy();
  const expected = { id: created.id, title, description: 'Created on A', space_id: '1' };
  expect(created).toMatchObject(expected);
  expect(await waitForQuest(testDeviceB, expected)).toMatchObject(expected);

  const edited = { ...expected, title: `${created.title} edited on B`, description: 'Edited on B' };
  const updated = await testDeviceB.invoke<Quest>('quest_update', {
    id: created.id,
    input: { title: edited.title, description: edited.description },
  });
  expect(updated).toMatchObject(edited);
  expect(await waitForQuest(testDeviceA, edited)).toMatchObject(edited);

  for (const [current, peer] of [[syncedA, syncedB], [syncedB, syncedA]]) {
    const kind = await pollUntil(`${current.testDevice.slug} has a Network session`, async () => {
      const channel = await current.testDevice.invoke<ChannelKind | null>('space_sync_session_channel', {
        peerDeviceId: peer.identity.device_id,
      });
      return channel === ChannelKind.Network ? channel : false;
    }, 30_000, 250);
    expect(kind).toBe(ChannelKind.Network);
  }
});

async function waitForQuest(
  testDevice: TestDevice,
  expected: Pick<Quest, 'id' | 'title' | 'description' | 'space_id'>,
): Promise<Quest> {
  return pollUntil(`${testDevice.slug} receives quest ${expected.id}`, async () => {
    const quests = await testDevice.invoke<Quest[]>('quest_list', {
      input: {
        filter: { quest_ids: [expected.id], space_ids: [expected.space_id], deleted: Deleted.Exclude },
        order_by: QuestOrder.List,
        page: null,
      },
    });
    expect(quests.length, 'the selected quest has no duplicate').toBeLessThanOrEqual(1);
    const quest = quests[0];
    return quest?.id === expected.id && quest.title === expected.title && quest.description === expected.description
      && quest.space_id === expected.space_id ? quest : false;
  }, 60_000, 500);
}
