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
    try {
      const list = await api.listBusinessAlerts();
      if (request !== generation.current) return;
      setAlerts(list);
      if (dispatch) {
        try {
          await api.dispatchWindowsNotifications();
          if (request === generation.current) setError("");
        } catch (toastErr) {
          if (request === generation.current) {
            setError("Windows notifications unavailable. " + String(toastErr));
          }
        }
      } else {
        setError("");
      }
    } catch (listErr) {
      if (request === generation.current) setError(String(listErr));
    }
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
