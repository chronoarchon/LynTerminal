import { displayDate } from "../utils/dateUtils";
import { formatQuantity } from "../utils/billDisplay";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Item, Party } from "../types";
import { CHIME_KEY, READ_ALERTS_KEY, REMINDERS_KEY, parseReadAlerts, parseReminders, reminderDueAt, reminderStatus, type Reminder } from "../utils/reminders";

export interface BusinessAlert {
  id: string;
  title: string;
  detail: string;
  tab?: "inventory" | "credit_ledger";
  reminderId?: string;
}

function readStorage(key: string): string | null {
  try { return localStorage.getItem(key); } catch { return null; }
}

export function useNotifications(items: Item[], parties: Party[], enabled: boolean) {
  const [reminders, setReminders] = useState(() => parseReminders(readStorage(REMINDERS_KEY)));
  const [readIds, setReadIds] = useState(() => parseReadAlerts(readStorage(READ_ALERTS_KEY)));
  const [chimeEnabled, setChimeEnabled] = useState(() => readStorage(CHIME_KEY) === "true");
  const [pendingChime, setPendingChime] = useState(false);
  const [now, setNow] = useState(Date.now);
  const [error, setError] = useState("");
  const audio = useRef<AudioContext | null>(null);
  const playChime = useCallback(() => {
    const context = audio.current;
    if (!context || context.state !== "running") return false;
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    oscillator.frequency.value = 880;
    gain.gain.setValueAtTime(0.12, context.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.001, context.currentTime + 0.7);
    oscillator.connect(gain);
    gain.connect(context.destination);
    oscillator.start();
    oscillator.stop(context.currentTime + 0.7);
    oscillator.onended = () => { oscillator.disconnect(); gain.disconnect(); };
    return true;
  }, []);
  const write = useCallback((key: string, value: unknown) => {
    try { localStorage.setItem(key, JSON.stringify(value)); setError(""); return true; }
    catch { setError("Changes could not be saved. Local storage may be full or unavailable."); return false; }
  }, []);
  const updateReminders = useCallback((next: Reminder[]) => {
    if (!write(REMINDERS_KEY, next)) return false;
    setReminders(next);
    return true;
  }, [write]);
  useEffect(() => {
    const tick = () => setNow(Date.now());
    const timer = window.setInterval(tick, 15_000);
    const storage = (event: StorageEvent) => {
      if (event.key === REMINDERS_KEY || event.key === null) setReminders(parseReminders(readStorage(REMINDERS_KEY)));
      if (event.key === READ_ALERTS_KEY || event.key === null) setReadIds(parseReadAlerts(readStorage(READ_ALERTS_KEY)));
      if (event.key === CHIME_KEY || event.key === null) setChimeEnabled(readStorage(CHIME_KEY) === "true");
    };
    window.addEventListener("storage", storage);
    window.addEventListener("focus", tick);
    return () => { clearInterval(timer); window.removeEventListener("storage", storage); window.removeEventListener("focus", tick); };
  }, []);
  useEffect(() => () => { void audio.current?.close(); }, []);
  useEffect(() => {
    if (!enabled) return;
    const due = reminders.filter((reminder) => !reminder.completed && !reminder.notified && reminderDueAt(reminder) <= now);
    if (due.length > 0) {
      if (chimeEnabled) {
        if (!playChime()) setPendingChime(true);
      }
      updateReminders(reminders.map((reminder) => due.some((entry) => entry.id === reminder.id) ? { ...reminder, notified: true } : reminder));
    } else if (pendingChime && chimeEnabled && playChime()) {
      setPendingChime(false);
    }
  }, [reminders, now, chimeEnabled, enabled, pendingChime, playChime, updateReminders]);
  const toggleChime = async () => {
    const next = !chimeEnabled;
    if (next) {
      try {
        audio.current ??= new AudioContext();
        await audio.current.resume();
      } catch { setError("Audio is unavailable on this device."); return; }
    }
    if (write(CHIME_KEY, next)) setChimeEnabled(next);
  };
  const resumeChime = async () => {
    if (!chimeEnabled) return;
    try { audio.current ??= new AudioContext(); await audio.current.resume(); }
    catch { setError("Audio is unavailable on this device."); }
  };
  const alerts = useMemo<BusinessAlert[]>(() => [
    ...items.filter((item) => item.stock_quantity <= (item.min_stock_level ?? item.min_stock_alert)).map((item) => ({ id: `stock:${item.id}:${item.stock_quantity}:${item.min_stock_level ?? item.min_stock_alert}`, title: `Low stock: ${item.name}`, detail: `${formatQuantity(item.stock_quantity)} ${item.unit} remaining · Minimum ${formatQuantity(item.min_stock_level ?? item.min_stock_alert)}`, tab: "inventory" as const })),
    ...parties.filter((party) => party.current_balance > 0).map((party) => ({ id: `credit:${party.id}:${party.current_balance}`, title: `Payment pending: ${party.name}`, detail: String(party.current_balance), tab: "credit_ledger" as const })),
    ...reminders.filter((reminder) => !reminder.completed).sort((a, b) => reminderDueAt(a) - reminderDueAt(b)).map((reminder) => ({ id: `reminder:${reminder.id}:${reminderStatus(reminder, now)}`, title: reminder.title, detail: `${reminderStatus(reminder, now)} · ${displayDate(reminder.date)} ${reminder.time}${reminder.note ? ` · ${reminder.note}` : ""}`, reminderId: reminder.id })),
  ], [items, parties, reminders, now]);
  const unreadCount = alerts.filter((alert) => !readIds.includes(alert.id)).length;
  const markAllRead = () => { const next = alerts.map((alert) => alert.id); if (write(READ_ALERTS_KEY, next)) setReadIds(next); };
  return { reminders, alerts, unreadCount, readIds, chimeEnabled, toggleChime, resumeChime, error, markAllRead, updateReminders };
}

export type NotificationsState = ReturnType<typeof useNotifications>;
