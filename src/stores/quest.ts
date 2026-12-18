import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { computed, hasInjectionContext, inject, onScopeDispose, ref, shallowRef } from "vue";
import { useSpaceStore } from "./space";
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

class QuestQuery {
  readonly movedSpaces = new Map<string, Map<string, Pick<Quest, "id" | "space_id">>>();
  readonly quests = shallowRef<Quest[]>([]);
  readonly pendingMove = shallowRef<PendingMove | null>(null);
  /** The active quests, in their order. A repeating quest is here as its oldest open day. */
  readonly activeQuests = computed(() =>
    withMove(
      this.quests.value.filter((q) => q.status === "active").sort(activeOrder(localDateStr(new Date()))),
      this.pendingMove.value,
    ),
  );
  /** The completed and abandoned quests and days, newest first (History). */
  readonly historyQuests = computed(() =>
    sortHistoryItems(this.quests.value.filter((q) => q.status === "completed" || q.status === "abandoned")),
  );
  readonly activeQuest = ref<Quest | null>(null);
  readonly loaded = ref(false);
  readonly loading = ref(false);
  readonly error = ref<string | null>(null);
  input: ListQuestsInput = { filter: { deleted: Deleted.Exclude }, order_by: QuestOrder.List, page: null };
  generation = 0;
  focusGeneration = 0;
  read: Promise<unknown> = Promise.resolve();
  private stopped = false;
  private readonly call: typeof invoke;
  private readonly writes: () => Promise<void>;
  private readonly id: (id: string) => string;
  private readonly rank: () => number;
  private readonly needsFocus: () => boolean;
  private readonly spaces: ReturnType<typeof useSpaceStore>;

  constructor(call: typeof invoke, writes: () => Promise<void>, id: (id: string) => string,
    rank: () => number, needsFocus: () => boolean, spaces: ReturnType<typeof useSpaceStore>) {
    this.call = call;
    this.writes = writes;
    this.id = id;
    this.rank = rank;
    this.needsFocus = needsFocus;
    this.spaces = spaces;
  }

  async currentQuestSource(source: Pick<Quest, "id" | "space_id">) {
    let { id, space_id } = source;
    await this.writes();
    let next = this.movedSpaces.get(space_id)?.get(id);
    while (next) {
      ({ id, space_id } = next);
      next = this.movedSpaces.get(space_id)?.get(id);
    }
    if (!space_id) throw new Error("Read the quest source before you change a reminder.");
    return { id, space_id };
  }

  async findFocus() {
    if (this.stopped) return;
    const generation = ++this.focusGeneration;
    const listGeneration = this.generation;
    const ids = this.input.filter.space_ids;
    const quest = await this.call<Quest | null>("quest_find_focus", { spaceId: ids?.length === 1 ? ids[0] : null });
    await this.writes();
    if (!this.stopped && generation === this.focusGeneration && listGeneration === this.generation) this.activeQuest.value = quest;
  }

  async list(next: ListQuestsInput = this.input): Promise<void> {
    if (this.stopped) return;
    const generation = ++this.generation;
    this.focusGeneration++;
    this.input = { ...next, filter: { ...next.filter, space_ids: [...(next.filter.space_ids ?? [])], quest_ids: next.filter.quest_ids?.map(this.id) } };
    const request = this.input;
    const rank = this.rank();
    this.clear();
    this.loading.value = true;
    this.error.value = null;
    try {
      await this.writes();
      if (generation !== this.generation) return;
      const read = this.call<Quest[]>("quest_list", { input: request });
      this.read = read.catch(() => undefined);
      const rows = await read;
      await this.writes();
      if (generation !== this.generation) return;
      if (rank !== this.rank()) return this.list();
      if (this.needsFocus()) await this.findFocus();
      if (generation !== this.generation) return;
      this.quests.value = rows;
      this.loaded.value = true;
    } catch (error) {
      if (generation === this.generation) {
        this.error.value = String(error);
        this.clear();
      }
    } finally {
      if (generation === this.generation) {
        this.loading.value = false;
        void this.spaces.listStatus();
      }
    }
  }

  async start() {
    if (this.stopped || this.loading.value) return;
    const next = this.input;
    const generation = ++this.generation;
    this.clear();
    this.loading.value = true;
    this.error.value = null;
    try {
      await this.spaces.startSpaces(next.filter.space_ids ?? []);
      if (generation === this.generation) await this.list(next);
    } catch (error) {
      if (generation === this.generation) { this.error.value = String(error); this.loading.value = false; }
    }
  }

  private clear() {
    this.loaded.value = false;
    this.quests.value = [];
    this.activeQuest.value = null;
  }

  stop() {
    this.stopped = true;
    this.cancel();
  }

  cancel() {
    this.generation++;
    this.focusGeneration++;
    this.clear();
    this.loading.value = false;
    this.error.value = null;
  }
}

export const useQuestStore = defineStore("quest", () => {
  const router = hasInjectionContext() ? inject(routerKey, undefined) : undefined;
  const spaceStore = useSpaceStore();
  const deletedVisible = computed(() => router?.currentRoute.value.path === "/recently-deleted");
  const query = new QuestQuery(invoke, completeWrites, questId, () => moveGeneration,
    () => !router || router.currentRoute.value.path === "/main", spaceStore);
  const { quests, activeQuests, historyQuests, pendingMove, activeQuest, loaded, loading, error } = query;
  function listQuests(next?: ListQuestsInput) {
    deletedGeneration++;
    deletedLoaded.value = false;
    deletedQuests.value = [];
    return query.list(next);
  }
  const findFocus = query.findFocus.bind(query);
  const startQuests = query.start.bind(query);
  const currentQuestSource = query.currentQuestSource.bind(query);

  const deletedQuests = shallowRef<Quest[]>([]);
  const deletedLoaded = ref(false);
  let deletedInput: ListQuestsInput = { filter: { deleted: Deleted.Only }, order_by: QuestOrder.List, page: null };
  let deletedGeneration = 0;
  const changedQuests = new Map<string, boolean>();
  let spaceDataChanged = false;
  let eventTimer: ReturnType<typeof setTimeout> | null = null;

  let moveGeneration = 0;
  let moveWrite: Promise<unknown> = Promise.resolve();
  const movedIds = shallowRef<ReadonlyMap<string, string>>(new Map());

  function questId(id: string): string {
    while (movedIds.value.has(id)) id = movedIds.value.get(id)!;
    return id;
  }

  async function completeWrites() {
    await subscription;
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

  function updateQuestId(source: Pick<Quest, "id" | "space_id">, quest: Quest, generation: number) {
    movedIds.value = new Map([...movedIds.value, [source.id, quest.id]]);
    let moves = query.movedSpaces.get(source.space_id);
    if (!moves) {
      moves = new Map();
      query.movedSpaces.set(source.space_id, moves);
    }
    moves.set(source.id, { id: quest.id, space_id: quest.space_id });
    moveGeneration++;
    if (generation !== query.generation) return;
    query.cancel();
    deletedGeneration++;
    deletedLoaded.value = false;
    deletedQuests.value = [];
    for (const filter of [query.input.filter, deletedInput.filter]) {
      if (filter.quest_ids) filter.quest_ids = filter.quest_ids.map(questId);
    }
    spaceDataChanged = true;
    if (eventTimer === null) eventTimer = setTimeout(() => { void receiveEvents(); }, 0);
  }

  async function listDeletedQuests(next: ListQuestsInput = deletedInput) {
    query.cancel();
    const generation = ++deletedGeneration;
    deletedLoaded.value = false;
    error.value = null;
    deletedQuests.value = [];
    deletedInput = { ...next, filter: { ...next.filter, space_ids: [...(next.filter.space_ids ?? [])], quest_ids: next.filter.quest_ids?.map(questId), deleted: Deleted.Only } };
    const request = deletedInput;
    await subscription;
    if (generation !== deletedGeneration) return;
    await completeWrites();
    if (generation !== deletedGeneration) return;
    const read = invoke<Quest[]>("quest_list", { input: request }).catch((e) => {
      if (generation === deletedGeneration) error.value = String(e);
      throw e;
    });
    const rows = await read;
    await completeWrites();
    if (generation === deletedGeneration) {
      deletedQuests.value = rows;
      deletedLoaded.value = true;
    }
    void spaceStore.listStatus();
  }

  async function listChangedQuests(changes: Map<string, boolean>): Promise<void> {
    if (!loaded.value || loading.value || error.value) return listQuests();
    let liveRead: Promise<unknown>;
    do {
      liveRead = query.read;
      await liveRead;
    } while (liveRead !== query.read);
    const generation = query.generation;
    const rankGeneration = moveGeneration;
    const ids = [...changes.keys()];
    const liveIds = ids.filter((id) => !changes.get(id) &&
      (!query.input.filter.quest_ids?.length || query.input.filter.quest_ids.includes(id)));
    const rows = liveIds.length === 0 ? [] : await invoke<Quest[]>("quest_list", {
      input: { ...query.input, filter: { ...query.input.filter, quest_ids: liveIds } },
    });
    await completeWrites();
    if (rankGeneration !== moveGeneration) return listChangedQuests(changes);
    if (generation === query.generation) {
      quests.value = [...quests.value.filter((quest) => !changes.has(quest.id)), ...rows];
    }
    if (generation === query.generation && (!router || router.currentRoute.value.path === "/main")) await findFocus();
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
        const generation = query.generation;
        try {
          if (deletedVisible.value) {
            await listDeletedQuests();
          } else if (fullList) {
            await listQuests();
          } else {
            await listChangedQuests(changes);
          }
        } catch (e) {
          if (!deletedVisible.value && generation === query.generation) {
            error.value = String(e);
            loaded.value = false;
            quests.value = [];
            activeQuest.value = null;
          }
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

  function sourceSpaceId(id: string): string | undefined {
    const current = questId(id);
    const rows = deletedVisible.value ? deletedQuests.value : [...quests.value, ...(activeQuest.value ? [activeQuest.value] : [])];
    return (rows.find((quest) => quest.id === id) ?? rows.find((quest) => quest.id === current))?.space_id;
  }

  function requireQuest(id: string): string {
    const spaceId = sourceSpaceId(id);
    const deleted = deletedVisible.value && deletedLoaded.value && deletedQuests.value.some((quest) => quest.id === questId(id));
    if (!spaceId || (!deleted && (!loaded.value || loading.value || error.value))) throw new Error("Read the quest list before you change a quest.");
    return spaceId;
  }

  async function createQuest(input: CreateQuestInput) {
    if (!loaded.value || loading.value || error.value) throw new Error("Read the quest list before you create a quest.");
    if (!input.space_id || !spaceStore.spaceReady(input.space_id)) throw new Error("Read the target space before you create a quest.");
    const quest = await invoke<Quest>("quest_create", { input });
    return quest;
  }

  async function updateQuest(
    id: string,
    input: UpdateQuestInput,
  ) {
    const spaceId = requireQuest(id);
    const generation = query.generation;
    const write = moveWrite.then(async () => {
      if (generation !== query.generation) throw new Error("The quest list changed. Read it before you start again.");
      id = questId(id);
      if (input.space_id && !spaceStore.spaceReady(input.space_id)) throw new Error("Read the target space before you move a quest.");
      const source = { id, space_id: sourceSpaceId(id) ?? spaceId };
      const quest = await invoke<Quest>("quest_update", { id, input, spaceId: source.space_id });
      if (quest.id !== id) updateQuestId(source, quest, generation);
      return quest;
    });
    moveWrite = write.catch(() => undefined);
    try {
      return await write;
    } catch (e) {
      if (generation === query.generation) {
        await listChangedQuests(new Map([[id, false]])).catch(() => undefined);
        if (generation === query.generation) error.value = String(e);
      }
      throw e;
    }
  }

  /** Moves a quest in the manual order. The list shows the move at once;
   * the backend writes the rank key and returns each quest it wrote. When the
   * backend rejects the move, the list goes back to its order. */
  async function moveQuest(id: string, placement: QuestPlacement) {
    requireQuest(id);
    const ids = query.input.filter.space_ids;
    const spaceId = ids?.length === 1 ? ids[0] : null;
    const generation = query.generation;
    const write = moveWrite.then(async () => {
      if (generation !== query.generation) throw new Error("The quest list changed. Read it before you start again.");
      id = questId(id);
      placement = "before" in placement
        ? { before: questId(placement.before) }
        : { after: questId(placement.after) };
      const move = { id, placement };
      pendingMove.value = move;
      try {
        const written = await invoke<Quest[]>("quest_move", { id, placement, spaceId });
        let read: Promise<unknown>;
        do {
          read = query.read;
          await read;
        } while (read !== query.read);
        if (generation !== query.generation) return written;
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
    requireQuest(id);
    await completeWrites();
    const spaceId = requireQuest(id);
    const quest = await invoke<Quest>("quest_complete_open_days", { id: questId(id), spaceId });
    return quest;
  }

  async function setFocus(id: string, source: string | null = requireQuest(id)) {
    const generation = query.generation;
    const view = router?.currentRoute.value;
    const deletedRead = deletedGeneration;
    const liveView = !router || ["/main", "/quests", "/history"].includes(view!.path);
    const spaceId = source === null ? sourceSpaceId(id) ?? null : source;
    const current = spaceId === null
      ? { id: await currentQuestId(id), space_id: null }
      : await currentQuestSource({ id, space_id: spaceId });
    const quest = await invoke<Quest>("quest_set_focus", { id: current.id, spaceId: current.space_id });
    if (liveView && generation === query.generation && deletedRead === deletedGeneration &&
      view === router?.currentRoute.value && !deletedVisible.value && !deletedLoaded.value) await listQuests();
    return quest;
  }

  async function deleteQuest(id: string) {
    requireQuest(id);
    await completeWrites();
    const spaceId = requireQuest(id);
    await invoke("quest_delete", { id: questId(id), spaceId });
  }

  async function restoreQuest(id: string) {
    requireQuest(id);
    await completeWrites();
    const spaceId = requireQuest(id);
    return invoke<Quest>("quest_restore", { id: questId(id), spaceId });
  }

  async function listQuestHistory(id: string, field: keyof UpdateQuestInput) {
    requireQuest(id);
    await completeWrites();
    const spaceId = requireQuest(id);
    return invoke<Quest[]>("quest_list_history", { id: questId(id), field, spaceId });
  }

  onScopeDispose(() => {
    query.stop();
    deletedGeneration++;
    changedQuests.clear();
    spaceDataChanged = false;
    if (eventTimer !== null) clearTimeout(eventTimer);
    void subscription.then((stop) => stop?.());
  });

  return {
    quests, activeQuests, historyQuests, activeQuest, deletedQuests, deletedLoaded, loaded, loading, error,
    listQuests, startQuests, listDeletedQuests, findFocus, createQuest, updateQuest, moveQuest,
    completeOpenDays, setFocus, deleteQuest, restoreQuest, listQuestHistory,
    questId, questKey, currentQuestId, currentQuestSource,
  };
});
