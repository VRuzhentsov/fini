import { mount } from "@vue/test-utils";
import { reactive } from "vue";
import SpacePicker from "../../components/SpacePicker.vue";
import { useSpaceStore } from "../../stores/space";
import { LoadState, type SpaceStatus } from "../../utils/loading";

const mockRoute = reactive({ path: "/main" });
const mockRouterPush = jest.fn().mockResolvedValue(undefined);
jest.mock("vue-router", () => ({
  useRoute: () => mockRoute,
  useRouter: () => ({ push: mockRouterPush }),
}));

jest.mock("../../stores/space", () => ({
  useSpaceStore: jest.fn(),
  SPACE_COLOR_CLASS: {
    "1": "space-color-personal",
    "2": "space-color-family",
  },
}));

describe("SpacePicker", () => {
  let selectSpace: jest.Mock;
  let listSpaces: jest.Mock;
  let spaceStoreState: {
    selectedSpaceId: string | null;
    spaces: Array<{ id: string; name: string }>;
    selectSpace: jest.Mock;
    listSpaces: jest.Mock;
    status: SpaceStatus[];
    statusLoading: boolean;
    statusError: string | null;
    listStatus: jest.Mock;
  };

  beforeEach(() => {
    mockRoute.path = "/main";
    mockRouterPush.mockClear();
    selectSpace = jest.fn();
    listSpaces = jest.fn().mockResolvedValue(undefined);
    spaceStoreState = reactive({
      selectedSpaceId: null,
      spaces: [
        { id: "1", name: "Personal" },
        { id: "2", name: "Family" },
      ],
      selectSpace,
      listSpaces,
      status: [
        { id: "1", name: "Personal", state: LoadState.Ready, error: null },
        { id: "2", name: "Family", state: LoadState.Ready, error: null },
      ],
      statusLoading: false,
      statusError: null,
      listStatus: jest.fn().mockResolvedValue(undefined),
    });

    (useSpaceStore as unknown as jest.Mock).mockReturnValue(spaceStoreState);
  });

  it("updates the global space filter by default", async () => {
    const wrapper = mount(SpacePicker);

    await wrapper.find(".space-picker-all").trigger("click");
    await wrapper.find('[data-space-id="2"]').trigger("click");

    expect(selectSpace).toHaveBeenCalledWith("2");
  });

  it("emits local updates in controlled mode without mutating the global filter", async () => {
    const wrapper = mount(SpacePicker, {
      props: {
        modelValue: "1",
        allowAll: false,
      },
    });

    await wrapper.find(".space-chip-open").trigger("click");
    await wrapper.find('[data-space-id="2"]').trigger("click");

    expect(wrapper.emitted("update:modelValue")).toEqual([["2"]]);
    expect(selectSpace).not.toHaveBeenCalled();
    expect(wrapper.find(".space-chip-clear").exists()).toBe(false);
  });

  it("marks all picker controls as non-submit buttons", async () => {
    const wrapper = mount(SpacePicker, {
      props: {
        modelValue: "1",
        allowAll: true,
      },
    });

    await wrapper.find(".space-chip-open").trigger("click");

    expect(wrapper.find(".space-chip-open").attributes("type")).toBe("button");
    expect(wrapper.find(".space-chip-clear").attributes("type")).toBe("button");
    expect(wrapper.find('[data-space-id="2"]').attributes("type")).toBe("button");
    expect(wrapper.findAll(".space-menu-item")[2].attributes("type")).toBe("button");

    const allWrapper = mount(SpacePicker);
    expect(allWrapper.find(".space-picker-all").attributes("type")).toBe("button");
  });

  it("can place the menu above the trigger", async () => {
    const wrapper = mount(SpacePicker, {
      props: {
        menuPlacement: "top",
      },
    });

    await wrapper.find(".space-picker-all").trigger("click");

    expect(wrapper.find(".space-picker").classes()).toContain("space-picker--menu-top");
    expect(wrapper.find(".space-menu").exists()).toBe(true);
    expect(wrapper.find(".space-menu").classes()).toContain("space-menu--constrained");
  });
});
