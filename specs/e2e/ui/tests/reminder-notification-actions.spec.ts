import { DatabaseSync } from 'node:sqlite';
import { join } from 'node:path';
import { test, expect, e2eUiRoot } from '../fixtures.ts';
import { Deleted, QuestOrder, QuestStatus } from '../../../../src/utils/quest.ts';

interface Quest {
  id: string;
  title: string;
  status: string;
}

interface Reminder {
  id: string;
  quest_id: string;
  due_at_utc: string | null;
}

interface NotificationEvent {
  phase: string;
  delivery_path: string;
  reminder_id: string;
  quest_id: string;
  body: string;
  due_at_utc: string | null;
  scheduled_notification_id: string | null;
}

async function invokeTauri<T>(
  tauriPage: { evaluate: <R>(script: string) => Promise<R> },
  cmd: string,
  args?: Record<string, unknown>,
): Promise<T> {
  return tauriPage.evaluate<T>(`(async () => {
    const invoke = window.__TAURI_INTERNALS__?.invoke;
    if (!invoke) throw new Error('Tauri invoke is unavailable');
    return await invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})});
  })()`);
}

/** The stored status of a quest, or null when it is not there. */
async function questStatus(
  tauriPage: { evaluate: <R>(script: string) => Promise<R> },
  questId: string,
): Promise<string | null> {
  const quests = await invokeTauri<Quest[]>(tauriPage, 'quest_list', {
    input: { filter: { quest_ids: [questId], deleted: Deleted.Exclude }, order_by: QuestOrder.List, page: null },
  });
  return quests.find((q) => q.id === questId)?.status ?? null;
}

/** Read the device snooze from the same database as the UI fixture. */
function snoozeMoment(reminderId: string): string | null {
  const path = process.env.FINI_DB_PATH ?? join(process.env.FINI_APP_DATA_DIR ?? e2eUiRoot, 'fini.db');
  const db = new DatabaseSync(path, { readOnly: true });
  try {
    const row = db.prepare('SELECT fire_at_utc FROM notification_snoozes WHERE reminder_id = ?')
      .get(reminderId) as { fire_at_utc: string } | undefined;
    return row?.fire_at_utc ?? null;
  } finally {
    db.close();
  }
}

async function fillTextarea(
  tauriPage: { evaluate: <R>(script: string) => Promise<R> },
  selector: string,
  value: string,
): Promise<void> {
  await tauriPage.evaluate(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) {
      throw new Error('text control not found: ' + ${JSON.stringify(selector)});
    }
    el.focus();
    const prototype = el instanceof HTMLInputElement ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
    const setter = Object.getOwnPropertyDescriptor(prototype, 'value')?.set;
    if (!setter) throw new Error('text control setter is unavailable');
    setter.call(el, ${JSON.stringify(value)});
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
}

async function createQuestWithTodayReminder(
  tauriPage: { waitForSelector: (selector: string, t?: number) => Promise<unknown>; waitForFunction: (script: string, t?: number) => Promise<unknown>; press: (selector: string, key: string) => Promise<void>; click: (selector: string) => Promise<void>; evaluate: <R>(script: string) => Promise<R> },
  title: string,
): Promise<{ quest: Quest; reminder: Reminder }> {
  await tauriPage.waitForSelector('[data-testid="chat-input"]', 30_000);
  await fillTextarea(tauriPage, '[data-testid="chat-input"]', title);
  await tauriPage.press('[data-testid="chat-input"]', 'Enter');

  // A new quest only shows up as a backlog row when something else is
  // already the Focus quest: `FocusView`'s `backlog` computed excludes the
  // active one, so the very first quest in an empty app renders in
  // `ActiveQuestPanel` instead and there is no `.quest-row-surface`
  // anywhere on the page.
  //
  // Waiting only for a row therefore made this helper fail whichever test
  // happened to run first against a fresh app -- which moved around
  // depending on what ran before it, and looked like flake. Both
  // placements open the same `QuestEditor`, so either will do.
  await tauriPage.waitForFunction(`(() => {
    const rows = Array.from(document.querySelectorAll('.quest-row-surface'));
    if (rows.some((r) => r.textContent?.includes(${JSON.stringify(title)}))) return true;
    const active = document.querySelector('.active-quest-title');
    return Boolean(active && active.textContent?.includes(${JSON.stringify(title)}));
  })()`, 30_000);
  await tauriPage.evaluate(`(() => {
    const rows = Array.from(document.querySelectorAll('.quest-row-surface'));
    const row = rows.find((r) => r.textContent?.includes(${JSON.stringify(title)}));
    if (row instanceof HTMLElement) {
      row.click();
      return;
    }
    const active = document.querySelector('.active-quest-title');
    if (active instanceof HTMLElement && active.textContent?.includes(${JSON.stringify(title)})) {
      active.click();
      return;
    }
    throw new Error('quest not found as a backlog row or the active quest: ' + ${JSON.stringify(title)});
  })()`);

  // Each control is waited for before it is clicked. They were clicked
  // blind, one after another, so the editor only had to render a fraction
  // late for a click to land on nothing -- and the failure then arrived much
  // later and somewhere else, as a quest with no reminder or a test that sat
  // until its own timeout.
  await tauriPage.waitForSelector('[data-testid="quest-reminder"]', 30_000);
  await tauriPage.click('[data-testid="quest-reminder"]');
  await tauriPage.waitForSelector('[data-testid="reminder-today"]', 30_000);
  await tauriPage.click('[data-testid="reminder-today"]');
  await tauriPage.waitForSelector('[data-testid="reminder-done"]', 30_000);
  await tauriPage.click('[data-testid="reminder-done"]');

  const quests = await invokeTauri<Quest[]>(tauriPage, 'quest_list', {
    input: { filter: { text: title, deleted: Deleted.Exclude }, order_by: QuestOrder.List, page: null },
  });
  const quest = quests.find((q) => q.title === title);
  if (!quest) throw new Error(`quest not found after creation: ${title}`);

  // The click on `reminder-done` only starts the save: the editor awaits
  // `updateQuest`, and the reminder row comes after it. The reminders were
  // read at once, so in CI they were sometimes read before the row was there.
  let reminders: Reminder[] = [];
  await expect.poll(async () => {
    reminders = await invokeTauri<Reminder[]>(tauriPage, 'reminder_list', { questId: quest.id });
    return reminders.length;
  }, { message: `no reminder created for quest: ${title}`, timeout: 30_000 }).toBeGreaterThan(0);

  // Keep the list open before the notification action. Expanded editors
  // show the title in an input, not in a collapsed quest row.
  await tauriPage.evaluate(`(() => { window.location.hash = '#/quests'; })()`);
  await tauriPage.waitForFunction(`(() =>
    Array.from(document.querySelectorAll('.quest-row-surface'))
      .some((row) => row.textContent?.includes(${JSON.stringify(title)})))()`, 30_000);

  return { quest, reminder: reminders[0] };
}

test('complete action marks quest as completed', async ({ tauriPage }) => {
  const title = `e2e notif complete ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.click('nav.nav a[href="#/main"]');
  await invokeTauri<void>(tauriPage, 'e2e_clear_notification_events');

  const { quest, reminder } = await createQuestWithTodayReminder(tauriPage, title);
  expect(quest.status).toBe(QuestStatus.Active);

  await invokeTauri<void>(tauriPage, 'e2e_receive_notification_action', {
    reminderId: reminder.id,
    actionId: 'complete',
  });

  await expect.poll(() => questStatus(tauriPage, quest.id), {
    message: `the quest was not completed: ${title}`,
    timeout: 30_000,
  }).toBe(QuestStatus.Completed);
  await tauriPage.waitForFunction(`(() =>
    !Array.from(document.querySelectorAll('.active-quest-title, .quest-row-surface'))
      .some((row) => row.textContent?.includes(${JSON.stringify(title)})))()`, 30_000);
});

test('snooze_30m action creates a snooze record without completing the quest', async ({ tauriPage }) => {
  const title = `e2e notif snooze30 ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.click('nav.nav a[href="#/main"]');
  await invokeTauri<void>(tauriPage, 'e2e_clear_notification_events');

  const { quest, reminder } = await createQuestWithTodayReminder(tauriPage, title);

  expect(snoozeMoment(reminder.id)).toBeNull();
  const before = Date.now();
  await invokeTauri<void>(tauriPage, 'e2e_receive_notification_action', {
    reminderId: reminder.id,
    actionId: 'snooze_30m',
  });
  const after = Date.now();
  await expect.poll(() => snoozeMoment(reminder.id), { timeout: 30_000 }).not.toBeNull();
  const fireAt = Date.parse(snoozeMoment(reminder.id)!);
  expect(fireAt).toBeGreaterThanOrEqual(before + 30 * 60_000 - 999);
  expect(fireAt).toBeLessThanOrEqual(after + 30 * 60_000);

  await expect.poll(() => questStatus(tauriPage, quest.id), { timeout: 30_000 }).toBe(QuestStatus.Active);
  await tauriPage.waitForFunction(`(() =>
    Array.from(document.querySelectorAll('.active-quest-title, .quest-row-surface'))
      .some((row) => row.textContent?.includes(${JSON.stringify(title)})))()`, 30_000);
  // The reminder rows follow the quest change through an event: wait for them.
  await expect.poll(async () => {
    const reminders = await invokeTauri<Reminder[]>(tauriPage, 'reminder_list', { questId: quest.id });
    return reminders.length;
  }, { message: `no reminder after the snooze of: ${title}`, timeout: 30_000 }).toBeGreaterThan(0);
});

test('snooze_1d action keeps quest active', async ({ tauriPage }) => {
  const title = `e2e notif snooze1d ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.click('nav.nav a[href="#/main"]');
  await invokeTauri<void>(tauriPage, 'e2e_clear_notification_events');

  const { quest, reminder } = await createQuestWithTodayReminder(tauriPage, title);

  expect(snoozeMoment(reminder.id)).toBeNull();
  const before = Date.now();
  await invokeTauri<void>(tauriPage, 'e2e_receive_notification_action', {
    reminderId: reminder.id,
    actionId: 'snooze_1d',
  });
  const after = Date.now();
  await expect.poll(() => snoozeMoment(reminder.id), { timeout: 30_000 }).not.toBeNull();
  const fireAt = Date.parse(snoozeMoment(reminder.id)!);
  expect(fireAt).toBeGreaterThanOrEqual(before + 24 * 60 * 60_000 - 999);
  expect(fireAt).toBeLessThanOrEqual(after + 24 * 60 * 60_000);

  await expect.poll(() => questStatus(tauriPage, quest.id), { timeout: 30_000 }).toBe(QuestStatus.Active);
  await tauriPage.waitForFunction(`(() =>
    Array.from(document.querySelectorAll('.active-quest-title, .quest-row-surface'))
      .some((row) => row.textContent?.includes(${JSON.stringify(title)})))()`, 30_000);
});

test('schedule event is recorded when reminder is created', async ({ tauriPage }) => {
  const title = `e2e notif schedule ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await invokeTauri<void>(tauriPage, 'e2e_clear_notification_events');

  // Use IPC to create quest with an explicit future due date (tomorrow at 09:00 UTC).
  // The "today" UI shortcut defaults to 09:00 UTC which is already past in most CI runs,
  // causing schedule_reminder to early-return with delay_ms <= 0 and record no event.
  const tomorrow = new Date();
  tomorrow.setUTCDate(tomorrow.getUTCDate() + 1);
  const dueDate = tomorrow.toISOString().slice(0, 10); // "YYYY-MM-DD"
  const dueAtUtc = `${dueDate}T09:00:00Z`;

  const quest = await invokeTauri<Quest>(tauriPage, 'quest_create', {
    input: { title, due: dueDate, due_time: '09:00' },
  });
  const reminder = await invokeTauri<Reminder>(tauriPage, 'reminder_create', {
    input: { quest_id: quest.id, kind: 'absolute', due_at_utc: dueAtUtc },
  });
  const stored = await invokeTauri<Reminder[]>(tauriPage, 'reminder_list', { questId: quest.id });
  expect(stored.find((row) => row.id === reminder.id)).toMatchObject({
    quest_id: quest.id,
    due_at_utc: dueAtUtc,
  });
  await tauriPage.evaluate(`(() => { window.location.hash = '#/quests'; })()`);
  await tauriPage.waitForFunction(`(() =>
    Array.from(document.querySelectorAll('.quest-row-surface'))
      .some((row) => row.textContent?.includes(${JSON.stringify(title)})))()`, 30_000);

  // Wait for the schedule event rather than read it once: the quest and the
  // reminder change also publish events that schedule again.
  let scheduled: NotificationEvent[] = [];
  await expect.poll(async () => {
    const events = await invokeTauri<NotificationEvent[]>(tauriPage, 'e2e_list_notification_events');
    scheduled = events.filter((e) => e.phase === 'scheduled' && e.quest_id === quest.id);
    return scheduled[scheduled.length - 1]?.reminder_id ?? null;
  }, { message: `the reminder of ${title} was not scheduled`, timeout: 30_000 }).toBe(reminder.id);
  expect(scheduled.length).toBeGreaterThan(0);
});
