import { invoke } from "@tauri-apps/api/core";
import { flushPromises } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { useQuestStore, questRowKey, type Quest } from "../../stores/quest";
import { onFiniEvent, FiniEventType, type FiniEvent } from "../../stores/device.store";
import { Deleted, EditScope, QuestOrder, QuestStatus } from "../../utils/quest";

jest.mock("@tauri-apps/api/core", () => ({ invoke: jest.fn() }));
jest.mock("../../stores/device.store", () => ({
  ...jest.requireActual("../../stores/device.store"), onFiniEvent: jest.fn(),
}));

function baseQuest(overrides: Partial<Quest> = {}): Quest {
  return {
    id: "q1", space_id: "1", title: "Go to office", description: "- [ ] headphones\n- [ ] key fob",
    status: QuestStatus.Active, energy: "medium", priority: "medium", due: null, due_time: null,
    repeat_rule: null, completed_at: null, deleted_at: null, order_rank: "a0", focus_enter_count: 0,
    created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z", is_checklist: true, ...overrides,
  };
}
const listInput = { filter: { deleted: Deleted.Exclude }, order_by: QuestOrder.List, page: null };
let receiveEvent: (event: FiniEvent) => void;

async function publish(event: FiniEvent) {
  receiveEvent(event);
  await flushPromises();
}
function expectAffectedRead(id: string) {
  expect(invoke).toHaveBeenCalledWith("quest_list", {
    input: { ...listInput, filter: { ...listInput.filter, quest_ids: [id] } },
  });
  expect(jest.mocked(invoke).mock.calls.filter(([command]) => command === "quest_list"))
    .toEqual([["quest_list", { input: { ...listInput, filter: { ...listInput.filter, quest_ids: [id] } } }]]);
}

beforeEach(() => {
  setActivePinia(createPinia());
  jest.mocked(invoke).mockReset();
  jest.mocked(onFiniEvent).mockReset();
  jest.mocked(onFiniEvent).mockImplementation(async (subscriber) => { receiveEvent = subscriber; });
});

describe("quest store description writes and events (ADR-0014 Step 8)", () => {
  it("reads the full list after lost events even when only some quest IDs remain", async () => {
    const store = useQuestStore();
    store.quests = [baseQuest(), baseQuest({ id: "removed" })];
    const rows = Array.from({ length: 300 }, (_, index) => baseQuest({
      id: `quest-${index}`, title: `Changed quest ${index}`,
    }));
    jest.mocked(invoke).mockResolvedValueOnce(rows).mockResolvedValueOnce(null);

    receiveEvent({ type: FiniEventType.SpaceDataChanged });
    receiveEvent({ type: FiniEventType.QuestUpdated, questId: rows[rows.length - 1].id });
    await flushPromises();

    expect(store.quests).toEqual(rows);
    expect(store.quests.some((quest) => quest.id === "removed")).toBe(false);
    expect(jest.mocked(invoke).mock.calls).toEqual([
      ["quest_list", { input: listInput }],
      ["quest_find_focus"],
    ]);
  });

  it("keeps committed rows until an affected-quest read supplies the checked description", async () => {
    const store = useQuestStore();
    const original = baseQuest();
    const other = baseQuest({ id: "q2", title: "Other", description: "- [ ] milk" });
    store.quests = [original, other];
    const before = store.quests;
    let resolveWrite!: (quest: Quest) => void;
    jest.mocked(invoke).mockReturnValueOnce(new Promise<Quest>((resolve) => { resolveWrite = resolve; }));
    const description = "- [x] headphones\n- [ ] key fob";
    const written = baseQuest({ description, updated_at: "2026-01-01T00:05:00Z" });
    const pending = store.updateQuest("q1", { description });
    expect(store.quests).toBe(before);
    expect(store.quests[0]).toBe(original);
    expect(store.quests[0].description).toBe("- [ ] headphones\n- [ ] key fob");
    resolveWrite(written);
    expect(await pending).toEqual(written);
    expect(store.quests).toBe(before);
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenNthCalledWith(1, "quest_update", { id: "q1", input: { description } });
    let resolveRead!: (quests: Quest[]) => void;
    jest.mocked(invoke).mockReturnValueOnce(new Promise<Quest[]>((resolve) => { resolveRead = resolve; }))
      .mockResolvedValueOnce(written);
    receiveEvent({ type: FiniEventType.QuestUpdated, questId: "q1" });
    await flushPromises();
    expect(store.quests).toBe(before);
    resolveRead([written]);
    await flushPromises();
    expectAffectedRead("q1");
    expect(invoke).toHaveBeenNthCalledWith(3, "quest_find_focus");
    expect(invoke).toHaveBeenCalledTimes(3);
    expect(store.quests).not.toBe(before);
    expect(store.quests.find((quest) => quest.id === "q1")).toBe(written);
    expect(store.quests.find((quest) => quest.id === "q2")).toBe(other);
    expect(store.activeQuest).toEqual(written);
  });

  it("keeps committed text and other rows when a write is rejected", async () => {
    const store = useQuestStore();
    const original = baseQuest();
    const other = baseQuest({ id: "q2" });
    store.quests = [original, other];
    let rejectWrite!: (reason: Error) => void;
    jest.mocked(invoke).mockReturnValueOnce(new Promise<Quest>((_, reject) => { rejectWrite = reject; }))
      .mockResolvedValueOnce([original]).mockResolvedValueOnce(null);
    const pending = store.updateQuest("q1", { description: "- [x] headphones\n- [ ] key fob" });
    const rejected = expect(pending).rejects.toThrow("write failed");
    expect(store.quests[0]).toBe(original);
    rejectWrite(new Error("write failed"));
    await rejected;
    expect(store.quests.find((quest) => quest.id === "q1")).toBe(original);
    expect(store.quests.find((quest) => quest.id === "q2")).toBe(other);
    expect(store.quests.find((quest) => quest.id === "q1")?.updated_at).toBe("2026-01-01T00:00:00Z");
    expect(store.error).toBe("Error: write failed");
    expectAffectedRead("q1");
    expect(invoke).toHaveBeenCalledTimes(3);
  });

  it("adds a checklist line through quest_update and reads it only after the event", async () => {
    const store = useQuestStore();
    const original = baseQuest();
    store.quests = [original];
    const updated = baseQuest({ description: "- [ ] headphones\n- [ ] key fob\n- [ ] lunch" });
    jest.mocked(invoke).mockResolvedValueOnce(updated);
    expect(await store.updateQuest("q1", { description: updated.description })).toEqual(updated);
    expect(store.quests[0]).toBe(original);
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("quest_update", { id: "q1", input: { description: updated.description } });
    jest.mocked(invoke).mockResolvedValueOnce([updated]).mockResolvedValueOnce(null);
    await publish({ type: FiniEventType.QuestUpdated, questId: "q1" });
    expect(store.quests).toEqual([updated]);
    expectAffectedRead("q1");
    expect(invoke).toHaveBeenCalledTimes(3);
  });

  it("removes a checklist line through a description write with no item identity", async () => {
    const store = useQuestStore();
    const original = baseQuest();
    store.quests = [original];
    const updated = baseQuest({ description: "- [ ] key fob" });
    jest.mocked(invoke).mockResolvedValueOnce(updated);
    await store.updateQuest("q1", { description: updated.description });
    expect(invoke).toHaveBeenCalledWith("quest_update", { id: "q1", input: { description: "- [ ] key fob" } });
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(store.quests[0]).toBe(original);
    jest.mocked(invoke).mockResolvedValueOnce([updated]).mockResolvedValueOnce(null);
    await publish({ type: FiniEventType.QuestUpdated, questId: "q1" });
    expect(store.quests[0].description).toBe("- [ ] key fob");
    expectAffectedRead("q1");
  });

  it("sends the description, day scope, and occurrence key without a separate checklist command", async () => {
    const store = useQuestStore();
    const input = { description: "- [ ] over-ear headphones\n- [ ] key fob", scope: EditScope.Day, period_key: "2026-01-02" };
    jest.mocked(invoke).mockResolvedValueOnce(baseQuest({ description: input.description }));
    await store.updateQuest("q1", input);
    expect(jest.mocked(invoke).mock.calls).toEqual([["quest_update", { id: "q1", input }]]);
  });

  it("completes open days without a full read and shows closed days plus the next open day after one event", async () => {
    const store = useQuestStore();
    const daily = baseQuest({ repeat_rule: '{"preset":"daily"}', due: "2026-01-01" });
    const other = baseQuest({ id: "q2" });
    store.quests = [daily, other];
    const first = { ...daily, status: QuestStatus.Completed, completed_at: "2026-01-02T10:00:00Z" };
    const second = { ...first, due: "2026-01-02" };
    const next = { ...daily, due: "2026-01-03" };
    jest.mocked(invoke).mockResolvedValueOnce(next);
    expect(await store.completeOpenDays("q1")).toEqual(next);
    expect(jest.mocked(invoke).mock.calls).toEqual([["quest_complete_open_days", { id: "q1" }]]);
    expect(store.quests).toEqual([daily, other]);
    jest.mocked(invoke).mockResolvedValueOnce([first, second, next]).mockResolvedValueOnce(next);
    await publish({ type: FiniEventType.QuestUpdated, questId: "q1" });
    expectAffectedRead("q1");
    expect(store.quests.map(questRowKey)).toEqual(["q2", "q1:2026-01-01", "q1:2026-01-02", "q1:2026-01-03"]);
    expect(store.historyQuests.map(questRowKey)).toEqual(["q1:2026-01-01", "q1:2026-01-02"]);
    expect(store.activeQuests.filter((quest) => quest.id === "q1")).toEqual([next]);
    expect(store.quests[0]).toBe(other);
    expect(store.activeQuest).toEqual(next);
    expect(invoke).toHaveBeenCalledTimes(3);
  });

  it("returns field versions without reading or changing committed rows", async () => {
    const store = useQuestStore();
    store.quests = [baseQuest()];
    const before = store.quests;
    const versions = Array.from({ length: 10 }, (_, index) => baseQuest({ description: `- [ ] lunch ${index}` }));
    jest.mocked(invoke).mockResolvedValueOnce(versions);
    expect(await store.listQuestHistory("q1", "description")).toEqual(versions);
    expect(jest.mocked(invoke).mock.calls).toEqual([["quest_list_history", { id: "q1", field: "description" }]]);
    expect(store.quests).toBe(before);
  });

  it("removes every displayed occurrence when an affected read has no rows", async () => {
    const store = useQuestStore();
    const other = baseQuest({ id: "q2" });
    store.quests = [baseQuest(), baseQuest({ due: "2026-01-02" }), other];
    const before = store.quests;
    jest.mocked(invoke).mockResolvedValueOnce([]).mockResolvedValueOnce(other);
    await publish({ type: FiniEventType.QuestUpdated, questId: "q1" });
    expectAffectedRead("q1");
    expect(store.quests).not.toBe(before);
    expect(store.quests).toEqual([other]);
    expect(store.quests[0]).toBe(other);
    expect(store.activeQuest).toEqual(other);
    expect(invoke).toHaveBeenCalledTimes(2);
  });

  it.each([FiniEventType.QuestDeleted, FiniEventType.QuestPurged])("removes rows for %s without a full list read", async (type) => {
    const store = useQuestStore();
    const other = baseQuest({ id: "q2" });
    store.quests = [baseQuest(), other];
    jest.mocked(invoke).mockResolvedValueOnce(other);
    await publish({ type, questId: "q1" });
    expect(store.quests).toEqual([other]);
    expect(store.quests[0]).toBe(other);
    expect(jest.mocked(invoke).mock.calls).toEqual([["quest_find_focus"]]);
    expect(store.activeQuest).toEqual(other);
  });

  it.each([FiniEventType.QuestCreated, FiniEventType.QuestRestored])("reads the affected quest for %s and retains other row identities", async (type) => {
    const store = useQuestStore();
    const other = baseQuest({ id: "q2" });
    const current = baseQuest({ description: "- [ ] restored text", deleted_at: null });
    store.quests = [other];
    const before = store.quests;
    jest.mocked(invoke).mockResolvedValueOnce([current]).mockResolvedValueOnce(other);
    await publish({ type, questId: "q1" });
    expectAffectedRead("q1");
    expect(store.quests).not.toBe(before);
    expect(store.quests).toEqual([other, current]);
    expect(store.quests[0]).toBe(other);
    expect(store.quests[1]).toBe(current);
    expect(invoke).toHaveBeenCalledTimes(2);
  });

  it("keeps the screen filter and order on an affected-quest read", async () => {
    const store = useQuestStore();
    const screenInput = { filter: { deleted: Deleted.Exclude, space_ids: ["space-2"], status: QuestStatus.Completed }, order_by: QuestOrder.Rank, page: null };
    const other = baseQuest({ id: "q2", space_id: "space-2", status: QuestStatus.Completed });
    jest.mocked(invoke).mockResolvedValueOnce([other]).mockResolvedValueOnce(null);
    await store.listQuests(screenInput);
    expect(invoke).toHaveBeenNthCalledWith(1, "quest_list", { input: screenInput });
    jest.mocked(invoke).mockClear();
    const current = baseQuest({ space_id: "space-2", status: QuestStatus.Completed });
    jest.mocked(invoke).mockResolvedValueOnce([current]).mockResolvedValueOnce(null);
    await publish({ type: FiniEventType.QuestUpdated, questId: "q1" });
    expect(jest.mocked(invoke).mock.calls).toEqual([
      ["quest_list", { input: { ...screenInput, filter: { ...screenInput.filter, quest_ids: ["q1"] } } }],
      ["quest_find_focus"],
    ]);
    expect(store.quests).toEqual([other, current]);
    expect(store.quests[0]).toBe(other);
  });
});

describe("quest store order", () => {
  function orderQuest(id: string, overrides: Partial<Quest> = {}): Quest {
    return baseQuest({ id, title: id, description: null, is_checklist: false, ...overrides });
  }
  function activeIds(store: ReturnType<typeof useQuestStore>): string[] {
    return store.activeQuests.map((quest) => quest.id);
  }

  it("orders overdue first, then rank keys as bytes, not by due date", () => {
    const store = useQuestStore();
    store.quests = [orderQuest("upper", { order_rank: "a0V" }), orderQuest("dated", { order_rank: "a1", due: "2999-01-01" }),
      orderQuest("lower", { order_rank: "Zz" }), orderQuest("late", { order_rank: "b00", due: "2000-01-01" }),
      orderQuest("done", { order_rank: "A0", status: QuestStatus.Completed })];
    expect(activeIds(store)).toEqual(["late", "lower", "upper", "dated"]);
  });

  it("breaks rank ties by Priority, then the oldest moment, then id", () => {
    const store = useQuestStore();
    store.quests = [orderQuest("b-new", { created_at: "2026-02-01T00:00:00Z" }), orderQuest("a-new", { created_at: "2026-02-01T00:00:00Z" }),
      orderQuest("old", { created_at: "2026-01-01T00:00:00Z" }), orderQuest("urgent", { priority: "high", created_at: "2026-03-01T00:00:00Z" }),
      orderQuest("unreadable", { created_at: "not a time" })];
    expect(activeIds(store)).toEqual(["urgent", "old", "a-new", "b-new", "unreadable"]);
  });

  it("shows a pending move and changes only returned ranks before the event read", async () => {
    const store = useQuestStore();
    const a = orderQuest("a", { order_rank: "a0" });
    const b = orderQuest("b", { order_rank: "a1" });
    const c = orderQuest("c", { order_rank: "a2" });
    store.quests = [a, b, c];
    const before = store.quests;
    let resolveWrite!: (quests: Quest[]) => void;
    const write = new Promise<Quest[]>((resolve) => { resolveWrite = resolve; });
    let startWrite!: () => void;
    const started = new Promise<void>((resolve) => { startWrite = resolve; });
    jest.mocked(invoke).mockImplementationOnce(() => { startWrite(); return write; });
    const pending = store.moveQuest("c", { before: "a" });
    await started;
    expect(activeIds(store)).toEqual(["c", "a", "b"]);
    expect(store.quests).toBe(before);
    const written = orderQuest("c", { order_rank: "Zz", title: "Changed title", updated_at: "2026-01-02T00:00:00Z" });
    resolveWrite([written]);
    expect(await pending).toEqual([written]);
    expect(store.quests).not.toBe(before);
    expect(store.quests[2]).toEqual({ ...c, order_rank: "Zz" });
    expect(activeIds(store)).toEqual(["c", "a", "b"]);
    expect(jest.mocked(invoke).mock.calls).toEqual([["quest_move", { id: "c", placement: { before: "a" } }]]);
    jest.mocked(invoke).mockResolvedValueOnce([written]).mockResolvedValueOnce(null);
    await publish({ type: FiniEventType.QuestUpdated, questId: "c" });
    expectAffectedRead("c");
    expect(store.quests.find((quest) => quest.id === "c")).toBe(written);
    expect(store.quests.find((quest) => quest.id === "a")).toBe(a);
    expect(store.quests.find((quest) => quest.id === "b")).toBe(b);
    expect(activeIds(store)).toEqual(["c", "a", "b"]);
    expect(invoke).toHaveBeenCalledTimes(3);
  });

  it("clears a rejected pending move without changing committed rows", async () => {
    const store = useQuestStore();
    store.quests = [orderQuest("a", { order_rank: "a0" }), orderQuest("b", { order_rank: "a1" })];
    const before = store.quests;
    jest.mocked(invoke).mockRejectedValueOnce(new Error("quest b not found"));
    await expect(store.moveQuest("a", { after: "b" })).rejects.toThrow("quest b not found");
    expect(activeIds(store)).toEqual(["a", "b"]);
    expect(store.quests).toBe(before);
    expect(jest.mocked(invoke).mock.calls).toEqual([["quest_move", { id: "a", placement: { after: "b" } }]]);
  });
});
