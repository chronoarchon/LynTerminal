import { useState, type FormEvent } from "react";
import { Check, Trash2, Bell, ArrowUpCircle } from "lucide-react";
import type { NotificationsState } from "../hooks/useNotifications";
import { FeatureModal } from "./common/FeatureModal";
import { formatLocalDate } from "../utils/dateUtils";
import { useCurrency } from "../context/CurrencyContext";
import { useAppUpdater } from "../hooks/useAppUpdater";

export function NotificationsCenter({ state, onClose, onNavigate }: { state: NotificationsState; onClose: () => void; onNavigate: (tab: string) => void }) {
  const { formatCurrency } = useCurrency();
  const update = useAppUpdater();
  const [title, setTitle] = useState("");
  const [date, setDate] = useState(formatLocalDate);
  const [time, setTime] = useState("09:00");
  const [note, setNote] = useState("");
  const add = (event: FormEvent) => {
    event.preventDefault();
    if (!title.trim() || !date || !time) return;
    if (state.updateReminders([...state.reminders, { id: crypto.randomUUID(), title: title.trim(), date, time, note: note.trim(), completed: false, notified: false }])) {
      setTitle(""); setNote("");
    }
  };
  return <FeatureModal title="Notifications & Reminders" onClose={onClose}>
    {update.available && <div className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-blue-100 bg-blue-50/60 p-4">
      <div className="flex items-center gap-3"><ArrowUpCircle className="h-5 w-5 text-[#0071E3] shrink-0" /><div>
        <span className="rounded-full bg-white px-2 py-0.5 text-[10px] font-semibold text-[#0071E3]">Update Available</span>
        <p className="mt-1 text-xs text-neutral-600">LynTerminal {update.version} is ready. Back up and update when it suits you.</p>
      </div></div>
      <button type="button" onClick={() => { onNavigate("settings"); onClose(); window.dispatchEvent(new Event("lynterminal_open_software_update")); }} className="text-xs font-semibold text-[#0071E3]">Review Update</button>
    </div>}
    <div className="flex flex-wrap gap-3 items-center justify-between text-xs">
      <button type="button" onClick={state.markAllRead} className="text-[#0071E3] font-semibold">Mark all as read</button>
      <label className="flex items-center gap-2"><input type="checkbox" checked={state.chimeEnabled} onChange={() => { void state.toggleChime(); }} />Chime when due</label>
    </div>
    <p className="text-xs text-neutral-500">Reminder alerts run while the app is open. Open this panel each session to allow an enabled chime to play.</p>
    {state.error && <p role="alert" className="text-xs text-red-600">{state.error}</p>}
    <div className="space-y-2 max-h-72 overflow-y-auto">
      {state.alerts.length === 0 && <div className="p-6 text-center text-neutral-500 text-sm"><Bell className="mx-auto mb-2" size={20} />You’re all caught up.</div>}
      {state.alerts.map((alert) => <div key={alert.id} className={`p-3 rounded-xl border text-xs ${state.readIds.includes(alert.id) ? "border-black/[0.06]" : "bg-blue-50/60 border-blue-100"}`}>
        <div className="flex justify-between gap-3"><p className="font-semibold break-words min-w-0">{alert.title}</p>{alert.tab && <button className="text-[#0071E3] shrink-0" onClick={() => { if (alert.tab) onNavigate(alert.tab); onClose(); }}>View</button>}</div>
        <p className="text-neutral-500 mt-1 break-words">{alert.tab === "credit_ledger" ? `Outstanding: ${formatCurrency(Number(alert.detail))}` : alert.detail}</p>
        {alert.reminderId && <div className="flex gap-3 mt-2"><button className="flex items-center gap-1 text-emerald-700" onClick={() => state.updateReminders(state.reminders.map((reminder) => reminder.id === alert.reminderId ? { ...reminder, completed: true } : reminder))}><Check size={13} />Complete</button><button aria-label={`Delete ${alert.title}`} className="text-red-600" onClick={() => state.updateReminders(state.reminders.filter((reminder) => reminder.id !== alert.reminderId))}><Trash2 size={13} /></button></div>}
      </div>)}
    </div>
    <form onSubmit={add} className="space-y-3 border-t border-black/[0.06] pt-4 text-xs">
      <h3 className="font-semibold text-sm">New reminder</h3>
      <label className="block">Title<input required maxLength={160} value={title} onChange={(event) => setTitle(event.target.value)} className="mt-1 w-full rounded-lg border border-black/10 p-2.5" /></label>
      <div className="grid grid-cols-2 gap-3"><label>Date<input required type="date" value={date} onChange={(event) => setDate(event.target.value)} className="mt-1 w-full rounded-lg border border-black/10 p-2.5" /></label><label>Time<input required type="time" value={time} onChange={(event) => setTime(event.target.value)} className="mt-1 w-full rounded-lg border border-black/10 p-2.5" /></label></div>
      <label className="block">Note<textarea maxLength={1000} value={note} onChange={(event) => setNote(event.target.value)} className="mt-1 w-full rounded-lg border border-black/10 p-2.5" /></label>
      <button type="submit" className="bg-[#0071E3] text-white rounded-full px-4 py-2 font-semibold">Create Reminder</button>
    </form>
    {state.reminders.some((reminder) => reminder.completed) && <details className="text-xs text-neutral-500"><summary>Completed reminders</summary>{state.reminders.filter((reminder) => reminder.completed).map((reminder) => <div key={reminder.id} className="flex justify-between gap-2 py-2"><span className="line-through">{reminder.title}</span><button aria-label={`Delete ${reminder.title}`} onClick={() => state.updateReminders(state.reminders.filter((entry) => entry.id !== reminder.id))}><Trash2 size={14} /></button></div>)}</details>}
  </FeatureModal>;
}
