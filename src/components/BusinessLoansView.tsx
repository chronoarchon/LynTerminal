import React, { useCallback, useEffect, useRef, useState } from "react";
import { Landmark, Plus, ArrowDownLeft, ArrowUpRight, RefreshCw } from "lucide-react";
import { api } from "../services/api";
import type { BankAccount, BusinessLoan, LoanTransactionPayload } from "../types";
import type { Settings } from "../types";
import { getLocalDateString } from "../utils/date";

interface Props { settings: Settings; onRefresh: () => void; }
const money = (value: number, symbol: string) => `${symbol}${(Number.isFinite(value) ? value : 0).toLocaleString("en-IN", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
const makeEmptyLoan = () => ({ loan_name: "", lender_name: "", principal_amount: "", interest_rate: "", monthly_emi: "", disbursed_date: getLocalDateString(), due_date: "", notes: "" });

export const BusinessLoansView: React.FC<Props> = ({ settings, onRefresh }) => {
  const [loans, setLoans] = useState<BusinessLoan[]>([]);
  const [banks, setBanks] = useState<BankAccount[]>([]);
  const [history, setHistory] = useState<Record<string, { id: string; transaction_type: string; amount: number; principal_amount: number; interest_amount: number; notes: string }[]>>({});
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [form, setForm] = useState(makeEmptyLoan);
  const [fundingAccount, setFundingAccount] = useState("");
  const [transaction, setTransaction] = useState<{ loanId: string; type: "DRAWDOWN" | "REPAYMENT"; amount: string; interestAmount: string; account: "CASH" | "BANK"; bankId: string; notes: string } | null>(null);
  const [saving, setSaving] = useState(false);
  const savingRef = useRef(false);
  const refresh = useCallback(async () => {
    setLoading(true); setError("");
    try { const [nextLoans, nextBanks] = await Promise.all([api.listBusinessLoans(), api.listBankAccounts()]); const entries = await Promise.all(nextLoans.map(async (loan) => [loan.id, await api.listBusinessLoanTransactions(loan.id)] as const)); setLoans(nextLoans); setBanks(nextBanks); setHistory(Object.fromEntries(entries)); }
    catch (e) { setError(String(e)); }
    finally { setLoading(false); }
  }, []);
  useEffect(() => { void refresh(); }, [refresh]);

  const createLoan = async (event: React.FormEvent) => {
    event.preventDefault();
    if (savingRef.current) return;
    savingRef.current = true;
    setSaving(true); setError("");
    try {
      const principal = Number(form.principal_amount), rate = Number(form.interest_rate || 0), emi = Number(form.monthly_emi || 0);
      if (!form.loan_name.trim() || !form.lender_name.trim() || !Number.isFinite(principal) || principal <= 0 || !Number.isFinite(rate) || rate < 0 || !Number.isFinite(emi) || emi < 0) throw new Error("Enter a loan name, lender, positive principal, and valid rate/EMI.");
      if (form.due_date && form.disbursed_date && form.due_date < form.disbursed_date) throw new Error("Due date cannot be earlier than disbursed date.");
      if (!fundingAccount) throw new Error("Choose where the loan funds were received.");
      await api.createBusinessLoanWithDrawdown({
        loan_name: form.loan_name.trim(),
        lender_name: form.lender_name.trim(),
        principal_amount: principal,
        interest_rate: rate,
        monthly_emi: emi,
        disbursed_date: form.disbursed_date,
        due_date: form.due_date,
        notes: form.notes.trim(),
        account_type: fundingAccount === "CASH" ? "CASH" : "BANK",
        bank_account_id: fundingAccount === "CASH" ? null : fundingAccount,
      });
      setForm(makeEmptyLoan()); setFundingAccount("");
      await refresh(); onRefresh();
    } catch (e) { setError(String(e)); } finally { savingRef.current = false; setSaving(false); }
  };
  const postTransaction = async (event: React.FormEvent) => {
    event.preventDefault(); if (!transaction || savingRef.current) return;
    savingRef.current = true;
    setSaving(true); setError("");
    try {
      const amount = Number(transaction.amount || 0);
      const interest = transaction.type === "REPAYMENT" ? Number(transaction.interestAmount || 0) : 0;
      if (!Number.isFinite(amount) || amount < 0 || !Number.isFinite(interest) || interest < 0) {
        throw new Error("Principal and interest amounts cannot be negative.");
      }
      if (transaction.type === "DRAWDOWN" && amount <= 0) {
        throw new Error("Drawdown amount must be greater than zero.");
      }
      if (transaction.type === "REPAYMENT" && amount + interest <= 0) {
        throw new Error("Repayment principal or interest must be greater than zero.");
      }
      if (transaction.account === "BANK" && !transaction.bankId) {
        throw new Error("Select a bank account.");
      }
      const targetLoan = loans.find((l) => l.id === transaction.loanId);
      if (!targetLoan) {
        setError("Selected loan could not be found. Please refresh and try again.");
        return;
      }
      if (transaction.type === "REPAYMENT" && amount > targetLoan.current_balance + 0.01) {
        setError(`Principal repaid exceeds outstanding loan balance (${money(targetLoan.current_balance, settings.currency_symbol)}).`);
        return;
      }
      const payload: LoanTransactionPayload = { loan_id: transaction.loanId, transaction_type: transaction.type, amount, interest_amount: interest, account_type: transaction.account, bank_account_id: transaction.account === "BANK" ? transaction.bankId : null, notes: transaction.notes.trim() };
      await api.recordLoanTransaction(payload); setTransaction(null); await refresh(); onRefresh();
    } catch (e) { setError(String(e)); } finally { savingRef.current = false; setSaving(false); }
  };

  const activeBalance = loans.filter((l) => l.status === "ACTIVE").reduce((sum, l) => sum + l.current_balance, 0);
  return <section className="max-w-6xl mx-auto space-y-5 text-[#1D1D1F]">
    <header className="flex items-center justify-between gap-3"><div><p className="text-xs font-semibold uppercase tracking-widest text-[#86868B]">Finance</p><h1 className="text-2xl font-bold tracking-tight">Business Loans</h1><p className="text-sm text-[#6E6E73] mt-1">Track loan balances, drawdowns, and repayments against cash or bank accounts.</p></div><button onClick={() => void refresh()} className="rounded-xl border border-black/10 bg-white p-2.5" aria-label="Refresh loans"><RefreshCw className="h-4 w-4" /></button></header>
    {error && <div role="alert" className="rounded-xl border border-red-200 bg-red-50 p-3 text-sm text-red-700">{error}</div>}
    <div className="grid gap-3 sm:grid-cols-3"><div className="rounded-2xl border border-black/[.08] bg-white p-4"><div className="text-xs text-[#86868B]">Outstanding balance</div><div className="mt-1 text-2xl font-bold">{money(activeBalance, settings.currency_symbol)}</div></div><div className="rounded-2xl border border-black/[.08] bg-white p-4"><div className="text-xs text-[#86868B]">Active loans</div><div className="mt-1 text-2xl font-bold">{loans.filter((l) => l.status === "ACTIVE").length}</div></div><div className="rounded-2xl border border-black/[.08] bg-white p-4"><div className="text-xs text-[#86868B]">Paid off</div><div className="mt-1 text-2xl font-bold">{loans.filter((l) => l.status === "PAID_OFF").length}</div></div></div>
    <div className="grid gap-5 lg:grid-cols-[1.2fr_.8fr]">
      <div className="rounded-2xl border border-black/[.08] bg-white p-4 sm:p-5"><h2 className="mb-4 font-semibold">Loan register</h2>{loading ? <p className="text-sm text-[#86868B]">Loading loans…</p> : loans.length === 0 ? <div className="py-10 text-center text-sm text-[#86868B]"><Landmark className="mx-auto mb-2 h-7 w-7" />No loans recorded yet.</div> : <div className="space-y-3">{loans.map((loan) => <article key={loan.id} className="rounded-xl border border-black/[.08] p-4"><div className="flex flex-wrap items-start justify-between gap-2"><div><h3 className="font-semibold">{loan.loan_name}</h3><p className="text-xs text-[#86868B]">{loan.lender_name} · {loan.interest_rate}% annual interest</p></div><span className={`rounded-full px-2 py-1 text-[10px] font-bold ${loan.status === "ACTIVE" ? "bg-amber-50 text-amber-700" : "bg-emerald-50 text-emerald-700"}`}>{loan.status.replace("_", " ")}</span></div><div className="mt-4 grid grid-cols-2 gap-3 text-sm sm:grid-cols-3"><div><div className="text-[11px] text-[#86868B]">Outstanding</div><b>{money(loan.current_balance, settings.currency_symbol)}</b></div><div><div className="text-[11px] text-[#86868B]">Principal</div><b>{money(loan.principal_amount, settings.currency_symbol)}</b></div><div><div className="text-[11px] text-[#86868B]">Monthly EMI</div><b>{money(loan.monthly_emi, settings.currency_symbol)}</b></div></div><div className="mt-3 flex flex-wrap gap-2"><button disabled={loan.status !== "ACTIVE"} onClick={() => setTransaction({ loanId: loan.id, type: "REPAYMENT", amount: "", interestAmount: "", account: banks.length ? "BANK" : "CASH", bankId: banks.find((b) => b.is_primary)?.id || banks[0]?.id || "", notes: "Loan repayment" })} className="inline-flex items-center gap-1 rounded-lg bg-[#F5F5F7] px-3 py-2 text-xs font-semibold disabled:opacity-40"><ArrowUpRight className="h-3.5 w-3.5" />Repayment</button><button disabled={loan.status !== "ACTIVE"} onClick={() => setTransaction({ loanId: loan.id, type: "DRAWDOWN", amount: "", interestAmount: "", account: banks.length ? "BANK" : "CASH", bankId: banks.find((b) => b.is_primary)?.id || banks[0]?.id || "", notes: "Additional loan drawdown" })} className="inline-flex items-center gap-1 rounded-lg bg-[#F5F5F7] px-3 py-2 text-xs font-semibold disabled:opacity-40"><ArrowDownLeft className="h-3.5 w-3.5" />Drawdown</button></div>{(history[loan.id] || []).length > 0 && <div className="mt-3 border-t border-black/[.06] pt-2"><p className="mb-1 text-[10px] font-semibold uppercase tracking-wide text-[#86868B]">Recent activity</p>{(history[loan.id] || []).slice(0, 3).map((tx) => <div key={tx.id} className="flex justify-between gap-2 py-1 text-xs"><span className="truncate">{tx.transaction_type === "DRAWDOWN" ? "Drawdown" : "Repayment"} · Principal {money(tx.principal_amount, settings.currency_symbol)}{tx.interest_amount > 0 ? ` · Interest ${money(tx.interest_amount, settings.currency_symbol)}` : ""}</span><b>{money(tx.amount, settings.currency_symbol)}</b></div>)}</div>}</article>)}</div>}</div>
      <div className="space-y-5"><form onSubmit={createLoan} className="rounded-2xl border border-black/[.08] bg-white p-4 sm:p-5"><h2 className="mb-4 flex items-center gap-2 font-semibold"><Plus className="h-4 w-4" />Add a loan</h2><div className="grid gap-3 sm:grid-cols-2">{[["Loan name", "loan_name"], ["Lender", "lender_name"], ["Principal amount", "principal_amount"], ["Annual interest %", "interest_rate"], ["Monthly EMI", "monthly_emi"]].map(([label,key]) => <label key={key} className="text-xs font-medium text-[#6E6E73]">{label}<input required={key === "loan_name" || key === "lender_name" || key === "principal_amount"} type={key.includes("amount") || key === "interest_rate" || key === "monthly_emi" ? "number" : "text"} min={key === "principal_amount" ? "0.01" : "0"} step="0.01" value={form[key as keyof typeof form]} onChange={(e) => setForm((f) => ({ ...f, [key]: e.target.value }))} className="mt-1 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black" /></label>)}<label className="text-xs font-medium text-[#6E6E73]">Disbursed date<input type="date" value={form.disbursed_date} onChange={(e) => setForm((f) => ({ ...f, disbursed_date: e.target.value }))} className="mt-1 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black" /></label><label className="text-xs font-medium text-[#6E6E73]">Due date<input type="date" value={form.due_date} onChange={(e) => setForm((f) => ({ ...f, due_date: e.target.value }))} className="mt-1 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black" /></label></div><label className="mt-3 block text-xs font-medium text-[#6E6E73]">Funds received into<select required value={fundingAccount} onChange={(e) => setFundingAccount(e.target.value)} className="mt-1 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black"><option value="">Choose cash or bank account</option><option value="CASH">Cash drawer</option>{banks.map((b) => <option key={b.id} value={b.id}>{b.account_name} · {b.bank_name}</option>)}</select></label><label className="mt-3 block text-xs font-medium text-[#6E6E73]">Notes<textarea value={form.notes} onChange={(e) => setForm((f) => ({ ...f, notes: e.target.value }))} className="mt-1 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black" rows={2} /></label><button disabled={saving} className="mt-4 w-full rounded-xl bg-[#132340] px-4 py-2.5 text-sm font-semibold text-white disabled:opacity-50">{saving ? "Saving…" : "Save loan"}</button></form>
      {transaction && <form onSubmit={postTransaction} className="rounded-2xl border border-black/[.08] bg-white p-4 sm:p-5"><h2 className="mb-3 font-semibold">{transaction.type === "REPAYMENT" ? "Record repayment" : "Record drawdown"}</h2><label className="block text-xs font-medium text-[#6E6E73]">{transaction.type === "REPAYMENT" ? "Principal repaid" : "Drawdown amount"}<input required={transaction.type === "DRAWDOWN"} type="number" min={transaction.type === "REPAYMENT" ? "0" : "0.01"} step="0.01" value={transaction.amount} onChange={(e) => setTransaction({ ...transaction, amount: e.target.value })} className="mt-1 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black" /></label>{transaction.type === "REPAYMENT" && <label className="mt-3 block text-xs font-medium text-[#6E6E73]">Interest paid<input type="number" min="0" step="0.01" value={transaction.interestAmount} onChange={(e) => setTransaction({ ...transaction, interestAmount: e.target.value })} className="mt-1 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black" /></label>}<div className="mt-3 grid grid-cols-2 gap-2"><select value={transaction.account} onChange={(e) => setTransaction({ ...transaction, account: e.target.value as "CASH" | "BANK" })} className="rounded-lg border border-black/10 px-3 py-2 text-sm text-black"><option value="BANK">Bank account</option><option value="CASH">Cash drawer</option></select>{transaction.account === "BANK" && <select value={transaction.bankId} onChange={(e) => setTransaction({ ...transaction, bankId: e.target.value })} required className="rounded-lg border border-black/10 px-3 py-2 text-sm text-black">{banks.map((b) => <option key={b.id} value={b.id}>{b.account_name} · {b.bank_name}</option>)}</select>}</div><input value={transaction.notes} onChange={(e) => setTransaction({ ...transaction, notes: e.target.value })} placeholder="Notes" className="mt-3 w-full rounded-lg border border-black/10 px-3 py-2 text-sm text-black" /><div className="mt-3 flex gap-2"><button disabled={saving} className="flex-1 rounded-xl bg-[#132340] px-4 py-2 text-sm font-semibold text-white">Post transaction</button><button type="button" onClick={() => setTransaction(null)} className="rounded-xl border border-black/10 px-4 py-2 text-sm">Cancel</button></div></form>}</div>
    </div>
  </section>;
};
