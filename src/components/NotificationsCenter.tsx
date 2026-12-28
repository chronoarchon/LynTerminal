import { Bell, ArrowUpCircle } from "lucide-react";
import { alertTab, alertText } from "../utils/ledger";
import type { NotificationsState } from "../hooks/useNotifications";
import { FeatureModal } from "./common/FeatureModal";
import { useAppUpdater } from "../hooks/useAppUpdater";

export function NotificationsCenter({ state, onClose, onNavigate }: { state: NotificationsState; onClose: () => void; onNavigate: (tab: string) => void }) {
  const update = useAppUpdater();
  return <FeatureModal title="Notifications" onClose={onClose}>
    {update.available && <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-blue-100 bg-blue-50/60 p-4">
      <div className="flex items-center gap-3"><ArrowUpCircle className="h-5 w-5 text-[#0071E3] shrink-0" /><div>
        <span className="rounded-full bg-white px-2 py-0.5 text-[10px] font-semibold text-[#0071E3]">Update Available</span>
        <p className="mt-1 text-xs text-neutral-600">LynTerminal {update.version} is ready. Back up and update when it suits you.</p>
      </div></div>
      <button type="button" onClick={() => { onNavigate("settings"); onClose(); window.dispatchEvent(new Event("lynterminal_open_software_update")); }} className="text-xs font-semibold text-[#0071E3]">Review Update</button>
    </div>}
    <p className="text-xs leading-relaxed text-neutral-600">Live alerts and Windows toast notifications cover low stock, pending and overdue customer payments, and supplier credit schedules. Windows notification settings control banners.</p>
    <button disabled={!state.unreadCount} onClick={state.markAllRead} className="text-xs text-blue-700 font-semibold disabled:text-neutral-400">Mark all as read</button>
    {state.error && <p role="alert" className="text-xs text-red-600">{state.error}</p>}
    {!state.alerts.length && !state.error && <p className="text-center text-sm text-neutral-500"><Bell className="mx-auto mb-2" size={20}/>You’re all caught up.</p>}
    {state.alerts.map(alert => {
      const view = (tab: string) => { void state.markRead([alert]); onNavigate(tab); onClose(); };
      return <article key={alert.event_key} className={alert.read_at ? "rounded-xl border border-neutral-200 p-3 text-xs" : "rounded-xl border border-blue-100 bg-blue-50 p-3 text-xs"}>
        <h3 className="font-semibold">{alert.title}</h3>
        <p className="my-2 break-words text-neutral-600">{alertText(alert)}</p>
        <div className="flex flex-wrap gap-4 font-semibold text-blue-700">
          <button onClick={() => view(alertTab(alert.event_type))}>View</button>
          {alert.event_type !== "LOW_STOCK" && <button onClick={() => view("invoices")}>Sales &amp; Invoices</button>}
          {!alert.read_at && <button onClick={() => state.markRead([alert])}>Mark as read</button>}
        </div>
      </article>;
    })}
  </FeatureModal>;
}
