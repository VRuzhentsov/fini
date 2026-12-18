import { flushPromises, mount } from "@vue/test-utils";
import { invoke } from "@tauri-apps/api/core";
import { createPinia, setActivePinia } from "pinia";
import QuestEditor from "../../components/QuestEditor.vue";
import { useQuestStore, type Quest } from "../../stores/quest";
import { EditScope, QuestStatus } from "../../utils/quest";
import { LoadState } from "../../utils/loading";

jest.mock("@tauri-apps/api/core", () => ({ invoke: jest.fn() }));
jest.mock("@tauri-apps/api/event", () => ({ listen: jest.fn().mockResolvedValue(jest.fn()) }));

function baseQuest(overrides: Partial<Quest> = {}): Quest {
  return {
    id: "q1", space_id: "1", title: "Go to office", description: null,
    status: QuestStatus.Active, energy: "medium", priority: "medium", due: null, due_time: null,
    repeat_rule: null, completed_at: null, deleted_at: null, order_rank: "a0", focus_enter_count: 0,
    created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z", is_checklist: false,
    ...overrides,
  };
}
const defaultProps = { spaceName: "Personal" };

function editor(overrides: Partial<Quest> = {}, isRecurring = false) {
  return mount(QuestEditor, {
    props: { ...defaultProps, quest: baseQuest({ is_checklist: true, description: "- [ ] headphones\n- [x] key fob", ...overrides }), isRecurring },
  });
}

describe("QuestEditor checklist description (ADR-0014 D8)", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    jest.mocked(invoke).mockReset();
    jest.mocked(invoke).mockResolvedValue([
      { id: "1", name: "Personal", state: LoadState.Ready, error: null },
    ]);
  });

  it("cycles Energy and Priority and emits only the selected metadata fields", async () => {
    const wrapper = editor();
    const energy = wrapper.find('[data-testid="quest-editor-energy"]');
    const priority = wrapper.find('[data-testid="quest-editor-priority"]');
    expect(energy.attributes("aria-label")).toBe("Quest energy: Medium");
    expect(priority.attributes("aria-label")).toBe("Quest priority: Medium");
    await energy.trigger("pointerdown");
    await energy.trigger("pointerup");
    await priority.trigger("pointerdown");
    await priority.trigger("pointerup");
    expect(wrapper.emitted("update")).toEqual([[{ energy: "large" }], [{ priority: "high" }]]);
  });

  it("shows prose instead of checklist controls for a prose quest", () => {
    const wrapper = editor({ is_checklist: false, description: "notes" });
    expect(wrapper.find(".quest-editor-checklist").exists()).toBe(false);
    expect(wrapper.find<HTMLTextAreaElement>("textarea.quest-editor-desc").element.value).toBe("notes");
    expect(wrapper.find('input[type="checkbox"]').exists()).toBe(false);
  });

  it("shows progress from plain task lines instead of a prose textarea", () => {
    const wrapper = editor();
    expect(wrapper.find(".quest-editor-checklist").exists()).toBe(true);
    expect(wrapper.find("textarea.quest-editor-desc").exists()).toBe(false);
    expect(wrapper.find(".quest-editor-checklist-count").text()).toBe("1/2");
    expect(wrapper.findAll<HTMLInputElement>('input[aria-label="Checklist item text"]').map((input) => input.element.value))
      .toEqual(["headphones", "key fob"]);
  });

  it("writes a tick as a full description without an item-id event", async () => {
    const wrapper = editor();
    await wrapper.find('input[type="checkbox"]').setValue(true);
    expect(wrapper.emitted("update")).toEqual([[{
      description: "- [x] headphones\n- [x] key fob", scope: undefined, period_key: undefined,
    }]]);
    expect(wrapper.emitted("toggleChecklistItem")).toBeUndefined();
  });

  it("adds a plain unchecked line and preserves existing text and order", async () => {
    const wrapper = editor();
    const input = wrapper.find('input[placeholder="Add item"]');
    await input.setValue("lunch");
    await input.trigger("keydown", { key: "Enter" });
    expect(wrapper.emitted("update")).toEqual([[{
      description: "- [ ] headphones\n- [x] key fob\n- [ ] lunch", scope: undefined, period_key: undefined,
    }]]);
    expect(wrapper.emitted("addChecklistItem")).toBeUndefined();
  });

  it("makes active checklist text editable inside the open editor", () => {
    const wrapper = editor();
    const inputs = wrapper.findAll<HTMLInputElement>('input[aria-label="Checklist item text"]');
    expect(inputs.map((input) => [input.element.value, input.element.disabled]))
      .toEqual([["headphones", false], ["key fob", false]]);
    expect(wrapper.emitted("update")).toBeUndefined();
  });

  it("preserves prose and other task lines when one line is edited", async () => {
    const wrapper = editor({ description: "Pack before work\n- [ ] headpones\n- [x] key fob\nKeep this note" });
    await wrapper.find('input[aria-label="Checklist item text"]').setValue("headphones");
    expect(wrapper.emitted("update")).toEqual([[{
      description: "Pack before work\n- [ ] headphones\n- [x] key fob\nKeep this note", scope: undefined, period_key: undefined,
    }]]);
    expect(wrapper.emitted("editChecklistItemText")).toBeUndefined();
  });

  it("does not write a description when the text did not change", async () => {
    const wrapper = editor();
    const input = wrapper.find('input[aria-label="Checklist item text"]');
    await input.trigger("pointerdown");
    await input.trigger("pointerup");
    await input.setValue("headphones");
    expect(wrapper.emitted("update")).toBeUndefined();
  });

  it("shows completed task text without editable text inputs", () => {
    const wrapper = editor({ status: QuestStatus.Completed });
    expect(wrapper.find('input[aria-label="Checklist item text"]').exists()).toBe(false);
    expect(wrapper.find(".quest-editor-checklist-items").text()).toContain("headphones");
    expect(wrapper.find(".quest-editor-checklist-items").text()).toContain("key fob");
  });

  it("disables ticks on a closed checklist and emits no write on click", async () => {
    const wrapper = editor({ status: QuestStatus.Completed });
    const checkboxes = wrapper.findAll<HTMLInputElement>('input[type="checkbox"]');
    expect(checkboxes.map((input) => [input.element.checked, input.element.disabled]))
      .toEqual([[false, true], [true, true]]);
    await checkboxes[0].trigger("click");
    expect(wrapper.emitted("update")).toBeUndefined();
  });

  it("has no add or remove controls on a closed checklist", () => {
    const wrapper = editor({ status: QuestStatus.Completed });
    expect(wrapper.find('button[aria-label="Remove item"]').exists()).toBe(false);
    expect(wrapper.find('input[placeholder="Add item"]').exists()).toBe(false);
  });

  it("reads field versions on demand and restores only the selected description", async () => {
    const earlier = baseQuest({ title: "Earlier title", description: "- [ ] lunch", priority: "high" });
    const store = useQuestStore();
    store.quests = [baseQuest({ status: QuestStatus.Completed })];
    store.loaded = true;
    await flushPromises();
    expect(invoke).toHaveBeenCalledTimes(1);
    expect(invoke).toHaveBeenCalledWith("space_status");
    jest.mocked(invoke).mockResolvedValueOnce([]).mockResolvedValueOnce([earlier])
      .mockResolvedValueOnce(baseQuest({ description: earlier.description })).mockResolvedValueOnce([earlier]);
    const wrapper = editor({ status: QuestStatus.Completed });
    expect(wrapper.find('[aria-label="Field history"]').exists()).toBe(false);
    expect(wrapper.find(".quest-editor-checklist-audit").exists()).toBe(false);
    expect(jest.mocked(invoke).mock.calls).toEqual([["space_status"]]);
    const history = wrapper.findAll("button").find((button) => button.text() === "History");
    expect(history).toBeDefined();
    await history!.trigger("click");
    await flushPromises();
    expect(invoke).toHaveBeenNthCalledWith(2, "quest_list_history", { id: "q1", field: "title", spaceId: "1" });
    await wrapper.find('select[aria-label="History field"]').setValue("description");
    await flushPromises();
    expect(invoke).toHaveBeenNthCalledWith(3, "quest_list_history", { id: "q1", field: "description", spaceId: "1" });
    expect(wrapper.findAll('[aria-label="Field history"] pre').map((row) => row.text())).toEqual(["- [ ] lunch"]);
    await wrapper.find('[aria-label="Field history"] li button').trigger("click");
    await flushPromises();
    expect(invoke).toHaveBeenNthCalledWith(4, "quest_update", { id: "q1", input: { description: "- [ ] lunch" }, spaceId: "1" });
    expect(invoke).toHaveBeenNthCalledWith(5, "quest_list_history", { id: "q1", field: "description", spaceId: "1" });
    expect(invoke).toHaveBeenCalledTimes(5);
    await wrapper.find('[aria-label="Field history"] button').trigger("click");
    expect(wrapper.find('[aria-label="Field history"]').exists()).toBe(false);
  });

  it("writes a repeating tick with its day and period key without asking for all days", async () => {
    const wrapper = editor({ repeat_rule: '{"preset":"daily"}', due: "2026-01-02" }, true);
    await wrapper.find('input[type="checkbox"]').setValue(true);
    expect(wrapper.emitted("update")).toEqual([[{
      description: "- [x] headphones\n- [x] key fob", scope: EditScope.Day, period_key: "2026-01-02",
    }]]);
  });
});
