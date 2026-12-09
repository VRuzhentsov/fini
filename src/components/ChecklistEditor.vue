<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ChecklistMode, type ChecklistItem } from "../utils/checklist";

const props = withDefaults(defineProps<{
  items: ChecklistItem[];
  mode: ChecklistMode;
  disabled?: boolean;
  addItemTestId?: string;
}>(), { disabled: false, addItemTestId: undefined });
const emit = defineEmits<{
  "update:items": [items: ChecklistItem[]];
  change: [items: ChecklistItem[], checked: boolean];
}>();
const newText = ref("");
const draftItems = ref<ChecklistItem[]>([]);
const pendingItems: ChecklistItem[][] = [];
function sameItems(left: ChecklistItem[], right: ChecklistItem[]) {
  return left.length === right.length &&
    left.every((item, index) => item.text === right[index].text && item.checked === right[index].checked);
}
watch(() => props.items, (items, previous) => {
  if (previous && sameItems(previous, items)) return;
  const savedIndex = pendingItems.findIndex((pending) => sameItems(pending, items));
  if (savedIndex >= 0) {
    // A saved list can arrive before the next local edit is saved.
    pendingItems.splice(0, savedIndex + 1);
    if (pendingItems.length > 0) return;
  } else {
    // A different list is a change from outside this editor.
    pendingItems.length = 0;
  }
  draftItems.value = items.map((item) => ({ ...item }));
}, { immediate: true });
const renderFlags = computed(() => ({
  edit: props.mode === ChecklistMode.Draft || props.mode === ChecklistMode.Active,
  readonly: props.mode === ChecklistMode.Readonly,
}));
function updateItems(items: ChecklistItem[], checked = false) {
  draftItems.value = items;
  pendingItems.push(items.map((item) => ({ ...item })));
  emit("update:items", items);
  emit("change", items, checked);
}
function setChecked(index: number, event: Event) {
  const checked = (event.target as HTMLInputElement).checked;
  updateItems(draftItems.value.map((item, i) => i === index ? { ...item, checked } : item), true);
}
function updateText(index: number, event: Event) {
  const text = (event.target as HTMLInputElement).value;
  if (text === draftItems.value[index].text) return;
  updateItems(draftItems.value.map((item, i) => i === index ? { ...item, text } : item));
}
function removeItem(index: number) {
  updateItems(draftItems.value.filter((_, i) => i !== index));
}
function addItem() {
  const text = newText.value.trim();
  if (!text || props.disabled) return;
  updateItems([...draftItems.value, { text, checked: false }]);
  newText.value = "";
}
function receiveKey(event: KeyboardEvent) {
  if (event.key !== "Enter") return;
  event.preventDefault();
  addItem();
}
defineExpose({ flushPendingItem: addItem });
</script>

<template>
  <div class="flex flex-col gap-1">
    <div v-for="(item, index) in draftItems" :key="index" class="flex min-h-9 items-center gap-2">
      <input
        type="checkbox" class="checkbox checkbox-sm checkbox-success" :checked="item.checked"
        :disabled="disabled || renderFlags.readonly" aria-label="Check item" @change="setChecked(index, $event)"
      />
      <input
        v-if="renderFlags.edit" class="input input-ghost input-sm min-w-0 flex-1" :value="item.text"
        :disabled="disabled" aria-label="Checklist item text" @change="updateText(index, $event)"
      />
      <span v-else class="min-w-0 flex-1 text-sm" :class="{ 'line-through opacity-50': item.checked }">{{ item.text }}</span>
      <button
        v-if="renderFlags.edit" type="button" class="btn btn-ghost btn-xs" :disabled="disabled"
        aria-label="Remove item" @click="removeItem(index)"
      >×</button>
    </div>
    <input
      v-if="renderFlags.edit" v-model="newText" class="input input-ghost input-sm w-full" placeholder="Add item"
      :data-testid="addItemTestId" :disabled="disabled" @keydown="receiveKey" @blur="addItem"
    />
  </div>
</template>
