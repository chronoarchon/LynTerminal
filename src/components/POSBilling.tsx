import { formatQuantity } from "../utils/billDisplay";
import { QuantityInput } from "./common/QuantityInput";
import React, { useState, useEffect, useRef, useMemo } from "react";
import {
  Search,
  Barcode,
  Plus,
  Minus,
  Trash2,
  CheckCircle2,
  CreditCard,
  Smartphone,
  ChevronDown,
  X,
  ShoppingCart,
  Boxes,
  UserPlus,
  Building,
  Users,
  AlertCircle,
  Lock,
  ExternalLink,
  Pause,
  Clock,
} from "lucide-react";
import type { Item, Party, Settings, InvoicePayload, InvoiceDetail, LicenseStatus, BankAccount, Invoice } from "../types";
import type { InvoiceMutation, LedgerInvoice, MutationPreview, ScheduleInput } from "../types/ledger";
import { api } from "../services/api";
import { invoiceReceiptPayload } from "../utils/escpos";
import { getLocalDateString, getLocalDateOffset } from "../utils/date";
import { InvoiceDocModal } from "./InvoiceDocModal";
import { PriceChangeDialog } from "./billing/PriceChangeDialog";
import { PreviousBalanceBar } from "./billing/PreviousBalanceBar";
import { DateField, ScheduleFields } from "./billing/Fields";
import { accountBalance, calculateLines, paise } from "../utils/ledger";
import { useAppleDialog } from "./common/AppleDialog";
import { formatAmount, useCurrency, getDefaultCurrencyDecimals } from "../context/CurrencyContext";
import { CurrencyIcon } from "./common/CurrencyIcon";
import { ResultsPagination, useResultsPage } from "./common/ResultsPagination";
import {
  useBarcodeScanner,
  findItemByBarcodeOrSku,
  playScanFeedbackTone,
} from "../hooks/useBarcodeScanner";
import {
  calculateCounterSplit,
  createInitialSplit,
  formatSplitPaymentDescription,
  roundCurrency,
  validateSplitTender,
} from "../utils/splitTender";
import { openExternalUrl } from "../utils/openExternal";
import { calculateInclusivePosSummary, effectivePosTaxRate } from "../utils/posMath";
import { resolveBillDiscount, type BillDiscountMode } from "../utils/billDiscount";
import { calculateChargeAmounts } from "../utils/chargeMath";
import {
  loadHeldBills,
  saveHeldBill,
  removeHeldBill,
  type HeldBillDraft,
} from "../utils/heldBills";

interface POSBillingProps {
  settings: Settings;
  items: Item[];
  parties: Party[];
  invoices?: Invoice[];
  licenseStatus?: LicenseStatus | null;
  isActive?: boolean;
  duplicateDraft?: { seq: number; invoice: LedgerInvoice } | null;
  onInvoiceCreated: () => void;
  onRefreshData: () => void;
  onOpenLicenseModal?: () => void;
}


interface CartItem {
  item_id: string;
  item_name: string;
  sku: string;
  quantity: number;
  unit: string;
  unit_price: number;
  discount_percent: number;
  tax_rate: number;
  sale_price?: number;
}

export const POSBilling: React.FC<POSBillingProps> = ({
  settings,
  items,
  parties,
  invoices = [],
  licenseStatus,
  isActive = true,
  duplicateDraft = null,
  onInvoiceCreated,
  onRefreshData,
  onOpenLicenseModal,
}) => {
  const { currencySymbol, currencyCode, formatCurrency } = useCurrency();
  const decimals = getDefaultCurrencyDecimals(currencyCode);
  const currency = currencySymbol || settings.currency_symbol || "$";
  const [bankAccounts, setBankAccounts] = useState<BankAccount[]>([]);
  const [selectedBankId, setSelectedBankId] = useState<string>("");
  const [searchTerm, setSearchTerm] = useState("");
  const [selectedCategory, setSelectedCategory] = useState("All");
  const [cart, setCart] = useState<CartItem[]>([]);

  // Bill Mode: SALE, QUOTATION, PURCHASE
  const [billMode, setBillMode] = useState<"SALE" | "QUOTATION" | "PURCHASE">("SALE");

  const [selectedPartyId, setSelectedPartyId] = useState<string>("");
  const [customCustomerName, setCustomCustomerName] = useState("");

  // Payment methods: CASH, CARD, CUSTOM_1, CUSTOM_2, CREDIT
  const [paymentMethod, setPaymentMethod] = useState<"CASH" | "CARD" | "CUSTOM_1" | "CUSTOM_2" | "CREDIT">("CASH");
  const [isHalfCredit, setIsHalfCredit] = useState(false);
  const [creditPaidAmount, setCreditPaidAmount] = useState<string>("");
  const [creditPaidMethod, setCreditPaidMethod] = useState<string>("CASH");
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
  const [referenceNumber, setReferenceNumber] = useState("");
  const [tenderedAmount, setTenderedAmount] = useState<string>("");
  const cashInputRef = useRef<HTMLInputElement>(null);
  const [discountAmount, setDiscountAmount] = useState<number>(0);
  const [discountMode, setDiscountMode] = useState<BillDiscountMode>("AMOUNT");
  const [deliveryChargeAmount, setDeliveryChargeAmount] = useState(0);
  const [customChargeAmount, setCustomChargeAmount] = useState(0);
  const [showDeliveryChargeInput, setShowDeliveryChargeInput] = useState(false);
  const [showCustomChargeInput, setShowCustomChargeInput] = useState(false);
  const [notes, setNotes] = useState("");
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [heldBills, setHeldBills] = useState<HeldBillDraft[]>(() => loadHeldBills("pos"));
  const [showHeldMenu, setShowHeldMenu] = useState(false);

  // Optional preview modal
  const [previewAfterSale, setPreviewAfterSale] = useState<boolean>(() => {
    return settings.preview_after_sale || localStorage.getItem("lynterminal_pos_preview") === "true" || localStorage.getItem("lyndesk_pos_preview") === "true";
  });
  const [completedInvoice, setCompletedInvoice] = useState<InvoiceDetail | null>(null);
  const [successToast, setSuccessToast] = useState<{
    number: string;
    total: number;
    detail: InvoiceDetail;
  } | null>(null);

  // Mobile Active View: 'catalog' | 'cart'
  const [mobileView, setMobileView] = useState<"catalog" | "cart">("catalog");

  // Quick Add Product Modal State
  const [showQuickAddModal, setShowQuickAddModal] = useState(false);
  const [quickProduct, setQuickProduct] = useState({
    name: "",
    barcode: "",
    size: "",
    brand: "",
    category: "General",
    sale_price: "",
    purchase_price: "",
    tax_rate: "",
    stock_quantity: "0",
    unit: "pcs",
  });
  const [isQuickAdding, setIsQuickAdding] = useState(false);

  // Split Payment
  const [isSplitPayment, setIsSplitPayment] = useState(false);
  const [splitCash, setSplitCash] = useState<string>("");
  const [splitCard, setSplitCard] = useState<string>("");

  const [isCustomerMenuOpen, setIsCustomerMenuOpen] = useState(false);
  const customerMenuRef = useRef<HTMLDivElement>(null);
  const [showAddCustomerModal, setShowAddCustomerModal] = useState(false);
  const [newCustomerForm, setNewCustomerForm] = useState({
    name: "",
    phone: "",
    email: "",
    address: "",
  });
  const [isSavingCustomer, setIsSavingCustomer] = useState(false);
  const { alert: appleAlert, confirm: appleConfirm, toast: appleToast } = useAppleDialog();
  const barcodeInputRef = useRef<HTMLInputElement>(null);
  const checkoutOpKeyRef = useRef<string | null>(null);
  const checkoutFingerprintRef = useRef<string>("");
  const submitLockRef = useRef<boolean>(false);

  useEffect(() => {
    if (!isActive) return;
    barcodeInputRef.current?.focus();
    api.listBankAccounts().then((banks) => {
      setBankAccounts(banks);
      if (banks.length > 0) {
        const primary = banks.find((b) => b.is_primary) || banks[0];
        setSelectedBankId((prev) => banks.some((b) => b.id === prev) ? prev : primary.id);
      }
    }).catch(() => {});
  }, [isActive]);

  useEffect(() => {
    const handleOutsideClick = (e: MouseEvent) => {
      if (customerMenuRef.current && !customerMenuRef.current.contains(e.target as Node)) {
        setIsCustomerMenuOpen(false);
      }
    };
    if (isCustomerMenuOpen) {
      document.addEventListener("mousedown", handleOutsideClick);
    }
    return () => {
      document.removeEventListener("mousedown", handleOutsideClick);
    };
  }, [isCustomerMenuOpen]);

  useEffect(() => {
    if (!duplicateDraft) return;
    const inv = duplicateDraft.invoice.invoice;
    const mode = inv.invoice_type === "PURCHASE" ? "PURCHASE" : "SALE";
    setBillMode(mode);
    setSelectedPartyId(inv.party_id || "");
    setCustomCustomerName(inv.party_id ? "" : inv.party_name || "");
    setNotes(inv.notes || "");
    setIncludePreviousBalance(false);
    setApplyAdvanceCredit(false);
    setCart(
      duplicateDraft.invoice.items
        .filter((it) => !it.is_additional_charge && it.item_id)
        .map((it) => ({
          item_id: it.item_id as string,
          item_name: it.item_name,
          sku: items.find((c) => c.id === it.item_id)?.sku || "",
          quantity: it.quantity,
          unit: it.unit,
          unit_price: it.unit_price,
          discount_percent: it.discount_percent || 0,
          tax_rate: it.tax_rate || 0,
        }))
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [duplicateDraft?.seq]);

  const handleTogglePreview = (val: boolean) => {
    setPreviewAfterSale(val);
    localStorage.setItem("lynterminal_pos_preview", val ? "true" : "false");
  };

  const categories = useMemo(() => {
    return ["All", ...Array.from(new Set(items.map((i) => i.category))).filter(Boolean)];
  }, [items]);

  const filteredItems = useMemo(() => {
    const term = searchTerm.toLowerCase().trim();
    return items.filter((item) => {
      const matchesCategory = selectedCategory === "All" || item.category === selectedCategory;
      if (!matchesCategory) return false;
      if (!term) return true;
      return (
        item.name.toLowerCase().includes(term) ||
        item.sku.toLowerCase().includes(term) ||
        item.barcode.toLowerCase().includes(term) ||
        (item.brand && item.brand.toLowerCase().includes(term)) ||
        (item.size && item.size.toLowerCase().includes(term))
      );
    });
  }, [items, searchTerm, selectedCategory]);

  const { visibleItems, pagination } = useResultsPage(filteredItems, JSON.stringify([searchTerm, selectedCategory]));

  const processScannedCode = (rawCode: string) => {
    const query = rawCode.trim();
    if (!query) return;

    const exactMatch = findItemByBarcodeOrSku(items, query);
    if (exactMatch) {
      addToCart(exactMatch);
      playScanFeedbackTone(true);
      setSearchTerm("");
    } else {
      playScanFeedbackTone(false);
      setQuickProduct((prev) => ({ ...prev, name: "", barcode: query }));
      setShowQuickAddModal(true);
    }
  };

  useBarcodeScanner({
    enabled: isActive && !showQuickAddModal && !showAddCustomerModal && !completedInvoice,
    onScan: processScannedCode,
  });

  const handleBarcodeSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    processScannedCode(searchTerm);
  };

  const switchBillMode = (nextMode: "SALE" | "QUOTATION" | "PURCHASE") => {
    setBillMode(nextMode);
    setSelectedPartyId("");
    setCustomCustomerName("");
    setIncludePreviousBalance(false);
    setApplyAdvanceCredit(false);
    setSupplierBillNo("");
    const nextIsPurchase = nextMode === "PURCHASE";
    setCart((prev) =>
      prev.map((ci) => {
        const catalogItem = items.find((it) => it.id === ci.item_id);
        if (!catalogItem) {
          return ci;
        }
        return {
          ...ci,
          unit_price: nextIsPurchase ? catalogItem.purchase_price : catalogItem.sale_price,
          tax_rate: nextIsPurchase
            ? (settings.tax_preset === "NO_TAX" ? 0 : (catalogItem.tax_rate ?? settings.default_tax_rate ?? 0))
            : (catalogItem.tax_rate ?? settings.default_tax_rate),
          sale_price: nextIsPurchase ? catalogItem.sale_price : undefined,
        };
      })
    );
  };

  const addToCart = (item: Item) => {
    const isPurchase = billMode === "PURCHASE";
    const unitPrice = isPurchase ? item.purchase_price : item.sale_price;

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
          item_name: item.name + (item.size ? ` (${item.size})` : ""),
          sku: item.sku,
          quantity: 1,
          unit: item.unit,
          unit_price: unitPrice,
          discount_percent: 0,
          tax_rate: isPurchase
            ? (settings.tax_preset === "NO_TAX" ? 0 : (item.tax_rate ?? settings.default_tax_rate ?? 0))
            : (item.tax_rate ?? settings.default_tax_rate),
          sale_price: isPurchase ? item.sale_price : undefined,
        },
      ];
    });
  };

  const updateItemPrice = (itemId: string, newPrice: number) => {
    setCart((prev) =>
      prev.map((ci) =>
        ci.item_id === itemId ? { ...ci, unit_price: Math.max(0, newPrice) } : ci
      )
    );
  };

  const updateQuantity = (itemId: string, delta: number) => {
    setCart((prev) =>
      prev
        .map((ci) => {
          if (ci.item_id === itemId) {
            const newQty = Math.round((ci.quantity + delta) * 1000) / 1000;
            return newQty > 0 ? { ...ci, quantity: newQty } : null;
          }
          return ci;
        })
        .filter(Boolean) as CartItem[]
    );
  };

  const removeFromCart = (itemId: string) => {
    setCart((prev) => prev.filter((ci) => ci.item_id !== itemId));
  };

  const clearCart = () => {
    setCart([]);
    setDiscountAmount(0);
    setDeliveryChargeAmount(0);
    setCustomChargeAmount(0);
    setShowDeliveryChargeInput(false);
    setShowCustomChargeInput(false);
    setTenderedAmount("");
    setReferenceNumber("");
    setSupplierBillNo("");
    setIncludePreviousBalance(false);
    setApplyAdvanceCredit(false);
    setNotes("");
    setSelectedPartyId("");
    setCustomCustomerName("");
    setIsSplitPayment(false);
    setSplitCash("");
    setSplitCard("");
    setPaymentMethod("CASH");
    setIsHalfCredit(false);
    setCreditPaidAmount("");
    setCreditPaidMethod("CASH");
  };

  // Tax calculations (per-item tax_rate aware, purchase-safe, no double-discount)
  const isTaxInclusive = settings.tax_mode === "INCLUSIVE";
  const noTaxMode = settings.tax_preset === "NO_TAX";
  const standardTaxRate = effectivePosTaxRate(settings.tax_preset, null, settings.default_tax_rate);
  const effectiveItemTaxRate = (rate?: number | null) => effectivePosTaxRate(settings.tax_preset, rate, standardTaxRate);
  const deliveryTaxRate = noTaxMode ? 0 : (settings.delivery_charge_tax_rate ?? 0);
  const serviceTaxRate = noTaxMode ? 0 : (settings.custom_charge_tax_rate ?? 0);
  const isInclusiveSale = isTaxInclusive && billMode !== "PURCHASE";
  const itemRawSubtotal = cart.reduce((sum, item) => {
    return sum + roundCurrency(item.unit_price * item.quantity * (1 - item.discount_percent / 100), decimals);
  }, 0);

  const deliveryCharge = billMode === "SALE" && settings.enable_delivery_charge
    ? calculateChargeAmounts(deliveryChargeAmount, deliveryTaxRate, isInclusiveSale, decimals)
    : { base: 0, tax: 0, gross: 0 };
  const customCharge = billMode === "SALE" && settings.enable_custom_charge
    ? calculateChargeAmounts(customChargeAmount, serviceTaxRate, isInclusiveSale, decimals)
    : { base: 0, tax: 0, gross: 0 };
  const chargeGross = deliveryCharge.gross + customCharge.gross;
  const chargeBase = deliveryCharge.base + customCharge.base;
  const chargeTax = isInclusiveSale ? deliveryCharge.tax + customCharge.tax
    : deliveryCharge.base * deliveryTaxRate / 100 + customCharge.base * serviceTaxRate / 100;
  const itemTaxBeforeDiscount = billMode === "PURCHASE" || isInclusiveSale
    ? 0
    : cart.reduce((sum, item) => {
        const line = roundCurrency(item.unit_price * item.quantity * (1 - item.discount_percent / 100), decimals);
        const rate = effectiveItemTaxRate(item.tax_rate);
        return sum + (line * rate) / 100;
      }, 0);
  const inclusiveItemSummary = isInclusiveSale
    ? calculateInclusivePosSummary(cart.map((item) => ({ ...item, tax_rate: effectiveItemTaxRate(item.tax_rate) })), 0, standardTaxRate, decimals)
    : null;
  const rawSubtotal = billMode === "PURCHASE"
    ? itemRawSubtotal
    : (isInclusiveSale ? (inclusiveItemSummary?.subtotal ?? 0) : itemRawSubtotal) + chargeBase;
  const merchandiseGrossBeforeDiscount = billMode === "PURCHASE"
    ? itemRawSubtotal
    : isInclusiveSale ? itemRawSubtotal : itemRawSubtotal + itemTaxBeforeDiscount;
  const grossBeforeDiscount = billMode === "PURCHASE"
    ? itemRawSubtotal
    : merchandiseGrossBeforeDiscount + chargeGross;
  const resolvedDiscount = resolveBillDiscount(
    billMode === "PURCHASE" ? rawSubtotal : grossBeforeDiscount,
    discountAmount,
    discountMode,
    decimals,
  );
  const grossDiscount = resolvedDiscount.amount;
  const discountFactor = grossBeforeDiscount > 0
    ? (grossBeforeDiscount - grossDiscount) / grossBeforeDiscount
    : 1;

  let taxAmount = 0;
  let totalAmount = 0;
  let displaySubtotal = 0;
  let effectiveDiscount = 0;

  if (billMode === "PURCHASE") {
    displaySubtotal = roundCurrency(rawSubtotal, decimals);
    effectiveDiscount = grossDiscount;
    const purchaseLines = calculateLines(
      cart.map((ci) => ({
        item_id: ci.item_id,
        item_name: ci.item_name,
        unit: ci.unit,
        quantity: ci.quantity,
        unit_price: ci.unit_price,
        discount_percent: ci.discount_percent,
        tax_rate: settings.tax_preset === "NO_TAX" ? 0 : ci.tax_rate,
      })),
      effectiveDiscount,
      false,
      false
    );
    taxAmount = roundCurrency(purchaseLines.reduce((s, r) => s + r.tax, 0), decimals);
    totalAmount = roundCurrency(purchaseLines.reduce((s, r) => s + r.total, 0), decimals);
  } else if (isTaxInclusive) {
    const chargeLines = [
      settings.enable_delivery_charge && deliveryChargeAmount > 0 ? { unit_price: deliveryChargeAmount, quantity: 1, discount_percent: 0, tax_rate: deliveryTaxRate } : null,
      settings.enable_custom_charge && customChargeAmount > 0 ? { unit_price: customChargeAmount, quantity: 1, discount_percent: 0, tax_rate: serviceTaxRate } : null,
    ].filter((line): line is NonNullable<typeof line> => line !== null);
    const summary = calculateInclusivePosSummary([...cart.map((item) => ({ ...item, tax_rate: effectiveItemTaxRate(item.tax_rate) })), ...chargeLines], grossDiscount, standardTaxRate, decimals);
    displaySubtotal = summary.subtotal;
    effectiveDiscount = summary.discount;
    taxAmount = summary.tax;
    totalAmount = summary.total;
  } else {
    displaySubtotal = roundCurrency(rawSubtotal, decimals);
    effectiveDiscount = roundCurrency(rawSubtotal * (1 - discountFactor), decimals);
    totalAmount = roundCurrency(Math.max(0, (rawSubtotal + itemTaxBeforeDiscount + chargeTax) * discountFactor), decimals);
    taxAmount = roundCurrency(totalAmount - (displaySubtotal - effectiveDiscount), decimals);
  }

  const partyBalLive = accountBalance(parties.find((p) => p.id === selectedPartyId), invoices);
  const prevAddedLive = billMode === "SALE" && includePreviousBalance ? partyBalLive.previous : 0;
  const advAppliedLive = billMode === "SALE" && applyAdvanceCredit ? Math.min(roundCurrency(totalAmount, decimals), partyBalLive.advance) : 0;
  const collectibleTotal = roundCurrency(Math.max(0, roundCurrency(totalAmount, decimals) + prevAddedLive - advAppliedLive), decimals);

  const tenderedNum = tenderedAmount.trim() === "" ? collectibleTotal : Number(tenderedAmount);
  const changeDue = Math.max(0, (Number.isFinite(tenderedNum) ? tenderedNum : 0) - collectibleTotal);
  const roundedBillTotal = roundCurrency(totalAmount, decimals);
  const splitValidation = useMemo(
    () =>
      validateSplitTender(splitCash, splitCard, collectibleTotal, formatCurrency, decimals),
    [splitCash, splitCard, collectibleTotal, formatCurrency, decimals]
  );

  // Rebalance split amounts automatically whenever collectible total changes
  useEffect(() => {
    if (!isSplitPayment) return;
    if (collectibleTotal <= 0) {
      setSplitCash((0).toFixed(decimals));
      setSplitCard((0).toFixed(decimals));
      return;
    }
    const existingCash = Number(splitCash);
    if (splitCash.trim() !== "" && Number.isFinite(existingCash) && existingCash >= 0) {
      const clampedCash = Math.min(collectibleTotal, roundCurrency(existingCash, decimals));
      const remCard = roundCurrency(collectibleTotal - clampedCash, decimals);
      const nextCash = clampedCash.toFixed(decimals);
      const nextCard = remCard.toFixed(decimals);
      if (nextCash !== splitCash || nextCard !== splitCard) {
        setSplitCash(nextCash);
        setSplitCard(nextCard);
      }
    } else {
      const init = createInitialSplit(collectibleTotal, decimals);
      setSplitCash(init.cash);
      setSplitCard(init.card);
    }
  }, [isSplitPayment, collectibleTotal, decimals]);

  const totalCartCount = cart.reduce((sum, ci) => sum + ci.quantity, 0);

  const handleCreateCustomer = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newCustomerForm.name.trim()) {
      appleToast({ message: "Customer name is required", type: "error" });
      return;
    }
    try {
      setIsSavingCustomer(true);
      const isVendor = billMode === "PURCHASE";
      const created = await api.saveParty({
        id: "",
        name: newCustomerForm.name.trim(),
        party_type: isVendor ? "VENDOR" : "CUSTOMER",
        phone: newCustomerForm.phone.trim(),
        email: newCustomerForm.email.trim(),
        address: newCustomerForm.address.trim(),
        tax_number: "",
        opening_balance: 0,
        current_balance: 0,
        created_at: new Date().toISOString(),
      });
      onRefreshData();
      setSelectedPartyId(created.id);
      setShowAddCustomerModal(false);
      setNewCustomerForm({ name: "", phone: "", email: "", address: "" });
      appleToast({
        message: `${isVendor ? "Supplier" : "Customer"} "${created.name}" saved & selected`,
        type: "success",
      });
    } catch (err) {
      appleAlert({ title: "Failed to Save Contact", message: String(err), type: "error" });
    } finally {
      setIsSavingCustomer(false);
    }
  };

  const handleQuickAddSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!quickProduct.name.trim() || !quickProduct.sale_price) {
      appleAlert({ title: "Required Fields", message: "Please provide product name and sale price", type: "warning" });
      return;
    }
    setIsQuickAdding(true);

    try {
      const parsedStock = parseFloat(quickProduct.stock_quantity);
      const createdItem = await api.quickCreateProduct({
        name: quickProduct.name.trim(),
        barcode: quickProduct.barcode.trim() || null,
        size: quickProduct.size.trim() || null,
        brand: quickProduct.brand.trim() || null,
        sale_price: parseFloat(quickProduct.sale_price) || 0,
        purchase_price: quickProduct.purchase_price ? parseFloat(quickProduct.purchase_price) : null,
        category: quickProduct.category.trim() || "General",
        tax_rate: quickProduct.tax_rate !== "" ? parseFloat(quickProduct.tax_rate) : null,
        stock_quantity: Number.isNaN(parsedStock) ? 0 : Math.max(0, parsedStock),
        unit: quickProduct.unit.trim() || "pcs",
      });

      addToCart(createdItem);
      onRefreshData();
      setShowQuickAddModal(false);
      setQuickProduct({
        name: "",
        barcode: "",
        size: "",
        brand: "",
        category: "General",
        sale_price: "",
        purchase_price: "",
        tax_rate: "",
        stock_quantity: "0",
        unit: "pcs",
      });
      setSearchTerm("");
    } catch (err) {
      appleAlert({ title: "Product Creation Failed", message: String(err), type: "error" });
    } finally {
      setIsQuickAdding(false);
    }
  };

  const handleCheckout = async () => {
    if (submitLockRef.current || cart.length === 0) return;
    const invalidLine = cart.find((line) => !line.item_id || !items.some((item) => item.id === line.item_id) || !Number.isFinite(line.quantity) || line.quantity <= 0 || !Number.isFinite(line.unit_price) || line.unit_price < 0);
    if (invalidLine) {
      appleAlert({ title: "Invalid Cart Item", message: `Check ${invalidLine.item_name}: it is missing from inventory or has an invalid quantity or price.`, type: "warning" });
      return;
    }
    const insufficient = cart.find((line) => {
      if (billMode !== "SALE") return false;
      const item = items.find((it) => it.id === line.item_id);
      if (!item || (item as { track_stock?: boolean }).track_stock === false) return false;
      return item.stock_quantity < line.quantity;
    });
    if (insufficient) {
      appleAlert({ title: "Insufficient Stock", message: `${insufficient.item_name} does not have enough stock for this bill. Refresh inventory or reduce its quantity.`, type: "warning" });
      return;
    }

    if (licenseStatus?.is_expired && !licenseStatus?.is_licensed && licenseStatus?.platform !== "linux") {
      onOpenLicenseModal?.();
      appleAlert({
        title: "7-Day Free Trial Expired",
        message: "Your evaluation trial has ended. Please activate your commercial license to complete checkout and issue new bills.",
        type: "warning",
      });
      return;
    }

    submitLockRef.current = true;
    setIsSubmitting(true);

    try {
      const today = getLocalDateString();
      const selectedParty = parties.find((p) => p.id === selectedPartyId);
      const isPurchase = billMode === "PURCHASE";
      const isQuotation = billMode === "QUOTATION";

      const defaultPartyName = isPurchase
        ? "Supplier Direct Inward"
        : "Walk-in Customer";
      const partyName = selectedParty
        ? selectedParty.name
        : customCustomerName.trim() || defaultPartyName;

      if (isQuotation) {
        const quoteItems = cart.map((ci) => {
          const rawLine = ci.unit_price * ci.quantity * (1 - ci.discount_percent / 100);
          const rate = effectiveItemTaxRate(ci.tax_rate);
          return {
            item_id: ci.item_id,
            item_name: ci.item_name,
            quantity: ci.quantity,
            unit: ci.unit,
            unit_price: ci.unit_price,
            discount_percent: ci.discount_percent,
            tax_rate: rate,
            line_total: roundCurrency(rawLine, decimals),
          };
        });

        await api.createEstimate(
          {
            party_id: selectedPartyId ? selectedPartyId : null,
            party_name: partyName,
            estimate_date: today,
            expiry_date: getLocalDateOffset(-15),
            items: quoteItems,
            notes: notes || "Quotation valid for 15 days.",
          },
          grossDiscount > 0 ? roundCurrency(grossDiscount, decimals) : undefined
        );

        clearCart();
        onInvoiceCreated();
        onRefreshData();
        setMobileView("catalog");
        appleToast({ message: "Quotation / Estimate saved!", type: "success" });
        return;
      }

      const partyBal = accountBalance(selectedParty, invoices);
      const prevAdded = billMode === "SALE" && includePreviousBalance ? partyBal.previous : 0;
      const advApplied = billMode === "SALE" && applyAdvanceCredit ? Math.min(roundCurrency(totalAmount, decimals), partyBal.advance) : 0;
      const combinedCollectible = roundCurrency(Math.max(0, roundCurrency(totalAmount, decimals) + prevAdded - advApplied), decimals);

      const cashTol = decimals === 0 ? 0.001 : 0.01;
      if (paymentMethod === "CASH" && !isSplitPayment && tenderedAmount.trim() !== "") {
        if (!Number.isFinite(tenderedNum) || tenderedNum < combinedCollectible - cashTol) {
          appleAlert({
            title: "Insufficient Cash Tendered",
            message: `Cash tendered (${formatCurrency(Number.isFinite(tenderedNum) ? tenderedNum : 0)}) is less than collectible total (${formatCurrency(combinedCollectible)}). Use Split or Credit for partial payments.`,
            type: "warning",
          });
          setIsSubmitting(false);
          return;
        }
      }

      let effectivePaid = combinedCollectible;
      let paymentMethodDesc = "Cash";

      if (isSplitPayment) {
        if (!splitValidation.isValid) {
          appleAlert({
            title: "Invalid Split Tender",
            message:
              splitValidation.error ||
              `Cash + Card/Wallet must equal ${formatCurrency(collectibleTotal)}.`,
            type: "warning",
          });
          setIsSubmitting(false);
          return;
        }
        paymentMethodDesc = formatSplitPaymentDescription(
          currency,
          splitValidation.cashAmount,
          splitValidation.cardAmount,
          "Card",
          decimals
        );
      } else if (paymentMethod === "CARD") {
        paymentMethodDesc = "Card";
      } else if (paymentMethod === "CUSTOM_1") {
        paymentMethodDesc = settings.custom_payment_1_name?.trim() || "UPI";
      } else if (paymentMethod === "CUSTOM_2") {
        paymentMethodDesc = settings.custom_payment_2_name?.trim() || "Bank Transfer";
      } else if (paymentMethod === "CREDIT") {
        if (!selectedPartyId) {
          setShowAddCustomerModal(true);
          appleAlert({
            title: isPurchase ? "Supplier Selection Required" : "Customer Selection Required",
            message: isPurchase
              ? "Credit purchases require selecting or registering a supplier."
              : "Credit billing requires customer details (name and phone). Please select or register a customer.",
            type: "warning",
          });
          setIsSubmitting(false);
          return;
        }

        if (isHalfCredit) {
          const partial = parseFloat(creditPaidAmount) || 0;
          effectivePaid = Math.min(combinedCollectible, Math.max(0, roundCurrency(partial, decimals)));
          const remCredit = roundCurrency(combinedCollectible - effectivePaid, decimals);
          paymentMethodDesc = `Partial Credit (${currency}${effectivePaid.toFixed(decimals)} ${creditPaidMethod} + ${currency}${remCredit.toFixed(decimals)} Credit)`;
        } else {
          effectivePaid = 0;
          paymentMethodDesc = "Credit";
        }
      }

      const opFingerprint = JSON.stringify([
        billMode,
        selectedPartyId,
        cart.map((c) => [c.item_id, c.quantity, c.unit_price, c.discount_percent, c.tax_rate, c.sale_price]),
        effectivePaid,
        combinedCollectible,
        paymentMethodDesc,
        includePreviousBalance,
        applyAdvanceCredit,
        supplierBillNo,
        discountAmount,
        discountMode,
        inwardDate,
        supplierSchedule,
        deliveryChargeAmount,
        customChargeAmount,
        selectedBankId,
        notes,
        referenceNumber,
      ]);
      if (!checkoutOpKeyRef.current || checkoutFingerprintRef.current !== opFingerprint) {
        checkoutOpKeyRef.current =
          typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
            ? crypto.randomUUID()
            : `op-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
        checkoutFingerprintRef.current = opFingerprint;
      }

      if (isPurchase) {
        const inwardPayload: InvoiceMutation = {
          invoice_type: "PURCHASE",
          party_id: selectedPartyId || null,
          party_name: partyName,
          invoice_date: inwardDate || today,
          due_date: effectivePaid < totalAmount ? supplierSchedule.first_due_date : (inwardDate || today),
          items: cart.map((ci) => ({
            item_id: ci.item_id,
            item_name: ci.item_name,
            unit: ci.unit,
            quantity: ci.quantity,
            unit_price: ci.unit_price,
            discount_percent: ci.discount_percent,
            tax_rate: settings.tax_preset === "NO_TAX" ? 0 : ci.tax_rate,
            sale_price: ci.sale_price,
          })),
          discount_amount: roundCurrency(effectiveDiscount, decimals),
          tax_mode: "EXCLUSIVE",
          tax_preset: settings.tax_preset,
          notes: notes || "Purchase Inward",
          reference: referenceNumber.trim() || null,
          supplier_bill_no: supplierBillNo.trim() || null,
          schedule: selectedPartyId && effectivePaid < totalAmount ? supplierSchedule : undefined,
          paid_amount: effectivePaid,
          payment_method: paymentMethodDesc,
          bank_account_id: selectedBankId || null,
          idempotency_key: checkoutOpKeyRef.current,
        };
        const preview = await api.previewInvoiceMutation(inwardPayload);
        setPendingInwardPayload(inwardPayload);
        setInwardPreview(preview);
        setIsSubmitting(false);
        return;
      }

      if (billMode === "SALE" && (includePreviousBalance || advApplied > 0)) {
        const salePayload: InvoiceMutation = {
          invoice_type: "SALE",
          party_id: selectedPartyId || null,
          party_name: partyName,
          invoice_date: today,
          due_date: today,
          items: [
            ...cart.map((ci) => ({
              item_id: ci.item_id,
              item_name: ci.item_name,
              unit: ci.unit,
              quantity: ci.quantity,
              unit_price: ci.unit_price,
              discount_percent: ci.discount_percent,
              tax_rate: effectiveItemTaxRate(ci.tax_rate),
            })),
            ...(settings.enable_delivery_charge && deliveryChargeAmount > 0 ? [{
              item_id: null,
              item_name: settings.delivery_charge_label || "Delivery Charge",
              unit: "Job",
              quantity: 1,
              unit_price: deliveryChargeAmount,
              discount_percent: 0,
              tax_rate: deliveryTaxRate,
              is_additional_charge: true,
            }] : []),
            ...(settings.enable_custom_charge && customChargeAmount > 0 ? [{
              item_id: null,
              item_name: settings.custom_charge_label || "Service Charge",
              unit: "Job",
              quantity: 1,
              unit_price: customChargeAmount,
              discount_percent: 0,
              tax_rate: serviceTaxRate,
              is_additional_charge: true,
            }] : []),
          ],
          discount_amount: isInclusiveSale
            ? roundCurrency(Math.max(0, displaySubtotal - (totalAmount - taxAmount)), decimals)
            : roundCurrency(effectiveDiscount, decimals),
          round_off: isInclusiveSale
            ? roundCurrency(totalAmount - ((displaySubtotal - Math.max(0, displaySubtotal - (totalAmount - taxAmount))) + taxAmount), decimals)
            : 0,
          tax_mode: settings.tax_mode,
          tax_preset: settings.tax_preset,
          notes: notes || "Counter Sale",
          reference: referenceNumber.trim() || null,
          paid_amount: effectivePaid,
          payment_method: paymentMethodDesc,
          bank_account_id: selectedBankId || null,
          previous_invoice_ids: includePreviousBalance ? partyBal.ids : [],
          opening_due_paise: includePreviousBalance ? partyBal.opening : 0,
          advance_paise: advApplied > 0 ? paise(advApplied) : 0,
          idempotency_key: checkoutOpKeyRef.current,
        };
        const ledgerRes = await api.checkoutWithPreviousBalance(salePayload);
        checkoutOpKeyRef.current = null;
        checkoutFingerprintRef.current = "";
        setSuccessToast({
          number: ledgerRes.invoice.invoice_number,
          total: ledgerRes.invoice.total_amount,
          detail: ledgerRes,
        });
        if (previewAfterSale) setCompletedInvoice(ledgerRes);
        clearCart();
        onInvoiceCreated();
        onRefreshData();
        setMobileView("catalog");
        barcodeInputRef.current?.focus();
        return;
      }

      const payload: InvoicePayload = {
        idempotency_key: checkoutOpKeyRef.current,
        invoice_type: isPurchase ? "PURCHASE" : "SALE",
        party_id: selectedPartyId ? selectedPartyId : null,
        party_name: partyName,
        invoice_date: today,
        due_date: today,
        subtotal: roundCurrency(displaySubtotal, decimals),
        discount_amount: roundCurrency(effectiveDiscount, decimals),
        gross_discount_amount: grossDiscount,
        discount_percent: resolvedDiscount.percent,
        tax_amount: isPurchase && settings.tax_preset === "NO_TAX" ? 0 : roundCurrency(taxAmount, decimals),
        total_amount: roundCurrency(totalAmount, decimals),
        paid_amount: effectivePaid,
        payment_method: paymentMethodDesc,
        bank_account_id: selectedBankId || null,
        notes:
          notes ||
          (paymentMethod === "CREDIT"
            ? isPurchase
              ? "Supplier Credit Purchase"
              : "Customer Credit Bill"
            : isPurchase
            ? "Purchase Inward"
            : "Counter Sale"),
        reference: referenceNumber.trim() || null,
        items: [
          ...cart.map((ci) => {
          const lineTotal = ci.unit_price * ci.quantity * (1 - ci.discount_percent / 100);
          return {
            item_id: ci.item_id,
            item_name: ci.item_name,
            quantity: ci.quantity,
            unit: ci.unit,
            unit_price: ci.unit_price,
            discount_percent: ci.discount_percent,
            tax_rate: isPurchase && settings.tax_preset === "NO_TAX" ? 0 : effectiveItemTaxRate(ci.tax_rate),
            line_total: roundCurrency(lineTotal, decimals),
            is_additional_charge: false,
          };
          }),
          ...(billMode !== "SALE" ? [] : [
            ...(settings.enable_delivery_charge && deliveryChargeAmount > 0 ? [{
              item_id: null,
              item_name: settings.delivery_charge_label || "Delivery Charge",
              quantity: 1,
              unit: "Job",
              unit_price: deliveryChargeAmount,
              discount_percent: 0,
              tax_rate: deliveryTaxRate,
              line_total: isTaxInclusive ? deliveryCharge.gross : deliveryCharge.base,
              is_additional_charge: true,
            }] : []),
            ...(settings.enable_custom_charge && customChargeAmount > 0 ? [{
              item_id: null,
              item_name: settings.custom_charge_label || "Service Charge",
              quantity: 1,
              unit: "Job",
              unit_price: customChargeAmount,
              discount_percent: 0,
              tax_rate: serviceTaxRate,
              line_total: isTaxInclusive ? customCharge.gross : customCharge.base,
              is_additional_charge: true,
            }] : []),
          ]),
        ],
      };

      const invoiceDetail = await api.createInvoice(payload);
      checkoutOpKeyRef.current = null;
      checkoutFingerprintRef.current = "";

      setSuccessToast({
        number: invoiceDetail.invoice.invoice_number,
        total: invoiceDetail.invoice.total_amount,
        detail: invoiceDetail,
      });

      if (previewAfterSale) {
        setCompletedInvoice(invoiceDetail);
      }

      if (settings.auto_print) {
        if (settings.printer_type && settings.printer_type !== "BROWSER_DIALOG") {
          api.printRawEscpos({
            ...invoiceReceiptPayload(invoiceDetail),
            paper_width: settings.paper_width || "80mm",
            open_drawer: settings.open_cash_drawer ?? false,
          }).catch((e) => {
            const msg = String(e);
            if (msg.includes("UNICODE_RECEIPT_REQUIRES_GRAPHIC_PRINT")) {
              setCompletedInvoice(invoiceDetail);
              appleAlert({
                title: "Unicode Receipt — Use Print Preview",
                message:
                  "This receipt has Tamil, Kannada, or Hindi text. Print Preview opened automatically so your printer outputs sharp, accurate characters.",
                type: "info",
              });
            } else {
              setCompletedInvoice(invoiceDetail);
              appleAlert({
                title: `Bill Saved (#${invoiceDetail.invoice.invoice_number}) — Print Failed`,
                message: `${msg}. The bill preview opened so you can retry printing without opening the cash drawer again.`,
                type: "error",
              });
            }
          });
        } else if (!previewAfterSale) {
          setCompletedInvoice(invoiceDetail);
        }
      }

      clearCart();
      onInvoiceCreated();
      setMobileView("catalog");
      barcodeInputRef.current?.focus();
    } catch (err) {
      appleAlert({ title: "Checkout Error", message: String(err), type: "error" });
    } finally {
      submitLockRef.current = false;
      setIsSubmitting(false);
    }
  };

  return (
    <div className="flex flex-col h-full w-full bg-[#F5F5F7] overflow-hidden relative select-none">
      {/* 7-Day Free Trial Expired Warning Banner — Windows & macOS */}
      {licenseStatus?.is_expired && licenseStatus?.platform !== "linux" && (
        <div className="w-full bg-rose-50 border-b border-rose-200 px-4 py-2.5 flex flex-col sm:flex-row items-start sm:items-center justify-between gap-2 z-30 shrink-0">
          <div className="flex items-center gap-2 text-xs text-rose-800 font-medium">
            <AlertCircle className="w-4 h-4 text-rose-600 shrink-0" />
            <span>7-Day Free Trial Expired — Counter billing is locked until activated. Past sales and records remain safe.</span>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <button
              type="button"
              onClick={() =>
                void openExternalUrl(
                  "https://lynterminal.wintershogun.tech/products/lynterminal"
                )
              }
              className="inline-flex items-center gap-1 px-3 py-1 rounded-full bg-white hover:bg-rose-50 text-rose-700 border border-rose-300 text-xs font-semibold shadow-2xs transition apple-press cursor-pointer"
            >
              <span>Buy Commercial License</span>
              <ExternalLink className="w-3 h-3" />
            </button>
            <button
              onClick={onOpenLicenseModal}
              className="px-3 py-1 rounded-full bg-rose-600 hover:bg-rose-700 text-white text-xs font-semibold shadow-2xs transition apple-press cursor-pointer"
            >
              Activate Key
            </button>
          </div>
        </div>
      )}

      <div className="flex-1 flex flex-col lg:flex-row min-h-0 overflow-hidden">

      
      {/* Toast Notification (Sleek Black Aesthetic) */}
      {successToast && (
        <div className="fixed top-16 right-4 sm:right-8 z-50 bg-[#161618] text-white px-4 py-3 rounded-2xl shadow-2xl flex items-center gap-3 border border-white/10 animate-in slide-in-from-top duration-200">
          <div className="w-6 h-6 rounded-full bg-emerald-500/20 text-emerald-400 flex items-center justify-center">
            <CheckCircle2 className="w-4 h-4 stroke-[2.5]" />
          </div>
          <div>
            <div className="text-xs font-semibold text-white">
              {successToast.detail.invoice.invoice_type === "PURCHASE" ? "Purchase Completed" : "Sale Completed"} · {successToast.number}
            </div>
            <div className="text-[11px] text-[#A1A1A6]">
              {formatCurrency(successToast.total)} recorded
            </div>
          </div>
          <button
            onClick={() => setCompletedInvoice(successToast.detail)}
            className="ml-2 px-2.5 py-1 rounded-lg bg-white/10 hover:bg-white/20 text-xs text-white font-medium transition apple-press"
          >
            Receipt
          </button>
          <button
            onClick={() => setSuccessToast(null)}
            className="w-5 h-5 rounded-md text-[#86868B] hover:text-white flex items-center justify-center ml-1"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}

      {/* Mobile Top Segmented Switcher (Products vs Cart) */}
      <div className="lg:hidden flex items-center justify-between p-3 bg-white border-b border-black/[0.07] shrink-0">
        <div className="flex items-center p-0.5 rounded-xl bg-[#F5F5F7] border border-black/[0.06] w-full max-w-xs mx-auto">
          <button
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
            onClick={() => setMobileView("cart")}
            className={`flex-1 py-1.5 rounded-lg text-xs font-medium transition flex items-center justify-center gap-1.5 ${
              mobileView === "cart"
                ? "bg-white text-[#1D1D1F] shadow-xs font-semibold"
                : "text-[#86868B]"
            }`}
          >
            <ShoppingCart className="w-3.5 h-3.5" />
            <span>Ticket ({formatQuantity(totalCartCount)})</span>
            {totalCartCount > 0 && (
              <span className="w-1.5 h-1.5 rounded-full bg-[#132340]" />
            )}
          </button>
        </div>
      </div>

      {/* LEFT COLUMN: Product Catalog & Search */}
      <div
        className={`flex-1 flex flex-col bg-white border-r border-black/[0.07] overflow-hidden ${
          mobileView === "cart" ? "hidden lg:flex" : "flex"
        }`}
      >
        {/* Search, Barcode Input & Quick Item */}
        <div className="p-3.5 border-b border-black/[0.06] flex items-center gap-2.5 bg-white shrink-0">
          <form onSubmit={handleBarcodeSubmit} className="relative flex-1">
            <Search className="w-4 h-4 text-[#86868B] absolute left-3.5 top-1/2 -translate-y-1/2" />
            <input
              ref={barcodeInputRef}
              type="text"
              data-barcode-input="true"
              placeholder="Search product, SKU, or scan barcode [Enter]..."
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              className="w-full pl-10 pr-10 py-2 rounded-xl bg-[#F5F5F7] border border-black/[0.06] text-xs font-medium text-[#1D1D1F] placeholder:text-[#86868B] focus:outline-none focus:ring-2 focus:ring-black/10 focus:border-black transition"
            />
            <Barcode className="w-4 h-4 text-[#86868B] absolute right-3.5 top-1/2 -translate-y-1/2" />
          </form>

          <button
            type="button"
            onClick={() => {
              setQuickProduct((prev) => ({
                ...prev,
                name: "",
                barcode: searchTerm,
                stock_quantity: "0",
              }));
              setShowQuickAddModal(true);
            }}
            className="px-3 py-2 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-semibold flex items-center gap-1.5 shadow-2xs shrink-0 transition apple-press"
            title="Add uncataloged product immediately"
          >
            <Plus className="w-3.5 h-3.5 stroke-[2.5]" />
            <span>{billMode === "PURCHASE" ? "Add Product" : "Product"}</span>
          </button>
        </div>

        {/* Category Pills */}
        <div className="px-4 py-2 flex items-center gap-1.5 overflow-x-auto border-b border-black/[0.05] bg-[#FBFBFC] shrink-0 no-scrollbar">
          {categories.map((cat) => (
            <button
              key={cat}
              onClick={() => setSelectedCategory(cat)}
              className={`px-3 py-1 rounded-lg text-xs font-medium whitespace-nowrap transition apple-press ${
                selectedCategory === cat
                  ? "bg-[#132340] text-white shadow-2xs font-semibold"
                  : "bg-white text-[#6E6E73] hover:text-[#1D1D1F] border border-black/[0.06]"
              }`}
            >
              {cat}
            </button>
          ))}
        </div>

        <ResultsPagination {...pagination} />

        {/* Items Grid */}
        <div key={pagination.page} className="flex-1 p-3.5 sm:p-4 overflow-y-auto grid grid-cols-2 sm:grid-cols-3 xl:grid-cols-4 gap-2.5 sm:gap-3 content-start pb-20 lg:pb-6">
          {visibleItems.map((item) => {
            const isLowStock = item.stock_quantity <= item.min_stock_alert;
            const inCart = cart.find((ci) => ci.item_id === item.id);

            return (
              <div
                key={item.id}
                onClick={() => addToCart(item)}
                className={`group relative p-3 sm:p-3.5 rounded-2xl border transition-all cursor-pointer flex flex-col justify-between h-[135px] sm:h-[148px] apple-press ${
                  inCart
                    ? "bg-black/[0.04] border-black shadow-xs"
                    : "bg-white hover:bg-[#FBFBFC] border-black/[0.07] hover:border-black/[0.14] shadow-2xs"
                }`}
              >
                <div>
                  <div className="flex items-start justify-between gap-1 mb-1">
                    <span className="font-semibold text-xs text-[#1D1D1F] line-clamp-2 leading-tight">
                      {item.name}
                      {item.size && (
                        <span className="text-[#86868B] font-normal ml-1">({item.size})</span>
                      )}
                    </span>
                    {inCart && (
                      <span className="shrink-0 px-2 py-0.5 rounded-full bg-[#132340] text-white text-[10px] font-bold">
                        {formatQuantity(inCart.quantity)}
                      </span>
                    )}
                  </div>
                  <div className="text-[10px] text-[#86868B] font-mono truncate">
                    {item.sku || "No SKU"}
                  </div>
                </div>

                <div className="flex items-end justify-between pt-1 border-t border-black/[0.04]">
                  <div>
                    <span className="text-[10px] text-[#86868B] block">
                      {billMode === "PURCHASE" ? "Cost" : "Price"}
                    </span>
                    <span className="text-xs sm:text-sm font-bold font-mono text-[#1D1D1F]">
                      {formatCurrency(billMode === "PURCHASE" ? item.purchase_price : item.sale_price)}
                    </span>
                  </div>

                  <span
                    className={`text-[9px] font-medium px-1.5 py-0.5 rounded ${
                      isLowStock
                        ? "bg-[#FF3B30]/10 text-[#FF3B30]"
                        : "bg-black/[0.04] text-[#6E6E73]"
                    }`}
                  >
                    {formatQuantity(item.stock_quantity)} {item.unit}
                  </span>
                </div>
              </div>
            );
          })}

          {filteredItems.length === 0 && (
            <div className="col-span-full py-16 text-center text-[#86868B]">
              <Boxes className="w-8 h-8 mx-auto text-[#86868B]/40 mb-2" />
              <p className="text-xs font-semibold text-[#1D1D1F]">No matching items found</p>
              <p className="text-[11px] text-[#86868B] mt-0.5">
                Press "+ Product" to add it to catalog and current sale
              </p>
            </div>
          )}
        </div>

        {/* Mobile Floating Cart Summary Pill */}
        {cart.length > 0 && mobileView === "catalog" && (
          <div className="lg:hidden fixed bottom-16 left-4 right-4 z-30">
            <button
              onClick={() => setMobileView("cart")}
              className="w-full py-3 px-4 rounded-2xl bg-[#132340] hover:bg-[#1B3159] text-white shadow-xl flex items-center justify-between border border-white/10 apple-press"
            >
              <div className="flex items-center gap-2">
                <span className="w-6 h-6 rounded-full bg-white/20 text-white text-xs font-bold flex items-center justify-center">
                  {formatQuantity(totalCartCount)}
                </span>
                <span className="text-xs font-semibold">View Active Ticket</span>
              </div>
              <span className="text-sm font-bold font-mono text-[#34C759]">
                {formatCurrency(totalAmount)} →
              </span>
            </button>
          </div>
        )}
      </div>

      {/* RIGHT COLUMN: Active Ticket & Checkout */}
      <div
        className={`w-full lg:w-[430px] xl:w-[450px] bg-white flex flex-col h-full shrink-0 border-l border-black/[0.07] shadow-sm overflow-hidden ${
          mobileView === "catalog" ? "hidden lg:flex" : "flex"
        }`}
      >
        {/* Ticket Header & Customer Selector */}
        <div className="p-2.5 border-b border-black/[0.06] bg-white shrink-0">
          {/* Bill Mode Tabs */}
          <div className="flex items-center p-0.5 bg-[#F5F5F7] rounded-xl border border-black/[0.06] mb-2">
            <button
              type="button"
              onClick={() => switchBillMode("SALE")}
              className={`flex-1 py-1.5 rounded-lg text-xs font-semibold transition apple-press ${
                billMode === "SALE"
                  ? "bg-white text-[#1D1D1F] shadow-xs"
                  : "text-[#86868B] hover:text-[#1D1D1F]"
              }`}
            >
              Sale
            </button>
            <button
              type="button"
              onClick={() => switchBillMode("QUOTATION")}
              className={`flex-1 py-1.5 rounded-lg text-xs font-semibold transition apple-press ${
                billMode === "QUOTATION"
                  ? "bg-white text-[#FF9500] shadow-xs"
                  : "text-[#86868B] hover:text-[#1D1D1F]"
              }`}
            >
              Quote
            </button>
            <button
              type="button"
              data-tour="pos-inward-tab"
              onClick={() => switchBillMode("PURCHASE")}
              className={`flex-1 py-1.5 rounded-lg text-xs font-semibold transition apple-press ${
                billMode === "PURCHASE"
                  ? "bg-white text-[#34C759] shadow-xs"
                  : "text-[#86868B] hover:text-[#1D1D1F]"
              }`}
            >
              Inward
            </button>
          </div>

          <div className="flex items-center justify-between mb-2 relative">
            <span className="text-xs font-semibold text-[#1D1D1F]">
              {billMode === "PURCHASE"
                ? "Inward Bill"
                : billMode === "QUOTATION"
                ? "Price Quotation"
                : "Active Ticket"}{" "}
              <span className="text-[#86868B] font-normal">({formatQuantity(cart.length)} items)</span>
            </span>
            <div className="flex items-center gap-2">
              {heldBills.length > 0 && (
                <button
                  type="button"
                  onClick={() => setShowHeldMenu((prev) => !prev)}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg bg-amber-50 text-amber-800 border border-amber-200 text-[11px] font-semibold cursor-pointer hover:bg-amber-100 transition"
                >
                  <Clock className="w-3 h-3" />
                  <span>Held ({formatQuantity(heldBills.length)})</span>
                </button>
              )}
              {cart.length > 0 && (
                <>
                  <button
                    type="button"
                    onClick={() => {
                      const customerLabel = selectedPartyId
                        ? parties.find((p) => p.id === selectedPartyId)?.name || "Customer"
                        : customCustomerName.trim() || "Walk-in Customer";
                      const updated = saveHeldBill("pos", {
                        label: customerLabel,
                        billMode,
                        partyId: selectedPartyId,
                        customCustomerName,
                        notes,
                        discountValue: discountAmount,
                        discountMode,
                        deliveryChargeAmount,
                        customChargeAmount,
                        cart: cart.map((c) => ({
                          item_id: c.item_id,
                          item_name: c.item_name,
                          sku: c.sku,
                          quantity: c.quantity,
                          unit: c.unit,
                          unit_price: c.unit_price,
                          discount_percent: c.discount_percent,
                          tax_rate: c.tax_rate,
                        })),
                      });
                      if (!updated.ok) {
                        appleAlert({ title: "Could Not Park Bill", message: updated.error || "Local storage is unavailable.", type: "error" });
                        return;
                      }
                      setHeldBills(updated.bills);
                      clearCart();
                      setShowHeldMenu(false);
                      appleToast({ message: `Parked bill for ${customerLabel}`, type: "info" });
                    }}
                    title="Park current cart & recall later"
                    className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg bg-[#F5F5F7] hover:bg-[#EBEBED] text-[#1D1D1F] text-[11px] font-semibold cursor-pointer transition"
                  >
                    <Pause className="w-3 h-3" />
                    <span>Park</span>
                  </button>
                  <button
                    type="button"
                    onClick={clearCart}
                    className="text-[11px] text-[#FF3B30] hover:underline font-medium cursor-pointer"
                  >
                    Clear Ticket
                  </button>
                </>
              )}
            </div>

            {showHeldMenu && heldBills.length > 0 && (
              <div className="absolute right-0 top-full mt-1 w-72 bg-white rounded-2xl border border-black/[0.1] shadow-xl z-40 p-2 space-y-1.5 max-h-64 overflow-y-auto">
                <div className="flex items-center justify-between px-2 py-1 text-[10px] font-bold uppercase text-[#86868B]">
                  <span>Parked Bills ({formatQuantity(heldBills.length)})</span>
                  <button
                    type="button"
                    onClick={() => setShowHeldMenu(false)}
                    className="text-[#86868B] hover:text-black"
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
                      <div className="font-semibold text-[#1D1D1F] truncate flex items-center gap-1.5">
                        <span className="truncate">{hb.label}</span>
                        {hb.billMode && hb.billMode !== "SALE" && (
                          <span className="text-[9px] px-1.5 py-0.5 rounded bg-black/5 text-[#1D1D1F] uppercase shrink-0">
                            {hb.billMode}
                          </span>
                        )}
                      </div>
                      <div className="text-[10px] text-[#86868B]">
                        {formatQuantity(hb.cart.length)} item(s) · {new Date(hb.createdAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}
                      </div>
                    </div>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={async () => {
                          if (cart.length > 0 && !await appleConfirm({ title: "Replace Current Cart?", message: "Recalling this bill will replace the items currently in your cart.", confirmText: "Replace Cart" })) return;
                          setCart(
                            hb.cart.map((line) => ({
                              item_id: line.item_id || "",
                              item_name: line.item_name,
                              sku: line.sku || "",
                              quantity: line.quantity,
                              unit: line.unit,
                              unit_price: line.unit_price,
                              discount_percent: line.discount_percent ?? 0,
                              tax_rate: line.tax_rate,
                            }))
                          );
                          if (hb.billMode) {
                            setBillMode(hb.billMode);
                          }
                          setSelectedPartyId(hb.partyId || "");
                          setCustomCustomerName(hb.customCustomerName || "");
                          setNotes(hb.notes || "");
                          setDiscountMode(hb.discountMode || "AMOUNT");
                          setDiscountAmount(hb.discountValue || 0);
                          setDeliveryChargeAmount(hb.deliveryChargeAmount || 0);
                          setShowDeliveryChargeInput((hb.deliveryChargeAmount || 0) > 0);
                          setCustomChargeAmount(hb.customChargeAmount || 0);
                          setShowCustomChargeInput((hb.customChargeAmount || 0) > 0);
                          setHeldBills(removeHeldBill("pos", hb.id));
                          setShowHeldMenu(false);
                          appleToast({ message: `Recalled bill for ${hb.label}`, type: "success" });
                        }}
                        className="px-2 py-1 rounded-lg bg-[#132340] text-white text-[10px] font-semibold cursor-pointer"
                      >
                        Recall
                      </button>
                      <button
                        type="button"
                        onClick={() => setHeldBills(removeHeldBill("pos", hb.id))}
                        className="p-1 text-[#86868B] hover:text-[#FF3B30] cursor-pointer"
                        title="Discard parked bill"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Customer Dropdown with + Add Customer button */}
          <div className="flex items-center gap-2">
            <div className="relative flex-1" ref={customerMenuRef}>
              <button
                type="button"
                onClick={() => setIsCustomerMenuOpen(!isCustomerMenuOpen)}
                className="w-full flex items-center justify-between px-3 py-2 rounded-xl bg-[#F5F5F7] border border-black/[0.06] text-xs font-medium text-[#1D1D1F] hover:bg-[#EBEBED] transition cursor-pointer select-none"
              >
                <span className="truncate">
                  {selectedPartyId
                    ? parties.find((p) => p.id === selectedPartyId)?.name
                    : customCustomerName ||
                      (billMode === "PURCHASE"
                        ? "Supplier Direct Inward"
                        : "Walk-in Customer")}
                </span>
                <ChevronDown
                  className={`w-3.5 h-3.5 text-[#86868B] shrink-0 ml-1.5 transition-transform duration-150 ${
                    isCustomerMenuOpen ? "rotate-180" : ""
                  }`}
                />
              </button>

              {isCustomerMenuOpen && (
                <div className="absolute top-full left-0 right-0 mt-1 bg-white border border-black/[0.08] rounded-2xl shadow-xl z-30 max-h-48 overflow-y-auto p-1 animate-in fade-in zoom-in-95 duration-100">
                  <button
                    type="button"
                    onClick={() => {
                      setSelectedPartyId("");
                      setCustomCustomerName("");
                      setIsCustomerMenuOpen(false);
                    }}
                    className="w-full text-left px-3 py-2 text-xs rounded-xl hover:bg-[#F5F5F7] text-[#1D1D1F] font-semibold cursor-pointer"
                  >
                    {billMode === "PURCHASE" ? "Supplier Direct Inward" : "Walk-in Customer"}
                  </button>
                  {parties
                    .filter((p) =>
                      billMode === "PURCHASE" ? p.party_type === "VENDOR" : p.party_type === "CUSTOMER"
                    )
                    .map((p) => (
                      <button
                        key={p.id}
                        type="button"
                        onClick={() => {
                          setSelectedPartyId(p.id);
                          setIsCustomerMenuOpen(false);
                        }}
                        className={`w-full text-left px-3 py-2 text-xs rounded-xl hover:bg-[#F5F5F7] flex justify-between items-center cursor-pointer ${
                          selectedPartyId === p.id
                            ? "bg-[#132340] text-white font-bold"
                            : "text-[#1D1D1F]"
                        }`}
                      >
                        <span className="truncate font-medium">{p.name}</span>
                        {p.current_balance !== 0 && (
                          <span className="text-[10px] font-mono text-[#86868B] ml-2 shrink-0">
                            {formatCurrency(Math.abs(p.current_balance))}
                          </span>
                        )}
                      </button>
                    ))}
                </div>
              )}
            </div>

            <button
              type="button"
              onClick={() => setShowAddCustomerModal(true)}
              className="h-8 px-2.5 rounded-xl bg-[#F5F5F7] hover:bg-[#EBEBED] text-[#1D1D1F] border border-black/[0.06] text-xs font-semibold flex items-center gap-1.5 transition apple-press shrink-0 cursor-pointer"
              title={billMode === "PURCHASE" ? "Add New Supplier" : "Add New Customer"}
            >
              <UserPlus className="w-3.5 h-3.5 text-black" />
              <span className="text-[11px] font-medium hidden sm:inline">
                {billMode === "PURCHASE" ? "Supplier" : "Customer"}
              </span>
              <span className="text-[11px] font-medium sm:hidden">+</span>
            </button>
          </div>

          {!selectedPartyId && (
            <input
              type="text"
              placeholder={billMode === "PURCHASE" ? "Walk-in / Supplier name (optional)..." : "Walk-in customer name (optional)..."}
              value={customCustomerName}
              onChange={(e) => setCustomCustomerName(e.target.value)}
              className="mt-2 w-full h-7 px-2.5 rounded-lg bg-[#F5F5F7] border border-black/[0.06] text-[11px] font-medium text-[#1D1D1F] placeholder-[#86868B] focus:outline-none focus:bg-white focus:border-black"
            />
          )}

          {billMode === "PURCHASE" && (
            <div className="mt-2 grid grid-cols-2 gap-2 text-[11px]">
              <label className="block font-semibold text-neutral-700">
                Supplier Bill No.
                <input
                  type="text"
                  placeholder="e.g. SUP/2026/041"
                  value={supplierBillNo}
                  onChange={(e) => setSupplierBillNo(e.target.value)}
                  className="mt-1 w-full h-8 px-2.5 rounded-lg bg-white border border-black/[0.1] text-xs font-mono text-[#1D1D1F] focus:outline-none focus:border-black"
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

          {billMode === "SALE" && (
            <PreviousBalanceBar
              party={parties.find((p) => p.id === selectedPartyId)}
              invoices={invoices}
              currentTotal={roundedBillTotal}
              includePrevious={includePreviousBalance}
              onToggleInclude={setIncludePreviousBalance}
              applyAdvance={applyAdvanceCredit}
              onToggleAdvance={setApplyAdvanceCredit}
              onQuickFullPay={(totalCol) => {
                setPaymentMethod("CASH");
                setIsHalfCredit(false);
                setTenderedAmount(totalCol.toFixed(decimals));
              }}
              onQuickHalfPay={(halfAmt) => {
                setPaymentMethod("CREDIT");
                setIsHalfCredit(true);
                setCreditPaidAmount(halfAmt.toFixed(decimals));
              }}
            />
          )}
        </div>

        {/* Scrollable Ticket Items + Payment Controls (always keeps 3+ items visible on 14" screens) */}
        <div className="flex-1 min-h-0 overflow-y-auto overflow-x-hidden flex flex-col">
        {/* Ticket Line Items */}
        <div className="p-2.5 space-y-1.5 min-h-[215px] shrink-0">
          {cart.map((item) => (
            <div
              key={item.item_id}
              className="px-2.5 py-2 rounded-xl border border-black/[0.06] bg-[#FBFBFC] flex flex-col gap-1"
            >
              <div className="flex justify-between items-center gap-2">
                <div className="flex items-baseline gap-1.5 min-w-0 pr-1">
                  <span className="text-xs font-semibold text-[#1D1D1F] leading-snug truncate">
                    {item.item_name}
                  </span>
                  {item.sku && (
                    <span className="text-[10px] text-[#86868B] font-mono shrink-0">
                      ({item.sku})
                    </span>
                  )}
                </div>
                <button
                  onClick={() => removeFromCart(item.item_id)}
                  className="text-[#86868B] hover:text-[#FF3B30] transition p-0.5 shrink-0 cursor-pointer"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>

              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 shrink-0">
                  <button
                    onClick={() => updateQuantity(item.item_id, -1)}
                    className="w-5 h-5 rounded-md bg-white border border-black/[0.08] text-[#1D1D1F] hover:bg-[#F5F5F7] flex items-center justify-center transition apple-press cursor-pointer"
                  >
                    <Minus className="w-3 h-3" />
                  </button>
                  <QuantityInput
                    name={item.item_name}
                    quantity={item.quantity}
                    onQuantityChange={(quantity) => setCart((prev) =>
                      prev.map((ci) => ci.item_id === item.item_id ? { ...ci, quantity } : ci)
                    )}
                  />
                  <button
                    onClick={() => updateQuantity(item.item_id, 1)}
                    className="w-5 h-5 rounded-md bg-white border border-black/[0.08] text-[#1D1D1F] hover:bg-[#F5F5F7] flex items-center justify-center transition apple-press cursor-pointer"
                  >
                    <Plus className="w-3 h-3" />
                  </button>
                  <span className="text-[10px] text-[#86868B] ml-0.5">{item.unit}</span>
                </div>

                {billMode !== "PURCHASE" ? (
                  <span className="text-xs font-bold font-mono text-[#1D1D1F]">
                    {formatCurrency(item.unit_price * item.quantity)}
                  </span>
                ) : (
                  <span className="text-[11px] font-bold font-mono text-[#132340]">
                    {formatCurrency(item.unit_price * item.quantity)}
                  </span>
                )}
              </div>

              {billMode === "PURCHASE" && (
                <div className="grid grid-cols-3 gap-1.5 pt-1 mt-0.5 border-t border-black/[0.05]">
                  <label className="flex flex-col gap-0.5 rounded-lg bg-white border border-black/[0.07] px-2 py-1 focus-within:border-[#132340] transition">
                    <span className="text-[9px] font-semibold uppercase tracking-wide text-[#86868B] leading-none">
                      Base
                    </span>
                    <input
                      type="number"
                      min="0"
                      step={decimals === 0 ? "1" : "0.01"}
                      aria-label={`${item.item_name} base purchase rate`}
                      value={item.unit_price}
                      onChange={(e) => {
                        const parsed = parseFloat(e.target.value);
                        updateItemPrice(item.item_id, Number.isFinite(parsed) && parsed >= 0 ? parsed : 0);
                      }}
                      className="w-full h-5 bg-transparent text-[11px] font-mono font-bold text-[#1D1D1F] text-right focus:outline-none"
                    />
                  </label>
                  <label className="flex flex-col gap-0.5 rounded-lg bg-white border border-black/[0.07] px-2 py-1 focus-within:border-[#132340] transition">
                    <span className="text-[9px] font-semibold uppercase tracking-wide text-[#86868B] leading-none">
                      Sale
                    </span>
                    <input
                      type="number"
                      min="0"
                      step={decimals === 0 ? "1" : "0.01"}
                      placeholder="Keep"
                      aria-label={`${item.item_name} sale price`}
                      value={item.sale_price ?? ""}
                      onChange={(e) => {
                        const parsed = parseFloat(e.target.value);
                        const val = e.target.value === "" ? undefined : (Number.isFinite(parsed) && parsed >= 0 ? parsed : 0);
                        setCart((prev) => prev.map((ci) => ci.item_id === item.item_id ? { ...ci, sale_price: val } : ci));
                      }}
                      className="w-full h-5 bg-transparent text-[11px] font-mono font-semibold text-[#1D1D1F] placeholder:text-[#A1A1A6] placeholder:font-sans placeholder:font-normal text-right focus:outline-none"
                    />
                  </label>
                  <label className="flex flex-col gap-0.5 rounded-lg bg-white border border-black/[0.07] px-2 py-1 focus-within:border-[#132340] transition">
                    <span className="text-[9px] font-semibold uppercase tracking-wide text-[#86868B] leading-none">
                      GST %
                    </span>
                    <input
                      type="number"
                      min="0"
                      max="100"
                      step="0.01"
                      aria-label={`${item.item_name} GST percentage`}
                      value={item.tax_rate}
                      onChange={(e) => {
                        const parsed = parseFloat(e.target.value);
                        const clamped = Number.isFinite(parsed) ? Math.min(100, Math.max(0, parsed)) : 0;
                        setCart((prev) => prev.map((ci) => ci.item_id === item.item_id ? { ...ci, tax_rate: clamped } : ci));
                      }}
                      className="w-full h-5 bg-transparent text-[11px] font-mono font-semibold text-[#1D1D1F] text-right focus:outline-none"
                    />
                  </label>
                </div>
              )}
            </div>
          ))}

          {cart.length === 0 && (
            <div className="h-full flex flex-col items-center justify-center py-10 text-center text-[#86868B]">
              <div className="w-10 h-10 rounded-2xl bg-[#F5F5F7] text-[#86868B] flex items-center justify-center mb-2">
                <Barcode className="w-5 h-5" />
              </div>
              <p className="text-xs font-semibold text-[#1D1D1F]">Ticket is Empty</p>
              <p className="text-[11px] text-[#86868B] mt-0.5">
                Scan barcode or tap items in catalog
              </p>
            </div>
          )}
        </div>

        {/* Totals & Payment Control */}
        <div className="border-t border-black/[0.07] bg-white p-2.5 space-y-2 shrink-0">
          
          {/* Numbers breakdown */}
          <div className="space-y-1 text-xs">
            <div className="flex justify-between text-[#6E6E73]">
              <span>{billMode === "PURCHASE" ? "Items total" : noTaxMode ? "Items total" : isInclusiveSale ? "Items total (incl. GST)" : "Items total (incl. tax)"}</span>
              <span className="font-mono">
                {formatCurrency(merchandiseGrossBeforeDiscount)}
              </span>
            </div>

            {deliveryCharge.gross > 0 && <div className="flex justify-between text-[#6E6E73]"><span>{settings.delivery_charge_label || "Delivery Charge"}</span><span className="font-mono">+{formatCurrency(deliveryCharge.gross)}</span></div>}
            {customCharge.gross > 0 && <div className="flex justify-between text-[#6E6E73]"><span>{settings.custom_charge_label || "Service Charge"}</span><span className="font-mono">+{formatCurrency(customCharge.gross)}</span></div>}

            {grossDiscount > 0 && (
              <div className="flex justify-between text-[#34C759] font-medium">
                <span>Discount ({resolvedDiscount.percent.toFixed(2)}%)</span>
                <span className="font-mono">
                  -{formatCurrency(grossDiscount)}
                </span>
              </div>
            )}

            {settings.show_tax_on_invoice !== false && !noTaxMode && (billMode !== "PURCHASE" || taxAmount > 0) && (
              <div className="flex justify-between text-[#6E6E73]">
                <span>{billMode === "PURCHASE" ? "Input GST on Purchase" : `${settings.tax_name} after discount (included in total)`}</span>
                <span className="font-mono">{formatCurrency(taxAmount)}</span>
              </div>
            )}

            <div className="grid grid-cols-2 gap-1.5 pt-1">
              <div className="flex gap-1">
                <div className="relative min-w-0 flex-1">
                  <span className="absolute left-2 top-1/2 -translate-y-1/2 text-[10px] font-semibold text-[#86868B]">Disc</span>
                  <input
                    type="number"
                    min="0"
                    max={discountMode === "PERCENT" ? "100" : undefined}
                    step={discountMode === "PERCENT" || decimals > 0 ? "0.01" : "1"}
                    value={discountAmount === 0 ? "" : discountAmount}
                    onChange={(e) => {
                      const parsed = parseFloat(e.target.value);
                      if (!Number.isFinite(parsed) || parsed <= 0) {
                        setDiscountAmount(0);
                      } else {
                        setDiscountAmount(discountMode === "PERCENT" ? Math.min(100, parsed) : parsed);
                      }
                    }}
                    placeholder="0"
                    aria-label={discountMode === "PERCENT" ? "Bill discount percentage" : "Bill discount amount"}
                    className="w-full pl-10 pr-2 py-1 rounded-lg bg-[#F5F5F7] border border-black/[0.06] text-[11px] font-mono text-right text-[#1D1D1F] focus:outline-none focus:bg-white focus:border-black"
                  />
                </div>
                <div className="flex rounded-lg border border-black/[0.08] overflow-hidden text-[10px]">
                  {(["AMOUNT", "PERCENT"] as const).map((mode) => (
                    <button
                      key={mode}
                      type="button"
                      aria-pressed={discountMode === mode}
                      onClick={() => setDiscountMode(mode)}
                      className={`px-2 font-semibold ${discountMode === mode ? "bg-[#132340] text-white" : "bg-white text-[#6E6E73]"}`}
                    >
                      {mode === "AMOUNT" ? currency : "%"}
                    </button>
                  ))}
                </div>
              </div>
              <input
                type="text"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="Bill notes..."
                className="w-full px-2.5 py-1 rounded-lg bg-[#F5F5F7] border border-black/[0.06] text-[11px] text-[#1D1D1F] placeholder-[#86868B] focus:outline-none focus:bg-white focus:border-black"
              />
            </div>

            {billMode === "SALE" && (settings.enable_delivery_charge || settings.enable_custom_charge) && (
              <div className="grid grid-cols-2 gap-1.5">
                {settings.enable_delivery_charge && (
                  showDeliveryChargeInput ? (
                    <div className="flex items-center gap-1">
                      <label className="min-w-0 flex-1 text-[10px] text-[#6E6E73]">{settings.delivery_charge_label || "Delivery Charge"}
                        <input type="number" min="0" step="0.01" value={deliveryChargeAmount || ""} onChange={(e) => setDeliveryChargeAmount(Math.max(0, Number(e.target.value) || 0))} aria-label="Delivery charge amount" className="w-full px-2 py-1 rounded-lg bg-[#F5F5F7] border border-black/[0.06] text-xs font-mono" />
                      </label>
                      <button type="button" aria-label="Remove delivery charge" onClick={() => { setDeliveryChargeAmount(0); setShowDeliveryChargeInput(false); }} className="text-[#86868B] text-xs px-1">×</button>
                    </div>
                  ) : <button type="button" onClick={() => setShowDeliveryChargeInput(true)} className="px-2 py-1 rounded-lg border border-black/[0.08] text-left text-[10px] font-semibold text-[#132340]">+ {settings.delivery_charge_label || "Delivery Charge"}</button>
                )}
                {settings.enable_custom_charge && (
                  showCustomChargeInput ? (
                    <div className="flex items-center gap-1">
                      <label className="min-w-0 flex-1 text-[10px] text-[#6E6E73]">{settings.custom_charge_label || "Service Charge"}
                        <input type="number" min="0" step="0.01" value={customChargeAmount || ""} onChange={(e) => setCustomChargeAmount(Math.max(0, Number(e.target.value) || 0))} aria-label="Custom service charge amount" className="w-full px-2 py-1 rounded-lg bg-[#F5F5F7] border border-black/[0.06] text-xs font-mono" />
                      </label>
                      <button type="button" aria-label="Remove custom charge" onClick={() => { setCustomChargeAmount(0); setShowCustomChargeInput(false); }} className="text-[#86868B] text-xs px-1">×</button>
                    </div>
                  ) : <button type="button" onClick={() => setShowCustomChargeInput(true)} className="px-2 py-1 rounded-lg border border-black/[0.08] text-left text-[10px] font-semibold text-[#132340]">+ {settings.custom_charge_label || "Service Charge"}</button>
                )}
              </div>
            )}

            <div className="flex justify-between items-baseline pt-1.5 border-t border-black/[0.06] text-sm font-bold text-[#1D1D1F]">
              <span>Grand Total</span>
              <span className="text-xl font-mono font-bold text-[#1D1D1F]">
                {formatCurrency(totalAmount)}
              </span>
            </div>
          </div>

          {/* Payment Methods (enabled for both SALE and PURCHASE modes) */}
          {billMode !== "QUOTATION" && (
            <div className="space-y-2 pt-1">
              <div className="grid grid-cols-4 gap-1.5">
                {/* Cash */}
                <button
                  type="button"
                  onClick={() => {
                    setPaymentMethod("CASH");
                    setIsSplitPayment(false);
                  }}
                  className={`py-1.5 px-1 rounded-xl border text-xs flex flex-col items-center gap-0.5 transition apple-press cursor-pointer ${
                    paymentMethod === "CASH" && !isSplitPayment
                      ? "bg-[#132340] hover:bg-[#1B3159] text-white border-[#132340] font-semibold shadow-xs"
                      : "bg-white text-[#6E6E73] hover:text-[#1D1D1F] border-black/[0.08] hover:bg-[#F5F5F7]"
                  }`}
                >
                  <CurrencyIcon className="w-3.5 h-3.5" strokeWidth={2} />
                  <span className="text-[10.5px] font-semibold truncate max-w-full">Cash</span>
                </button>

                {/* Card */}
                <button
                  type="button"
                  onClick={() => {
                    setPaymentMethod("CARD");
                    setIsSplitPayment(false);
                  }}
                  className={`py-1.5 px-1 rounded-xl border text-xs flex flex-col items-center gap-0.5 transition apple-press cursor-pointer ${
                    paymentMethod === "CARD" && !isSplitPayment
                      ? "bg-[#132340] hover:bg-[#1B3159] text-white border-[#132340] font-semibold shadow-xs"
                      : "bg-white text-[#6E6E73] hover:text-[#1D1D1F] border-black/[0.08] hover:bg-[#F5F5F7]"
                  }`}
                >
                  <CreditCard className="w-3.5 h-3.5" />
                  <span className="text-[10.5px] font-semibold truncate max-w-full">Card</span>
                </button>

                {/* Custom Method 1 (Always On · Default: UPI) */}
                <button
                  type="button"
                  onClick={() => {
                    setPaymentMethod("CUSTOM_1");
                    setIsSplitPayment(false);
                  }}
                  className={`py-1.5 px-1 rounded-xl border text-xs flex flex-col items-center gap-0.5 transition apple-press cursor-pointer ${
                    paymentMethod === "CUSTOM_1" && !isSplitPayment
                      ? "bg-[#132340] hover:bg-[#1B3159] text-white border-[#132340] font-semibold shadow-xs"
                      : "bg-white text-[#6E6E73] hover:text-[#1D1D1F] border-black/[0.08] hover:bg-[#F5F5F7]"
                  }`}
                >
                  <Smartphone className="w-3.5 h-3.5" />
                  <span className="text-[10.5px] font-semibold truncate max-w-full px-0.5" title={settings.custom_payment_1_name || "UPI"}>
                    {settings.custom_payment_1_name || "UPI"}
                  </span>
                </button>

                {/* Custom Method 2 (Always On · Default: Bank Transfer) */}
                <button
                  type="button"
                  onClick={() => {
                    setPaymentMethod("CUSTOM_2");
                    setIsSplitPayment(false);
                  }}
                  className={`py-1.5 px-1 rounded-xl border text-xs flex flex-col items-center gap-0.5 transition apple-press cursor-pointer ${
                    paymentMethod === "CUSTOM_2" && !isSplitPayment
                      ? "bg-[#132340] hover:bg-[#1B3159] text-white border-[#132340] font-semibold shadow-xs"
                      : "bg-white text-[#6E6E73] hover:text-[#1D1D1F] border-black/[0.08] hover:bg-[#F5F5F7]"
                  }`}
                >
                  <Building className="w-3.5 h-3.5" />
                  <span className="text-[10.5px] font-semibold truncate max-w-full px-0.5" title={settings.custom_payment_2_name || "Bank Transfer"}>
                    {settings.custom_payment_2_name || "Bank Transfer"}
                  </span>
                </button>
              </div>

              {/* Cash Tender: Amount Received with Exact or Custom Option */}
              {paymentMethod === "CASH" && !isSplitPayment && (
                <div className="space-y-1.5 pt-1">
                  <div className="flex items-center gap-1.5">
                    <input
                      ref={cashInputRef}
                      type="number"
                      step={decimals === 0 ? "1" : "0.01"}
                      placeholder="Cash Received..."
                      value={tenderedAmount}
                      onChange={(e) => setTenderedAmount(e.target.value)}
                      className="flex-1 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-mono font-semibold focus:outline-none focus:border-black"
                    />
                    <div className="flex gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={() => setTenderedAmount(collectibleTotal.toFixed(decimals))}
                        className={`px-3 py-1.5 rounded-xl text-xs font-semibold transition apple-press cursor-pointer border ${
                          tenderedAmount === collectibleTotal.toFixed(decimals)
                            ? "bg-[#18181B] text-white border-[#18181B] shadow-xs"
                            : "bg-[#F5F5F7] hover:bg-[#EBEBED] text-[#1D1D1F] border-black/[0.08]"
                        }`}
                        title="Tender Exact Total Amount"
                      >
                        Exact
                      </button>
                      <button
                        type="button"
                        onClick={() => {
                          if (tenderedAmount === collectibleTotal.toFixed(decimals)) {
                            setTenderedAmount("");
                          }
                          cashInputRef.current?.focus();
                        }}
                        className={`px-3 py-1.5 rounded-xl text-xs font-semibold transition apple-press cursor-pointer border ${
                          tenderedAmount !== "" && tenderedAmount !== collectibleTotal.toFixed(decimals)
                            ? "bg-[#18181B] text-white border-[#18181B] shadow-xs"
                            : "bg-[#F5F5F7] hover:bg-[#EBEBED] text-[#1D1D1F] border-black/[0.08]"
                        }`}
                        title="Enter Custom Cash Amount"
                      >
                        Custom
                      </button>
                    </div>
                  </div>

                  {tenderedAmount && parseFloat(tenderedAmount) > 0 && (
                    <div className="flex justify-between items-center px-3 py-1.5 rounded-xl bg-emerald-50 text-emerald-700 text-xs font-semibold border border-emerald-200/50">
                      <span>Change Due:</span>
                      <span className="font-mono text-sm font-bold">
                        {currency}
                        {formatAmount(changeDue, decimals)}
                      </span>
                    </div>
                  )}
                </div>
              )}

              {/* Reference Number & Bank Account for Card / Custom / Split Methods */}
              {(paymentMethod === "CARD" || paymentMethod === "CUSTOM_1" || paymentMethod === "CUSTOM_2" || isSplitPayment) && (
                <div className="space-y-1.5">
                  {bankAccounts.length > 0 && (
                    <select
                      value={selectedBankId}
                      onChange={(e) => setSelectedBankId(e.target.value)}
                      className="w-full px-3 py-1.5 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium text-[#1D1D1F] focus:outline-none focus:border-black"
                    >
                      {bankAccounts.map((b) => (
                        <option key={b.id} value={b.id}>
                          Bank: {b.account_name} ({b.bank_name})
                        </option>
                      ))}
                    </select>
                  )}
                  {!isSplitPayment && (
                    <input
                      type="text"
                      placeholder="Card auth code or transaction ref (optional)..."
                      value={referenceNumber}
                      onChange={(e) => setReferenceNumber(e.target.value)}
                      className="w-full px-3 py-1.5 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
                    />
                  )}
                </div>
              )}

              {/* Secondary Options moved to Pinned Bento Checkout Footer */}

              {isSplitPayment && (
                <div className="p-2.5 rounded-xl bg-[#F5F5F7] border border-black/[0.06] space-y-2 text-xs">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11px] text-[#6E6E73]">Cash ({currency}):</span>
                    <input
                      type="number"
                      min="0"
                      max={collectibleTotal}
                      step={decimals === 0 ? "1" : "0.01"}
                      inputMode="decimal"
                      aria-label="Split Cash Amount"
                      placeholder={`${currency} Cash`}
                      value={splitCash}
                      onChange={(e) => {
                        const next = calculateCounterSplit(
                          "cash",
                          e.target.value,
                          collectibleTotal,
                          decimals
                        );
                        setSplitCash(next.cash);
                        setSplitCard(next.card);
                      }}
                      className={`w-28 px-2 py-1 rounded-lg border bg-white text-right font-mono focus:outline-none ${
                        splitValidation.isValid
                          ? "border-black/[0.08] focus:border-[#132340]"
                          : "border-rose-400 focus:border-rose-500 text-rose-700"
                      }`}
                    />
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11px] text-[#6E6E73]">Card / Wallet ({currency}):</span>
                    <input
                      type="number"
                      min="0"
                      max={collectibleTotal}
                      step={decimals === 0 ? "1" : "0.01"}
                      inputMode="decimal"
                      aria-label="Split Card Amount"
                      placeholder={`${currency} Card`}
                      value={splitCard}
                      onChange={(e) => {
                        const next = calculateCounterSplit(
                          "card",
                          e.target.value,
                          collectibleTotal,
                          decimals
                        );
                        setSplitCash(next.cash);
                        setSplitCard(next.card);
                      }}
                      className={`w-28 px-2 py-1 rounded-lg border bg-white text-right font-mono focus:outline-none ${
                        splitValidation.isValid
                          ? "border-black/[0.08] focus:border-[#132340]"
                          : "border-rose-400 focus:border-rose-500 text-rose-700"
                      }`}
                    />
                  </div>
                  <div className="flex items-center justify-between pt-1 border-t border-black/[0.06] text-[10px] font-mono">
                    <span className="text-[#6E6E73] font-sans">
                      Combined Split:
                    </span>
                    <span
                      className={`font-bold ${
                        splitValidation.isValid ? "text-emerald-700" : "text-rose-600"
                      }`}
                    >
                      {formatCurrency(splitValidation.combinedTotal)} / {formatCurrency(collectibleTotal)}
                    </span>
                  </div>
                  {!splitValidation.isValid && splitValidation.error && (
                    <div className="text-[10px] font-semibold text-rose-600 leading-tight">
                      {splitValidation.error}
                    </div>
                  )}
                </div>
              )}

              {/* CREDIT BILLING PANEL */}
              {paymentMethod === "CREDIT" && !isSplitPayment && (
                <div className="p-3 rounded-2xl bg-[#FFF9F2] border border-[#FF9500]/25 space-y-2.5 animate-in fade-in duration-150">
                  {/* Customer / Supplier status */}
                  {!selectedPartyId ? (
                    <div className="p-2.5 rounded-xl bg-amber-100/60 border border-amber-300/50 space-y-2">
                      <div className="flex items-start justify-between gap-2 text-xs text-amber-900">
                        <div className="flex items-start gap-2">
                          <AlertCircle className="w-4 h-4 text-amber-600 shrink-0 mt-0.5" />
                          <div>
                            <span className="font-bold block">
                              {billMode === "PURCHASE" ? "Supplier Details Required" : "Customer Details Required"}
                            </span>
                            <span className="text-[11px] text-amber-800">
                              {billMode === "PURCHASE"
                                ? "Select an existing supplier or register a new vendor with name & phone."
                                : "Select an existing debtor or register a new customer with name & phone."}
                            </span>
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() => setShowAddCustomerModal(true)}
                          className="px-2.5 py-1 rounded-lg bg-[#132340] hover:bg-[#1B3159] text-white text-[10px] font-bold transition shrink-0 cursor-pointer shadow-xs"
                        >
                          {billMode === "PURCHASE" ? "+ New Supplier" : "+ New Customer"}
                        </button>
                      </div>

                      {/* Quick picker from existing customers or suppliers */}
                      {parties.filter((p) =>
                        billMode === "PURCHASE" ? p.party_type === "VENDOR" : p.party_type === "CUSTOMER"
                      ).length > 0 && (
                        <div className="pt-1">
                          <label className="text-[10px] font-semibold text-amber-900 block mb-1">
                            {billMode === "PURCHASE" ? "Choose supplier account:" : "Choose debtor account:"}
                          </label>
                          <select
                            value={selectedPartyId}
                            onChange={(e) => {
                              setSelectedPartyId(e.target.value);
                              const found = parties.find((p) => p.id === e.target.value);
                              if (found) setCustomCustomerName(found.name);
                            }}
                            className="w-full px-2.5 py-1.5 rounded-xl bg-white border border-black/[0.12] text-xs font-semibold text-black focus:outline-none focus:border-black"
                          >
                            <option value="">
                              {billMode === "PURCHASE"
                                ? "-- Select Supplier for Credit Purchase --"
                                : "-- Select Customer for Credit Bill --"}
                            </option>
                            {parties
                              .filter((p) =>
                                billMode === "PURCHASE" ? p.party_type === "VENDOR" : p.party_type === "CUSTOMER"
                              )
                              .map((p) => (
                                <option key={p.id} value={p.id}>
                                  {p.name} {p.phone ? `(${p.phone})` : ""} · Balance: {formatCurrency(Math.abs(p.current_balance))}
                                </option>
                              ))}
                          </select>
                        </div>
                      )}
                    </div>
                  ) : (
                    <div className="flex items-center justify-between text-xs px-2.5 py-1.5 rounded-xl bg-white border border-black/10">
                      <div className="flex items-center gap-1.5">
                        <Users className="w-3.5 h-3.5 text-black" />
                        <span className="text-[#86868B] text-[11px]">Ledger Account:</span>
                        <span className="font-bold text-[#1D1D1F]">
                          {parties.find((p) => p.id === selectedPartyId)?.name}
                        </span>
                        {parties.find((p) => p.id === selectedPartyId)?.phone && (
                          <span className="text-[10px] text-[#86868B]">
                            ({parties.find((p) => p.id === selectedPartyId)?.phone})
                          </span>
                        )}
                      </div>
                      <button
                        type="button"
                        onClick={() => setSelectedPartyId("")}
                        className="text-[10px] text-black font-bold hover:underline cursor-pointer"
                      >
                        Change
                      </button>
                    </div>
                  )}

                  {/* Mode Selector: 100% Credit vs Half/Partial */}
                  <div className="grid grid-cols-2 gap-1.5 p-1 bg-black/[0.04] rounded-xl text-xs font-semibold">
                    <button
                      type="button"
                      onClick={() => {
                        setIsHalfCredit(false);
                        setCreditPaidAmount("0");
                      }}
                      className={`py-1.5 px-2 rounded-lg transition ${
                        !isHalfCredit
                          ? "bg-white text-[#FF9500] shadow-2xs font-bold"
                          : "text-[#86868B] hover:text-[#1D1D1F]"
                      }`}
                    >
                      100% Full Credit
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setIsHalfCredit(true);
                        setCreditPaidAmount((collectibleTotal / 2).toFixed(decimals));
                      }}
                      className={`py-1.5 px-2 rounded-lg transition ${
                        isHalfCredit
                          ? "bg-white text-[#FF9500] shadow-2xs font-bold"
                          : "text-[#86868B] hover:text-[#1D1D1F]"
                      }`}
                    >
                      Half / Partial Paid
                    </button>
                  </div>

                  {/* If Half / Partial is Active */}
                  {isHalfCredit && (
                    <div className="space-y-2 pt-1 text-xs">
                      <div className="flex items-center gap-1.5">
                        <input
                          type="number"
                          step={decimals === 0 ? "1" : "0.01"}
                          placeholder="Paid today..."
                          value={creditPaidAmount}
                          onChange={(e) => setCreditPaidAmount(e.target.value)}
                          className="flex-1 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white font-mono font-bold text-[#1D1D1F] focus:outline-none focus:border-[#FF9500]"
                        />
                        <div className="flex gap-1">
                          <button
                            type="button"
                            onClick={() => setCreditPaidAmount((collectibleTotal / 2).toFixed(decimals))}
                            className="px-2 py-1 rounded-lg bg-[#FF9500]/10 hover:bg-[#FF9500]/20 text-[10px] font-bold text-[#FF9500] transition cursor-pointer"
                          >
                            50% (Half)
                          </button>
                          <button
                            type="button"
                            onClick={() => setCreditPaidAmount((collectibleTotal * 0.25).toFixed(decimals))}
                            className="px-2 py-1 rounded-lg bg-black/[0.04] hover:bg-black/[0.08] text-[10px] font-semibold text-[#1D1D1F] transition cursor-pointer"
                          >
                            25%
                          </button>
                        </div>
                      </div>

                      {/* Paid portion method selector */}
                      <div className="flex items-center justify-between text-[11px]">
                        <span className="text-[#86868B]">Paid portion method:</span>
                        <div className="flex gap-1 flex-wrap">
                          {[
                            "CASH",
                            "CARD",
                            settings.custom_payment_1_name?.trim() || "UPI",
                            settings.custom_payment_2_name?.trim() || "Bank Transfer",
                          ].map((m) => (
                            <button
                              key={m}
                              type="button"
                              onClick={() => setCreditPaidMethod(m)}
                              className={`px-2 py-0.5 rounded-md text-[10px] font-semibold transition ${
                                creditPaidMethod === m
                                  ? "bg-[#132340] text-white"
                                  : "bg-white text-[#6E6E73] border border-black/[0.08]"
                              }`}
                            >
                              {m === "CASH" ? "Cash" : m === "CARD" ? "Card" : m}
                            </button>
                          ))}
                        </div>
                      </div>

                      {/* Financial breakdown */}
                      {(() => {
                        const paidNum = Math.min(collectibleTotal, Math.max(0, parseFloat(creditPaidAmount) || 0));
                        const remCredit = Math.max(0, roundCurrency(collectibleTotal - paidNum, decimals));
                        return (
                          <div className="p-2 rounded-xl bg-white border border-[#FF9500]/20 text-[11px] flex justify-between items-center">
                            <span>
                              Paid: <strong className="font-mono text-emerald-600">{currency}{formatAmount(paidNum, decimals)}</strong>
                            </span>
                            <span>
                              To Credit: <strong className="font-mono text-[#FF9500]">{currency}{formatAmount(remCredit, decimals)}</strong>
                            </span>
                          </div>
                        );
                      })()}
                    </div>
                  )}

                  {billMode === "PURCHASE" && selectedPartyId && (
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
            </div>
          )}
          </div>
        </div>

          {/* Pinned Ultra-Compact Bento Checkout Footer */}
          <div className="p-2 bg-white border-t border-black/[0.06] shrink-0">
            <div className={`grid gap-1.5 items-center ${billMode !== "QUOTATION" ? "grid-cols-[1fr_auto]" : "grid-cols-1"}`}>
              {billMode !== "QUOTATION" && (
                <div className="grid grid-cols-3 gap-1">
                  <button
                    type="button"
                    onClick={() => {
                      const next = !isSplitPayment;
                      setIsSplitPayment(next);
                      if (next) {
                        if (paymentMethod === "CREDIT") {
                          setPaymentMethod("CASH");
                        }
                        const init = createInitialSplit(collectibleTotal, decimals);
                        setSplitCash(init.cash);
                        setSplitCard(init.card);
                      }
                    }}
                    className={`h-9 px-2 rounded-xl text-[11px] font-bold flex items-center justify-center transition apple-press cursor-pointer border whitespace-nowrap ${
                      isSplitPayment
                        ? "bg-[#132340] text-white border-[#132340] shadow-xs"
                        : "bg-neutral-50 text-neutral-700 border-neutral-200 hover:bg-neutral-100"
                    }`}
                  >
                    <span>{isSplitPayment ? "✓ Split" : "+ Split"}</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => {
                      if (paymentMethod === "CREDIT") {
                        setPaymentMethod("CASH");
                      } else {
                        setPaymentMethod("CREDIT");
                        setIsSplitPayment(false);
                        if (!selectedPartyId) {
                          const targetType = billMode === "PURCHASE" ? "VENDOR" : "CUSTOMER";
                          const matchingParties = parties.filter((p) => p.party_type === targetType);
                          if (matchingParties.length === 0) {
                            setShowAddCustomerModal(true);
                          }
                        }
                      }
                    }}
                    className={`h-9 px-2 rounded-xl text-[11px] font-bold flex items-center justify-center gap-1 transition apple-press cursor-pointer border whitespace-nowrap ${
                      paymentMethod === "CREDIT" && !isSplitPayment
                        ? "bg-[#132340] text-white border-[#132340] shadow-xs"
                        : "bg-neutral-50 text-neutral-700 border-neutral-200 hover:bg-neutral-100"
                    }`}
                  >
                    <Users className="w-3 h-3 shrink-0" />
                    <span>Credit</span>
                  </button>

                  <label
                    className="h-9 flex items-center justify-center gap-1 px-1.5 rounded-xl border border-neutral-200 bg-neutral-50 hover:bg-neutral-100 text-[10.5px] font-semibold text-neutral-700 cursor-pointer transition select-none whitespace-nowrap"
                    title="Show receipt preview after checkout"
                  >
                    <input
                      type="checkbox"
                      checked={previewAfterSale}
                      onChange={(e) => handleTogglePreview(e.target.checked)}
                      className="rounded text-[#132340] accent-[#132340] focus:ring-0 cursor-pointer w-3 h-3"
                    />
                    <span>Receipt</span>
                  </label>
                </div>
              )}

              <button
                data-tour="pos-charge-btn"
                onClick={handleCheckout}
                disabled={
                  cart.length === 0 ||
                  isSubmitting ||
                  (billMode !== "QUOTATION" && isSplitPayment && !splitValidation.isValid)
                }
                className={`h-9 px-3.5 rounded-xl font-bold text-[11px] text-white flex items-center justify-center gap-1.5 shadow-sm transition apple-press disabled:opacity-40 disabled:cursor-not-allowed cursor-pointer whitespace-nowrap shrink-0 ${
                  licenseStatus?.is_expired && licenseStatus?.platform !== "linux"
                    ? "bg-red-600 hover:bg-red-700"
                    : "bg-[#132340] hover:bg-[#1B3159] text-white uppercase tracking-wide shadow-xs"
                }`}
              >
                {licenseStatus?.is_expired && licenseStatus?.platform !== "linux" ? (
                  <>
                    <Lock className="w-3 h-3" />
                    <span>Activate {formatCurrency(collectibleTotal)}</span>
                  </>
                ) : (
                  <>
                    <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                    <span className="tabular-nums">
                      {isSubmitting
                        ? "..."
                        : billMode === "PURCHASE"
                        ? `Inward ${formatCurrency(collectibleTotal)}`
                        : billMode === "QUOTATION"
                        ? `Quote ${formatCurrency(totalAmount)}`
                        : `Charge ${formatCurrency(collectibleTotal)}`}
                    </span>
                  </>
                )}
              </button>
            </div>
          </div>
      </div>

      {/* QUICK ADD PRODUCT MODAL */}
      {showQuickAddModal && (
        <div className="fixed inset-0 z-50 bg-black/20 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-md border border-black/[0.08] overflow-hidden animate-in fade-in zoom-in-95 duration-150 text-black lux-modal-card">
            <div className="px-5 py-4 border-b border-black/[0.06] flex items-center justify-between bg-[#F9FAFB]">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center border border-black/10">
                  <Plus className="w-4 h-4 stroke-[2.5]" />
                </div>
                <div>
                  <h3 className="text-xs sm:text-sm font-bold text-black tracking-tight">
                    New Product
                  </h3>
                  <p className="text-[11px] text-neutral-500">
                    Add to catalog &amp; current ticket
                  </p>
                </div>
              </div>
              <button
                onClick={() => setShowQuickAddModal(false)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleQuickAddSubmit} className="p-5 space-y-3.5">
              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Product Name *
                </label>
                <input
                  type="text"
                  required
                  placeholder="e.g. Colombian Espresso 1kg"
                  value={quickProduct.name}
                  onChange={(e) => setQuickProduct({ ...quickProduct, name: e.target.value })}
                  className="w-full px-3.5 py-2.5 rounded-xl border border-black/10 bg-white text-xs font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400"
                />
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Sale Price ({currency}) *
                  </label>
                  <input
                    type="number"
                    step={decimals === 0 ? "1" : "0.01"}
                    required
                    placeholder={(0).toFixed(decimals)}
                    value={quickProduct.sale_price}
                    onChange={(e) => setQuickProduct({ ...quickProduct, sale_price: e.target.value })}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/10 bg-white text-xs font-mono font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400"
                  />
                </div>
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Cost Price ({currency})
                  </label>
                  <input
                    type="number"
                    step={decimals === 0 ? "1" : "0.01"}
                    placeholder={(0).toFixed(decimals)}
                    value={quickProduct.purchase_price}
                    onChange={(e) => setQuickProduct({ ...quickProduct, purchase_price: e.target.value })}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/10 bg-white text-xs font-mono font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400"
                  />
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Category
                  </label>
                  <input
                    type="text"
                    placeholder="e.g. Coffee Beans"
                    value={quickProduct.category}
                    onChange={(e) => setQuickProduct({ ...quickProduct, category: e.target.value })}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/10 bg-white text-xs font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400"
                  />
                </div>
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Starting Stock
                  </label>
                  <input
                    type="number"
                    value={quickProduct.stock_quantity}
                    onChange={(e) => setQuickProduct({ ...quickProduct, stock_quantity: e.target.value })}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/10 bg-white text-xs font-mono font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400"
                  />
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div>
                  <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                    Barcode / SKU
                  </label>
                  <input
                    type="text"
                    placeholder="Auto-generated if blank"
                    value={quickProduct.barcode}
                    onChange={(e) => setQuickProduct({ ...quickProduct, barcode: e.target.value })}
                    className="w-full px-3.5 py-2 rounded-xl border border-black/10 bg-white text-xs font-mono font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400"
                  />
                </div>
                <div className="grid grid-cols-2 gap-2">
                  <div>
                    <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                      Unit
                    </label>
                    <input
                      type="text"
                      placeholder="pcs"
                      value={quickProduct.unit}
                      onChange={(e) => setQuickProduct({ ...quickProduct, unit: e.target.value })}
                      className="w-full px-3 py-2 rounded-xl border border-black/10 bg-white text-xs font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20"
                    />
                  </div>
                  <div>
                    <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                      Tax %
                    </label>
                    <input
                      type="number"
                      step="0.01"
                      placeholder={String(settings.default_tax_rate ?? 0)}
                      value={quickProduct.tax_rate}
                      onChange={(e) => setQuickProduct({ ...quickProduct, tax_rate: e.target.value })}
                      className="w-full px-3 py-2 rounded-xl border border-black/10 bg-white text-xs font-mono font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20"
                    />
                  </div>
                </div>
              </div>

              <div className="flex gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setShowQuickAddModal(false)}
                  className="flex-1 py-2.5 rounded-full border border-black/10 text-xs font-semibold text-neutral-700 bg-neutral-100 hover:bg-neutral-200 cursor-pointer"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={isQuickAdding}
                  className="flex-1 py-2.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer disabled:opacity-50"
                >
                  {isQuickAdding ? "Adding..." : "Add to Sale"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Quick Add Customer / Vendor Modal */}
      {showAddCustomerModal && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4 animate-in fade-in duration-150">
          <div className="bg-white rounded-3xl shadow-2xl border border-black/[0.08] w-full max-w-md overflow-hidden animate-in zoom-in-95 duration-150 text-black lux-modal-card">
            <div className="px-5 py-4 border-b border-black/[0.06] flex items-center justify-between bg-[#F9FAFB]">
              <div className="flex items-center gap-2.5">
                <div className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center border border-black/10">
                  <UserPlus className="w-4 h-4" />
                </div>
                <div>
                  <h3 className="text-sm font-bold text-black tracking-tight">
                    {billMode === "PURCHASE" ? "Add Supplier" : "Add Customer"}
                  </h3>
                  <p className="text-[11px] text-neutral-500">
                    Local database record
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setShowAddCustomerModal(false)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form onSubmit={handleCreateCustomer} className="p-5 space-y-3.5">
              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Name *
                </label>
                <input
                  type="text"
                  required
                  autoFocus
                  placeholder="e.g. Rahul Sharma"
                  value={newCustomerForm.name}
                  onChange={(e) => setNewCustomerForm({ ...newCustomerForm, name: e.target.value })}
                  className="w-full px-3.5 py-2.5 rounded-xl border border-black/10 bg-white text-xs font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400 transition"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Phone <span className="text-neutral-500 font-normal">(optional)</span>
                </label>
                <input
                  type="tel"
                  placeholder="+91 98765 43210"
                  value={newCustomerForm.phone}
                  onChange={(e) => setNewCustomerForm({ ...newCustomerForm, phone: e.target.value })}
                  className="w-full px-3.5 py-2 rounded-xl border border-black/10 bg-white text-xs font-mono font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400 transition"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Email <span className="text-neutral-500 font-normal">(optional)</span>
                </label>
                <input
                  type="email"
                  placeholder="name@domain.com"
                  value={newCustomerForm.email}
                  onChange={(e) => setNewCustomerForm({ ...newCustomerForm, email: e.target.value })}
                  className="w-full px-3.5 py-2 rounded-xl border border-black/10 bg-white text-xs font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400 transition"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-neutral-700 block mb-1">
                  Address <span className="text-neutral-500 font-normal">(optional)</span>
                </label>
                <textarea
                  rows={2}
                  placeholder="Street, City, Postal code..."
                  value={newCustomerForm.address}
                  onChange={(e) => setNewCustomerForm({ ...newCustomerForm, address: e.target.value })}
                  className="w-full px-3.5 py-2 rounded-xl border border-black/10 bg-white text-xs font-medium text-black focus:outline-none focus:border-black focus:ring-1 focus:ring-black/20 placeholder:text-neutral-400 transition resize-none"
                />
              </div>

              <div className="flex gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setShowAddCustomerModal(false)}
                  className="flex-1 py-2.5 rounded-full border border-black/10 text-xs font-semibold text-neutral-700 bg-neutral-100 hover:bg-neutral-200 transition cursor-pointer"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  disabled={isSavingCustomer}
                  className="flex-1 py-2.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer disabled:opacity-50"
                >
                  {isSavingCustomer ? "Saving..." : "Save Party"}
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
              checkoutOpKeyRef.current = null;
              checkoutFingerprintRef.current = "";
              setInwardPreview(null);
              setPendingInwardPayload(null);
              setSuccessToast({
                number: saved.invoice.invoice_number,
                total: saved.invoice.total_amount,
                detail: saved,
              });
              if (previewAfterSale) setCompletedInvoice(saved);
              clearCart();
              onInvoiceCreated();
              onRefreshData();
              setMobileView("catalog");
              barcodeInputRef.current?.focus();
            } catch (err) {
              appleAlert({ title: "Purchase Inward Failed", message: String(err), type: "error" });
            } finally {
              submitLockRef.current = false;
              setIsSubmitting(false);
            }
          }}
        />
      )}

      {/* Invoice Document / Receipt Modal */}
      {completedInvoice && (
        <InvoiceDocModal
          invoiceDetail={completedInvoice}
          settings={settings}
          onClose={() => setCompletedInvoice(null)}
        />
      )}
      </div>
    </div>
  );
};
