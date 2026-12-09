import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { computed, hasInjectionContext, inject, ref, shallowRef } from "vue";
import { routerKey } from "vue-router";
import { FiniEventType, onFiniEvent } from "./device.store";
import { sortHistoryItems } from "../utils/historyGrouping";
import { localDateStr, formatDue, formatTime } from "../utils/date";
import { Deleted, QuestOrder, type EditScope } from "../utils/quest";

export type Energy = "small" | "medium" | "large";
export type Priority = "low" | "medium" | "high";

export function priorityWeight(priority: Priority): number {
  if (priority === "high") return 3;
  if (priority === "low") return 1;
  return 2;
}

/** Label for a non-active quest's status badge. Active quests have no status label. */
export function statusLabel(status: "completed" | "abandoned"): string {
  return status === "completed" ? "Completed" : "Abandoned";
}

/** Due-badge color class: overdue, due today, or upcoming. Empty when there's no due date. */
export function dueBadgeClass(due: string | null): string {
  if (!due) return "";
  const todayStr = localDateStr(new Date());
  if (due < todayStr) return "badge-error";
  if (due === todayStr) return "badge-success";
  return "badge-ghost";
}

/** "Today, 2:30 PM" / "Tomorrow" / "Jan 5, 2:30 PM" — `todayLabel`/`tomorrowLabel` are the
 * caller's translated strings, keeping this function free of an i18n dependency. */
export function smartDueLabel(
  due: string | null,
  dueTime: string | null,
  todayLabel: string,
  tomorrowLabel: string,
): string {
  if (!due) return "";
  const now = new Date();
  const todayStr = localDateStr(now);
  const tomorrow = new Date(now);
  tomorrow.setDate(tomorrow.getDate() + 1);
  const tomorrowStr = localDateStr(tomorrow);
  const time = dueTime ? `, ${formatTime(dueTime)}` : "";
  if (due === todayStr) return todayLabel + time;
  if (due === tomorrowStr) return tomorrowLabel + time;
  return formatDue(due) + time;
}

export interface Quest {
  id: string;
  space_id: string;
  title: string;
  description: string | null;
  status: "active" | "completed" | "abandoned";
  energy: Energy;
  priority: Priority;
  due: string | null;
  due_time: string | null;
  repeat_rule: string | null;
  completed_at: string | null;
  /** The rank key: the manual order (src-tauri/src/models/rank.rs). Compare it as text. */
  order_rank: string;
  focus_enter_count: number;
  created_at: string;
  updated_at: string;
  /** When true, `description` is task-list text rendered/edited as a checklist (#128). */
  is_checklist: boolean;
  deleted_at: string | null;
}

export { EditScope, Deleted, QuestOrder } from "../utils/quest";

/** Whether a quest repeats. A repeating quest is one quest; the backend
 * resolves each row of it to one occurrence, whose `due` is that day (ADR-0012). */
export function isRepeating(quest: Pick<Quest, "repeat_rule">): boolean {
  return !!quest.repeat_rule && quest.repeat_rule !== "null";
}

/** A list key that is unique per row: a repeating quest has one row per day
 * (its open day, and each closed day in History). */
export function questRowKey(quest: Pick<Quest, "id" | "repeat_rule" | "due">): string {
  return isRepeating(quest) ? `${quest.id}:${quest.due ?? ""}` : quest.id;
}

export interface QuestFilter {
  space_ids?: string[];
  quest_ids?: string[];
  status?: Quest["status"];
  deleted?: Deleted;
  text?: string;
}
export interface ListQuestsInput {
  filter: QuestFilter;
  order_by: QuestOrder;
  page?: { page_size: number; page_token?: string | null } | null;
}

export interface CreateQuestInput {
  space_id?: string;
  title: string;
  description?: string | null;
  energy?: Energy;
  priority?: Priority;
  due?: string | null;
  due_time?: string | null;
  repeat_rule?: string | null;
  is_checklist?: boolean;
}

export interface UpdateQuestInput {
  space_id?: string;
  title?: string;
  description?: string | null;
  status?: "active" | "completed" | "abandoned";
  energy?: Energy;
  priority?: Priority;
  due?: string | null;
  due_time?: string | null;
  repeat_rule?: string | null;
  /** A repeating quest only: "day" writes the edit on one occurrence; "all" (default) on the quest. */
  scope?: EditScope;
  /** A repeating quest only: the occurrence (its date) the edit is for; default its oldest open day. */
  period_key?: string;
}

/** Where a moved quest goes: directly before or after another quest. The
 * wire form of `QuestPlacement` in src-tauri/src/models/quest.rs. */
export type QuestPlacement = { before: string } | { after: string };

const DUE_DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
const UTC_TIME_PATTERN = /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}:\d{2}$/;
const ZONED_TIME_PATTERN = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:\d{2})$/;

/** Whether the quest is overdue: its due date is before `today` (local).
 * The due badge is red in the same case. The same as `is_overdue` in
 * src-tauri/src/models/quest.rs. */
export function isOverdue(quest: Pick<Quest, "due">, today: string): boolean {
  return !!quest.due && DUE_DATE_PATTERN.test(quest.due) && quest.due < today;
}

/** A `created_at` as milliseconds; a text that does not read as a time goes
 * last. Reads the formats of `parse_utc_timestamp` in src-tauri/src/models/quest.rs. */
function createdMoment(value: string): number {
  let moment = Number.NaN;
  if (UTC_TIME_PATTERN.test(value)) moment = Date.parse(`${value.replace(" ", "T")}Z`);
  else if (ZONED_TIME_PATTERN.test(value)) moment = Date.parse(value);
  return Number.isNaN(moment) ? Number.POSITIVE_INFINITY : moment;
}

/** The byte order of two texts, as `str::cmp` in Rust. Rank keys and ids are
 * ASCII, so the order of the UTF-16 code units is the byte order. */
function textOrder(a: string, b: string): number {
  if (a < b) return -1;
  return a > b ? 1 : 0;
}

/** The order of the active quests in each list: overdue first, then the rank
 * key, then Priority (high first), then the oldest `created_at`, then the id.
 * The same as `Quest::list_order` in src-tauri/src/models/quest.rs. */
export function activeOrder(today: string) {
  return (a: Quest, b: Quest): number =>
    Number(isOverdue(b, today)) - Number(isOverdue(a, today)) ||
    textOrder(a.order_rank, b.order_rank) ||
    priorityWeight(b.priority) - priorityWeight(a.priority) ||
    createdMoment(a.created_at) - createdMoment(b.created_at) ||
    textOrder(a.id, b.id);
}

/** A move that waits for the backend. */
interface PendingMove {
  id: string;
  placement: QuestPlacement;
}

/** `list` with the quest of `move` at its new place: the list shows a move
 * before the backend answers. */
export function withMove(list: Quest[], move: PendingMove | null): Quest[] {
  if (!move) return list;
  const moved = list.find((quest) => quest.id === move.id);
  if (!moved) return list;
  const rest = list.filter((quest) => quest.id !== move.id);
  const before = "before" in move.placement;
  const targetId = "before" in move.placement ? move.placement.before : move.placement.after;
  const index = rest.findIndex((quest) => quest.id === targetId);
  if (index === -1) return list;
  rest.splice(before ? index : index + 1, 0, moved);
  return rest;
}

export const useQuestStore = defineStore("quest", () => {
  const router = hasInjectionContext() ? inject(routerKey, undefined) : undefined;
  const deletedVisible = computed(() => router?.currentRoute.value.path === "/recently-deleted");
  const quests = shallowRef<Quest[]>([]);
  const activeQuest = ref<Quest | null>(null);
  const loading = ref(false);
  const error = ref<string | null>(null);
  const pendingMove = shallowRef<PendingMove | null>(null);

  /** The active quests, in their order. A repeating quest is here as its oldest open day. */
  const activeQuests = computed(() =>
    withMove(
      quests.value.filter((q) => q.status === "active").sort(activeOrder(localDateStr(new Date()))),
      pendingMove.value,
    ),
  );
  /** The completed and abandoned quests and days, newest first (History). */
  const historyQuests = computed(() =>
    sortHistoryItems(quests.value.filter((q) => q.status === "completed" || q.status === "abandoned")),
  );

  const deletedQuests = shallowRef<Quest[]>([]);
  let input: ListQuestsInput = { filter: { deleted: Deleted.Exclude }, order_by: QuestOrder.List, page: null };
  let deletedInput: ListQuestsInput = { filter: { deleted: Deleted.Only }, order_by: QuestOrder.List, page: null };
  let readGeneration = 0;
  let deletedGeneration = 0;
  const changedQuests = new Map<string, boolean>();
  let spaceDataChanged = false;
  let eventTimer: ReturnType<typeof setTimeout> | null = null;
  let listRead: Promise<unknown> = Promise.resolve();
  let deletedRead: Promise<unknown> = Promise.resolve();
  let focusGeneration = 0;
  let moveGeneration = 0;
  let moveWrite: Promise<unknown> = Promise.resolve();
  const movedIds = shallowRef<ReadonlyMap<string, string>>(new Map());

  function questId(id: string): string {
    while (movedIds.value.has(id)) id = movedIds.value.get(id)!;
    return id;
  }

  async function completeWrites() {
    let write: Promise<unknown>;
    do {
      write = moveWrite;
      await write;
    } while (write !== moveWrite);
  }

  async function currentQuestId(id: string): Promise<string> {
    await completeWrites();
    return questId(id);
  }

  /** Keep the UI key when a space move gives a quest a new id. */
  function questKey(quest: Pick<Quest, "id" | "repeat_rule" | "due">): string {
    let id = quest.id;
    let previous: string | undefined;
    do {
      previous = [...movedIds.value].find(([, next]) => next === id)?.[0];
      if (previous !== undefined) id = previous;
    } while (previous !== undefined);
    return questRowKey({ ...quest, id });
  }

  function updateQuestId(id: string, quest: Quest) {
    movedIds.value = new Map([...movedIds.value, [id, quest.id]]);
    readGeneration++;
    deletedGeneration++;
    focusGeneration++;
    moveGeneration++;
    loading.value = false;
    const updateRow = (row: Quest): Quest => row.id === id
      ? { ...row, id: quest.id, space_id: quest.space_id, order_rank: quest.order_rank }
      : row;
    quests.value = quests.value.filter((row) => row.id !== quest.id).map(updateRow);
    deletedQuests.value = deletedQuests.value.filter((row) => row.id !== quest.id).map(updateRow);
    if (activeQuest.value?.id === id) activeQuest.value = updateRow(activeQuest.value);
    for (const filter of [input.filter, deletedInput.filter]) {
      if (filter.quest_ids) filter.quest_ids = filter.quest_ids.map(questId);
    }
    spaceDataChanged = true;
    if (eventTimer === null) eventTimer = setTimeout(() => { void receiveEvents(); }, 0);
  }

  async function findFocus() {
    const generation = ++focusGeneration;
    const quest = await invoke<Quest | null>("quest_find_focus");
    await completeWrites();
    if (generation === focusGeneration) {
      const current = activeQuest.value;
      const changed = current === null || quest === null
        ? current !== quest
        : (Object.keys(quest) as (keyof Quest)[]).some((key) => current[key] !== quest[key]);
      if (changed) activeQuest.value = quest;
    }
  }

  async function listQuests(next: ListQuestsInput = input): Promise<void> {
    await subscription;
    await completeWrites();
    input = { ...next, filter: { ...next.filter, quest_ids: next.filter.quest_ids?.map(questId) } };
    const generation = ++readGeneration;
    const rankGeneration = moveGeneration;
    loading.value = true;
    error.value = null;
    try {
      const read = invoke<Quest[]>("quest_list", { input });
      listRead = read.catch(() => undefined);
      const rows = await read;
      await completeWrites();
      if (generation === readGeneration && rankGeneration !== moveGeneration) return listQuests();
      if (generation === readGeneration) quests.value = rows;
      await findFocus();
    } catch (e) {
      error.value = String(e);
    } finally {
      if (generation === readGeneration) loading.value = false;
    }
  }

  async function listDeletedQuests(next: ListQuestsInput = deletedInput) {
    await subscription;
    await completeWrites();
    deletedInput = { ...next, filter: { ...next.filter, quest_ids: next.filter.quest_ids?.map(questId), deleted: Deleted.Only } };
    const generation = ++deletedGeneration;
    const read = invoke<Quest[]>("quest_list", { input: deletedInput });
    deletedRead = read.catch(() => undefined);
    const rows = await read;
    await completeWrites();
    if (generation === deletedGeneration) deletedQuests.value = rows;
  }

  async function listChangedQuests(changes: Map<string, boolean>): Promise<void> {
    let liveRead: Promise<unknown>;
    let removedRead: Promise<unknown>;
    do {
      liveRead = listRead;
      removedRead = deletedRead;
      await Promise.all([liveRead, removedRead]);
    } while (liveRead !== listRead || removedRead !== deletedRead);
    const generation = readGeneration;
    const deletedListGeneration = deletedGeneration;
    const rankGeneration = moveGeneration;
    const ids = [...changes.keys()];
    const liveIds = ids.filter((id) => !changes.get(id) &&
      (!input.filter.quest_ids?.length || input.filter.quest_ids.includes(id)));
    const rows = liveIds.length === 0 ? [] : await invoke<Quest[]>("quest_list", {
      input: { ...input, filter: { ...input.filter, quest_ids: liveIds } },
    });
    await completeWrites();
    if (rankGeneration !== moveGeneration) return listChangedQuests(changes);
    if (generation === readGeneration) {
      quests.value = [...quests.value.filter((quest) => !changes.has(quest.id)), ...rows];
    }
    if (deletedVisible.value && deletedListGeneration > 0) {
      const deletedIds = ids.filter((id) => !deletedInput.filter.quest_ids?.length || deletedInput.filter.quest_ids.includes(id));
      const deletedRows = deletedIds.length === 0 ? [] : await invoke<Quest[]>("quest_list", {
        input: { ...deletedInput, filter: { ...deletedInput.filter, quest_ids: deletedIds } },
      });
      await completeWrites();
      if (deletedVisible.value && deletedListGeneration === deletedGeneration) {
        deletedQuests.value = [...deletedQuests.value.filter((quest) => !changes.has(quest.id)), ...deletedRows];
      }
    }
    await findFocus();
  }

  async function receiveEvents() {
    await subscription;
    try {
      while (spaceDataChanged || changedQuests.size > 0) {
        await completeWrites();
        const fullList = spaceDataChanged;
        const changes = new Map(changedQuests);
        spaceDataChanged = false;
        changedQuests.clear();
        try {
          if (fullList) {
            await listQuests();
            if (deletedVisible.value && deletedGeneration > 0) await listDeletedQuests();
          } else {
            await listChangedQuests(changes);
          }
        } catch (e) {
          error.value = String(e);
        }
      }
    } finally {
      eventTimer = null;
    }
  }

  const subscription = onFiniEvent((event) => {
    switch (event.type) {
      case FiniEventType.QuestCreated:
      case FiniEventType.QuestUpdated:
      case FiniEventType.QuestRestored:
        changedQuests.set(event.questId, false);
        break;
      case FiniEventType.QuestDeleted:
      case FiniEventType.QuestPurged:
        changedQuests.set(event.questId, true);
        break;
      case FiniEventType.SpaceDataChanged:
        spaceDataChanged = true;
        break;
      default:
        return;
    }
    if (eventTimer === null) eventTimer = setTimeout(() => { void receiveEvents(); }, 0);
  }).catch((e) => { error.value = String(e); });

  async function createQuest(input: CreateQuestInput) {
    const quest = await invoke<Quest>("quest_create", { input });
    return quest;
  }

  async function updateQuest(
    id: string,
    input: UpdateQuestInput,
  ) {
    const write = moveWrite.then(async () => {
      id = questId(id);
      const quest = await invoke<Quest>("quest_update", { id, input });
      if (quest.id !== id) updateQuestId(id, quest);
      return quest;
    });
    moveWrite = write.catch(() => undefined);
    try {
      return await write;
    } catch (e) {
      error.value = String(e);
      await listChangedQuests(new Map([[id, false]])).catch(() => undefined);
      throw e;
    }
  }

  /** Moves a quest in the manual order. The list shows the move at once;
   * the backend writes the rank key and returns each quest it wrote. When the
   * backend rejects the move, the list goes back to its order. */
  async function moveQuest(id: string, placement: QuestPlacement) {
    const write = moveWrite.then(async () => {
      id = questId(id);
      placement = "before" in placement
        ? { before: questId(placement.before) }
        : { after: questId(placement.after) };
      const move = { id, placement };
      pendingMove.value = move;
      try {
        const written = await invoke<Quest[]>("quest_move", { id, placement });
        let read: Promise<unknown>;
        do {
          read = listRead;
          await read;
        } while (read !== listRead);
        moveGeneration++;
        const ranks = new Map(written.map((quest) => [quest.id, quest.order_rank]));
        quests.value = quests.value.map((quest) => {
          const rank = ranks.get(quest.id);
          return rank === undefined ? quest : { ...quest, order_rank: rank };
        });
        return written;
      } finally {
        if (pendingMove.value === move) pendingMove.value = null;
      }
    });
    moveWrite = write.catch(() => undefined);
    return write;
  }

  /** "Complete through today" (ADR-0012 D7): closes every open occurrence of
   * a repeating quest dated today or before. */
  async function completeOpenDays(id: string) {
    await completeWrites();
    const quest = await invoke<Quest>("quest_complete_open_days", { id: questId(id) });
    return quest;
  }

  async function setFocus(id: string) {
    await completeWrites();
    const quest = await invoke<Quest>("quest_set_focus", { id: questId(id) });
    await findFocus();
    return quest;
  }

  async function deleteQuest(id: string) {
    await completeWrites();
    await invoke("quest_delete", { id: questId(id) });
  }

  async function restoreQuest(id: string) {
    await completeWrites();
    return invoke<Quest>("quest_restore", { id: questId(id) });
  }

  async function listQuestHistory(id: string, field: keyof UpdateQuestInput) {
    await completeWrites();
    return invoke<Quest[]>("quest_list_history", { id: questId(id), field });
  }

  return {
    quests, activeQuests, historyQuests, activeQuest, deletedQuests, loading, error,
    listQuests, listDeletedQuests, findFocus, createQuest, updateQuest, moveQuest,
    completeOpenDays, setFocus, deleteQuest, restoreQuest, listQuestHistory,
    questId, questKey, currentQuestId,
  };
});
