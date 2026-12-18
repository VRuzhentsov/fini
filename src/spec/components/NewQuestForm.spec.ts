import { mount } from "@vue/test-utils";
import { nextTick, reactive } from "vue";
import NewQuestForm from "../../components/FocusView/NewQuestForm.vue";
import { useQuestStore, type Quest } from "../../stores/quest";
import { useSpaceStore } from "../../stores/space";
import { LoadState, type SpaceStatus } from "../../utils/loading";

jest.mock("vue-router", () => ({
  useRoute: () => ({ path: "/main" }),
  useRouter: () => ({ push: jest.fn().mockResolvedValue(undefined) }),
}));

jest.mock("../../stores/quest", () => ({
  useQuestStore: jest.fn(),
}));

jest.mock("../../stores/space", () => ({
  useSpaceStore: jest.fn(),
  SPACE_COLOR_CLASS: {
    "1": "space-color-personal",
    "2": "space-color-family",
  },
}));

jest.mock("../../composables/useReminderNotifications", () => ({
  useReminderNotifications: () => ({
    ensureReminderNotificationsAllowed: jest.fn().mockResolvedValue(true),
  }),
}));

const reminderPayload = {
  due: "2099-06-15",
  due_time: "14:30",
  repeat_rule: null,
};

async function chooseSpace(wrapper: ReturnType<typeof mount>, spaceId: string) {
  await wrapper.find('[data-testid="new-quest-space"]').trigger("click");
  await wrapper.find(`[data-space-id="${spaceId}"]`).trigger("click");
}

async function addChecklistDraftItem(wrapper: ReturnType<typeof mount>, text: string) {
  const input = wrapper.find('[data-testid="new-quest-checklist-item-input"]');
  await input.setValue(text);
  await input.trigger("keydown", { key: "Enter" });
}

// The mocked stores of each test, for all the `describe` blocks below.
let createQuest: jest.Mock;
let listSpaces: jest.Mock;
let spaceStoreState: {
  selectedSpaceId: string | null;
  spaces: Array<{ id: string; name: string }>;
  listSpaces: jest.Mock;
  status: SpaceStatus[];
  statusLoading: boolean;
  statusError: string | null;
  listStatus: jest.Mock;
  spaceReady: (id: string) => boolean;
};

beforeEach(() => {
  createQuest = jest.fn().mockResolvedValue({
    id: "quest-1",
    space_id: "1",
    title: "Created quest",
    description: null,
    status: "active",
    energy: "medium",
    priority: "medium",
    due: null,
    due_time: null,
    repeat_rule: null,
    completed_at: null,
    deleted_at: null,
    is_checklist: false,
    order_rank: "a0",
    focus_enter_count: 0,
    created_at: "",
    updated_at: "",
  } satisfies Quest);
  listSpaces = jest.fn().mockResolvedValue(undefined);
  spaceStoreState = reactive({
    selectedSpaceId: null,
    spaces: [
      { id: "1", name: "Personal" },
      { id: "2", name: "Family" },
    ],
    listSpaces,
    status: [
      { id: "1", name: "Personal", state: LoadState.Ready, error: null },
      { id: "2", name: "Family", state: LoadState.Ready, error: null },
    ],
    statusLoading: false,
    statusError: null,
    listStatus: jest.fn().mockResolvedValue(undefined),
    spaceReady: (id: string) => !spaceStoreState.statusLoading && !spaceStoreState.statusError &&
      spaceStoreState.status.some((space) => space.id === id && space.state === LoadState.Ready),
  });

  (useQuestStore as unknown as jest.Mock).mockReturnValue({
    createQuest,
    loaded: true,
    loading: false,
    error: null,
  });
  (useSpaceStore as unknown as jest.Mock).mockReturnValue(spaceStoreState);
});

describe("NewQuestForm", () => {
  it("renders as the persistent bottom composer surface", () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    expect(wrapper.find(".chat-composer-bar").exists()).toBe(true);
  });

  it("uses a single-line title input for quest creation", () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    const titleInput = wrapper.find('[data-testid="chat-input"]');

    expect(titleInput.element.tagName).toBe("INPUT");
    expect(titleInput.attributes("type")).toBe("text");
    expect(wrapper.find('[data-testid="chat-input"] textarea').exists()).toBe(false);
  });

  it("opens the bottom composer space menu upward", () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    expect(wrapper.findComponent({ name: "SpacePicker" }).props("menuPlacement")).toBe("top");
  });

  it("creates a quest when Enter is pressed in the title input", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Submit from keyboard");
    await wrapper.find('[data-testid="chat-input"]').trigger("keydown", { key: "Enter" });

    expect(createQuest).toHaveBeenCalledWith({
      title: "Submit from keyboard",
      description: null,
      energy: "medium",
      priority: "medium",
      is_checklist: false,
      space_id: "1",
      due: null,
      due_time: null,
      repeat_rule: null,
    });
  });

  it("starts collapsed and expands metadata without losing the title draft", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Capture fast quest");

    expect(wrapper.find('[data-testid="new-quest-description"]').exists()).toBe(false);
    expect(wrapper.find('[data-testid="new-quest-focus-toggle"]').exists()).toBe(false);
    expect(wrapper.find('[data-testid="new-quest-keep-adding"]').exists()).toBe(false);

    await wrapper.find('[data-testid="new-quest-expand"]').trigger("click");

    expect(wrapper.find('[data-testid="new-quest-description"]').exists()).toBe(true);
    expect(wrapper.find('[data-testid="new-quest-expand"]').attributes("aria-expanded")).toBe("true");
    expect(wrapper.find('[data-testid="new-quest-expand"]').text()).toContain("Less");
    expect(wrapper.find('[data-testid="new-quest-focus-toggle"]').exists()).toBe(false);
    expect(wrapper.find('[data-testid="new-quest-keep-adding"]').exists()).toBe(false);
    expect((wrapper.find('[data-testid="chat-input"]').element as HTMLInputElement).value).toBe("Capture fast quest");
  });

  it("uses accessible energy and priority mini-buttons, always visible, to create a quest", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Plan focused work");

    // Always visible in the footer, even while the composer is still collapsed.
    const energy = wrapper.find('[data-testid="new-quest-energy"]');
    const priority = wrapper.find('[data-testid="new-quest-priority"]');
    expect(energy.attributes("aria-label")).toBe("Quest energy: Medium");
    expect(priority.attributes("aria-label")).toBe("Quest priority: Medium");

    await energy.trigger("pointerdown");
    await energy.trigger("pointerup");
    await priority.trigger("pointerdown");
    await priority.trigger("pointerup");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledWith(expect.objectContaining({
      energy: "large",
      priority: "high",
    }));
  });

  it("creates a quest with explicit space, description, and reminder draft fields", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: {
            template: '<button data-testid="stub-reminder-save" @click="$emit(\'save\', payload)">save reminder</button>',
            props: ["quest"],
            emits: ["save", "close"],
            data: () => ({ payload: reminderPayload }),
          },
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Plan the rich composer");
    await wrapper.find('[data-testid="new-quest-expand"]').trigger("click");
    await wrapper.find('[data-testid="new-quest-description"]').setValue("Capture the extra notes here.");
    await chooseSpace(wrapper, "2");
    await wrapper.find('[data-testid="new-quest-reminder"]').trigger("click");
    await wrapper.find('[data-testid="stub-reminder-save"]').trigger("click");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledWith({
      title: "Plan the rich composer",
      description: "Capture the extra notes here.",
      energy: "medium",
      priority: "medium",
      is_checklist: false,
      space_id: "2",
      due: "2099-06-15",
      due_time: "14:30",
      repeat_rule: null,
    });
  });
});

describe("NewQuestForm checklist draft", () => {
  it("shows a checkbox row for each item as it's added, before the quest is created", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="new-quest-checklist-toggle"]').trigger("click");
    await addChecklistDraftItem(wrapper, "headphones");
    await addChecklistDraftItem(wrapper, "key fob");

    const rows = wrapper.findAll('[data-testid="new-quest-checklist"] > div');
    expect(rows).toHaveLength(2);
    expect(wrapper.findAll('[data-testid="new-quest-checklist"] input[type="checkbox"]')).toHaveLength(2);
    expect(wrapper.find('[data-testid="new-quest-checklist-item-input"]').exists()).toBe(true);
    expect(createQuest).not.toHaveBeenCalled();
    const itemValues = wrapper
      .findAll('[data-testid="new-quest-checklist"] input[aria-label="Checklist item text"]')
      .map((input) => (input.element as HTMLInputElement).value);
    expect(itemValues).toEqual(["headphones", "key fob"]);
  });

  it("checking an item while composing shows it as checked before submit", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="new-quest-checklist-toggle"]').trigger("click");
    await addChecklistDraftItem(wrapper, "headphones");

    const checkbox = wrapper.find<HTMLInputElement>('[data-testid="new-quest-checklist"] input[type="checkbox"]');
    await checkbox.setValue(true);

    expect(checkbox.element.checked).toBe(true);
    expect(createQuest).not.toHaveBeenCalled();
    const itemInput = wrapper.find<HTMLInputElement>(
      '[data-testid="new-quest-checklist"] input[aria-label="Checklist item text"]',
    );
    expect(itemInput.element.value).toBe("headphones");
  });

  it("submits composed checklist items, including their checked state and one left in the input", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Go to office");
    await wrapper.find('[data-testid="new-quest-checklist-toggle"]').trigger("click");
    await addChecklistDraftItem(wrapper, "headphones");
    await wrapper.find('[data-testid="new-quest-checklist"] input[type="checkbox"]').setValue(true);
    // Left in the input, not confirmed with Enter — must still be captured on submit.
    await wrapper.find('[data-testid="new-quest-checklist-item-input"]').setValue("lunch");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledTimes(1);
    expect(createQuest).toHaveBeenCalledWith({
      title: "Go to office", is_checklist: true, description: "- [x] headphones\n- [ ] lunch",
      space_id: "1", energy: "medium", priority: "medium", due: null, due_time: null, repeat_rule: null,
    });
  });

  it("preserves checklist mode for an empty checklist draft", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Pack later");
    await wrapper.find('[data-testid="new-quest-checklist-toggle"]').trigger("click");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledWith(expect.objectContaining({
      title: "Pack later",
      description: null,
      is_checklist: true,
    }));
  });
});

describe("NewQuestForm drafts and submit", () => {
  it("allows non-empty metadata drafts to collapse", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="new-quest-expand"]').trigger("click");
    await wrapper.find('[data-testid="new-quest-description"]').setValue("Keep this hidden while collapsed");

    await wrapper.find('[data-testid="new-quest-expand"]').trigger("click");

    expect(wrapper.find('[data-testid="new-quest-description"]').exists()).toBe(false);
    expect(wrapper.find('[data-testid="new-quest-expand"]').text()).toContain("More");
    expect(wrapper.find('[data-testid="new-quest-expand"]').attributes("aria-expanded")).toBe("false");

    await wrapper.find('[data-testid="new-quest-expand"]').trigger("click");

    expect((wrapper.find('[data-testid="new-quest-description"]').element as HTMLTextAreaElement).value).toBe(
      "Keep this hidden while collapsed",
    );
  });

  it("drops reminder time when no due date is selected", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: {
            template: '<button data-testid="stub-reminder-save" @click="$emit(\'save\', payload)">save reminder</button>',
            props: ["quest"],
            emits: ["save", "close"],
            data: () => ({ payload: { due: null, due_time: "14:30", repeat_rule: null } }),
          },
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Do not keep invisible reminder time");
    await wrapper.find('[data-testid="new-quest-reminder"]').trigger("click");
    await wrapper.find('[data-testid="stub-reminder-save"]').trigger("click");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledWith({
      title: "Do not keep invisible reminder time",
      description: null,
      energy: "medium",
      priority: "medium",
      is_checklist: false,
      space_id: "1",
      due: null,
      due_time: null,
      repeat_rule: null,
    });
  });

  it("does not create a quest without a title", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find("form").trigger("submit");

    expect(createQuest).not.toHaveBeenCalled();
  });

  it("prevents duplicate creates while submit is pending", async () => {
    let resolveCreate: () => void = () => {};
    createQuest.mockReturnValue(new Promise<void>((resolve) => {
      resolveCreate = resolve;
    }));
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Avoid duplicates");
    await wrapper.find("form").trigger("submit");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledTimes(1);
    expect(wrapper.find('[data-testid="chat-submit"]').attributes("disabled")).toBeDefined();

    resolveCreate();
    await nextTick();
  });

  it("disables reminder controls while submit is pending", async () => {
    let resolveCreate: () => void = () => {};
    createQuest.mockReturnValue(new Promise<void>((resolve) => {
      resolveCreate = resolve;
    }));
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: {
            template: '<button data-testid="stub-reminder-save" @click="$emit(\'save\', payload)">save reminder</button>',
            props: ["quest"],
            emits: ["save", "close"],
            data: () => ({ payload: reminderPayload }),
          },
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Keep reminder stable");
    await wrapper.find('[data-testid="new-quest-reminder"]').trigger("click");
    await wrapper.find('[data-testid="stub-reminder-save"]').trigger("click");
    await wrapper.find("form").trigger("submit");
    await nextTick();

    expect(wrapper.find('[data-testid="new-quest-reminder"]').attributes("disabled")).toBeDefined();
    expect(wrapper.find('[data-testid="new-quest-clear-reminder"]').attributes("disabled")).toBeDefined();

    await wrapper.find('[data-testid="new-quest-reminder"]').trigger("click");

    expect(wrapper.find('[data-testid="stub-reminder-save"]').exists()).toBe(false);

    resolveCreate();
    await nextTick();
  });

  it("keeps an empty draft space aligned with the active filter", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    spaceStoreState.selectedSpaceId = "2";
    await nextTick();
    await wrapper.find('[data-testid="chat-input"]').setValue("Create in filtered space");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledWith({
      title: "Create in filtered space",
      description: null,
      energy: "medium",
      priority: "medium",
      is_checklist: false,
      space_id: "2",
      due: null,
      due_time: null,
      repeat_rule: null,
    });
  });

  it("resyncs draft space after skipped filter changes when the draft becomes empty", async () => {
    const wrapper = mount(NewQuestForm, {
      global: {
        stubs: {
          ReminderMenu: true,
        },
      },
    });

    await wrapper.find('[data-testid="chat-input"]').setValue("Started in Personal");
    spaceStoreState.selectedSpaceId = "2";
    await nextTick();
    await wrapper.find('[data-testid="chat-input"]').setValue("");
    await nextTick();
    await wrapper.find('[data-testid="chat-input"]').setValue("Create in refreshed filter");
    await wrapper.find("form").trigger("submit");

    expect(createQuest).toHaveBeenCalledWith({
      title: "Create in refreshed filter",
      description: null,
      energy: "medium",
      priority: "medium",
      is_checklist: false,
      space_id: "2",
      due: null,
      due_time: null,
      repeat_rule: null,
    });
  });
});
