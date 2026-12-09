import { mount } from "@vue/test-utils";
import QuestsView from "../../views/QuestsView.vue";
import { useQuestStore } from "../../stores/quest";
import { useSpaceStore } from "../../stores/space";
import { Deleted, QuestOrder } from "../../utils/quest";

jest.mock("../../components/QuestsView/QuestList.vue", () => ({
  __esModule: true,
  default: {
    name: "QuestList",
    template: '<div data-testid="quest-list-stub" />',
  },
}));

jest.mock("../../components/FocusView/NewQuestForm.vue", () => ({
  __esModule: true,
  default: {
    name: "NewQuestForm",
    template: '<div data-testid="new-quest-form-stub" />',
  },
}));

jest.mock("../../stores/quest", () => ({
  ...jest.requireActual("../../stores/quest"),
  useQuestStore: jest.fn(),
}));

jest.mock("../../stores/space", () => ({ useSpaceStore: jest.fn() }));

describe("QuestsView quest creation", () => {
  beforeEach(() => {
    (useQuestStore as unknown as jest.Mock).mockReturnValue({
      quests: [],
      activeQuests: [],
      error: null,
      listQuests: jest.fn().mockResolvedValue(undefined),
    });
    (useSpaceStore as unknown as jest.Mock).mockReturnValue({ selectedSpaceId: null });
  });

  it("uses the shared rich quest composer", () => {
    const wrapper = mount(QuestsView, {
      global: {
        stubs: {
          QuestList: true,
          NewQuestForm: { name: "NewQuestForm", template: '<div data-testid="new-quest-form-stub" />' },
        },
      },
    });

    expect(wrapper.find('[data-testid="new-quest-form-stub"]').exists()).toBe(true);
    expect(useQuestStore().listQuests).toHaveBeenCalledWith({
      filter: { deleted: Deleted.Exclude, space_ids: [] }, order_by: QuestOrder.List, page: null,
    });
  });
});
