import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../services/api";
import type { BusinessAlert } from "../types/ledger";
import { unreadAlerts } from "../utils/ledger";

export function useNotifications(enabled: boolean, items: unknown, parties: unknown, invoices: unknown) {
  const [alerts, setAlerts] = useState<BusinessAlert[]>([]);
  const [error, setError] = useState("");
  const generation = useRef(0);

  const scan = useCallback(async (dispatch: boolean) => {
    const request = ++generation.current;
    const [list, toast] = await Promise.allSettled([
      api.listBusinessAlerts(),
      dispatch ? api.dispatchWindowsNotifications() : Promise.resolve(0),
    ]);
    if (request !== generation.current) return;
    if (list.status === "fulfilled") setAlerts(list.value);
    setError(list.status === "rejected" ? String(list.reason)
      : toast.status === "rejected" ? "Windows notifications unavailable. " + String(toast.reason) : "");
  }, []);

  useEffect(() => {
    if (!enabled) { setAlerts([]); return; }
    // Coalesce the item, party and invoice refreshes after a mutation.
    const start = window.setTimeout(() => void scan(true), 100);
    const poll = window.setInterval(() => void scan(true), 60_000);
    return () => { ++generation.current; clearTimeout(start); clearInterval(poll); };
  }, [enabled, items, parties, invoices, scan]);

  const markRead = async (entries: BusinessAlert[]) => {
    const pending = unreadAlerts(entries);
    if (!pending.length) return;
    const results = await Promise.allSettled(pending.map(a => api.markAlertRead(a.event_key)));
    await scan(false);
    if (results.some(r => r.status === "rejected" || !r.value)) setError("Some alerts could not be marked as read.");
  };
  return { alerts, unreadCount: unreadAlerts(alerts).length, error, markRead, markAllRead: () => markRead(alerts) };
}

export type NotificationsState = ReturnType<typeof useNotifications>;
