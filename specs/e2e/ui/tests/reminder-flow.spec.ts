import { test, expect } from '../fixtures.ts';
import { Deleted, QuestOrder } from '../../../../src/utils/quest.ts';

interface Quest {
  id: string;
  title: string;
  status: string;
  due: string | null;
  due_time: string | null;
}

interface Reminder {
  id: string;
  quest_id: string;
  due_at_utc: string | null;
  scheduled_notification_id: string | null;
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

async function invokeTauri<T>(tauriPage: { evaluate: <R>(script: string) => Promise<R> }, cmd: string, args?: Record<string, unknown>): Promise<T> {
  return tauriPage.evaluate<T>(`(async () => {
    const invoke = window.__TAURI_INTERNALS__?.invoke;
    if (!invoke) throw new Error('Tauri invoke is unavailable');
    return await invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args ?? {})});
  })()`);
}

async function fillTextarea(
  tauriPage: { evaluate: <R>(script: string) => Promise<R> },
  selector: string,
  value: string,
): Promise<void> {
  await tauriPage.evaluate(`(() => {
    const el = document.querySelector(${JSON.stringify(selector)});
    if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) {
      throw new Error('text control not found for selector: ' + ${JSON.stringify(selector)});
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

async function createQuestFromFocusInput(
  tauriPage: { waitForSelector: (selector: string, timeout?: number) => Promise<unknown>; waitForFunction: (script: string, timeout?: number) => Promise<unknown>; press: (selector: string, key: string) => Promise<void>; evaluate: <R>(script: string) => Promise<R> },
  title: string,
): Promise<void> {
  await tauriPage.waitForSelector('[data-testid="chat-input"]', 30_000);
  await fillTextarea(tauriPage, '[data-testid="chat-input"]', title);
  await tauriPage.waitForFunction(`(() => {
    const input = document.querySelector('[data-testid="chat-input"]');
    const submit = document.querySelector('[data-testid="chat-submit"]');
    return (input instanceof HTMLInputElement || input instanceof HTMLTextAreaElement)
      && input.value === ${JSON.stringify(title)}
      && submit instanceof HTMLButtonElement && !submit.disabled;
  })()`, 10_000);
  await tauriPage.press('[data-testid="chat-input"]', 'Enter');
}

async function openReminderForQuest(
  tauriPage: { waitForSelector: (selector: string, timeout?: number) => Promise<unknown>; waitForFunction: (script: string, timeout?: number) => Promise<unknown>; click: (selector: string) => Promise<void>; evaluate: <R>(script: string) => Promise<R> },
  title: string,
): Promise<void> {
  await tauriPage.waitForFunction(`(() => {
    const rows = Array.from(document.querySelectorAll('.quest-row-surface'));
    return rows.some((candidate) => candidate.textContent?.includes(${JSON.stringify(title)}))
      || document.querySelector('.active-quest-title')?.textContent?.includes(${JSON.stringify(title)});
  })()`, 10_000);
  await tauriPage.evaluate(`(() => {
    const rows = Array.from(document.querySelectorAll('.quest-row-surface'));
    const active = document.querySelector('.active-quest-title');
    const row = rows.find((candidate) => candidate.textContent?.includes(${JSON.stringify(title)}))
      ?? (active?.textContent?.includes(${JSON.stringify(title)}) ? active : null);
    if (!(row instanceof HTMLElement)) {
      throw new Error('quest not found for title: ' + ${JSON.stringify(title)});
    }
    row.click();
  })()`);
  await tauriPage.waitForSelector('[data-testid="quest-reminder"]', 10_000);
  await tauriPage.click('[data-testid="quest-reminder"]');
  await tauriPage.waitForSelector('[data-testid="reminder-done"]', 10_000);
}

async function waitForShortNextMinuteWindow(): Promise<void> {
  const now = new Date();
  const seconds = now.getSeconds();
  const targetSeconds = 42;
  const waitMs = seconds < targetSeconds
    ? (targetSeconds - seconds) * 1000 - now.getMilliseconds()
    : seconds >= 50
      ? (60 - seconds + targetSeconds) * 1000 - now.getMilliseconds()
      : 0;
  if (waitMs > 0) await new Promise((resolve) => setTimeout(resolve, waitMs));
}

function nearFutureReminderTarget(): { due: string; dueTime: string; quickPick: 'today' | 'tomorrow'; waitMs: number } {
  const now = new Date();
  const target = new Date(now);
  target.setSeconds(0, 0);
  target.setMinutes(target.getMinutes() + 1);

  const due = `${target.getFullYear()}-${String(target.getMonth() + 1).padStart(2, '0')}-${String(target.getDate()).padStart(2, '0')}`;
  const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
  const dueTime = `${String(target.getHours()).padStart(2, '0')}:${String(target.getMinutes()).padStart(2, '0')}`;
  return {
    due,
    dueTime,
    quickPick: due === today ? 'today' : 'tomorrow',
    waitMs: Math.max(0, target.getTime() - now.getTime()) + 10_000,
  };
}

test('creating a quest and setting due time schedules its reminder path', async ({ tauriPage }) => {
  const title = `e2e reminder ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.evaluate(`(() => { window.location.hash = '#/quests'; })()`);
  if (!(await tauriPage.isVisible('[data-testid="chat-input"]'))) {
    await tauriPage.click('nav.nav a[href="#/main"]');
    await tauriPage.evaluate(`(() => { window.location.hash = '#/quests'; })()`);
  }
  await tauriPage.waitForSelector('[data-testid="chat-input"]', 30_000);

  await invokeTauri<void>(tauriPage, 'e2e_clear_notification_events');

  await createQuestFromFocusInput(tauriPage, title);

  const tomorrow = await tauriPage.evaluate<string>(`(() => {
    const d = new Date();
    d.setDate(d.getDate() + 1);
    const y = d.getFullYear();
    const m = String(d.getMonth() + 1).padStart(2, '0');
    const day = String(d.getDate()).padStart(2, '0');
    return y + '-' + m + '-' + day;
  })()`);

  await tauriPage.waitForFunction(`(() => {
    const rows = Array.from(document.querySelectorAll('.quest-row-surface'));
    return rows.some((candidate) => candidate.textContent?.includes(${JSON.stringify(title)}));
  })()`, 10_000);
  await tauriPage.evaluate(`(() => {
    const rows = Array.from(document.querySelectorAll('.quest-row-surface'));
    const row = rows.find((candidate) => candidate.textContent?.includes(${JSON.stringify(title)}));
    if (!(row instanceof HTMLElement)) {
      throw new Error('quest row not found for title: ' + ${JSON.stringify(title)});
    }
    row.click();
  })()`);
  await tauriPage.click('[data-testid="quest-reminder"]');
  await tauriPage.click('[data-testid="reminder-tomorrow"]');
  await tauriPage.click('[data-testid="reminder-toggle-time"]');
  await tauriPage.fill('[data-testid="reminder-hour"]', '14');
  await tauriPage.fill('[data-testid="reminder-minute"]', '30');
  await tauriPage.click('[data-testid="reminder-done"]');

  await tauriPage.waitForFunction(`(() => {
    const button = document.querySelector('[data-testid="quest-reminder"]');
    return !!button && button.textContent?.includes('14:30');
  })()`, 10_000);

  let quest: Quest | undefined;
  await expect.poll(async () => {
    const quests = await invokeTauri<Quest[]>(tauriPage, 'quest_list', {
      input: { filter: { text: title, deleted: Deleted.Exclude }, order_by: QuestOrder.List, page: null },
    });
    quest = quests.find((item) => item.title === title);
    return quest ? `${quest.due} ${quest.due_time}` : null;
  }, { message: `the quest was not saved with its due time: ${title}`, timeout: 30_000 }).toBe(`${tomorrow} 14:30`);

  // The reminder row and its schedule come from the event that the quest
  // change publishes, after the UI shows the new time. Read them only when
  // they are there.
  let reminders: Reminder[] = [];
  await expect.poll(async () => {
    reminders = await invokeTauri<Reminder[]>(tauriPage, 'reminder_list', { questId: quest!.id });
    return reminders.length;
  }, { message: `no reminder created for quest: ${title}`, timeout: 30_000 }).toBe(1);
  expect(reminders[0].quest_id).toBe(quest!.id);
  expect(reminders[0].due_at_utc).toBe(`${tomorrow}T14:30:00Z`);

  let scheduled: NotificationEvent[] = [];
  await expect.poll(async () => {
    const events = await invokeTauri<NotificationEvent[]>(tauriPage, 'e2e_list_notification_events');
    scheduled = events.filter((event) => event.phase === 'scheduled' && event.quest_id === quest!.id);
    return scheduled.length;
  }, { message: `the reminder of ${title} was not scheduled`, timeout: 30_000 }).toBeGreaterThan(0);
  expect(scheduled[scheduled.length - 1]).toMatchObject({
    delivery_path: 'desktop_in_process',
    due_at_utc: `${tomorrow}T14:30:00Z`,
    reminder_id: reminders[0].id,
  });
});

test('reminder menu closes from backdrop and explicit close button', async ({ tauriPage }) => {
  const title = `e2e reminder close ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.click('nav.nav a[href="#/main"]');
  await createQuestFromFocusInput(tauriPage, title);
  await openReminderForQuest(tauriPage, title);

  await tauriPage.click('[data-testid="reminder-backdrop"]');
  await tauriPage.waitForFunction(`(() => !document.querySelector('[data-testid="reminder-done"]'))()`, 10_000);

  await tauriPage.click('[data-testid="quest-reminder"]');
  await tauriPage.waitForSelector('[data-testid="reminder-close"]', 10_000);
  await tauriPage.click('[data-testid="reminder-close"]');
  await tauriPage.waitForFunction(`(() => !document.querySelector('[data-testid="reminder-done"]'))()`, 10_000);
});

test('reminder actions stay reachable after time controls expand', async ({ tauriPage }) => {
  const title = `e2e reminder fit ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.click('nav.nav a[href="#/main"]');
  await createQuestFromFocusInput(tauriPage, title);
  await openReminderForQuest(tauriPage, title);

  await tauriPage.click('[data-testid="reminder-toggle-time"]');

  const doneVisible = await tauriPage.evaluate<boolean>(`(() => {
    const button = document.querySelector('[data-testid="reminder-done"]');
    if (!(button instanceof HTMLElement)) return false;
    const rect = button.getBoundingClientRect();
    return rect.top >= 0 && rect.bottom <= window.innerHeight && rect.width > 0 && rect.height > 0;
  })()`);
  expect(doneVisible).toBe(true);
});

test('near-future reminder becomes Focus only after its due time arrives', async ({ tauriPage }) => {
  test.setTimeout(90_000);
  const manualTitle = `e2e focus current ${Date.now()}`;
  const reminderTitle = `e2e focus reminder ${Date.now()}`;

  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.click('nav.nav a[href="#/main"]');
  await createQuestFromFocusInput(tauriPage, manualTitle);

  let manualQuest: Quest | undefined;
  await expect.poll(async () => {
    const quests = await invokeTauri<Quest[]>(tauriPage, 'quest_list', {
      input: { filter: { text: manualTitle, deleted: Deleted.Exclude }, order_by: QuestOrder.List, page: null },
    });
    manualQuest = quests.find((quest) => quest.title === manualTitle);
    return !!manualQuest;
  }, { timeout: 10_000 }).toBe(true);
  expect(manualQuest).toBeTruthy();

  await invokeTauri<Quest>(tauriPage, 'quest_set_focus', { id: manualQuest!.id });
  // `reload()` only asks for a new page, and the old page stays until the new
  // one comes. The old page also has the nav and the manual quest, so the
  // waits below could pass on it, and the new quest was then typed into a
  // page that the reload removed. The marker shows which page is there. Each
  // check is short, because a check that runs in the page when the reload
  // removes it gives no result.
  await tauriPage.evaluate(`(() => { window.__e2eOldPage = true; window.location.reload(); })()`);
  await expect.poll(
    () => tauriPage.evaluate<boolean>(`(() => document.readyState === 'complete' && !window.__e2eOldPage)()`),
    { message: 'the page did not reload', timeout: 60_000 },
  ).toBe(true);
  await tauriPage.waitForSelector('nav.nav a[href="#/main"]', 30_000);
  await tauriPage.click('nav.nav a[href="#/main"]');
  await tauriPage.waitForFunction(`(() => document.body.textContent?.includes(${JSON.stringify(manualTitle)}))()`, 30_000);

  await createQuestFromFocusInput(tauriPage, reminderTitle);
  await tauriPage.waitForFunction(`(() => document.body.textContent?.includes(${JSON.stringify(reminderTitle)}))()`, 10_000);

  await waitForShortNextMinuteWindow();
  const target = nearFutureReminderTarget();

  await tauriPage.evaluate(`(() => {
    const rows = Array.from(document.querySelectorAll('.quest-row-surface'));
    const row = rows.find((candidate) => candidate.textContent?.includes(${JSON.stringify(reminderTitle)}));
    if (!(row instanceof HTMLElement)) {
      throw new Error('quest row not found for title: ' + ${JSON.stringify(reminderTitle)});
    }
    row.click();
  })()`);
  await tauriPage.click('[data-testid="quest-reminder"]');
  await tauriPage.click(`[data-testid="reminder-${target.quickPick}"]`);
  await tauriPage.click('[data-testid="reminder-toggle-time"]');
  await tauriPage.fill('[data-testid="reminder-hour"]', target.dueTime.slice(0, 2));
  await tauriPage.fill('[data-testid="reminder-minute"]', target.dueTime.slice(3, 5));
  await tauriPage.click('[data-testid="reminder-done"]');

  await tauriPage.waitForFunction(`(() => {
    const button = document.querySelector('[data-testid="quest-reminder"]');
    return !!button && button.textContent?.includes(${JSON.stringify(target.dueTime)});
  })()`, 10_000);

  const immediateFocus = await invokeTauri<Quest | null>(tauriPage, 'quest_find_focus');
  expect(immediateFocus?.id).toBe(manualQuest!.id);
  expect(await tauriPage.textContent('.active-quest-title')).toContain(manualTitle);

  await tauriPage.waitForFunction(`(() => {
    const title = document.querySelector('.active-quest-title');
    return title?.textContent?.includes(${JSON.stringify(reminderTitle)});
  })()`, target.waitMs);

  const dueFocus = await invokeTauri<Quest | null>(tauriPage, 'quest_find_focus');
  expect(dueFocus?.title).toBe(reminderTitle);
  expect(dueFocus?.due).toBe(target.due);
  expect(dueFocus?.due_time).toBe(target.dueTime);
});
