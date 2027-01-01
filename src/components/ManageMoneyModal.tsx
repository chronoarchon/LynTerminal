import { formatQuantity } from "../utils/billDisplay";
import React, { useState, useEffect } from "react";
import {
  X,
  Coins,
  ArrowDownLeft,
  ArrowLeftRight,
  Sliders,
  Wallet,
  Landmark,
  CheckCircle2,
  AlertCircle,
  Sparkles,
  Plus,
  Pencil,
  Trash2,
  ArrowLeft,
  Star,
} from "lucide-react";
import type { Settings, DashboardSummary, BankAccount } from "../types";
import { api } from "../services/api";
import { getLocalDateString } from "../utils/date";
import { formatAmount, useCurrency, getDefaultCurrencyDecimals } from "../context/CurrencyContext";

interface ManageMoneyModalProps {
  isOpen: boolean;
  onClose: () => void;
  initialTab?: "deposit" | "transfer" | "banks" | "manage";
  initialDepositDestination?: "CASH" | "BANK" | "CAPITAL";
  settings: Settings;
  summary: DashboardSummary | null;
  onSuccess: () => void;
}

const ACCOUNT_TYPES = [
  "Current Account",
  "Savings Account",
  "Overdraft / CC",
  "UPI / Digital Wallet",
  "Reserve Account",
];

interface BankFormState {
  id: string;
  account_name: string;
  bank_name: string;
  account_number: string;
  account_type: string;
  opening_deposit: string;
  is_primary: boolean;
  created_at: string;
}

const EMPTY_BANK_FORM: BankFormState = {
  id: "",
  account_name: "",
  bank_name: "",
  account_number: "",
  account_type: "Current Account",
  opening_deposit: "",
  is_primary: false,
  created_at: "",
};

export function ManageMoneyModal({
  isOpen,
  onClose,
  initialTab = "deposit",
  initialDepositDestination = "CASH",
  settings,
  summary,
  onSuccess,
}: ManageMoneyModalProps) {
  const [activeTab, setActiveTab] = useState<"deposit" | "transfer" | "banks" | "manage">(initialTab);
  const [loading, setLoading] = useState(false);
  const submitRef = React.useRef(false);
  const [feedback, setFeedback] = useState<{ type: "success" | "error"; message: string } | null>(null);

  const { currencyCode } = useCurrency();
  const dec = getDefaultCurrencyDecimals(currencyCode);
  const currencySymbol = settings?.currency_symbol || "$";
  const cashInHand = summary?.cash_in_hand ?? 0;
  const cashInBank = summary?.cash_in_bank ?? 0;

  // Deposit Form State
  const [depositDestination, setDepositDestination] = useState<"CASH" | "BANK" | "CAPITAL">(
    initialDepositDestination
  );
  const [depositAmount, setDepositAmount] = useState<string>("");
  const [depositSource, setDepositSource] = useState<string>("Cash Float Addition");
  const [depositDate, setDepositDate] = useState<string>(getLocalDateString());
  const [depositBankAccountId, setDepositBankAccountId] = useState<string>("");
  const [depositNotes, setDepositNotes] = useState<string>("");

  // Transfer Form State
  const [transferDirection, setTransferDirection] = useState<"CASH_TO_BANK" | "BANK_TO_CASH">(
    "CASH_TO_BANK"
  );
  const [transferAmount, setTransferAmount] = useState<string>("");
  const [transferBankAccountId, setTransferBankAccountId] = useState<string>("");
  const [transferNotes, setTransferNotes] = useState<string>("");

  // Manage Balances Form State
  const [manageOpeningCash, setManageOpeningCash] = useState<number>(settings?.opening_cash ?? 0);
  const [manageOpeningBank, setManageOpeningBank] = useState<number>(settings?.opening_bank ?? 0);
  const [manageCapitalCash, setManageCapitalCash] = useState<number>(settings?.capital_cash ?? 0);
  const [manageCapitalBank, setManageCapitalBank] = useState<number>(settings?.capital_bank ?? 0);
  const [manageBalanceMode, setManageBalanceMode] = useState<"CASH" | "BANK" | "SPLIT">(
    settings?.opening_balance_mode || "CASH"
  );
  const [manageCapitalMode, setManageCapitalMode] = useState<"CASH" | "BANK" | "SPLIT">(
    settings?.capital_mode || "CASH"
  );

  // Bank Accounts State
  const [bankAccounts, setBankAccounts] = useState<BankAccount[]>([]);
  const [bankForm, setBankForm] = useState<BankFormState | null>(null);

  const loadBankAccounts = async (preferredId?: string) => {
    try {
      const accounts = await api.listBankAccounts();
      setBankAccounts(accounts);
      const selected =
        (preferredId && accounts.find((a) => a.id === preferredId)) ||
        accounts.find((a) => a.is_primary) ||
        accounts[0];
      if (selected) {
        setDepositBankAccountId(selected.id);
        setTransferBankAccountId(selected.id);
      }
    } catch (e) {
      console.error("Failed to load bank accounts:", e);
    }
  };

  useEffect(() => {
    if (isOpen) {
      setActiveTab(initialTab);
      setDepositDestination(initialDepositDestination);
      setFeedback(null);
      setDepositAmount("");
      setTransferAmount("");
      setDepositNotes("");
      setTransferNotes("");
      setBankForm(null);

      loadBankAccounts();
    }
  }, [isOpen, initialTab, initialDepositDestination]);

  useEffect(() => {
    if (isOpen) {
      setManageOpeningCash(settings?.opening_cash ?? 0);
      setManageOpeningBank(settings?.opening_bank ?? 0);
      setManageCapitalCash(settings?.capital_cash ?? 0);
      setManageCapitalBank(settings?.capital_bank ?? 0);
      setManageBalanceMode(settings?.opening_balance_mode || "CASH");
      setManageCapitalMode(settings?.capital_mode || "CASH");
    }
  }, [isOpen, settings]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && isOpen) {
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  // 1. Submit Deposit
  const handleDepositSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (submitRef.current) return;
    const amountNum = parseFloat(depositAmount);
    if (!Number.isFinite(amountNum) || amountNum <= 0) {
      setFeedback({ type: "error", message: "Enter a valid deposit amount greater than zero." });
      return;
    }
    if (depositDestination === "BANK" && !depositBankAccountId) {
      setFeedback({ type: "error", message: "Select a bank account for the deposit." });
      return;
    }

    submitRef.current = true;
    try {
      setLoading(true);
      setFeedback(null);
      await api.recordDeposit({
        destination: depositDestination,
        amount: amountNum,
        source: depositSource.trim() || "Owner Deposit",
        reference: "",
        date: depositDate,
        bank_account_id: depositDestination === "BANK" ? depositBankAccountId : null,
        notes: depositNotes.trim(),
      });

      setFeedback({
        type: "success",
        message: `Deposited ${currencySymbol}${formatAmount(amountNum, dec)} to ${
          depositDestination === "CASH"
            ? "Cash Drawer"
            : depositDestination === "BANK"
            ? "Bank Account"
            : "Owner Capital"
        }.`,
      });
      setDepositAmount("");
      setDepositNotes("");
      await loadBankAccounts(depositBankAccountId);
      onSuccess();
    } catch (err: unknown) {
      const errMsg = err instanceof Error ? err.message : String(err);
      setFeedback({ type: "error", message: errMsg || "Failed to record deposit." });
    } finally {
      submitRef.current = false;
      setLoading(false);
    }
  };

  // 2. Submit Contra Transfer
  const handleTransferSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (submitRef.current) return;
    const amountNum = parseFloat(transferAmount);
    if (!Number.isFinite(amountNum) || amountNum <= 0) {
      setFeedback({ type: "error", message: "Enter a valid transfer amount greater than zero." });
      return;
    }
    if (transferDirection === "CASH_TO_BANK" && amountNum > cashInHand + 0.005) {
      setFeedback({
        type: "error",
        message: `Insufficient cash drawer balance (${currencySymbol}${formatAmount(cashInHand, dec)} available).`,
      });
      return;
    }
    if (transferDirection === "BANK_TO_CASH") {
      const targetBank = bankAccounts.find((b) => b.id === transferBankAccountId);
      const availBank = targetBank ? targetBank.current_balance : cashInBank;
      if (amountNum > availBank + 0.005) {
        setFeedback({
          type: "error",
          message: `Insufficient bank balance (${currencySymbol}${formatAmount(availBank, dec)} available).`,
        });
        return;
      }
    }

    submitRef.current = true;
    try {
      setLoading(true);
      setFeedback(null);
      await api.transferCashBank(
        transferDirection,
        transferBankAccountId || "BANK-PRIMARY",
        amountNum,
        transferNotes.trim() ||
          (transferDirection === "CASH_TO_BANK"
            ? "Cash drawer deposit to bank"
            : "Bank cash withdrawal to drawer")
      );

      setFeedback({
        type: "success",
        message: `Transferred ${currencySymbol}${formatAmount(amountNum, dec)} (${
          transferDirection === "CASH_TO_BANK" ? "Drawer -> Bank" : "Bank -> Drawer"
        }).`,
      });
      setTransferAmount("");
      setTransferNotes("");
      await loadBankAccounts(transferBankAccountId);
      onSuccess();
    } catch (err: unknown) {
      const errMsg = err instanceof Error ? err.message : String(err);
      setFeedback({ type: "error", message: errMsg || "Failed to execute transfer." });
    } finally {
      submitRef.current = false;
      setLoading(false);
    }
  };

  // 3. Save Custom Bank Account (Name, Type, Multiple supported)
  const handleBankSaveSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!bankForm || submitRef.current) return;
    if (!bankForm.account_name.trim()) {
      setFeedback({ type: "error", message: "Please enter a custom account name." });
      return;
    }

    const isCreating = !bankForm.id;
    const rawOpening = bankForm.opening_deposit.trim();
    const openingDep = isCreating && rawOpening ? parseFloat(rawOpening) : 0;
    if (isCreating && rawOpening && (!Number.isFinite(openingDep) || openingDep < 0)) {
      setFeedback({ type: "error", message: "Opening deposit cannot be negative." });
      return;
    }

    submitRef.current = true;
    try {
      setLoading(true);
      setFeedback(null);
      const saved = await api.saveBankAccount({
        id: bankForm.id,
        account_name: bankForm.account_name.trim(),
        bank_name: bankForm.bank_name.trim() || "Commercial Bank",
        account_number: bankForm.account_number.trim(),
        account_type: bankForm.account_type || "Current Account",
        current_balance: 0,
        is_primary: bankForm.is_primary,
        created_at: bankForm.created_at,
      });

      if (isCreating && openingDep > 0) {
        try {
          await api.recordDeposit({
            destination: "BANK",
            amount: openingDep,
            source: "Opening Bank Balance",
            reference: "",
            date: getLocalDateString(),
            bank_account_id: saved.id,
            notes: `Initial deposit for ${saved.account_name}`,
          });
        } catch (depErr) {
          setBankForm({ ...bankForm, id: saved.id, created_at: saved.created_at, opening_deposit: "" });
          await loadBankAccounts(saved.id);
          onSuccess();
          throw depErr;
        }
      }

      setFeedback({
        type: "success",
        message: isCreating
          ? `Added "${saved.account_name}" (${saved.account_type || "Current Account"}).`
          : `Updated "${saved.account_name}".`,
      });
      setBankForm(null);
      await loadBankAccounts(saved.id);
      onSuccess();
    } catch (err: unknown) {
      const errMsg = err instanceof Error ? err.message : String(err);
      setFeedback({ type: "error", message: errMsg || "Failed to save bank account." });
    } finally {
      submitRef.current = false;
      setLoading(false);
    }
  };

  const handleBankDelete = async (acct: BankAccount) => {
    if (submitRef.current) return;
    if (typeof window !== "undefined" && !window.confirm(`Remove bank account "${acct.account_name}"?`)) {
      return;
    }
    submitRef.current = true;
    try {
      setLoading(true);
      setFeedback(null);
      await api.deleteBankAccount(acct.id);
      setFeedback({ type: "success", message: `Removed "${acct.account_name}".` });
      await loadBankAccounts();
      onSuccess();
    } catch (err: unknown) {
      const errMsg = err instanceof Error ? err.message : String(err);
      setFeedback({ type: "error", message: errMsg || "Failed to remove bank account." });
    } finally {
      submitRef.current = false;
      setLoading(false);
    }
  };

  // 4. Submit Manage Balances
  const handleManageBalancesSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const openingCash = Number(manageOpeningCash || 0);
    const openingBank = Number(manageOpeningBank || 0);
    const capitalCash = Number(manageCapitalCash || 0);
    const capitalBank = Number(manageCapitalBank || 0);
    if (
      !Number.isFinite(openingCash) || openingCash < 0 ||
      !Number.isFinite(openingBank) || openingBank < 0 ||
      !Number.isFinite(capitalCash) || capitalCash < 0 ||
      !Number.isFinite(capitalBank) || capitalBank < 0
    ) {
      setFeedback({ type: "error", message: "Opening and capital balances cannot be negative." });
      return;
    }
    try {
      setLoading(true);
      setFeedback(null);
      await api.updateOpeningCapital({
        opening_cash: openingCash,
        opening_bank: openingBank,
        opening_balance_mode: manageBalanceMode,
        capital_cash: capitalCash,
        capital_bank: capitalBank,
        capital_mode: manageCapitalMode,
      });

      setFeedback({
        type: "success",
        message: "Updated opening float and owner capital balances.",
      });
      await loadBankAccounts();
      onSuccess();
    } catch (err: unknown) {
      const errMsg = err instanceof Error ? err.message : String(err);
      setFeedback({ type: "error", message: errMsg || "Failed to update balances." });
    } finally {
      setLoading(false);
    }
  };

  const selectedTransferAcct =
    bankAccounts.find((b) => b.id === transferBankAccountId) || bankAccounts[0];

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Treasury and Manage Money"
      className="fixed inset-0 z-50 flex items-center justify-center p-3 bg-black/15 backdrop-blur-[2px]"
      onClick={(e) => {
        if (e.target === e.currentTarget && !loading) onClose();
      }}
    >
      {/* Compact Fixed Non-Scrollable Window */}
      <div className="w-full max-w-[460px] bg-white text-black rounded-2xl shadow-2xl border border-black/[0.08] overflow-hidden flex flex-col lux-modal-card">
        {/* Compact Header */}
        <div className="flex items-center justify-between px-4 py-3 border-b border-black/[0.07] bg-[#F9FAFB]">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-xl bg-white text-black border border-black/[0.08] flex items-center justify-center shrink-0">
              <Coins className="w-4 h-4 stroke-[2.2] text-[#132340]" />
            </div>
            <div>
              <h2 className="text-sm font-bold text-black tracking-tight leading-none">
                Manage Money
              </h2>
              <p className="text-[10px] text-neutral-500 mt-0.5 leading-none">
                Cash drawer, custom banks &amp; capital
              </p>
            </div>
          </div>
          <button
            type="button"
            disabled={loading}
            onClick={onClose}
            aria-label="Close Treasury Window"
            className="w-7 h-7 rounded-full flex items-center justify-center text-neutral-400 hover:text-black hover:bg-black/5 transition cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Compact Liquidity Bar */}
        <div className="px-4 py-2 bg-white border-b border-black/[0.07] grid grid-cols-3 gap-2 text-center">
          <div className="py-1.5 px-2 rounded-xl bg-[#F9FAFB] border border-black/[0.06]">
            <div className="text-[10px] font-medium text-neutral-500 flex items-center justify-center gap-1">
              <Wallet className="w-3 h-3 text-emerald-500" />
              <span>Drawer</span>
            </div>
            <div className="font-mono font-bold text-black text-xs mt-0.5">
              {currencySymbol}{formatAmount(cashInHand, dec)}
            </div>
          </div>

          <div className="py-1.5 px-2 rounded-xl bg-[#F9FAFB] border border-black/[0.06]">
            <div className="text-[10px] font-medium text-neutral-500 flex items-center justify-center gap-1">
              <Landmark className="w-3 h-3 text-[#132340]" />
              <span>Banks ({bankAccounts.length})</span>
            </div>
            <div className="font-mono font-bold text-black text-xs mt-0.5">
              {currencySymbol}{formatAmount(cashInBank, dec)}
            </div>
          </div>

          <div className="py-1.5 px-2 rounded-xl bg-[#F9FAFB] border border-black/[0.06]">
            <div className="text-[10px] font-medium text-neutral-500 flex items-center justify-center gap-1">
              <Sparkles className="w-3 h-3 text-black" />
              <span>Net Liquid</span>
            </div>
            <div className="font-mono font-bold text-black text-xs mt-0.5">
              {currencySymbol}{formatAmount(cashInHand + cashInBank, dec)}
            </div>
          </div>
        </div>

        {/* 4-Tab Bar */}
        <div className="px-4 pt-2.5 pb-2 border-b border-black/[0.07]">
          <div className="grid grid-cols-4 gap-1 p-1 bg-neutral-100 border border-black/[0.07] rounded-xl text-[11px] font-semibold">
            {(
              [
                { id: "deposit", label: "Deposit", icon: ArrowDownLeft },
                { id: "transfer", label: "Transfer", icon: ArrowLeftRight },
                { id: "banks", label: "Banks", icon: Landmark },
                { id: "manage", label: "Balances", icon: Sliders },
              ] as const
            ).map((tab) => {
              const Icon = tab.icon;
              const active = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => {
                    setActiveTab(tab.id);
                    setFeedback(null);
                    if (tab.id !== "banks") setBankForm(null);
                  }}
                  className={`py-1.5 px-2 rounded-lg flex items-center justify-center gap-1 transition cursor-pointer ${
                    active
                      ? "bg-[#1D1D1F] text-white shadow-xs font-bold"
                      : "text-neutral-600 hover:text-black"
                  }`}
                >
                  <Icon className="w-3 h-3" />
                  <span>{tab.label}</span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Inline Feedback Toast */}
        {feedback && (
          <div
            className={`mx-4 mt-2.5 px-3 py-2 rounded-xl flex items-center gap-2 text-[11px] font-medium ${
              feedback.type === "success"
                ? "bg-emerald-50 text-emerald-700 border border-emerald-200"
                : "bg-red-50 text-red-700 border border-red-200"
            }`}
          >
            {feedback.type === "success" ? (
              <CheckCircle2 className="w-3.5 h-3.5 shrink-0 text-emerald-600" />
            ) : (
              <AlertCircle className="w-3.5 h-3.5 shrink-0 text-red-600" />
            )}
            <span className="flex-1 leading-tight">{feedback.message}</span>
          </div>
        )}

        {/* Fixed Compact Body (No Outer Scroll) */}
        <div className="px-4 py-3.5">
          {/* TAB 1: DEPOSIT */}
          {activeTab === "deposit" && (
            <form onSubmit={handleDepositSubmit} className="space-y-3">
              <div>
                <div className="flex items-center justify-between mb-1">
                  <label className="text-[11px] font-bold text-neutral-700">
                    Deposit To
                  </label>
                  {depositDestination === "BANK" && (
                    <button
                      type="button"
                      onClick={() => {
                        setActiveTab("banks");
                        setBankForm({ ...EMPTY_BANK_FORM, is_primary: bankAccounts.length === 0 });
                        setFeedback(null);
                      }}
                      className="text-[10px] font-bold text-[#132340] hover:underline cursor-pointer flex items-center gap-0.5"
                    >
                      <Plus className="w-3 h-3" /> New Bank
                    </button>
                  )}
                </div>
                <div className="grid grid-cols-3 gap-1.5">
                  {(
                    [
                      { key: "CASH", title: "Cash Drawer", icon: Wallet },
                      { key: "BANK", title: "Bank Account", icon: Landmark },
                      { key: "CAPITAL", title: "Owner Capital", icon: Coins },
                    ] as const
                  ).map((dest) => {
                    const Icon = dest.icon;
                    const active = depositDestination === dest.key;
                    return (
                      <button
                        key={dest.key}
                        type="button"
                        onClick={() => setDepositDestination(dest.key)}
                        className={`py-2 px-2.5 rounded-xl border text-center transition cursor-pointer flex items-center justify-center gap-1.5 text-[11px] font-bold ${
                          active
                            ? "border-[#132340] bg-[#132340] text-white shadow-xs"
                            : "border-black/[0.08] hover:border-black/20 bg-white text-neutral-700"
                        }`}
                      >
                        <Icon className="w-3.5 h-3.5 shrink-0" />
                        <span>{dest.title}</span>
                      </button>
                    );
                  })}
                </div>
              </div>

              {depositDestination === "BANK" && (
                <div>
                  <select
                    aria-label="Target Bank Account"
                    value={depositBankAccountId}
                    onChange={(e) => setDepositBankAccountId(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl border border-black/[0.12] bg-white text-xs font-semibold text-black focus:outline-none focus:border-black"
                  >
                    {bankAccounts.map((acct) => (
                      <option key={acct.id} value={acct.id}>
                        {acct.account_name} · {acct.account_type || "Current Account"} ({currencySymbol}{formatAmount(acct.current_balance, dec)})
                      </option>
                    ))}
                  </select>
                </div>
              )}

              <div>
                <div className="flex items-center justify-between mb-1">
                  <label className="text-[11px] font-bold text-neutral-700">
                    Amount ({currencySymbol}) *
                  </label>
                  <div className="flex items-center gap-1">
                    {[100, 500, 1000, 5000].map((amt) => (
                      <button
                        key={amt}
                        type="button"
                        onClick={() =>
                          setDepositAmount((prev) => String((parseFloat(prev) || 0) + amt))
                        }
                        className="px-1.5 py-0.5 rounded-md bg-[#F9FAFB] hover:bg-neutral-200 border border-black/[0.08] text-[10px] font-mono font-semibold text-black transition cursor-pointer"
                      >
                        +{amt}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="relative">
                  <span className="absolute left-3 top-1/2 -translate-y-1/2 text-xs font-bold text-neutral-400 font-mono">
                    {currencySymbol}
                  </span>
                  <input
                    type="number"
                    step={dec === 0 ? "1" : "0.01"}
                    min={dec === 0 ? "1" : "0.01"}
                    required
                    placeholder={(0).toFixed(dec)}
                    value={depositAmount}
                    onChange={(e) => setDepositAmount(e.target.value)}
                    className="w-full pl-7 pr-3 py-2 rounded-xl border border-black/[0.1] bg-white text-sm font-bold font-mono text-black focus:outline-none focus:border-black"
                  />
                </div>
              </div>

              <div className="grid grid-cols-2 gap-2.5">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Source / Purpose
                  </label>
                  <input
                    type="text"
                    value={depositSource}
                    onChange={(e) => setDepositSource(e.target.value)}
                    placeholder="Float top-up"
                    className="w-full px-2.5 py-1.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black"
                  />
                </div>
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Date
                  </label>
                  <input
                    type="date"
                    value={depositDate}
                    onChange={(e) => setDepositDate(e.target.value)}
                    className="w-full px-2.5 py-1.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black"
                  />
                </div>
              </div>

              <div>
                <input
                  type="text"
                  value={depositNotes}
                  onChange={(e) => setDepositNotes(e.target.value)}
                  placeholder="Optional reference / slip # or note..."
                  className="w-full px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black placeholder-neutral-400 focus:outline-none focus:border-black"
                />
              </div>

              <button
                type="submit"
                disabled={loading}
                className="w-full py-2.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-xs transition active:scale-[0.99] cursor-pointer flex items-center justify-center gap-1.5 disabled:opacity-50"
              >
                <ArrowDownLeft className="w-3.5 h-3.5" />
                <span>{loading ? "Recording..." : "Record Deposit"}</span>
              </button>
            </form>
          )}

          {/* TAB 2: TRANSFER */}
          {activeTab === "transfer" && (
            <form onSubmit={handleTransferSubmit} className="space-y-3">
              <div>
                <label className="text-[11px] font-bold text-neutral-700 block mb-1">
                  Transfer Direction
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() => setTransferDirection("CASH_TO_BANK")}
                    className={`py-2 px-3 rounded-xl border text-left transition cursor-pointer flex items-center justify-between ${
                      transferDirection === "CASH_TO_BANK"
                        ? "border-[#132340] bg-[#132340] text-white shadow-xs"
                        : "border-black/[0.08] hover:border-black/20 bg-white text-neutral-700"
                    }`}
                  >
                    <div>
                      <div className="text-xs font-bold">Cash -&gt; Bank</div>
                      <div className={`text-[10px] ${transferDirection === "CASH_TO_BANK" ? "text-blue-100" : "text-neutral-500"}`}>
                        Drawer to bank
                      </div>
                    </div>
                    <ArrowLeftRight className="w-3.5 h-3.5 shrink-0" />
                  </button>

                  <button
                    type="button"
                    onClick={() => setTransferDirection("BANK_TO_CASH")}
                    className={`py-2 px-3 rounded-xl border text-left transition cursor-pointer flex items-center justify-between ${
                      transferDirection === "BANK_TO_CASH"
                        ? "border-[#132340] bg-[#132340] text-white shadow-xs"
                        : "border-black/[0.08] hover:border-black/20 bg-white text-neutral-700"
                    }`}
                  >
                    <div>
                      <div className="text-xs font-bold">Bank -&gt; Cash</div>
                      <div className={`text-[10px] ${transferDirection === "BANK_TO_CASH" ? "text-blue-100" : "text-neutral-500"}`}>
                        Bank to drawer
                      </div>
                    </div>
                    <ArrowLeftRight className="w-3.5 h-3.5 shrink-0" />
                  </button>
                </div>
              </div>

              <div>
                <div className="flex items-center justify-between mb-1">
                  <label className="text-[11px] font-semibold text-neutral-700">
                    Bank Account
                  </label>
                  <button
                    type="button"
                    onClick={() => {
                      setActiveTab("banks");
                      setBankForm({ ...EMPTY_BANK_FORM, is_primary: bankAccounts.length === 0 });
                      setFeedback(null);
                    }}
                    className="text-[10px] font-bold text-[#132340] hover:underline cursor-pointer flex items-center gap-0.5"
                  >
                    <Plus className="w-3 h-3" /> Add Bank
                  </button>
                </div>
                <select
                  aria-label="Operating Bank Account"
                  value={transferBankAccountId}
                  onChange={(e) => setTransferBankAccountId(e.target.value)}
                  className="w-full px-3 py-2 rounded-xl border border-black/[0.12] bg-white text-xs font-semibold text-black focus:outline-none focus:border-black"
                >
                  {bankAccounts.length > 0 ? (
                    bankAccounts.map((acct) => (
                      <option key={acct.id} value={acct.id}>
                        {acct.account_name} · {acct.account_type || "Current Account"} ({currencySymbol}{formatAmount(acct.current_balance, dec)})
                      </option>
                    ))
                  ) : (
                    <option value="BANK-PRIMARY">Primary Operating Account</option>
                  )}
                </select>
              </div>

              <div>
                <div className="flex items-center justify-between mb-1">
                  <label className="text-[11px] font-bold text-neutral-700">
                    Amount ({currencySymbol}) *
                  </label>
                  <button
                    type="button"
                    onClick={() => {
                      const bankBal = selectedTransferAcct?.current_balance ?? cashInBank;
                      const maxAvail =
                        transferDirection === "CASH_TO_BANK"
                          ? Math.max(0, cashInHand)
                          : Math.max(0, bankBal);
                      setTransferAmount(String(maxAvail.toFixed(dec)));
                    }}
                    className="text-[10px] font-semibold text-[#132340] hover:underline cursor-pointer"
                  >
                    Max ({currencySymbol}
                    {formatAmount(transferDirection === "CASH_TO_BANK"
                      ? cashInHand
                      : selectedTransferAcct?.current_balance ?? cashInBank,
                      dec
                    )})
                  </button>
                </div>
                <div className="relative">
                  <span className="absolute left-3 top-1/2 -translate-y-1/2 text-xs font-bold text-neutral-400 font-mono">
                    {currencySymbol}
                  </span>
                  <input
                    type="number"
                    step={dec === 0 ? "1" : "0.01"}
                    min={dec === 0 ? "1" : "0.01"}
                    required
                    placeholder={(0).toFixed(dec)}
                    value={transferAmount}
                    onChange={(e) => setTransferAmount(e.target.value)}
                    className="w-full pl-7 pr-3 py-2 rounded-xl border border-black/[0.1] bg-white text-sm font-bold font-mono text-black focus:outline-none focus:border-black"
                  />
                </div>
              </div>

              <div>
                <input
                  type="text"
                  value={transferNotes}
                  onChange={(e) => setTransferNotes(e.target.value)}
                  placeholder="Transfer reference / note (optional)"
                  className="w-full px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black placeholder-neutral-400 focus:outline-none focus:border-black"
                />
              </div>

              <button
                type="submit"
                disabled={loading}
                className="w-full py-2.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-xs transition active:scale-[0.99] cursor-pointer flex items-center justify-center gap-1.5 disabled:opacity-50"
              >
                <ArrowLeftRight className="w-3.5 h-3.5" />
                <span>{loading ? "Executing..." : "Execute Transfer"}</span>
              </button>
            </form>
          )}

          {/* TAB 3: CUSTOM MULTI-BANK ACCOUNTS */}
          {activeTab === "banks" && !bankForm && (
            <div className="space-y-3">
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-bold text-neutral-700">
                  Connected Accounts ({formatQuantity(bankAccounts.length)})
                </span>
                <button
                  type="button"
                  onClick={() => {
                    setFeedback(null);
                    setBankForm({ ...EMPTY_BANK_FORM, is_primary: bankAccounts.length === 0 });
                  }}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-[11px] font-bold shadow-xs transition cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5" />
                  <span>Add Bank Account</span>
                </button>
              </div>

              <div className="space-y-2 max-h-[215px] overflow-y-auto pr-0.5">
                {bankAccounts.map((acct) => (
                  <div
                    key={acct.id}
                    className="p-2.5 rounded-xl bg-[#F9FAFB] border border-black/[0.08] flex items-center justify-between gap-2"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="text-xs font-bold text-black truncate">
                          {acct.account_name}
                        </span>
                        <span className="px-1.5 py-0.5 rounded-md bg-blue-50 text-[#132340] border border-blue-200/70 text-[9px] font-bold shrink-0">
                          {acct.account_type || "Current Account"}
                        </span>
                        {acct.is_primary && (
                          <Star className="w-3 h-3 text-amber-500 fill-amber-500 shrink-0" />
                        )}
                      </div>
                      <div className="text-[10px] text-neutral-500 mt-0.5 truncate">
                        {acct.bank_name}
                        {acct.account_number ? ` · #${acct.account_number}` : ""}
                      </div>
                    </div>

                    <div className="flex items-center gap-1.5 shrink-0">
                      <span className="font-mono font-bold text-xs text-black mr-1">
                        {currencySymbol}{formatAmount(acct.current_balance, dec)}
                      </span>
                      <button
                        type="button"
                        onClick={() => {
                          setFeedback(null);
                          setBankForm({
                            id: acct.id,
                            account_name: acct.account_name,
                            bank_name: acct.bank_name,
                            account_number: acct.account_number,
                            account_type: acct.account_type || "Current Account",
                            opening_deposit: "",
                            is_primary: acct.is_primary,
                            created_at: acct.created_at,
                          });
                        }}
                        aria-label={`Edit ${acct.account_name}`}
                        className="w-7 h-7 rounded-lg bg-white border border-black/[0.08] flex items-center justify-center text-neutral-600 hover:text-black cursor-pointer"
                      >
                        <Pencil className="w-3 h-3" />
                      </button>
                      {bankAccounts.length > 1 && (
                        <button
                          type="button"
                          onClick={() => handleBankDelete(acct)}
                          disabled={loading}
                          aria-label={`Delete ${acct.account_name}`}
                          className="w-7 h-7 rounded-lg bg-white border border-black/[0.08] flex items-center justify-center text-neutral-500 hover:text-red-600 cursor-pointer disabled:opacity-40"
                        >
                          <Trash2 className="w-3 h-3" />
                        </button>
                      )}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {activeTab === "banks" && bankForm && (
            <form onSubmit={handleBankSaveSubmit} className="space-y-2.5">
              <div className="flex items-center justify-between">
                <button
                  type="button"
                  onClick={() => setBankForm(null)}
                  className="inline-flex items-center gap-1 text-[11px] font-bold text-neutral-600 hover:text-black cursor-pointer"
                >
                  <ArrowLeft className="w-3.5 h-3.5" />
                  <span>Back to Accounts</span>
                </button>
                <span className="text-[11px] font-bold text-black">
                  {bankForm.id ? "Edit Bank Account" : "New Bank Account"}
                </span>
              </div>

              <div className="grid grid-cols-2 gap-2.5">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Account Name *
                  </label>
                  <input
                    type="text"
                    required
                    placeholder="e.g. SBI Main Shop"
                    value={bankForm.account_name}
                    onChange={(e) =>
                      setBankForm({ ...bankForm, account_name: e.target.value })
                    }
                    className="w-full px-2.5 py-1.5 rounded-xl border border-black/[0.1] bg-white text-xs font-medium text-black focus:outline-none focus:border-black"
                  />
                </div>
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Account Type *
                  </label>
                  <select
                    aria-label="Account Type"
                    value={bankForm.account_type}
                    onChange={(e) =>
                      setBankForm({ ...bankForm, account_type: e.target.value })
                    }
                    className="w-full px-2.5 py-1.5 rounded-xl border border-black/[0.1] bg-white text-xs font-medium text-black focus:outline-none focus:border-black"
                  >
                    {ACCOUNT_TYPES.map((t) => (
                      <option key={t} value={t}>
                        {t}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-2.5">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Bank Name
                  </label>
                  <input
                    type="text"
                    placeholder="e.g. HDFC Bank"
                    value={bankForm.bank_name}
                    onChange={(e) =>
                      setBankForm({ ...bankForm, bank_name: e.target.value })
                    }
                    className="w-full px-2.5 py-1.5 rounded-xl border border-black/[0.1] bg-white text-xs font-medium text-black focus:outline-none focus:border-black"
                  />
                </div>
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Last 4 / Account #
                  </label>
                  <input
                    type="text"
                    placeholder="e.g. 4821"
                    value={bankForm.account_number}
                    onChange={(e) =>
                      setBankForm({ ...bankForm, account_number: e.target.value })
                    }
                    className="w-full px-2.5 py-1.5 rounded-xl border border-black/[0.1] bg-white text-xs font-medium text-black focus:outline-none focus:border-black"
                  />
                </div>
              </div>

              <div className="grid grid-cols-2 gap-2.5 items-end">
                {!bankForm.id ? (
                  <div>
                    <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                      Opening Deposit ({currencySymbol})
                    </label>
                    <input
                      type="number"
                      step={dec === 0 ? "1" : "0.01"}
                      min="0"
                      placeholder={(0).toFixed(dec)}
                      value={bankForm.opening_deposit}
                      onChange={(e) =>
                        setBankForm({ ...bankForm, opening_deposit: e.target.value })
                      }
                      className="w-full px-2.5 py-1.5 rounded-xl border border-black/[0.1] bg-white text-xs font-mono font-medium text-black focus:outline-none focus:border-black"
                    />
                  </div>
                ) : (
                  <div className="text-[11px] text-neutral-500 py-1.5">
                    Balance updated via Deposit / Transfer.
                  </div>
                )}

                <label className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-[#F9FAFB] border border-black/[0.08] cursor-pointer text-xs font-semibold text-black h-[34px]">
                  <input
                    type="checkbox"
                    checked={bankForm.is_primary}
                    onChange={(e) =>
                      setBankForm({ ...bankForm, is_primary: e.target.checked })
                    }
                    className="accent-[#132340] w-3.5 h-3.5 cursor-pointer"
                  />
                  <span>Primary Account</span>
                </label>
              </div>

              <button
                type="submit"
                disabled={loading}
                className="w-full py-2.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-xs transition active:scale-[0.99] cursor-pointer flex items-center justify-center gap-1.5 disabled:opacity-50"
              >
                <Landmark className="w-3.5 h-3.5" />
                <span>{loading ? "Saving..." : "Save Bank Account"}</span>
              </button>
            </form>
          )}

          {/* TAB 4: SIMPLIFIED BALANCES (NON-SCROLLABLE) */}
          {activeTab === "manage" && (
            <form onSubmit={handleManageBalancesSubmit} className="space-y-2.5">
              {/* Opening Float Calibration */}
              <div className="p-3 rounded-xl bg-[#F9FAFB] border border-black/[0.08] space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] font-bold text-black">Opening Float</span>
                  <div className="flex items-center gap-1 bg-white border border-black/[0.08] rounded-lg p-0.5 text-[10px]">
                    {(["CASH", "BANK", "SPLIT"] as const).map((m) => (
                      <button
                        key={m}
                        type="button"
                        onClick={() => {
                          const total = Number(manageOpeningCash || 0) + Number(manageOpeningBank || 0);
                          setManageBalanceMode(m);
                          if (m === "CASH") {
                            setManageOpeningCash(total);
                            setManageOpeningBank(0);
                          } else if (m === "BANK") {
                            setManageOpeningCash(0);
                            setManageOpeningBank(total);
                          }
                        }}
                        className={`px-2 py-0.5 rounded-md font-semibold cursor-pointer ${
                          manageBalanceMode === m ? "bg-[#1D1D1F] text-white" : "text-neutral-600"
                        }`}
                      >
                        {m === "CASH" ? "Cash" : m === "BANK" ? "Bank" : "Split"}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label className="text-[10px] font-semibold text-neutral-600 block mb-0.5">
                      Cash Float ({currencySymbol})
                    </label>
                    <input
                      type="number"
                      step={dec === 0 ? "1" : "0.01"}
                      min="0"
                      disabled={manageBalanceMode === "BANK"}
                      value={manageOpeningCash}
                      onChange={(e) => setManageOpeningCash(parseFloat(e.target.value) || 0)}
                      className="w-full px-2.5 py-1.5 rounded-lg border border-black/[0.08] bg-white text-xs font-mono font-medium text-black disabled:opacity-45"
                    />
                  </div>
                  <div>
                    <label className="text-[10px] font-semibold text-neutral-600 block mb-0.5">
                      Bank Float ({currencySymbol})
                    </label>
                    <input
                      type="number"
                      step={dec === 0 ? "1" : "0.01"}
                      min="0"
                      disabled={manageBalanceMode === "CASH"}
                      value={manageOpeningBank}
                      onChange={(e) => setManageOpeningBank(parseFloat(e.target.value) || 0)}
                      className="w-full px-2.5 py-1.5 rounded-lg border border-black/[0.08] bg-white text-xs font-mono font-medium text-black disabled:opacity-45"
                    />
                  </div>
                </div>
              </div>

              {/* Owner Equity Injections */}
              <div className="p-3 rounded-xl bg-[#F9FAFB] border border-black/[0.08] space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[11px] font-bold text-black">Owner Capital Equity</span>
                  <div className="flex items-center gap-1 bg-white border border-black/[0.08] rounded-lg p-0.5 text-[10px]">
                    {(["CASH", "BANK", "SPLIT"] as const).map((m) => (
                      <button
                        key={m}
                        type="button"
                        onClick={() => {
                          setManageCapitalMode(m);
                          if (m === "CASH") setManageCapitalBank(0);
                          if (m === "BANK") setManageCapitalCash(0);
                        }}
                        className={`px-2 py-0.5 rounded-md font-semibold cursor-pointer ${
                          manageCapitalMode === m ? "bg-[#1D1D1F] text-white" : "text-neutral-600"
                        }`}
                      >
                        {m === "CASH" ? "Cash" : m === "BANK" ? "Bank" : "Split"}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label className="text-[10px] font-semibold text-neutral-600 block mb-0.5">
                      Capital Cash ({currencySymbol})
                    </label>
                    <input
                      type="number"
                      step={dec === 0 ? "1" : "0.01"}
                      min="0"
                      disabled={manageCapitalMode === "BANK"}
                      value={manageCapitalCash}
                      onChange={(e) => setManageCapitalCash(parseFloat(e.target.value) || 0)}
                      className="w-full px-2.5 py-1.5 rounded-lg border border-black/[0.08] bg-white text-xs font-mono font-medium text-black disabled:opacity-45"
                    />
                  </div>
                  <div>
                    <label className="text-[10px] font-semibold text-neutral-600 block mb-0.5">
                      Capital Bank ({currencySymbol})
                    </label>
                    <input
                      type="number"
                      step={dec === 0 ? "1" : "0.01"}
                      min="0"
                      disabled={manageCapitalMode === "CASH"}
                      value={manageCapitalBank}
                      onChange={(e) => setManageCapitalBank(parseFloat(e.target.value) || 0)}
                      className="w-full px-2.5 py-1.5 rounded-lg border border-black/[0.08] bg-white text-xs font-mono font-medium text-black disabled:opacity-45"
                    />
                  </div>
                </div>
              </div>

              <div className="px-3 py-2 rounded-xl bg-white border border-black/[0.08] text-xs flex items-center justify-between">
                <span className="text-neutral-500 font-medium">Total Net Equity</span>
                <span className="font-mono font-bold text-black">
                  {currencySymbol}
                  {formatAmount(
                    Number(manageOpeningCash || 0) +
                    Number(manageOpeningBank || 0) +
                    Number(manageCapitalCash || 0) +
                    Number(manageCapitalBank || 0),
                    dec
                  )}
                </span>
              </div>

              <button
                type="submit"
                disabled={loading}
                className="w-full py-2.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-xs transition active:scale-[0.99] cursor-pointer flex items-center justify-center gap-1.5 disabled:opacity-50"
              >
                <Sliders className="w-3.5 h-3.5" />
                <span>{loading ? "Saving..." : "Save Balances"}</span>
              </button>
            </form>
          )}
        </div>
      </div>
    </div>
  );
}
