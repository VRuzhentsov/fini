import { test, expect } from '../test-device.ts';
import type { TestDevice } from '../test-device.ts';
import {
  pairTestDevicesOverBluetooth,
  expectNetworkChannelUnavailable,
  waitForBluetoothRowConnectedInUi,
  waitForGreenChannel,
} from '../helpers/ble-sync.ts';
import {
  syncPersonalSpace,
  expectNoIncomingSpaceSyncDialog,
  waitForPersonalLastSyncedLabel,
} from '../helpers/personal-sync.ts';
import { pollUntil } from '../helpers/dom.ts';
import { ChannelKind } from '../../../../src/utils/channel.ts';
import { Deleted, QuestOrder } from '../../../../src/utils/quest.ts';

// Virtual Linux test devices on the ble-gatt mock radio, with the Network
// channel off. A worker option: Playwright starts a new worker for this file.
test.use({ testDeviceChannel: ChannelKind.Bluetooth });

const TIMEOUT_MS = 60_000;

interface Quest {
  id: string;
  title: string;
}

/**
 * Two virtual Linux apps use the ble-gatt mock radio with Network off.
 * The real Bluetooth channel service runs above that radio (docs/e2e.md).
 * Both Device pages show green, which proves a live session on each side.
 * A quest created through chat then syncs to B, and B's edit syncs to A.
 * Read-only quest_list calls prove delivery of the same id and title.
 * The live Personal sync specs separately prove the Focus UI updates.
 */
test('over Bluetooth only, the two sides become green, and one quest syncs in the two directions', async ({
  testDeviceA,
  testDeviceB,
}) => {
  const [syncedA, syncedB] = await pairTestDevicesOverBluetooth([testDeviceA, testDeviceB]);

  // For each peer, so the spec works on each source: a virtual Linux test
  // device hears no device, and on hardware the pair has no Network channel on.
  await expectNetworkChannelUnavailable(testDeviceA, syncedB.identity.device_id);
  await expectNetworkChannelUnavailable(testDeviceB, syncedA.identity.device_id);

  // Green on the two sides means a live session, also before a mapping.
  await waitForBluetoothRowConnectedInUi(testDeviceA, syncedB.identity.device_id);
  await waitForBluetoothRowConnectedInUi(testDeviceB, syncedA.identity.device_id);
  await waitForGreenChannel(testDeviceA, syncedB.identity.device_id);
  await waitForGreenChannel(testDeviceB, syncedA.identity.device_id);

  // The mapping starts data sync over the only channel these devices can use.
  await syncPersonalSpace(
    testDeviceA,
    syncedB.identity.device_id,
    testDeviceB,
    syncedA.identity.device_id,
    ChannelKind.Bluetooth,
  );
  await expectNoIncomingSpaceSyncDialog(testDeviceA);
  await expectNoIncomingSpaceSyncDialog(testDeviceB);

  // `syncPersonalSpace` proves only that each device recorded the
  // mapping, not that a sync went in the two directions. Thus the test waits
  // for the first sync, as `zz-personal-space-live-quest-sync.spec.ts` does,
  // before it makes a quest. Else the new quest and the first sync can occur
  // at the same time.
  await Promise.all([
    waitForPersonalLastSyncedLabel(testDeviceA, syncedB.identity.device_id),
    waitForPersonalLastSyncedLabel(testDeviceB, syncedA.identity.device_id),
  ]);

  const originalTitle = `BLE sync ${Date.now()}`;
  const editedTitle = `${originalTitle} (edited on B)`;

  const createdOnA = await createQuestInChat(testDeviceA, originalTitle);
  const questOnB = await findQuestByTitle(testDeviceB, originalTitle);
  expect(questOnB.id, 'the synced quest has the same id: it is not a new quest').toBe(createdOnA.id);

  await testDeviceB.invoke('quest_update', { id: questOnB.id, input: { title: editedTitle } });

  const questOnA = await findQuestByTitle(testDeviceA, editedTitle);
  expect(questOnA.id, 'the edit changes the same quest: there is no second quest').toBe(createdOnA.id);
  await expectNoIncomingSpaceSyncDialog(testDeviceA);
  await expectNoIncomingSpaceSyncDialog(testDeviceB);
});

async function openFocus(testDevice: TestDevice): Promise<void> {
  await testDevice.page.click('nav.nav a[href="#/main"]');
  await testDevice.page.waitForSelector('[data-testid="chat-input"]', TIMEOUT_MS);
}

/** Makes a quest through the chat input of the app, then finds it with `quest_list`. */
async function createQuestInChat(testDevice: TestDevice, title: string): Promise<Quest> {
  await openFocus(testDevice);
  await testDevice.page.fill('[data-testid="chat-input"]', title);
  await testDevice.page.waitForFunction(`(() => {
    const input = document.querySelector('[data-testid="chat-input"]');
    const submit = document.querySelector('[data-testid="chat-submit"]');
    return input instanceof HTMLInputElement
      && input.value === ${JSON.stringify(title)}
      && submit instanceof HTMLButtonElement && !submit.disabled;
  })()`, TIMEOUT_MS);
  await testDevice.page.click('[data-testid="chat-submit"]');

  return findQuestByTitle(testDevice, title);
}

/** Reads the quest while the apps sync without a command from the test. */
async function findQuestByTitle(testDevice: TestDevice, title: string): Promise<Quest> {
  return pollUntil(`${testDevice.slug} has the quest "${title}" in quest_list`, async () => {
    const quests = await testDevice.invoke<Quest[]>('quest_list', {
      input: {
        filter: { space_ids: ['1'], text: title, deleted: Deleted.Exclude },
        order_by: QuestOrder.List,
        page: null,
      },
    });
    return quests.find((quest) => quest.title === title) ?? false;
  }, TIMEOUT_MS, 1_000);
}
