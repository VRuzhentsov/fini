import {
  parseChecklist,
  serializeChecklist,
  checklistCounts,
} from "../../utils/checklist";

describe("checklist", () => {
  it("round-trips parse/serialize", () => {
    const src = "- [ ] headphones\n- [x] key fob";
    const items = parseChecklist(src);
    expect(items).toEqual([
      { text: "headphones", checked: false },
      { text: "key fob", checked: true },
    ]);
    expect(serializeChecklist(items)).toBe(src);
  });

  it("returns an empty list for null/undefined/empty description", () => {
    expect(parseChecklist(null)).toEqual([]);
    expect(parseChecklist(undefined)).toEqual([]);
    expect(parseChecklist("")).toEqual([]);
  });

  it("ignores non-task-list lines", () => {
    const src = "some prose\n- [ ] headphones\nmore prose";
    expect(parseChecklist(src)).toEqual([{ text: "headphones", checked: false }]);
    expect(serializeChecklist([{ text: "headphones", checked: true }], src))
      .toBe("some prose\n- [x] headphones\nmore prose");
  });

  it("computes done/total counts", () => {
    const src = "- [x] headphones\n- [ ] key fob\n- [x] lunch";
    expect(checklistCounts(src)).toEqual([2, 3]);
  });

  it("computes zero/zero counts for a non-checklist description", () => {
    expect(checklistCounts(null)).toEqual([0, 0]);
  });
});
