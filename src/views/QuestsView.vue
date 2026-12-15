<script setup lang="ts">
import { computed, watch } from "vue";
import { Deleted, QuestOrder, useQuestStore } from "../stores/quest";
import { useSpaceStore } from "../stores/space";
import QuestList from "../components/QuestsView/QuestList.vue";
import NewQuestForm from "../components/FocusView/NewQuestForm.vue";

const questStore = useQuestStore();
const spaces = useSpaceStore();
function listQuests() {
  void questStore.listQuests({
    filter: { deleted: Deleted.Exclude, space_ids: spaces.selectedSpaceId ? [spaces.selectedSpaceId] : [] },
    order_by: QuestOrder.List,
    page: null,
  });
}
watch(() => spaces.selectedSpaceId, listQuests, { immediate: true });
function start() { void questStore.startQuests(); }
const renderFlags = computed(() => ({
  error: !!questStore.error,
  loading: questStore.loading || (!questStore.loaded && !questStore.error),
  ready: questStore.loaded && !questStore.loading && !questStore.error,
  empty: questStore.activeQuests.length === 0,
}));
const renderLists = computed(() => ({ quests: questStore.activeQuests }));
</script>

<template>
  <div class="flex flex-col gap-3 pb-24">
    <div v-if="renderFlags.error" class="alert alert-error" role="alert"><span>Cannot read quests. {{ questStore.error }}</span><button type="button" class="btn btn-sm" @click="start">Start again</button></div>
    <p v-else-if="renderFlags.loading" class="flex items-center gap-2 text-sm" role="status"><span class="loading loading-spinner loading-sm" />Reading quests…</p>
    <template v-if="renderFlags.ready">
      <p v-if="renderFlags.empty" class="text-sm opacity-40">No active quests.</p>
      <QuestList v-else :quests="renderLists.quests" reorderable />
      <NewQuestForm />
    </template>
  </div>
</template>
