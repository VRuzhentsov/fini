<script setup lang="ts">
import { computed } from "vue";
import type { SyncQueueSummary } from "../../../stores/space-sync.store";
import { relativeTime } from "../../../utils/timestamp";

const props = defineProps<{
  summary: SyncQueueSummary | null;
  peerName: string;
  anyChannelConnected: boolean;
}>();
const renderFlags = computed(() => ({
  detail: !!detail.value,
}));
const title = computed(() => {
  if (props.summary?.other_version) return `${props.peerName} cannot sync: it uses a different version of Fini`;
  if (!props.summary) return "Reading sync status…";
  return props.summary.synced ? "Everything synced" : "Changes waiting";
});
const detail = computed(() => {
  if (props.summary?.other_version) return props.summary.other_version;
  if (props.summary?.synced) {
    return props.summary.last_synced_at ? `Last sync with ${props.peerName} ${relativeTime(props.summary.last_synced_at)}` : "";
  }
  return props.anyChannelConnected ? "Sending now" : `Nothing can reach ${props.peerName} until a channel connects`;
});
const dotClass = computed(() => {
  if (props.summary?.other_version) return "bg-warning";
  if (props.summary?.synced) return "bg-success";
  return props.anyChannelConnected ? "bg-warning" : "bg-[var(--fg-5)]";
});
</script>

<template>
  <section class="rounded-xl bg-base-200 p-3" data-testid="sync-queue-section" aria-live="polite">
    <h2 class="mb-2 text-sm font-semibold uppercase tracking-wide opacity-70">Sync queue</h2>
    <div class="flex items-center gap-2.5 rounded-lg bg-base-100 px-2 py-2.5">
      <span class="size-2.5 shrink-0 rounded-full" :class="dotClass" />
      <span class="min-w-0 flex-1 text-sm font-medium">
        {{ title }}
        <small v-if="renderFlags.detail" class="mt-0.5 block text-[11px] font-normal text-[var(--fg-3)]">{{ detail }}</small>
      </span>
    </div>
  </section>
</template>
