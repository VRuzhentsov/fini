<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { CheckCircleIcon } from "@heroicons/vue/24/outline";
import { isRepeating, useQuestStore, type Quest, type UpdateQuestInput } from "../../stores/quest";
import { EditScope } from "../../utils/quest";
import { localDateStr } from "../../utils/date";
import { useSpaceStore, spaceName as catalogSpaceName, SPACE_COLOR_CLASS } from "../../stores/space";
import { useContextMenu } from "../../composables/useContextMenu";
import { hasMissedDays, useQuestMenu } from "../../composables/useQuestMenu";
import { useReminderNotifications } from "../../composables/useReminderNotifications";
import { ChecklistMode, checklistCounts, parseChecklist, serializeChecklist, type ChecklistItem } from "../../utils/checklist";
import ChecklistEditor from "../ChecklistEditor.vue";
import QuestEditor from "../QuestEditor.vue";
import QuestMetadataButton from "../QuestMetadataButton.vue";
import ReminderMenu from "../QuestsView/ReminderMenu.vue";
import RecurrenceScopeSheet from "../QuestsView/RecurrenceScopeSheet.vue";

const props = defineProps<{ quest: Quest }>();
const store = useQuestStore();
const spaceStore = useSpaceStore();
const contextMenu = useContextMenu();
const questMenu = useQuestMenu(() => props.quest);
const { ensureReminderNotificationsAllowed } = useReminderNotifications();
const expanded = ref(false);
const reminderOpen = ref(false);
const HOLD_MS = 900;
const MENU_HOLD_MS = 700;
let holdTimer: number | null = null;
let menuHoldTimer: number | null = null;
let completeHoldTimer: number | null = null;
/** Set when a hold on Complete opened its menu, so the click that ends the hold completes nothing. */
let completeHoldOpenedMenu = false;

const renderFlags = computed(() => ({
  checklist: props.quest.is_checklist,
  editor: expanded.value,
  energy: props.quest.energy !== "medium",
  priority: props.quest.priority !== "medium",
  reminder: reminderOpen.value,
  scope: !!pendingScopeAction.value,
  // ADR-0012 D7: holding Complete on a repeating quest opens its menu.
  completeHoldMenu: isRepeating(props.quest),
  // One tap closes every open day through today; shown only when a day before today is open.
  completeOpenDaysButton:
    hasMissedDays(props.quest) && (props.quest.due ?? "") < localDateStr(new Date()),
}));
const checklistProgress = computed(() => checklistCounts(props.quest.description).join("/"));
const checklistItems = computed(() => parseChecklist(props.quest.description));

const pendingScopeAction = ref<{ quest: Quest; patch: UpdateQuestInput } | null>(null);
const editor = ref<InstanceType<typeof QuestEditor> | null>(null);

watch(() => store.questKey(props.quest), () => {
  pendingScopeAction.value = null;
  reminderOpen.value = false;
});

function closeScope() {
  pendingScopeAction.value = null;
  editor.value?.restoreDescription();
}

function closeEditor() {
  closeScope();
  expanded.value = false;
}

async function updateQuest(patch: UpdateQuestInput) {
  const quest = props.quest;
  if (isRepeating(quest) && patch.description !== undefined && !patch.scope) {
    pendingScopeAction.value = { quest, patch };
    return;
  }
  await store.updateQuest(quest.id, { ...patch, period_key: isRepeating(quest) ? quest.due ?? undefined : undefined });
}

async function updateChecklist(items: ChecklistItem[], checked: boolean) {
  if (!checked) return;
  const recurring = isRepeating(props.quest);
  if (recurring && !props.quest.due) return;
  await updateQuest({
    description: serializeChecklist(items, props.quest.description) || null,
    scope: recurring ? EditScope.Day : undefined,
  });
}

async function onScopeChosen(scope: EditScope) {
  const action = pendingScopeAction.value;
  pendingScopeAction.value = null;
  if (!action) return;
  await store.updateQuest(action.quest.id, { ...action.patch, scope, period_key: action.quest.due ?? undefined });
}

function onContextMenu(e: MouseEvent) {
  contextMenu.open(e, questMenu.items.value);
}

/** The menu of the Complete button (ADR-0012 D7). */
function openCompleteMenu(e: MouseEvent) {
  if (!renderFlags.value.completeHoldMenu) return;
  contextMenu.open(e, questMenu.completeMenu.value);
}

function startCompleteHold(event: PointerEvent) {
  completeHoldOpenedMenu = false;
  if (!renderFlags.value.completeHoldMenu) return;
  completeHoldTimer = window.setTimeout(() => {
    completeHoldTimer = null;
    completeHoldOpenedMenu = true;
    openCompleteMenu(event as unknown as MouseEvent);
  }, MENU_HOLD_MS);
}

function endCompleteHold() {
  if (completeHoldTimer === null) return;
  window.clearTimeout(completeHoldTimer);
  completeHoldTimer = null;
}

function onCompleteClick() {
  if (completeHoldOpenedMenu) {
    completeHoldOpenedMenu = false;
    return;
  }
  void completeQuest();
}

function spaceName(): string {
  return catalogSpaceName(spaceStore.status, props.quest.space_id);
}

function spaceCss(): string {
  return SPACE_COLOR_CLASS[props.quest.space_id] ?? "";
}

function startHold(event: PointerEvent) {
  const button = event.currentTarget as HTMLButtonElement;
  button.setPointerCapture(event.pointerId);
  button.classList.remove("released", "done");
  button.classList.add("active");
  holdTimer = window.setTimeout(() => {
    holdTimer = null;
    button.classList.remove("active");
    button.classList.add("done");
    void abandonQuest();
    window.setTimeout(() => button.classList.remove("done"), 700);
  }, HOLD_MS);
}

function endHold(event: PointerEvent) {
  const button = event.currentTarget as HTMLButtonElement;
  if (holdTimer === null) return;
  window.clearTimeout(holdTimer);
  holdTimer = null;
  button.classList.remove("active");
  button.classList.add("released");
  window.setTimeout(() => button.classList.remove("released"), 220);
}

function startMenuHold(event: PointerEvent) {
  const button = event.currentTarget as HTMLButtonElement;
  button.setPointerCapture(event.pointerId);
  button.classList.remove("released", "done");
  button.classList.add("active");
  menuHoldTimer = window.setTimeout(() => {
    menuHoldTimer = null;
    button.classList.remove("active");
    button.classList.add("done");
    onContextMenu(event as unknown as MouseEvent);
    window.setTimeout(() => button.classList.remove("done"), 700);
  }, MENU_HOLD_MS);
}

function endMenuHold(event: PointerEvent) {
  const button = event.currentTarget as HTMLButtonElement;
  if (menuHoldTimer === null) return;
  window.clearTimeout(menuHoldTimer);
  menuHoldTimer = null;
  button.classList.remove("active");
  button.classList.add("released");
  window.setTimeout(() => button.classList.remove("released"), 220);
}

async function completeQuest() {
  await store.updateQuest(props.quest.id, { status: "completed" });
}

async function completeOpenDays() {
  await store.completeOpenDays(props.quest.id);
}

async function abandonQuest() {
  await store.updateQuest(props.quest.id, { status: "abandoned" });
}

async function onReminderSave(payload: { due: string | null; due_time: string | null; repeat_rule: string | null }) {
  const quest = props.quest;
  if (!(await ensureReminderNotificationsAllowed(payload))) {
    return;
  }

  await store.updateQuest(quest.id, payload);
  reminderOpen.value = false;
}
</script>

<template>
  <QuestEditor
    v-if="renderFlags.editor"
    ref="editor"
    :quest="quest"
    :space-name="spaceName()"
    is-focus
    :reminder-text="quest.due ? 'Date set' : 'Date'"
    :is-recurring="renderFlags.completeHoldMenu"
    @contextmenu="onContextMenu"
    @update="updateQuest"
    @complete="completeQuest"
    @update-status="store.updateQuest(quest.id, { status: 'active' })"
    @set-focus="store.setFocus(quest.id)"
    @collapse="closeEditor"
    @open-reminder="reminderOpen = true"
    @more="onContextMenu"
  />

  <div v-else class="active-quest-card" @contextmenu="onContextMenu">
    <div class="active-quest-top">
      <button class="active-quest-title" @click="expanded = true">{{ quest.title }}</button>
      <div class="active-quest-meta">
        <QuestMetadataButton v-if="renderFlags.energy" kind="energy" :model-value="quest.energy" readonly />
        <QuestMetadataButton v-if="renderFlags.priority" kind="priority" :model-value="quest.priority" readonly />
        <!-- "Focus N": how many times the quest became the Focus quest. Switched off
             for now; the backend will count it again later (repositories/quest.repository.rs).
        <span v-if="quest.focus_enter_count > 1" class="badge badge-xs">Focus {{ quest.focus_enter_count }}</span> -->
        <span class="badge badge-xs active-quest-space" :class="spaceCss()">{{ spaceName() }}</span>
        <button
          class="hold-ring-menu"
          title="Hold for more"
          aria-label="Hold for more actions"
          @pointerdown.prevent="startMenuHold"
          @pointerup="endMenuHold"
          @pointerleave="endMenuHold"
          @pointercancel="endMenuHold"
        >
          <span class="ring-bg" />
          <svg class="ring" viewBox="0 0 36 36" aria-hidden="true">
            <circle class="track" cx="18" cy="18" r="16" />
            <circle class="fg" cx="18" cy="18" r="16" />
          </svg>
          <span class="kebab-glyph"><span /></span>
        </button>
      </div>
    </div>

    <div v-if="renderFlags.checklist" class="active-quest-checklist" @click.stop>
      <span class="badge badge-sm">{{ checklistProgress }}</span>
      <ChecklistEditor :items="checklistItems" :mode="ChecklistMode.Compact" @change="updateChecklist" />
    </div>

    <div class="active-quest-actions" :class="{ 'with-through-today': renderFlags.completeOpenDaysButton }">
      <button
        class="hold-action abandon"
        aria-label="Abandon (hold)"
        @pointerdown.prevent="startHold"
        @pointerup="endHold"
        @pointerleave="endHold"
        @pointercancel="endHold"
      >
        <span class="hold-fill" />
        <span class="hold-glyph x" />
      </button>
      <button
        v-if="renderFlags.completeOpenDaysButton"
        class="hold-action through-today"
        title="Complete through today"
        aria-label="Complete through today"
        data-testid="focus-complete-through-today"
        @click="completeOpenDays"
      >
        <CheckCircleIcon class="through-today-icon" aria-hidden="true" />
      </button>
      <button
        class="hold-action complete"
        aria-label="Complete"
        data-testid="focus-complete"
        @pointerdown="startCompleteHold"
        @pointerup="endCompleteHold"
        @pointerleave="endCompleteHold"
        @pointercancel="endCompleteHold"
        @contextmenu.prevent.stop="openCompleteMenu"
        @click="onCompleteClick"
      >
        <span class="hold-glyph check" />
      </button>
    </div>
  </div>

  <ReminderMenu
    v-if="renderFlags.reminder"
    :quest="quest"
    @close="reminderOpen = false"
    @save="onReminderSave"
  />

  <RecurrenceScopeSheet
    v-if="renderFlags.scope"
    :quest-title="pendingScopeAction?.quest.title ?? ''"
    @close="closeScope"
    @choose="onScopeChosen"
  />
</template>

<style scoped>
.active-quest-card {
  padding: 1rem 0.875rem 0.875rem;
  color: var(--fg-1);
  background: var(--color-base-100);
  border: 1px solid var(--color-border-soft);
  border-radius: 14px;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.06), 0 6px 16px rgba(0, 0, 0, 0.05);
}

.active-quest-top {
  display: flex;
  align-items: flex-start;
  gap: 0.625rem;
}

.active-quest-title {
  flex: 1;
  min-width: 0;
  padding: 0.125rem 0;
  color: inherit;
  font-size: 1rem;
  font-weight: 600;
  line-height: 1.3;
  letter-spacing: -0.01em;
  text-align: left;
  cursor: pointer;
  background: transparent;
  border: 0;
}

.active-quest-title:hover { color: var(--fg-2); }

.active-quest-meta {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  flex-shrink: 0;
}

.active-quest-space { border-radius: 5px; }

.hold-ring-menu {
  --ring-color: var(--fg-2);
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 2rem;
  height: 2rem;
  padding: 0;
  cursor: pointer;
  background: transparent !important;
  border: 0 !important;
  outline: 0 !important;
  box-shadow: none !important;
  border-radius: 999px;
  appearance: none;
  -webkit-appearance: none;
  user-select: none;
  -webkit-tap-highlight-color: transparent;
}

.hold-ring-menu:focus,
.hold-ring-menu:active,
.hold-ring-menu:focus-visible {
  background: transparent !important;
  border: 0 !important;
  outline: 0 !important;
  box-shadow: none !important;
}

.hold-ring-menu .ring-bg {
  position: absolute;
  inset: 0;
  background: transparent;
  border-radius: inherit;
  transition: transform 120ms, background-color 160ms;
}

.hold-ring-menu .ring {
  position: absolute;
  inset: 0;
  transform: rotate(-90deg);
  overflow: visible;
  pointer-events: none;
  background: transparent !important;
  border: 0 !important;
  outline: 0 !important;
  box-shadow: none !important;
}

.hold-ring-menu circle {
  fill: none;
  stroke-width: 2.5;
  stroke-linecap: round;
  stroke-dasharray: 100;
  pathLength: 100;
}

.hold-ring-menu .track { stroke: transparent; stroke-dashoffset: 0; }
.hold-ring-menu .fg { stroke: transparent; stroke-dashoffset: 100; transition: stroke-dashoffset 120ms linear; }
.hold-ring-menu.active .fg,
.hold-ring-menu.done .fg { stroke: var(--ring-color); }
.hold-ring-menu.active .fg { animation: ring-fill 700ms linear forwards; }
.hold-ring-menu.released .fg { stroke-dashoffset: 100; transition: stroke-dashoffset 220ms cubic-bezier(0.4, 0, 0.2, 1); }
.hold-ring-menu.done .fg { stroke-dashoffset: 0; animation: none; }
.hold-ring-menu.active .ring-bg { transform: scale(0.9); }
.hold-ring-menu.done .ring-bg { background: var(--ring-color); }
.hold-ring-menu.done .kebab-glyph,
.hold-ring-menu.done .kebab-glyph::before,
.hold-ring-menu.done .kebab-glyph::after,
.hold-ring-menu.done .kebab-glyph span { background: #fff; }

@keyframes ring-fill { to { stroke-dashoffset: 0; } }

.kebab-glyph,
.kebab-glyph::before,
.kebab-glyph::after,
.kebab-glyph span {
  position: absolute;
  width: 4px;
  height: 4px;
  background: var(--fg-3);
  border-radius: 999px;
}

.kebab-glyph { z-index: 1; }
.kebab-glyph::before { content: ""; top: -7px; left: 0; }
.kebab-glyph::after { content: ""; top: 7px; left: 0; }
.kebab-glyph span { top: 0; left: 0; }

.active-quest-checklist {
  display: flex;
  flex-direction: column;
  max-height: 172px;
  margin-top: 0.75rem;
  overflow-y: auto;
  overflow-x: hidden;
  overscroll-behavior: contain;
}

.active-quest-actions {
  display: grid;
  grid-template-columns: 1fr 3fr;
  gap: 0.625rem;
  margin-top: 0.875rem;
}

.active-quest-actions.with-through-today { grid-template-columns: 1fr 1fr 3fr; }

.hold-action {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  height: 3.25rem;
  overflow: hidden;
  cursor: pointer;
  border: 0;
  border-radius: 12px;
  transition: transform 120ms;
  user-select: none;
  -webkit-tap-highlight-color: transparent;
}

.hold-action:active { transform: scale(0.97); }
.hold-action.abandon { color: var(--fg-5); background: var(--color-base-200); }
.hold-action.through-today { color: var(--color-success); background: var(--color-base-200); }
.through-today-icon { width: 26px; height: 26px; }
.hold-action.complete { color: #fff; background: var(--color-success); box-shadow: 0 4px 10px rgba(0, 184, 107, 0.3); }

.hold-fill {
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: rgba(0, 0, 0, 0.12);
  transform: scaleX(0);
  transform-origin: left center;
  transition: transform 120ms linear;
}

.hold-action.complete .hold-fill { background: rgba(255, 255, 255, 0.25); }
.hold-action.active .hold-fill { animation: fill-bar 900ms linear forwards; }
.hold-action.released .hold-fill { transform: scaleX(0); transition: transform 220ms cubic-bezier(0.4, 0, 0.2, 1); }
.hold-action.done .hold-fill { transform: scaleX(1); animation: none; }

@keyframes fill-bar { from { transform: scaleX(0); } to { transform: scaleX(1); } }

.hold-glyph {
  position: relative;
  z-index: 1;
  width: 22px;
  height: 22px;
  pointer-events: none;
}

.hold-glyph.x::before,
.hold-glyph.x::after {
  content: "";
  position: absolute;
  left: 50%;
  top: 50%;
  width: 22px;
  height: 3px;
  background: currentColor;
  border-radius: 2px;
}

.hold-glyph.x::before { transform: translate(-50%, -50%) rotate(45deg); }
.hold-glyph.x::after { transform: translate(-50%, -50%) rotate(-45deg); }
.hold-glyph.check::before,
.hold-glyph.check::after {
  content: "";
  position: absolute;
  background: currentColor;
  border-radius: 2px;
  transform-origin: left center;
}
.hold-glyph.check::before { left: 2px; top: 11px; width: 7px; height: 3px; transform: rotate(45deg); }
.hold-glyph.check::after { left: 8px; top: 14px; width: 14px; height: 3px; transform: rotate(-45deg); }
</style>
