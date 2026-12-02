export const ChecklistMode = { Draft: "draft", Active: "active", Compact: "compact", Readonly: "readonly" } as const;
export type ChecklistMode = (typeof ChecklistMode)[keyof typeof ChecklistMode];

export interface ChecklistItem {
  text: string;
  checked: boolean;
}

/** Task lines are text, with no stored item ids. */
export function parseChecklist(src: string | null | undefined): ChecklistItem[] {
  if (!src) return [];
  return src.split("\n").flatMap((line) => {
    const match = line.trim().match(/^- \[([ xX])\] (.*)$/);
    return match ? [{ text: match[2], checked: match[1].toLowerCase() === "x" }] : [];
  });
}

export function serializeChecklist(items: ChecklistItem[], source?: string | null): string {
  const lines = items.map((item) => `- [${item.checked ? "x" : " "}] ${item.text}`);
  if (!source) return lines.join("\n");
  let index = 0;
  const text = source.split("\n").flatMap((line) => {
    if (!/^- \[([ xX])\] /.test(line.trim())) return [line];
    const value = lines[index++];
    return value === undefined ? [] : [value];
  });
  return [...text, ...lines.slice(index)].join("\n");
}

export function checklistCounts(src: string | null | undefined): [number, number] {
  const items = parseChecklist(src);
  return [items.filter((item) => item.checked).length, items.length];
}
