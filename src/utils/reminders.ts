import { formatLocalDate } from "./dateUtils";

export interface Reminder {
  id: string;
  title: string;
  date: string;
  time: string;
  note: string;
  completed: boolean;
  notified: boolean;
}

export const REMINDERS_KEY = "lynterminal_reminders_v1";
export const CHIME_KEY = "lynterminal_reminder_chime";
export const READ_ALERTS_KEY = "lynterminal_read_alerts_v1";

export function reminderDueAt(reminder: Pick<Reminder, "date" | "time">): number {
  return new Date(`${reminder.date}T${reminder.time}:00`).getTime();
}

export function parseReminders(raw: string | null): Reminder[] {
  try {
    const data: unknown = JSON.parse(raw ?? "[]");
    if (!Array.isArray(data)) return [];
    return data.filter((value: unknown): value is Reminder => {
      if (typeof value !== "object" || value === null) return false;
      if (!("id" in value && typeof value.id === "string" && "title" in value && typeof value.title === "string" && "date" in value && typeof value.date === "string" && "time" in value && typeof value.time === "string" && "note" in value && typeof value.note === "string" && "completed" in value && typeof value.completed === "boolean" && "notified" in value && typeof value.notified === "boolean")) return false;
      if (!/^\d{4}-\d{2}-\d{2}$/.test(value.date) || !/^\d{2}:\d{2}$/.test(value.time)) return false;
      const due = reminderDueAt({ date: value.date, time: value.time });
      return Number.isFinite(due) && formatLocalDate(new Date(due)) === value.date;
    });
  } catch { return []; }
}

export function parseReadAlerts(raw: string | null): string[] {
  try {
    const data: unknown = JSON.parse(raw ?? "[]");
    return Array.isArray(data) ? data.filter((value: unknown): value is string => typeof value === "string") : [];
  } catch { return []; }
}

export function reminderStatus(reminder: Reminder, now: number): "Completed" | "Overdue" | "Due" | "Upcoming" {
  if (reminder.completed) return "Completed";
  const delta = reminderDueAt(reminder) - now;
  return delta < -60_000 ? "Overdue" : delta <= 0 ? "Due" : "Upcoming";
}

