<script setup lang="ts">
import { computed, ref, watch } from "vue";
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
  loading: loading.value,
  empty: !loading.value && store.deletedQuests.length === 0,
}));
const renderLists = computed(() => ({ quests: store.deletedQuests }));
watch(() => spaces.selectedSpaceId, listQuests, { immediate: true });
async function listQuests() {
  error.value = null;
  loading.value = true;
  try {
    await store.listDeletedQuests({
      filter: { deleted: Deleted.Only, space_ids: spaces.selectedSpaceId ? [spaces.selectedSpaceId] : [] },
      order_by: QuestOrder.List,
      page: null,
    });
  } catch (e) { error.value = String(e); }
  finally { loading.value = false; }
}
async function restoreQuest(id: string) {
  restoring.value = id;
  error.value = null;
  try { await store.restoreQuest(id); }
  catch (e) { error.value = String(e); }
  finally { restoring.value = null; }
}
</script>

<template>
  <section class="flex flex-col gap-3">
    <h1 class="text-xl font-semibold">Recently deleted</h1>
    <p class="text-sm opacity-60">Quests here are deleted after 30 days.</p>
    <p v-if="renderFlags.error" class="text-error text-sm" role="alert">{{ errorText }}</p>
    <p v-if="renderFlags.loading" class="text-sm" role="status">Reading quests…</p>
    <p v-if="renderFlags.empty" class="text-sm opacity-60">No deleted quests.</p>
    <ul class="flex flex-col gap-2">
      <li v-for="quest in renderLists.quests" :key="questRowKey(quest)" class="flex items-center gap-3 rounded-lg bg-base-200 p-3">
        <span class="min-w-0 flex-1"><span class="block font-medium">{{ quest.title }}</span><small>{{ spaceName(spaces.spaces, quest.space_id) }}</small></span>
        <button type="button" class="btn btn-sm" :disabled="restoring !== null" @click="restoreQuest(quest.id)">Restore</button>
      </li>
    </ul>
  </section>
</template>
