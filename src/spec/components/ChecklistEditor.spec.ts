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
