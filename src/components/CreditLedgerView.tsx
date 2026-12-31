import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { Search, Receipt, RefreshCw, Send } from "lucide-react";
import type { BankAccount, Invoice, InvoiceDetail, Party, Payment, Settings } from "../types";
import { api } from "../services/api";
import { useCurrency } from "../context/CurrencyContext";
import { AppleSelect } from "./common/AppleSelect";
import { FeatureModal } from "./common/FeatureModal";
import { DocumentPreview } from "./common/DocumentPreview";
import { InvoiceDocModal } from "./InvoiceDocModal";
import { displayDate, displayDateTime, formatLocalDate } from "../utils/dateUtils";
import { creditBuyers, buyerCreditInvoices, validateCollection } from "../utils/creditLedger";
import type { BusinessDocument } from "../utils/businessDocuments";

interface CollectionReceipt {
  payment: Payment;
  company: string;
  previousBalance: number;
  remainingBalance: number;
  timestamp: string;
  bankName?: string;
}

interface CreditLedgerViewProps {
  parties: Party[];
  settings: Settings;
  onDataRefresh: () => void | Promise<void>;
  isActive?: boolean;
}

export function CreditLedgerView({ parties, settings, onDataRefresh, isActive = true }: CreditLedgerViewProps) {
  const { formatCurrency } = useCurrency();
  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState("");
  const [invoices, setInvoices] = useState<Invoice[]>([]);
  const [payments, setPayments] = useState<Payment[]>([]);
  const [banks, setBanks] = useState<BankAccount[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState("");
  const [reload, setReload] = useState(0);
  const [collecting, setCollecting] = useState(false);
  const [amount, setAmount] = useState("");
  const [mode, setMode] = useState<"CASH" | "BANK">("CASH");
  const [bankId, setBankId] = useState("");
  const [paymentError, setPaymentError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const submitRef = useRef(false);
  const [receipt, setReceipt] = useState<CollectionReceipt | null>(null);
  const [reminderOpen, setReminderOpen] = useState(false);
  const [detail, setDetail] = useState<InvoiceDetail | null>(null);
  const [openingInvoice, setOpeningInvoice] = useState(false);
  const buyers = useMemo(() => creditBuyers(parties), [parties]);
  const visibleBuyers = buyers.filter((party) => `${party.name} ${party.phone}`.toLowerCase().includes(search.toLowerCase()));
  const selected = buyers.find((party) => party.id === selectedId) ?? null;
  const creditInvoices = selected ? buyerCreditInvoices(invoices, selected.id) : [];
  const refresh = async () => {
    setReload((value) => value + 1);
    try { await onDataRefresh(); }
    catch (error) { setLoadError(`Could not refresh balances: ${String(error)}`); }
  };

  useEffect(() => {
    if (!isActive) return;
    let cancelled = false;
    setLoading(true); setLoadError("");
    Promise.all([api.listInvoices(), api.listBankAccounts(), api.listPayments(selectedId || undefined)]).then(([bills, accounts, entries]) => {
      if (cancelled) return;
      setInvoices(bills); setBanks(accounts); setPayments(entries);
      setBankId((previous) => accounts.some((bank) => bank.id === previous) ? previous : (accounts.find((bank) => bank.is_primary) ?? accounts[0])?.id ?? "");
    }).catch((error: unknown) => { if (!cancelled) setLoadError(`Could not load the credit ledger: ${String(error)}`); }).finally(() => { if (!cancelled) setLoading(false); });
    return () => { cancelled = true; };
  }, [parties, reload, isActive, selectedId]);

  const collect = async (event: FormEvent) => {
    event.preventDefault();
    if (!selected || submitRef.current) return;
    const paid = Number(amount);
    const validation = validateCollection(paid, selected.current_balance);
    if (validation) { setPaymentError(validation); return; }
    if (mode === "BANK" && !banks.some((bank) => bank.id === bankId)) { setPaymentError("Select a bank account."); return; }
    submitRef.current = true; setSubmitting(true); setPaymentError("");
    try {
      // Recheck the authoritative balance before issuing the collection.
      const latest = (await api.listParties()).find((party) => party.id === selected.id);
      if (!latest) throw new Error("This buyer no longer exists. Refresh the ledger.");
      const balanceError = validateCollection(paid, latest.current_balance);
      if (balanceError) throw new Error(balanceError);
      const timestamp = new Date();
      const reference = `RCP-${formatLocalDate(timestamp).replace(/-/g, "")}-${crypto.randomUUID().slice(0, 8).toUpperCase()}`;
      const payment = await api.addPayment({ id: "", party_id: latest.id, party_name: latest.name, invoice_id: null, amount: paid, payment_type: "IN", payment_method: mode, payment_date: formatLocalDate(timestamp), reference, notes: `Credit collection receipt ${reference} · ${timestamp.toISOString()}`, bank_account_id: mode === "BANK" ? bankId : null });
      setReceipt({ payment, company: settings.business_name, previousBalance: latest.current_balance, remainingBalance: Math.round((latest.current_balance - payment.amount) * 100) / 100, timestamp: displayDateTime(timestamp), bankName: mode === "BANK" ? banks.find((bank) => bank.id === bankId)?.account_name : undefined });
      setCollecting(false); setAmount("");
      setReload((value) => value + 1);
      // A refresh failure must never turn a committed collection into a retryable payment.
      try { await onDataRefresh(); } catch { setLoadError("Payment saved. Refresh the page to update balances."); }
    } catch (error) { setPaymentError(String(error)); }
    finally { submitRef.current = false; setSubmitting(false); }
  };

  const receiptDocument: BusinessDocument | null = receipt ? {
    company: receipt.company,
    title: "Payment Receipt",
    rows: [
      { label: "Receipt #", value: receipt.payment.reference }, { label: "Date & Time", value: receipt.timestamp },
      { label: "Buyer Name", value: receipt.payment.party_name }, { label: "Previous Balance", value: formatCurrency(receipt.previousBalance) },
      { label: "Amount Paid", value: formatCurrency(receipt.payment.amount) }, { label: "Payment Mode", value: `${receipt.payment.payment_method}${receipt.bankName ? ` · ${receipt.bankName}` : ""}` },
      { label: "Remaining Balance", value: formatCurrency(receipt.remainingBalance) },
    ], footer: "Payment received. Thank you for your business.",
  } : null;

  const buyerPayments = selected
    ? payments
        .filter((payment) => payment.party_id === selected.id && payment.payment_type === "IN")
        .slice()
        .sort((a, b) => b.payment_date.localeCompare(a.payment_date))
    : [];
  const lastPaid = buyerPayments[0] ?? null;
  const latestCreditBill = creditInvoices
    .slice()
    .sort((a, b) => b.invoice_date.localeCompare(a.invoice_date))[0] ?? null;

  const reminderDocument: BusinessDocument | null =
    selected && reminderOpen
      ? {
          company: settings.business_name,
          title: "Friendly Payment Reminder",
          rows: [
            { label: "Reminder Date", value: displayDate(new Date()) },
            { label: "Buyer Name", value: selected.name },
            { label: "Credit Balance Due", value: formatCurrency(selected.current_balance) },
            {
              label: "Last Bill Date",
              value: latestCreditBill
                ? `${displayDate(latestCreditBill.invoice_date)} (${latestCreditBill.invoice_number})`
                : "Running Credit Balance",
            },
            {
              label: "Last Paid",
              value: lastPaid
                ? `${formatCurrency(lastPaid.amount)} on ${displayDate(lastPaid.payment_date)}`
                : "No prior payments recorded",
            },
          ],
          footer: `Friendly reminder from ${settings.business_name}: your credit balance of ${formatCurrency(selected.current_balance)} is pending. Thank you for your business!`,
        }
      : null;

  return <div className="max-w-7xl mx-auto space-y-5 text-[#1D1D1F]">
    <div className="flex items-center justify-between gap-3"><div><h1 className="text-2xl font-bold tracking-tight">Customer dues &amp; receipts</h1><p className="text-xs text-neutral-500 mt-1">Buyer credit ledger, collections, and payment receipts</p></div><button aria-label="Refresh credit ledger" className="p-2 border border-black/10 rounded-xl bg-white" onClick={refresh}><RefreshCw size={16} /></button></div>
    <div className="grid grid-cols-2 gap-3">{[{ label: "Buyers with Pending Credit", value: buyers.filter((party) => party.current_balance > 0).length }, { label: "Total Receivable", value: formatCurrency(buyers.reduce((sum, party) => sum + Math.max(0, party.current_balance), 0)) }].map((kpi) => <div className="apple-card rounded-2xl p-4" key={kpi.label}><p className="text-xs text-neutral-500">{kpi.label}</p><p className="text-xl font-semibold mt-1">{kpi.value}</p></div>)}</div>
    {loadError && <p role="alert" className="text-sm text-red-600">{loadError}</p>}
    <div className="grid lg:grid-cols-[300px_minmax(0,1fr)] gap-4">
      <section className="apple-card rounded-2xl p-3 space-y-3"><label className="flex items-center gap-2 px-3 py-2 bg-neutral-50 rounded-xl border border-black/[0.06]"><Search size={15} /><input aria-label="Search buyers" placeholder="Search buyers…" value={search} onChange={(event) => setSearch(event.target.value)} className="bg-transparent outline-none min-w-0 w-full text-sm" /></label>
        <div className="max-h-[60vh] overflow-y-auto space-y-1">{visibleBuyers.map((party) => <button key={party.id} onClick={() => { setSelectedId(party.id); setPaymentError(""); }} className={`w-full p-3 rounded-xl text-left ${selectedId === party.id ? "bg-blue-50" : "hover:bg-neutral-50"}`}><span className="block text-sm font-semibold truncate">{party.name}</span><span className={`text-xs ${party.current_balance > 0 ? "text-orange-600" : "text-neutral-500"}`}>{formatCurrency(party.current_balance)}</span></button>)}{!visibleBuyers.length && <p className="p-4 text-xs text-neutral-500">No matching buyers.</p>}</div>
      </section>
      <section className="apple-card rounded-2xl p-5 min-w-0 space-y-4">{selected ? <>
        <div className="flex flex-wrap justify-between gap-3"><div><h2 className="font-semibold text-lg">{selected.name}</h2><p className="text-xs text-neutral-500">Balance: {formatCurrency(selected.current_balance)}</p></div><div className="flex flex-wrap items-center gap-2"><button disabled={selected.current_balance <= 0 || loading || !!loadError} onClick={() => setReminderOpen(true)} className="flex items-center gap-1.5 rounded-full bg-white border border-black/10 hover:bg-neutral-50 text-[#1D1D1F] px-3.5 py-2 text-xs font-semibold disabled:opacity-40 cursor-pointer"><Send size={14} />Friendly Reminder</button><button disabled={selected.current_balance <= 0 || loading || !!loadError} onClick={() => { setCollecting(true); setAmount(""); setMode("CASH"); setPaymentError(""); }} className="flex items-center gap-2 rounded-full bg-[#0071E3] text-white px-4 py-2 text-xs font-semibold disabled:opacity-40 cursor-pointer"><Receipt size={15} />Collect Payment & Generate Receipt</button></div></div>
        <h3 className="text-sm font-semibold">Credit Bills & Invoices</h3>
        {loading ? <p role="status" className="text-xs text-neutral-500">Loading ledger…</p> : <div className="overflow-x-auto"><table className="w-full text-xs text-left"><thead className="text-neutral-500 border-b border-black/10"><tr>{["Invoice", "Date", "Total", "Paid", "Balance", "Status"].map((label) => <th key={label} className="py-3 pr-4">{label}</th>)}</tr></thead><tbody>{creditInvoices.map((invoice) => { const collectible = invoice.status === "RETURNED" || invoice.status === "CANCELLED" || invoice.invoice_type === "RETURN" ? 0 : Math.max(0, invoice.total_amount - invoice.paid_amount); return <tr key={invoice.id} className="border-b border-black/[0.05]"><td className="py-3 pr-4"><button disabled={openingInvoice} className="text-[#0071E3] font-semibold" onClick={async () => { setOpeningInvoice(true); try { setDetail(await api.getInvoice(invoice.id)); } catch (error) { setLoadError(`Could not open invoice: ${String(error)}`); } finally { setOpeningInvoice(false); } }}>{invoice.invoice_number}</button></td><td className="pr-4 whitespace-nowrap">{displayDate(invoice.invoice_date)}</td><td className="pr-4">{formatCurrency(invoice.total_amount)}</td><td className="pr-4">{formatCurrency(invoice.paid_amount)}</td><td className="pr-4">{formatCurrency(collectible)}</td><td>{invoice.status}</td></tr>; })}</tbody></table>{!creditInvoices.length && <p className="py-6 text-xs text-neutral-500">No credit invoices stored for this buyer. Opening balances can still be collected.</p>}</div>}
        <h3 className="text-sm font-semibold pt-2">Payment History</h3><div className="space-y-2">{payments.filter((payment) => payment.party_id === selected.id && payment.payment_type === "IN").map((payment) => <div key={payment.id} className="flex flex-wrap justify-between gap-2 text-xs border-b border-black/[0.05] py-2"><span>{displayDate(payment.payment_date)} · {payment.reference || "Payment"} · {payment.payment_method}</span><span className="font-semibold text-emerald-700">{formatCurrency(payment.amount)}</span></div>)}</div>
      </> : <p className="text-sm text-neutral-500 text-center py-20">Select a buyer to inspect their credit ledger.</p>}</section>
    </div>
    {collecting && selected && <FeatureModal title="Collect Payment & Generate Receipt" onClose={() => { if (!submitting) setCollecting(false); }}><form onSubmit={collect} className="space-y-4 text-sm"><p>{selected.name} · Outstanding {formatCurrency(selected.current_balance)}</p>
      <label className="block">Amount Paid<input autoFocus required type="number" min="0.01" step="0.01" max={selected.current_balance} value={amount} onChange={(event) => setAmount(event.target.value)} className="block w-full mt-1 p-3 border border-black/10 rounded-xl" /></label>
      <label className="block">Payment Mode<AppleSelect value={mode} onChange={(value) => setMode(value === "BANK" ? "BANK" : "CASH")} options={[{ value: "CASH", label: "Cash" }, { value: "BANK", label: "Bank" }]} /></label>
      {mode === "BANK" && <label className="block">Bank Account<AppleSelect value={bankId} onChange={setBankId} options={banks.map((bank) => ({ value: bank.id, label: bank.account_name }))} />{!banks.length && <span className="text-xs text-red-600">Add a bank account in Settings first.</span>}</label>}
      <p className="text-xs text-neutral-500">Remaining Balance: {formatCurrency(Math.max(0, selected.current_balance - (Number(amount) || 0)))}</p>
      {paymentError && <p role="alert" className="text-red-600 text-xs">{paymentError}</p>}<button disabled={submitting || (mode === "BANK" && !banks.length)} className="rounded-full bg-[#0071E3] text-white px-5 py-2.5 text-xs font-semibold disabled:opacity-50">{submitting ? "Recording…" : "Collect Payment & Generate Receipt"}</button>
    </form></FeatureModal>}
    {receipt && receiptDocument && <FeatureModal title="Receipt Generator" onClose={() => setReceipt(null)}><DocumentPreview document={receiptDocument} filename={receipt.payment.reference} share /></FeatureModal>}
    {reminderOpen && reminderDocument && selected && <FeatureModal title="Friendly Payment Reminder" onClose={() => setReminderOpen(false)}><DocumentPreview document={reminderDocument} filename={`REMINDER-${selected.name.replace(/\s+/g, "_")}`} share /></FeatureModal>}
    {detail && <InvoiceDocModal invoiceDetail={detail} settings={settings} onClose={() => setDetail(null)} />}
  </div>;
}
