<script setup lang="ts">
import { computed, watch } from "vue";
import { Deleted, QuestOrder, useQuestStore } from "../stores/quest";
import { useSpaceStore } from "../stores/space";
import QuestList from "../components/QuestsView/QuestList.vue";

const store = useQuestStore();
const sorted = computed(() => store.historyQuests);

const spaces = useSpaceStore();
watch(() => spaces.selectedSpaceId, () => {
  void store.listQuests({
    filter: { deleted: Deleted.Exclude, space_ids: spaces.selectedSpaceId ? [spaces.selectedSpaceId] : [] },
    order_by: QuestOrder.List,
    page: null,
  });
}, { immediate: true });
const renderFlags = computed(() => ({ error: !!store.error, empty: sorted.value.length === 0 }));
</script>

<template>
  <div class="flex flex-col gap-3">
    <div v-if="renderFlags.error" class="text-error text-sm">{{ store.error }}</div>

    <p v-if="renderFlags.empty" class="text-sm opacity-40">No completed or abandoned quests yet.</p>
    <QuestList v-else :quests="sorted" />
  </div>
</template>
