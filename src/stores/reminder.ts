import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { useReminderNotifications } from "../composables/useReminderNotifications";
import { useQuestStore, type Quest } from "./quest";

export interface Reminder {
  id: string;
  quest_id: string;
  kind: "relative" | "absolute";
  mm_offset: number | null;
  due_at_utc: string | null;
  created_at: string;
  scheduled_notification_id: string | null;
}

export interface CreateReminderInput {
  quest_id: string;
  kind: "relative" | "absolute";
  mm_offset?: number | null;
  due_at_utc?: string | null;
}

export interface UpdateReminderInput {
  kind?: "relative" | "absolute";
  mm_offset?: number | null;
  due_at_utc?: string | null;
}

export const useReminderStore = defineStore("reminder", () => {
  const { ensureReminderNotificationsAllowed } = useReminderNotifications();
  const quests = useQuestStore();

  async function listReminders(source: Pick<Quest, "id" | "space_id">): Promise<Reminder[]> {
    const quest = await quests.currentQuestSource(source);
    return invoke<Reminder[]>("reminder_list", { questId: quest.id, spaceId: quest.space_id });
  }

  async function createReminder(input: CreateReminderInput, source: Pick<Quest, "id" | "space_id">): Promise<Reminder> {
    input = { ...input };
    source = { ...source };
    if (input.quest_id !== source.id) throw new Error("The reminder quest and source must agree.");
    const due = input.due_at_utc ?? (input.mm_offset != null ? "relative" : null);
    await ensureReminderNotificationsAllowed({ due });
    const quest = await quests.currentQuestSource(source);
    return invoke<Reminder>("reminder_create", { input: { ...input, quest_id: quest.id }, spaceId: quest.space_id });
  }

  async function updateReminder(id: string, input: UpdateReminderInput, source: Pick<Quest, "id" | "space_id">): Promise<Reminder> {
    source = { ...source };
    const due = input.due_at_utc ?? (input.mm_offset != null ? "relative" : null);
    await ensureReminderNotificationsAllowed({ due });
    const quest = await quests.currentQuestSource(source);
    return invoke<Reminder>("reminder_update", { id, input, spaceId: quest.space_id });
  }

  async function deleteReminder(id: string, source: Pick<Quest, "id" | "space_id">): Promise<void> {
    const quest = await quests.currentQuestSource(source);
    return invoke("reminder_delete", { id, spaceId: quest.space_id });
  }

  return { listReminders, createReminder, updateReminder, deleteReminder };
});
