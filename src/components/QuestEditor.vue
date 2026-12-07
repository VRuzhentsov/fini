<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useQuestStore, type Energy, type Priority, type Quest, type UpdateQuestInput } from "../stores/quest";
import { SPACE_COLOR_CLASS } from "../stores/space";
import { ChecklistMode, parseChecklist, serializeChecklist, type ChecklistItem } from "../utils/checklist";
import { EditScope } from "../utils/quest";
import QuestFieldHistory from "./QuestFieldHistory.vue";
import {
  PaperClipIcon,
  TagIcon,
  ClockIcon,
  ChevronUpIcon,
  ExclamationCircleIcon,
} from "@heroicons/vue/24/outline";
import ActionsBtn from "./ActionsBtn.vue";
import QuestMetadataButton from "./QuestMetadataButton.vue";
import ChecklistEditor from "./ChecklistEditor.vue";

const props = defineProps<{
  quest: Quest;
  spaceName: string;
  isFocus?: boolean;
  reminderText?: string;
  timestampText?: string;
  /** Set for a repeating quest, so the caller can present the "This day" / "All days" scope
   * choice for a checklist edit (ADR-0012 D8). */
  isRecurring?: boolean;
}>();

const emit = defineEmits<{
  update: [patch: UpdateQuestInput];
  complete: [];
  updateStatus: [];
  setFocus: [];
  collapse: [];
  openReminder: [];
  more: [event: MouseEvent];
}>();

const store = useQuestStore();
const historyOpen = ref(false);
const title = ref(props.quest.title);
const description = ref(props.quest.description ?? "");
const checklistGeneration = ref(0);

watch(
  () => [store.questKey(props.quest), props.quest.status, props.quest.title, props.quest.description ?? ""] as const,
  ([key, status, nextTitle, nextDescription], [oldKey, oldStatus, oldTitle, oldDescription]) => {
    const changedQuest = key !== oldKey || status !== oldStatus;
    if (changedQuest || title.value === oldTitle) title.value = nextTitle;
    if (changedQuest || description.value === oldDescription) description.value = nextDescription;
    if (changedQuest) {
      historyOpen.value = false;
      checklistGeneration.value++;
    }
  },
);

function restoreDescription() {
  description.value = props.quest.description ?? "";
  checklistGeneration.value++;
}

defineExpose({ restoreDescription });

function updateTitle() {
  const value = title.value.trim();
  if (!value) {
    title.value = props.quest.title;
    return;
  }
  title.value = value;
  if (value !== props.quest.title) emit("update", { title: value });
}

function updateDescription() {
  const value = description.value.trim() || null;
  description.value = value ?? "";
  if (value !== props.quest.description) emit("update", { description: value });
}

function receiveTitleKey(event: KeyboardEvent) {
  if (event.key !== "Enter") return;
  event.preventDefault();
  (event.target as HTMLInputElement).blur();
}

function spaceCss(): string {
  return SPACE_COLOR_CLASS[props.quest.space_id] ?? "";
}

const checklistItems = computed<ChecklistItem[]>((previous) => {
  const items = parseChecklist(props.quest.description);
  const unchanged = previous !== undefined && previous.length === items.length &&
    items.every((item, index) => item.text === previous[index].text && item.checked === previous[index].checked);
  return unchanged ? previous : items;
});
const checklistDone = computed(() => checklistItems.value.filter((it) => it.checked).length);
const checklistTotal = computed(() => checklistItems.value.length);
const checklistProgressPct = computed(() =>
  checklistTotal.value === 0 ? 0 : (checklistDone.value / checklistTotal.value) * 100,
);

function updateChecklist(items: ChecklistItem[], checked: boolean) {
  emit("update", {
    description: serializeChecklist(items, props.quest.description) || null,
    scope: checked && props.isRecurring ? EditScope.Day : undefined,
    period_key: props.isRecurring ? props.quest.due ?? undefined : undefined,
  });
}

function openHistory() {
  historyOpen.value = true;
}

function closeHistory() {
  historyOpen.value = false;
}

// Issue #128: checklist section render decisions, per fini-frontend's renderFlags convention.
const renderFlags = computed(() => ({
  checklist: props.quest.is_checklist,
  checklistRecurringBadge: props.quest.is_checklist && !!props.isRecurring,
  checklistEditable: props.quest.is_checklist && props.quest.status === "active",
  history: historyOpen.value,
  closed: props.quest.status !== "active",
  timestamp: !!props.timestampText,
  active: props.quest.status === "active",
  prose: !props.quest.is_checklist && props.quest.status === "active",
  proseReadonly: !props.quest.is_checklist && props.quest.status !== "active" && !!props.quest.description,
}));
</script>

<template>
  <div class="quest-editor" @click.stop>
    <div class="quest-editor-title-row">
      <button
        v-if="renderFlags.closed"
        class="quest-editor-check"
        :class="{ completed: quest.status === 'completed', abandoned: quest.status === 'abandoned' }"
        aria-label="Make active"
        @click.stop="emit('updateStatus')"
      />
      <button
        v-else
        class="quest-editor-check"
        aria-label="Complete"
        @click.stop="emit('complete')"
      />

      <input
        v-if="renderFlags.active"
        v-model="title"
        class="quest-editor-title"
        type="text"
        @blur="updateTitle"
        @keydown="receiveTitleKey"
      />
      <span v-else class="quest-editor-title readonly" :class="quest.status">{{ quest.title }}</span>

      <span class="quest-editor-space badge badge-xs" :class="spaceCss()">{{ spaceName }}</span>
      <span v-if="renderFlags.timestamp" class="quest-editor-status" :class="quest.status">
        {{ quest.status === "completed" ? "Completed" : "Abandoned" }} · {{ timestampText }}
      </span>

      <button
        v-if="renderFlags.active"
        class="quest-editor-icon"
        :class="{ muted: !isFocus }"
        title="Set Focus"
        @click.stop="emit('setFocus')"
      >
        <ExclamationCircleIcon />
      </button>
      <button class="quest-editor-icon" title="Collapse" @click.stop="emit('collapse')">
        <ChevronUpIcon />
      </button>
    </div>

    <!-- Checklist (issue #128): a checklist quest's description IS the checklist — it replaces
         the prose textarea entirely rather than sitting alongside it. -->
    <div v-if="renderFlags.checklist" class="quest-editor-checklist">
      <div class="quest-editor-checklist-header">
        <span class="quest-editor-checklist-label">Checklist</span>
        <span
          v-if="renderFlags.checklistRecurringBadge"
          class="quest-editor-checklist-repeat"
          title="This quest repeats"
        >repeats</span>
        <span class="quest-editor-checklist-progress">
          <span
            class="quest-editor-checklist-progress-fill"
            :style="{ width: checklistProgressPct + '%' }"
          />
        </span>
        <span class="quest-editor-checklist-count">{{ checklistDone }}/{{ checklistTotal }}</span>
      </div>

      <div class="quest-editor-checklist-items">
        <ChecklistEditor
          :key="checklistGeneration"
          :items="checklistItems"
          :mode="renderFlags.checklistEditable ? ChecklistMode.Active : ChecklistMode.Readonly"
          @change="updateChecklist"
        />
      </div>

    </div>

    <textarea
      v-else-if="renderFlags.prose"
      v-model="description"
      class="quest-editor-desc"
      placeholder="Description"
      rows="2"
      @blur="updateDescription"
    />
    <p v-else-if="renderFlags.proseReadonly" class="quest-editor-desc readonly">{{ quest.description }}</p>

    <QuestFieldHistory v-if="renderFlags.history" :quest="quest" @close="closeHistory" />

    <div class="quest-editor-footer">
      <button
        v-if="renderFlags.active"
        data-testid="quest-reminder"
        class="quest-editor-date"
        title="Reminder"
        @click.stop="emit('openReminder')"
      >
        <ClockIcon />
        <span>{{ reminderText || "Date" }}</span>
      </button>
      <div v-else />

      <div class="quest-editor-actions">
        <template v-if="renderFlags.active">
          <button class="quest-editor-icon disabled" disabled title="Attachment"><PaperClipIcon /></button>
          <button class="quest-editor-icon disabled" disabled title="Label"><TagIcon /></button>
          <QuestMetadataButton
            kind="energy"
            :model-value="quest.energy"
            test-id="quest-editor-energy"
            @update:model-value="emit('update', { energy: $event as Energy })"
          />
          <QuestMetadataButton
            kind="priority"
            :model-value="quest.priority"
            test-id="quest-editor-priority"
            @update:model-value="emit('update', { priority: $event as Priority })"
          />
        </template>
        <button type="button" class="btn btn-ghost btn-xs" @click="openHistory">History</button>
        <ActionsBtn title="More" @click.stop="emit('more', $event)" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.quest-editor {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  width: 100%;
  padding: 0.75rem 0.875rem 0.625rem;
  color: var(--fg-1);
  background: var(--color-base-100);
  border: 1px solid var(--color-border-soft);
  border-radius: 14px;
  box-shadow: var(--shadow-sm);
}

.quest-editor-title-row {
  display: flex;
  align-items: center;
  gap: 0.625rem;
}

.quest-editor-check {
  position: relative;
  width: 18px;
  height: 18px;
  flex-shrink: 0;
  padding: 0;
  cursor: pointer;
  background: transparent;
  border: 1.5px solid var(--fg-5);
  border-radius: 4px;
}

.quest-editor-check:hover { border-color: var(--fg-3); }
.quest-editor-check.completed { background: var(--color-success); border-color: var(--color-success); }
.quest-editor-check.completed::before,
.quest-editor-check.completed::after {
  content: "";
  position: absolute;
  background: #fff;
  border-radius: 2px;
  transform-origin: left center;
}
.quest-editor-check.completed::before { left: 3px; top: 9px; width: 4px; height: 2px; transform: rotate(45deg); }
.quest-editor-check.completed::after { left: 5.5px; top: 10.5px; width: 9px; height: 2px; transform: rotate(-45deg); }
.quest-editor-check.abandoned::before,
.quest-editor-check.abandoned::after {
  content: "";
  position: absolute;
  left: 50%;
  top: 50%;
  width: 11px;
  height: 1.8px;
  background: var(--fg-4);
  border-radius: 2px;
}
.quest-editor-check.abandoned::before { transform: translate(-50%, -50%) rotate(45deg); }
.quest-editor-check.abandoned::after { transform: translate(-50%, -50%) rotate(-45deg); }

.quest-editor-title {
  min-width: 0;
  flex: 1;
  padding: 0.125rem 0;
  color: var(--fg-1);
  font: 600 15px/1.3 Inter, Avenir, Helvetica, Arial, sans-serif;
  letter-spacing: -0.01em;
  background: transparent;
  border: 0;
  outline: none;
}

.quest-editor-title.readonly.completed {
  text-decoration: line-through;
  color: var(--fg-4);
}

.quest-editor-title.readonly.abandoned { color: var(--fg-4); }

.quest-editor-space {
  flex-shrink: 0;
  border-radius: 5px;
}

.quest-editor-status {
  flex-shrink: 0;
  padding: 0.125rem 0.5rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 0.7rem;
  line-height: 1.4;
  border-radius: 6px;
}

.quest-editor-status.completed {
  color: #fff;
  background: var(--color-success);
}

.quest-editor-status.abandoned {
  color: var(--fg-4);
  border: 1px solid var(--color-border-soft);
}

.quest-editor-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  flex-shrink: 0;
  padding: 0;
  color: var(--fg-3);
  cursor: pointer;
  background: transparent;
  border: 0;
  border-radius: 6px;
}

.quest-editor-icon:hover:not(:disabled) { color: var(--fg-1); background: var(--color-base-200); }
.quest-editor-icon svg { width: 18px; height: 18px; stroke-width: 1.7; }
.quest-editor-icon.muted { opacity: 0.35; }
.quest-editor-icon.disabled { opacity: 0.25; cursor: not-allowed; }

.quest-editor-desc {
  width: 100%;
  min-height: 48px;
  max-height: 200px;
  padding: 0.125rem 0;
  color: var(--fg-3);
  font: 400 13px/1.5 Inter, Avenir, Helvetica, Arial, sans-serif;
  resize: none;
  background: transparent;
  border: 0;
  outline: none;
}

.quest-editor-desc::placeholder { color: var(--fg-5); }
.quest-editor-desc.readonly { min-height: 0; margin: 0; }

.quest-editor-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  padding-top: 0.5rem;
}

.quest-editor-date {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.375rem 0.625rem 0.375rem 0.25rem;
  color: var(--fg-1);
  font: 600 13px/1 Inter, Avenir, Helvetica, Arial, sans-serif;
  cursor: pointer;
  background: transparent;
  border: 0;
  border-radius: 8px;
}

.quest-editor-date:hover { background: var(--color-base-200); }
.quest-editor-date svg { width: 18px; height: 18px; color: var(--fg-3); stroke-width: 1.7; }
.quest-editor-actions { display: flex; align-items: center; gap: 0; }

/* ── Checklist (issue #128) ─────────────────────────────────────────── */

.quest-editor-checklist {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.quest-editor-checklist-header {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  padding: 2px 0 6px;
}

.quest-editor-checklist-label {
  font: 600 11px var(--font-sans);
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--fg-3);
}

.quest-editor-checklist-repeat {
  flex-shrink: 0;
  padding: 1px 6px;
  font-size: 10px;
  font-weight: 600;
  color: var(--fg-3);
  background: var(--color-base-200);
  border-radius: 999px;
}

.quest-editor-checklist-progress {
  flex: 1;
  min-width: 0;
  height: 3px;
  display: block;
  overflow: hidden;
  background: var(--color-base-200);
  border-radius: 999px;
}

.quest-editor-checklist-progress-fill {
  display: block;
  height: 100%;
  background: var(--color-success);
  transition: width var(--dur-normal);
}

.quest-editor-checklist-count {
  flex-shrink: 0;
  font-family: var(--font-mono);
  font-size: 11px;
  color: var(--fg-3);
}

.quest-editor-checklist-items {
  display: flex;
  flex-direction: column;
}

</style>
