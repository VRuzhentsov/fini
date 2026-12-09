<script setup lang="ts">
import { computed, onUnmounted, watch } from "vue";
import { Deleted, QuestOrder, useQuestStore, type Quest } from "../stores/quest";
import { useSpaceStore } from "../stores/space";
import ActiveQuestPanel from "../components/FocusView/ActiveQuestPanel.vue";
import NewQuestForm from "../components/FocusView/NewQuestForm.vue";
import QuestList from "../components/QuestsView/QuestList.vue";

const store = useQuestStore();
const spaceStore = useSpaceStore();

let focusRefreshTimer: number | null = null;

function listQuests() {
  void store.listQuests({
    filter: { deleted: Deleted.Exclude, space_ids: spaceStore.selectedSpaceId ? [spaceStore.selectedSpaceId] : [] },
    order_by: QuestOrder.List,
    page: null,
  });
}
watch(() => spaceStore.selectedSpaceId, listQuests, { immediate: true });

onUnmounted(() => {
  if (focusRefreshTimer !== null) window.clearTimeout(focusRefreshTimer);
});

function reminderFireAt(quest: Quest): Date | null {
  if (!quest.due) return null;
  const time = quest.due_time || "09:00";
  const fireAt = new Date(`${quest.due}T${time}`);
  return Number.isNaN(fireAt.getTime()) ? null : fireAt;
}

const nextReminderRefreshAt = computed(() => {
  const now = Date.now();
  let next: Date | null = null;
  for (const quest of store.quests) {
    if (quest.status !== "active") continue;
    const fireAt = reminderFireAt(quest);
    if (!fireAt || fireAt.getTime() <= now) continue;
    if (!next || fireAt < next) next = fireAt;
  }
  return next;
});

watch(
  nextReminderRefreshAt,
  (next) => {
    if (focusRefreshTimer !== null) window.clearTimeout(focusRefreshTimer);
    focusRefreshTimer = null;
    if (!next) return;

    const delay = Math.max(0, next.getTime() - Date.now() + 250);
    focusRefreshTimer = window.setTimeout(() => {
      focusRefreshTimer = null;
      listQuests();
    }, Math.min(delay, 2_147_483_647));
  },
  { immediate: true },
);

/** The active quests of the selected space, without the Focus quest. */
const backlog = computed(() =>
  store.activeQuests.filter(
    (q) => q.id !== store.activeQuest?.id && (!spaceStore.selectedSpaceId || q.space_id === spaceStore.selectedSpaceId),
  ),
);

const activeQuest = computed(() => {
  const sid = spaceStore.selectedSpaceId;
  if (!sid || !store.activeQuest) return store.activeQuest;
  return store.activeQuest.space_id === sid ? store.activeQuest : null;
});
const renderFlags = computed(() => ({
  error: !!store.error,
  focus: !!activeQuest.value,
  backlog: backlog.value.length > 0,
}));
</script>

<template>
  <div class="flex flex-col gap-1">
    <div v-if="renderFlags.error" class="text-error text-sm">{{ store.error }}</div>

    <section>
      <ActiveQuestPanel v-if="renderFlags.focus" :quest="activeQuest!" />
      <p v-else class="text-sm opacity-40">No active quest.</p>
    </section>

    <section v-if="renderFlags.backlog">
      <QuestList :quests="backlog" reorderable />
    </section>

    <section>
      <NewQuestForm />
    </section>
  </div>
</template>

<style scoped>
.focus-section {
  min-width: 0;
}
</style>
