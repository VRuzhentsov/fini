<script setup lang="ts">
import { computed, watch } from "vue";
import { LoadState, type StartupStatus } from "./utils/loading";
import IncomingSpaceResolutionDialog from "./components/settings/device/IncomingSpaceResolutionDialog.vue";
import ToastStack from "./components/ToastStack.vue";
import ContextMenu from "./components/ContextMenu.vue";
import SpacePicker from "./components/SpacePicker.vue";
import { useDeviceStore } from "./stores/device.store";
import { useSpaceSyncStore } from "./stores/space-sync.store";
import { useQuestStore } from "./stores/quest";
import { useSpaceStore } from "./stores/space";
import { useNotificationActions } from "./composables/useNotificationActions";

const props = defineProps<{ startup: StartupStatus }>();
const emit = defineEmits<{ start: [] }>();
const available = computed(() => props.startup.state === LoadState.Ready && props.startup.recovery === null && props.startup.error === null);
const renderFlags = computed(() => ({
  available: available.value,
  loading: props.startup.state === LoadState.Loading && props.startup.recovery === null,
}));
const title = computed(() => props.startup.recovery?.title ?? "Fini cannot start");
const message = computed(() => props.startup.recovery?.message ?? props.startup.error ?? "Startup did not complete. Start again to continue.");
function start() { emit("start"); }

useNotificationActions(available);
watch(available, async (ready, _, onCleanup) => {
  if (!ready) return;
  let active = true;
  const deviceStore = useDeviceStore();
  const syncStore = useSpaceSyncStore();
  const questStore = useQuestStore();
  const spaceStore = useSpaceStore();
  onCleanup(() => {
    active = false;
    deviceStore.stop();
    syncStore.stop();
    questStore.$dispose();
    spaceStore.$dispose();
  });
  try {
    await deviceStore.hydrate();
    if (active) void syncStore.start().catch((error) => console.warn("[startup] space sync start failed", error));
  } catch (error) {
    console.warn("[startup] device state read failed", error);
  }
}, { immediate: true });
</script>

<template>
  <main v-if="!renderFlags.available" class="grid min-h-screen place-items-center bg-base-100 p-4">
    <section class="card w-full max-w-xl border border-base-300 bg-base-200 p-6" aria-live="polite">
      <p v-if="renderFlags.loading" class="flex items-center gap-3" role="status"><span class="loading loading-spinner loading-sm" />Loading Fini…</p>
      <template v-else>
        <h1 class="text-xl font-semibold">{{ title }}</h1>
        <p class="my-4 whitespace-pre-wrap" role="alert">{{ message }}</p>
        <button type="button" class="btn btn-primary self-start" @click="start">Start again</button>
      </template>
    </section>
  </main>
  <div v-else class="app-shell">
    <nav class="nav">
      <div class="nav-links">
        <router-link to="/main">Focus</router-link>
        <router-link to="/history">History</router-link>
        <router-link to="/settings">Settings</router-link>
      </div>
      <SpacePicker />
    </nav>
    <main class="content">
      <router-view />
    </main>
    <IncomingSpaceResolutionDialog />
    <ToastStack />
    <ContextMenu />
  </div>
</template>

<style>
:root {
  font-family: Inter, Avenir, Helvetica, Arial, sans-serif;
  font-size: 16px;
  line-height: 24px;
  font-weight: 400;
  --content-bottom-inset: 10rem;
  font-synthesis: none;
  text-rendering: optimizeLegibility;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
}

html, body, #app {
  width: 100%;
  height: 100%;
  margin: 0;
  overflow: hidden;
  color: var(--color-base-content);
  background-color: var(--color-page-bg);
}

*, *::before, *::after {
  box-sizing: border-box;
}
</style>

<style scoped>
.app-shell {
  display: flex;
  flex-direction: column;
  height: 100vh;
  min-height: 0;
  overflow: hidden;
  color: var(--color-base-content);
  background-color: var(--color-page-bg);
  padding-top: env(safe-area-inset-top);
}

.nav {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-shrink: 0;
  padding: 0.75rem 1.5rem;
  border-bottom: 1px solid rgba(128, 128, 128, 0.2);
}

.nav-links {
  display: flex;
  gap: 0.1875rem;
  padding: 0.1875rem;
  background: var(--color-base-200);
  border-radius: 10px;
}

.nav-links a {
  padding: 0.375rem 0.75rem;
  text-decoration: none;
  color: inherit;
  opacity: 0.6;
  font-weight: 500;
  font-size: 0.8125rem;
  border-radius: 8px;
}

.nav-links a.router-link-active {
  opacity: 1;
  background: var(--color-base-100);
  box-shadow: var(--shadow-sm);
}

.content {
  flex: 1;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  width: 100%;
  padding: 1rem 1rem calc(var(--content-bottom-inset) + env(safe-area-inset-bottom));
}

@media (max-width: 640px) {
  .nav { padding: 0.625rem 0.875rem; }
  .content { padding-inline: 0.75rem; }
}
</style>
