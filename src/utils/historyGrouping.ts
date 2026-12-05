import { questRowKey, type Quest } from "../stores/quest";

export function historyQuestTime(quest: Quest): string {
  return quest.completed_at ?? quest.updated_at;
}

/** Each closed day has one History row, newest first. */
export function sortHistoryItems(history: Quest[]): Quest[] {
  const rows = [...history];
  rows.sort((a, b) => {
    const aTime = historyQuestTime(a);
    const bTime = historyQuestTime(b);
    if (aTime !== bTime) return bTime.localeCompare(aTime);
    return questRowKey(a).localeCompare(questRowKey(b));
  });

  return rows;
}
