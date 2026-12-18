import { mount } from "@vue/test-utils";
import { nextTick } from "vue";
import ActiveQuestPanel from "../../components/FocusView/ActiveQuestPanel.vue";
import QuestList from "../../components/QuestsView/QuestList.vue";
import QuestListItem from "../../components/QuestsView/QuestListItem.vue";
import { useQuestStore, questRowKey, type Quest } from "../../stores/quest";
import { EditScope, QuestStatus } from "../../utils/quest";
import { LoadState } from "../../utils/loading";

jest.mock("vue-i18n", () => ({ useI18n: () => ({ t: (key: string) => key }) }));
jest.mock("../../stores/quest", () => ({ ...jest.requireActual("../../stores/quest"), useQuestStore: jest.fn() }));
jest.mock("../../stores/space", () => ({
  ...jest.requireActual("../../stores/space"), useSpaceStore: () => ({
    spaces: [{ id: "1", name: "Personal" }],
    status: [{ id: "1", name: "Personal", state: LoadState.Ready, error: null }],
  }),
}));
jest.mock("../../composables/useContextMenu", () => ({ useContextMenu: () => ({ open: jest.fn() }) }));
jest.mock("../../composables/useQuestMenu", () => ({
  useQuestMenu: jest.fn(() => ({ items: { value: [] }, completeMenu: { value: [] } })), hasMissedDays: jest.fn(() => false),
}));
jest.mock("../../composables/useReminderNotifications", () => ({
  useReminderNotifications: () => ({ ensureReminderNotificationsAllowed: jest.fn().mockResolvedValue(true) }),
}));

const questEditorStub = { name: "QuestEditor", props: ["quest", "isRecurring"], template: '<div data-testid="quest-editor-stub" />' };
const recurrenceScopeSheetStub = { name: "RecurrenceScopeSheet", template: '<div data-testid="scope-sheet-stub" />' };
const stubs = { QuestEditor: questEditorStub, RecurrenceScopeSheet: recurrenceScopeSheetStub, ReminderMenu: true };
const DAILY = JSON.stringify({ preset: "daily" });
const ORIGINAL = "- [ ] headpones\n- [x] key fob";
const EDITED = "- [ ] headphones\n- [x] key fob";

function baseQuest(overrides: Partial<Quest> = {}): Quest {
  return {
    id: "q1", space_id: "1", title: "Pack bag", description: ORIGINAL,
    status: QuestStatus.Active, energy: "medium", priority: "medium", due: "2026-01-01", due_time: null,
    repeat_rule: DAILY, completed_at: null, deleted_at: null, order_rank: "a0", focus_enter_count: 0,
    created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z", is_checklist: true, ...overrides,
  };
}
function mockQuestStore() {
  const store = {
    questKey: questRowKey,
    activeQuest: null, updateQuest: jest.fn().mockResolvedValue(undefined), completeOpenDays: jest.fn().mockResolvedValue(undefined),
    setFocus: jest.fn().mockResolvedValue(undefined), deleteQuest: jest.fn().mockResolvedValue(undefined),
  };
  jest.mocked(useQuestStore).mockReturnValue(store as unknown as ReturnType<typeof useQuestStore>);
  return store;
}

describe("repeating checklist description scope (ADR-0014 D8, D9)", () => {
  beforeEach(() => { jest.clearAllMocks(); });

  it("asks for the scope before a list editor writes changed text", async () => {
    const store = mockQuestStore();
    const other = baseQuest({ id: "q2", title: "Other quest", description: "- [ ] milk" });
    const wrapper = mount(QuestList, { props: { quests: [baseQuest(), other] }, global: { stubs } });
    await wrapper.find(".quest-row-surface").trigger("click");
    wrapper.findComponent({ name: "QuestEditor" }).vm.$emit("update", { description: EDITED });
    await nextTick();
    expect(store.updateQuest).not.toHaveBeenCalled();
    expect(wrapper.findComponent({ name: "RecurrenceScopeSheet" }).exists()).toBe(true);
    wrapper.findComponent({ name: "RecurrenceScopeSheet" }).vm.$emit("choose", EditScope.All);
    await nextTick();
    expect(store.updateQuest.mock.calls).toEqual([["q1", { description: EDITED, scope: EditScope.All, period_key: "2026-01-01" }]]);
    expect(other.description).toBe("- [ ] milk");
    expect(wrapper.findComponent({ name: "RecurrenceScopeSheet" }).exists()).toBe(false);
  });

  it("writes an added line only on the chosen day", async () => {
    const store = mockQuestStore();
    const wrapper = mount(QuestList, { props: { quests: [baseQuest()] }, global: { stubs } });
    await wrapper.find(".quest-row-surface").trigger("click");
    const description = `${ORIGINAL}\n- [ ] lunch`;
    wrapper.findComponent({ name: "QuestEditor" }).vm.$emit("update", { description });
    await nextTick();
    expect(store.updateQuest).not.toHaveBeenCalled();
    wrapper.findComponent({ name: "RecurrenceScopeSheet" }).vm.$emit("choose", EditScope.Day);
    await nextTick();
    expect(store.updateQuest.mock.calls).toEqual([["q1", { description, scope: EditScope.Day, period_key: "2026-01-01" }]]);
  });

  it("removes a one-time quest's line without asking for a recurrence scope", async () => {
    const store = mockQuestStore();
    const wrapper = mount(ActiveQuestPanel, { props: { quest: baseQuest({ repeat_rule: null, due: null }) }, global: { stubs } });
    await wrapper.find(".active-quest-title").trigger("click");
    wrapper.findComponent({ name: "QuestEditor" }).vm.$emit("update", { description: "- [ ] headpones" });
    await nextTick();
    expect(wrapper.findComponent({ name: "RecurrenceScopeSheet" }).exists()).toBe(false);
    expect(store.updateQuest.mock.calls).toEqual([["q1", { description: "- [ ] headpones", period_key: undefined }]]);
  });

  it("writes the selected day through the focused editor", async () => {
    const store = mockQuestStore();
    const wrapper = mount(ActiveQuestPanel, { props: { quest: baseQuest() }, global: { stubs } });
    await wrapper.find(".active-quest-title").trigger("click");
    wrapper.findComponent({ name: "QuestEditor" }).vm.$emit("update", { description: EDITED });
    await nextTick();
    expect(store.updateQuest).not.toHaveBeenCalled();
    wrapper.findComponent({ name: "RecurrenceScopeSheet" }).vm.$emit("choose", EditScope.Day);
    await nextTick();
    expect(store.updateQuest.mock.calls).toEqual([["q1", { description: EDITED, scope: EditScope.Day, period_key: "2026-01-01" }]]);
  });

  it("cancels the scope choice when Focus changes to another quest", async () => {
    const store = mockQuestStore();
    const other = baseQuest({ id: "q2", due: "2026-01-03", title: "Different quest", description: "- [ ] milk" });
    const wrapper = mount(ActiveQuestPanel, { props: { quest: baseQuest() }, global: { stubs } });
    await wrapper.find(".active-quest-title").trigger("click");
    wrapper.findComponent({ name: "QuestEditor" }).vm.$emit("update", { description: EDITED });
    await nextTick();
    expect(store.updateQuest).not.toHaveBeenCalled();
    const sheet = wrapper.findComponent({ name: "RecurrenceScopeSheet" });
    await wrapper.setProps({ quest: other });
    expect(wrapper.findComponent({ name: "RecurrenceScopeSheet" }).exists()).toBe(false);
    sheet.vm.$emit("choose", EditScope.Day);
    await nextTick();
    expect(store.updateQuest).not.toHaveBeenCalled();
    expect(other.description).toBe("- [ ] milk");
  });

  it("does not write when a person closes the scope sheet", async () => {
    const store = mockQuestStore();
    const wrapper = mount(QuestList, { props: { quests: [baseQuest()] }, global: { stubs } });
    await wrapper.find(".quest-row-surface").trigger("click");
    wrapper.findComponent({ name: "QuestEditor" }).vm.$emit("update", { description: EDITED });
    await nextTick();
    wrapper.findComponent({ name: "RecurrenceScopeSheet" }).vm.$emit("close");
    await nextTick();
    expect(store.updateQuest).not.toHaveBeenCalled();
    expect(wrapper.findComponent({ name: "RecurrenceScopeSheet" }).exists()).toBe(false);
  });

  it("writes an explicitly day-scoped tick without opening the scope sheet", async () => {
    const store = mockQuestStore();
    const wrapper = mount(ActiveQuestPanel, { props: { quest: baseQuest() }, global: { stubs } });
    await wrapper.find(".active-quest-title").trigger("click");
    wrapper.findComponent({ name: "QuestEditor" }).vm.$emit("update", { description: "- [x] headpones\n- [x] key fob", scope: EditScope.Day });
    await nextTick();
    expect(wrapper.findComponent({ name: "RecurrenceScopeSheet" }).exists()).toBe(false);
    expect(store.updateQuest.mock.calls).toEqual([["q1", {
      description: "- [x] headpones\n- [x] key fob", scope: EditScope.Day, period_key: "2026-01-01",
    }]]);
  });

  it("keeps two closed days as distinct row instances and expansion choices", async () => {
    mockQuestStore();
    const first = baseQuest({ status: QuestStatus.Completed, due: "2026-01-01" });
    const second = baseQuest({ status: QuestStatus.Completed, due: "2026-01-02" });
    const wrapper = mount(QuestList, { props: { quests: [first, second] }, global: { stubs } });
    const rows = wrapper.findAllComponents(QuestListItem);
    expect(rows.map((row) => questRowKey(row.props("quest")))).toEqual(["q1:2026-01-01", "q1:2026-01-02"]);
    expect(rows.map((row) => row.props("expanded"))).toEqual([false, false]);
    rows[0].vm.$emit("toggle");
    await nextTick();
    expect(rows.map((row) => row.props("expanded"))).toEqual([true, false]);
    rows[1].vm.$emit("toggle");
    await nextTick();
    expect(rows.map((row) => row.props("expanded"))).toEqual([false, true]);
    const elements = wrapper.findAll("li.quest-row").map((row) => row.element);
    await wrapper.setProps({ quests: [second, first] });
    const reordered = wrapper.findAllComponents(QuestListItem);
    expect(reordered[0].vm.$.uid).toBe(rows[1].vm.$.uid);
    expect(reordered[1].vm.$.uid).toBe(rows[0].vm.$.uid);
    expect(reordered.map((row) => row.props("expanded"))).toEqual([true, false]);
    expect(wrapper.findAll("li.quest-row").map((row) => row.element)).toEqual([elements[1], elements[0]]);
  });

  it("has no item ticks outside the open list editor", () => {
    const store = mockQuestStore();
    const wrapper = mount(QuestList, { props: { quests: [baseQuest()] }, global: { stubs } });
    expect(wrapper.find(".quest-checklist-badge").text()).toBe("1/2");
    expect(wrapper.find('input[type="checkbox"]').exists()).toBe(false);
    expect(wrapper.findComponent({ name: "QuestEditor" }).exists()).toBe(false);
    expect(store.updateQuest).not.toHaveBeenCalled();
  });

  it("writes a collapsed Focus tick only on the shown day without opening the editor", async () => {
    const store = mockQuestStore();
    const wrapper = mount(ActiveQuestPanel, { props: { quest: baseQuest() }, global: { stubs: { ...stubs, QuestEditor: false } } });
    expect(wrapper.findComponent({ name: "QuestEditor" }).exists()).toBe(false);
    expect(wrapper.findAll('input[type="checkbox"]')).toHaveLength(2);
    expect(wrapper.find(".active-quest-checklist .badge").text()).toBe("1/2");
    await wrapper.find('input[type="checkbox"]').setValue(true);
    expect(store.updateQuest.mock.calls).toEqual([["q1", {
      description: "- [x] headpones\n- [x] key fob", scope: EditScope.Day, period_key: "2026-01-01",
    }]]);
    expect(wrapper.findComponent({ name: "QuestEditor" }).exists()).toBe(false);
    expect(wrapper.findComponent({ name: "RecurrenceScopeSheet" }).exists()).toBe(false);
  });

  it("updates collapsed progress from description data and hides it for prose", async () => {
    const store = mockQuestStore();
    const wrapper = mount(ActiveQuestPanel, { props: { quest: baseQuest({ description: "" }) }, global: { stubs } });
    expect(wrapper.find(".active-quest-checklist .badge").text()).toBe("0/0");
    await wrapper.setProps({ quest: baseQuest({ description: "- [x] headphones\n- [x] key fob\n- [ ] lunch" }) });
    expect(wrapper.find(".active-quest-checklist .badge").text()).toBe("2/3");
    expect(wrapper.findAll('input[type="checkbox"]').map((input) => (input.element as HTMLInputElement).checked)).toEqual([true, true, false]);
    await wrapper.setProps({ quest: baseQuest({ is_checklist: false, description: "Pack before work" }) });
    expect(wrapper.find(".active-quest-checklist").exists()).toBe(false);
    expect(wrapper.find('input[type="checkbox"]').exists()).toBe(false);
    expect(store.updateQuest).not.toHaveBeenCalled();
  });
});
