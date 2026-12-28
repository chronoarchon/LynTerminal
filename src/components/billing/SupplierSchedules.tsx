import { useEffect, useState } from "react";
import type { Party, Invoice } from "../../types";
import type { SupplierSchedule } from "../../types/ledger";
import { displayDate, formatLocalDate } from "../../utils/dateUtils";
import { inr } from "../../utils/ledger";
import { api } from "../../services/api";
import { FeatureModal } from "../common/FeatureModal";
import { action, card, field, frequencies, primary, ScheduleFields } from "./Fields";

export function SupplierSchedules({ parties, invoices, onRefresh, search }: {
  parties: Party[]; invoices: Invoice[]; onRefresh: () => void; search: string;
}) {
  const [schedules, setSchedules] = useState<SupplierSchedule[]>([]);
  const [selection, select] = useState<SupplierSchedule>();
  const [pay, setPay] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    api.listSupplierCreditSchedules().then(rows => {
      if (current) setSchedules(rows.filter(s => s.status === "ACTIVE" && s.balance_due > 0));
    }).catch(e => { if (current) setError(String(e)); });
    return () => { current = false; };
  }, [parties, invoices]);
  const name = (s: SupplierSchedule) => parties.find(p => p.id === s.party_id)?.name || "Supplier";
  const bill = (s: SupplierSchedule) => invoices.find(i => i.id === s.invoice_id);
  const visible = schedules.filter(s => name(s).toLowerCase().includes(search.trim().toLowerCase()));
  if (!visible.length && !error && !selection) return null;
  return <section className={card + " text-xs"}>
    <h3 className="font-semibold text-sm">Supplier payment schedules</h3>
    {!selection && error && <p role="alert" className="text-red-700">{error}</p>}
    <div className="max-h-60 overflow-auto divide-y divide-neutral-100">
      {visible.map(s => <div key={s.id} className="flex flex-wrap items-center gap-2 py-2">
        <strong>{name(s)} · {bill(s)?.invoice_number}</strong>
        <span className="bg-blue-50 rounded-full px-2 py-1 text-blue-800">{s.frequency === "CUSTOM" ? "Every " + s.interval_days + " days" : frequencies[s.frequency]}</span>
        <span>Next due {displayDate(s.next_due_date)} · {inr(Math.min(s.balance_due, s.installment_paise ? s.installment_paise / 100 : s.balance_due))}</span>
        {s.next_due_date < formatLocalDate() && <strong className="text-red-700">Overdue</strong>}
        <button className={action + " ml-auto"} onClick={() => { setError(""); select(s); setPay(false); }}>Edit schedule</button>
        <button className={action} onClick={() => { setError(""); select(s); setPay(true); }}>Pay Supplier</button>
      </div>)}
    </div>
    {selection && <FeatureModal title={(pay ? "Pay Supplier" : "Edit schedule") + " · " + name(selection)} onClose={() => { if (!busy) select(undefined); }}>
      <form className="space-y-4 text-xs" onSubmit={async e => {
        e.preventDefault();
        const data = new FormData(e.currentTarget);
        const s = selection;
        setBusy(true);
        try {
          if (pay) await api.recordPayment({
            id: "", party_id: s.party_id, party_name: name(s), invoice_id: s.invoice_id,
            payment_type: "OUT", amount: Number(data.get("amount")), payment_method: String(data.get("method")),
            payment_date: formatLocalDate(), reference: bill(s)?.invoice_number || "", notes: "Scheduled supplier payment",
          });
          else await api.updateSupplierCreditSchedule(s.invoice_id, {
            frequency: s.frequency, interval_days: s.interval_days, installment_paise: s.installment_paise,
            first_due_date: s.next_due_date, anchor_day: s.anchor_day ?? Number(s.first_due_date.slice(8, 10)),
          });
          select(undefined);
          setError("");
          onRefresh();
        } catch (err) { setError(String(err)); } finally { setBusy(false); }
      }}>
        <p>{bill(selection)?.invoice_number} · Balance {inr(selection.balance_due)}</p>
        {pay ? <>
          <label className="block">Amount<input className={field} name="amount" type="number" min="0.01" step="0.01" required max={selection.balance_due}
            defaultValue={Math.min(selection.balance_due, selection.installment_paise ? selection.installment_paise / 100 : selection.balance_due)}/></label>
          <label className="block">Method<select className={field} name="method"><option>CASH</option><option>UPI</option><option>BANK</option></select></label>
        </> : <ScheduleFields min={bill(selection)?.invoice_date.slice(0,10)} value={{ ...selection, first_due_date: selection.next_due_date }}
          onChange={v => {
            const dateChanged = v.first_due_date !== selection.next_due_date;
            select({ ...selection, ...v, next_due_date: v.first_due_date, anchor_day: dateChanged ? Number(v.first_due_date.slice(8, 10)) : selection.anchor_day });
          }}/>}
        {error && <p role="alert" className="text-red-700">{error}</p>}
        <button className={primary} disabled={busy}>{pay ? "Pay Supplier" : "Save schedule"}</button>
      </form>
    </FeatureModal>}
  </section>;
}
