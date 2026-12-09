import { mount } from "@vue/test-utils";
import ChecklistEditor from "../../components/ChecklistEditor.vue";
import { ChecklistMode, type ChecklistItem } from "../../utils/checklist";

function items(): ChecklistItem[] {
  return [{ text: "headphones", checked: false }, { text: "key fob", checked: true }];
}

describe("ChecklistEditor task lines (ADR-0014 D8)", () => {
  it("shows each draft item's text in an editable input", () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Draft } });
    expect(wrapper.findAll<HTMLInputElement>('input[aria-label="Checklist item text"]').map((input) => input.element.value))
      .toEqual(["headphones", "key fob"]);
  });

  it("emits the whole list and a checked change without item ids", async () => {
    const source = items();
    const wrapper = mount(ChecklistEditor, { props: { items: source, mode: ChecklistMode.Draft } });
    await wrapper.find<HTMLInputElement>('input[type="checkbox"]').setValue(true);
    const changed = [{ text: "headphones", checked: true }, source[1]];
    expect(wrapper.emitted("update:items")).toEqual([[changed]]);
    expect(wrapper.emitted("change")).toEqual([[changed, true]]);
    expect(source).toEqual(items());
    expect(wrapper.emitted("toggle-item")).toBeUndefined();
  });

  it.each([ChecklistMode.Active, ChecklistMode.Compact])("keeps later ticks when an earlier saved list arrives in %s mode", async (mode) => {
    const source = ["A", "B", "C"].map((text) => ({ text, checked: false }));
    const wrapper = mount(ChecklistEditor, { props: { items: source, mode } });
    const inputs = () => wrapper.findAll<HTMLInputElement>('input[type="checkbox"]');
    await inputs()[0].setValue(true);
    const first = wrapper.emitted("update:items")![0][0] as ChecklistItem[];
    await inputs()[1].setValue(true);
    const second = wrapper.emitted("update:items")![1][0] as ChecklistItem[];

    await wrapper.setProps({ items: first });
    expect(inputs().map((input) => input.element.checked)).toEqual([true, true, false]);
    await inputs()[2].setValue(true);
    const third = wrapper.emitted("update:items")![2][0] as ChecklistItem[];
    expect(third).toEqual(source.map((item) => ({ ...item, checked: true })));
    await wrapper.setProps({ items: second });
    expect(inputs().map((input) => input.element.checked)).toEqual([true, true, true]);
    await wrapper.setProps({ items: third });
    await wrapper.setProps({ items: source });
    expect(inputs().map((input) => input.element.checked)).toEqual([false, false, false]);
    expect(wrapper.emitted("change")).toHaveLength(3);
  });

  it("keeps a rapid check, uncheck, and check until each saved list arrives", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    const input = wrapper.find<HTMLInputElement>('input[type="checkbox"]');
    await input.setValue(true);
    await input.setValue(false);
    await input.setValue(true);
    const changes = wrapper.emitted("update:items")!.map(([list]) => list as ChecklistItem[]);
    for (const list of changes) {
      await wrapper.setProps({ items: list.map((item) => ({ ...item })) });
      expect(input.element.checked).toBe(true);
    }
    await wrapper.setProps({ items: items() });
    expect(input.element.checked).toBe(false);
    expect(wrapper.emitted("change")).toHaveLength(3);
  });

  it("keeps a pending uncheck when the parent repeats the initial saved list", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    const input = wrapper.find<HTMLInputElement>('input[type="checkbox"]');
    await input.setValue(true);
    const first = wrapper.emitted("update:items")![0][0] as ChecklistItem[];
    await input.setValue(false);
    await wrapper.setProps({ items: items() });
    await wrapper.setProps({ items: first });
    expect(input.element.checked).toBe(false);
    const last = wrapper.emitted("update:items")![1][0] as ChecklistItem[];
    await wrapper.setProps({ items: last });
    await wrapper.setProps({ items: first });
    expect(input.element.checked).toBe(true);
  });

  it("accepts a saved list that includes several local changes at once", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    const inputs = wrapper.findAll<HTMLInputElement>('input[type="checkbox"]');
    await inputs[0].setValue(true);
    await inputs[1].setValue(false);
    const saved = wrapper.emitted("update:items")![1][0] as ChecklistItem[];
    await wrapper.setProps({ items: saved });
    await wrapper.setProps({ items: items() });
    expect(inputs.map((input) => input.element.checked)).toEqual([false, true]);
  });

  it("keeps local edits when the parent repeats the unchanged saved list", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    const input = wrapper.find<HTMLInputElement>('input[type="checkbox"]');
    await input.setValue(true);
    await wrapper.setProps({ items: items() });
    expect(input.element.checked).toBe(true);
    const saved = wrapper.emitted("update:items")![0][0] as ChecklistItem[];
    await wrapper.setProps({ items: saved });
    await wrapper.setProps({ items: items() });
    expect(input.element.checked).toBe(false);
  });

  it("accepts a different list from outside the editor and clears pending edits", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    await wrapper.find('input[type="checkbox"]').setValue(true);
    const first = wrapper.emitted("update:items")![0][0] as ChecklistItem[];
    await wrapper.findAll('input[type="checkbox"]')[1].setValue(false);
    await wrapper.setProps({ items: [{ text: "changed outside", checked: false }] });
    expect(wrapper.find<HTMLInputElement>('input[aria-label="Checklist item text"]').element.value).toBe("changed outside");
    expect(wrapper.findAll('input[type="checkbox"]')).toHaveLength(1);
    await wrapper.setProps({ items: first });
    expect(wrapper.findAll<HTMLInputElement>('input[type="checkbox"]').map((input) => input.element.checked))
      .toEqual([true, true]);
    expect(wrapper.emitted("change")).toHaveLength(2);
  });

  it("keeps text, add, and remove edits when earlier saved lists arrive", async () => {
    const source = [{ text: "same", checked: false }, { text: "same", checked: true }];
    const wrapper = mount(ChecklistEditor, { props: { items: source, mode: ChecklistMode.Active } });
    await wrapper.find('input[aria-label="Checklist item text"]').setValue("changed");
    const first = wrapper.emitted("update:items")![0][0] as ChecklistItem[];
    await wrapper.findAll('button[aria-label="Remove item"]')[1].trigger("click");
    const second = wrapper.emitted("update:items")![1][0] as ChecklistItem[];
    const add = wrapper.find('input[placeholder="Add item"]');
    await add.setValue("added");
    await add.trigger("keydown", { key: "Enter" });
    const third = wrapper.emitted("update:items")![2][0] as ChecklistItem[];
    for (const list of [first, second]) {
      await wrapper.setProps({ items: list });
      expect(wrapper.findAll<HTMLInputElement>('input[aria-label="Checklist item text"]').map((input) => input.element.value))
        .toEqual(["changed", "added"]);
    }
    await wrapper.findAll('input[type="checkbox"]')[1].setValue(true);
    const last = [{ text: "changed", checked: false }, { text: "added", checked: true }];
    expect(wrapper.emitted("update:items")![3]).toEqual([last]);
    await wrapper.setProps({ items: third });
    expect(wrapper.findAll<HTMLInputElement>('input[type="checkbox"]').map((input) => input.element.checked))
      .toEqual([false, true]);
    await wrapper.setProps({ items: last });
    await wrapper.setProps({ items: [] });
    expect(wrapper.findAll('input[type="checkbox"]')).toHaveLength(0);
    expect(source).toEqual([{ text: "same", checked: false }, { text: "same", checked: true }]);
  });

  it("adds a plain task line on Enter and retains the preceding order", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Draft } });
    const input = wrapper.find('input[placeholder="Add item"]');
    await input.setValue("lunch");
    await input.trigger("keydown", { key: "Enter" });
    const changed = [...items(), { text: "lunch", checked: false }];
    expect(wrapper.emitted("update:items")).toEqual([[changed]]);
    expect(wrapper.emitted("change")).toEqual([[changed, false]]);
    expect((input.element as HTMLInputElement).value).toBe("");
  });

  it("changes only the edited line in the complete emitted list", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Draft } });
    await wrapper.find('input[aria-label="Checklist item text"]').setValue("over-ear headphones");
    const changed = [{ text: "over-ear headphones", checked: false }, items()[1]];
    expect(wrapper.emitted("update:items")).toEqual([[changed]]);
    expect(wrapper.emitted("change")).toEqual([[changed, false]]);
  });

  it("removes one line and retains the remaining text and checked state", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Draft } });
    await wrapper.find('button[aria-label="Remove item"]').trigger("click");
    expect(wrapper.emitted("update:items")).toEqual([[[items()[1]]]]);
    expect(wrapper.emitted("change")).toEqual([[[items()[1]], false]]);
  });

  it("flushes pending text as one new unchecked line", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: [], mode: ChecklistMode.Draft } });
    await wrapper.find('input[placeholder="Add item"]').setValue("lunch");
    (wrapper.vm as unknown as { flushPendingItem: () => void }).flushPendingItem();
    await wrapper.vm.$nextTick();
    expect(wrapper.emitted("change")).toEqual([[[{ text: "lunch", checked: false }], false]]);
  });

  it("shows active editor text as editable without a hold", () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    expect(wrapper.findAll<HTMLInputElement>('input[aria-label="Checklist item text"]').map((input) => input.element.value))
      .toEqual(["headphones", "key fob"]);
  });

  it("does not emit a change for unchanged active editor text", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    await wrapper.find('input[aria-label="Checklist item text"]').setValue("headphones");
    expect(wrapper.emitted("change")).toBeUndefined();
    expect(wrapper.emitted("update:items")).toBeUndefined();
  });

  it("exposes add and remove controls in the active editor", () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active } });
    expect(wrapper.find('input[placeholder="Add item"]').exists()).toBe(true);
    expect(wrapper.findAll('button[aria-label="Remove item"]')).toHaveLength(2);
  });

  it("has no text edit, add, or remove controls in compact mode", () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Compact } });
    expect(wrapper.find('input[aria-label="Checklist item text"]').exists()).toBe(false);
    expect(wrapper.find('input[placeholder="Add item"]').exists()).toBe(false);
    expect(wrapper.find('button[aria-label="Remove item"]').exists()).toBe(false);
    expect(wrapper.text()).toContain("headphones");
    expect(wrapper.text()).toContain("key fob");
  });

  it("keeps compact text unchanged after a pointer action", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Compact } });
    await wrapper.find("span").trigger("pointerdown");
    await wrapper.find("span").trigger("pointerup");
    expect(wrapper.find('input[aria-label="Checklist item text"]').exists()).toBe(false);
    expect(wrapper.emitted("change")).toBeUndefined();
  });

  it("disables readonly ticks and has no text edit, add, or remove controls", async () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Readonly } });
    expect(wrapper.findAll<HTMLInputElement>('input[type="checkbox"]').map((input) => input.element.disabled))
      .toEqual([true, true]);
    expect(wrapper.find('input[aria-label="Checklist item text"]').exists()).toBe(false);
    expect(wrapper.find('input[placeholder="Add item"]').exists()).toBe(false);
    expect(wrapper.find('button[aria-label="Remove item"]').exists()).toBe(false);
    await wrapper.find('input[type="checkbox"]').trigger("click");
    expect(wrapper.emitted("change")).toBeUndefined();
  });

  it("disables text, tick, add, and remove controls when disabled", () => {
    const wrapper = mount(ChecklistEditor, { props: { items: items(), mode: ChecklistMode.Active, disabled: true } });
    expect(wrapper.findAll<HTMLInputElement>("input").map((input) => input.element.disabled)).toEqual([true, true, true, true, true]);
    expect(wrapper.findAll<HTMLButtonElement>("button").map((button) => button.element.disabled)).toEqual([true, true]);
  });
});
