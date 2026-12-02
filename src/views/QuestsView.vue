<script setup lang="ts">
import { computed, watch } from "vue";
import { Deleted, QuestOrder, useQuestStore } from "../stores/quest";
import { useSpaceStore } from "../stores/space";
import QuestList from "../components/QuestsView/QuestList.vue";
import NewQuestForm from "../components/FocusView/NewQuestForm.vue";

const questStore = useQuestStore();

const spaces = useSpaceStore();
watch(() => spaces.selectedSpaceId, () => {
  void questStore.listQuests({
    filter: { deleted: Deleted.Exclude, space_ids: spaces.selectedSpaceId ? [spaces.selectedSpaceId] : [] },
    order_by: QuestOrder.List,
    page: null,
  });
}, { immediate: true });

const activeQuests = computed(() => questStore.activeQuests);
const renderFlags = computed(() => ({ error: !!questStore.error, empty: activeQuests.value.length === 0 }));
</script>

<template>
  <div class="flex flex-col gap-3 pb-24">
    <div v-if="renderFlags.error" class="text-error text-sm">{{ questStore.error }}</div>

    <p v-if="renderFlags.empty" class="text-sm opacity-40">No active quests.</p>
    <QuestList v-else :quests="activeQuests" reorderable />
  </div>

  <NewQuestForm />
</template>
