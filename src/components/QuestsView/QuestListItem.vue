<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import {
  useQuestStore,
  isRepeating,
  statusLabel,
  dueBadgeClass,
  smartDueLabel,
  type Quest,
  type UpdateQuestInput,
} from "../../stores/quest";
import { useSpaceStore, spaceName, spaceCss } from "../../stores/space";
import { formatDue, formatTime } from "../../utils/date";
import { useContextMenu } from "../../composables/useContextMenu";
import { useQuestMenu } from "../../composables/useQuestMenu";
import { useReminderNotifications } from "../../composables/useReminderNotifications";
import { ArrowPathIcon, CheckCircleIcon } from "@heroicons/vue/24/outline";
import { checklistCounts } from "../../utils/checklist";
import { EditScope } from "../../utils/quest";
import { formatTimestamp } from "../../utils/timestamp";
import ReminderMenu from "./ReminderMenu.vue";
import RecurrenceScopeSheet from "./RecurrenceScopeSheet.vue";
import QuestEditor from "../QuestEditor.vue";
import QuestMetadataButton from "../QuestMetadataButton.vue";

const props = defineProps<{
  quest: Quest;
  expanded: boolean;
}>();
const emit = defineEmits<{
  toggle: [];
}>();

const store = useQuestStore();
const { t } = useI18n();
const spaceStore = useSpaceStore();
const contextMenu = useContextMenu();
const questMenu = useQuestMenu(() => props.quest);
const { ensureReminderNotificationsAllowed } = useReminderNotifications();
const renderFlags = computed(() => ({
  collapsed: !props.expanded,
  closed: props.quest.status !== "active",
  due: !!props.quest.due && props.quest.status === "active",
  repeat: !!props.quest.repeat_rule && props.quest.status === "active",
  checklist: props.quest.is_checklist,
  energy: props.quest.status === "active" && props.quest.energy !== "medium",
  priority: props.quest.status === "active" && props.quest.priority !== "medium",
  reminder: reminderOpen.value,
  scope: !!pendingScopeAction.value,
}));

// ── Context menu ──────────────────────────────────────────────────────────────

function onContextMenu(e: MouseEvent) {
  contextMenu.open(e, questMenu.items.value);
}

const pendingScopeAction = ref<{ quest: Quest; patch: UpdateQuestInput } | null>(null);
const editorKey = ref(0);

function closeScope() {
  pendingScopeAction.value = null;
  editorKey.value += 1;
}

async function updateQuest(patch: UpdateQuestInput) {
  const quest = props.quest;
  if (isRepeating(quest) && patch.description !== undefined && !patch.scope) {
    pendingScopeAction.value = { quest, patch };
    return;
  }
  await store.updateQuest(quest.id, { ...patch, period_key: isRepeating(quest) ? quest.due ?? undefined : undefined });
}

async function onScopeChosen(scope: EditScope) {
  const action = pendingScopeAction.value;
  pendingScopeAction.value = null;
  if (!action) return;
  try {
    await store.updateQuest(action.quest.id, { ...action.patch, scope, period_key: action.quest.due ?? undefined });
  } catch (error) {
    closeScope();
    throw error;
  }
}

function checklistBadgeText(): string {
  const [done, total] = checklistCounts(props.quest.description);
  return `${done}/${total}`;
}

// ── Active actions ────────────────────────────────────────────────────────────

async function completeQuest() {
  await store.updateQuest(props.quest.id, { status: "completed" });
}

async function setFocus() {
  await store.setFocus(props.quest.id);
}

// ── History actions ───────────────────────────────────────────────────────────

/** A closed day of a repeating quest opens that day again (ADR-0012). */
async function updateStatus() {
  const periodKey = isRepeating(props.quest) ? props.quest.due ?? undefined : undefined;
  await store.updateQuest(props.quest.id, { status: "active", period_key: periodKey });
}

// ── Reminder menu ─────────────────────────────────────────────────────────────

const reminderOpen = ref(false);

async function onReminderSave(payload: { due: string | null; due_time: string | null; repeat_rule: string | null }) {
  const quest = props.quest;
  if (!(await ensureReminderNotificationsAllowed(payload))) {
    return;
  }
  await store.updateQuest(quest.id, payload);
  reminderOpen.value = false;
}

// ── Metadata ──────────────────────────────────────────────────────────────────

function formatRepeat(repeatRule: string | null): string {
  if (!repeatRule) return "";
  try {
    const rule = JSON.parse(repeatRule);
    const preset = rule.preset;
    const labels: Record<string, string> = {
      daily: "every day", weekdays: "weekdays", weekends: "weekends",
      weekly: "every week", monthly: "every month", yearly: "every year",
    };
    if (preset && preset !== "custom" && preset !== "none") return labels[preset] ?? preset;
    if (!preset || preset === "none") return "";
    const n = rule.interval ?? 1;
    const unit = rule.unit ?? "week";
    const days = (rule.days_of_week as string[] | undefined)?.join(",") ?? "";
    return `every ${n} ${unit}${n > 1 ? "s" : ""}${days ? ` (${days})` : ""}`;
  } catch { return ""; }
}

function pillText(): string {
  const parts: string[] = [];
  if (props.quest.due) {
    const date = formatDue(props.quest.due);
    const time = props.quest.due_time ? ` at ${formatTime(props.quest.due_time)}` : "";
    parts.push(date + time);
  }
  if (props.quest.repeat_rule) {
    const r = formatRepeat(props.quest.repeat_rule);
    if (r) parts.push(r);
  }
  return parts.join(", ");
}

</script>

<template>
  <!-- Collapsed row -->
  <div
    v-if="renderFlags.collapsed"
    class="quest-row-surface"
    @click="emit('toggle')"
    @contextmenu="onContextMenu"
  >
    <!-- History: check glyph restores; Active: empty square completes -->
    <button
      v-if="renderFlags.closed"
      class="quest-check"
      :class="quest.status"
      :aria-label="`Make ${quest.title} active`"
      @click.prevent.stop="updateStatus"
    />
    <button v-else class="quest-check" :aria-label="`Complete ${quest.title}`" @click.stop="completeQuest" />

    <span
      v-if="renderFlags.closed"
      class="quest-status-badge"
      :class="quest.status"
    >{{ statusLabel(quest.status as 'completed' | 'abandoned') }} · {{ formatTimestamp(quest.completed_at ?? quest.updated_at) }}</span>

    <span v-if="renderFlags.due" class="quest-due-badge" :class="dueBadgeClass(quest.due)">
      {{ smartDueLabel(quest.due, quest.due_time, t('quest.today'), t('quest.tomorrow')) }}
      <ArrowPathIcon v-if="quest.repeat_rule" class="size-3.5" />
    </span>
    <span v-else-if="renderFlags.repeat" class="quest-repeat-badge">
      <ArrowPathIcon class="size-3.5" />
      {{ formatRepeat(quest.repeat_rule) }}
    </span>
    <span class="quest-title" :class="quest.status !== 'active' ? quest.status : ''">{{ quest.title }}</span>
    <span v-if="renderFlags.checklist" class="quest-checklist-badge">
      <CheckCircleIcon class="size-3" />
      {{ checklistBadgeText() }}
    </span>
    <QuestMetadataButton v-if="renderFlags.energy" kind="energy" :model-value="quest.energy" readonly />
    <QuestMetadataButton v-if="renderFlags.priority" kind="priority" :model-value="quest.priority" readonly />
    <span class="quest-space-badge badge badge-xs" :class="spaceCss(quest.space_id)">{{ spaceName(spaceStore.status, quest.space_id) }}</span>
  </div>

  <!-- Expanded: full editor for standalone quests -->
  <QuestEditor
    v-else
    :key="editorKey"
    :quest="quest"
    :space-name="spaceName(spaceStore.status, quest.space_id)"
    :is-focus="store.activeQuest?.id === quest.id"
    :reminder-text="pillText()"
    :timestamp-text="quest.status !== 'active' ? formatTimestamp(quest.completed_at ?? quest.updated_at) : ''"
    :is-recurring="isRepeating(quest)"
    @contextmenu="onContextMenu"
    @update="updateQuest"
    @complete="completeQuest"
    @update-status="updateStatus"
    @set-focus="setFocus"
    @collapse="emit('toggle')"
    @open-reminder="reminderOpen = true"
    @more="onContextMenu"
  />

  <!-- Reminder menu (active only) -->
  <ReminderMenu
    v-if="renderFlags.reminder"
    :quest="quest"
    @close="reminderOpen = false"
    @save="onReminderSave"
  />

  <!-- Recurrence checklist edit-scope prompt (issue #128) -->
  <RecurrenceScopeSheet
    v-if="renderFlags.scope"
    :quest-title="pendingScopeAction?.quest.title ?? ''"
    @close="closeScope"
    @choose="onScopeChosen"
  />
</template>

<style scoped>
.quest-row-surface {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.4375rem 0.75rem;
  color: var(--fg-1);
  cursor: pointer;
  user-select: none;
  border-radius: 6px;
  transition: background-color var(--dur-normal), color var(--dur-normal);
}

.quest-row-surface:hover { background: var(--color-base-200); }

.quest-check {
  position: relative;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  flex-shrink: 0;
  padding: 0;
  cursor: pointer;
  background: transparent;
  border: 1.5px solid var(--fg-5);
  border-radius: 4px;
}

.quest-check:hover { border-color: var(--fg-3); }
.quest-check.completed { background: var(--color-success); border-color: var(--color-success); }
.quest-check.completed::before,
.quest-check.completed::after {
  content: "";
  position: absolute;
  background: #fff;
  border-radius: 2px;
  transform-origin: left center;
}
.quest-check.completed::before { left: 3px; top: 9px; width: 4px; height: 2px; transform: rotate(45deg); }
.quest-check.completed::after { left: 5.5px; top: 10.5px; width: 9px; height: 2px; transform: rotate(-45deg); }
.quest-check.abandoned { border-color: var(--fg-5); }
.quest-check.abandoned::before,
.quest-check.abandoned::after {
  content: "";
  position: absolute;
  left: 50%;
  top: 50%;
  width: 11px;
  height: 1.8px;
  background: var(--fg-4);
  border-radius: 2px;
}
.quest-check.abandoned::before { transform: translate(-50%, -50%) rotate(45deg); }
.quest-check.abandoned::after { transform: translate(-50%, -50%) rotate(-45deg); }

.quest-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--fg-1);
  font-size: 0.875rem;
  line-height: 1.4;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.quest-title.completed {
  color: var(--fg-4);
  text-decoration: line-through;
}

.quest-title.abandoned { color: var(--fg-4); }

.quest-status-badge,
.quest-due-badge,
.quest-repeat-badge {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  flex-shrink: 0;
  padding: 0.125rem 0.5rem;
  font-size: 0.6875rem;
  font-weight: 500;
  line-height: 1.4;
  border-radius: 6px;
}

.quest-status-badge {
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
}

.quest-status-badge.completed {
  color: #fff;
  background: var(--color-success);
}

.quest-status-badge.abandoned {
  color: var(--fg-4);
  background: transparent;
  border: 1px solid var(--color-border-soft);
}

.quest-due-badge.badge-success { color: #fff; background: var(--color-success); }
.quest-due-badge.badge-error { color: #fff; background: var(--color-error); }
.quest-due-badge.badge-ghost { color: var(--fg-2); background: var(--color-base-200); }

.quest-repeat-badge {
  color: var(--fg-2);
  background: var(--color-base-200);
}

.quest-space-badge { flex-shrink: 0; border-radius: 5px; }

.quest-checklist-badge {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  flex-shrink: 0;
  padding: 0.125rem 0.375rem;
  font-family: var(--font-mono);
  font-size: 0.625rem;
  color: var(--fg-3);
  background: var(--color-base-200);
  border-radius: 6px;
}
</style>
