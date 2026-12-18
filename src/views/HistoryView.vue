<script setup lang="ts">
import { computed, watch } from "vue";
import { Deleted, QuestOrder, useQuestStore } from "../stores/quest";
import { useSpaceStore } from "../stores/space";
import QuestList from "../components/QuestsView/QuestList.vue";

const store = useQuestStore();
const spaces = useSpaceStore();
function listQuests() {
  void store.listQuests({
    filter: { deleted: Deleted.Exclude, space_ids: spaces.selectedSpaceId ? [spaces.selectedSpaceId] : [] },
    order_by: QuestOrder.List,
    page: null,
  });
}
watch(() => spaces.selectedSpaceId, listQuests, { immediate: true });
function start() { void store.startQuests(); }
const renderFlags = computed(() => ({
  error: !!store.error,
  loading: store.loading || (!store.loaded && !store.error),
  ready: store.loaded && !store.loading && !store.error,
  empty: store.historyQuests.length === 0,
}));
const renderLists = computed(() => ({ quests: store.historyQuests }));
</script>

<template>
  <div class="flex flex-col gap-3">
    <div v-if="renderFlags.error" class="alert alert-error" role="alert"><span>Cannot read quest history. {{ store.error }}</span><button type="button" class="btn btn-sm" @click="start">Start again</button></div>
    <p v-else-if="renderFlags.loading" class="flex items-center gap-2 text-sm" role="status"><span class="loading loading-spinner loading-sm" />Reading quest history…</p>
    <template v-if="renderFlags.ready">
      <p v-if="renderFlags.empty" class="text-sm opacity-40">No completed or abandoned quests yet.</p>
      <QuestList v-else :quests="renderLists.quests" />
    </template>
  </div>
</template>
