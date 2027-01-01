import { useId } from "react";
import { CalendarDays } from "lucide-react";
import { displayDate } from "../../utils/dateUtils";
import type { ScheduleInput } from "../../types/ledger";
import { paise } from "../../utils/ledger";

export const field = "block mt-1 w-full min-w-0 rounded-lg border border-neutral-200 bg-white px-2.5 py-2 text-xs font-normal text-neutral-900 focus:border-blue-500 disabled:bg-neutral-100";
export const action = "rounded-lg bg-blue-50 px-3 py-2 text-xs font-semibold text-blue-700 hover:bg-blue-100 disabled:opacity-50";
export const primary = "rounded-xl bg-[#132340] px-4 py-2.5 text-sm font-semibold text-white hover:bg-blue-700 disabled:opacity-50";
export const card = "rounded-2xl border border-black/[0.07] bg-white p-4 shadow-xs space-y-3";

export function DateField({ label, value, onChange, min }: {
  label: string; value: string; onChange: (value: string) => void; min?: string;
}) {
  return <label>{label}
    <span className={field + " relative flex items-center justify-between focus-within:ring-2 focus-within:ring-blue-500"}>
      {displayDate(value)}<CalendarDays size={15}/>
      <input type="date" required min={min} value={value} aria-label={label}
        className="absolute inset-0 w-full h-full opacity-0 cursor-pointer"
        onClick={e => e.currentTarget.showPicker?.()} onChange={e => onChange(e.target.value)}/>
    </span>
  </label>;
}

export function RateField({ value, onChange }: { value: number; onChange: (rate: number) => void }) {
  const id = useId();
  return <label>GST %
    <input className={field} type="number" min="0" max="100" step="any" list={id}
      value={value || ""} placeholder="0" onChange={e => onChange(Number(e.target.value))}/>
    <datalist id={id}>{[0,5,12,18,28].map(r => <option key={r} value={r}/>)}</datalist>
  </label>;
}

export const frequencies = {
  DAILY: "Daily", EVERY_3_DAYS: "Every 3 days", WEEKLY: "Weekly",
  MONTHLY: "Monthly", CUSTOM: "Custom X days", ONCE: "Specific date",
};
export function ScheduleFields({ value, onChange, min }: {
  value: ScheduleInput; onChange: (next: ScheduleInput) => void; min?: string;
}) {
  return <fieldset className="grid gap-3 sm:grid-cols-2">
    <legend className="mb-2 font-semibold">Supplier credit payment schedule</legend>
    <label>Frequency
      <select className={field} value={value.frequency} onChange={e => {
        const frequency = e.target.value as ScheduleInput["frequency"];
        onChange({ ...value, frequency, interval_days: frequency === "CUSTOM" ? 1 : undefined });
      }}>{Object.entries(frequencies).map(([key,label]) => <option key={key} value={key}>{label}</option>)}</select>
    </label>
    {value.frequency === "CUSTOM" && <label>Every X days<input className={field} required type="number" min={1} max={36500}
      value={value.interval_days || ""} onChange={e => onChange({ ...value, interval_days: Number(e.target.value) })}/></label>}
    <DateField label="Next payment due" min={min} value={value.first_due_date} onChange={first_due_date => onChange({ ...value, first_due_date })}/>
    <label>Installment amount (optional)<input type="number" className={field} min="0.01" step="0.01"
      value={value.installment_paise ? value.installment_paise / 100 : ""}
      onChange={e => onChange({ ...value, installment_paise: e.target.value ? paise(Number(e.target.value)) : undefined })}/></label>
  </fieldset>;
}
