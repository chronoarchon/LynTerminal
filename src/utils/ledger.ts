import type { Invoice, Party } from "../types";
import type { BusinessAlert, MutationLine } from "../types/ledger";
import { displayDate } from "./dateUtils";

const rupees = new Intl.NumberFormat("en-IN", { style: "currency", currency: "INR" });
export const inr = (amount: number) => rupees.format(amount);
export const paise = (value: number) => Math.sign(value) * Math.round(Math.abs(value) * 100);

export function alertText(alert: BusinessAlert) {
  const body = alert.body.replace(/([\d.]+) (outstanding|payable)$/, (_, amount, label) =>
    inr(Number(amount)) + " " + label);
  return body + " · " + displayDate(alert.occurrence_date);
}

export function alertTab(kind: string) {
  if (kind === "LOW_STOCK") return "inventory";
  if (kind.startsWith("SUPPLIER_")) return "gst_credit";
  if (kind.startsWith("PAYMENT_")) return "credit_ledger";
  return "invoices";
}

export function unreadAlerts(alerts: BusinessAlert[]) {
  return alerts.filter(a => !a.read_at);
}

// Match ledger/tax.rs, including cumulative allocation of a header discount.
export function calculateLines(lines: MutationLine[], discount: number, inclusive = false, reverse = false) {
  const bases = lines.map(line => {
    const gross = line.quantity * line.unit_price;
    const net = gross - paise(gross * line.discount_percent / 100) / 100;
    const divisor = inclusive ? 1 + (line.tax_rate + (line.cess_rate || 0)) / 100 : 1;
    return { base: paise(net / divisor), gross: paise(net) };
  });
  const subtotal = bases.reduce((sum, line) => sum + line.base, 0);
  let accumulated = 0, allocated = 0;
  return lines.map((line, i) => {
    accumulated += bases[i].base;
    const target = Math.round(accumulated * paise(discount) / Math.max(1, subtotal));
    const net = bases[i].base - (target - allocated);
    allocated = target;
    const cess = Math.round(net * (line.cess_rate || 0) / 100);
    const gst = inclusive && !discount ? Math.max(0, bases[i].gross - net - cess)
      : Math.round(net * line.tax_rate / 100);
    return { taxable: net / 100, tax: (gst + cess) / 100, total: (net + (reverse ? 0 : gst + cess)) / 100 };
  });
}

export function accountBalance(party: Party | undefined, invoices: Invoice[]) {
  const open = party?.party_type === "CUSTOMER" ? invoices.filter(i =>
    i.party_id === party.id && i.invoice_type === "SALE" && !["CANCELLED","RETURNED"].includes(i.status)
    && paise(i.total_amount) > paise(i.paid_amount)) : [];
  const dues = open.reduce((s, i) => s + paise(i.total_amount) - paise(i.paid_amount), 0);
  const residual = paise(party?.current_balance || 0) - dues;
  const opening = Math.max(0, residual);
  return { ids: open.map(i => i.id), opening, previous: (dues + opening) / 100, advance: Math.max(0, -residual) / 100 };
}

export function allocateTender(current: number, previous: number, advance: number, tender: number) {
  const credit = Math.min(paise(current), paise(advance));
  const total = paise(current) + paise(previous) - credit;
  const paid = Math.max(0, Math.min(total, paise(tender)));
  const oldPaid = Math.min(paid, paise(previous));
  return { total: total / 100, paid: paid / 100, oldPaid: oldPaid / 100, newPaid: (paid - oldPaid) / 100,
    credit: credit / 100, due: (total - paid) / 100 };
}
