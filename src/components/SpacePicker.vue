<script setup lang="ts">
import { computed, ref, onMounted, onUnmounted } from "vue";
import { useSpaceStore, SPACE_COLOR_CLASS } from "../stores/space";
import { LoadState, type SpaceStatus } from "../utils/loading";
import { useRoute, useRouter } from "vue-router";

const props = withDefaults(defineProps<{
  modelValue?: string | null;
  allowAll?: boolean;
  allLabel?: string;
  clearLabel?: string;
  testId?: string;
  ariaLabel?: string;
  disabled?: boolean;
  menuPlacement?: "bottom" | "top";
}>(), {
  modelValue: undefined,
  allowAll: true,
  allLabel: "All spaces",
  clearLabel: "Clear space filter",
  testId: undefined,
  ariaLabel: "Switch space",
  disabled: false,
  menuPlacement: "bottom",
});

const emit = defineEmits<{
  "update:modelValue": [value: string | null];
}>();

const spaceStore = useSpaceStore();
const route = useRoute();
const router = useRouter();
const root = ref<HTMLElement | null>(null);
const open = ref(false);
const controlled = computed(() => props.modelValue !== undefined);
const currentSpaceId = computed(() => controlled.value ? props.modelValue ?? null : spaceStore.selectedSpaceId);
const renderFlags = computed(() => ({
  recent: !controlled.value && props.allowAll,
  selected: !!currentSpaceId.value,
  all: props.allowAll,
  menu: open.value,
  error: !!spaceStore.statusError,
  loading: spaceStore.statusLoading,
}));
const renderLists = computed(() => ({ spaces: spaceStore.status }));

function toggleMenu() { open.value = !open.value; }
function readCatalog() { void spaceStore.listStatus(); }
function spaceLabel(space: SpaceStatus): string {
  const name = space.name ?? space.id;
  if (space.state === LoadState.Failed) return `${name} — failed: ${space.error ?? "Cannot read space"}`;
  if (space.state === LoadState.Loading) return `${name} — loading`;
  if (space.state === LoadState.Unloaded) return `${name} — not loaded`;
  return name;
}
function spaceDisabled(space: SpaceStatus): boolean {
  return props.disabled || (controlled.value && space.state !== LoadState.Ready);
}

onMounted(() => { void spaceStore.listStatus(); });

function select(id: string | null) {
  if (id === null && !props.allowAll) return;
  if (controlled.value) {
    emit("update:modelValue", id);
  } else {
    spaceStore.selectSpace(id);
  }
  open.value = false;
}

function receiveClick(e: MouseEvent) {
  if (!root.value?.contains(e.target as Node)) open.value = false;
}
function openDeleted() {
  open.value = false;
  void router.push("/recently-deleted");
}

onMounted(() => window.addEventListener('click', receiveClick));
onUnmounted(() => window.removeEventListener('click', receiveClick));

function selectedLabel(): string {
  if (!controlled.value && route.path === "/recently-deleted") return "Recently deleted";
  if (!currentSpaceId.value) return props.allLabel;
  const space = spaceStore.status.find(s => s.id === currentSpaceId.value);
  return space ? spaceLabel(space) : `${currentSpaceId.value} — unavailable`;
}

function selectedClass(): string {
  return currentSpaceId.value ? (SPACE_COLOR_CLASS[currentSpaceId.value] ?? "") : "";
}

function colorClass(id: string): string {
  return SPACE_COLOR_CLASS[id] ?? "";
}
</script>

<template>
  <div ref="root" class="space-picker dropdown dropdown-end" :class="{ 'dropdown-open': open, 'space-picker--menu-top': menuPlacement === 'top' }">
    <div v-if="renderFlags.selected" class="space-chip" :class="selectedClass()">
      <button
        type="button"
        class="space-chip-open"
        :title="ariaLabel"
        :aria-label="ariaLabel"
        :data-testid="testId"
        :disabled="disabled"
        @click.stop="toggleMenu"
      >
        <span>{{ selectedLabel() }}</span>
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
      </button>
      <span v-if="renderFlags.all" class="space-chip-divider" />
      <button v-if="renderFlags.all" type="button" class="space-chip-clear" :aria-label="clearLabel" :disabled="disabled" @click.stop="select(null)">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg>
      </button>
    </div>
    <button
      v-else
      type="button"
      class="space-picker-all"
      :aria-label="ariaLabel"
      :data-testid="testId"
      :disabled="disabled"
      @click.stop="toggleMenu"
    >
      {{ selectedLabel() }}
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
    </button>
    <ul v-if="renderFlags.menu" class="space-menu" :class="{ 'space-menu--constrained': menuPlacement === 'top' }">
      <li v-if="renderFlags.loading" class="p-2 text-sm" role="status">Reading spaces…</li>
      <li v-if="renderFlags.error" class="p-2 text-sm text-error" role="alert">{{ spaceStore.statusError }}<button type="button" class="btn btn-sm" @click="readCatalog">Start again</button></li>
      <li v-for="space in renderLists.spaces" :key="space.id">
        <button
          type="button"
          class="space-menu-item"
          :class="{ active: currentSpaceId === space.id }"
          :data-space-id="space.id"
          :disabled="spaceDisabled(space)"
          @click="select(space.id)"
        >
          <span class="space-dot" :class="colorClass(space.id)" />
          <span>{{ spaceLabel(space) }}</span>
        </button>
      </li>
      <li v-if="renderFlags.recent"><button type="button" class="space-menu-item" @click="openDeleted">Recently deleted</button></li>
      <li v-if="renderFlags.all" class="space-menu-separator" />
      <li v-if="renderFlags.all">
        <button type="button" class="space-menu-item" :class="{ active: !currentSpaceId }" :disabled="disabled" @click="select(null)">{{ clearLabel }}</button>
      </li>
    </ul>
  </div>
</template>

<style scoped>
.space-picker { position: relative; }

.space-picker-all,
.space-chip {
  display: inline-flex;
  align-items: center;
  min-height: 2rem;
  font-size: 0.875rem;
  font-weight: 600;
  border-radius: 999px;
}

.space-picker-all {
  gap: 0.375rem;
  padding: 0.375rem 0.75rem;
  color: var(--fg-2);
  cursor: pointer;
  background: transparent;
  border: 1px dashed var(--color-border-softer);
}

.space-picker-all:hover { color: var(--fg-1); background: var(--color-base-200); }

.space-chip {
  overflow: hidden;
  border: 0;
  max-width: 100%;
}

.space-chip.space-color-personal,
.space-chip.space-color-work { color: #fff; }
.space-chip.space-color-family { color: #1a1a1a; }
.space-chip.space-color-personal { background: var(--space-color-personal); }
.space-chip.space-color-family { background: var(--space-color-family); }
.space-chip.space-color-work { background: var(--space-color-work); }

.space-chip-open,
.space-chip-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 2rem;
  padding: 0 0.625rem;
  color: inherit;
  cursor: pointer;
  background: transparent;
  border: 0;
}

.space-chip-open {
  gap: 0.25rem;
  min-width: 0;
}

.space-chip-open span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.space-chip-open:hover,
.space-chip-clear:hover { background: rgba(255, 255, 255, 0.18); }
.space-chip.space-color-family .space-chip-open:hover,
.space-chip.space-color-family .space-chip-clear:hover { background: rgba(0, 0, 0, 0.12); }

.space-chip-divider {
  width: 1px;
  height: 1rem;
  background: currentColor;
  opacity: 0.35;
}

svg {
  width: 0.875rem;
  height: 0.875rem;
  fill: none;
  stroke: currentColor;
  stroke-width: 2.4;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.space-menu {
  position: absolute;
  right: 0;
  z-index: 50;
  width: 12rem;
  padding: 0.375rem;
  margin-top: 0.5rem;
  list-style: none;
  background: var(--color-base-100);
  border: 1px solid var(--color-border-soft);
  border-radius: 14px;
  box-shadow: var(--shadow-lg);
}

.space-picker--menu-top .space-menu {
  bottom: 100%;
  margin-top: 0;
  margin-bottom: 0.5rem;
}

.space-menu--constrained {
  max-height: min(16rem, calc(100vh - var(--content-bottom-inset, 10rem) - 2rem));
  overflow-y: auto;
  overscroll-behavior: contain;
}

.space-menu-item {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  width: 100%;
  min-height: 2.5rem;
  padding: 0.625rem 0.75rem;
  color: var(--fg-1);
  font-size: 0.875rem;
  font-weight: 500;
  text-align: left;
  cursor: pointer;
  background: transparent;
  border: 0;
  border-radius: 10px;
}

.space-menu-item:hover,
.space-menu-item.active { background: var(--color-base-200); }

.space-menu-separator {
  height: 1px;
  margin: 0.375rem 0.5rem;
  background: var(--color-border-soft);
}

.space-dot {
  width: 0.875rem;
  height: 0.875rem;
  flex-shrink: 0;
  border-radius: 999px;
  box-shadow: inset 0 0 0 1px rgba(0, 0, 0, 0.05);
}

.space-dot.space-color-personal { background: var(--space-color-personal); }
.space-dot.space-color-family { background: var(--space-color-family); }
.space-dot.space-color-work { background: var(--space-color-work); }
</style>
