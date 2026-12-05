import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { computed, ref, shallowRef } from "vue";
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
  const quests = shallowRef<Quest[]>([]);
  const activeQuest = ref<Quest | null>(null);
  const loading = ref(false);
  const error = ref<string | null>(null);
  const pendingMove = ref<PendingMove | null>(null);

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
  let events: Promise<unknown> = Promise.resolve();
  let listRead: Promise<unknown> = Promise.resolve();
  let deletedRead: Promise<unknown> = Promise.resolve();
  let focusGeneration = 0;

  async function findFocus() {
    const generation = ++focusGeneration;
    const quest = await invoke<Quest | null>("quest_find_focus");
    if (generation === focusGeneration) activeQuest.value = quest;
  }

  async function listQuests(next: ListQuestsInput = input) {
    await subscription;
    input = { ...next, filter: { ...next.filter } };
    const generation = ++readGeneration;
    loading.value = true;
    error.value = null;
    try {
      const read = invoke<Quest[]>("quest_list", { input });
      listRead = read.catch(() => undefined);
      const rows = await read;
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
    deletedInput = { ...next, filter: { ...next.filter, deleted: Deleted.Only } };
    const generation = ++deletedGeneration;
    const read = invoke<Quest[]>("quest_list", { input: deletedInput });
    deletedRead = read.catch(() => undefined);
    const rows = await read;
    if (generation === deletedGeneration) deletedQuests.value = rows;
  }

  async function listChangedQuest(id: string, removed: boolean) {
    await Promise.all([listRead, deletedRead]);
    const generation = readGeneration;
    const deletedListGeneration = deletedGeneration;
    const allowed = !input.filter.quest_ids?.length || input.filter.quest_ids.includes(id);
    const rows = removed || !allowed ? [] : await invoke<Quest[]>("quest_list", {
      input: { ...input, filter: { ...input.filter, quest_ids: [id] } },
    });
    if (generation === readGeneration) {
      quests.value = [...quests.value.filter((quest) => quest.id !== id), ...rows];
    }
    if (deletedListGeneration > 0) {
      const allowedDeleted = !deletedInput.filter.quest_ids?.length || deletedInput.filter.quest_ids.includes(id);
      const deletedRows = allowedDeleted ? await invoke<Quest[]>("quest_list", {
        input: { ...deletedInput, filter: { ...deletedInput.filter, quest_ids: [id] } },
      }) : [];
      if (deletedListGeneration === deletedGeneration) {
        deletedQuests.value = [...deletedQuests.value.filter((quest) => quest.id !== id), ...deletedRows];
      }
    }
    await findFocus();
  }

  const subscription = onFiniEvent((event) => {
    events = events.then(async () => {
      switch (event.type) {
        case FiniEventType.QuestCreated:
        case FiniEventType.QuestUpdated:
        case FiniEventType.QuestRestored:
          await listChangedQuest(event.questId, false);
          break;
        case FiniEventType.QuestDeleted:
        case FiniEventType.QuestPurged:
          await listChangedQuest(event.questId, true);
          break;
        case FiniEventType.SpaceDataChanged:
          await listQuests();
          if (deletedGeneration > 0) await listDeletedQuests();
          break;
      }
    }).catch((e) => { error.value = String(e); });
  }).catch((e) => { error.value = String(e); });

  async function createQuest(input: CreateQuestInput) {
    const quest = await invoke<Quest>("quest_create", { input });
    return quest;
  }

  async function updateQuest(
    id: string,
    input: UpdateQuestInput,
  ) {
    try {
      return await invoke<Quest>("quest_update", { id, input });
    } catch (e) {
      error.value = String(e);
      await listChangedQuest(id, false).catch(() => undefined);
      throw e;
    }
  }

  /** Moves a quest in the manual order. The list shows the move at once;
   * the backend writes the rank key and returns each quest it wrote. When the
   * backend rejects the move, the list goes back to its order. */
  async function moveQuest(id: string, placement: QuestPlacement) {
    pendingMove.value = { id, placement };
    try {
      const written = await invoke<Quest[]>("quest_move", { id, placement });
      return written;
    } finally {
      pendingMove.value = null;
    }
  }

  /** "Complete through today" (ADR-0012 D7): closes every open occurrence of
   * a repeating quest dated today or before. */
  async function completeOpenDays(id: string) {
    const quest = await invoke<Quest>("quest_complete_open_days", { id });
    return quest;
  }

  async function setFocus(id: string) {
    const quest = await invoke<Quest>("quest_set_focus", { id });
    await findFocus();
    return quest;
  }

  async function deleteQuest(id: string) {
    await invoke("quest_delete", { id });
  }

  async function restoreQuest(id: string) {
    return invoke<Quest>("quest_restore", { id });
  }

  async function listQuestHistory(id: string, field: keyof UpdateQuestInput) {
    return invoke<Quest[]>("quest_list_history", { id, field });
  }

  return {
    quests, activeQuests, historyQuests, activeQuest, deletedQuests, loading, error,
    listQuests, listDeletedQuests, findFocus, createQuest, updateQuest, moveQuest,
    completeOpenDays, setFocus, deleteQuest, restoreQuest, listQuestHistory,
  };
});
