<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useQuestStore, type Quest, type UpdateQuestInput } from "../stores/quest";

const props = defineProps<{ quest: Quest }>();
const emit = defineEmits<{ close: [] }>();
const store = useQuestStore();
const fields = [
  { key: "title", label: "Title" },
  { key: "description", label: "Description" },
  { key: "energy", label: "Energy" },
  { key: "priority", label: "Priority" },
  { key: "due", label: "Date" },
  { key: "due_time", label: "Time" },
  { key: "repeat_rule", label: "Repeat" },
  { key: "status", label: "Status" },
] as const;
type Field = (typeof fields)[number]["key"];
const field = ref<Field>(fields[0].key);
const values = ref<Quest[]>([]);
const loading = ref(false);
const error = ref<string | null>(null);
let generation = 0;
const renderFlags = computed(() => ({
  loading: loading.value,
  error: !!error.value,
  empty: !loading.value && !error.value && values.value.length === 0,
}));
const renderLists = computed(() => ({ values: values.value, fields }));
watch([() => props.quest.id, field], listHistory, { immediate: true });
async function listHistory() {
  const read = ++generation;
  loading.value = true;
  error.value = null;
  values.value = [];
  try {
    const rows = await store.listQuestHistory(props.quest.id, field.value);
    if (read === generation) values.value = rows;
  } catch (e) {
    if (read === generation) error.value = String(e);
  } finally {
    if (read === generation) loading.value = false;
  }
}
function fieldText(quest: Quest): string {
  return quest[field.value] ?? "No value";
}
async function updateField(value: Quest) {
  const id = props.quest.id;
  const key = field.value;
  loading.value = true;
  error.value = null;
  try {
    await store.updateQuest(id, { [key]: value[key] } as UpdateQuestInput);
    await listHistory();
  } catch (e) {
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}
function closeHistory() { emit("close"); }
</script>

<template>
  <section class="rounded-lg bg-base-200 p-3" aria-label="Field history" @click.stop>
    <div class="mb-2 flex items-center gap-2">
      <h3 class="flex-1 text-sm font-semibold">History</h3>
      <select v-model="field" class="select select-bordered select-sm" aria-label="History field" :disabled="loading">
        <option v-for="entry in renderLists.fields" :key="entry.key" :value="entry.key">{{ entry.label }}</option>
      </select>
      <button type="button" class="btn btn-ghost btn-sm" @click="closeHistory">Close</button>
    </div>
    <p class="mb-2 text-xs opacity-60">Restore writes the selected field value as a new edit.</p>
    <p v-if="renderFlags.loading" class="text-sm" role="status">Reading history…</p>
    <p v-if="renderFlags.error" class="text-error text-sm" role="alert">{{ error }}</p>
    <p v-if="renderFlags.empty" class="text-sm opacity-60">No earlier values.</p>
    <ul class="flex max-h-64 flex-col gap-2 overflow-auto">
      <li v-for="(value, index) in renderLists.values" :key="index" class="flex items-start gap-2 rounded bg-base-100 p-2">
        <pre class="min-w-0 flex-1 whitespace-pre-wrap break-words text-xs">{{ fieldText(value) }}</pre>
        <button type="button" class="btn btn-sm" :disabled="loading" @click="updateField(value)">Restore</button>
      </li>
    </ul>
  </section>
</template>
