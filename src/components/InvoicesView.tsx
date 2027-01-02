import { formatQuantity } from "../utils/billDisplay";
import React, { useState, useEffect, useMemo, useRef } from "react";
import {
  Search,
  RotateCcw,
  X,
  Plus,
  ArrowRight,
  Download,
  CopyPlus,
} from "lucide-react";
import { CurrencyIcon } from "./common/CurrencyIcon";
import type {
  Invoice,
  InvoiceDetail,
  Settings,
  Item,
  Party,
  Estimate,
  PurchaseReturn,
  InvoiceItemPayload,
  BankAccount,
} from "../types";
import { api } from "../services/api";
import { displayDate, formatLocalDate } from "../utils/dateUtils";
import { InvoiceDocModal } from "./InvoiceDocModal";
import { AppleSelect } from "./common/AppleSelect";
import { useCurrency, getDefaultCurrencyDecimals } from "../context/CurrencyContext";
import type { CompleteGstInvoice, GstSettings } from "../modules/india_gst/gstTypes";
import { gstApi } from "../modules/india_gst/gstApi";
import { GSTTaxInvoiceModal } from "../modules/india_gst/GSTTaxInvoiceModal";
import { FullEditBillModal } from "./billing/FullEditBillModal";
import { PartialReturnModal } from "./billing/PartialReturnModal";
import { useAppleDialog } from "./common/AppleDialog";
import { ResultsPagination, useResultsPage } from "./common/ResultsPagination";
import { useDesktopTable } from "../hooks/useDesktopTable";
import { downloadCsv } from "../utils/csvExport";
import { formatInvoiceShareText, copyShareText } from "../utils/shareSummary";

interface InvoicesViewProps {
  invoices: Invoice[];
  items?: Item[];
  parties?: Party[];
  settings: Settings;
  onRefresh: () => void;
  onDuplicateInvoice?: (invoiceId: string) => void;
  showGst?: boolean;
}

export const InvoicesView: React.FC<InvoicesViewProps> = ({
  invoices,
  items = [],
  parties = [],
  settings,
  onRefresh,
  onDuplicateInvoice,
  showGst = false,
}) => {
  const { currencyCode, currencySymbol, formatCurrency } = useCurrency();
  const currency = currencySymbol || settings.currency_symbol || "₹";
  const dec = getDefaultCurrencyDecimals(currencyCode);
  const { alert: appleAlert, confirm: appleConfirm, toast } = useAppleDialog();
  const creditPayLockRef = useRef(false);
  const voidLockRef = useRef(false);
  const [convertPaymentMethod, setConvertPaymentMethod] = useState<"CASH" | "CARD" | "BANK" | "UPI" | "CREDIT">("CASH");
  const [activeTab, setActiveTab] = useState<"invoices" | "estimates" | "returns">("invoices");
  const [searchTerm, setSearchTerm] = useState("");
  const [typeFilter, setTypeFilter] = useState("ALL");
  const [statusFilter, setStatusFilter] = useState("ALL");
  const showTable = useDesktopTable();
  const [editing, setEditing] = useState<Invoice | null>(null);
  const [partialReturnTargetId, setPartialReturnTargetId] = useState<string | null>(null);
  const [selectedInvoiceDetail, setSelectedInvoiceDetail] = useState<InvoiceDetail | null>(null);
  const [selectedGstInvoice, setSelectedGstInvoice] = useState<CompleteGstInvoice | null>(null);
  const [gstSettings, setGstSettings] = useState<GstSettings | null>(null);

  const handleOpenGstInvoice = async (id: string) => {
    try {
      const [completeInv, gSettings] = await Promise.all([
        gstApi.getGstInvoice(id),
        gstSettings ? Promise.resolve(gstSettings) : gstApi.getGstSettings(),
      ]);
      setGstSettings(gSettings);
      setSelectedGstInvoice(completeInv);
    } catch (err) {
      appleAlert("Failed to load GST invoice: " + err);
    }
  };

  // Estimates state
  const [estimates, setEstimates] = useState<Estimate[]>([]);
  const [isCreateQuoteOpen, setIsCreateQuoteOpen] = useState(false);
  const [quotePartyId, setQuotePartyId] = useState("");
  const [quotePartyName, setQuotePartyName] = useState("");
  const [quoteExpiry, setQuoteExpiry] = useState(
    formatLocalDate(new Date(Date.now() + 15 * 24 * 3600 * 1000))
  );
  const [quoteItems, setQuoteItems] = useState<InvoiceItemPayload[]>([]);
  const [quoteNotes, setQuoteNotes] = useState("Quotation valid for 15 days from issuance.");
  const [isSubmittingQuote, setIsSubmittingQuote] = useState(false);
  const [isConvertingId, setIsConvertingId] = useState<string | null>(null);

  // Purchase Returns state
  const [purchaseReturns, setPurchaseReturns] = useState<PurchaseReturn[]>([]);
  const [isCreateReturnOpen, setIsCreateReturnOpen] = useState(false);
  const [returnPartyId, setReturnPartyId] = useState("");
  const [returnPartyName, setReturnPartyName] = useState("");
  const [returnReason, setReturnReason] = useState("Damaged / Defective Stock");
  const [returnItems, setReturnItems] = useState<InvoiceItemPayload[]>([]);
  const [returnNotes, setReturnNotes] = useState("Debit note deducted from vendor payable.");
  const [isSubmittingReturn, setIsSubmittingReturn] = useState(false);

  // Void modal state
  const [voidTarget, setVoidTarget] = useState<Invoice | null>(null);
  const [voidAction, setVoidAction] = useState<"RETURN" | "CANCEL">("RETURN");
  const [voidReason, setVoidReason] = useState("Customer Return / Exchange");
  const [isProcessingVoid, setIsProcessingVoid] = useState(false);

  // Credit bill settlement modal state
  const [creditPayTarget, setCreditPayTarget] = useState<Invoice | null>(null);
  const [creditPayAmount, setCreditPayAmount] = useState<string>("");
  const [creditPayMethod, setCreditPayMethod] = useState<string>("CASH");
  const [creditPayBankId, setCreditPayBankId] = useState<string>("");
  const [bankAccounts, setBankAccounts] = useState<BankAccount[]>([]);
  const [creditPayNotes, setCreditPayNotes] = useState<string>("");
  const [isSubmittingCreditPay, setIsSubmittingCreditPay] = useState<boolean>(false);

  const handleOpenCreditPayModal = async (inv: Invoice) => {
    setCreditPayTarget(inv);
    const due = Math.max(0, inv.total_amount - (inv.paid_amount || 0));
    setCreditPayAmount(due > 0 ? due.toFixed(dec) : inv.total_amount.toFixed(dec));
    setCreditPayMethod("CASH");
    setCreditPayNotes(
      inv.invoice_type === "PURCHASE"
        ? `Supplier payment for Bill #${inv.invoice_number}`
        : `Payment for Credit Bill #${inv.invoice_number}`
    );
    try {
      const banks = await api.listBankAccounts();
      setBankAccounts(banks);
      const primary = banks.find((b) => b.is_primary) || banks[0];
      setCreditPayBankId(primary?.id || "");
    } catch {
      setBankAccounts([]);
    }
  };

  const handleExecuteCreditPay = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (creditPayLockRef.current) return;
    if (!creditPayTarget) return;

    const amt = parseFloat(creditPayAmount);
    const remainingDue = Math.max(0, Math.round((creditPayTarget.total_amount - creditPayTarget.paid_amount) * 100) / 100);
    if (!Number.isFinite(amt) || amt <= 0) {
      appleAlert({
        title: "Validation Error",
        message: "Please enter a valid payment amount.",
        type: "warning",
      });
      return;
    }
    if (amt > remainingDue + 0.01) {
      appleAlert({
        title: "Overpayment Blocked",
        message: remainingDue <= 0
          ? "This invoice is already fully settled."
          : `Amount exceeds remaining due (${formatCurrency(remainingDue)}). Record any excess separately as an advance.`,
        type: "warning",
      });
      return;
    }

    const isPurchase = creditPayTarget.invoice_type === "PURCHASE";

    creditPayLockRef.current = true;
    try {
      setIsSubmittingCreditPay(true);
      await api.recordPayment({
        id: "",
        invoice_id: creditPayTarget.id,
        party_id: creditPayTarget.party_id || "",
        party_name: creditPayTarget.party_name || (isPurchase ? "Supplier" : "Customer"),
        amount: amt,
        payment_type: isPurchase ? "OUT" : "IN",
        payment_method: creditPayMethod,
        payment_date: formatLocalDate(),
        reference: `${isPurchase ? "Supplier Payment" : "Credit Settlement"} #${creditPayTarget.invoice_number}`,
        notes:
          creditPayNotes ||
          `${isPurchase ? "Supplier bill payment" : "Credit settlement"} for #${creditPayTarget.invoice_number}`,
        bank_account_id: creditPayMethod !== "CASH" ? (creditPayBankId || null) : null,
      });
      setCreditPayTarget(null);
      toast({
        message: `Successfully recorded ${isPurchase ? "supplier payout" : "payment"} of ${formatCurrency(amt)} for #${creditPayTarget.invoice_number}`,
        type: "success",
      });
      onRefresh();
    } catch (err) {
      appleAlert({
        title: "Payment Settlement Error",
        message: String(err),
        type: "error",
      });
    } finally {
      creditPayLockRef.current = false;
      setIsSubmittingCreditPay(false);
    }
  };

  const loadEstimates = async () => {
    try {
      const data = await api.listEstimates();
      setEstimates(data);
    } catch (e) {
      console.error("Failed to load estimates:", e);
    }
  };

  const loadReturns = async () => {
    try {
      const data = await api.listPurchaseReturns();
      setPurchaseReturns(data);
    } catch (e) {
      console.error("Failed to load purchase returns:", e);
    }
  };

  useEffect(() => {
    if (activeTab === "estimates") {
      loadEstimates();
    } else if (activeTab === "returns") {
      loadReturns();
    }
  }, [activeTab]);

  const filteredInvoices = useMemo(() => {
    const term = searchTerm.toLowerCase().trim();
    return invoices.filter((inv) => {
      const matchesType = typeFilter === "ALL" || inv.invoice_type === typeFilter;
      const matchesStatus = statusFilter === "ALL" || inv.status === statusFilter;
      if (!matchesType || !matchesStatus) return false;
      if (!term) return true;
      return (
        inv.invoice_number.toLowerCase().includes(term) ||
        inv.party_name.toLowerCase().includes(term)
      );
    });
  }, [invoices, typeFilter, statusFilter, searchTerm]);

  const filteredEstimates = useMemo(() => {
    const term = searchTerm.toLowerCase().trim();
    return estimates.filter((e) => {
      if (!term) return true;
      return (
        e.estimate_number.toLowerCase().includes(term) ||
        e.party_name.toLowerCase().includes(term)
      );
    });
  }, [estimates, searchTerm]);

  const filteredReturns = useMemo(() => {
    const term = searchTerm.toLowerCase().trim();
    return purchaseReturns.filter((r) => {
      if (!term) return true;
      return (
        r.return_number.toLowerCase().includes(term) ||
        r.party_name.toLowerCase().includes(term) ||
        r.reason.toLowerCase().includes(term)
      );
    });
  }, [purchaseReturns, searchTerm]);

  const invoicePage = useResultsPage(filteredInvoices, JSON.stringify([searchTerm, typeFilter, statusFilter]));
  const estimatePage = useResultsPage(filteredEstimates, searchTerm);
  const returnPage = useResultsPage(filteredReturns, searchTerm);
  const activePage = { invoices: invoicePage, estimates: estimatePage, returns: returnPage }[activeTab];
  const activePageLabel = { invoices: "invoices", estimates: "estimates", returns: "purchase returns" }[activeTab];

  const editButton = (invoice: Invoice) =>
    (invoice.invoice_type === "SALE" || invoice.invoice_type === "PURCHASE") &&
    invoice.status !== "CANCELLED" && invoice.status !== "RETURNED" && (
      <button
        type="button"
        className="px-2 py-1 text-[11px] font-semibold rounded-lg text-[#132340] bg-blue-50 hover:bg-blue-100 whitespace-nowrap"
        onClick={() => setEditing(invoice)}
      >
        Edit Bill
      </button>
    );

  const handleOpenInvoice = async (id: string) => {
    try {
      const detail = await api.getInvoice(id);
      setSelectedInvoiceDetail(detail);
    } catch (err) {
      appleAlert("Failed to load invoice: " + err);
    }
  };

  const handleOpenVoidModal = (invoice: Invoice) => {
    setVoidTarget(invoice);
    setVoidAction("RETURN");
    setVoidReason(
      invoice.invoice_type === "PURCHASE"
        ? "Returned to supplier"
        : "Customer requested return / refund"
    );
  };

  const handleExecuteVoid = async () => {
    if (voidLockRef.current) return;
    if (!voidTarget) return;

    voidLockRef.current = true;
    try {
      setIsProcessingVoid(true);
      await api.voidOrDeleteInvoice(voidTarget.id, voidAction, voidReason.trim() || "Voided");
      setVoidTarget(null);
      toast({ message: voidAction === "CANCEL" ? "Invoice cancelled!" : "Return processed!", type: "success" });
      onRefresh();
    } catch (err) {
      appleAlert("Error processing invoice: " + err);
    } finally {
      voidLockRef.current = false;
      setIsProcessingVoid(false);
    }
  };

  const handleConvertEstimate = async (estimateId: string) => {
    const ok = await appleConfirm({
      title: "Convert Quotation to Sale",
      message: `Convert this quotation into a completed sale (${convertPaymentMethod})? Stock will be deducted automatically.`,
      confirmText: "Convert",
    });
    if (ok) {
      try {
        setIsConvertingId(estimateId);
        const inv = await api.convertEstimateToInvoice(estimateId, convertPaymentMethod);
        toast({ message: `Converted into Invoice #${inv.invoice_number}`, type: "success" });
        await loadEstimates();
        onRefresh();
      } catch (e) {
        appleAlert("Conversion failed: " + e);
      } finally {
        setIsConvertingId(null);
      }
    }
  };

  const handleAddQuoteItem = (itemId: string) => {
    const found = items.find((i) => i.id === itemId);
    if (!found) return;
    setQuoteItems((prev) => [
      ...prev,
      {
        item_id: found.id,
        item_name: found.name,
        quantity: 1,
        unit: found.unit,
        unit_price: found.sale_price,
        discount_percent: 0,
        tax_rate: (settings.tax_preset || "").toUpperCase() === "NO_TAX" ? 0 : (found.tax_rate ?? settings.default_tax_rate),
        line_total: found.sale_price,
      },
    ]);
  };

  const handleCreateQuote = async (e: React.FormEvent) => {
    e.preventDefault();
    if (quoteItems.length === 0) {
      appleAlert("Please add at least one line item.");
      return;
    }
    if (!quotePartyName.trim()) {
      appleAlert("Please enter customer name.");
      return;
    }

    try {
      setIsSubmittingQuote(true);
      await api.createEstimate({
        party_id: quotePartyId || null,
        party_name: quotePartyName.trim(),
        estimate_date: formatLocalDate(),
        expiry_date: quoteExpiry,
        items: quoteItems,
        notes: quoteNotes,
      });
      setIsCreateQuoteOpen(false);
      setQuoteItems([]);
      await loadEstimates();
    } catch (err) {
      appleAlert("Failed to create quotation: " + err);
    } finally {
      setIsSubmittingQuote(false);
    }
  };

  const handleAddReturnItem = (itemId: string) => {
    const found = items.find((i) => i.id === itemId);
    if (!found) return;
    const isInclusiveMode = (settings.tax_mode || "EXCLUSIVE").toUpperCase() === "INCLUSIVE";
    const rate = found.tax_rate ?? settings.default_tax_rate ?? 0;
    const price = found.purchase_price || found.sale_price;
    const lineTotal = isInclusiveMode
      ? Math.round(price * 100) / 100
      : Math.round(price * (1 + rate / 100) * 100) / 100;
    setReturnItems((prev) => [
      ...prev,
      {
        item_id: found.id,
        item_name: found.name,
        quantity: 1,
        unit: found.unit,
        unit_price: price,
        discount_percent: 0,
        tax_rate: rate,
        line_total: lineTotal,
      },
    ]);
  };

  const handleCreateReturn = async (e: React.FormEvent) => {
    e.preventDefault();
    if (returnItems.length === 0) {
      appleAlert("Please add at least one item to return.");
      return;
    }
    if (!returnPartyName.trim()) {
      appleAlert("Please enter supplier name.");
      return;
    }

    try {
      setIsSubmittingReturn(true);
      await api.createPurchaseReturn({
        party_id: returnPartyId || null,
        party_name: returnPartyName.trim(),
        return_date: formatLocalDate(),
        reason: returnReason,
        notes: returnNotes,
        items: returnItems,
      });
      setIsCreateReturnOpen(false);
      setReturnItems([]);
      await loadReturns();
      onRefresh();
    } catch (err) {
      appleAlert("Failed to create debit note: " + err);
    } finally {
      setIsSubmittingReturn(false);
    }
  };

  return (
    <div className="space-y-5 max-w-6xl mx-auto select-none">
      
      {/* Top Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 border-b border-black/[0.07]">
        <div>
          <h1 className="text-xl sm:text-2xl font-bold tracking-tight text-[#1D1D1F]">
            Sales & Invoices
          </h1>
          <p className="text-xs text-[#86868B] mt-0.5">
            Audit history of completed sales, purchase orders, quotations, and returns
          </p>
        </div>

        {/* Action Button depending on tab */}
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => {
              const dateTag = formatLocalDate();
              if (activeTab === "estimates") {
                downloadCsv(
                  `quotations-${dateTag}`,
                  ["Quotation #", "Party Name", "Date", "Expiry Date", "Total", "Status", "Notes"],
                  filteredEstimates.map((e) => [
                    e.estimate_number,
                    e.party_name,
                    e.estimate_date,
                    e.expiry_date,
                    e.total_amount,
                    e.status,
                    e.notes,
                  ])
                );
              } else if (activeTab === "returns") {
                downloadCsv(
                  `purchase-returns-${dateTag}`,
                  ["Return #", "Supplier", "Return Date", "Total", "Reason", "Notes"],
                  filteredReturns.map((r) => [
                    r.return_number,
                    r.party_name,
                    r.return_date,
                    r.total_amount,
                    r.reason,
                    r.notes,
                  ])
                );
              } else {
                downloadCsv(
                  `invoices-${dateTag}`,
                  ["Invoice #", "Type", "Party Name", "Date", "Due Date", "Subtotal", "Discount", "Tax", "Total", "Paid", "Status", "Payment Method"],
                  filteredInvoices.map((inv) => [
                    inv.invoice_number,
                    inv.invoice_type,
                    inv.party_name,
                    inv.invoice_date,
                    inv.due_date,
                    inv.subtotal,
                    inv.discount_amount,
                    inv.tax_amount,
                    inv.total_amount,
                    inv.paid_amount,
                    inv.status,
                    inv.payment_method,
                  ])
                );
              }
              toast({ message: "CSV exported successfully", type: "success" });
            }}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-2xs transition apple-press cursor-pointer"
          >
            <Download className="w-3.5 h-3.5" />
            <span>Export CSV</span>
          </button>

          {activeTab === "estimates" && (
            <button
              onClick={() => {
                setQuotePartyId("");
                setQuotePartyName("");
                setQuoteItems([]);
                setIsCreateQuoteOpen(true);
              }}
              className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold shadow-xs transition apple-press"
            >
              <Plus className="w-3.5 h-3.5 stroke-[2.5]" />
              <span>New Quotation</span>
            </button>
          )}

          {activeTab === "returns" && (
            <button
              onClick={() => {
                setReturnPartyId("");
                setReturnPartyName("");
                setReturnItems([]);
                setIsCreateReturnOpen(true);
              }}
              className="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl bg-[#FF3B30] hover:bg-[#E02E24] text-white text-xs font-semibold shadow-xs transition apple-press"
            >
              <Plus className="w-3.5 h-3.5 stroke-[2.5]" />
              <span>Record Return</span>
            </button>
          )}
        </div>
      </div>

      {/* Segmented Mode Switcher */}
      <div className="flex flex-wrap items-center justify-between gap-3 p-3 rounded-2xl apple-card shrink-0">
        <div className="flex items-center p-0.5 bg-[#F5F5F7] rounded-xl border border-black/[0.06] text-xs">
          <button
            onClick={() => setActiveTab("invoices")}
            className={`px-3 py-1 rounded-lg text-xs font-medium transition ${
              activeTab === "invoices"
                ? "bg-white text-[#1D1D1F] shadow-xs font-semibold"
                : "text-[#86868B] hover:text-[#1D1D1F]"
            }`}
          >
            Invoices ({formatQuantity(invoices.length)})
          </button>
          <button
            onClick={() => setActiveTab("estimates")}
            className={`px-3 py-1 rounded-lg text-xs font-medium transition ${
              activeTab === "estimates"
                ? "bg-white text-[#1D1D1F] shadow-xs font-semibold"
                : "text-[#86868B] hover:text-[#1D1D1F]"
            }`}
          >
            Quotations ({formatQuantity(estimates.length)})
          </button>
          <button
            onClick={() => setActiveTab("returns")}
            className={`px-3 py-1 rounded-lg text-xs font-medium transition ${
              activeTab === "returns"
                ? "bg-white text-[#1D1D1F] shadow-xs font-semibold"
                : "text-[#86868B] hover:text-[#1D1D1F]"
            }`}
          >
            Purchase Returns ({formatQuantity(purchaseReturns.length)})
          </button>
        </div>

        {/* Search & Filters */}
        <div className="flex flex-wrap items-center gap-2">
          {activeTab === "invoices" && (
            <>
              <AppleSelect
                value={typeFilter}
                onChange={setTypeFilter}
                options={[
                  { value: "ALL", label: "All Types" },
                  { value: "SALE", label: "Sales" },
                  { value: "PURCHASE", label: "Purchases" },
                  { value: "RETURN", label: "Returns" },
                ]}
                className="w-32"
                buttonClassName="bg-[#F5F5F7] py-1.5"
              />

              <AppleSelect
                value={statusFilter}
                onChange={setStatusFilter}
                options={[
                  { value: "ALL", label: "All Status" },
                  { value: "PAID", label: "Paid" },
                  { value: "CREDIT", label: "Credit" },
                  { value: "PARTIAL", label: "Partial" },
                  { value: "UNPAID", label: "Unpaid" },
                  { value: "RETURNED", label: "Returned" },
                ]}
                className="w-32"
                buttonClassName="bg-[#F5F5F7] py-1.5"
              />
            </>
          )}

          <div className="relative min-w-[180px]">
            <Search className="w-4 h-4 text-[#86868B] absolute left-3.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              placeholder="Search..."
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              className="w-full bg-[#F5F5F7] border border-black/[0.06] rounded-xl pl-10 pr-3 py-1.5 text-xs text-[#1D1D1F] placeholder:text-[#86868B] focus:outline-none focus:border-black"
            />
          </div>
        </div>
      </div>

      <ResultsPagination {...activePage.pagination} itemLabel={activePageLabel} />

      {/* TAB 1: Invoices Table */}
      {activeTab === "invoices" && (
        <>
          {showTable && <div className="apple-card rounded-2xl overflow-x-auto shadow-2xs">
            <table className="w-full text-xs text-left">
              <thead>
                <tr className="border-b border-black/[0.06] bg-[#FBFBFC] text-[#86868B] font-semibold text-[11px]">
                  <th className="py-3 px-4">Invoice #</th>
                  <th className="py-3 px-3">Date</th>
                  <th className="py-3 px-3">Type</th>
                  <th className="py-3 px-3">Customer / Supplier</th>
                  <th className="py-3 px-3 text-right">Amount</th>
                  <th className="py-3 px-3 text-center">Status</th>
                  <th className="py-3 px-4 text-right">Receipt & Actions</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-black/[0.04]">
                {invoicePage.visibleItems.map((inv) => {
                  const isPaid = inv.status === "PAID";
                  const isReturn = inv.status === "RETURNED";
                  const remainingDue = Math.max(0, inv.total_amount - (inv.paid_amount || 0));

                  return (
                    <tr key={inv.id} className="hover:bg-[#FBFBFC] transition-colors">
                      <td className="py-3.5 px-4 font-mono font-bold text-xs text-[#1D1D1F]">
                        {inv.invoice_number}
                      </td>
                      <td className="py-3.5 px-3 text-[#6E6E73] text-[11px]">
                        {displayDate(inv.invoice_date)}
                      </td>
                      <td className="py-3.5 px-3">
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-semibold ${
                            inv.invoice_type === "SALE"
                              ? "bg-emerald-50 text-emerald-700 border border-emerald-200/50"
                              : "bg-black/5 text-black border border-black/10"
                          }`}
                        >
                          {inv.invoice_type}
                        </span>
                      </td>
                      <td className="py-3.5 px-3 font-medium text-[#1D1D1F]">
                        {inv.party_name}
                      </td>
                      <td className="py-3.5 px-3 text-right font-mono font-bold text-[#1D1D1F]">
                        {formatCurrency(inv.total_amount)}
                      </td>
                      <td className="py-3.5 px-3 text-center">
                        <span
                          className={`px-2 py-0.5 rounded-md text-[10px] font-semibold ${
                            isReturn
                              ? "bg-black/[0.06] text-[#86868B] line-through"
                              : isPaid
                              ? "bg-[#34C759]/10 text-[#34C759]"
                              : inv.status === "CREDIT"
                              ? "bg-[#FF3B30]/10 text-[#FF3B30] border border-[#FF3B30]/20 font-bold"
                              : "bg-[#FF9500]/10 text-[#FF9500]"
                          }`}
                        >
                          {inv.status}
                        </span>
                        {remainingDue > 0.009 && !isReturn && (
                          <div className="text-[10px] font-mono font-bold text-[#FF3B30] mt-0.5 whitespace-nowrap">
                            Due: {formatCurrency(remainingDue)}
                          </div>
                        )}
                      </td>
                      <td className="py-3.5 px-4 text-right">
                        <div className="inline-flex items-center gap-1.5">
                          <button
                            onClick={() => (showGst ? handleOpenGstInvoice(inv.id) : handleOpenInvoice(inv.id))}
                            className={`px-2.5 py-1 rounded-lg text-[11px] font-semibold transition apple-press cursor-pointer ${
                              inv.invoice_type === "PURCHASE"
                                ? "bg-amber-100 hover:bg-amber-200 text-amber-950"
                                : showGst
                                ? "bg-[#FF9500] hover:bg-[#E68600] text-black"
                                : "bg-[#132340] hover:bg-[#1B3159] text-white"
                            }`}
                            title="Open Bill"
                          >
                            {inv.invoice_type === "PURCHASE" ? "Purchase Bill" : showGst ? "GST Bill" : "View Bill"}
                          </button>
                          {editButton(inv)}
                          <button
                            type="button"
                            onClick={async () => {
                              if (onDuplicateInvoice) {
                                onDuplicateInvoice(inv.id);
                                return;
                              }
                              const summaryText = formatInvoiceShareText({
                                businessName: settings.business_name,
                                phone: settings.phone,
                                currencySymbol: currency,
                                invoiceNumber: inv.invoice_number,
                                invoiceDate: inv.invoice_date,
                                partyName: inv.party_name,
                                totalAmount: inv.total_amount,
                                paidAmount: inv.paid_amount || 0,
                                status: inv.status,
                                upiId: gstSettings?.upi_id,
                              });
                              const ok = await copyShareText(summaryText);
                              toast({
                                message: ok ? `Copied bill summary for ${inv.invoice_number}` : "Clipboard unavailable",
                                type: ok ? "success" : "error",
                              });
                            }}
                            title="Duplicate Bill as Editable POS Draft"
                            className="p-1 rounded-lg text-[#6E6E73] hover:text-[#1D1D1F] hover:bg-black/[0.05] cursor-pointer"
                          >
                            <CopyPlus className="w-3.5 h-3.5" />
                          </button>
                          <span className="inline-flex w-[42px] justify-center shrink-0">
                            {remainingDue > 0.009 && inv.invoice_type !== "RETURN" && inv.status !== "RETURNED" && inv.status !== "CANCELLED" && (
                              <button
                                onClick={() => handleOpenCreditPayModal(inv)}
                                className="px-2.5 py-1 rounded-lg bg-[#34C759] hover:bg-[#2DB34E] text-black text-[11px] font-bold shadow-2xs transition apple-press cursor-pointer inline-flex items-center gap-1"
                                title={inv.invoice_type === "PURCHASE" ? "Pay Supplier Bill" : "Collect Payment / Settle Credit Bill"}
                              >
                                <span>Pay</span>
                              </button>
                            )}
                          </span>
                          {inv.invoice_type === "SALE" && inv.status !== "RETURNED" && inv.status !== "CANCELLED" && (
                            <button
                              onClick={() => setPartialReturnTargetId(inv.id)}
                              className="px-2 py-1 rounded-lg bg-rose-50 hover:bg-rose-100 text-rose-700 text-[11px] font-semibold transition cursor-pointer"
                              title="Item-Level Partial Return"
                            >
                              Return
                            </button>
                          )}
                          {inv.invoice_type !== "RETURN" && inv.status !== "RETURNED" && inv.status !== "CANCELLED" && (
                            <button
                              onClick={() => handleOpenVoidModal(inv)}
                              title="Full Void / Cancel Bill"
                              className="p-1 rounded-lg text-[#86868B] hover:text-[#FF3B30] hover:bg-black/[0.05]"
                            >
                              <RotateCcw className="w-3.5 h-3.5" />
                            </button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>}

          {!showTable && <div className="space-y-2.5">
            {invoicePage.visibleItems.map((inv) => {
              const remainingDue = Math.max(0, inv.total_amount - (inv.paid_amount || 0));
              const isReturn = inv.status === "RETURNED";

              return (
                <div
                  key={inv.id}
                  className="apple-card p-3.5 rounded-2xl flex flex-col gap-2 shadow-2xs"
                >
                  <div className="flex justify-between items-start">
                    <div>
                      <div className="font-bold text-xs font-mono text-[#1D1D1F]">
                        {inv.invoice_number}
                      </div>
                      <div className="text-[11px] font-medium text-[#6E6E73] mt-0.5">
                        {inv.party_name}
                      </div>
                    </div>
                    <div className="text-right">
                      <span className="font-bold font-mono text-sm text-[#1D1D1F] block">
                        {formatCurrency(inv.total_amount)}
                      </span>
                      {remainingDue > 0.009 && !isReturn && (
                        <span className="text-[10px] font-mono font-bold text-[#FF3B30]">
                          Due: {formatCurrency(remainingDue)}
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-wrap gap-2 items-center justify-between pt-1 border-t border-black/[0.04] text-[11px] text-[#86868B]">
                    <span>{displayDate(inv.invoice_date)} · {inv.payment_method}</span>
                    <div className="flex flex-wrap items-center gap-1.5">
                      <button
                        onClick={() => (showGst ? handleOpenGstInvoice(inv.id) : handleOpenInvoice(inv.id))}
                        className={`px-2 py-1 rounded-lg text-[10px] font-semibold transition apple-press cursor-pointer ${
                          inv.invoice_type === "PURCHASE"
                            ? "bg-amber-100 text-amber-950"
                            : showGst
                            ? "bg-[#FF9500] text-black"
                            : "bg-[#132340] text-white"
                        }`}
                      >
                        {inv.invoice_type === "PURCHASE" ? "Purchase Bill" : showGst ? "GST" : "View"}
                      </button>
                      {editButton(inv)}
                      <button
                        type="button"
                        onClick={async () => {
                          if (onDuplicateInvoice) {
                            onDuplicateInvoice(inv.id);
                            return;
                          }
                          const summaryText = formatInvoiceShareText({
                            businessName: settings.business_name,
                            phone: settings.phone,
                            currencySymbol: currency,
                            invoiceNumber: inv.invoice_number,
                            invoiceDate: inv.invoice_date,
                            partyName: inv.party_name,
                            totalAmount: inv.total_amount,
                            paidAmount: inv.paid_amount || 0,
                            status: inv.status,
                            upiId: gstSettings?.upi_id,
                          });
                          const ok = await copyShareText(summaryText);
                          toast({
                            message: ok ? `Copied summary for ${inv.invoice_number}` : "Clipboard unavailable",
                            type: ok ? "success" : "error",
                          });
                        }}
                        title="Duplicate as POS Draft"
                        className="p-1 rounded-lg text-[#6E6E73] hover:text-[#1D1D1F]"
                      >
                        <CopyPlus className="w-3.5 h-3.5" />
                      </button>
                      {remainingDue > 0.009 && inv.invoice_type !== "RETURN" && inv.status !== "RETURNED" && inv.status !== "CANCELLED" && (
                        <button
                          onClick={() => handleOpenCreditPayModal(inv)}
                          className="px-2.5 py-1 rounded-lg bg-[#34C759] text-black text-[10px] font-bold transition apple-press cursor-pointer"
                        >
                          Pay
                        </button>
                      )}
                      {inv.invoice_type === "SALE" && inv.status !== "RETURNED" && inv.status !== "CANCELLED" && (
                        <button
                          onClick={() => setPartialReturnTargetId(inv.id)}
                          className="px-2 py-1 rounded-lg bg-rose-50 text-rose-700 text-[10px] font-semibold"
                        >
                          Return
                        </button>
                      )}
                      {inv.invoice_type !== "RETURN" && inv.status !== "RETURNED" && inv.status !== "CANCELLED" && (
                        <button
                          onClick={() => handleOpenVoidModal(inv)}
                          title="Full Void / Cancel"
                          className="p-1 rounded-lg text-[#86868B] hover:text-[#FF3B30]"
                        >
                          <RotateCcw className="w-3.5 h-3.5" />
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>}
        </>
      )}

      {/* TAB 2: Quotations Table */}
      {activeTab === "estimates" && (
        <div className="apple-card rounded-2xl overflow-x-auto shadow-2xs">
          <table className="w-full text-xs text-left">
            <thead>
              <tr className="border-b border-black/[0.06] bg-[#FBFBFC] text-[#86868B] font-semibold text-[11px]">
                <th className="py-3 px-4">Quote #</th>
                <th className="py-3 px-3">Date</th>
                <th className="py-3 px-3">Customer</th>
                <th className="py-3 px-3 text-right">Total</th>
                <th className="py-3 px-3 text-center">Status</th>
                <th className="py-3 px-4 text-right">Convert</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-black/[0.04]">
              {estimatePage.visibleItems.map((est) => (
                <tr key={est.id} className="hover:bg-[#FBFBFC] transition-colors">
                  <td className="py-3.5 px-4 font-mono font-bold text-xs text-[#1D1D1F]">
                    {est.estimate_number}
                  </td>
                  <td className="py-3.5 px-3 text-[#6E6E73] text-[11px]">
                    {displayDate(est.estimate_date)}
                  </td>
                  <td className="py-3.5 px-3 font-medium text-[#1D1D1F]">
                    {est.party_name}
                  </td>
                  <td className="py-3.5 px-3 text-right font-mono font-bold text-[#1D1D1F]">
                    {formatCurrency(est.total_amount)}
                  </td>
                  <td className="py-3.5 px-3 text-center">
                    <span
                      className={`px-2 py-0.5 rounded-md text-[10px] font-semibold ${
                        est.status === "CONVERTED"
                          ? "bg-[#34C759]/10 text-[#34C759]"
                          : "bg-[#FF9500]/10 text-[#FF9500]"
                      }`}
                    >
                      {est.status}
                    </span>
                  </td>
                  <td className="py-3.5 px-4 text-right">
                    {est.status !== "CONVERTED" && (
                      <div className="inline-flex items-center gap-1.5">
                        <select
                          value={convertPaymentMethod}
                          onChange={(e) => setConvertPaymentMethod(e.target.value as any)}
                          className="px-2 py-1 rounded-lg border border-black/[0.1] bg-white text-[11px] font-semibold text-[#1D1D1F]"
                        >
                          <option value="CASH">Cash</option>
                          <option value="CARD">Card</option>
                          <option value="BANK">Bank</option>
                          <option value="CREDIT">Credit</option>
                        </select>
                        <button
                          onClick={() => handleConvertEstimate(est.id)}
                          disabled={isConvertingId === est.id}
                          className="inline-flex items-center gap-1 px-3 py-1 rounded-lg bg-[#132340] hover:bg-[#1B3159] text-white text-[11px] font-bold transition apple-press cursor-pointer"
                        >
                          <span>Convert to Sale</span>
                          <ArrowRight className="w-3 h-3" />
                        </button>
                      </div>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {/* TAB 3: Purchase Returns Table */}
      {activeTab === "returns" && (
        <div className="apple-card rounded-2xl overflow-x-auto shadow-2xs">
          <table className="w-full text-xs text-left">
            <thead>
              <tr className="border-b border-black/[0.06] bg-[#FBFBFC] text-[#86868B] font-semibold text-[11px]">
                <th className="py-3 px-4">Debit Note #</th>
                <th className="py-3 px-3">Date</th>
                <th className="py-3 px-3">Supplier</th>
                <th className="py-3 px-3">Reason</th>
                <th className="py-3 px-4 text-right">Amount Credited</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-black/[0.04]">
              {returnPage.visibleItems.map((ret) => (
                <tr key={ret.id} className="hover:bg-[#FBFBFC] transition-colors">
                  <td className="py-3.5 px-4 font-mono font-bold text-xs text-[#FF3B30]">
                    {ret.return_number}
                  </td>
                  <td className="py-3.5 px-3 text-[#6E6E73] text-[11px]">
                    {displayDate(ret.return_date)}
                  </td>
                  <td className="py-3.5 px-3 font-medium text-[#1D1D1F]">
                    {ret.party_name}
                  </td>
                  <td className="py-3.5 px-3 text-[#6E6E73] text-[11px]">
                    {ret.reason}
                  </td>
                  <td className="py-3.5 px-4 text-right font-mono font-bold text-[#FF3B30]">
                    {formatCurrency(ret.total_amount)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {/* VOID / RETURN MODAL */}
      {voidTarget && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-sm border border-black/[0.08] overflow-hidden animate-in fade-in zoom-in-95 duration-150 text-black">
            <div className="px-5 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB]">
              <div>
                <h3 className="text-sm font-bold text-black tracking-tight">
                  {voidTarget.invoice_type === "PURCHASE" ? "Return Purchase" : "Refund Sale"}
                </h3>
                <p className="text-[11px] text-neutral-400 font-mono">#{voidTarget.invoice_number}</p>
              </div>
              <button
                onClick={() => setVoidTarget(null)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-5 space-y-3.5">
              <div className="grid grid-cols-2 gap-2">
                <button
                  type="button"
                  onClick={() => setVoidAction("RETURN")}
                  className={`py-2 rounded-xl border text-xs font-bold transition cursor-pointer ${
                    voidAction === "RETURN"
                      ? "bg-[#1D1D1F] text-white border-[#1D1D1F]"
                      : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08]"
                  }`}
                >
                  Return / Credit Note
                </button>
                <button
                  type="button"
                  onClick={() => setVoidAction("CANCEL")}
                  className={`py-2 rounded-xl border text-xs font-bold transition cursor-pointer ${
                    voidAction === "CANCEL"
                      ? "bg-red-600 text-white border-red-600"
                      : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08]"
                  }`}
                >
                  Cancel Invoice
                </button>
              </div>

              <div className="p-3.5 rounded-2xl bg-white border border-black/[0.08] text-xs space-y-1">
                <div className="flex justify-between text-neutral-400">
                  <span>Refund Total:</span>
                  <span className="font-mono font-bold text-red-400">
                    {formatCurrency(voidTarget.total_amount)}
                  </span>
                </div>
                <div className="text-[10px] text-neutral-500">
                  Inventory restored to stock. Audit log created.
                </div>
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Reason
                </label>
                <input
                  type="text"
                  placeholder="Optional return reason"
                  value={voidReason}
                  onChange={(e) => setVoidReason(e.target.value)}
                  className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                />
              </div>

              <div className="flex gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setVoidTarget(null)}
                  className="flex-1 py-2.5 rounded-full border border-black/[0.1] text-xs font-semibold text-black bg-white hover:bg-neutral-100 cursor-pointer shadow-xs"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={handleExecuteVoid}
                  disabled={isProcessingVoid}
                  className="flex-1 py-2.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer"
                >
                  {isProcessingVoid
                    ? "Processing..."
                    : voidAction === "CANCEL"
                      ? "Cancel Invoice"
                      : voidTarget?.invoice_type === "PURCHASE"
                        ? "Return Purchase"
                        : "Process Refund"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* CREATE QUOTATION MODAL */}
      {isCreateQuoteOpen && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-lg border border-black/[0.08] overflow-hidden flex flex-col max-h-[85vh] animate-in fade-in zoom-in-95 duration-150 text-black">
            <div className="px-5 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB]">
              <div>
                <h3 className="text-sm font-bold text-black tracking-tight">
                  Price Quotation
                </h3>
                <p className="text-[11px] text-neutral-400">
                  Estimate for customer
                </p>
              </div>
              <button
                onClick={() => setIsCreateQuoteOpen(false)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleCreateQuote} className="p-5 space-y-3.5 flex-1 overflow-y-auto">
              {parties.length > 0 && (
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Select Contact
                  </label>
                  <AppleSelect
                    value={quotePartyId}
                    onChange={(val) => {
                      if (!val) {
                        setQuotePartyId("");
                        return;
                      }
                      const p = parties.find((pty) => pty.id === val);
                      if (p) {
                        setQuotePartyId(p.id);
                        setQuotePartyName(p.name);
                      }
                    }}
                    placeholder="-- Select Contact --"
                    options={[
                      { value: "", label: "-- Select Contact --" },
                      ...parties.map((p) => ({
                        value: p.id,
                        label: `${p.name} (${p.party_type})`,
                      })),
                    ]}
                  />
                </div>
              )}

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Customer Name *
                  </label>
                  <input
                    type="text"
                    required
                    placeholder="e.g. John Doe"
                    value={quotePartyName}
                    onChange={(e) => setQuotePartyName(e.target.value)}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                  />
                </div>
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Valid Until
                  </label>
                  <input
                    type="date"
                    value={quoteExpiry}
                    onChange={(e) => setQuoteExpiry(e.target.value)}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black"
                  />
                </div>
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Add Catalog Item
                </label>
                <AppleSelect
                  value=""
                  onChange={(val) => {
                    if (val) handleAddQuoteItem(val);
                  }}
                  placeholder="-- Select Product --"
                  options={[
                    { value: "", label: "-- Select Product --" },
                    ...items.map((i) => ({
                      value: i.id,
                      label: `${i.name} (${formatCurrency(i.sale_price)})`,
                    })),
                  ]}
                />
              </div>

              {quoteItems.length > 0 && (
                <div className="space-y-2 pt-1 border-t border-black/[0.08]">
                  {quoteItems.map((qi, idx) => (
                    <div
                      key={idx}
                      className="p-2.5 rounded-xl bg-white border border-black/[0.08] space-y-2 text-xs"
                    >
                      <div className="flex items-center justify-between">
                        <div className="font-medium text-black">{qi.item_name}</div>
                        <div className="flex items-center gap-2">
                          <span className="font-mono font-bold text-black">
                            {formatCurrency(qi.line_total)}
                          </span>
                          <button
                            type="button"
                            onClick={() => setQuoteItems(quoteItems.filter((_, i) => i !== idx))}
                            className="text-neutral-400 hover:text-red-400 ml-1 cursor-pointer"
                          >
                            <X className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>
                      <div className="grid grid-cols-3 gap-2">
                        <div>
                          <label className="text-[10px] text-neutral-500 block">Qty</label>
                          <input
                            type="number"
                            min="0.01"
                            step="0.01"
                            value={qi.quantity}
                            onChange={(e) => {
                              const qty = Math.max(0.01, parseFloat(e.target.value) || 0);
                              setQuoteItems((prev) =>
                                prev.map((row, i) =>
                                  i === idx ? { ...row, quantity: qty, line_total: Math.round(qty * row.unit_price * 100) / 100 } : row
                                )
                              );
                            }}
                            className="w-full px-2 py-1 rounded-lg border border-black/10 font-mono text-xs"
                          />
                        </div>
                        <div>
                          <label className="text-[10px] text-neutral-500 block">Price</label>
                          <input
                            type="number"
                            min="0"
                            step="0.01"
                            value={qi.unit_price}
                            onChange={(e) => {
                              const price = Math.max(0, parseFloat(e.target.value) || 0);
                              setQuoteItems((prev) =>
                                prev.map((row, i) =>
                                  i === idx ? { ...row, unit_price: price, line_total: Math.round(row.quantity * price * 100) / 100 } : row
                                )
                              );
                            }}
                            className="w-full px-2 py-1 rounded-lg border border-black/10 font-mono text-xs"
                          />
                        </div>
                        <div>
                          <label className="text-[10px] text-neutral-500 block">Tax %</label>
                          <input
                            type="number"
                            min="0"
                            step="0.01"
                            value={qi.tax_rate}
                            onChange={(e) => {
                              const tax = Math.max(0, parseFloat(e.target.value) || 0);
                              setQuoteItems((prev) =>
                                prev.map((row, i) => (i === idx ? { ...row, tax_rate: tax } : row))
                              );
                            }}
                            className="w-full px-2 py-1 rounded-lg border border-black/10 font-mono text-xs"
                          />
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Notes
                </label>
                <input
                  type="text"
                  value={quoteNotes}
                  onChange={(e) => setQuoteNotes(e.target.value)}
                  className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                />
              </div>

              <div className="flex gap-2 pt-3 border-t border-black/[0.08]">
                <button
                  type="button"
                  onClick={() => setIsCreateQuoteOpen(false)}
                  className="flex-1 py-2.5 rounded-full border border-black/[0.1] text-xs font-semibold text-black bg-white hover:bg-neutral-100 cursor-pointer shadow-xs"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={isSubmittingQuote || quoteItems.length === 0}
                  className="flex-1 py-2.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer disabled:opacity-50"
                >
                  {isSubmittingQuote ? "Creating..." : "Issue Quote"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* RECORD PURCHASE RETURN MODAL */}
      {isCreateReturnOpen && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-lg border border-black/[0.08] overflow-hidden flex flex-col max-h-[85vh] animate-in fade-in zoom-in-95 duration-150 text-black">
            <div className="px-5 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB]">
              <div>
                <h3 className="text-sm font-bold text-black tracking-tight">
                  Debit Note
                </h3>
                <p className="text-[11px] text-neutral-400">
                  Return inventory to vendor
                </p>
              </div>
              <button
                onClick={() => setIsCreateReturnOpen(false)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center cursor-pointer transition"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleCreateReturn} className="p-5 space-y-3.5 flex-1 overflow-y-auto">
              {parties.filter((p) => p.party_type === "VENDOR").length > 0 && (
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Supplier
                  </label>
                  <AppleSelect
                    value={returnPartyId}
                    onChange={(val) => {
                      if (!val) {
                        setReturnPartyId("");
                        return;
                      }
                      const p = parties.find((pty) => pty.id === val);
                      if (p) {
                        setReturnPartyId(p.id);
                        setReturnPartyName(p.name);
                      }
                    }}
                    placeholder="-- Select Supplier --"
                    options={[
                      { value: "", label: "-- Select Supplier --" },
                      ...parties
                        .filter((p) => p.party_type === "VENDOR")
                        .map((p) => ({
                          value: p.id,
                          label: p.name,
                        })),
                    ]}
                  />
                </div>
              )}

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Supplier Name *
                  </label>
                  <input
                    type="text"
                    required
                    placeholder="e.g. Acme Supplies"
                    value={returnPartyName}
                    onChange={(e) => setReturnPartyName(e.target.value)}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                  />
                </div>
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Reason
                  </label>
                  <input
                    type="text"
                    value={returnReason}
                    onChange={(e) => setReturnReason(e.target.value)}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                  />
                </div>
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Add Catalog Item
                </label>
                <AppleSelect
                  value=""
                  onChange={(val) => {
                    if (val) handleAddReturnItem(val);
                  }}
                  placeholder="-- Select Item --"
                  options={[
                    { value: "", label: "-- Select Item --" },
                    ...items.map((i) => ({
                      value: i.id,
                      label: `${i.name} (${formatCurrency(i.purchase_price ? i.purchase_price : i.sale_price)})`,
                    })),
                  ]}
                />
              </div>

              {returnItems.length > 0 && (
                <div className="space-y-2 pt-1 border-t border-black/[0.08]">
                  {returnItems.map((ri, idx) => (
                    <div
                      key={idx}
                      className="p-2.5 rounded-xl bg-white border border-black/[0.08] space-y-2 text-xs"
                    >
                      <div className="flex items-center justify-between">
                        <div className="font-medium text-black">{ri.item_name}</div>
                        <div className="flex items-center gap-2">
                          <span className="font-mono font-bold text-red-500">
                            {formatCurrency(ri.line_total)}
                          </span>
                          <button
                            type="button"
                            onClick={() => setReturnItems(returnItems.filter((_, i) => i !== idx))}
                            className="text-neutral-400 hover:text-red-400 ml-1 cursor-pointer"
                          >
                            <X className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </div>
                      <div className="grid grid-cols-3 gap-2">
                        <div>
                          <label className="text-[10px] text-neutral-500 block">Qty</label>
                          <input
                            type="number"
                            min="0.01"
                            step="0.01"
                            value={ri.quantity}
                            onChange={(e) => {
                              const qty = Math.max(0.01, parseFloat(e.target.value) || 0);
                              const isIncl = (settings.tax_mode || "EXCLUSIVE").toUpperCase() === "INCLUSIVE";
                              setReturnItems((prev) =>
                                prev.map((row, i) =>
                                  i === idx ? { ...row, quantity: qty, line_total: Math.round((isIncl ? qty * row.unit_price : qty * row.unit_price * (1 + row.tax_rate / 100)) * 100) / 100 } : row
                                )
                              );
                            }}
                            className="w-full px-2 py-1 rounded-lg border border-black/10 font-mono text-xs"
                          />
                        </div>
                        <div>
                          <label className="text-[10px] text-neutral-500 block">Price</label>
                          <input
                            type="number"
                            min="0"
                            step="0.01"
                            value={ri.unit_price}
                            onChange={(e) => {
                              const price = Math.max(0, parseFloat(e.target.value) || 0);
                              const isIncl = (settings.tax_mode || "EXCLUSIVE").toUpperCase() === "INCLUSIVE";
                              setReturnItems((prev) =>
                                prev.map((row, i) =>
                                  i === idx ? { ...row, unit_price: price, line_total: Math.round((isIncl ? row.quantity * price : row.quantity * price * (1 + row.tax_rate / 100)) * 100) / 100 } : row
                                )
                              );
                            }}
                            className="w-full px-2 py-1 rounded-lg border border-black/10 font-mono text-xs"
                          />
                        </div>
                        <div>
                          <label className="text-[10px] text-neutral-500 block">Tax %</label>
                          <input
                            type="number"
                            min="0"
                            step="0.01"
                            value={ri.tax_rate}
                            onChange={(e) => {
                              const tax = Math.max(0, parseFloat(e.target.value) || 0);
                              const isIncl = (settings.tax_mode || "EXCLUSIVE").toUpperCase() === "INCLUSIVE";
                              setReturnItems((prev) =>
                                prev.map((row, i) =>
                                  i === idx ? { ...row, tax_rate: tax, line_total: Math.round((isIncl ? row.quantity * row.unit_price : row.quantity * row.unit_price * (1 + tax / 100)) * 100) / 100 } : row
                                )
                              );
                            }}
                            className="w-full px-2 py-1 rounded-lg border border-black/10 font-mono text-xs"
                          />
                        </div>
                      </div>
                    </div>
                  ))}
                </div>
              )}

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Notes
                </label>
                <input
                  type="text"
                  value={returnNotes}
                  onChange={(e) => setReturnNotes(e.target.value)}
                  className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-medium text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                />
              </div>

              <div className="flex gap-2 pt-3 border-t border-black/[0.08]">
                <button
                  type="button"
                  onClick={() => setIsCreateReturnOpen(false)}
                  className="flex-1 py-2.5 rounded-full border border-black/[0.1] text-xs font-semibold text-black bg-white hover:bg-neutral-100 cursor-pointer shadow-xs"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={isSubmittingReturn || returnItems.length === 0}
                  className="flex-1 py-2.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer disabled:opacity-50"
                >
                  {isSubmittingReturn ? "Recording..." : "Issue Debit Note"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {editing && (
        <FullEditBillModal
          invoiceId={editing.id}
          itemsCatalog={items}
          parties={parties}
          settings={settings}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            onRefresh();
            toast({ message: "Bill updated and inventory/ledger synchronized", type: "success" });
          }}
        />
      )}

      {partialReturnTargetId && (
        <PartialReturnModal
          invoiceId={partialReturnTargetId}
          onClose={() => setPartialReturnTargetId(null)}
          onCompleted={() => {
            setPartialReturnTargetId(null);
            onRefresh();
            toast({ message: "Partial return recorded and customer balance adjusted", type: "success" });
          }}
        />
      )}

      {/* Invoice Details / Receipt Modal */}
      {selectedInvoiceDetail && (
        <InvoiceDocModal
          invoiceDetail={selectedInvoiceDetail}
          settings={settings}
          onClose={() => setSelectedInvoiceDetail(null)}
        />
      )}

      {/* Indian GST Rule 46 Tax Invoice Modal */}
      {selectedGstInvoice && gstSettings && (
        <GSTTaxInvoiceModal
          completeInvoice={selectedGstInvoice}
          settings={settings}
          gstSettings={gstSettings}
          onClose={() => setSelectedGstInvoice(null)}
        />
      )}

      {/* Credit Bill Settlement Modal */}
      {creditPayTarget && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-md border border-black/[0.08] overflow-hidden animate-in fade-in zoom-in-95 duration-150 text-black">
            {/* Modal Header */}
            <div className="px-5 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB]">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center border border-black/[0.08]">
                  <CurrencyIcon className="w-4 h-4" strokeWidth={2} />
                </div>
                <div>
                  <h3 className="text-sm font-bold text-black tracking-tight">
                    {creditPayTarget.invoice_type === "PURCHASE" ? "Pay Supplier Bill" : "Settle Credit"}
                  </h3>
                  <p className="text-[11px] text-neutral-400">
                    {creditPayTarget.invoice_type === "PURCHASE"
                      ? "Deduct cash/bank & settle supplier payable"
                      : "Record customer payment"}
                  </p>
                </div>
              </div>
              <button
                onClick={() => setCreditPayTarget(null)}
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
                    #{creditPayTarget.invoice_number}
                  </span>
                </div>
                <div className="flex justify-between items-center">
                  <span className="text-neutral-400">
                    {creditPayTarget.invoice_type === "PURCHASE" ? "Supplier:" : "Customer:"}
                  </span>
                  <span className="font-semibold text-black">
                    {creditPayTarget.party_name || (creditPayTarget.invoice_type === "PURCHASE" ? "Supplier" : "Walk-in Customer")}
                  </span>
                </div>
                <div className="flex justify-between items-center">
                  <span className="text-neutral-400">Total:</span>
                  <span className="font-mono font-semibold text-black">
                    {formatCurrency(creditPayTarget.total_amount)}
                  </span>
                </div>
                <div className="flex justify-between items-center">
                  <span className="text-neutral-400">Paid:</span>
                  <span className="font-mono font-semibold text-emerald-400">
                    {formatCurrency(creditPayTarget.paid_amount || 0)}
                  </span>
                </div>
                <div className="pt-2 border-t border-black/[0.08] flex justify-between items-center">
                  <span className="font-bold text-red-400">Balance Due:</span>
                  <span className="font-mono font-bold text-sm text-red-400">
                    {formatCurrency(
                      Math.max(0, creditPayTarget.total_amount - (creditPayTarget.paid_amount || 0))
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
                    value={creditPayAmount}
                    onChange={(e) => setCreditPayAmount(e.target.value)}
                    className="w-full pl-8 pr-3 py-2.5 rounded-xl border border-black/[0.08] bg-white text-sm font-mono font-bold text-black focus:outline-none focus:border-black placeholder:text-neutral-400"
                    placeholder="0.00"
                  />
                </div>

                <div className="flex gap-2 mt-2">
                  <button
                    type="button"
                    onClick={() => {
                      const rem = Math.max(0, creditPayTarget.total_amount - (creditPayTarget.paid_amount || 0));
                      setCreditPayAmount(rem.toFixed(dec));
                    }}
                    className="flex-1 py-1.5 px-2 rounded-full bg-white/10 hover:bg-black/10 text-black text-xs font-bold transition cursor-pointer"
                  >
                    100% Full
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      const rem = Math.max(0, creditPayTarget.total_amount - (creditPayTarget.paid_amount || 0));
                      setCreditPayAmount((rem / 2).toFixed(dec));
                    }}
                    className="flex-1 py-1.5 px-2 rounded-full bg-[#F9FAFB] hover:bg-neutral-200 text-neutral-700 text-xs font-semibold border border-black/[0.08] transition cursor-pointer"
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
                    onClick={() => setCreditPayMethod("CASH")}
                    className={`py-2 rounded-full border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      creditPayMethod === "CASH"
                        ? "bg-[#1D1D1F] text-white border-[#1D1D1F] shadow-sm"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Cash
                  </button>
                  <button
                    type="button"
                    onClick={() => setCreditPayMethod("CARD")}
                    className={`py-2 rounded-full border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      creditPayMethod === "CARD"
                        ? "bg-[#1D1D1F] text-white border-[#1D1D1F] shadow-sm"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Card
                  </button>
                  <button
                    type="button"
                    onClick={() => setCreditPayMethod("BANK")}
                    className={`py-2 rounded-full border text-xs font-bold uppercase tracking-wider transition cursor-pointer ${
                      creditPayMethod === "BANK"
                        ? "bg-[#1D1D1F] text-white border-[#1D1D1F] shadow-sm"
                        : "bg-[#F9FAFB] text-neutral-600 border-black/[0.08] hover:text-black"
                    }`}
                  >
                    Bank
                  </button>
                </div>
              </div>

              {creditPayMethod !== "CASH" && bankAccounts.length > 0 && (
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Bank Account
                  </label>
                  <select
                    value={creditPayBankId}
                    onChange={(e) => setCreditPayBankId(e.target.value)}
                    className="w-full px-3 py-2 rounded-xl border border-black/[0.1] bg-white text-xs font-semibold text-black focus:outline-none focus:border-black"
                  >
                    {bankAccounts.map((b) => (
                      <option key={b.id} value={b.id}>
                        {b.account_name} ({b.bank_name}) — {formatCurrency(b.current_balance)}
                      </option>
                    ))}
                  </select>
                </div>
              )}

              {/* Action Buttons */}
              <div className="flex gap-2 pt-2 border-t border-black/[0.08]">
                <button
                  type="button"
                  onClick={() => setCreditPayTarget(null)}
                  className="flex-1 py-2.5 rounded-full border border-black/[0.1] text-xs font-semibold text-black bg-white hover:bg-neutral-100 cursor-pointer shadow-xs"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={isSubmittingCreditPay}
                  onClick={() => handleExecuteCreditPay()}
                  className="flex-1 py-2.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer"
                >
                  {isSubmittingCreditPay ? "Saving..." : "Confirm Pay"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
