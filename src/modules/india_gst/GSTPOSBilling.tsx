import { formatAmount } from "../../context/CurrencyContext";
import { formatQuantity } from "../../utils/billDisplay";
import { QuantityInput } from "../../components/common/QuantityInput";
import React, { useState, useEffect, useMemo, useRef } from "react";
import {
  Search,
  Plus,
  Minus,
  Trash2,
  Receipt,
  CheckCircle2,
  AlertTriangle,
  QrCode,
  CreditCard,
  Banknote,
  Building,
  Lock,
  ExternalLink,
  Pause,
  Clock,
  UserPlus,
  X,
} from "lucide-react";
import type { Item, Party, Settings, LicenseStatus, BankAccount, Invoice } from "../../types";
import type { InvoiceMutation, LedgerInvoice, MutationPreview, ScheduleInput } from "../../types/ledger";
import type {
  GstSettings,
  CompleteGstInvoice,
  CreateGstInvoicePayload,
  CreateGstItemPayload,
} from "./gstTypes";
import { gstApi } from "./gstApi";
import { api } from "../../services/api";
import { PriceChangeDialog } from "../../components/billing/PriceChangeDialog";
import { PreviousBalanceBar } from "../../components/billing/PreviousBalanceBar";
import { DateField, RateField, ScheduleFields } from "../../components/billing/Fields";
import { accountBalance, paise } from "../../utils/ledger";
import { invoiceReceiptPayload } from "../../utils/escpos";
import {
  useBarcodeScanner,
  findItemByBarcodeOrSku,
  playScanFeedbackTone,
} from "../../hooks/useBarcodeScanner";
import { openExternalUrl } from "../../utils/openExternal";
import { getLocalDateString, getLocalDateOffset } from "../../utils/date";
import {
  INDIAN_STATES,
  calculateGstPosLine,
  amountToIndianWords,
  validateGSTIN,
} from "./gstUtils";
import { GSTTaxInvoiceModal } from "./GSTTaxInvoiceModal";
import { isDemoGstin } from "./gstDefaults";
import { useAppleDialog } from "../../components/common/AppleDialog";
import { ResultsPagination, useResultsPage } from "../../components/common/ResultsPagination";
import { resolveBillDiscount, type BillDiscountMode } from "../../utils/billDiscount";
import { calculateChargeAmounts } from "../../utils/chargeMath";
import {
  loadHeldBills,
  saveHeldBill,
  removeHeldBill,
  type HeldBillDraft,
} from "../../utils/heldBills";
import {
  calculateCounterSplit,
  createInitialSplit,
  formatSplitPaymentDescription,
  roundCurrency,
  validateSplitTender,
} from "../../utils/splitTender";

interface GSTPOSBillingProps {
  settings: Settings;
  gstSettings: GstSettings;
  items: Item[];
  parties: Party[];
  invoices?: Invoice[];
  licenseStatus?: LicenseStatus | null;
  isActive?: boolean;
  requestedBillMode?: { mode: "SALE" | "PURCHASE"; seq: number } | null;
  duplicateDraft?: { seq: number; invoice: LedgerInvoice } | null;
  onInvoiceCreated: () => void;
  onRefreshData: () => void;
  onOpenLicenseModal?: () => void;
}


interface GSTCartItem {
  item_id?: string;
  item_name: string;
  hsn_code: string;
  quantity: number;
  unit: string;
  rate: number;
  discount_amount: number;
  tax_rate: number; // 0, 5, 12, 18, 28 or custom
  cess_rate: number;
  is_service: boolean;
  sale_price?: number;
}

export const GSTPOSBilling: React.FC<GSTPOSBillingProps> = ({
  settings,
  gstSettings,
  items,
  parties,
  invoices = [],
  licenseStatus,
  isActive = true,
  requestedBillMode = null,
  duplicateDraft = null,
  onInvoiceCreated,
  onRefreshData,
  onOpenLicenseModal,
}) => {
  const [searchTerm, setSearchTerm] = useState("");
  const [selectedCategory, setSelectedCategory] = useState("All");
  const [cart, setCart] = useState<GSTCartItem[]>([]);
  const [gstBillMode, setGstBillMode] = useState<"SALE" | "PURCHASE">("SALE");
  const [isReverseCharge, setIsReverseCharge] = useState(false);

  // Party Selection
  const [selectedPartyId, setSelectedPartyId] = useState<string>("");
  const [customCustomerName, setCustomCustomerName] = useState("");
  const [customerGstin, setCustomerGstin] = useState("");
  const [vendorStateCode, setVendorStateCode] = useState("");

  // Place of Supply (POS) - defaults to supplier state
  const [posStateCode, setPosStateCode] = useState<string>(gstSettings.state_code || "27");

  // Payment & Credit Mode
  const [paymentType, setPaymentType] = useState<
    "CREDIT" | "CASH" | "UPI" | "CARD" | "BANK" | "SPLIT"
  >("CASH");
  const [splitCash, setSplitCash] = useState<string>("");
  const [splitCard, setSplitCard] = useState<string>("");
  const [paidAmountStr, setPaidAmountStr] = useState<string>("");
  const [creditPaidMethod, setCreditPaidMethod] = useState<"CASH" | "BANK" | "UPI">("CASH");
  const [billDiscount, setBillDiscount] = useState<number>(0);
  const [billDiscountMode, setBillDiscountMode] = useState<BillDiscountMode>("AMOUNT");
  const [deliveryChargeAmount, setDeliveryChargeAmount] = useState(0);
  const [customChargeAmount, setCustomChargeAmount] = useState(0);
  const [showDeliveryChargeInput, setShowDeliveryChargeInput] = useState(false);
  const [showCustomChargeInput, setShowCustomChargeInput] = useState(false);
  const [bankAccounts, setBankAccounts] = useState<BankAccount[]>([]);
  const [selectedBankId, setSelectedBankId] = useState<string>("");
  const [refNumber, setRefNumber] = useState<string>("");
  const [notes, setNotes] = useState<string>("");
  const [billRefType, setBillRefType] = useState<string>("New Ref");
  const [ewayBillNo, setEwayBillNo] = useState<string>("");
  const [vehicleNo, setVehicleNo] = useState<string>("");
  const [showEwayInputs, setShowEwayInputs] = useState<boolean>(false);

  // Credit Period in Days & Credit Limit
  const [creditDays, setCreditDays] = useState<number>(30);
  const [partyCreditLimit, setPartyCreditLimit] = useState<number>(0);

  // Ledger King v2.0 states (Inward, Schedules, Previous Balance, Quick Create)
  const [supplierBillNo, setSupplierBillNo] = useState("");
  const [inwardDate, setInwardDate] = useState(getLocalDateString);
  const [supplierSchedule, setSupplierSchedule] = useState<ScheduleInput>({
    frequency: "WEEKLY",
    first_due_date: getLocalDateOffset(-7),
  });
  const [inwardPreview, setInwardPreview] = useState<MutationPreview | null>(null);
  const [pendingInwardPayload, setPendingInwardPayload] = useState<InvoiceMutation | null>(null);
  const [includePreviousBalance, setIncludePreviousBalance] = useState(false);
  const [applyAdvanceCredit, setApplyAdvanceCredit] = useState(false);
  const [showQuickAddModal, setShowQuickAddModal] = useState(false);
  const [quickProduct, setQuickProduct] = useState({
    name: "", brand: "", size: "", category: "General", hsn_code: "",
    purchase_price: "", sale_price: "", tax_rate: "18", stock_quantity: "0", unit: "pcs",
  });
  const [isQuickAdding, setIsQuickAdding] = useState(false);
  const [showAddPartyModal, setShowAddPartyModal] = useState(false);
  const [newPartyForm, setNewPartyForm] = useState({ name: "", phone: "", tax_number: "", address: "" });
  const [isSavingParty, setIsSavingParty] = useState(false);

  // Completed Invoice Modal
  const [completedInvoice, setCompletedInvoice] = useState<CompleteGstInvoice | null>(null);
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [mobileView, setMobileView] = useState<"catalog" | "cart">("catalog");
  const [heldBills, setHeldBills] = useState<HeldBillDraft[]>(() => loadHeldBills("gst_pos"));
  const [showHeldMenu, setShowHeldMenu] = useState(false);

  const { alert, confirm, toast } = useAppleDialog();
  const searchInputRef = useRef<HTMLInputElement>(null);
  const hsnReqSeqRef = useRef<Record<string, number>>({});
  const checkoutOpKeyRef = useRef<string | null>(null);
  const checkoutFingerprintRef = useRef<string>("");
  const submitLockRef = useRef(false);

  useEffect(() => {
    if (!isActive) return;
    searchInputRef.current?.focus();
    api.listBankAccounts().then((banks) => {
      setBankAccounts(banks);
      if (banks.length > 0) {
        const primary = banks.find((b) => b.is_primary) || banks[0];
        setSelectedBankId((prev) => banks.some((b) => b.id === prev) ? prev : primary.id);
      }
    }).catch(() => {});
  }, [isActive]);

  useEffect(() => {
    if (!selectedPartyId && !customerGstin && gstSettings?.state_code) {
      setPosStateCode(gstSettings.state_code);
    }
  }, [gstSettings?.state_code, selectedPartyId, customerGstin]);

  // Sync customer details when selecting party
  const selectedParty = useMemo(() => {
    return parties.find((p) => p.id === selectedPartyId) || null;
  }, [parties, selectedPartyId]);

  useEffect(() => {
    let cancelled = false;
    if (selectedParty) {
      // Clear any previous party's GSTIN/state/credit values immediately before resolving new party
      setCustomerGstin("");
      setVendorStateCode("");
      setPartyCreditLimit(0);
      setCreditDays(30);
      setPosStateCode(gstSettings.state_code || "27");

      if (selectedParty.tax_number) {
        setCustomerGstin(selectedParty.tax_number);
        // If 15-char GSTIN, extract state code
        if (gstBillMode === "SALE" && selectedParty.tax_number.length === 15) {
          const sc = selectedParty.tax_number.substring(0, 2);
          setPosStateCode(sc);
        } else if (gstBillMode === "PURCHASE" && /^\d{2}/.test(selectedParty.tax_number.trim())) {
          setVendorStateCode(selectedParty.tax_number.trim().slice(0, 2));
        }
      }
      // Check party GST profile for credit terms & state code
      gstApi.getPartyGstProfile(selectedParty.id).then((prof) => {
        if (cancelled) return;
        if (prof) {
          if (prof.gstin) setCustomerGstin(prof.gstin);
          if (gstBillMode === "SALE" && prof.state_code) setPosStateCode(prof.state_code);
          if (gstBillMode === "PURCHASE" && prof.state_code) setVendorStateCode(prof.state_code);
          if (prof.credit_period_days) setCreditDays(prof.credit_period_days);
          if (prof.credit_limit) setPartyCreditLimit(prof.credit_limit);
        }
      }).catch(() => {});
    } else {
      setPartyCreditLimit(0);
      setCustomerGstin("");
      setVendorStateCode("");
      setPosStateCode(gstSettings.state_code || "27");
      setCreditDays(30);
    }
    return () => {
      cancelled = true;
    };
  }, [selectedParty, gstSettings.state_code, gstBillMode]);

  useEffect(() => {
    if (!duplicateDraft) return;
    const inv = duplicateDraft.invoice.invoice;
    const mode = inv.invoice_type === "PURCHASE" ? "PURCHASE" : "SALE";
    setGstBillMode(mode);
    setSelectedPartyId(inv.party_id || "");
    setCustomCustomerName(inv.party_id ? "" : inv.party_name || "");
    setNotes(inv.notes || "");
    setIncludePreviousBalance(false);
    setApplyAdvanceCredit(false);
    setCart(
      duplicateDraft.invoice.items
        .filter((it) => !it.is_additional_charge)
        .map((it) => {
          const srcGst = duplicateDraft.invoice.gst_items?.find(
            (g: { id: string; hsn_code: string; cess_rate?: number }) => g.id === it.id
          );
          return {
            item_id: it.item_id || undefined,
            item_name: it.item_name,
            hsn_code: srcGst?.hsn_code || "",
            quantity: it.quantity,
            unit: it.unit,
            rate: it.unit_price,
            discount_amount: 0,
            tax_rate: it.tax_rate || 0,
            cess_rate: srcGst?.cess_rate || 0,
            is_service: false,
          };
        })
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [duplicateDraft?.seq]);

  const categories = useMemo(() => {
    return ["All", ...Array.from(new Set(items.map((i) => i.category))).filter(Boolean)];
  }, [items]);

  const filteredItems = useMemo(() => {
    const term = searchTerm.toLowerCase().trim();
    return items.filter((item) => {
      const matchCat = selectedCategory === "All" || item.category === selectedCategory;
      if (!matchCat) return false;
      if (!term) return true;
      return (
        item.name.toLowerCase().includes(term) ||
        item.sku.toLowerCase().includes(term) ||
        item.barcode.toLowerCase().includes(term)
      );
    });
  }, [items, searchTerm, selectedCategory]);

  const { visibleItems, pagination } = useResultsPage(filteredItems, JSON.stringify([searchTerm, selectedCategory]));

  const handleScanCode = (rawCode: string) => {
    const query = rawCode.trim();
    if (!query) return;
    const exactMatch = findItemByBarcodeOrSku(items, query);
    if (exactMatch) {
      addToCart(exactMatch);
      playScanFeedbackTone(true);
      setSearchTerm("");
    } else {
      playScanFeedbackTone(false);
      toast({
        message: `No catalog item matched barcode "${query}"`,
        type: "info",
      });
    }
  };

  useBarcodeScanner({
    enabled: isActive && !completedInvoice,
    onScan: handleScanCode,
  });

  const addToCart = (item: Item) => {
    setCart((prev) => {
      const existing = prev.find((ci) => ci.item_id === item.id);
      if (existing) {
        return prev.map((ci) =>
          ci.item_id === item.id ? { ...ci, quantity: ci.quantity + 1 } : ci
        );
      }
      return [
        ...prev,
        {
          item_id: item.id,
          item_name: item.name,
          hsn_code: "",
          quantity: 1,
          unit: item.unit || "PCS",
          rate: gstBillMode === "PURCHASE" ? item.purchase_price : item.sale_price,
          discount_amount: 0,
          tax_rate: item.tax_rate ?? settings.default_tax_rate ?? 18,
          cess_rate: 0,
          is_service: false,
          sale_price: gstBillMode === "PURCHASE" ? item.sale_price : undefined,
        },
      ];
    });

    const reqId = (hsnReqSeqRef.current[item.id] = (hsnReqSeqRef.current[item.id] ?? 0) + 1);
    gstApi
      .getItemGstProfile(item.id)
      .then((profile) => {
        if (hsnReqSeqRef.current[item.id] !== reqId) return;
        if (profile) {
          setCart((prev) =>
            prev.map((ci) =>
              ci.item_id === item.id
                ? {
                    ...ci,
                    hsn_code: profile.hsn_code?.trim() ? profile.hsn_code.trim() : ci.hsn_code,
                    cess_rate: profile.cess_rate ?? ci.cess_rate,
                    is_service: profile.is_service ?? ci.is_service,
                  }
                : ci
            )
          );
        }
      })
      .catch(() => {});
  };

  const updateQuantity = (index: number, delta: number) => {
    setCart((prev) =>
      prev
        .map((ci, idx) => {
          if (idx === index) {
            const newQty = Math.round((ci.quantity + delta) * 1000) / 1000;
            return newQty > 0 ? { ...ci, quantity: newQty } : null;
          }
          return ci;
        })
        .filter(Boolean) as GSTCartItem[]
    );
  };

  const updateTaxRate = (index: number, rate: number) => {
    setCart((prev) =>
      prev.map((ci, idx) => (idx === index ? { ...ci, tax_rate: rate } : ci))
    );
  };

  const updateHsn = (index: number, hsn: string) => {
    setCart((prev) =>
      prev.map((ci, idx) => (idx === index ? { ...ci, hsn_code: hsn } : ci))
    );
  };

  const removeFromCart = (index: number) => {
    setCart((prev) => prev.filter((_, idx) => idx !== index));
  };

  const clearCart = () => {
    setCart([]);
    setSelectedPartyId("");
    setCustomCustomerName("");
    setCustomerGstin("");
    setBillDiscount(0);
    setDeliveryChargeAmount(0);
    setCustomChargeAmount(0);
    setShowDeliveryChargeInput(false);
    setShowCustomChargeInput(false);
    setPaidAmountStr("");
    setRefNumber("");
    setEwayBillNo("");
    setVehicleNo("");
    setShowEwayInputs(false);
    setSupplierBillNo("");
    setIncludePreviousBalance(false);
    setApplyAdvanceCredit(false);
    setNotes("");
    setPartyCreditLimit(0);
    setSplitCash("");
    setSplitCard("");
    if (paymentType === "SPLIT") setPaymentType("CASH");
  };

  // Calculations with Place of Supply & INCLUSIVE/EXCLUSIVE tax mode logic
  // Purchases always enter pre-GST base rate cleanly regardless of Sales INCLUSIVE setting
  const shopStateCode = gstSettings.state_code || "27";
  const purchaseVendorStateCode =
    /^\d{2}/.test(customerGstin.trim())
      ? customerGstin.trim().slice(0, 2)
      : /^\d{2}$/.test(vendorStateCode.trim())
        ? vendorStateCode.trim()
        : shopStateCode;
  const supplierCode = gstBillMode === "PURCHASE" ? purchaseVendorStateCode : shopStateCode;
  const posCode = posStateCode || shopStateCode;
  const isInterstate = supplierCode !== posCode;
  const isTaxInclusive = gstBillMode === "PURCHASE" ? false : (settings.tax_mode || "EXCLUSIVE").toUpperCase() === "INCLUSIVE";

  const chargeCartItems = useMemo<GSTCartItem[]>(() => {
    const charges: GSTCartItem[] = [];
    if (settings.enable_delivery_charge && deliveryChargeAmount > 0) {
      charges.push({ item_name: settings.delivery_charge_label || "Delivery Charge", hsn_code: settings.delivery_charge_sac || "", quantity: 1, unit: "Job", rate: deliveryChargeAmount, discount_amount: 0, tax_rate: settings.delivery_charge_tax_rate ?? 0, cess_rate: 0, is_service: true });
    }
    if (settings.enable_custom_charge && customChargeAmount > 0) {
      charges.push({ item_name: settings.custom_charge_label || "Service Charge", hsn_code: settings.custom_charge_sac || "", quantity: 1, unit: "Job", rate: customChargeAmount, discount_amount: 0, tax_rate: settings.custom_charge_tax_rate ?? 0, cess_rate: 0, is_service: true });
    }
    return charges;
  }, [settings, deliveryChargeAmount, customChargeAmount]);
  const billCart = useMemo(() => [...cart, ...chargeCartItems], [cart, chargeCartItems]);
  const undiscountedLines = useMemo(() => billCart.map((item) => calculateGstPosLine({
    grossAmount: item.rate * item.quantity,
    itemDiscount: item.discount_amount,
    billDiscountFactor: 1,
    taxRate: item.tax_rate,
    cessRate: item.cess_rate || 0,
    taxInclusive: isTaxInclusive,
    supplierStateCode: supplierCode,
    placeOfSupplyStateCode: posCode,
  })), [billCart, supplierCode, posCode, isTaxInclusive]);
  const grossCartTotal = undiscountedLines.reduce((sum, line) => sum + line.lineTotal, 0);
  const merchandiseGrossBeforeDiscount = undiscountedLines.slice(0, cart.length).reduce((sum, line) => sum + line.lineTotal, 0);
  const deliveryCharge = settings.enable_delivery_charge
    ? calculateChargeAmounts(deliveryChargeAmount, settings.delivery_charge_tax_rate ?? 0, isTaxInclusive)
    : { base: 0, tax: 0, gross: 0 };
  const customCharge = settings.enable_custom_charge
    ? calculateChargeAmounts(customChargeAmount, settings.custom_charge_tax_rate ?? 0, isTaxInclusive)
    : { base: 0, tax: 0, gross: 0 };
  const resolvedBillDiscount = resolveBillDiscount(grossCartTotal, billDiscount, billDiscountMode, 2);
  const effectiveBillDiscount = resolvedBillDiscount.amount;
  const discFactor = grossCartTotal > 0 ? Math.max(0, grossCartTotal - effectiveBillDiscount) / grossCartTotal : 1;

  const lineCalculations = useMemo(() => {
    return billCart.map((item) => {
      const calculation = calculateGstPosLine({
        grossAmount: item.rate * item.quantity,
        itemDiscount: item.discount_amount,
        billDiscountFactor: discFactor,
        taxRate: item.tax_rate,
        cessRate: item.cess_rate || 0,
        taxInclusive: isTaxInclusive,
        supplierStateCode: supplierCode,
        placeOfSupplyStateCode: posCode,
      });
      return {
        ...item,
        ...calculation,
        taxable_amount: calculation.taxableAmount,
      };
    });
  }, [billCart, supplierCode, posCode, isTaxInclusive, discFactor]);

  const grossSubtotalTaxable = undiscountedLines.reduce((sum, line) => sum + line.taxableAmount, 0);

  const subtotalTaxable = lineCalculations.reduce((sum, l) => sum + l.taxable_amount, 0);
  const taxableBillDiscount = Math.max(0, Math.round((grossSubtotalTaxable - subtotalTaxable) * 100) / 100);
  const totalCgst = lineCalculations.reduce((sum, l) => sum + l.cgstAmount, 0);
  const totalSgst = lineCalculations.reduce((sum, l) => sum + l.sgstAmount, 0);
  const totalIgst = lineCalculations.reduce((sum, l) => sum + l.igstAmount, 0);
  const totalCess = lineCalculations.reduce((sum, l) => sum + l.cessAmount, 0);
  const totalTax = totalCgst + totalSgst + totalIgst + totalCess;
  const rawTotal = subtotalTaxable + totalTax;

  // Keep the entered whole-bill discount exact; use paise correction only for line tax rounding.
  const roundedGrandTotal = Math.round((grossCartTotal - effectiveBillDiscount) * 100) / 100;
  const roundOff = Math.round((roundedGrandTotal - rawTotal) * 100) / 100;
  const reportableRcmTax = gstBillMode === "PURCHASE" && isReverseCharge ? Math.round(totalTax * 100) / 100 : 0;
  const payableGrandTotal = Math.max(0, Math.round((roundedGrandTotal - reportableRcmTax) * 100) / 100);

  const partyAccountBal = useMemo(
    () => accountBalance(selectedParty || undefined, invoices),
    [selectedParty, invoices]
  );
  const prevAddedForSummary = gstBillMode === "SALE" && includePreviousBalance ? partyAccountBal.previous : 0;
  const advAppliedForSummary = gstBillMode === "SALE" && applyAdvanceCredit ? Math.min(payableGrandTotal, partyAccountBal.advance) : 0;
  const combinedPayableTotal = Math.round(Math.max(0, payableGrandTotal + prevAddedForSummary - advAppliedForSummary) * 100) / 100;

  // Default paid amount based on payment type (for RCM purchases, vendor payable excludes RCM tax)
  const effectivePaidAmount =
    paymentType === "CREDIT"
      ? parseFloat(paidAmountStr) || 0
      : combinedPayableTotal;

  const dueBalance = Math.max(0, Math.round((combinedPayableTotal - effectivePaidAmount) * 100) / 100);

  const splitValidation = useMemo(
    () =>
      validateSplitTender(
        splitCash,
        splitCard,
        combinedPayableTotal,
        (n) => `₹${formatAmount(n)}`
      ),
    [splitCash, splitCard, combinedPayableTotal]
  );

  useEffect(() => {
    if (paymentType !== "SPLIT") return;
    if (combinedPayableTotal <= 0) {
      setSplitCash("0.00");
      setSplitCard("0.00");
      return;
    }
    const existingCash = Number(splitCash);
    if (splitCash.trim() !== "" && Number.isFinite(existingCash) && existingCash >= 0) {
      const clampedCash = Math.min(combinedPayableTotal, roundCurrency(existingCash));
      const remCard = roundCurrency(combinedPayableTotal - clampedCash);
      const nextCash = clampedCash.toFixed(2);
      const nextCard = remCard.toFixed(2);
      if (nextCash !== splitCash || nextCard !== splitCard) {
        setSplitCash(nextCash);
        setSplitCard(nextCard);
      }
    } else {
      const init = createInitialSplit(combinedPayableTotal);
      setSplitCash(init.cash);
      setSplitCard(init.card);
    }
  }, [paymentType, combinedPayableTotal]);

  const switchBillMode = (mode: "SALE" | "PURCHASE") => {
    setGstBillMode(mode);
    setIncludePreviousBalance(false);
    setApplyAdvanceCredit(false);
    setSupplierBillNo("");
    if (mode === "SALE") {
      setIsReverseCharge(false);
    }
    if (selectedPartyId) {
      const party = parties.find((p) => p.id === selectedPartyId);
      const expectedType = mode === "PURCHASE" ? "VENDOR" : "CUSTOMER";
      if (!party || party.party_type !== expectedType) {
        setSelectedPartyId("");
        setCustomerGstin("");
        setPartyCreditLimit(0);
      }
    }
    setCart((prev) =>
      prev.map((ci) => {
        if (!ci.item_id) return ci;
        const catalogItem = items.find((it) => it.id === ci.item_id);
        if (!catalogItem) return ci;
        return {
          ...ci,
          rate: mode === "PURCHASE" ? catalogItem.purchase_price : catalogItem.sale_price,
          sale_price: mode === "PURCHASE" ? catalogItem.sale_price : undefined,
        };
      })
    );
  };

  useEffect(() => {
    if (!requestedBillMode) return;
    switchBillMode(requestedBillMode.mode);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [requestedBillMode?.seq]);

  // Credit Limit Warning Check
  const isCreditOverLimit = useMemo(() => {
    if (gstBillMode !== "SALE" || !selectedParty || selectedParty.party_type !== "CUSTOMER" || paymentType !== "CREDIT") return false;
    if (partyCreditLimit <= 0) return false;
    // Current outstanding balance plus new unpaid credit
    const futureOutstanding = selectedParty.current_balance + dueBalance;
    return futureOutstanding > partyCreditLimit;
  }, [gstBillMode, selectedParty, paymentType, dueBalance, partyCreditLimit]);

  const handleCheckout = async () => {
    if (submitLockRef.current) return;
    if (cart.length === 0) {
      alert({ title: "Cart Empty", message: "Please add products to the bill", type: "warning" });
      return;
    }
    const invalidLine = cart.find((line) => !line.item_name.trim() || !Number.isFinite(line.quantity) || line.quantity <= 0 || !Number.isFinite(line.rate) || line.rate < 0 || (line.item_id && !items.some((item) => item.id === line.item_id)));
    if (invalidLine) {
      alert({ title: "Invalid GST Item", message: `Check ${invalidLine.item_name || "cart item"}: invalid quantity, price, or missing catalog item.`, type: "warning" });
      return;
    }
    if (gstBillMode === "SALE") {
      const insufficient = cart.find((line) => line.item_id && !line.is_service && (items.find((item) => item.id === line.item_id)?.stock_quantity ?? 0) < line.quantity);
      if (insufficient) {
        alert({ title: "Insufficient Stock", message: `${insufficient.item_name} does not have enough stock. Refresh inventory or reduce its quantity.`, type: "warning" });
        return;
      }
    }

    if (paymentType === "SPLIT" && !splitValidation.isValid) {
      alert({
        title: "Invalid Split Tender",
        message:
          splitValidation.error ||
          `Cash + Card/UPI must equal ₹${formatAmount(combinedPayableTotal)}.`,
        type: "warning",
      });
      return;
    }

    if (paymentType === "CREDIT" && !selectedPartyId) {
      alert({
        title: gstBillMode === "PURCHASE" ? "Vendor Required for Credit" : "Customer Required for Credit",
        message:
          gstBillMode === "PURCHASE"
            ? "Credit purchases require selecting a Sundry Creditor (Vendor)."
            : "Credit sales require selecting a Sundry Debtor customer. Walk-in consumers cannot be billed on Credit.",
        type: "warning",
      });
      return;
    }

    if (paymentType === "CREDIT" && paidAmountStr.trim() !== "") {
      const parsedAdv = parseFloat(paidAmountStr);
      if (Number.isNaN(parsedAdv) || parsedAdv < 0 || parsedAdv > combinedPayableTotal) {
        alert({
          title: "Invalid Advance Amount",
          message: `Advance paid must be between ₹0 and ₹${formatAmount(combinedPayableTotal)}.`,
          type: "warning",
        });
        return;
      }
    }

    if (licenseStatus?.is_expired && licenseStatus?.platform !== "linux") {
      onOpenLicenseModal?.();
      alert({
        title: "7-Day Free Trial Expired",
        message: "Your evaluation trial has ended. Please activate your commercial license to complete checkout and issue new GST bills.",
        type: "warning",
      });
      return;
    }

    const supplierGstin = validateGSTIN(gstSettings.gstin);
    if (!gstSettings.is_enabled || gstSettings.gst_composition || !supplierGstin.isValid || isDemoGstin(gstSettings.gstin)) {
      alert({ title: "GST Registration Required", message: "Open Settings → India GST and enter a valid registered GSTIN. Composition taxpayers should issue a bill of supply.", type: "warning" });
      return;
    }
    if (supplierGstin.stateCode !== gstSettings.state_code) {
      alert({ title: "GST State Mismatch", message: "The supplier state code must match the first two digits of the registered GSTIN.", type: "warning" });
      return;
    }
    const invalidCharge = chargeCartItems.find((item) => !/^\d{6}$/.test(item.hsn_code) || !Number.isFinite(item.tax_rate) || item.tax_rate < 0 || item.tax_rate > 28);
    if (invalidCharge) {
      alert({ title: "Charge GST Setup Required", message: `Set a valid six-digit SAC and GST rate for “${invalidCharge.item_name}” in Settings before issuing this GST invoice.`, type: "warning" });
      return;
    }
    const missingHsn = cart.find((item) => !/^\d{4}$|^\d{6}$|^\d{8}$/.test(item.hsn_code.trim()));
    if (missingHsn) {
      alert({ title: "Valid HSN/SAC Required", message: `Enter a valid 4, 6, or 8-digit HSN/SAC code for “${missingHsn.item_name}” before issuing a GST invoice.`, type: "warning" });
      return;
    }
    if (customerGstin.trim() && !validateGSTIN(customerGstin).isValid) {
      alert({ title: "Invalid Customer GSTIN", message: "Enter a valid customer GSTIN, or leave it blank for a consumer invoice.", type: "warning" });
      return;
    }

    const selectedStateObj = INDIAN_STATES.find((s) => s.code === posCode);
    if (!selectedStateObj) {
      alert({ title: "Invalid Place of Supply", message: `Unknown state code “${posCode}”. Select a valid Indian state before issuing the invoice.`, type: "warning" });
      return;
    }

    if (
      gstBillMode === "SALE" &&
      paymentType === "CREDIT" &&
      partyCreditLimit > 0 &&
      payableGrandTotal > partyCreditLimit
    ) {
      toast({
        message: `Notice: Bill exceeds party credit limit (₹${formatAmount(partyCreditLimit)}). Review before dispatch.`,
        type: "info",
      });
    }
    const ewayThreshold = gstSettings.eway_bill_threshold > 0 ? gstSettings.eway_bill_threshold : 50000;
    if (gstBillMode === "SALE" && isInterstate && payableGrandTotal >= ewayThreshold) {
      toast({
        message: `E-Way Bill Reminder: Inter-state value ₹${formatAmount(payableGrandTotal)} meets/exceeds ₹${formatAmount(ewayThreshold)} threshold.`,
        type: "info",
      });
    }

    submitLockRef.current = true;
    try {
      setIsSubmitting(true);
      const todayStr = getLocalDateString();
      const dueDateStr = getLocalDateOffset(paymentType === "CREDIT" ? -creditDays : 0);

      const partyName = selectedParty
        ? selectedParty.name
        : customCustomerName.trim() || "Cash Walk-in Consumer";

      const posStateName = selectedStateObj.name;
      const placeOfSupplyDesc = `${posCode}-${posStateName}`;

      const itemsPayload: CreateGstItemPayload[] = lineCalculations.map((l) => ({
        item_id: l.item_id || null,
        item_name: l.item_name,
        hsn_code: l.hsn_code,
        quantity: l.quantity,
        unit: l.unit,
        rate: l.rate,
        discount_amount: l.discount_amount,
        taxable_amount: l.taxable_amount,
        tax_rate: l.tax_rate,
        cgst_rate: l.cgstRate,
        cgst_amount: l.cgstAmount,
        sgst_rate: l.sgstRate,
        sgst_amount: l.sgstAmount,
        igst_rate: l.igstRate,
        igst_amount: l.igstAmount,
        cess_rate: l.cess_rate || 0,
        cess_amount: l.cessAmount || 0,
        line_total: l.lineTotal,
        is_additional_charge: Boolean(l.is_service && !l.item_id),
      }));

      const partyBal = accountBalance(selectedParty || undefined, invoices);
      const prevAdded = gstBillMode === "SALE" && includePreviousBalance ? partyBal.previous : 0;
      const advApplied = gstBillMode === "SALE" && applyAdvanceCredit ? Math.min(payableGrandTotal, partyBal.advance) : 0;
      const combinedPayable = Math.round(Math.max(0, payableGrandTotal + prevAdded - advApplied) * 100) / 100;

      const resolvedPaid =
        paymentType === "CREDIT"
          ? Math.min(combinedPayable, Math.max(0, parseFloat(paidAmountStr) || 0))
          : combinedPayable;
      const resolvedDue = Math.max(0, Math.round((combinedPayable - resolvedPaid) * 100) / 100);

      const opFingerprint = JSON.stringify([
        gstBillMode,
        selectedPartyId,
        cart.map((it) => [it.item_id, it.quantity, it.rate, it.tax_rate, it.discount_amount, it.sale_price]),
        resolvedPaid,
        combinedPayable,
        paymentType,
        splitCash,
        splitCard,
        paidAmountStr,
        creditPaidMethod,
        includePreviousBalance,
        applyAdvanceCredit,
        supplierBillNo,
        billDiscount,
        billDiscountMode,
        inwardDate,
        supplierSchedule,
        deliveryChargeAmount,
        customChargeAmount,
        selectedBankId,
        notes,
        refNumber,
        isReverseCharge,
      ]);
      if (!checkoutOpKeyRef.current || checkoutFingerprintRef.current !== opFingerprint) {
        checkoutOpKeyRef.current =
          typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
            ? crypto.randomUUID()
            : `gst-op-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
        checkoutFingerprintRef.current = opFingerprint;
      }

      if (gstBillMode === "PURCHASE") {
        const inwardPayload: InvoiceMutation = {
          invoice_type: "PURCHASE",
          party_id: selectedPartyId || null,
          party_name: partyName,
          invoice_date: inwardDate || todayStr,
          due_date: resolvedDue > 0 ? supplierSchedule.first_due_date : (inwardDate || todayStr),
          items: billCart.map((ci) => ({
            item_id: ci.item_id || null,
            item_name: ci.item_name,
            unit: ci.unit,
            quantity: ci.quantity,
            unit_price: ci.rate,
            discount_percent:
              ci.rate * ci.quantity > 0
                ? Math.min(100, Math.max(0, ((ci.discount_amount || 0) / (ci.rate * ci.quantity)) * 100))
                : 0,
            tax_rate: ci.tax_rate,
            cess_rate: ci.cess_rate || 0,
            hsn_code: ci.hsn_code,
            is_additional_charge: Boolean(ci.is_service && !ci.item_id),
            sale_price: ci.sale_price,
          })),
          discount_amount: taxableBillDiscount,
          tax_mode: "EXCLUSIVE",
          tax_preset: "INDIA_GST",
          is_interstate: isInterstate,
          is_reverse_charge: isReverseCharge,
          customer_gstin: customerGstin.trim().toUpperCase(),
          pos_state_code: posCode,
          pos_state_name: posStateName,
          place_of_supply: placeOfSupplyDesc,
          round_off: roundOff,
          notes: notes || (isReverseCharge ? "GST RCM Purchase Voucher" : "GST Purchase Voucher (ITC)"),
          reference: refNumber.trim() || null,
          supplier_bill_no: supplierBillNo.trim() || null,
          schedule: selectedPartyId && resolvedDue > 0 ? supplierSchedule : undefined,
          paid_amount: resolvedPaid,
          payment_method:
            paymentType === "CREDIT"
              ? resolvedPaid > 0
                ? `Partial Credit (₹${resolvedPaid.toFixed(2)} ${creditPaidMethod} + ₹${resolvedDue.toFixed(2)} Credit)`
                : `Credit (${creditDays} Days)`
              : paymentType === "SPLIT"
                ? `Split (₹${splitValidation.cashAmount.toFixed(2)} Cash + ₹${splitValidation.cardAmount.toFixed(2)} Card/UPI)`
                : paymentType,
          bank_account_id: selectedBankId || null,
          idempotency_key: checkoutOpKeyRef.current,
        };
        const preview = await api.previewInvoiceMutation(inwardPayload);
        setPendingInwardPayload(inwardPayload);
        setInwardPreview(preview);
        return;
      }

      if (gstBillMode === "SALE" && (includePreviousBalance || advApplied > 0)) {
        const salePayload: InvoiceMutation = {
          invoice_type: "SALE",
          party_id: selectedPartyId || null,
          party_name: partyName,
          invoice_date: todayStr,
          due_date: dueDateStr,
          items: billCart.map((ci) => ({
            item_id: ci.item_id || null,
            item_name: ci.item_name,
            unit: ci.unit,
            quantity: ci.quantity,
            unit_price: ci.rate,
            discount_percent:
              ci.rate * ci.quantity > 0
                ? Math.min(100, Math.max(0, ((ci.discount_amount || 0) / (ci.rate * ci.quantity)) * 100))
                : 0,
            tax_rate: ci.tax_rate,
            cess_rate: ci.cess_rate || 0,
            hsn_code: ci.hsn_code,
            is_additional_charge: Boolean(ci.is_service && !ci.item_id),
          })),
          discount_amount: taxableBillDiscount,
          tax_mode: settings.tax_mode,
          tax_preset: "INDIA_GST",
          is_interstate: isInterstate,
          customer_gstin: customerGstin.trim().toUpperCase(),
          pos_state_code: posCode,
          pos_state_name: posStateName,
          place_of_supply: placeOfSupplyDesc,
          round_off: roundOff,
          notes: notes || "GST POS Sale",
          reference: refNumber.trim() || null,
          paid_amount: resolvedPaid,
          payment_method:
            paymentType === "CREDIT"
              ? resolvedPaid > 0
                ? `Partial Credit (₹${resolvedPaid.toFixed(2)} ${creditPaidMethod} + ₹${resolvedDue.toFixed(2)} Credit)`
                : `Credit (${creditDays} Days)`
              : paymentType === "SPLIT"
                ? `Split (₹${splitValidation.cashAmount.toFixed(2)} Cash + ₹${splitValidation.cardAmount.toFixed(2)} Card/UPI)`
                : paymentType,
          bank_account_id: selectedBankId || null,
          previous_invoice_ids: includePreviousBalance ? partyBal.ids : [],
          opening_due_paise: includePreviousBalance ? partyBal.opening : 0,
          advance_paise: advApplied > 0 ? paise(advApplied) : 0,
          idempotency_key: checkoutOpKeyRef.current,
        };
        const res = await api.checkoutWithPreviousBalance(salePayload);
        const gstRes = await gstApi.getGstInvoice(res.invoice.id);
        checkoutOpKeyRef.current = null;
        checkoutFingerprintRef.current = "";
        if (settings.preview_after_sale !== false) setCompletedInvoice(gstRes);
        clearCart();
        onInvoiceCreated();
        onRefreshData();
        toast({ message: `GST Tax Invoice #${gstRes.invoice.invoice_number} created successfully`, type: "success" });
        return;
      }

      const payload: CreateGstInvoicePayload = {
        invoice_type: gstBillMode,
        party_id: selectedPartyId ? selectedPartyId : null,
        party_name: partyName,
        invoice_date: todayStr,
        due_date: dueDateStr,
        subtotal: Math.round(grossSubtotalTaxable * 100) / 100,
        discount_amount: taxableBillDiscount,
        gross_discount_amount: effectiveBillDiscount,
        discount_percent: resolvedBillDiscount.percent,
        total_tax: totalTax,
        cgst_amount: totalCgst,
        sgst_amount: totalSgst,
        igst_amount: totalIgst,
        cess_amount: totalCess,
        round_off: roundOff,
        total_amount: payableGrandTotal,
        paid_amount: effectivePaidAmount,
        payment_method:
          paymentType === "CREDIT"
            ? effectivePaidAmount > 0
              ? `Partial Credit (₹${effectivePaidAmount.toFixed(2)} ${creditPaidMethod} + ₹${dueBalance.toFixed(2)} Credit)`
              : `Credit (${creditDays} Days)`
            : paymentType === "SPLIT"
            ? formatSplitPaymentDescription(
                "₹",
                splitValidation.cashAmount,
                splitValidation.cardAmount,
                "Card/UPI"
              )
            : paymentType,
        bank_account_id: selectedBankId || null,
        notes: notes || (paymentType === "CREDIT" ? "Credit Tax Invoice" : "GST POS Cash Sale"),
        reference: refNumber.trim() || null,
        place_of_supply: placeOfSupplyDesc,
        pos_state_code: posCode,
        pos_state_name: posStateName,
        customer_gstin: customerGstin.trim().toUpperCase(),
        is_interstate: isInterstate,
        is_reverse_charge: false,
        eway_bill_no: ewayBillNo.trim().toUpperCase() || null,
        vehicle_no: vehicleNo.trim().toUpperCase() || null,
        transporter_name: null,
        bill_reference_type: billRefType,
        items: itemsPayload,
      };

      payload.idempotency_key = checkoutOpKeyRef.current;

      const result = await gstApi.createGstInvoice(payload);
      checkoutOpKeyRef.current = null;
      checkoutFingerprintRef.current = "";

      if (settings.preview_after_sale !== false) {
        setCompletedInvoice(result);
      }

      if (settings.auto_print) {
        if (settings.printer_type && settings.printer_type !== "BROWSER_DIALOG") {
          const receipt = invoiceReceiptPayload(result);
          api.printRawEscpos({
            ...receipt,
            round_off: result.gst_info.round_off || 0,
            items: receipt.items.map((it, idx) => ({
              ...it,
              line_total: result.gst_items[idx]?.line_total ?? it.line_total,
            })),
            gstin: result.gst_info.supplier_gstin || gstSettings.gstin,
            force_show_tax: true,
            cgst_amount: result.gst_info.cgst_amount || 0,
            sgst_amount: result.gst_info.sgst_amount || 0,
            igst_amount: result.gst_info.igst_amount || 0,
            cess_amount: result.gst_info.cess_amount || 0,
            is_reverse_charge: Boolean(result.gst_info.is_reverse_charge),
            paper_width: settings.paper_width || "80mm",
            open_drawer: settings.open_cash_drawer ?? false,
          }).catch((e) => {
            const msg = String(e);
            if (msg.includes("UNICODE_RECEIPT_REQUIRES_GRAPHIC_PRINT")) {
              setCompletedInvoice(result);
              alert({
                title: "Unicode Receipt — Use Print Preview",
                message:
                  "This GST receipt has Tamil, Kannada, or Hindi text. Print Preview opened automatically so your printer outputs sharp, accurate characters.",
                type: "info",
              });
            } else {
              alert({ title: "Auto-print Failed", message: `${msg}. Open the completed invoice and retry printing.`, type: "error" });
            }
          });
        } else {
          setCompletedInvoice(result);
        }
      }

      clearCart();
      onInvoiceCreated();
      onRefreshData();

      toast({
        message: `GST Tax Invoice #${result.invoice.invoice_number} created successfully`,
        type: "success",
      });
    } catch (err) {
      alert({
        title: "Billing Error",
        message: "Failed to generate GST Tax Invoice: " + String(err),
        type: "error",
      });
    } finally {
      submitLockRef.current = false;
      setIsSubmitting(false);
    }
  };

  return (
    <div className="h-full flex flex-col gap-3 p-4 overflow-hidden">
      {/* 7-Day Free Trial Expired Warning Banner */}
      {licenseStatus?.is_expired && licenseStatus?.platform !== "linux" && (
        <div className="w-full bg-rose-50 border border-rose-200 rounded-2xl p-3 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-2 z-30 shrink-0">
          <div className="flex items-center gap-2 text-xs text-rose-800 font-medium">
            <AlertTriangle className="w-4 h-4 text-rose-600 shrink-0" />
            <span>7-Day Free Trial Expired — GST counter billing is locked until activated. Past invoices and reports remain safe.</span>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() =>
                void openExternalUrl(
                  "https://lynterminal.wintershogun.tech/products/lynterminal"
                )
              }
              className="inline-flex items-center gap-1 px-3.5 py-1 rounded-full bg-white hover:bg-rose-50 text-rose-700 border border-rose-300 text-xs font-semibold shadow-2xs transition apple-press cursor-pointer"
            >
              <span>Buy Commercial License</span>
              <ExternalLink className="w-3 h-3" />
            </button>
            <button
              onClick={onOpenLicenseModal}
              className="px-3.5 py-1 rounded-full bg-rose-600 hover:bg-rose-700 text-white text-xs font-semibold shadow-2xs transition apple-press cursor-pointer"
            >
              Activate Key
            </button>
          </div>
        </div>
      )}

      <div className="lg:hidden flex p-1 rounded-xl bg-black/[0.06] border border-black/[0.06] shrink-0">
        <button
          type="button"
          onClick={() => setMobileView("catalog")}
          className={`flex-1 py-1.5 rounded-lg text-xs font-medium transition ${
            mobileView === "catalog"
              ? "bg-white text-[#1D1D1F] shadow-xs font-semibold"
              : "text-[#86868B]"
          }`}
        >
          Catalog ({formatQuantity(items.length)})
        </button>
        <button
          type="button"
          onClick={() => setMobileView("cart")}
          className={`flex-1 py-1.5 rounded-lg text-xs font-medium transition flex items-center justify-center gap-1.5 ${
            mobileView === "cart"
              ? "bg-white text-[#1D1D1F] shadow-xs font-semibold"
              : "text-[#86868B]"
          }`}
        >
          <Receipt className="w-3.5 h-3.5" />
          <span>Bill Register ({formatQuantity(cart.length)})</span>
        </button>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
        <div className="inline-flex p-1 rounded-xl bg-black/[0.06] border border-black/[0.06]">
          <button
            type="button"
            onClick={() => switchBillMode("SALE")}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition ${
              gstBillMode === "SALE" ? "bg-white text-[#1D1D1F] shadow-xs" : "text-[#6E6E73]"
            }`}
          >
            Sales Tax Invoice (F8)
          </button>
          <button
            type="button"
            onClick={() => switchBillMode("PURCHASE")}
            className={`px-3 py-1.5 rounded-lg text-xs font-semibold transition ${
              gstBillMode === "PURCHASE" ? "bg-white text-[#132340] shadow-xs" : "text-[#6E6E73]"
            }`}
          >
            Purchase Voucher / ITC (F9)
          </button>
        </div>
        {gstBillMode === "PURCHASE" && (
          <label className="inline-flex items-center gap-2 px-3 py-1.5 rounded-xl bg-amber-50 border border-amber-200 text-xs font-semibold text-amber-800 cursor-pointer">
            <input
              type="checkbox"
              checked={isReverseCharge}
              onChange={(e) => setIsReverseCharge(e.target.checked)}
              className="rounded border-amber-400"
            />
            <span>Reverse Charge (RCM)</span>
          </label>
        )}
      </div>

      <div className="flex-1 flex flex-col lg:flex-row gap-4 min-h-0">

      {/* LEFT COLUMN: Product Catalog & Quick HSN Picker */}
      <div
        className={`flex-1 flex flex-col bg-white rounded-2xl border border-black/[0.08] shadow-xs overflow-hidden min-w-0 ${
          mobileView === "cart" ? "hidden lg:flex" : "flex"
        }`}
      >
        {/* Search & Categories Bar */}
        <div className="p-3 border-b border-black/[0.06] flex flex-wrap items-center justify-between gap-3 bg-[#FAFAFA]">
          <form
            onSubmit={(e) => {
              e.preventDefault();
              handleScanCode(searchTerm);
            }}
            className="relative flex-1 min-w-[200px]"
          >
            <Search className="w-4 h-4 text-neutral-400 absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              ref={searchInputRef}
              type="text"
              data-barcode-input="true"
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              placeholder="Search items by name, SKU or scan barcode [Enter]..."
              className="w-full text-xs pl-9 pr-3 py-2 rounded-xl bg-white border border-black/[0.08] focus:outline-hidden focus:border-black transition"
            />
          </form>

          <button
            type="button"
            onClick={() => {
              setQuickProduct((prev) => ({
                ...prev,
                name: "",
                stock_quantity: gstBillMode === "PURCHASE" ? "0" : "0",
              }));
              setShowQuickAddModal(true);
            }}
            className="px-3 py-2 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-semibold flex items-center gap-1.5 shadow-2xs shrink-0 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>{gstBillMode === "PURCHASE" ? "Add Product" : "Product"}</span>
          </button>

          <div className="flex items-center gap-1.5 overflow-x-auto pb-1 max-w-full">
            {categories.map((cat) => (
              <button
                key={cat}
                onClick={() => setSelectedCategory(cat)}
                className={`px-3 py-1.5 rounded-xl text-xs font-semibold whitespace-nowrap transition cursor-pointer ${
                  selectedCategory === cat
                    ? "bg-[#132340] text-white shadow-xs"
                    : "bg-white border border-black/[0.08] text-neutral-600 hover:bg-neutral-100"
                }`}
              >
                {cat}
              </button>
            ))}
          </div>
        </div>

        <ResultsPagination {...pagination} />

        {/* Product Cards Grid */}
        <div key={pagination.page} className="flex-1 overflow-y-auto p-3 sm:p-4 grid grid-cols-2 sm:grid-cols-3 2xl:grid-cols-4 gap-3 content-start auto-rows-max">
          {visibleItems.map((item) => (
            <div
              key={item.id}
              onClick={() => addToCart(item)}
              className="p-3 rounded-2xl border border-black/[0.08] hover:border-black hover:shadow-md transition apple-press cursor-pointer flex flex-col justify-between bg-white group"
            >
              <div>
                <div className="flex justify-between items-start gap-1">
                  <span className="text-[10px] font-mono text-neutral-400 uppercase">
                    {item.category}
                  </span>
                  <span className="text-[9px] font-bold px-1.5 py-0.5 rounded-md bg-black/5 text-black border border-black/10 shrink-0">
                    {item.tax_rate ?? 18}% GST
                  </span>
                </div>
                <h4 className="font-semibold text-xs text-black mt-1 leading-snug line-clamp-2 group-hover:text-black transition">
                  {item.name}
                </h4>
              </div>

              <div className="mt-3 pt-2 border-t border-black/[0.04] flex items-end justify-between gap-2 flex-wrap">
                <div>
                  <div className="text-[10px] text-neutral-400">Sale Rate</div>
                  <div className="font-mono font-bold text-sm text-black">
                    ₹{formatAmount(item.sale_price)}
                  </div>
                </div>
                <span className="text-[10px] text-neutral-500 font-mono shrink-0">
                  Stock: {formatQuantity(item.stock_quantity)}
                </span>
              </div>
            </div>
          ))}
        </div>
      </div>

      {/* RIGHT COLUMN: GST Tax Invoice Register & Credit Checkout */}
      <div
        className={`w-full lg:w-[460px] xl:w-[490px] flex-col h-full bg-white rounded-2xl border border-black/[0.08] shadow-md overflow-hidden shrink-0 ${
          mobileView === "catalog" ? "hidden lg:flex" : "flex"
        }`}
      >
        
        {/* Register Header */}
        <div className="p-2.5 bg-[#FAFAFA] border-b border-black/[0.06] space-y-1.5 shrink-0 relative">
          <div className="flex justify-between items-center gap-2 flex-wrap">
            <div className="flex items-center gap-1.5 font-bold text-xs text-black">
              <Receipt className="w-4 h-4 text-black" />
              <span>GST Tax Bill Register</span>
            </div>
            <div className="flex items-center gap-1.5">
              {heldBills.length > 0 && (
                <button
                  type="button"
                  onClick={() => setShowHeldMenu((prev) => !prev)}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg bg-amber-50 text-amber-800 border border-amber-200 text-[10px] font-bold cursor-pointer hover:bg-amber-100 transition"
                >
                  <Clock className="w-3 h-3" />
                  <span>Held ({formatQuantity(heldBills.length)})</span>
                </button>
              )}
              {cart.length > 0 && (
                <button
                  type="button"
                  onClick={() => {
                    const customerLabel = selectedPartyId
                      ? parties.find((p) => p.id === selectedPartyId)?.name || "Customer"
                      : customCustomerName.trim() || "Walk-in Consumer";
                    const updated = saveHeldBill("gst_pos", {
                      label: customerLabel,
                      billMode: gstBillMode,
                      isReverseCharge: gstBillMode === "PURCHASE" && isReverseCharge,
                      customerGstin,
                      posStateCode,
                      partyId: selectedPartyId,
                      customCustomerName,
                      notes,
                      discountValue: billDiscount,
                      discountMode: billDiscountMode,
                      deliveryChargeAmount,
                      customChargeAmount,
                      cart: cart.map((c) => ({
                        item_id: c.item_id,
                        item_name: c.item_name,
                        hsn_code: c.hsn_code,
                        quantity: c.quantity,
                        unit: c.unit,
                        unit_price: c.rate,
                        discount_amount: c.discount_amount,
                        tax_rate: c.tax_rate,
                        cess_rate: c.cess_rate,
                        is_service: c.is_service,
                      })),
                    });
                    if (!updated.ok) {
                      alert({ title: "Could Not Park GST Bill", message: updated.error || "Local storage is unavailable.", type: "error" });
                      return;
                    }
                    setHeldBills(updated.bills);
                    clearCart();
                    setShowHeldMenu(false);
                    toast({ message: `Parked GST bill for ${customerLabel}`, type: "info" });
                  }}
                  title="Park current GST cart & recall later"
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg bg-white border border-black/[0.08] hover:bg-neutral-100 text-black text-[10px] font-bold cursor-pointer transition"
                >
                  <Pause className="w-3 h-3" />
                  <span>Park</span>
                </button>
              )}
              <div className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-[#34C759]/10 text-[#34C759]">
                {isInterstate ? "Inter-State (IGST)" : "Intra-State (CGST + SGST)"}
              </div>
            </div>
          </div>

          {showHeldMenu && heldBills.length > 0 && (
            <div className="absolute right-2 top-11 w-72 bg-white rounded-2xl border border-black/[0.1] shadow-xl z-40 p-2 space-y-1.5 max-h-64 overflow-y-auto">
              <div className="flex items-center justify-between px-2 py-1 text-[10px] font-bold uppercase text-neutral-500">
                <span>Parked GST Bills ({formatQuantity(heldBills.length)})</span>
                <button
                  type="button"
                  onClick={() => setShowHeldMenu(false)}
                  className="text-neutral-500 hover:text-black"
                >
                  Close
                </button>
              </div>
              {heldBills.map((hb) => (
                <div
                  key={hb.id}
                  className="p-2 rounded-xl bg-[#FAFAFC] border border-black/[0.06] flex items-center justify-between gap-2 text-xs"
                >
                  <div className="min-w-0">
                    <div className="font-semibold text-black truncate">{hb.label}</div>
                    <div className="text-[10px] text-neutral-500">
                      {formatQuantity(hb.cart.length)} item(s) · {new Date(hb.createdAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
                    </div>
                  </div>
                  <div className="flex items-center gap-1 shrink-0">
                    <button
                      type="button"
                      onClick={async () => {
                        if (cart.length > 0 && !await confirm({ title: "Replace Current Cart?", message: "Recalling this GST bill will replace the items currently in your cart.", confirmText: "Replace Cart" })) return;
                        setCart(
                          hb.cart.map((line) => ({
                            item_id: line.item_id,
                            item_name: line.item_name,
                            hsn_code: line.hsn_code || "",
                            quantity: line.quantity,
                            unit: line.unit,
                            rate: line.unit_price,
                            discount_amount: line.discount_amount ?? 0,
                            tax_rate: line.tax_rate,
                            cess_rate: line.cess_rate ?? 0,
                            is_service: Boolean(line.is_service),
                          }))
                        );
                        if (hb.billMode === "PURCHASE" || hb.billMode === "SALE") {
                          setGstBillMode(hb.billMode);
                        }
                        setIsReverseCharge(hb.billMode === "PURCHASE" && Boolean(hb.isReverseCharge));
                        setCustomerGstin(hb.customerGstin || "");
                        if (hb.posStateCode) {
                          setPosStateCode(hb.posStateCode);
                        }
                        setSelectedPartyId(hb.partyId || "");
                        setCustomCustomerName(hb.customCustomerName || "");
                        setNotes(hb.notes || "");
                        setBillDiscountMode(hb.discountMode || "AMOUNT");
                        setBillDiscount(hb.discountValue || 0);
                        setDeliveryChargeAmount(hb.deliveryChargeAmount || 0);
                        setShowDeliveryChargeInput((hb.deliveryChargeAmount || 0) > 0);
                        setCustomChargeAmount(hb.customChargeAmount || 0);
                        setShowCustomChargeInput((hb.customChargeAmount || 0) > 0);
                        setHeldBills(removeHeldBill("gst_pos", hb.id));
                        setShowHeldMenu(false);
                        toast({ message: `Recalled GST bill for ${hb.label}`, type: "success" });
                      }}
                      className="px-2 py-1 rounded-lg bg-[#132340] text-white text-[10px] font-semibold cursor-pointer"
                    >
                      Recall
                    </button>
                    <button
                      type="button"
                      onClick={() => setHeldBills(removeHeldBill("gst_pos", hb.id))}
                      className="p-1 text-neutral-400 hover:text-[#FF3B30] cursor-pointer"
                      title="Discard parked bill"
                    >
                      <Trash2 className="w-3 h-3" />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}

          {/* Party Selector & Place of Supply */}
          <div className="grid grid-cols-2 gap-2 pt-1">
            <div>
              <div className="flex items-center justify-between mb-0.5">
                <label className="block text-[10px] font-bold uppercase text-neutral-500">
                  {gstBillMode === "PURCHASE" ? "Sundry Creditor (Vendor)" : "Sundry Debtor (Customer)"}
                </label>
                <button
                  type="button"
                  onClick={() => setShowAddPartyModal(true)}
                  className="text-[10px] font-bold text-[#132340] hover:underline inline-flex items-center gap-0.5 cursor-pointer"
                >
                  <UserPlus className="w-3 h-3" />
                  <span>{gstBillMode === "PURCHASE" ? "+ Supplier" : "+ Customer"}</span>
                </button>
              </div>
              <select
                value={selectedPartyId}
                onChange={(e) => setSelectedPartyId(e.target.value)}
                className="w-full text-xs font-semibold px-2.5 py-1.5 rounded-xl bg-white border border-black/[0.12] text-black focus:outline-hidden"
              >
                <option value="">
                  {gstBillMode === "PURCHASE" ? "Walk-in / Cash Supplier" : "Walk-in Consumer"}
                </option>
                {parties
                  .filter((p) => p.party_type === (gstBillMode === "PURCHASE" ? "VENDOR" : "CUSTOMER"))
                  .map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} {p.current_balance !== 0 ? `(Bal: ₹${formatAmount(Math.abs(p.current_balance), 0)})` : ""}
                    </option>
                  ))}
              </select>
            </div>

            <div>
              <label className="block text-[10px] font-bold uppercase text-neutral-500 mb-0.5">
                Place of Supply (State)
              </label>
              <select
                value={posStateCode}
                onChange={(e) => setPosStateCode(e.target.value)}
                className="w-full text-xs font-semibold px-2.5 py-1.5 rounded-xl bg-white border border-black/[0.12] text-black focus:outline-hidden"
              >
                {INDIAN_STATES.map((s) => (
                  <option key={s.code} value={s.code}>
                    {s.code} - {s.name}
                  </option>
                ))}
              </select>
            </div>
          </div>

          {/* Customer GSTIN & Walk-in Name */}
          {!selectedPartyId && (
            <input
              type="text"
              value={customCustomerName}
              onChange={(e) => setCustomCustomerName(e.target.value)}
              placeholder="Walk-in customer name (optional)..."
              className="w-full text-[11px] px-2 py-1 rounded-lg bg-white border border-black/[0.08] focus:outline-hidden"
            />
          )}
          <div className="flex items-center gap-2">
            <input
              type="text"
              value={customerGstin}
              onChange={(e) => {
                const val = e.target.value.toUpperCase();
                setCustomerGstin(val);
                if (gstBillMode === "SALE" && val.length >= 2 && /^\d{2}/.test(val)) {
                  const stCode = val.slice(0, 2);
                  if (INDIAN_STATES.some((s) => s.code === stCode)) {
                    setPosStateCode(stCode);
                  }
                }
              }}
              placeholder={gstBillMode === "PURCHASE" ? "Vendor GSTIN (e.g. 29AABCR9999R1ZZ)" : "Customer GSTIN (e.g. 27AABCR9999R1ZZ)"}
              className="flex-1 text-[11px] font-mono px-2 py-1 rounded-lg bg-white border border-black/[0.08] focus:outline-hidden"
            />
            {customerGstin && (
              <span className="text-[10px] font-bold text-[#34C759]">
                B2B Tax Bill
              </span>
            )}
          </div>

          {gstBillMode === "PURCHASE" && (
            <div className="grid grid-cols-2 gap-2 text-[11px] pt-1">
              <label className="block font-semibold text-neutral-700">
                Supplier Bill No.
                <input
                  type="text"
                  placeholder="e.g. SUP/2026/041"
                  value={supplierBillNo}
                  onChange={(e) => setSupplierBillNo(e.target.value)}
                  className="mt-1 w-full h-8 px-2.5 rounded-lg bg-white border border-black/[0.1] text-xs font-mono text-black focus:outline-hidden"
                />
              </label>
              <DateField label="Purchase Date" value={inwardDate} onChange={(nextDate) => {
                setInwardDate(nextDate);
                if (nextDate && supplierSchedule.first_due_date < nextDate) {
                  setSupplierSchedule((prev) => ({ ...prev, first_due_date: nextDate }));
                }
              }} />
            </div>
          )}

          {gstBillMode === "SALE" && (
            <PreviousBalanceBar
              party={selectedParty || undefined}
              invoices={invoices}
              currentTotal={payableGrandTotal}
              includePrevious={includePreviousBalance}
              onToggleInclude={setIncludePreviousBalance}
              applyAdvance={applyAdvanceCredit}
              onToggleAdvance={setApplyAdvanceCredit}
              onQuickFullPay={(totalCol) => {
                setPaymentType("CASH");
                setPaidAmountStr(totalCol.toFixed(2));
              }}
              onQuickHalfPay={(halfAmt) => {
                setPaymentType("CREDIT");
                setPaidAmountStr(halfAmt.toFixed(2));
              }}
            />
          )}
        </div>

        {/* Scrollable Cart + Payment/Tax Details (keeps at least 3 cart items visible on 14" screens) */}
        <div className="flex-1 min-h-0 overflow-y-auto overflow-x-hidden flex flex-col">
        {/* Cart Itemized Rows */}
        <div className="p-2.5 space-y-2 min-h-[240px] shrink-0">
          {cart.length === 0 ? (
            <div className="py-12 text-center text-xs text-neutral-400">
              No items in cart. Click on products to add to bill.
            </div>
          ) : (
            lineCalculations.map((line, idx) => (
              <div
                key={idx}
                className="p-2.5 rounded-xl border border-black/[0.06] bg-[#FAFAFA] space-y-1.5 text-xs overflow-hidden"
              >
                <div className="flex justify-between items-start gap-2">
                  <div className="font-semibold text-black leading-snug min-w-0 break-words">
                    {line.item_name}
                  </div>
                  <button
                    onClick={() => removeFromCart(idx)}
                    className="text-neutral-400 hover:text-[#FF3B30] transition cursor-pointer shrink-0"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>

                <div className="flex flex-wrap items-center justify-between text-[11px] gap-x-2 gap-y-1.5">
                  <div className="flex items-center gap-1">
                    <span className="text-[10px] text-neutral-400">{gstBillMode === "PURCHASE" ? "Base ₹:" : "Rate ₹:"}</span>
                    <input
                      type="number"
                      min="0"
                      step="0.01"
                      value={line.rate}
                      onChange={(e) => {
                        const r = Math.max(0, parseFloat(e.target.value) || 0);
                        setCart((prev) => prev.map((ci, i) => (i === idx ? { ...ci, rate: r } : ci)));
                      }}
                      className="w-16 font-mono text-[10px] px-1 py-0.5 rounded bg-white border border-black/10 text-right"
                    />
                  </div>
                  {gstBillMode === "PURCHASE" && (
                    <div className="flex items-center gap-1">
                      <span className="text-[10px] text-neutral-400">Sale ₹:</span>
                      <input
                        type="number"
                        min="0"
                        step="0.01"
                        placeholder="Keep"
                        value={line.sale_price ?? ""}
                        onChange={(e) => {
                          const v = e.target.value === "" ? undefined : Math.max(0, parseFloat(e.target.value) || 0);
                          setCart((prev) => prev.map((ci, i) => (i === idx ? { ...ci, sale_price: v } : ci)));
                        }}
                        className="w-16 font-mono text-[10px] px-1 py-0.5 rounded bg-white border border-black/10 text-right"
                      />
                    </div>
                  )}
                  <div className="w-16">
                    <RateField
                      value={line.tax_rate}
                      onChange={(rate) => updateTaxRate(idx, rate)}
                    />
                  </div>
                  <div className="flex items-center gap-1">
                    <span className="text-[10px] text-neutral-400">HSN:</span>
                    <input
                      type="text"
                      value={line.hsn_code}
                      onChange={(e) => updateHsn(idx, e.target.value)}
                      className="w-14 font-mono text-[10px] px-1 py-0.5 rounded bg-white border border-black/10 text-center"
                    />
                  </div>

                  {/* GST Slab Selector (0%, 5%, 12%, 18%, 28%) */}
                  <div className="flex items-center gap-0.5 bg-white p-0.5 rounded-lg border border-black/[0.08] text-[9px]">
                    {[0, 5, 12, 18, 28].map((slab) => (
                      <button
                        key={slab}
                        onClick={() => updateTaxRate(idx, slab)}
                        className={`px-1.5 py-0.5 rounded font-bold cursor-pointer transition ${
                          line.tax_rate === slab
                            ? "bg-[#132340] text-white"
                            : "text-neutral-500 hover:text-black"
                        }`}
                      >
                        {slab}%
                      </button>
                    ))}
                  </div>

                  {/* Quantity controls */}
                  <div className="flex items-center gap-1.5 ml-auto">
                    <button
                      onClick={() => updateQuantity(idx, -1)}
                      className="w-5 h-5 rounded-md bg-white border border-black/10 flex items-center justify-center hover:bg-neutral-100"
                    >
                      <Minus className="w-3 h-3" />
                    </button>
                    <QuantityInput
                      name={line.item_name}
                      quantity={line.quantity}
                      onQuantityChange={(quantity) => setCart((prev) =>
                        prev.map((ci, i) => i === idx ? { ...ci, quantity } : ci)
                      )}
                    />
                    <button
                      onClick={() => updateQuantity(idx, 1)}
                      className="w-5 h-5 rounded-md bg-white border border-black/10 flex items-center justify-center hover:bg-neutral-100"
                    >
                      <Plus className="w-3 h-3" />
                    </button>
                  </div>
                </div>

                {/* Line Tax Math */}
                <div className="flex justify-between items-center text-[10px] pt-1 border-t border-black/[0.04] text-neutral-500 font-mono">
                  <span>
                    Taxable: ₹{formatAmount(line.taxable_amount)} + Tax: ₹{formatAmount(line.totalTax)}
                  </span>
                  <span className="font-bold text-black text-xs">
                    ₹{formatAmount(line.lineTotal)}
                  </span>
                </div>
              </div>
            ))
          )}
        </div>

        {/* Register Footer: Payment Mode & Checkouts */}
        <div className="border-t border-black/[0.08] bg-[#FAFAFA] p-3 space-y-2 shrink-0">
            {/* Payment Method Selector */}
          <div className="space-y-1">
            <label className="block text-[10px] font-bold uppercase text-neutral-500">
              Payment Settlement Mode
            </label>
            <div className="grid grid-cols-5 gap-1 text-[10px]">
              <button
                type="button"
                onClick={() => setPaymentType("CASH")}
                className={`py-1.5 rounded-lg font-bold flex flex-col items-center gap-0.5 transition cursor-pointer ${
                  paymentType === "CASH"
                    ? "bg-[#132340] text-white shadow-xs"
                    : "bg-white border border-black/[0.08] text-neutral-600 hover:bg-neutral-100"
                }`}
              >
                <Banknote className="w-3.5 h-3.5" />
                <span>Cash</span>
              </button>

              <button
                type="button"
                onClick={() => setPaymentType("UPI")}
                className={`py-1.5 rounded-lg font-bold flex flex-col items-center gap-0.5 transition cursor-pointer ${
                  paymentType === "UPI"
                    ? "bg-[#132340] text-white shadow-xs"
                    : "bg-white border border-black/[0.08] text-neutral-600 hover:bg-neutral-100"
                }`}
              >
                <QrCode className="w-3.5 h-3.5" />
                <span>UPI</span>
              </button>

              <button
                type="button"
                onClick={() => setPaymentType("CARD")}
                className={`py-1.5 rounded-lg font-bold flex flex-col items-center gap-0.5 transition cursor-pointer ${
                  paymentType === "CARD"
                    ? "bg-[#5856D6] text-white shadow-xs"
                    : "bg-white border border-black/[0.08] text-neutral-600 hover:bg-neutral-100"
                }`}
              >
                <CreditCard className="w-3.5 h-3.5" />
                <span>Card</span>
              </button>

              <button
                type="button"
                onClick={() => setPaymentType("BANK")}
                className={`py-1.5 rounded-lg font-bold flex flex-col items-center gap-0.5 transition cursor-pointer ${
                  paymentType === "BANK"
                    ? "bg-[#34C759] text-white shadow-xs"
                    : "bg-white border border-black/[0.08] text-neutral-600 hover:bg-neutral-100"
                }`}
              >
                <Building className="w-3.5 h-3.5" />
                <span>NEFT</span>
              </button>

              {/* CREDIT SALE (SUNDRY DEBTOR) */}
              <button
                type="button"
                onClick={() => setPaymentType("CREDIT")}
                className={`py-1.5 rounded-lg font-bold flex flex-col items-center gap-0.5 transition cursor-pointer ${
                  paymentType === "CREDIT"
                    ? "bg-[#FF9500] text-white shadow-xs"
                    : "bg-white border border-black/[0.08] text-neutral-600 hover:bg-neutral-100"
                }`}
              >
                <Receipt className="w-3.5 h-3.5" />
                <span>Credit</span>
              </button>
            </div>

            <div className="flex items-center justify-between pt-1">
              <button
                type="button"
                onClick={() => {
                  if (paymentType === "SPLIT") {
                    setPaymentType("CASH");
                  } else {
                    const init = createInitialSplit(combinedPayableTotal);
                    setSplitCash(init.cash);
                    setSplitCard(init.card);
                    setPaymentType("SPLIT");
                  }
                }}
                className={`text-[11px] font-semibold py-1 px-2 rounded-lg transition cursor-pointer ${
                  paymentType === "SPLIT"
                    ? "bg-[#132340] text-white shadow-xs"
                    : "text-neutral-500 hover:text-black bg-white border border-black/[0.08]"
                }`}
              >
                {paymentType === "SPLIT" ? "✓ Split Tender (Cash + Card/UPI)" : "+ Split Tender (Cash + Card/UPI)"}
              </button>
            </div>
          </div>

          {paymentType === "SPLIT" && (
            <div className="p-2.5 bg-white rounded-xl border border-black/[0.08] space-y-2 text-xs">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11px] text-neutral-600">Cash (₹):</span>
                <input
                  type="number"
                  min="0"
                  max={combinedPayableTotal}
                  step="0.01"
                  inputMode="decimal"
                  aria-label="GST Split Cash Amount"
                  value={splitCash}
                  onChange={(e) => {
                    const next = calculateCounterSplit("cash", e.target.value, combinedPayableTotal);
                    setSplitCash(next.cash);
                    setSplitCard(next.card);
                  }}
                  className={`w-28 px-2 py-1 rounded-lg border bg-white text-right font-mono font-bold focus:outline-none ${
                    splitValidation.isValid
                      ? "border-black/[0.12] focus:border-[#132340]"
                      : "border-rose-400 focus:border-rose-500 text-rose-700"
                  }`}
                />
              </div>
              <div className="flex items-center justify-between gap-2">
                <span className="text-[11px] text-neutral-600">Card / UPI (₹):</span>
                <input
                  type="number"
                  min="0"
                  max={combinedPayableTotal}
                  step="0.01"
                  inputMode="decimal"
                  aria-label="GST Split Card Amount"
                  value={splitCard}
                  onChange={(e) => {
                    const next = calculateCounterSplit("card", e.target.value, combinedPayableTotal);
                    setSplitCash(next.cash);
                    setSplitCard(next.card);
                  }}
                  className={`w-28 px-2 py-1 rounded-lg border bg-white text-right font-mono font-bold focus:outline-none ${
                    splitValidation.isValid
                      ? "border-black/[0.12] focus:border-[#132340]"
                      : "border-rose-400 focus:border-rose-500 text-rose-700"
                  }`}
                />
              </div>
              <div className="flex items-center justify-between pt-1 border-t border-black/[0.06] text-[10px] font-mono">
                <span className="text-neutral-500 font-sans">Combined Split:</span>
                <span className={`font-bold ${splitValidation.isValid ? "text-emerald-700" : "text-rose-600"}`}>
                  ₹{formatAmount(splitValidation.combinedTotal)} / ₹{formatAmount(combinedPayableTotal)}
                </span>
              </div>
              {!splitValidation.isValid && splitValidation.error && (
                <div className="text-[10px] font-semibold text-rose-600">
                  {splitValidation.error}
                </div>
              )}
            </div>
          )}

          {/* Credit Sale Customization */}
          {paymentType === "CREDIT" && (
            <div className="p-2.5 bg-[#FFF9F2] rounded-xl border border-[#FF9500]/30 space-y-2 text-xs">
              <div className="flex justify-between items-center text-[10px] font-bold text-[#FF9500] uppercase">
                <span>Sundry Debtor Credit Sale</span>
                <span>Terms: {creditDays} Days</span>
              </div>

              <div className="grid grid-cols-2 gap-2">
                <div>
                  <label className="block text-[10px] text-neutral-600 font-semibold mb-0.5">
                    Advance Paid (₹)
                  </label>
                  <input
                    type="number"
                    step="0.01"
                    value={paidAmountStr}
                    onChange={(e) => setPaidAmountStr(e.target.value)}
                    placeholder="0.00"
                    className="w-full text-xs font-mono font-bold px-2 py-1 rounded bg-white border border-black/10 focus:outline-hidden"
                  />
                </div>

                <div>
                  <label className="block text-[10px] text-neutral-600 font-semibold mb-0.5">
                    Credit Period (Days)
                  </label>
                  <select
                    value={creditDays}
                    onChange={(e) => setCreditDays(parseInt(e.target.value))}
                    className="w-full text-xs font-semibold px-2.5 py-1.5 rounded-xl bg-white border border-black/[0.12] text-black focus:outline-hidden"
                  >
                    <option value={15}>15 Days Credit</option>
                    <option value={30}>30 Days Credit</option>
                    <option value={45}>45 Days Credit</option>
                    <option value={60}>60 Days Credit</option>
                    <option value={90}>90 Days Credit</option>
                  </select>
                </div>

                <div className="col-span-2">
                  <label className="block text-[10px] text-neutral-600 font-semibold mb-0.5">
                    Advance Payment Mode
                  </label>
                  <div className="grid grid-cols-3 gap-1">
                    {(["CASH", "UPI", "BANK"] as const).map((m) => (
                      <button
                        key={m}
                        type="button"
                        onClick={() => setCreditPaidMethod(m)}
                        className={`py-1 rounded-lg text-[10px] font-bold border cursor-pointer ${
                          creditPaidMethod === m
                            ? "bg-[#1D1D1F] text-white border-[#1D1D1F]"
                            : "bg-white text-neutral-600 border-black/10"
                        }`}
                      >
                        {m}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="col-span-2">
                  <label className="block text-[10px] text-neutral-600 font-semibold mb-0.5">
                    Statutory Bill Reference Type
                  </label>
                  <select
                    value={billRefType}
                    onChange={(e) => setBillRefType(e.target.value)}
                    className="w-full text-xs font-semibold px-2.5 py-1.5 rounded-xl bg-white border border-black/[0.12] text-black focus:outline-hidden"
                  >
                    <option value="New Ref">New Ref (Default for new invoice)</option>
                    <option value="Agst Ref">Agst Ref (Against order / invoice)</option>
                    <option value="Advance">Advance (Pre-billing adjustment)</option>
                    <option value="On Account">On Account (Lump-sum adjustment)</option>
                  </select>
                </div>
              </div>

              {isCreditOverLimit && (
                <div className="flex items-center gap-1.5 text-[10px] font-bold text-[#FF3B30]">
                  <AlertTriangle className="w-3.5 h-3.5" />
                  <span>Warning: Bill pushes customer balance over ₹{formatAmount(partyCreditLimit)} credit limit</span>
                </div>
              )}

              {gstBillMode === "PURCHASE" && selectedPartyId && (
                <div className="pt-2 border-t border-amber-200/70">
                  <ScheduleFields
                    min={inwardDate}
                    value={supplierSchedule}
                    onChange={setSupplierSchedule}
                  />
                </div>
              )}
            </div>
          )}

          {/* Totals Breakdown & Discount/Notes */}
          <div className="grid grid-cols-2 gap-1.5 pt-1">
            <div className="relative">
              <span className="absolute left-2 top-1/2 -translate-y-1/2 text-[10px] font-semibold text-neutral-400">{billDiscountMode === "PERCENT" ? "Disc %" : "Disc ₹"}</span>
              <input
                type="number"
                min="0"
                max={billDiscountMode === "PERCENT" ? "100" : undefined}
                step="0.01"
                value={billDiscount === 0 ? "" : billDiscount}
                onChange={(e) => setBillDiscount(Math.max(0, parseFloat(e.target.value) || 0))}
                placeholder="0"
                aria-label={billDiscountMode === "PERCENT" ? "Bill discount percentage" : "Bill discount amount"}
                className="w-full pl-11 pr-12 py-1 rounded-lg bg-white border border-black/[0.08] text-[11px] font-mono text-right focus:outline-hidden"
              />
              <div className="absolute right-1 top-1/2 -translate-y-1/2 flex rounded-md border border-black/[0.08] overflow-hidden text-[9px] bg-white">
                {(["AMOUNT", "PERCENT"] as const).map((mode) => (
                  <button key={mode} type="button" aria-pressed={billDiscountMode === mode} onClick={() => setBillDiscountMode(mode)} className={`px-1.5 py-0.5 font-semibold ${billDiscountMode === mode ? "bg-[#132340] text-white" : "text-neutral-500"}`}>
                    {mode === "AMOUNT" ? "₹" : "%"}
                  </button>
                ))}
              </div>
            </div>
            <input
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="Invoice notes..."
              className="w-full px-2 py-1 rounded-lg bg-white border border-black/[0.08] text-[11px] focus:outline-hidden"
            />
          </div>
          {(settings.enable_delivery_charge || settings.enable_custom_charge) && (
            <div className="grid grid-cols-2 gap-1.5">
              {settings.enable_delivery_charge && (
                showDeliveryChargeInput ? (
                  <div className="flex items-center gap-1">
                    <label className="min-w-0 flex-1 text-[10px] text-neutral-500">{settings.delivery_charge_label || "Delivery Charge"}
                      <input type="number" min="0" step="0.01" value={deliveryChargeAmount || ""} onChange={(e) => setDeliveryChargeAmount(Math.max(0, Number(e.target.value) || 0))} aria-label="Delivery charge amount" className="w-full px-2 py-1 rounded-lg border border-black/[0.08] text-xs font-mono" />
                    </label>
                    <button type="button" aria-label="Remove delivery charge" onClick={() => { setDeliveryChargeAmount(0); setShowDeliveryChargeInput(false); }} className="text-neutral-500 text-xs px-1">×</button>
                  </div>
                ) : <button type="button" onClick={() => setShowDeliveryChargeInput(true)} className="px-2 py-1 rounded-lg border border-black/[0.08] text-left text-[10px] font-semibold text-[#132340]">+ {settings.delivery_charge_label || "Delivery Charge"}</button>
              )}
              {settings.enable_custom_charge && (
                showCustomChargeInput ? (
                  <div className="flex items-center gap-1">
                    <label className="min-w-0 flex-1 text-[10px] text-neutral-500">{settings.custom_charge_label || "Service Charge"}
                      <input type="number" min="0" step="0.01" value={customChargeAmount || ""} onChange={(e) => setCustomChargeAmount(Math.max(0, Number(e.target.value) || 0))} aria-label="Custom service charge amount" className="w-full px-2 py-1 rounded-lg border border-black/[0.08] text-xs font-mono" />
                    </label>
                    <button type="button" aria-label="Remove custom charge" onClick={() => { setCustomChargeAmount(0); setShowCustomChargeInput(false); }} className="text-neutral-500 text-xs px-1">×</button>
                  </div>
                ) : <button type="button" onClick={() => setShowCustomChargeInput(true)} className="px-2 py-1 rounded-lg border border-black/[0.08] text-left text-[10px] font-semibold text-[#132340]">+ {settings.custom_charge_label || "Service Charge"}</button>
              )}
            </div>
          )}
          {bankAccounts.length > 0 &&
            (paymentType === "UPI" ||
              paymentType === "CARD" ||
              paymentType === "BANK" ||
              paymentType === "SPLIT" ||
              (paymentType === "CREDIT" && effectivePaidAmount > 0 && creditPaidMethod !== "CASH")) && (
              <select
                value={selectedBankId}
                onChange={(e) => setSelectedBankId(e.target.value)}
                className="w-full px-2.5 py-1 rounded-lg bg-white border border-black/[0.08] text-[11px] font-medium text-black focus:outline-hidden"
              >
                {bankAccounts.map((b) => (
                  <option key={b.id} value={b.id}>
                    Bank: {b.account_name} ({b.bank_name})
                  </option>
                ))}
              </select>
            )}
          {gstBillMode === "SALE" &&
            isInterstate &&
            payableGrandTotal >= (gstSettings.eway_bill_threshold > 0 ? gstSettings.eway_bill_threshold : 50000) && (
              <div className="rounded-xl border border-amber-200/80 bg-amber-50/70 p-2 space-y-1.5">
                <button
                  type="button"
                  onClick={() => setShowEwayInputs((prev) => !prev)}
                  className="w-full flex items-center justify-between text-[11px] font-semibold text-amber-900 cursor-pointer"
                >
                  <span>E-Way Bill Required (Inter-State ≥ ₹{formatAmount(gstSettings.eway_bill_threshold > 0 ? gstSettings.eway_bill_threshold : 50000)})</span>
                  <span className="text-[10px] underline">{showEwayInputs ? "Hide" : ewayBillNo || vehicleNo ? "Edit" : "Add Details"}</span>
                </button>
                {showEwayInputs && (
                  <div className="grid grid-cols-2 gap-1.5">
                    <input
                      type="text"
                      maxLength={20}
                      value={ewayBillNo}
                      onChange={(e) => setEwayBillNo(e.target.value.toUpperCase())}
                      placeholder="E-Way Bill No. (optional)"
                      className="w-full px-2 py-1 rounded-lg bg-white border border-amber-200 text-[11px] font-mono focus:outline-hidden focus:border-amber-500"
                    />
                    <input
                      type="text"
                      maxLength={20}
                      value={vehicleNo}
                      onChange={(e) => setVehicleNo(e.target.value.toUpperCase())}
                      placeholder="Vehicle No. (optional)"
                      className="w-full px-2 py-1 rounded-lg bg-white border border-amber-200 text-[11px] font-mono focus:outline-hidden focus:border-amber-500"
                    />
                  </div>
                )}
              </div>
            )}
          <div className="space-y-1 font-mono text-xs pt-1 border-t border-black/[0.06]">
            <div className="flex justify-between text-neutral-500 text-[11px]">
              <span className="font-sans">Items total (incl. GST):</span>
              <span>₹{formatAmount(merchandiseGrossBeforeDiscount)}</span>
            </div>
            {deliveryCharge.gross > 0 && <div className="flex justify-between text-neutral-500 text-[11px]"><span className="font-sans">{settings.delivery_charge_label || "Delivery Charge"}:</span><span>+₹{formatAmount(deliveryCharge.gross)}</span></div>}
            {customCharge.gross > 0 && <div className="flex justify-between text-neutral-500 text-[11px]"><span className="font-sans">{settings.custom_charge_label || "Service Charge"}:</span><span>+₹{formatAmount(customCharge.gross)}</span></div>}

            {effectiveBillDiscount > 0 && (
              <div className="flex justify-between text-emerald-600 text-[11px] font-medium">
                <span className="font-sans">Discount ({resolvedBillDiscount.percent.toFixed(2)}%):</span>
                <span>-₹{formatAmount(effectiveBillDiscount)}</span>
              </div>
            )}

            <div className="flex justify-between text-neutral-500 text-[10px]">
              <span className="font-sans">Taxable value after discount:</span>
              <span>₹{formatAmount(subtotalTaxable)}</span>
            </div>

            {!isInterstate ? (
              <>
                <div className="flex justify-between text-neutral-600 text-[11px]">
                  <span className="font-sans">CGST (50%):</span>
                  <span>+₹{formatAmount(totalCgst)}</span>
                </div>
                <div className="flex justify-between text-neutral-600 text-[11px]">
                  <span className="font-sans">SGST (50%):</span>
                  <span>+₹{formatAmount(totalSgst)}</span>
                </div>
              </>
            ) : (
              <div className="flex justify-between text-neutral-600 text-[11px]">
                <span className="font-sans">Integrated IGST:</span>
                <span>+₹{formatAmount(totalIgst)}</span>
              </div>
            )}

            {Math.abs(roundOff) >= 0.005 && (
              <div className="flex justify-between text-neutral-400 text-[10px]">
                <span className="font-sans">Round Off:</span>
                <span>{roundOff > 0 ? `+₹${formatAmount(roundOff)}` : `-₹${formatAmount(Math.abs(roundOff))}`}</span>
              </div>
            )}

            {reportableRcmTax > 0 && (
              <div className="flex justify-between text-amber-700 text-[11px] font-semibold">
                <span className="font-sans">RCM Tax (Self-Assessed, excluded from vendor):</span>
                <span>-₹{formatAmount(reportableRcmTax)}</span>
              </div>
            )}

            {prevAddedForSummary > 0 && (
              <div className="flex justify-between text-amber-700 text-[11px] font-semibold">
                <span className="font-sans">Previous Udhaar Included:</span>
                <span>+₹{formatAmount(prevAddedForSummary)}</span>
              </div>
            )}

            {advAppliedForSummary > 0 && (
              <div className="flex justify-between text-emerald-700 text-[11px] font-semibold">
                <span className="font-sans">Advance Credit Applied:</span>
                <span>-₹{formatAmount(advAppliedForSummary)}</span>
              </div>
            )}

            <div className="flex justify-between text-base font-black text-black pt-1 border-t border-black/[0.08]">
              <span className="font-sans">{gstBillMode === "PURCHASE" ? "Vendor Payable:" : "Grand Total:"}</span>
              <span>₹{formatAmount(combinedPayableTotal)}</span>
            </div>

            {/* Indian Words Preview */}
            <div className="text-[10px] font-sans text-neutral-400 pt-0.5 italic truncate">
              {amountToIndianWords(combinedPayableTotal)}
            </div>
          </div>
          </div>
        </div>

          {/* Pinned Checkout Button */}
          <div className="p-3 pt-2 bg-white border-t border-black/[0.05] shrink-0">
            <button
              onClick={handleCheckout}
              disabled={
                isSubmitting ||
                cart.length === 0 ||
                (paymentType === "SPLIT" && !splitValidation.isValid)
              }
              className={`w-full py-3 rounded-xl text-white text-xs font-bold shadow-md transition apple-press cursor-pointer flex items-center justify-center gap-2 disabled:opacity-50 ${
                licenseStatus?.is_expired
                  ? "bg-rose-600 hover:bg-rose-700"
                  : "bg-[#132340] hover:bg-[#1B3159]"
              }`}
            >
              {licenseStatus?.is_expired ? (
                <>
                  <Lock className="w-4 h-4" />
                  <span>Trial Expired — Commercial License Required (₹{formatAmount(payableGrandTotal)})</span>
                </>
              ) : (
                <>
                  <CheckCircle2 className="w-4 h-4" />
                  <span>
                    {isSubmitting
                      ? "Generating GST Tax Invoice..."
                      : `Generate GST Bill (₹${formatAmount(combinedPayableTotal)})`}
                  </span>
                </>
              )}
            </button>
          </div>
        </div>
      </div>

      {/* Quick Add Product Modal (0 opening stock in Inward mode) */}
      {showQuickAddModal && (
        <div className="fixed inset-0 z-50 bg-black/20 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-md border border-black/[0.08] p-5 space-y-3 text-xs text-black">
            <div className="flex justify-between items-center border-b border-black/[0.06] pb-3">
              <h3 className="text-sm font-bold">{gstBillMode === "PURCHASE" ? "Add New Inward Product" : "Add Product"}</h3>
              <button type="button" onClick={() => setShowQuickAddModal(false)} className="p-1 text-neutral-400 hover:text-black cursor-pointer">
                <X className="w-4 h-4" />
              </button>
            </div>
            <form
              className="space-y-3"
              onSubmit={async (e) => {
                e.preventDefault();
                if (!quickProduct.name.trim() || !quickProduct.sale_price || isQuickAdding) return;
                setIsQuickAdding(true);
                try {
                  const created = await api.quickCreateProduct({
                    name: quickProduct.name.trim(),
                    brand: quickProduct.brand.trim() || null,
                    size: quickProduct.size.trim() || null,
                    category: quickProduct.category.trim() || "General",
                    sale_price: parseFloat(quickProduct.sale_price) || 0,
                    purchase_price: quickProduct.purchase_price ? parseFloat(quickProduct.purchase_price) : null,
                    tax_rate: (() => {
                      const parsed = parseFloat(quickProduct.tax_rate);
                      return Number.isFinite(parsed) && parsed >= 0 ? Math.min(100, parsed) : 18;
                    })(),
                    stock_quantity: Math.max(0, parseFloat(quickProduct.stock_quantity) || 0),
                    unit: quickProduct.unit.trim() || "pcs",
                  });
                  addToCart(created);
                  if (quickProduct.hsn_code.trim()) {
                    setCart((prev) => prev.map((ci) => ci.item_id === created.id ? { ...ci, hsn_code: quickProduct.hsn_code.trim() } : ci));
                  }
                  onRefreshData();
                  setShowQuickAddModal(false);
                  setQuickProduct({ name: "", brand: "", size: "", category: "General", hsn_code: "", purchase_price: "", sale_price: "", tax_rate: "18", stock_quantity: "0", unit: "pcs" });
                } catch (err) {
                  alert({ title: "Product Creation Failed", message: String(err), type: "error" });
                } finally {
                  setIsQuickAdding(false);
                }
              }}
            >
              <label className="block font-semibold">Product Name *<input required className="mt-1 w-full rounded-lg border border-black/15 px-3 py-2" value={quickProduct.name} onChange={(e) => setQuickProduct({ ...quickProduct, name: e.target.value })} /></label>
              <div className="grid grid-cols-3 gap-2">
                <label className="block">Brand<input className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5" value={quickProduct.brand} onChange={(e) => setQuickProduct({ ...quickProduct, brand: e.target.value })} /></label>
                <label className="block">Size (e.g. 1&quot;)<input className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5" value={quickProduct.size} onChange={(e) => setQuickProduct({ ...quickProduct, size: e.target.value })} /></label>
                <label className="block">Category<input className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5" value={quickProduct.category} onChange={(e) => setQuickProduct({ ...quickProduct, category: e.target.value })} /></label>
              </div>
              <div className="grid grid-cols-3 gap-2">
                <label className="block">Base Cost ₹<input type="number" step="0.01" className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5 font-mono" value={quickProduct.purchase_price} onChange={(e) => setQuickProduct({ ...quickProduct, purchase_price: e.target.value })} /></label>
                <label className="block font-semibold">Sale Price ₹ *<input required type="number" step="0.01" className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5 font-mono" value={quickProduct.sale_price} onChange={(e) => setQuickProduct({ ...quickProduct, sale_price: e.target.value })} /></label>
                <label className="block">GST %<input type="number" step="any" className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5 font-mono" value={quickProduct.tax_rate} onChange={(e) => setQuickProduct({ ...quickProduct, tax_rate: e.target.value })} /></label>
              </div>
              <div className="grid grid-cols-3 gap-2">
                <label className="block">HSN / SAC<input className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5 font-mono" value={quickProduct.hsn_code} onChange={(e) => setQuickProduct({ ...quickProduct, hsn_code: e.target.value })} /></label>
                <label className="block">Unit<input className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5" value={quickProduct.unit} onChange={(e) => setQuickProduct({ ...quickProduct, unit: e.target.value })} /></label>
                <label className="block">Opening Stock<input type="number" step="any" className="mt-1 w-full rounded-lg border border-black/15 px-2.5 py-1.5 font-mono" value={quickProduct.stock_quantity} onChange={(e) => setQuickProduct({ ...quickProduct, stock_quantity: e.target.value })} /></label>
              </div>
              <div className="flex justify-end gap-2 pt-2">
                <button type="button" onClick={() => setShowQuickAddModal(false)} className="px-4 py-2 rounded-xl border border-black/10 font-semibold cursor-pointer">Cancel</button>
                <button type="submit" disabled={isQuickAdding} className="px-4 py-2 rounded-xl bg-[#132340] text-white font-semibold cursor-pointer disabled:opacity-50">
                  {isQuickAdding ? "Adding..." : "Create & Add"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Quick Add Supplier / Customer Modal */}
      {showAddPartyModal && (
        <div className="fixed inset-0 z-50 bg-black/20 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-md border border-black/[0.08] p-5 space-y-3 text-xs text-black">
            <div className="flex justify-between items-center border-b border-black/[0.06] pb-3">
              <h3 className="text-sm font-bold">{gstBillMode === "PURCHASE" ? "Add Supplier (Vendor)" : "Add Customer"}</h3>
              <button type="button" onClick={() => setShowAddPartyModal(false)} className="p-1 text-neutral-400 hover:text-black cursor-pointer">
                <X className="w-4 h-4" />
              </button>
            </div>
            <form
              className="space-y-3"
              onSubmit={async (e) => {
                e.preventDefault();
                if (!newPartyForm.name.trim() || isSavingParty) return;
                setIsSavingParty(true);
                try {
                  const created = await api.saveParty({
                    id: "",
                    party_type: gstBillMode === "PURCHASE" ? "VENDOR" : "CUSTOMER",
                    name: newPartyForm.name.trim(),
                    phone: newPartyForm.phone.trim(),
                    email: "",
                    address: newPartyForm.address.trim(),
                    tax_number: newPartyForm.tax_number.trim().toUpperCase(),
                    opening_balance: 0,
                    current_balance: 0,
                    created_at: "",
                  });
                  onRefreshData();
                  setSelectedPartyId(created.id);
                  if (created.tax_number) setCustomerGstin(created.tax_number);
                  setShowAddPartyModal(false);
                  setNewPartyForm({ name: "", phone: "", tax_number: "", address: "" });
                } catch (err) {
                  alert({ title: "Save Party Failed", message: String(err), type: "error" });
                } finally {
                  setIsSavingParty(false);
                }
              }}
            >
              <label className="block font-semibold">Name *<input required className="mt-1 w-full rounded-lg border border-black/15 px-3 py-2" value={newPartyForm.name} onChange={(e) => setNewPartyForm({ ...newPartyForm, name: e.target.value })} /></label>
              <label className="block">Phone<input className="mt-1 w-full rounded-lg border border-black/15 px-3 py-2 font-mono" value={newPartyForm.phone} onChange={(e) => setNewPartyForm({ ...newPartyForm, phone: e.target.value })} /></label>
              <label className="block">GSTIN<input className="mt-1 w-full rounded-lg border border-black/15 px-3 py-2 font-mono" value={newPartyForm.tax_number} onChange={(e) => setNewPartyForm({ ...newPartyForm, tax_number: e.target.value.toUpperCase() })} /></label>
              <label className="block">Address<textarea rows={2} className="mt-1 w-full rounded-lg border border-black/15 px-3 py-2" value={newPartyForm.address} onChange={(e) => setNewPartyForm({ ...newPartyForm, address: e.target.value })} /></label>
              <div className="flex justify-end gap-2 pt-2">
                <button type="button" onClick={() => setShowAddPartyModal(false)} className="px-4 py-2 rounded-xl border border-black/10 font-semibold cursor-pointer">Cancel</button>
                <button type="submit" disabled={isSavingParty} className="px-4 py-2 rounded-xl bg-[#132340] text-white font-semibold cursor-pointer disabled:opacity-50">
                  {isSavingParty ? "Saving..." : "Save Party"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Price & Stock Update Confirmation Dialog (Inward) */}
      {inwardPreview && pendingInwardPayload && (
        <PriceChangeDialog
          preview={inwardPreview}
          items={items}
          busy={isSubmitting}
          onCancel={() => {
            setInwardPreview(null);
            setPendingInwardPayload(null);
          }}
          onConfirm={async () => {
            if (submitLockRef.current) return;
            submitLockRef.current = true;
            setIsSubmitting(true);
            try {
              const saved = await api.commitInvoiceMutation({
                ...pendingInwardPayload,
                expected_inventory: inwardPreview.changes.map((c) => ({
                  item_id: c.item_id,
                  stock_before: c.stock_before,
                  cost_before_paise: c.cost_before_paise,
                  sale_before_paise: c.sale_before_paise,
                })),
              });
              const gstRes = await gstApi.getGstInvoice(saved.invoice.id);
              checkoutOpKeyRef.current = null;
              checkoutFingerprintRef.current = "";
              setInwardPreview(null);
              setPendingInwardPayload(null);
              if (settings.preview_after_sale !== false) setCompletedInvoice(gstRes);
              clearCart();
              onInvoiceCreated();
              onRefreshData();
              toast({ message: `GST Purchase Bill #${gstRes.invoice.invoice_number} recorded successfully`, type: "success" });
            } catch (err) {
              alert({ title: "Purchase Inward Failed", message: String(err), type: "error" });
            } finally {
              submitLockRef.current = false;
              setIsSubmitting(false);
            }
          }}
        />
      )}

      {/* Completed Rule 46 Tax Invoice Modal */}
      {completedInvoice && (
        <GSTTaxInvoiceModal
          completeInvoice={completedInvoice}
          settings={settings}
          gstSettings={gstSettings}
          onClose={() => setCompletedInvoice(null)}
        />
      )}
    </div>
  );
};
