import { defineStore } from "pinia";
import { invoke } from "@tauri-apps/api/core";
import { useReminderNotifications } from "../composables/useReminderNotifications";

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

  async function listReminders(questId: string): Promise<Reminder[]> {
    return invoke<Reminder[]>("reminder_list", { questId });
  }

  async function createReminder(input: CreateReminderInput): Promise<Reminder> {
    const due = input.due_at_utc ?? (input.mm_offset != null ? "relative" : null);
    await ensureReminderNotificationsAllowed({ due });
    return invoke<Reminder>("reminder_create", { input });
  }

  async function updateReminder(id: string, input: UpdateReminderInput): Promise<Reminder> {
    const due = input.due_at_utc ?? (input.mm_offset != null ? "relative" : null);
    await ensureReminderNotificationsAllowed({ due });
    return invoke<Reminder>("reminder_update", { id, input });
  }

  async function deleteReminder(id: string): Promise<void> {
    return invoke("reminder_delete", { id });
  }

  return { listReminders, createReminder, updateReminder, deleteReminder };
});
