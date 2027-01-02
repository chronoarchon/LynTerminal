import React, { useRef, useState } from "react";
import {
  ArrowUpRight,
  X,
} from "lucide-react";
import { CurrencyIcon } from "./common/CurrencyIcon";
import type { DashboardSummary, Settings, Party, BankAccount, Invoice, Item, Expense } from "../types";
import { api } from "../services/api";
import { getLocalDateString } from "../utils/date";
import { useAppleDialog } from "./common/AppleDialog";
import { AppleSelect } from "./common/AppleSelect";
import { useCurrency, getDefaultCurrencyDecimals } from "../context/CurrencyContext";
import type { GstSettings } from "../modules/india_gst/gstTypes";
import { gstApi } from "../modules/india_gst/gstApi";
import { ManageMoneyModal } from "./ManageMoneyModal";
import { ExecutiveProDashboard } from "./ExecutiveProDashboard";

interface DashboardViewProps {
  summary: DashboardSummary | null;
  settings: Settings;
  parties: Party[];
  invoices: Invoice[];
  items: Item[];
  expenses: Expense[];
  bankAccounts: BankAccount[];
  gstSettings?: GstSettings | null;
  onNavigate: (tab: string) => void;
  onRefresh: () => Promise<void>;
}

export const DashboardView: React.FC<DashboardViewProps> = ({
  summary,
  settings,
  parties,
  invoices,
  items,
  expenses,
  bankAccounts,
  gstSettings,
  onNavigate,
  onRefresh,
}) => {
  const { currencySymbol, currencyCode, formatCurrency } = useCurrency();
  const decimals = getDefaultCurrencyDecimals(currencyCode);
  const currency = currencySymbol || settings.currency_symbol || "$";
  const { alert, toast } = useAppleDialog();

  const [isPaySupplierOpen, setIsPaySupplierOpen] = useState(false);
  const [isManageMoneyOpen, setIsManageMoneyOpen] = useState(false);
  const [manageMoneyTab, setManageMoneyTab] = useState<"deposit" | "transfer" | "manage">("deposit");
  const [manageMoneyDest, setManageMoneyDest] = useState<"CASH" | "BANK" | "CAPITAL">("CASH");

  const handleOpenManageMoney = (tab: "deposit" | "transfer" | "manage" = "deposit", dest: "CASH" | "BANK" | "CAPITAL" = "CASH") => {
    setManageMoneyTab(tab);
    setManageMoneyDest(dest);
    setIsManageMoneyOpen(true);
  };

  // Indian GST Engine toggle state
  const isGstEnabled = gstSettings?.is_enabled ?? true;
  const isIndiaCurrency = settings.currency_code === "INR";
  const [isUpdatingGst, setIsUpdatingGst] = useState(false);

  const handleToggleGst = async (enable: boolean) => {
    try {
      setIsUpdatingGst(true);
      const current = gstSettings || (await gstApi.getGstSettings().catch(() => null));
      if (current) {
        await gstApi.saveGstSettings({
          ...current,
          is_enabled: enable,
        });
      } else {
        alert({
          title: "GST Settings Unavailable",
          message:
            "Could not load existing GST settings. Please retry or open Settings -> GST before toggling to avoid overwriting your GSTIN/bank details.",
          type: "error",
        });
        return;
      }
      toast({
        message: `Indian GST & Statutory Accounting Engine ${enable ? "Enabled" : "Disabled"}.`,
        type: "success",
      });
      await onRefresh();
    } catch (err) {
      alert({ title: "GST Settings Error", message: String(err), type: "error" });
    } finally {
      setIsUpdatingGst(false);
    }
  };

  // Customer Credit & Outstanding Ledger state
  const [dashboardPayTarget, setDashboardPayTarget] = useState<Invoice | null>(null);
  const [dashboardPayAmount, setDashboardPayAmount] = useState<string>("");
  const [dashboardPayMethod, setDashboardPayMethod] = useState<string>("CASH");
  const [dashboardPayBankId, setDashboardPayBankId] = useState<string>("");
  const [isSubmittingDashboardPay, setIsSubmittingDashboardPay] = useState<boolean>(false);
  const dashboardPayLockRef = useRef(false);
  const defaultBank = bankAccounts.find((account) => account.is_primary) ?? bankAccounts[0];
  const dashboardPayBank = bankAccounts.find((account) => account.id === dashboardPayBankId) ?? defaultBank;

  const handleOpenDashboardCreditPay = (inv: Invoice) => {
    setDashboardPayTarget(inv);
    const due = Math.max(0, inv.total_amount - (inv.paid_amount || 0));
    setDashboardPayAmount(due > 0 ? due.toFixed(decimals) : inv.total_amount.toFixed(decimals));
    setDashboardPayMethod("CASH");
  };

  const handleOpenCustomerCreditPay = (cust: Party) => {
    const syntheticInv: Invoice = {
      id: "",
      invoice_number: "ACCOUNT-BAL",
      invoice_type: "SALE",
      party_id: cust.id,
      party_name: cust.name,
      invoice_date: getLocalDateString(),
      due_date: getLocalDateString(),
      subtotal: cust.current_balance,
      discount_amount: 0,
      tax_amount: 0,
      total_amount: cust.current_balance,
      paid_amount: 0,
      status: "CREDIT",
      payment_method: "Credit",
      notes: `Balance on account for ${cust.name}`,
      created_at: new Date().toISOString(),
    };
    handleOpenDashboardCreditPay(syntheticInv);
  };

  const handleExecuteDashboardCreditPay = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (!dashboardPayTarget || dashboardPayLockRef.current) return;

    const amt = parseFloat(dashboardPayAmount);
    if (!Number.isFinite(amt) || amt <= 0) {
      alert({ title: "Validation Error", message: "Please enter a valid payment amount.", type: "warning" });
      return;
    }
    const maxDue = Math.max(0, Math.round((dashboardPayTarget.total_amount - dashboardPayTarget.paid_amount) * 100) / 100);
    if (dashboardPayTarget.id && amt > maxDue + 0.01) {
      alert({ title: "Overpayment Blocked", message: maxDue <= 0 ? "This bill is already fully settled." : `Amount exceeds remaining due (${formatCurrency(maxDue)}).`, type: "warning" });
      return;
    }

    dashboardPayLockRef.current = true;
    try {
      setIsSubmittingDashboardPay(true);
      await api.recordPayment({
        id: "",
        invoice_id: dashboardPayTarget.id ? dashboardPayTarget.id : null,
        party_id: dashboardPayTarget.party_id || "",
        party_name: dashboardPayTarget.party_name || "Customer",
        amount: amt,
        payment_type: "IN",
        payment_method: dashboardPayMethod,
        bank_account_id: dashboardPayMethod === "BANK" ? dashboardPayBank?.id ?? null : null,
        payment_date: getLocalDateString(),
        reference: dashboardPayTarget.id ? `Credit Settlement #${dashboardPayTarget.invoice_number}` : `Account Settlement - ${dashboardPayTarget.party_name}`,
        notes: dashboardPayTarget.id ? `Credit settlement for Invoice #${dashboardPayTarget.invoice_number}` : `Customer account settlement`,
      });
      setDashboardPayTarget(null);
      toast({ message: `Successfully settled payment of ${formatCurrency(amt)}`, type: "success" });
      await onRefresh();
    } catch (err) {
      alert({ title: "Payment Failed", message: String(err), type: "error" });
    } finally {
      dashboardPayLockRef.current = false;
      setIsSubmittingDashboardPay(false);
    }
  };

  // Pay supplier state
  const [supplierId, setSupplierId] = useState("");
  const [supplierAmount, setSupplierAmount] = useState("");
  const [supplierMethod, setSupplierMethod] = useState<"CASH" | "BANK">("CASH");
  const [supplierBankId, setSupplierBankId] = useState("");
  const supplierBank = bankAccounts.find((account) => account.id === supplierBankId) ?? defaultBank;
  const [supplierRef, setSupplierRef] = useState("");
  const [supplierNotes, setSupplierNotes] = useState("Settlement of vendor balance");
  const [isSubmittingPay, setIsSubmittingPay] = useState(false);

  const vendors = parties.filter((p) => p.party_type === "VENDOR");

  const handleOpenPaySupplier = (vendor?: Party) => {
    if (vendor) {
      setSupplierId(vendor.id);
      setSupplierAmount(vendor.current_balance < 0 ? Math.abs(vendor.current_balance).toFixed(decimals) : "");
    } else if (vendors.length > 0) {
      setSupplierId(vendors[0].id);
      setSupplierAmount(vendors[0].current_balance < 0 ? Math.abs(vendors[0].current_balance).toFixed(decimals) : "");
    }
    setIsPaySupplierOpen(true);
  };

  const supplierPayLockRef = React.useRef(false);
  const handleExecutePaySupplier = async (e: React.FormEvent) => {
    e.preventDefault();
    if (supplierPayLockRef.current) return;
    if (!supplierId) {
      alert({ title: "Validation Error", message: "Please select a vendor.", type: "warning" });
      return;
    }
    const amt = parseFloat(supplierAmount);
    if (!Number.isFinite(amt) || amt <= 0) {
      alert({ title: "Validation Error", message: "Please enter a valid payment amount.", type: "warning" });
      return;
    }

    const v = vendors.find((p) => p.id === supplierId);

    supplierPayLockRef.current = true;
    try {
      setIsSubmittingPay(true);
      await api.paySupplierBill({
        party_id: supplierId,
        party_name: v ? v.name : "Supplier",
        amount: amt,
        payment_method: supplierMethod,
        bank_account_id: supplierMethod === "BANK" ? supplierBank?.id ?? null : null,
        reference: supplierRef,
        notes: supplierNotes,
      });
      setIsPaySupplierOpen(false);
      toast({ message: `Successfully settled ${formatCurrency(amt)} to ${v?.name || "Supplier"}`, type: "success" });
      await onRefresh();
    } catch (err) {
      alert({ title: "Payment Failed", message: String(err), type: "error" });
    } finally {
      supplierPayLockRef.current = false;
      setIsSubmittingPay(false);
    }
  };

  return (
    <div className="select-none">
        <ExecutiveProDashboard
          summary={summary}
          settings={settings}
          parties={parties}
          invoices={invoices}
          items={items}
          expenses={expenses}
          bankAccounts={bankAccounts}
          gstSettings={gstSettings}
          isGstEnabled={isGstEnabled}
          isIndiaCurrency={isIndiaCurrency}
          isUpdatingGst={isUpdatingGst}
          onToggleGst={handleToggleGst}
          onOpenPaySupplier={handleOpenPaySupplier}
          onOpenManageMoney={handleOpenManageMoney}
          onOpenCreditPay={handleOpenDashboardCreditPay}
          onOpenCustomerPay={handleOpenCustomerCreditPay}
          onNavigate={onNavigate}
          onRefresh={onRefresh}
        />

      {/* Pay Supplier Modal */}
      {isPaySupplierOpen && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-md border border-black/[0.08] overflow-visible animate-in fade-in zoom-in-95 duration-150 text-black">
            <div className="px-5 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB] rounded-t-3xl">
              <div className="flex items-center gap-2">
                <div className="w-8 h-8 rounded-xl bg-blue-50 text-[#132340] flex items-center justify-center border border-blue-100">
                  <ArrowUpRight className="w-4 h-4 stroke-[2.5]" />
                </div>
                <div>
                  <h3 className="text-sm font-bold text-black tracking-tight">
                    Settle Supplier
                  </h3>
                  <p className="text-[11px] text-neutral-400">
                    Disburse supplier payment
                  </p>
                </div>
              </div>
              <button
                onClick={() => setIsPaySupplierOpen(false)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center cursor-pointer transition"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleExecutePaySupplier} className="p-5 space-y-3.5">
              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Supplier *
                </label>
                <AppleSelect
                  value={supplierId}
                  onChange={(val) => {
                    setSupplierId(val);
                    const v = vendors.find((p) => p.id === val);
                    if (v) setSupplierAmount(Math.abs(v.current_balance).toString());
                  }}
                  placeholder="-- Select Supplier --"
                  options={[
                    { value: "", label: "-- Select Supplier --" },
                    ...vendors.map((v) => ({
                      value: v.id,
                      label: `${v.name} (Due: ${formatCurrency(Math.abs(v.current_balance))})`,
                    })),
                  ]}
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Amount ({currency}) *
                </label>
                <input
                  type="number"
                  step="0.01"
                  required
                  value={supplierAmount}
                  onChange={(e) => setSupplierAmount(e.target.value)}
                  className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-bold text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Source
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() => setSupplierMethod("CASH")}
                    className={`py-2 rounded-xl border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      supplierMethod === "CASH"
                        ? "bg-[#132340] text-white border-[#132340] shadow-xs"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Cash Drawer
                  </button>
                  <button
                    type="button"
                    onClick={() => setSupplierMethod("BANK")}
                    className={`py-2 rounded-xl border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      supplierMethod === "BANK"
                        ? "bg-[#132340] text-white border-[#132340] shadow-xs"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Bank
                  </button>
                </div>
              </div>

              {supplierMethod === "BANK" && bankAccounts.length > 0 && (
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Debit Bank
                  </label>
                  <AppleSelect
                    value={supplierBank?.id ?? ""}
                    onChange={setSupplierBankId}
                    options={bankAccounts.map((b) => ({
                      value: b.id,
                      label: `${b.bank_name} - ${b.account_name} (${formatCurrency(b.current_balance)})`,
                    }))}
                  />
                </div>
              )}

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Reference
                </label>
                <input
                  type="text"
                  placeholder="Optional reference"
                  value={supplierRef}
                  onChange={(e) => setSupplierRef(e.target.value)}
                  className="w-full px-3.5 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Note
                </label>
                <input
                  type="text"
                  placeholder="Settlement note"
                  value={supplierNotes}
                  onChange={(e) => setSupplierNotes(e.target.value)}
                  className="w-full px-3.5 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                />
              </div>

              <div className="flex gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setIsPaySupplierOpen(false)}
                  className="flex-1 py-2.5 rounded-xl border border-black/[0.1] text-xs font-semibold text-neutral-700 bg-white hover:bg-neutral-50 cursor-pointer shadow-xs"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={isSubmittingPay}
                  className="flex-1 py-2.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-xs transition cursor-pointer"
                >
                  {isSubmittingPay ? "Recording..." : "Pay Supplier"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Credit Bill Settlement Modal */}
      {dashboardPayTarget && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-md border border-black/[0.08] overflow-hidden animate-in fade-in zoom-in-95 duration-150 text-black">
            {/* Modal Header */}
            <div className="px-5 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB]">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-blue-50 text-[#132340] flex items-center justify-center border border-blue-100">
                  <CurrencyIcon className="w-4 h-4" strokeWidth={2} />
                </div>
                <div>
                  <h3 className="text-sm font-bold text-black tracking-tight">
                    Settle Credit
                  </h3>
                  <p className="text-[11px] text-neutral-400">
                    Collect customer payment
                  </p>
                </div>
              </div>
              <button
                onClick={() => setDashboardPayTarget(null)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center cursor-pointer transition"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {/* Bill Summary Card */}
            <div className="p-5 space-y-4">
              <div className="p-3.5 rounded-2xl bg-white border border-black/[0.08] space-y-2 text-xs">
                <div className="flex justify-between items-center">
                  <span className="text-neutral-400">Invoice:</span>
                  <span className="font-mono font-bold text-black">
                    #{dashboardPayTarget.invoice_number}
                  </span>
                </div>
                <div className="flex justify-between items-center">
                  <span className="text-neutral-400">Customer:</span>
                  <span className="font-semibold text-black">
                    {dashboardPayTarget.party_name || "Walk-in Customer"}
                  </span>
                </div>
                <div className="flex justify-between items-center">
                  <span className="text-neutral-400">Total:</span>
                  <span className="font-mono font-semibold text-black">
                    {formatCurrency(dashboardPayTarget.total_amount)}
                  </span>
                </div>
                <div className="flex justify-between items-center">
                  <span className="text-neutral-400">Paid:</span>
                  <span className="font-mono font-semibold text-emerald-400">
                    {formatCurrency(dashboardPayTarget.paid_amount || 0)}
                  </span>
                </div>
                <div className="pt-2 border-t border-black/[0.08] flex justify-between items-center">
                  <span className="font-bold text-red-400">Balance Due:</span>
                  <span className="font-mono font-bold text-sm text-red-400">
                    {formatCurrency(
                      Math.max(0, dashboardPayTarget.total_amount - (dashboardPayTarget.paid_amount || 0))
                    )}
                  </span>
                </div>
              </div>

              {/* Custom Money Entry Input with 100% and 50% quick buttons */}
              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Payment Amount *
                </label>
                <div className="relative">
                  <span className="absolute left-3.5 top-1/2 -translate-y-1/2 text-xs font-mono font-bold text-neutral-500">
                    {settings.currency_symbol || "$"}
                  </span>
                  <input
                    type="number"
                    step="0.01"
                    min="0.01"
                    required
                    value={dashboardPayAmount}
                    onChange={(e) => setDashboardPayAmount(e.target.value)}
                    className="w-full pl-8 pr-3 py-2.5 rounded-xl border border-black/[0.08] bg-white text-sm font-mono font-bold text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                    placeholder="0.00"
                  />
                </div>

                <div className="flex gap-2 mt-2">
                  <button
                    type="button"
                    onClick={() => {
                      const rem = Math.max(0, dashboardPayTarget.total_amount - (dashboardPayTarget.paid_amount || 0));
                      setDashboardPayAmount(rem.toFixed(decimals));
                    }}
                    className="flex-1 py-1.5 px-2 rounded-xl bg-blue-50 hover:bg-blue-100 text-[#132340] border border-blue-200 text-xs font-bold transition cursor-pointer"
                  >
                    100% Full
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      const rem = Math.max(0, dashboardPayTarget.total_amount - (dashboardPayTarget.paid_amount || 0));
                      setDashboardPayAmount((rem / 2).toFixed(decimals));
                    }}
                    className="flex-1 py-1.5 px-2 rounded-xl bg-[#F9FAFB] hover:bg-neutral-100 text-neutral-700 text-xs font-semibold border border-black/[0.08] transition cursor-pointer"
                  >
                    50% Half
                  </button>
                </div>
              </div>

              {/* Payment Method Selector */}
              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Method
                </label>
                <div className="grid grid-cols-3 gap-2">
                  <button
                    type="button"
                    onClick={() => setDashboardPayMethod("CASH")}
                    className={`py-2 rounded-xl border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      dashboardPayMethod === "CASH"
                        ? "bg-[#132340] text-white border-[#132340] shadow-xs"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Cash
                  </button>
                  <button
                    type="button"
                    onClick={() => setDashboardPayMethod("CARD")}
                    className={`py-2 rounded-xl border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      dashboardPayMethod === "CARD"
                        ? "bg-[#132340] text-white border-[#132340] shadow-xs"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Card
                  </button>
                  <button
                    type="button"
                    onClick={() => setDashboardPayMethod("BANK")}
                    className={`py-2 rounded-xl border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      dashboardPayMethod === "BANK"
                        ? "bg-[#132340] text-white border-[#132340] shadow-xs"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Bank
                  </button>
                </div>
                {dashboardPayMethod === "BANK" && bankAccounts.length > 0 && (
                  <div className="mt-2">
                    <AppleSelect
                      value={dashboardPayBank?.id ?? ""}
                      onChange={setDashboardPayBankId}
                      options={bankAccounts.map((b) => ({
                        value: b.id,
                        label: `${b.account_name} (${formatCurrency(b.current_balance)})`,
                      }))}
                    />
                  </div>
                )}
              </div>

              {/* Action Buttons */}
              <div className="flex gap-2 pt-2 border-t border-black/[0.08]">
                <button
                  type="button"
                  onClick={() => setDashboardPayTarget(null)}
                  className="flex-1 py-2.5 rounded-xl border border-black/[0.1] text-xs font-semibold text-neutral-700 bg-white hover:bg-neutral-50 cursor-pointer shadow-xs"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={isSubmittingDashboardPay}
                  onClick={() => handleExecuteDashboardCreditPay()}
                  className="flex-1 py-2.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-xs transition cursor-pointer"
                >
                  {isSubmittingDashboardPay ? "Saving..." : "Confirm Pay"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* Unified Manage Money (Deposit / Transfer / Balances) Modal */}
      <ManageMoneyModal
        isOpen={isManageMoneyOpen}
        onClose={() => setIsManageMoneyOpen(false)}
        initialTab={manageMoneyTab}
        initialDepositDestination={manageMoneyDest}
        settings={settings}
        summary={summary}
        onSuccess={() => {
          void onRefresh();
        }}
      />
    </div>
  );
};
