import { sortHistoryItems } from "../../utils/historyGrouping";
import { questRowKey, type Quest } from "../../stores/quest";
import { QuestStatus } from "../../utils/quest";

const DAILY = JSON.stringify({ preset: "daily" });

function quest(input: Partial<Quest> & Pick<Quest, "id" | "title" | "status" | "updated_at">): Quest {
  return {
    id: input.id,
    space_id: input.space_id ?? "1",
    title: input.title,
    description: input.description ?? null,
    status: input.status,
    energy: input.energy ?? "medium",
    priority: input.priority ?? "medium",
    due: input.due ?? null,
    due_time: input.due_time ?? null,
    repeat_rule: input.repeat_rule ?? null,
    completed_at: input.completed_at ?? null,
    deleted_at: input.deleted_at ?? null,
    order_rank: input.order_rank ?? "a0",
    focus_enter_count: input.focus_enter_count ?? 0,
    created_at: input.created_at ?? input.updated_at,
    updated_at: input.updated_at,
    is_checklist: input.is_checklist ?? false,
  };
}

/** One closed day of the repeating quest "daily" (ADR-0012: one quest, a row per day). */
function day(due: string, input: Partial<Quest> & Pick<Quest, "status" | "updated_at">): Quest {
  return quest({ id: "daily", title: "daily", repeat_rule: DAILY, due, ...input });
}

describe("sortHistoryItems", () => {
  it("keeps every closed day with a distinct row key, newest first", () => {
    const result = sortHistoryItems([
      day("2026-05-01", { status: "completed", updated_at: "2026-05-01T10:00:00Z" }),
      day("2026-05-03", { status: "abandoned", updated_at: "2026-05-03T10:00:00Z" }),
    ]);

    expect(result).toHaveLength(2);
    expect(result.map(questRowKey)).toEqual(["daily:2026-05-03", "daily:2026-05-01"]);
  });

  it("orders all closed days by completed_at before updated_at", () => {
    const result = sortHistoryItems([
      day("2026-05-01", { status: "completed", completed_at: "2026-05-05T10:00:00Z", updated_at: "2026-05-01T10:00:00Z" }),
      day("2026-05-03", { status: "abandoned", updated_at: "2026-05-03T10:00:00Z" }),
    ]);

    expect(result).toHaveLength(2);
    expect(result.map(questRowKey)).toEqual(["daily:2026-05-01", "daily:2026-05-03"]);
  });

  it("passes through a single closed day of a repeating quest unchanged", () => {
    const result = sortHistoryItems([day("2026-05-05", { status: "completed", updated_at: "2026-05-05T10:00:00Z" })]);

    expect(result).toHaveLength(1);
    expect(result[0].id).toBe("daily");
  });

  it("keeps one-time quests as-is", () => {
    const result = sortHistoryItems([
      quest({ id: "a", title: "solo", status: "completed", updated_at: "2026-05-01T10:00:00Z" }),
      quest({ id: "b", title: "solo2", status: "abandoned", updated_at: "2026-05-02T10:00:00Z" }),
    ]);

    expect(result.map((q) => q.id)).toEqual(["b", "a"]);
  });

  it("sorts all rows newest-first", () => {
    const result = sortHistoryItems([
      quest({ id: "a", title: "solo", status: "completed", updated_at: "2026-05-01T10:00:00Z" }),
      day("2026-05-04", { status: "completed", updated_at: "2026-05-04T10:00:00Z" }),
      day("2026-05-02", { status: "abandoned", updated_at: "2026-05-02T10:00:00Z" }),
      quest({ id: "b", title: "solo2", status: "completed", updated_at: "2026-05-03T10:00:00Z" }),
    ]);

    expect(result.map(questRowKey)).toEqual(["daily:2026-05-04", "b", "daily:2026-05-02", "a"]);
  });

  it("uses distinct day keys to order equal moments without changing the input rows", () => {
    const first = day("2026-05-01", { status: QuestStatus.Completed, updated_at: "2026-05-05T10:00:00Z" });
    const second = day("2026-05-03", { status: QuestStatus.Abandoned, updated_at: "2026-05-05T10:00:00Z" });
    const input = [second, first];
    const result = sortHistoryItems(input);
    expect(result.map(questRowKey)).toEqual(["daily:2026-05-01", "daily:2026-05-03"]);
    expect(input).toEqual([second, first]);
    expect(result[0]).toBe(first);
    expect(result[1]).toBe(second);
  });
});
