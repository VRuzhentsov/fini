<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { Deleted, QuestOrder, questRowKey, useQuestStore } from "../stores/quest";
import { spaceName, useSpaceStore } from "../stores/space";

const store = useQuestStore();
const spaces = useSpaceStore();
const error = ref<string | null>(null);
const loading = ref(false);
const restoring = ref<string | null>(null);
const errorText = computed(() => error.value ?? store.error);
const renderFlags = computed(() => ({
  error: !!errorText.value,
  loading: loading.value || (!store.deletedLoaded && !errorText.value),
  ready: store.deletedLoaded && !loading.value && !errorText.value,
  empty: store.deletedLoaded && !loading.value && !errorText.value && store.deletedQuests.length === 0,
}));
const renderLists = computed(() => ({ quests: store.deletedQuests }));
let generation = 0;
onUnmounted(() => { generation++; });
watch(() => spaces.selectedSpaceId, listQuests, { immediate: true });
async function listQuests() {
  const request = ++generation;
  restoring.value = null;
  error.value = null;
  loading.value = true;
  try {
    await store.listDeletedQuests({
      filter: { deleted: Deleted.Only, space_ids: spaces.selectedSpaceId ? [spaces.selectedSpaceId] : [] },
      order_by: QuestOrder.List,
      page: null,
    });
  } catch (e) { if (request === generation) error.value = String(e); }
  finally { if (request === generation) loading.value = false; }
}
async function start() {
  const request = ++generation;
  const ids = spaces.selectedSpaceId ? [spaces.selectedSpaceId] : [];
  loading.value = true;
  error.value = null;
  try {
    await spaces.startSpaces(ids);
    if (request === generation) await listQuests();
  } catch (e) {
    if (request === generation) { error.value = String(e); loading.value = false; }
  }
}
async function restoreQuest(id: string) {
  const request = generation;
  restoring.value = id;
  error.value = null;
  try { await store.restoreQuest(id); }
  catch (e) { if (request === generation) error.value = String(e); }
  finally { if (request === generation) restoring.value = null; }
}
</script>

<template>
  <section class="flex flex-col gap-3">
    <h1 class="text-xl font-semibold">Recently deleted</h1>
    <p class="text-sm opacity-60">Quests here are deleted after 30 days.</p>
    <div v-if="renderFlags.error" class="alert alert-error" role="alert"><span>{{ errorText }}</span><button type="button" class="btn btn-sm" :disabled="loading" @click="start">Start again</button></div>
    <p v-if="renderFlags.loading" class="text-sm" role="status">Reading quests…</p>
    <p v-if="renderFlags.empty" class="text-sm opacity-60">No deleted quests.</p>
    <ul v-if="renderFlags.ready" class="flex flex-col gap-2">
      <li v-for="quest in renderLists.quests" :key="questRowKey(quest)" class="flex items-center gap-3 rounded-lg bg-base-200 p-3">
        <span class="min-w-0 flex-1"><span class="block font-medium">{{ quest.title }}</span><small>{{ spaceName(spaces.status, quest.space_id) }}</small></span>
        <button type="button" class="btn btn-sm" :disabled="restoring !== null" @click="restoreQuest(quest.id)">Restore</button>
      </li>
    </ul>
  </section>
</template>
