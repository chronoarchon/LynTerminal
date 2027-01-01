import { formatQuantity } from "../utils/billDisplay";
import { displayDate, displayDateTime } from "../utils/dateUtils";
import React, { useState, useEffect, useRef } from "react";
import {
  Save,
  Building,
  Globe,
  Receipt,
  CheckCircle,
  Shield,
  HardDrive,
  AlertTriangle,
  X,
  Lock,
  KeyRound,
  Eye,
  EyeOff,
  ShieldCheck,
  ServerOff,
  Coins,
  Upload,
  Trash2,
  Printer,
  RefreshCw,
  ArrowUpCircle,
  Compass,
} from "lucide-react";
import type { Settings, BackupInfo, AuthState, PrinterDeviceInfo } from "../types";
import { api } from "../services/api";
import { AppleSelect } from "./common/AppleSelect";
import { useAppleDialog } from "./common/AppleDialog";
import { formatAmount, useCurrency, getDefaultCurrencyDecimals } from "../context/CurrencyContext";
import type { GstSettings } from "../modules/india_gst/gstTypes";
import { gstApi } from "../modules/india_gst/gstApi";
import { INDIAN_STATES } from "../modules/india_gst/gstUtils";
import { sanitizeGstSettings } from "../modules/india_gst/gstDefaults";
import { ManageMoneyModal } from "./ManageMoneyModal";
import { openExternalUrl } from "../utils/openExternal";
import { printPdfDocument } from "../utils/printPdf";
import { printAlignmentTestSlip } from "../utils/printSection";
import { formatShortcut, isWindowsEdition } from "../utils/platform";
import { APP_VERSION_TAG } from "../version";
import { clearAllHeldBills } from "../utils/heldBills";
import { useAppUpdater, checkSoftwareUpdate, installSoftwareUpdate, setAutoCheck } from "../hooks/useAppUpdater";

interface SettingsViewProps {
  settings: Settings | null;
  gstSettings?: GstSettings | null;
  licenseStatus?: import("../types").LicenseStatus | null;
  onSettingsUpdated: (newSettings: Settings) => void;
  onLockApp?: () => void;
  onOpenLicenseModal?: () => void;
}

const COMMON_CURRENCIES = [
  { symbol: "$", code: "USD", name: "US Dollar ($)" },
  { symbol: "€", code: "EUR", name: "Euro (€)" },
  { symbol: "£", code: "GBP", name: "British Pound (£)" },
  { symbol: "₹", code: "INR", name: "Indian Rupee (₹)" },
  { symbol: "¥", code: "JPY", name: "Japanese Yen (¥)" },
  { symbol: "C$", code: "CAD", name: "Canadian Dollar (C$)" },
  { symbol: "A$", code: "AUD", name: "Australian Dollar (A$)" },
  { symbol: "S$", code: "SGD", name: "Singapore Dollar (S$)" },
  { symbol: "CHF ", code: "CHF", name: "Swiss Franc (CHF)" },
  { symbol: "AED ", code: "AED", name: "UAE Dirham (AED)" },
  { symbol: "₱", code: "PHP", name: "Philippine Peso (₱)" },
  { symbol: "฿", code: "THB", name: "Thai Baht (฿)" },
];

const TAX_PRESETS: {
  id: "US_SALES_TAX" | "EU_UK_VAT" | "JAPAN_JCT" | "INDIA_GST" | "NO_TAX" | "CUSTOM";
  name: string;
  tax_mode: "EXCLUSIVE" | "INCLUSIVE";
  tax_name: string;
  rate: number;
}[] = [
  {
    id: "US_SALES_TAX",
    name: "United States (Sales Tax - Checkout Added)",
    tax_mode: "EXCLUSIVE",
    tax_name: "Sales Tax",
    rate: 8.25,
  },
  {
    id: "EU_UK_VAT",
    name: "EU / UK (VAT - Shelf Price Inclusive)",
    tax_mode: "INCLUSIVE",
    tax_name: "VAT",
    rate: 20.0,
  },
  {
    id: "JAPAN_JCT",
    name: "Japan (JCT - Consumption Tax Inclusive)",
    tax_mode: "INCLUSIVE",
    tax_name: "Consumption Tax",
    rate: 10.0,
  },
  {
    id: "INDIA_GST",
    name: "India (GST - Tax Inclusive)",
    tax_mode: "INCLUSIVE",
    tax_name: "GST",
    rate: 18.0,
  },
  {
    id: "NO_TAX",
    name: "Tax Exempt / 0%",
    tax_mode: "EXCLUSIVE",
    tax_name: "Tax Exempt",
    rate: 0.0,
  },
  {
    id: "CUSTOM",
    name: "Custom International Tax Rate",
    tax_mode: "EXCLUSIVE",
    tax_name: "Sales Tax",
    rate: 5.0,
  },
];

const WINDOWS_INDIA_TAX_PRESETS = TAX_PRESETS.filter(
  (p) => p.id === "INDIA_GST" || p.id === "NO_TAX"
);

export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  gstSettings,
  licenseStatus,
  onSettingsUpdated,
  onLockApp,
  onOpenLicenseModal,
}) => {
  const isWindows = isWindowsEdition(licenseStatus?.platform);
  const softwareUpdate = useAppUpdater();
  const updateBusy = softwareUpdate.phase !== "idle";
  const updateInstalling = ["backing-up", "downloading", "installing"].includes(softwareUpdate.phase);
  const [formData, setFormData] = useState<Settings>({
    id: 1,
    business_name: "LynTerminal Store",
    tagline: isWindows ? "Retail, Wholesale & India GST POS" : "Point of Sale & Business OS",
    address: "",
    phone: "",
    email: "",
    tax_id: "",
    currency_symbol: isWindows ? "₹" : "$",
    currency_code: isWindows ? "INR" : "USD",
    tax_name: isWindows ? "GST" : "Sales Tax",
    default_tax_rate: isWindows ? 18.0 : 8.25,
    invoice_prefix: "INV-",
    enable_godowns: true,
    terms_and_conditions:
      "Thank you for doing business with us! Goods once sold cannot be returned without original receipt.",
    tax_mode: isWindows ? "INCLUSIVE" : "EXCLUSIVE",
    show_tax_on_invoice: true,
    tax_preset: isWindows ? "INDIA_GST" : "US_SALES_TAX",
    preview_after_sale: false,
    auto_print: false,
    opening_cash: 0,
    opening_bank: 0,
    opening_balance_mode: "CASH",
    capital_cash: 0,
    capital_bank: 0,
    capital_mode: "CASH",
    custom_payment_1_name: "UPI",
    custom_payment_1_enabled: true,
    custom_payment_2_name: "Bank Transfer",
    custom_payment_2_enabled: true,
    enable_delivery_charge: true,
    delivery_charge_label: "Delivery Charge",
    delivery_charge_tax_rate: isWindows ? 18 : 5,
    delivery_charge_sac: "",
    enable_custom_charge: true,
    custom_charge_label: "Service Charge",
    custom_charge_tax_rate: isWindows ? 18 : 5,
    custom_charge_sac: "",
    printer_type: "BROWSER_DIALOG",
    printer_target: "",
    paper_width: "80mm",
    auto_cut: true,
    open_cash_drawer: false,
  });

  const [discoveredPrinters, setDiscoveredPrinters] = useState<PrinterDeviceInfo[]>([]);
  const [isScanningPrinters, setIsScanningPrinters] = useState(false);
  const [isTestingPrinter, setIsTestingPrinter] = useState(false);
  const [isOpeningDrawer, setIsOpeningDrawer] = useState(false);

  const scanHardwarePrinters = async () => {
    try {
      setIsScanningPrinters(true);
      const list = await api.listPrinters();
      setDiscoveredPrinters(list || []);
    } catch {
      setDiscoveredPrinters([]);
    } finally {
      setIsScanningPrinters(false);
    }
  };

  const { currencySymbol } = useCurrency();
  const [authState, setAuthState] = useState<AuthState | null>(null);
  const [saving, setSaving] = useState(false);
  const [autoSaving, setAutoSaving] = useState(false);
  const [saveSuccess, setSaveSuccess] = useState(false);
  const [saveSuccessText, setSaveSuccessText] = useState("Changes saved to local SQLite database");
  const [legalNameDirty, setLegalNameDirty] = useState(false);
  const [tradeNameDirty, setTradeNameDirty] = useState(false);
  const [showTourButton, setShowTourButton] = useState<boolean>(() => {
    if (typeof window === "undefined") return true;
    return localStorage.getItem("lynterminal_show_tour_btn") !== "0";
  });

  // Refs for strict business-profile-only debounced auto-save
  const lastSavedSettingsRef = useRef<Settings | null>(settings);
  const lastSavedGstRef = useRef<GstSettings | null>(gstSettings || null);
  const formDataRef = useRef<Settings>(formData);
  const gstFormRef = useRef<GstSettings>({
    is_enabled: true,
    gstin: "",
    legal_name: settings?.business_name || "",
    trade_name: "",
    state_code: "27",
    state_name: "Maharashtra",
    pan: "",
    gst_composition: false,
    einvoice_enabled: false,
    eway_bill_threshold: 50000,
    lut_number: "",
    bank_name: "",
    bank_account_no: "",
    bank_ifsc: "",
    bank_branch: "",
    upi_id: "",
  });
  const businessAutoSaveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const skipNextSettingsSyncRef = useRef(false);
  const legalNameDirtyRef = useRef(false);
  const tradeNameDirtyRef = useRef(false);
  legalNameDirtyRef.current = legalNameDirty;
  tradeNameDirtyRef.current = tradeNameDirty;
  formDataRef.current = formData;

  // Indian GST Profile Form
  const [gstForm, setGstForm] = useState<GstSettings>({
    is_enabled: true,
    gstin: "",
    legal_name: settings?.business_name || "",
    trade_name: "",
    state_code: "27",
    state_name: "Maharashtra",
    pan: "",
    gst_composition: false,
    einvoice_enabled: false,
    eway_bill_threshold: 50000,
    lut_number: "",
    bank_name: "",
    bank_account_no: "",
    bank_ifsc: "",
    bank_branch: "",
    upi_id: "",
  });
  gstFormRef.current = gstForm;

  useEffect(() => {
    api.getAuthState().then(setAuthState).catch(() => {});
    api.getDashboardSummary().then(setSummary).catch(() => {});
    scanHardwarePrinters();
    gstApi
      .getGstSettings()
      .then((res) => {
        if (res) {
          const clean = sanitizeGstSettings(res, settings || undefined);
          setGstForm(clean);
          lastSavedGstRef.current = clean;
        }
      })
      .catch(console.error);
    return () => {
      if (businessAutoSaveTimerRef.current) clearTimeout(businessAutoSaveTimerRef.current);
    };
  }, []);

  // Manage Money Modal State
  const [isManageMoneyOpen, setIsManageMoneyOpen] = useState(false);
  const [summary, setSummary] = useState<any>(null);

  // Currency Switch State
  const [pendingCurrency, setPendingCurrency] = useState<{ symbol: string; code: string; name: string } | null>(null);
  const [preserveCatalogOnReset, setPreserveCatalogOnReset] = useState(true);
  const [isResettingCurrency, setIsResettingCurrency] = useState(false);

  // Backup states
  const [backups, setBackups] = useState<BackupInfo[]>([]);
  const [loadingBackups, setLoadingBackups] = useState(false);
  const [creatingBackup, setCreatingBackup] = useState(false);
  const [backupSuccessMessage, setBackupSuccessMessage] = useState("");
  const { alert, confirm, toast } = useAppleDialog();

  // Category navigation & backup pagination (keeps Settings scroll lag-free)
  type SettingsCategory = "all" | "store" | "tax" | "checkout" | "capital" | "security";
  const [activeCategory, setActiveCategory] = useState<SettingsCategory>(() => softwareUpdate.available ? "security" : "all");
  const [showAllBackups, setShowAllBackups] = useState(false);
  useEffect(() => {
    const openSoftwareUpdate = () => {
      setActiveCategory("security");
      requestAnimationFrame(() => document.getElementById("software-update")?.scrollIntoView({ behavior: "instant", block: "start" }));
    };
    window.addEventListener("lynterminal_open_software_update", openSoftwareUpdate);
    return () => window.removeEventListener("lynterminal_open_software_update", openSoftwareUpdate);
  }, []);
  const showSection = (cat: Exclude<SettingsCategory, "all">) =>
    activeCategory === "all" || activeCategory === cat;

  // Security & Master Auth states
  const [isChangePasswordOpen, setIsChangePasswordOpen] = useState(false);
  const [pwModalMode, setPwModalMode] = useState<"pin" | "forgot">("pin");
  const [oldPassword, setOldPassword] = useState("");
  const [forgotRecoveryCode, setForgotRecoveryCode] = useState("");
  const [newMasterPassword, setNewMasterPassword] = useState("");
  const [confirmMasterPassword, setConfirmMasterPassword] = useState("");
  const [showOldPw, setShowOldPw] = useState(false);
  const [showNewPw, setShowNewPw] = useState(false);
  const [isChangingPw, setIsChangingPw] = useState(false);
  const [changePwError, setChangePwError] = useState("");

  const [revealedRecoveryKey, setRevealedRecoveryKey] = useState<string | null>(null);
  const [isRecoveryPinPromptOpen, setIsRecoveryPinPromptOpen] = useState(false);
  const [recoveryPinInput, setRecoveryPinInput] = useState("");
  const [recoveryPinError, setRecoveryPinError] = useState("");
  const [isVerifyingRecoveryPin, setIsVerifyingRecoveryPin] = useState(false);
  const [isCharterOpen, setIsCharterOpen] = useState(false);
  const dec = getDefaultCurrencyDecimals(formData.currency_code || settings?.currency_code || "USD");

  // Store Logo Branding state
  const [customLogo, setCustomLogo] = useState<string | null>(() => {
    if (typeof window !== "undefined") {
      return localStorage.getItem("lynterminal_custom_logo");
    }
    return null;
  });
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    const handleLogoUpdate = (e: Event) => {
      const customEvent = e as CustomEvent<string | null>;
      setCustomLogo(customEvent.detail || null);
    };
    window.addEventListener("lynterminal_logo_updated", handleLogoUpdate);
    return () => window.removeEventListener("lynterminal_logo_updated", handleLogoUpdate);
  }, []);

  const handleLogoFile = (file: File) => {
    if (!file.type.startsWith("image/")) {
      alert({ title: "Invalid File", message: "Please select an image file (PNG, JPG, SVG, WebP)." });
      return;
    }
    if (file.size > 5 * 1024 * 1024) {
      alert({ title: "File Too Large", message: "Maximum logo file size is 5MB." });
      return;
    }
    const reader = new FileReader();
    reader.onload = (e) => {
      const dataUrl = e.target?.result as string;
      if (dataUrl) {
        try {
          localStorage.setItem("lynterminal_custom_logo", dataUrl);
          setCustomLogo(dataUrl);
          window.dispatchEvent(new CustomEvent("lynterminal_logo_updated", { detail: dataUrl }));
          toast("Store logo updated successfully!");
        } catch {
          alert({ title: "Storage Error", message: "Image is too large for local cache. Please compress the file." });
        }
      }
    };
    reader.readAsDataURL(file);
  };

  const handleRemoveLogo = () => {
    localStorage.removeItem("lynterminal_custom_logo");
    setCustomLogo(null);
    window.dispatchEvent(new CustomEvent("lynterminal_logo_updated", { detail: null }));
    toast("Store logo removed.");
  };

  const resetPwModalFields = () => {
    setOldPassword("");
    setForgotRecoveryCode("");
    setNewMasterPassword("");
    setConfirmMasterPassword("");
    setChangePwError("");
    setPwModalMode("pin");
  };

  const handleChangePassword = async (e: React.FormEvent) => {
    e.preventDefault();
    setChangePwError("");
    const hasExistingPin = Boolean(authState?.has_account);

    if (pwModalMode === "forgot") {
      if (!forgotRecoveryCode.trim()) {
        setChangePwError("Please enter your recovery key.");
        return;
      }
      if (!/^\d{4}$/.test(newMasterPassword)) {
        setChangePwError("New PIN must be exactly 4 digits.");
        return;
      }
      if (newMasterPassword !== confirmMasterPassword) {
        setChangePwError("PINs do not match.");
        return;
      }
      try {
        setIsChangingPw(true);
        await api.resetPasswordWithRecoveryCode(forgotRecoveryCode.trim(), newMasterPassword);
        setIsChangePasswordOpen(false);
        resetPwModalFields();
        api.getAuthState().then(setAuthState).catch(() => {});
        toast({ message: "4-digit PIN reset successfully", type: "success" });
      } catch (err) {
        setChangePwError(String(err));
      } finally {
        setIsChangingPw(false);
      }
      return;
    }

    if (hasExistingPin && !/^\d{4}$/.test(oldPassword)) {
      setChangePwError("Please enter your current 4-digit PIN.");
      return;
    }
    if (!/^\d{4}$/.test(newMasterPassword)) {
      setChangePwError("PIN must be exactly 4 numeric digits.");
      return;
    }
    if (newMasterPassword !== confirmMasterPassword) {
      setChangePwError("PINs do not match.");
      return;
    }

    try {
      setIsChangingPw(true);
      await api.changePassword(hasExistingPin ? oldPassword : "", newMasterPassword);
      setIsChangePasswordOpen(false);
      resetPwModalFields();
      api.getAuthState().then(setAuthState).catch(() => {});
      toast({ message: "4-digit lock PIN saved", type: "success" });
    } catch (err) {
      setChangePwError(String(err));
    } finally {
      setIsChangingPw(false);
    }
  };

  const handleDisablePassword = async () => {
    setChangePwError("");
    if (authState?.has_account && !/^\d{4}$/.test(oldPassword)) {
      setChangePwError("Enter your current 4-digit PIN to disable password lock.");
      return;
    }
    try {
      setIsChangingPw(true);
      await api.disablePassword(oldPassword);
      setIsChangePasswordOpen(false);
      resetPwModalFields();
      api.getAuthState().then(setAuthState).catch(() => {});
      toast({ message: "PIN removed — 1-click lock active", type: "success" });
    } catch (err) {
      setChangePwError(String(err));
    } finally {
      setIsChangingPw(false);
    }
  };

  const handleRevealRecoveryKey = async () => {
    if (revealedRecoveryKey) {
      setRevealedRecoveryKey(null);
      return;
    }
    if (authState?.has_account) {
      setRecoveryPinError("");
      setRecoveryPinInput("");
      setIsRecoveryPinPromptOpen((prev) => !prev);
      return;
    }
    try {
      const code = await api.getRecoveryCode();
      setRevealedRecoveryKey(code);
    } catch (err) {
      alert({ title: "Error", message: String(err), type: "error" });
    }
  };

  const handleSubmitRecoveryPin = async (e: React.FormEvent) => {
    e.preventDefault();
    setRecoveryPinError("");
    if (!/^\d{4}$/.test(recoveryPinInput.trim())) {
      setRecoveryPinError("Enter your 4-digit PIN.");
      return;
    }
    try {
      setIsVerifyingRecoveryPin(true);
      const code = await api.getRecoveryCode(recoveryPinInput.trim());
      setRevealedRecoveryKey(code);
      setIsRecoveryPinPromptOpen(false);
      setRecoveryPinInput("");
    } catch (err) {
      setRecoveryPinError(String(err));
    } finally {
      setIsVerifyingRecoveryPin(false);
    }
  };

  const handleManualLock = async () => {
    try {
      if (onLockApp) {
        await onLockApp();
      } else {
        await api.setAppLocked(true);
        onSettingsUpdated({ ...formData });
      }
      toast({ message: "Workstation locked", type: "success" });
    } catch (err) {
      alert({ title: "Lock Error", message: String(err), type: "error" });
    }
  };

  useEffect(() => {
    if (gstSettings) {
      setGstForm(gstSettings);
      lastSavedGstRef.current = gstSettings;
    }
  }, [gstSettings]);

  useEffect(() => {
    if (settings) {
      lastSavedSettingsRef.current = settings;
      if (skipNextSettingsSyncRef.current) {
        skipNextSettingsSyncRef.current = false;
        return;
      }
      setFormData({
        ...settings,
        opening_cash: settings.opening_cash ?? 0,
        opening_bank: settings.opening_bank ?? 0,
        opening_balance_mode: settings.opening_balance_mode || "CASH",
        capital_cash: settings.capital_cash ?? 0,
        capital_bank: settings.capital_bank ?? 0,
        capital_mode: settings.capital_mode || "CASH",
        custom_payment_1_name: settings.custom_payment_1_name || "UPI",
        custom_payment_1_enabled: true,
        custom_payment_2_name: settings.custom_payment_2_name || "Bank Transfer",
        custom_payment_2_enabled: true,
        enable_delivery_charge: settings.enable_delivery_charge ?? true,
        delivery_charge_label: settings.delivery_charge_label || "Delivery Charge",
        delivery_charge_tax_rate: settings.delivery_charge_tax_rate ?? (isWindows ? 18 : 5),
        delivery_charge_sac: settings.delivery_charge_sac || "",
        enable_custom_charge: settings.enable_custom_charge ?? true,
        custom_charge_label: settings.custom_charge_label || "Service Charge",
        custom_charge_tax_rate: settings.custom_charge_tax_rate ?? (isWindows ? 18 : 5),
        custom_charge_sac: settings.custom_charge_sac || "",
        printer_type: settings.printer_type || "BROWSER_DIALOG",
        printer_target: settings.printer_target || "",
        paper_width: settings.paper_width || "80mm",
        auto_cut: settings.auto_cut ?? true,
        open_cash_drawer: settings.open_cash_drawer ?? false,
      });
    }
  }, [settings, isWindows]);

  const loadBackups = async () => {
    try {
      setLoadingBackups(true);
      const list = await api.listBackups();
      setBackups(list);
    } catch (err) {
      console.error("Failed to load backups:", err);
    } finally {
      setLoadingBackups(false);
    }
  };

  useEffect(() => {
    loadBackups();
  }, []);

  // Auto-save ONLY business profile input fields (debounced 900ms).
  // Merges strictly those fields onto lastSavedSettingsRef so unsubmitted edits
  // in other Settings sections are never silently saved.
  const scheduleBusinessAutoSave = () => {
    if (businessAutoSaveTimerRef.current) {
      clearTimeout(businessAutoSaveTimerRef.current);
    }
    businessAutoSaveTimerRef.current = setTimeout(async () => {
      const base = lastSavedSettingsRef.current;
      const latest = formDataRef.current;
      if (!base) return;
      if (!latest.business_name.trim()) return;
      try {
        setAutoSaving(true);
        const merged: Settings = {
          ...base,
          business_name: latest.business_name,
          tagline: latest.tagline,
          address: latest.address,
          phone: latest.phone,
          email: latest.email,
          tax_id: latest.tax_id,
        };
        const updated = await api.saveSettings(merged);
        lastSavedSettingsRef.current = updated;
        if (merged.currency_code === "INR" && lastSavedGstRef.current) {
          const baseGst = lastSavedGstRef.current;
          const upperTaxId = (merged.tax_id || "").trim().toUpperCase();
          const stateCode = upperTaxId.slice(0, 2);
          const foundState = INDIAN_STATES.find((s) => s.code === stateCode);
          const syncedGst = sanitizeGstSettings(
            {
              ...baseGst,
              gstin: upperTaxId || baseGst.gstin,
              state_code: foundState ? stateCode : baseGst.state_code,
              state_name: foundState ? foundState.name : baseGst.state_name,
              pan: upperTaxId.length >= 12 ? upperTaxId.slice(2, 12) : baseGst.pan,
              legal_name: !legalNameDirtyRef.current ? merged.business_name : baseGst.legal_name,
              trade_name: !tradeNameDirtyRef.current ? merged.business_name : baseGst.trade_name,
            },
            updated
          );
          await gstApi.saveGstSettings(syncedGst);
          lastSavedGstRef.current = syncedGst;
        }
        skipNextSettingsSyncRef.current = true;
        onSettingsUpdated(updated);
        setSaveSuccessText("Business details auto-saved to local database");
        setSaveSuccess(true);
        toast({ message: "Changes saved automatically", type: "success" });
        setTimeout(() => setSaveSuccess(false), 2600);
      } catch (err) {
        console.error("Business auto-save failed:", err);
      } finally {
        setAutoSaving(false);
      }
    }, 900);
  };

  const handleToggleTourButton = (next: boolean) => {
    setShowTourButton(next);
    try {
      localStorage.setItem("lynterminal_show_tour_btn", next ? "1" : "0");
    } catch {}
    window.dispatchEvent(new CustomEvent("lynterminal_tour_btn_updated", { detail: next }));
    toast({
      message: next ? "Changes saved — Tour button enabled on top bar" : "Changes saved — Tour button hidden from top bar",
      type: "success",
    });
  };

  const renderSectionSaveButton = (label = "Save") => (
    <button
      type="button"
      onClick={() => handleSubmit()}
      disabled={saving}
      className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-[11px] font-bold shadow-2xs transition apple-press cursor-pointer disabled:opacity-50 shrink-0"
    >
      <Save className="w-3 h-3 stroke-[2.5]" />
      <span>{saving ? "Saving..." : label}</span>
    </button>
  );

  const handleSubmit = async (e?: React.FormEvent) => {
    if (e) e.preventDefault();
    if (businessAutoSaveTimerRef.current) {
      clearTimeout(businessAutoSaveTimerRef.current);
      businessAutoSaveTimerRef.current = null;
    }
    const cleanCustom1 = (formData.custom_payment_1_name || "").trim() || "UPI";
    const cleanCustom2 = (formData.custom_payment_2_name || "").trim() || "Bank Transfer";
    const reservedTender = /^(cash|credit|credit card|udhaar|udhar|split)$/i;
    if (reservedTender.test(cleanCustom1) || reservedTender.test(cleanCustom2)) {
      alert({
        title: "Reserved Payment Label",
        message: "Payment button labels cannot be Cash, Credit, Credit Card, Udhaar, or Split because they affect ledger routing. Please use names like UPI, PhonePe, Google Pay, NEFT, or IMPS.",
        type: "warning",
      });
      return;
    }
    try {
      setSaving(true);
      const payload: Settings = {
        ...formData,
        custom_payment_1_name: cleanCustom1,
        custom_payment_1_enabled: true,
        custom_payment_2_name: cleanCustom2,
        custom_payment_2_enabled: true,
        currency_code: isWindows ? "INR" : formData.currency_code,
        currency_symbol: isWindows ? "₹" : formData.currency_symbol,
        tax_preset: isWindows
          ? formData.tax_preset === "NO_TAX"
            ? "NO_TAX"
            : "INDIA_GST"
          : formData.tax_preset,
        opening_cash: Number(formData.opening_cash) || 0,
        opening_bank: Number(formData.opening_bank) || 0,
        opening_balance_mode: formData.opening_balance_mode || "CASH",
        capital_cash: Number(formData.capital_cash) || 0,
        capital_bank: Number(formData.capital_bank) || 0,
        capital_mode: formData.capital_mode || "CASH",
        default_tax_rate: Number(formData.default_tax_rate) || 0,
        delivery_charge_label: (formData.delivery_charge_label || "").trim().slice(0, 32) || "Delivery Charge",
        delivery_charge_tax_rate: Math.min(28, Math.max(0, Number(formData.delivery_charge_tax_rate) || 0)),
        delivery_charge_sac: (formData.delivery_charge_sac || "").replace(/\D/g, "").slice(0, 6),
        custom_charge_label: (formData.custom_charge_label || "").trim().slice(0, 32) || "Service Charge",
        custom_charge_tax_rate: Math.min(28, Math.max(0, Number(formData.custom_charge_tax_rate) || 0)),
        custom_charge_sac: (formData.custom_charge_sac || "").replace(/\D/g, "").slice(0, 6),
        printer_type: formData.printer_type || "BROWSER_DIALOG",
        printer_target: (formData.printer_target || "").trim(),
        paper_width: formData.paper_width || "80mm",
        auto_cut: formData.auto_cut ?? true,
        open_cash_drawer: formData.open_cash_drawer ?? false,
      };
      const updated = await api.saveSettings(payload);
      if (formData.currency_code === "INR") {
        const syncedGstForm = {
          ...gstForm,
          gstin: gstForm.gstin.trim() || (payload.tax_id || "").trim().toUpperCase(),
          legal_name: !legalNameDirty ? payload.business_name : gstForm.legal_name,
          trade_name: !tradeNameDirty ? payload.business_name : gstForm.trade_name,
        };
        const savedGst = sanitizeGstSettings(syncedGstForm, updated);
        try {
          await gstApi.saveGstSettings(savedGst);
        } catch (error) {
          window.location.reload();
          throw new Error(`Store settings saved, but GST settings failed: ${String(error)}`);
        }
        setGstForm(savedGst);
        setLegalNameDirty(false);
        setTradeNameDirty(false);
      }
      setFormData(updated);
      lastSavedSettingsRef.current = updated;
      if (formData.currency_code === "INR") {
        lastSavedGstRef.current = sanitizeGstSettings(
          {
            ...gstForm,
            gstin: gstForm.gstin.trim() || (payload.tax_id || "").trim().toUpperCase(),
            legal_name: !legalNameDirty ? payload.business_name : gstForm.legal_name,
            trade_name: !tradeNameDirty ? payload.business_name : gstForm.trade_name,
          },
          updated
        );
      }
      onSettingsUpdated(updated);
      setSaveSuccessText("Changes saved successfully to local SQLite database");
      setSaveSuccess(true);
      toast({ message: "Changes saved successfully", type: "success" });
      setTimeout(() => setSaveSuccess(false), 3000);
    } catch (err) {
      alert({ title: "Settings Error", message: String(err), type: "error" });
    } finally {
      setSaving(false);
    }
  };

  const handleCurrencySelect = (currencyCode: string) => {
    if (isWindows) return;
    const found = COMMON_CURRENCIES.find((c) => c.code === currencyCode);
    if (!found) return;

    if (settings && found.code !== settings.currency_code) {
      setPendingCurrency(found);
      return;
    }

    setFormData((prev) => ({
      ...prev,
      currency_code: found.code,
      currency_symbol: found.symbol,
    }));
  };

  const confirmCurrencySwitch = async () => {
    if (!pendingCurrency) return;
    setIsResettingCurrency(true);

    try {
      const updated = await api.switchCurrencyAndResetData({
        new_currency_code: pendingCurrency.code,
        new_currency_symbol: pendingCurrency.symbol,
        preserve_catalog: preserveCatalogOnReset,
      });

      setFormData(updated);
      onSettingsUpdated(updated);
      setPendingCurrency(null);
      toast({ message: `Operating currency changed to ${pendingCurrency.name}`, type: "success" });
    } catch (err) {
      alert({ title: "Currency Switch Failed", message: String(err), type: "error" });
    } finally {
      setIsResettingCurrency(false);
    }
  };

  const handleTaxPresetSelect = (presetId: string) => {
    const allowedPresets = isWindows ? WINDOWS_INDIA_TAX_PRESETS : TAX_PRESETS;
    const preset = allowedPresets.find((p) => p.id === presetId);
    if (preset) {
      if (preset.id === "INDIA_GST" && !isWindows && settings && settings.currency_code !== "INR") {
        handleCurrencySelect("INR");
      }
      setFormData((prev) => ({
        ...prev,
        tax_preset: preset.id,
        tax_mode: preset.tax_mode,
        tax_name: preset.tax_name,
        default_tax_rate: preset.rate,
      }));
    }
  };

  const handleCreateManualBackup = async () => {
    try {
      setCreatingBackup(true);
      const res = await api.createBackup();
      setBackupSuccessMessage(`Created backup snapshot: ${res}`);
      toast({ message: "Database snapshot created safely in vault", type: "success" });
      setTimeout(() => setBackupSuccessMessage(""), 4000);
      await loadBackups();
    } catch (err) {
      alert({ title: "Backup Failed", message: String(err), type: "error" });
    } finally {
      setCreatingBackup(false);
    }
  };

  const handleRestoreBackup = async (backupPath: string) => {
    const info = backups.find((b) => b.filepath === backupPath);
    const label = info
      ? `${info.filename} (${displayDate(info.created_at)}, ${(info.size_bytes / 1024).toFixed(0)} KB)`
      : backupPath.split(/[/\\]/).pop() || backupPath;
    const ok = await confirm({
      title: "Restore Database Snapshot",
      message: `Replace "${settings?.business_name || "Current Store"}" data with snapshot ${label}? Current records will be backed up first and replaced.`,
      isDestructive: true,
      confirmText: "Restore Database",
    });

    if (ok) {
      try {
        await api.restoreBackup(backupPath);
        clearAllHeldBills();
        toast({ message: "Database restored successfully!", type: "success" });
        window.location.reload();
      } catch (err) {
        alert({ title: "Restore Failed", message: String(err), type: "error" });
      }
    }
  };

  return (
    <div className="space-y-6 max-w-4xl mx-auto select-none pb-12">
      
      {/* Top Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-4 border-b border-black/[0.07]">
        <div>
          <h1 className="text-xl sm:text-2xl font-bold tracking-tight text-[#1D1D1F]">
            Store Settings
          </h1>
          <p className="text-xs text-[#86868B] mt-0.5">
            Branding, international currencies, tax presets, register floats, and local backups
          </p>
        </div>

        <button
          onClick={() => handleSubmit()}
          disabled={saving}
          className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold shadow-xs transition apple-press cursor-pointer self-start sm:self-auto disabled:opacity-50"
        >
          <Save className="w-3.5 h-3.5 stroke-[2.5]" />
          <span>{saving ? "Saving..." : "Save Preferences"}</span>
        </button>
      </div>

      {saveSuccess && (
        <div className="p-3.5 rounded-2xl bg-emerald-50 border border-emerald-200/60 flex items-center gap-2 text-xs text-emerald-700 font-semibold">
          <CheckCircle className="w-4 h-4" />
          <span>{saveSuccessText}</span>
        </div>
      )}

      {/* Fast Category Filter Bar */}
      <div className="flex flex-wrap items-center gap-1.5 pb-1">
        {(
          [
            { id: "all", label: "All Sections" },
            { id: "store", label: "Store & Charges" },
            { id: "tax", label: "Currency & GST" },
            { id: "checkout", label: "Checkout & Printers" },
            { id: "capital", label: "Capital & Liquidity" },
            { id: "security", label: "Security & Backups" },
          ] as const
        ).map((tab) => (
          <button
            key={tab.id}
            type="button"
            onClick={() => setActiveCategory(tab.id)}
            className={`px-3 py-1.5 rounded-full text-xs font-semibold transition cursor-pointer ${
              activeCategory === tab.id
                ? "bg-[#1D1D1F] text-white shadow-2xs"
                : "bg-white border border-black/[0.08] text-[#6E6E73] hover:text-[#1D1D1F] hover:bg-[#FAFAFC]"
            }`}
          >
            {tab.label}
          </button>
        ))}
      </div>

      {showSection("store") && (
        <>
      {/* SECTION 1: Store Branding & Identification */}
      <div data-tour="settings-profile" className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2">
            <Building className="w-4 h-4 text-black" />
            <h2 className="text-sm font-semibold text-[#1D1D1F]">
              Store Profile & Branding
            </h2>
            <span className="text-[10px] font-semibold px-2 py-0.5 rounded-full bg-emerald-50 text-emerald-700 border border-emerald-200/60">
              {autoSaving ? "Saving..." : "Auto-saves"}
            </span>
          </div>
          {renderSectionSaveButton("Save")}
        </div>

        {/* Store Logo & Header Branding */}
        <div className="bg-[#F5F5F7] border border-black/[0.06] rounded-2xl p-4 flex flex-col sm:flex-row items-center gap-4">
          <div className="relative group shrink-0">
            <div className="w-20 h-20 rounded-2xl bg-white border border-black/[0.08] shadow-xs flex items-center justify-center overflow-hidden">
              {customLogo ? (
                <img src={customLogo} alt="Store Logo Preview" className="w-full h-full object-contain p-1" />
              ) : (
                <Building className="w-8 h-8 text-neutral-300" />
              )}
            </div>
            {customLogo && (
              <span className="absolute -bottom-1 -right-1 bg-emerald-500 text-white text-[9px] font-bold px-1.5 py-0.2 rounded-full border border-white">
                Active
              </span>
            )}
          </div>

          <div className="flex-1 text-center sm:text-left space-y-1">
            <div className="text-xs font-semibold text-[#1D1D1F] flex items-center justify-center sm:justify-start gap-1.5">
              <span>Store Logo & Receipt Branding</span>
              <span className="text-[10px] text-neutral-500 font-normal">(PNG, JPG, SVG or WebP)</span>
            </div>
            <p className="text-[11px] text-[#86868B]">
              Appears on your store header, POS screen, 80mm thermal receipts, and A4 tax invoices.
            </p>
            <div className="flex items-center justify-center sm:justify-start gap-2 pt-1">
              <input
                ref={fileInputRef}
                type="file"
                accept="image/*"
                className="hidden"
                onChange={(e) => {
                  if (e.target.files?.[0]) handleLogoFile(e.target.files[0]);
                }}
              />
              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                className="px-3 py-1.5 rounded-xl bg-white border border-black/[0.08] hover:bg-neutral-50 text-xs font-semibold text-black transition cursor-pointer shadow-2xs flex items-center gap-1.5"
              >
                <Upload className="w-3.5 h-3.5 text-neutral-600" />
                <span>Upload Logo</span>
              </button>

              <button
                type="button"
                onClick={() => {
                  window.dispatchEvent(new CustomEvent("lynterminal_open_image_paste"));
                }}
                className="px-3 py-1.5 rounded-xl bg-white border border-black/[0.08] hover:bg-neutral-50 text-xs font-semibold text-black transition cursor-pointer shadow-2xs flex items-center gap-1.5"
                title={`Paste image directly from clipboard (${formatShortcut("V")})`}
              >
                <span>Paste ({formatShortcut("V")})</span>
              </button>

              {customLogo && (
                <button
                  type="button"
                  onClick={handleRemoveLogo}
                  className="px-2.5 py-1.5 rounded-xl bg-white border border-red-200 hover:bg-red-50 text-xs font-semibold text-red-600 transition cursor-pointer shadow-2xs flex items-center gap-1"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                  <span>Remove</span>
                </button>
              )}
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Store / Business Name *
            </label>
            <input
              type="text"
              required
              value={formData.business_name}
              onChange={(e) => {
                const nextName = e.target.value;
                const prevName = formData.business_name;
                setFormData({ ...formData, business_name: nextName });
                setGstForm((prevGst) => ({
                  ...prevGst,
                  legal_name:
                    !prevGst.legal_name.trim() || prevGst.legal_name === prevName
                      ? nextName
                      : prevGst.legal_name,
                  trade_name:
                    !prevGst.trade_name.trim() || prevGst.trade_name === prevName
                      ? nextName
                      : prevGst.trade_name,
                }));
                scheduleBusinessAutoSave();
              }}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
            />
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Tagline / Subheading
            </label>
            <input
              type="text"
              value={formData.tagline}
              onChange={(e) => {
                setFormData({ ...formData, tagline: e.target.value });
                scheduleBusinessAutoSave();
              }}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
            />
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Store Address
            </label>
            <input
              type="text"
              value={formData.address}
              onChange={(e) => {
                setFormData({ ...formData, address: e.target.value });
                scheduleBusinessAutoSave();
              }}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
            />
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Phone Number
            </label>
            <input
              type="text"
              value={formData.phone}
              onChange={(e) => {
                setFormData({ ...formData, phone: e.target.value });
                scheduleBusinessAutoSave();
              }}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
            />
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Store Tax Registration ID
            </label>
            <input
              type="text"
              value={formData.tax_id}
              onChange={(e) => {
                const val = e.target.value;
                setFormData({ ...formData, tax_id: val });
                if (formData.currency_code === "INR") {
                  const upper = val.toUpperCase();
                  const stateCode = upper.slice(0, 2);
                  const foundState = INDIAN_STATES.find((s) => s.code === stateCode);
                  setGstForm((prev) => ({
                    ...prev,
                    gstin: upper,
                    state_code: foundState ? stateCode : prev.state_code,
                    state_name: foundState ? foundState.name : prev.state_name,
                    pan: upper.length >= 12 ? upper.slice(2, 12) : prev.pan,
                  }));
                }
                scheduleBusinessAutoSave();
              }}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-mono font-medium focus:outline-none focus:border-black"
            />
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 items-center">
          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Store Email
            </label>
            <input
              type="email"
              placeholder="billing@store.com"
              value={formData.email || ""}
              onChange={(e) => {
                setFormData({ ...formData, email: e.target.value });
                scheduleBusinessAutoSave();
              }}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
            />
          </div>
          <label className="flex items-center justify-between p-3 rounded-xl bg-[#F5F5F7] border border-black/[0.06] cursor-pointer mt-4 sm:mt-0">
            <div>
              <div className="text-xs font-semibold text-[#1D1D1F]">Multi-Godown / Store Locations</div>
              <div className="text-[10px] text-[#86868B]">Track inventory across multiple warehouses</div>
            </div>
            <input
              type="checkbox"
              checked={formData.enable_godowns ?? true}
              onChange={(e) => setFormData({ ...formData, enable_godowns: e.target.checked })}
              className="w-4 h-4 accent-[#132340] cursor-pointer"
            />
          </label>
        </div>
      </div>

      {/* SECTION 1.2: Guided Tour & First-Run Walkthrough */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="w-9 h-9 rounded-xl bg-[#FFB547]/15 text-[#9A5B00] flex items-center justify-center shrink-0">
            <Compass className="w-4 h-4 stroke-[2.2]" />
          </div>
          <div>
            <h2 className="text-sm font-semibold text-[#1D1D1F]">
              Interactive Walkthrough &amp; Tour Button
            </h2>
            <p className="text-[11px] text-[#86868B] mt-0.5">
              Keep the quick Tour button visible on the top bar until you choose to hide it.
            </p>
          </div>
        </div>
        <div className="flex items-center gap-3 shrink-0">
          <label className="inline-flex items-center gap-2 cursor-pointer">
            <span className="text-xs font-semibold text-[#1D1D1F]">
              {showTourButton ? "Shown" : "Hidden"}
            </span>
            <input
              type="checkbox"
              checked={showTourButton}
              onChange={(e) => handleToggleTourButton(e.target.checked)}
              className="sr-only peer"
            />
            <div className="relative w-11 h-6 bg-black/[0.15] rounded-full peer peer-checked:bg-[#132340] after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:rounded-full after:h-5 after:w-5 after:transition-transform peer-checked:after:translate-x-full"></div>
          </label>
          <button
            type="button"
            onClick={() => window.dispatchEvent(new CustomEvent("lynterminal_start_tour"))}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-[#F5F5F7] hover:bg-black/[0.08] border border-black/[0.08] text-xs font-semibold text-[#1D1D1F] transition cursor-pointer"
          >
            <Compass className="w-3.5 h-3.5" />
            <span>Replay Tour</span>
          </button>
        </div>
      </div>

      {/* SECTION 1.5: POS Additional Charges */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2">
            <Receipt className="w-4 h-4 text-black" />
            <div>
              <h2 className="text-sm font-semibold text-[#1D1D1F]">POS Additional Charges</h2>
              <p className="text-[10px] text-[#86868B]">Optional delivery and service lines appear in Standard POS and GST POS.</p>
            </div>
          </div>
          {renderSectionSaveButton("Save")}
        </div>
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-4">
          <div className="rounded-2xl border border-black/[0.08] p-4 space-y-3">
            <label className="flex items-center justify-between gap-3">
              <span className="text-xs font-semibold">Show delivery charge</span>
              <input type="checkbox" checked={formData.enable_delivery_charge ?? true} onChange={(e) => setFormData({ ...formData, enable_delivery_charge: e.target.checked })} className="w-4 h-4 accent-[#132340]" />
            </label>
            <label className="block text-[11px] font-medium">Button and invoice label
              <input value={formData.delivery_charge_label || ""} onChange={(e) => setFormData({ ...formData, delivery_charge_label: e.target.value })} maxLength={32} className="mt-1 w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs" />
            </label>
            <div className="grid grid-cols-2 gap-3">
              <label className="block text-[11px] font-medium">GST rate (%)
                <input type="number" min="0" max="28" step="0.01" value={formData.delivery_charge_tax_rate ?? 0} onChange={(e) => setFormData({ ...formData, delivery_charge_tax_rate: Number(e.target.value) || 0 })} className="mt-1 w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs" />
              </label>
              <label className="block text-[11px] font-medium">SAC code
                <input value={formData.delivery_charge_sac || ""} onChange={(e) => setFormData({ ...formData, delivery_charge_sac: e.target.value.replace(/\D/g, "").slice(0, 6) })} inputMode="numeric" placeholder="6 digits" className="mt-1 w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs" />
              </label>
            </div>
          </div>
          <div className="rounded-2xl border border-black/[0.08] p-4 space-y-3">
            <label className="flex items-center justify-between gap-3">
              <span className="text-xs font-semibold">Show custom service charge</span>
              <input type="checkbox" checked={formData.enable_custom_charge ?? true} onChange={(e) => setFormData({ ...formData, enable_custom_charge: e.target.checked })} className="w-4 h-4 accent-[#132340]" />
            </label>
            <label className="block text-[11px] font-medium">Button and invoice label
              <input value={formData.custom_charge_label || ""} onChange={(e) => setFormData({ ...formData, custom_charge_label: e.target.value })} maxLength={32} className="mt-1 w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs" />
            </label>
            <div className="grid grid-cols-2 gap-3">
              <label className="block text-[11px] font-medium">GST rate (%)
                <input type="number" min="0" max="28" step="0.01" value={formData.custom_charge_tax_rate ?? 0} onChange={(e) => setFormData({ ...formData, custom_charge_tax_rate: Number(e.target.value) || 0 })} className="mt-1 w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs" />
              </label>
              <label className="block text-[11px] font-medium">SAC code
                <input value={formData.custom_charge_sac || ""} onChange={(e) => setFormData({ ...formData, custom_charge_sac: e.target.value.replace(/\D/g, "").slice(0, 6) })} inputMode="numeric" placeholder="6 digits" className="mt-1 w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs" />
              </label>
            </div>
          </div>
        </div>
        <p className="text-[10px] text-amber-700">Set the correct GST rate and SAC for each service with your tax adviser. A taxable charge needs a valid six-digit SAC before GST POS can save it.</p>
      </div>
        </>
      )}

      {showSection("tax") && (
        <>
      {/* SECTION 2: Currency & International Tax Presets */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2">
            <Globe className="w-4 h-4 text-black" />
            <h2 className="text-sm font-semibold text-[#1D1D1F]">
              Operating Currency & Tax Engine
            </h2>
          </div>
          {renderSectionSaveButton("Save")}
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Primary Currency
            </label>
            {isWindows ? (
              <div className="flex items-center justify-between px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs">
                <div className="flex items-center gap-2 font-semibold text-[#1D1D1F]">
                  <span className="font-mono font-bold">₹</span>
                  <span>Indian Rupee (INR)</span>
                </div>
                <span className="inline-flex items-center gap-1 text-[10px] font-semibold text-[#6E6E73]">
                  <Lock className="w-3 h-3" />
                  Windows India Edition
                </span>
              </div>
            ) : (
              <AppleSelect
                value={formData.currency_code}
                onChange={(code) => handleCurrencySelect(code)}
                options={COMMON_CURRENCIES.map((c) => ({
                  value: c.code,
                  label: c.name,
                  sublabel: `${c.code} · ${c.symbol}`,
                }))}
              />
            )}
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              {isWindows ? "India Tax Preset" : "International Tax Preset"}
            </label>
            <AppleSelect
              value={isWindows && formData.tax_preset !== "NO_TAX" ? "INDIA_GST" : formData.tax_preset}
              onChange={(presetId) => handleTaxPresetSelect(presetId)}
              options={(isWindows ? WINDOWS_INDIA_TAX_PRESETS : TAX_PRESETS).map((p) => ({
                value: p.id,
                label: p.name,
                sublabel: `${p.rate}% · ${p.tax_name}`,
              }))}
            />
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Tax Name
            </label>
            <input
              type="text"
              value={formData.tax_name}
              onChange={(e) => setFormData({ ...formData, tax_name: e.target.value })}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
            />
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Default Tax Rate (%)
            </label>
            <input
              type="number"
              step="0.01"
              value={formData.default_tax_rate}
              onChange={(e) => setFormData({ ...formData, default_tax_rate: parseFloat(e.target.value) || 0 })}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-mono font-bold focus:outline-none focus:border-black"
            />
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Tax Mode
            </label>
            <AppleSelect
              value={formData.tax_mode}
              onChange={(mode) => setFormData({ ...formData, tax_mode: mode as any })}
              options={[
                { value: "EXCLUSIVE", label: "Exclusive (Added at Checkout)", sublabel: "Item price does not include tax" },
                { value: "INCLUSIVE", label: "Inclusive (Built into Shelf Price)", sublabel: "Tax is reverse-calculated from price" },
              ]}
            />
            <label className="mt-3 flex items-center gap-2 text-xs text-[#1D1D1F]">
              <input type="checkbox" checked={formData.show_tax_on_invoice ?? true} onChange={(e) => setFormData({ ...formData, show_tax_on_invoice: e.target.checked })} className="accent-[#132340]" />
              Show tax breakdown on Standard POS bills
            </label>
          </div>
        </div>
      </div>

      {/* INDIAN GST & STATUTORY ACCOUNTING (Visible ONLY when active currency is INR) */}
      {formData.currency_code === "INR" && (
        <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4 border border-[#FF9500]/30 bg-white">
          <div className="flex items-center justify-between border-b border-black/[0.06] pb-3">
            <div className="flex items-center gap-2.5">
              <div className="w-8 h-8 rounded-xl bg-[#FF9500]/10 text-[#FF9500] flex items-center justify-center">
                <ShieldCheck className="w-4 h-4 stroke-[2.2]" />
              </div>
              <div>
                <div className="flex items-center gap-2">
                  <h2 className="text-sm font-semibold text-[#1D1D1F]">
                    India GST &amp; Statutory Accounting
                  </h2>
                  <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-[#FF9500]/10 text-[#FF9500] uppercase tracking-wide">
                    Rule 46 CGST
                  </span>
                </div>
                <p className="text-[11px] text-[#86868B] mt-0.5">
                  Optional GST engine for INR currency: CGST, SGST, IGST tax breakdown, HSN/SAC codes &amp; statutory accounting gateway
                </p>
              </div>
            </div>

            {/* Apple Styled Toggle Switch */}
            <div className="flex items-center gap-2.5 shrink-0">
            <div data-tour="settings-gst-toggle" className="flex items-center gap-2.5 rounded-full px-2.5 py-1.5 bg-white">
              <span className="text-xs font-semibold text-[#1D1D1F]">
                {gstForm.is_enabled ? "Enabled" : "Disabled"}
              </span>
              <label className="relative inline-flex items-center cursor-pointer">
                <input
                  type="checkbox"
                  checked={gstForm.is_enabled}
                  onChange={async (e) => {
                    const val = e.target.checked;
                    const updatedGst = { ...gstForm, is_enabled: val };
                    try {
                      const nextSettings: Settings = val
                        ? {
                            ...formData,
                            tax_preset: "INDIA_GST",
                            tax_name: "GST",
                            default_tax_rate: formData.default_tax_rate > 0 ? formData.default_tax_rate : 18,
                            tax_mode: "INCLUSIVE",
                            show_tax_on_invoice: true,
                          }
                        : { ...formData, tax_preset: "NO_TAX", tax_name: "Tax", default_tax_rate: 0, show_tax_on_invoice: false };
                      const savedSettings = await api.saveSettings(nextSettings);
                      try {
                        await gstApi.saveGstSettings(sanitizeGstSettings(updatedGst, savedSettings));
                      } catch (error) {
                        window.location.reload();
                        throw new Error(`Tax settings saved, but GST settings failed: ${String(error)}`);
                      }
                      setFormData(savedSettings);
                      lastSavedSettingsRef.current = savedSettings;
                      setGstForm(updatedGst);
                      lastSavedGstRef.current = sanitizeGstSettings(updatedGst, savedSettings);
                      setSaveSuccessText(val ? "Changes saved — India GST mode enabled" : "Changes saved — India GST mode disabled");
                      setSaveSuccess(true);
                      setTimeout(() => setSaveSuccess(false), 2600);
                      toast({
                        message: val ? "Changes saved — India GST mode enabled" : "Changes saved — India GST mode disabled",
                        type: "success",
                      });
                      skipNextSettingsSyncRef.current = true;
                      onSettingsUpdated(savedSettings);
                    } catch (err) {
                      alert({ title: "GST Update Failed", message: String(err), type: "error" });
                    }
                  }}
                  className="sr-only peer"
                />
                  <div className="w-11 h-6 bg-black/[0.15] peer-focus:outline-none rounded-full peer peer-checked:after:translate-x-full peer-checked:after:border-white after:content-[''] after:absolute after:top-[2px] after:left-[2px] after:bg-white after:border-gray-300 after:border after:rounded-full after:h-5 after:w-5 after:transition-transform peer-checked:bg-[#FF9500]"></div>
              </label>
            </div>
            {renderSectionSaveButton("Save")}
            </div>
          </div>

          {gstForm.is_enabled && (
            <div className="space-y-4 pt-1">

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                Supplier GSTIN (15 Digits)
              </label>
              <input
                type="text"
                maxLength={15}
                value={gstForm.gstin}
                onChange={(e) => {
                  const val = e.target.value.toUpperCase();
                  const stateCode = val.slice(0, 2);
                  const pan = val.length >= 12 ? val.slice(2, 12) : gstForm.pan;
                  const foundState = INDIAN_STATES.find((s) => s.code === stateCode);
                  setFormData((prev) => ({ ...prev, tax_id: val }));
                  setGstForm((prev) => ({
                    ...prev,
                    gstin: val,
                    state_code: stateCode || prev.state_code,
                    state_name: foundState ? foundState.name : prev.state_name,
                    pan: pan || prev.pan,
                  }));
                }}
                placeholder="27AAAAA0000A1Z5"
                className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-bold focus:outline-none focus:border-[#FF9500]"
              />
              <span className="text-[10px] text-neutral-400 mt-1 block">
                Auto-syncs 2-digit State Code and PAN
              </span>
            </div>

            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                Legal Registered Name
              </label>
              <input
                type="text"
                value={gstForm.legal_name}
                onChange={(e) => {
                  setLegalNameDirty(true);
                  setGstForm({ ...gstForm, legal_name: e.target.value });
                }}
                placeholder="e.g. Acme Retail Pvt Ltd"
                className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-medium focus:outline-none focus:border-[#FF9500]"
              />
            </div>

            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                Trade Name
              </label>
              <input
                type="text"
                value={gstForm.trade_name}
                onChange={(e) => {
                  setTradeNameDirty(true);
                  setGstForm({ ...gstForm, trade_name: e.target.value });
                }}
                placeholder="e.g. Acme Supermarket"
                className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-medium focus:outline-none focus:border-[#FF9500]"
              />
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                Place of Supply State ({gstForm.state_code})
              </label>
              <AppleSelect
                value={gstForm.state_code}
                onChange={(code) => {
                  const found = INDIAN_STATES.find((s) => s.code === code);
                  if (found) {
                    setGstForm({ ...gstForm, state_code: found.code, state_name: found.name });
                  }
                }}
                options={INDIAN_STATES.map((s) => ({
                  value: s.code,
                  label: `${s.code} - ${s.name}`,
                  sublabel: s.isUnionTerritory ? "Union Territory" : "State",
                }))}
              />
            </div>

            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                Permanent Account Number (PAN)
              </label>
              <input
                type="text"
                maxLength={10}
                value={gstForm.pan}
                onChange={(e) => setGstForm({ ...gstForm, pan: e.target.value.toUpperCase() })}
                placeholder="AABCU9603R"
                className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-bold focus:outline-none focus:border-[#FF9500]"
              />
            </div>

            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                E-Way Bill Threshold (₹)
              </label>
              <input
                type="number"
                value={gstForm.eway_bill_threshold}
                onChange={(e) => {
                  const parsed = parseFloat(e.target.value);
                  setGstForm({ ...gstForm, eway_bill_threshold: Number.isNaN(parsed) ? 50000 : Math.max(0, parsed) });
                }}
                className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-bold focus:outline-none focus:border-[#FF9500]"
              />
            </div>
          </div>

          <div className="border-t border-black/[0.06] pt-3">
            <h3 className="text-xs font-bold text-neutral-800 mb-2">
              Bank Details for Tax Invoices & UPI QR
            </h3>
            <div className="grid grid-cols-1 sm:grid-cols-4 gap-4">
              <div>
                <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                  Bank Name
                </label>
                <input
                  type="text"
                  value={gstForm.bank_name}
                  onChange={(e) => setGstForm({ ...gstForm, bank_name: e.target.value })}
                  placeholder="e.g. HDFC Bank"
                  className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-medium focus:outline-none focus:border-[#FF9500]"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                  Bank Account Number
                </label>
                <input
                  type="text"
                  value={gstForm.bank_account_no}
                  onChange={(e) => setGstForm({ ...gstForm, bank_account_no: e.target.value })}
                  placeholder="50200012345678"
                  className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-bold focus:outline-none focus:border-[#FF9500]"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                  Bank IFSC Code
                </label>
                <input
                  type="text"
                  maxLength={11}
                  value={gstForm.bank_ifsc}
                  onChange={(e) => setGstForm({ ...gstForm, bank_ifsc: e.target.value.toUpperCase() })}
                  placeholder="HDFC0000128"
                  className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-bold focus:outline-none focus:border-[#FF9500]"
                />
              </div>

              <div>
                <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                  Merchant UPI ID
                </label>
                <input
                  type="text"
                  value={gstForm.upi_id}
                  onChange={(e) => setGstForm({ ...gstForm, upi_id: e.target.value })}
                  placeholder="merchant@okhdfcbank"
                  className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-medium focus:outline-none focus:border-[#FF9500]"
                />
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  )}
        </>
      )}

      {showSection("checkout") && (
        <>
      {/* SECTION: Payment Methods & Custom Gateways */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4">
        <div className="flex items-center justify-between border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center border border-black/10">
              <Receipt className="w-4 h-4 stroke-[2.2]" />
            </div>
            <div>
              <h2 className="text-sm font-semibold text-[#1D1D1F]">
                Payment Methods &amp; Custom Checkout Gateways
              </h2>
              <p className="text-[11px] text-[#86868B]">
                Configure standard Cash/Card and up to 2 customized payment methods for POS counter checkout
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-black/5 text-black border border-black/10">
              POS Gateways
            </span>
            {renderSectionSaveButton("Save")}
          </div>
        </div>

        {/* Default Methods */}
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
          <div className="p-3.5 rounded-2xl bg-[#F5F5F7] border border-black/[0.05] flex items-center justify-between">
            <div className="flex items-center gap-2.5">
              <span className="w-8 h-8 rounded-xl bg-emerald-500/10 text-emerald-600 flex items-center justify-center font-bold text-xs">
                💵
              </span>
              <div>
                <span className="text-xs font-bold text-[#1D1D1F] block">Cash</span>
                <span className="text-[10px] text-[#86868B]">Physical register drawer float</span>
              </div>
            </div>
            <span className="text-[10px] font-semibold text-emerald-600 bg-emerald-50 px-2 py-0.5 rounded-full border border-emerald-200/40">
              Default (Always On)
            </span>
          </div>

          <div className="p-3.5 rounded-2xl bg-[#F5F5F7] border border-black/[0.05] flex items-center justify-between">
            <div className="flex items-center gap-2.5">
              <span className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center font-bold text-xs">
                💳
              </span>
              <div>
                <span className="text-xs font-bold text-[#1D1D1F] block">Card / Terminal</span>
                <span className="text-[10px] text-[#86868B]">Swipe, chip &amp; contactless terminal</span>
              </div>
            </div>
            <span className="text-[10px] font-semibold text-black bg-black/5 px-2 py-0.5 rounded-full border border-black/10">
              Default (Always On)
            </span>
          </div>
        </div>

        {/* 2 Customizable Payment Methods */}
        <div className="pt-2 border-t border-black/[0.05] space-y-3">
          <h3 className="text-xs font-bold text-[#1D1D1F]">
            Customizable Payment Methods
          </h3>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
            {/* Custom Payment 1 (Always On · Editable Label) */}
            <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div>
                  <span className="text-xs font-bold text-[#1D1D1F] block">
                    UPI / Digital Wallet
                  </span>
                  <span className="text-[10px] text-[#86868B]">
                    Rename to PhonePe, Google Pay, Paytm, PayPay, etc.
                  </span>
                </div>
                <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-50 text-emerald-700 border border-emerald-200 whitespace-nowrap shrink-0">
                  Default (Always On)
                </span>
              </div>

              <div>
                <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                  Button Label
                </label>
                <input
                  type="text"
                  placeholder="e.g. UPI, PhonePe, Google Pay"
                  value={formData.custom_payment_1_name || ""}
                  onChange={(e) =>
                    setFormData({
                      ...formData,
                      custom_payment_1_name: e.target.value,
                    })
                  }
                  className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-medium focus:outline-none focus:border-black"
                />
              </div>
            </div>

            {/* Custom Payment 2 (Always On · Editable Label) */}
            <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div>
                  <span className="text-xs font-bold text-[#1D1D1F] block">
                    Bank Transfer
                  </span>
                  <span className="text-[10px] text-[#86868B]">
                    Rename to NEFT, IMPS, Wire, Cheque, etc.
                  </span>
                </div>
                <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-emerald-50 text-emerald-700 border border-emerald-200 whitespace-nowrap shrink-0">
                  Default (Always On)
                </span>
              </div>

              <div>
                <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                  Button Label
                </label>
                <input
                  type="text"
                  placeholder="e.g. Bank Transfer, NEFT, IMPS"
                  value={formData.custom_payment_2_name || ""}
                  onChange={(e) =>
                    setFormData({
                      ...formData,
                      custom_payment_2_name: e.target.value,
                    })
                  }
                  className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-medium focus:outline-none focus:border-black"
                />
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* SECTION 3: Receipt Formatting, Printers & Hardware Defaults */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-5">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2">
            <Printer className="w-4 h-4 text-black" />
            <div>
              <h2 className="text-sm font-semibold text-[#1D1D1F]">
                Hardware Printers, Cash Drawer &amp; Receipt Defaults
              </h2>
              <p className="text-[11px] text-[#86868B]">
                Supports 58mm / 80mm ESC/POS Thermal Printers (USB, Serial, LAN 9100, OS Spooler) &amp; A4 Desktop Printers
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={scanHardwarePrinters}
              disabled={isScanningPrinters}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.1] bg-white hover:bg-[#F5F5F7] text-xs font-semibold text-[#1D1D1F] transition cursor-pointer disabled:opacity-50"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${isScanningPrinters ? "animate-spin" : ""}`} />
              <span>{isScanningPrinters ? "Scanning..." : "Scan Printers"}</span>
            </button>
            <button
              type="button"
              disabled={isTestingPrinter}
              onClick={async () => {
                try {
                  setIsTestingPrinter(true);
                  const mode = formData.printer_type || "BROWSER_DIALOG";
                  const pw = formData.paper_width || "80mm";
                  if (mode === "BROWSER_DIALOG") {
                    const { jsPDF } = await import("jspdf");
                    const isA4 = pw === "A4";
                    const w = isA4 ? 210 : pw === "58mm" ? 58 : 80;
                    const h = isA4 ? 297 : 100;
                    const pdf = new jsPDF({
                      orientation: "portrait",
                      unit: "mm",
                      format: isA4 ? "a4" : [w, h],
                    });
                    pdf.setFont("helvetica", "bold");
                    pdf.setFontSize(isA4 ? 16 : 11);
                    pdf.text(formData.business_name || "LynTerminal Store", w / 2, isA4 ? 24 : 12, { align: "center" });
                    pdf.setFont("helvetica", "normal");
                    pdf.setFontSize(isA4 ? 11 : 8);
                    pdf.text(`Printer Alignment Test (${pw})`, w / 2, isA4 ? 34 : 20, { align: "center" });
                    pdf.text("Test Item x 1  |  Total: 118.00", w / 2, isA4 ? 44 : 28, { align: "center" });
                    pdf.text(`Powered by LynTerminal ${APP_VERSION_TAG}`, w / 2, isA4 ? 56 : 38, { align: "center" });
                    const printed = await printPdfDocument(pdf);
                    if (!printed) {
                      printAlignmentTestSlip({
                        businessName: formData.business_name || "LynTerminal Store",
                        paperWidth: pw,
                        versionTag: APP_VERSION_TAG,
                      });
                    }
                    toast({ message: `Opened system print dialog (${pw} test slip).`, type: "success" });
                    return;
                  }
                  const msg = await api.testPrintReceipt({
                    printerType: mode,
                    printerTarget: formData.printer_target || "",
                    paperWidth: pw,
                    autoCut: formData.auto_cut ?? true,
                    openCashDrawerFlag: formData.open_cash_drawer ?? false,
                  });
                  toast({ message: msg, type: "success" });
                } catch (err) {
                  alert({ title: "Test Print", message: String(err), type: "warning" });
                } finally {
                  setIsTestingPrinter(false);
                }
              }}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold transition cursor-pointer disabled:opacity-50"
            >
              <Printer className="w-3.5 h-3.5" />
              <span>{isTestingPrinter ? "Printing..." : "Test Print"}</span>
            </button>
            <button
              type="button"
              disabled={isOpeningDrawer}
              onClick={async () => {
                try {
                  setIsOpeningDrawer(true);
                  const msg = await api.openCashDrawer({
                    printerType: formData.printer_type || "BROWSER_DIALOG",
                    printerTarget: formData.printer_target || "",
                  });
                  toast({ message: msg, type: "success" });
                } catch (err) {
                  alert({ title: "Cash Drawer", message: String(err), type: "warning" });
                } finally {
                  setIsOpeningDrawer(false);
                }
              }}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.1] bg-[#F5F5F7] hover:bg-black/[0.08] text-xs font-bold text-[#1D1D1F] transition cursor-pointer disabled:opacity-50"
            >
              <span>{isOpeningDrawer ? "Opening..." : "Open Drawer"}</span>
            </button>
            {renderSectionSaveButton("Save")}
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Printer Connection Mode
            </label>
            <select
              value={formData.printer_type || "BROWSER_DIALOG"}
              onChange={(e) =>
                setFormData({
                  ...formData,
                  printer_type: e.target.value as Settings["printer_type"],
                })
              }
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-semibold text-[#1D1D1F] focus:outline-none focus:border-black"
            >
              <option value="BROWSER_DIALOG">System / PDF Print Dialog</option>
              <option value="OS_SPOOLER">OS Thermal Spooler (Raw USB / Bluetooth / Windows / CUPS)</option>
              <option value="NETWORK_9100">Ethernet / Wi-Fi Thermal Printer (TCP Port 9100)</option>
              <option value="SERIAL">Serial / COM Port (COMx / /dev/ttyUSB0 / /dev/cu.usbserial-*)</option>
              <option value="USB_RAW">Direct USB Device (/dev/usb/lp0 or Raw Queue)</option>
            </select>
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Printer Target (Name / IP:9100 / Port)
            </label>
            <input
              type="text"
              placeholder={
                formData.printer_type === "NETWORK_9100"
                  ? "192.168.1.100:9100"
                  : formData.printer_type === "SERIAL"
                  ? "COM3, /dev/ttyUSB0, or /dev/cu.usbserial-0001"
                  : formData.printer_type === "USB_RAW"
                  ? "/dev/usb/lp0 or Printer Name"
                  : "Select or type printer name..."
              }
              value={formData.printer_target || ""}
              onChange={(e) => setFormData({ ...formData, printer_target: e.target.value })}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-mono font-medium focus:outline-none focus:border-black"
            />
            {discoveredPrinters.length > 0 && (
              <select
                value=""
                onChange={(e) => {
                  const idx = Number(e.target.value);
                  const chosen = Number.isInteger(idx) ? discoveredPrinters[idx] : undefined;
                  if (chosen) {
                    setFormData({
                      ...formData,
                      printer_type: chosen.printer_type,
                      printer_target: chosen.target,
                    });
                  }
                }}
                className="w-full mt-1.5 px-2.5 py-1.5 rounded-lg border border-black/[0.08] bg-white text-[11px] text-[#6E6E73] focus:outline-none"
              >
                <option value="">Quick-pick detected device ({formatQuantity(discoveredPrinters.length)})...</option>
                {discoveredPrinters.map((d, idx) => (
                  <option key={`${d.printer_type}-${d.target}-${idx}`} value={String(idx)}>
                    {d.name} [{d.printer_type}]{d.is_default ? " ★" : ""}
                  </option>
                ))}
              </select>
            )}
          </div>

          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Default Paper Width
            </label>
            <div className="grid grid-cols-3 gap-1.5 bg-[#F5F5F7] p-1 rounded-xl border border-black/[0.06]">
              {(["58mm", "80mm", "A4"] as const).map((pw) => (
                <button
                  key={pw}
                  type="button"
                  onClick={() => setFormData({ ...formData, paper_width: pw })}
                  className={`py-1.5 rounded-lg text-xs font-bold transition cursor-pointer ${
                    (formData.paper_width || "80mm") === pw
                      ? "bg-white text-black shadow-xs"
                      : "text-[#6E6E73] hover:text-black"
                  }`}
                >
                  {pw}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 pt-1">
          <label className="p-3 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] flex items-center justify-between gap-2 cursor-pointer">
            <div>
              <span className="text-xs font-semibold text-[#1D1D1F] block">Preview After Sale</span>
              <span className="text-[10px] text-[#86868B]">Open receipt modal at checkout</span>
            </div>
            <input
              type="checkbox"
              checked={formData.preview_after_sale || false}
              onChange={(e) => setFormData({ ...formData, preview_after_sale: e.target.checked })}
              className="w-4 h-4 accent-[#132340] cursor-pointer"
            />
          </label>

          <label className="p-3 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] flex items-center justify-between gap-2 cursor-pointer">
            <div>
              <span className="text-xs font-semibold text-[#1D1D1F] block">Auto-Print Receipt</span>
              <span className="text-[10px] text-[#86868B]">Silent ESC/POS print on sale</span>
            </div>
            <input
              type="checkbox"
              checked={formData.auto_print || false}
              onChange={(e) => setFormData({ ...formData, auto_print: e.target.checked })}
              className="w-4 h-4 accent-[#132340] cursor-pointer"
            />
          </label>

          <label className="p-3 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] flex items-center justify-between gap-2 cursor-pointer">
            <div>
              <span className="text-xs font-semibold text-[#1D1D1F] block">Thermal Auto-Cut</span>
              <span className="text-[10px] text-[#86868B]">Send GS V 66 cutter command</span>
            </div>
            <input
              type="checkbox"
              checked={formData.auto_cut ?? true}
              onChange={(e) => setFormData({ ...formData, auto_cut: e.target.checked })}
              className="w-4 h-4 accent-[#132340] cursor-pointer"
            />
          </label>

          <label className="p-3 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] flex items-center justify-between gap-2 cursor-pointer">
            <div>
              <span className="text-xs font-semibold text-[#1D1D1F] block">Open Cash Drawer</span>
              <span className="text-[10px] text-[#86868B]">RJ11 kick pulse after print</span>
            </div>
            <input
              type="checkbox"
              checked={formData.open_cash_drawer || false}
              onChange={(e) => setFormData({ ...formData, open_cash_drawer: e.target.checked })}
              className="w-4 h-4 accent-[#132340] cursor-pointer"
            />
          </label>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
          <div>
            <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
              Invoice Prefix
            </label>
            <input
              type="text"
              value={formData.invoice_prefix}
              onChange={(e) => setFormData({ ...formData, invoice_prefix: e.target.value })}
              className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-mono font-medium focus:outline-none focus:border-black"
            />
          </div>

        </div>

        <div>
          <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
            Receipt Terms &amp; Conditions Footer
          </label>
          <textarea
            rows={2}
            value={formData.terms_and_conditions}
            onChange={(e) => setFormData({ ...formData, terms_and_conditions: e.target.value })}
            className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-[#F5F5F7] text-xs font-medium focus:outline-none focus:border-black"
          />
        </div>
      </div>
        </>
      )}

      {/* SECTION: Capital & Liquidity Management */}
      {showSection("capital") && (
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-6">
        <div className="flex flex-wrap items-center justify-between border-b border-black/[0.06] pb-3 gap-3">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center shrink-0 border border-black/10">
              <Coins className="w-4 h-4 stroke-[2.2]" />
            </div>
            <div>
              <h2 className="text-sm font-semibold text-[#1D1D1F]">
                Capital & Liquidity Management
              </h2>
              <p className="text-[11px] text-[#86868B]">
                Opening register float, owner equity allocation & instant money movement
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setIsManageMoneyOpen(true)}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-[#F5F5F7] hover:bg-black/[0.08] border border-black/[0.08] text-[#1D1D1F] text-xs font-bold shadow-2xs transition apple-press cursor-pointer"
            >
              <Coins className="w-3.5 h-3.5 stroke-[2.2]" />
              <span>Manage Money</span>
            </button>
            {renderSectionSaveButton("Save")}
          </div>
        </div>

        <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
          {/* Card 1: Starting Opening Balance */}
          <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] space-y-4">
            <div className="flex items-center justify-between">
              <div>
                <h3 className="text-xs font-bold text-[#1D1D1F]">
                  Starting Opening Balance
                </h3>
                <p className="text-[11px] text-[#86868B] mt-0.5">
                  Initial register float or starting bank funds on Day 1.
                </p>
              </div>
              <span className="text-xs font-mono font-bold text-black bg-black/5 px-2 py-0.5 rounded-lg border border-black/10">
                Total: {currencySymbol}{formatAmount(Number(formData.opening_cash || 0) + Number(formData.opening_bank || 0), dec)}
              </span>
            </div>

            {/* Mode Selector Tabs */}
            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1.5">
                Payment Allocation Mode
              </label>
              <div className="grid grid-cols-3 gap-1 p-1 bg-black/[0.04] rounded-xl text-xs font-medium">
                <button
                  type="button"
                  onClick={() => {
                    const currentTotal = Number(formData.opening_cash || 0) + Number(formData.opening_bank || 0);
                    setFormData({
                      ...formData,
                      opening_balance_mode: "CASH",
                      opening_cash: currentTotal,
                      opening_bank: 0,
                    });
                  }}
                  className={`py-1.5 rounded-lg text-center transition cursor-pointer ${
                    formData.opening_balance_mode === "CASH"
                      ? "bg-white text-[#1D1D1F] font-semibold shadow-xs"
                      : "text-[#86868B] hover:text-[#1D1D1F]"
                  }`}
                >
                  Cash Only
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const currentTotal = Number(formData.opening_cash || 0) + Number(formData.opening_bank || 0);
                    setFormData({
                      ...formData,
                      opening_balance_mode: "BANK",
                      opening_cash: 0,
                      opening_bank: currentTotal,
                    });
                  }}
                  className={`py-1.5 rounded-lg text-center transition cursor-pointer ${
                    formData.opening_balance_mode === "BANK"
                      ? "bg-white text-[#1D1D1F] font-semibold shadow-xs"
                      : "text-[#86868B] hover:text-[#1D1D1F]"
                  }`}
                >
                  Bank Only
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setFormData({
                      ...formData,
                      opening_balance_mode: "SPLIT",
                    });
                  }}
                  className={`py-1.5 rounded-lg text-center transition cursor-pointer ${
                    formData.opening_balance_mode === "SPLIT"
                      ? "bg-white text-[#1D1D1F] font-semibold shadow-xs"
                      : "text-[#86868B] hover:text-[#1D1D1F]"
                  }`}
                >
                  Split Both
                </button>
              </div>
            </div>

            {/* Dynamic Inputs based on mode */}
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              {(formData.opening_balance_mode === "CASH" || formData.opening_balance_mode === "SPLIT") && (
                <div className={formData.opening_balance_mode === "CASH" ? "sm:col-span-2" : ""}>
                  <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                    Cash in Hand Float ({currencySymbol})
                  </label>
                  <input
                    type="number"
                    step={dec === 0 ? "1" : "0.01"}
                    min="0"
                    value={formData.opening_cash ?? 0}
                    onChange={(e) => setFormData({ ...formData, opening_cash: parseFloat(e.target.value) || 0 })}
                    className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-medium focus:outline-none focus:border-black"
                  />
                </div>
              )}

              {(formData.opening_balance_mode === "BANK" || formData.opening_balance_mode === "SPLIT") && (
                <div className={formData.opening_balance_mode === "BANK" ? "sm:col-span-2" : ""}>
                  <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                    Bank Account Balance ({currencySymbol})
                  </label>
                  <input
                    type="number"
                    step={dec === 0 ? "1" : "0.01"}
                    min="0"
                    value={formData.opening_bank ?? 0}
                    onChange={(e) => setFormData({ ...formData, opening_bank: parseFloat(e.target.value) || 0 })}
                    className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-medium focus:outline-none focus:border-black"
                  />
                </div>
              )}
            </div>
          </div>

          {/* Card 2: Injected Owner Capital */}
          <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.06] space-y-4">
            <div className="flex items-center justify-between">
              <div>
                <h3 className="text-xs font-bold text-[#1D1D1F]">
                  Owner Capital & Equity
                </h3>
                <p className="text-[11px] text-[#86868B] mt-0.5">
                  Initial capital investment injected to launch the business.
                </p>
              </div>
              <span className="text-xs font-mono font-bold text-emerald-600 bg-emerald-50 px-2 py-0.5 rounded-lg border border-emerald-200/50">
                Total: {currencySymbol}{formatAmount(Number(formData.capital_cash || 0) + Number(formData.capital_bank || 0), dec)}
              </span>
            </div>

            {/* Mode Selector Tabs */}
            <div>
              <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1.5">
                Capital Allocation Mode
              </label>
              <div className="grid grid-cols-3 gap-1 p-1 bg-black/[0.04] rounded-xl text-xs font-medium">
                <button
                  type="button"
                  onClick={() => {
                    const currentTotal = Number(formData.capital_cash || 0) + Number(formData.capital_bank || 0);
                    setFormData({
                      ...formData,
                      capital_mode: "CASH",
                      capital_cash: currentTotal,
                      capital_bank: 0,
                    });
                  }}
                  className={`py-1.5 rounded-lg text-center transition cursor-pointer ${
                    formData.capital_mode === "CASH"
                      ? "bg-white text-[#1D1D1F] font-semibold shadow-xs"
                      : "text-[#86868B] hover:text-[#1D1D1F]"
                  }`}
                >
                  Cash Only
                </button>
                <button
                  type="button"
                  onClick={() => {
                    const currentTotal = Number(formData.capital_cash || 0) + Number(formData.capital_bank || 0);
                    setFormData({
                      ...formData,
                      capital_mode: "BANK",
                      capital_cash: 0,
                      capital_bank: currentTotal,
                    });
                  }}
                  className={`py-1.5 rounded-lg text-center transition cursor-pointer ${
                    formData.capital_mode === "BANK"
                      ? "bg-white text-[#1D1D1F] font-semibold shadow-xs"
                      : "text-[#86868B] hover:text-[#1D1D1F]"
                  }`}
                >
                  Bank Only
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setFormData({
                      ...formData,
                      capital_mode: "SPLIT",
                    });
                  }}
                  className={`py-1.5 rounded-lg text-center transition cursor-pointer ${
                    formData.capital_mode === "SPLIT"
                      ? "bg-white text-[#1D1D1F] font-semibold shadow-xs"
                      : "text-[#86868B] hover:text-[#1D1D1F]"
                  }`}
                >
                  Split Both
                </button>
              </div>
            </div>

            {/* Dynamic Inputs based on mode */}
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              {(formData.capital_mode === "CASH" || formData.capital_mode === "SPLIT") && (
                <div className={formData.capital_mode === "CASH" ? "sm:col-span-2" : ""}>
                  <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                    Capital Injected as Cash ({currencySymbol})
                  </label>
                  <input
                    type="number"
                    step={dec === 0 ? "1" : "0.01"}
                    min="0"
                    value={formData.capital_cash ?? 0}
                    onChange={(e) => setFormData({ ...formData, capital_cash: parseFloat(e.target.value) || 0 })}
                    className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-medium focus:outline-none focus:border-black"
                  />
                </div>
              )}

              {(formData.capital_mode === "BANK" || formData.capital_mode === "SPLIT") && (
                <div className={formData.capital_mode === "BANK" ? "sm:col-span-2" : ""}>
                  <label className="text-[11px] font-semibold text-[#1D1D1F] block mb-1">
                    Capital Injected to Bank ({currencySymbol})
                  </label>
                  <input
                    type="number"
                    step={dec === 0 ? "1" : "0.01"}
                    min="0"
                    value={formData.capital_bank ?? 0}
                    onChange={(e) => setFormData({ ...formData, capital_bank: parseFloat(e.target.value) || 0 })}
                    className="w-full px-3 py-2 rounded-xl border border-black/[0.08] bg-white text-xs font-mono font-medium focus:outline-none focus:border-black"
                  />
                </div>
              )}
            </div>
          </div>
        </div>

        {/* Combined Starting Net Position Summary */}
        <div className="p-3.5 rounded-2xl bg-black/[0.02] border border-black/[0.05] flex flex-wrap items-center justify-between gap-4 text-xs">
          <div className="flex items-center gap-2">
            <span className="text-[#86868B]">Starting Physical Cash Float:</span>
            <span className="font-mono font-bold text-[#1D1D1F]">
              {currencySymbol}{formatAmount(Number(formData.opening_cash || 0) + Number(formData.capital_cash || 0), dec)}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <span className="text-[#86868B]">Starting Bank Liquidity:</span>
            <span className="font-mono font-bold text-[#1D1D1F]">
              {currencySymbol}{formatAmount(Number(formData.opening_bank || 0) + Number(formData.capital_bank || 0), dec)}
            </span>
          </div>
          <div className="flex items-center gap-2">
            <span className="text-[#86868B]">Total Initial Capital Equity:</span>
            <span className="font-mono font-bold text-black">
              {currencySymbol}{formatAmount(
                Number(formData.opening_cash || 0) +
                Number(formData.opening_bank || 0) +
                Number(formData.capital_cash || 0) +
                Number(formData.capital_bank || 0),
                dec
              )}
            </span>
          </div>
        </div>
      </div>
      )}

      {showSection("security") && (
        <>
      <section id="software-update" aria-labelledby="software-update-title" className="apple-card settings-scroll-card rounded-3xl p-5 sm:p-6 space-y-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex items-center gap-3">
            <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-gradient-to-b from-neutral-100 to-neutral-200/70 border border-black/[0.04] shadow-2xs"><ArrowUpCircle className="h-7 w-7 text-[#6E6E73]" strokeWidth={1.5} /></div>
            <div><h2 id="software-update-title" className="text-sm font-semibold text-[#1D1D1F]">Software Update</h2><p className="mt-1 text-xs text-[#6E6E73]">LynTerminal {softwareUpdate.currentVersion}</p></div>
          </div>
          <button type="button" onClick={() => { void checkSoftwareUpdate(); }} disabled={updateBusy || !softwareUpdate.supported} className="flex items-center gap-2 rounded-full border border-black/[0.08] bg-white px-4 py-2 text-xs font-semibold text-[#132340] shadow-2xs hover:bg-neutral-50 disabled:opacity-50 disabled:cursor-not-allowed">
            <RefreshCw className={`h-3.5 w-3.5 ${softwareUpdate.phase === "checking" ? "animate-spin" : ""}`} />{softwareUpdate.phase === "checking" ? "Checking…" : "Check for Updates"}
          </button>
        </div>
        <div role="status" aria-live="polite" className="text-xs text-[#6E6E73]">
          {!softwareUpdate.supported ? "Software updates are available in the desktop app." : softwareUpdate.available ? <span className="font-semibold text-[#1D1D1F]">LynTerminal {softwareUpdate.version} is available.</span> : softwareUpdate.checked && !softwareUpdate.error ? "LynTerminal is up to date." : "Keep LynTerminal up to date with the latest improvements."}
        </div>
        {softwareUpdate.available && <div className="space-y-3 rounded-2xl bg-[#F5F5F7] p-4">
          <div className="flex flex-wrap items-center justify-between gap-2"><h3 className="text-xs font-semibold text-[#1D1D1F]">What’s new</h3>{softwareUpdate.date && <span className="text-[11px] text-[#86868B]">{Number.isNaN(Date.parse(softwareUpdate.date)) ? softwareUpdate.date : displayDate(new Date(softwareUpdate.date))}</span>}</div>
          <p className="whitespace-pre-wrap break-words text-xs leading-relaxed text-[#6E6E73]">{softwareUpdate.body || "This release includes the latest improvements for LynTerminal."}</p>
          <p className="flex items-start gap-2 text-[11px] leading-relaxed text-[#6E6E73]"><ShieldCheck className="h-4 w-4 shrink-0 text-emerald-600" />Finish your current work first. A verified local database snapshot is created before the update downloads. LynTerminal will restart during installation.</p>
          <button type="button" onClick={() => { void installSoftwareUpdate(); }} disabled={updateBusy} className="rounded-full bg-[#132340] px-4 py-2 text-xs font-semibold text-white hover:bg-[#1B3159] disabled:opacity-50 disabled:cursor-not-allowed">Update &amp; Restart Safely</button>
        </div>}
        {updateInstalling && <div className="space-y-2" aria-live="polite">
          <p className="text-xs font-medium text-[#1D1D1F]">{softwareUpdate.phase === "backing-up" ? "Creating a verified safety backup…" : softwareUpdate.phase === "installing" ? "Installing update and restarting…" : `Downloading update${softwareUpdate.progress === null ? "…" : ` · ${softwareUpdate.progress}%`}`}</p>
          <progress aria-label="Software update progress" max={100} value={softwareUpdate.progress ?? undefined} className="block h-1.5 w-full overflow-hidden rounded-full accent-[#132340]" />
        </div>}
        {softwareUpdate.error && <p role="alert" className="text-xs text-amber-700">{softwareUpdate.error}</p>}
        <div className="flex items-center justify-between gap-4 border-t border-black/[0.06] pt-4">
          <div><p id="auto-check-label" className="text-xs font-medium text-[#1D1D1F]">Auto-check on startup</p><p id="auto-check-description" className="mt-1 text-[11px] text-[#86868B]">Checks quietly when LynTerminal opens. You choose when to install.</p></div>
          <button type="button" role="switch" aria-checked={softwareUpdate.autoCheck} aria-labelledby="auto-check-label" aria-describedby="auto-check-description" onClick={() => setAutoCheck(!softwareUpdate.autoCheck)} className={`relative h-6 w-10 shrink-0 rounded-full transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#132340] ${softwareUpdate.autoCheck ? "bg-[#34C759]" : "bg-neutral-300"}`}><span className={`absolute left-0.5 top-0.5 h-5 w-5 rounded-full bg-white shadow-sm transition-transform ${softwareUpdate.autoCheck ? "translate-x-4" : "translate-x-0"}`} /></button>
        </div>
        {softwareUpdate.preferenceError && <p role="alert" className="text-xs text-amber-700">{softwareUpdate.preferenceError}</p>}
      </section>

      {/* SECTION: Workstation Security & Sovereign Privacy Charter */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4">
        <div className="flex items-center justify-between border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2">
            <Lock className="w-4 h-4 text-black" />
            <h2 className="text-sm font-semibold text-[#1D1D1F]">
              Workstation Security & Local Master Account
            </h2>
          </div>

          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-emerald-50 text-emerald-700 border border-emerald-200/50 text-[11px] font-semibold">
            <ShieldCheck className="w-3.5 h-3.5" />
            <span>Salted SHA-256 Vault Active</span>
          </div>
        </div>

        <p className="text-xs text-[#6E6E73] leading-relaxed">
          LynTerminal is an offline-first enterprise operating system. Master credentials and recovery keys are maintained exclusively on this local computer.
        </p>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3 pt-1">
          {/* Lock App Now */}
          <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.05] flex flex-col justify-between space-y-3">
            <div>
              <div className="flex items-center justify-between">
                <div className="text-xs font-semibold text-[#1D1D1F] flex items-center gap-1.5">
                  <Lock className="w-4 h-4 text-black" />
                  <span>Lock Workstation</span>
                </div>
                <span className={`text-[10px] px-2 py-0.5 rounded-full font-semibold border ${
                  authState?.has_account
                    ? "text-emerald-700 bg-emerald-50 border-emerald-200/50"
                    : "text-blue-700 bg-blue-50 border-blue-200/50"
                }`}>
                  {authState?.has_account ? "Password Protected" : "1-Click Lock"}
                </span>
              </div>
              <p className="text-[11px] text-[#86868B] mt-1 leading-relaxed">
                {authState?.has_account
                  ? `Immediately lock this screen when stepping away. Requires password to unlock. Shortcut: ${formatShortcut("L")}.`
                  : `Immediately lock this screen when stepping away. Click Unlock to resume—no password needed. Shortcut: ${formatShortcut("L")}.`}
              </p>
            </div>
            <button
              type="button"
              onClick={handleManualLock}
              className="w-full py-2 rounded-xl border border-black/[0.08] bg-white hover:bg-neutral-50 text-[#1D1D1F] text-xs font-semibold shadow-2xs transition apple-press cursor-pointer"
            >
              Lock Now ({formatShortcut("L")})
            </button>
          </div>

          {/* Change / Set 4-Digit PIN */}
          <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.05] flex flex-col justify-between space-y-3">
            <div>
              <div className="flex items-center justify-between">
                <div className="text-xs font-semibold text-[#1D1D1F] flex items-center gap-1.5">
                  <KeyRound className="w-4 h-4 text-purple-600" />
                  <span>4-Digit Lock PIN</span>
                </div>
                {authState?.has_account && (
                  <span className="text-[10px] text-emerald-700 bg-emerald-50 px-2 py-0.5 rounded-full font-semibold border border-emerald-200/50">
                    Active
                  </span>
                )}
              </div>
              <p className="text-[11px] text-[#86868B] mt-1 leading-relaxed">
                {authState?.has_account
                  ? "Update, reset, or disable your 4-digit PIN used to unlock LynTerminal."
                  : "Optional: add a 4-digit numeric PIN to protect your workstation."}
              </p>
            </div>
            <button
              type="button"
              onClick={() => {
                resetPwModalFields();
                setIsChangePasswordOpen(true);
              }}
              className="w-full py-2 rounded-xl border border-black/[0.08] bg-white hover:bg-neutral-50 text-xs font-semibold text-[#1D1D1F] shadow-2xs transition apple-press cursor-pointer"
            >
              {authState?.has_account ? "Manage 4-Digit PIN" : "Set 4-Digit PIN"}
            </button>
          </div>

          {/* Recovery key */}
          <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.05] flex flex-col justify-between space-y-3">
            <div>
              <div className="text-xs font-semibold text-[#1D1D1F] flex items-center gap-1.5">
                <Shield className="w-4 h-4 text-emerald-600" />
                <span>Workstation Recovery Key</span>
              </div>
              <p className="text-[11px] text-[#86868B] mt-1 leading-relaxed">
                View your emergency sovereign recovery key used for forgot password reset.
              </p>
            </div>
            <button
              type="button"
              onClick={handleRevealRecoveryKey}
              className="w-full py-2 rounded-xl border border-black/[0.08] bg-white hover:bg-neutral-50 text-xs font-semibold text-[#1D1D1F] shadow-2xs transition apple-press cursor-pointer"
            >
              {revealedRecoveryKey ? "Hide Recovery Key" : isRecoveryPinPromptOpen ? "Cancel" : "View Recovery Key"}
            </button>
          </div>
        </div>

        {isRecoveryPinPromptOpen && !revealedRecoveryKey && (
          <form
            onSubmit={handleSubmitRecoveryPin}
            className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.08] space-y-2.5"
          >
            <div className="text-xs font-semibold text-[#1D1D1F]">
              Verify Current 4-Digit PIN to View Recovery Key
            </div>
            <div className="flex flex-col sm:flex-row gap-2">
              <input
                type="password"
                inputMode="numeric"
                maxLength={4}
                value={recoveryPinInput}
                onChange={(e) => setRecoveryPinInput(e.target.value.replace(/\D/g, "").slice(0, 4))}
                placeholder="4-digit PIN"
                autoFocus
                className="sm:w-40 px-3 py-2 rounded-xl border border-black/[0.1] bg-white text-xs font-mono tracking-widest text-black focus:outline-none focus:border-black"
              />
              <button
                type="submit"
                disabled={isVerifyingRecoveryPin}
                className="px-4 py-2 rounded-xl bg-black hover:bg-neutral-800 disabled:opacity-50 text-white text-xs font-semibold cursor-pointer transition"
              >
                {isVerifyingRecoveryPin ? "Verifying..." : "Reveal Key"}
              </button>
            </div>
            {recoveryPinError && (
              <div className="text-[11px] font-medium text-rose-600">{recoveryPinError}</div>
            )}
          </form>
        )}

        {revealedRecoveryKey && (
          <div className="p-4 rounded-2xl bg-neutral-900 text-white flex items-center justify-between gap-3">
            <div>
              <div className="text-[10px] font-mono text-neutral-400 uppercase tracking-widest">
                SOVEREIGN RECOVERY KEY
              </div>
              <div className="font-mono text-sm sm:text-base font-bold text-white tracking-widest select-all mt-0.5">
                {revealedRecoveryKey}
              </div>
            </div>
            <button
              type="button"
              onClick={() => {
                navigator.clipboard.writeText(revealedRecoveryKey);
                toast({ message: "Recovery key copied to clipboard", type: "success" });
              }}
              className="px-3 py-1.5 rounded-xl bg-white text-[#1D1D1F] text-xs font-bold hover:bg-neutral-100 transition"
            >
              Copy
            </button>
          </div>
        )}

        <div className="pt-2 border-t border-black/[0.06] flex items-center justify-between text-xs text-[#6E6E73]">
          <div className="flex items-center gap-1.5">
            <ServerOff className="w-3.5 h-3.5 text-black" />
            <span>Zero Inbound / Outbound Telemetry · DPDPA 2023 & GDPR Aligned</span>
          </div>

          <button
            type="button"
            onClick={() => setIsCharterOpen(true)}
            className="text-black font-semibold hover:underline cursor-pointer"
          >
            Read Privacy Charter, EULA &amp; Terms →
          </button>
        </div>
      </div>

      {/* SECTION 4: Safe Vault & Snapshots */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4">
        <div className="flex items-center justify-between border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2">
            <HardDrive className="w-4 h-4 text-black" />
            <h2 className="text-sm font-semibold text-[#1D1D1F]">
              Safe Vault & Database Backups
            </h2>
          </div>

          <button
            onClick={handleCreateManualBackup}
            disabled={creatingBackup}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-2xs transition apple-press"
          >
            <Shield className="w-3.5 h-3.5 text-emerald-600" />
            <span>{creatingBackup ? "Backing up..." : "Create Snapshot"}</span>
          </button>
        </div>

        <div className="p-3 rounded-xl bg-amber-50/70 border border-amber-200/70 text-[11px] text-amber-950 leading-relaxed">
          <strong className="text-black">100% User Responsibility &amp; &ldquo;AS IS&rdquo; Notice:</strong>{" "}
          All database snapshots reside locally on this workstation. You are solely responsible for copying backups to external storage and verifying all accounts/GST filings. WinterShogun Tech is not liable for data loss, hardware failures, or tax penalties.
        </div>

        {backupSuccessMessage && (
          <div className="p-3 rounded-xl bg-[#34C759]/10 text-xs text-[#34C759] font-medium">
            {backupSuccessMessage}
          </div>
        )}

        <div className="space-y-2">
          {loadingBackups ? (
            <div className="text-center py-6 text-xs text-[#86868B]">
              Loading backup snapshots...
            </div>
          ) : (
            <>
              {(showAllBackups ? backups : backups.slice(0, 10)).map((b, idx) => (
                <div
                  key={b.filepath || idx}
                  className="p-3 rounded-xl border border-black/[0.06] bg-[#FBFBFC] flex items-center justify-between text-xs"
                >
                  <div>
                    <div className="font-semibold text-[#1D1D1F] font-mono text-[11px]">{b.filename}</div>
                    <div className="text-[10px] text-[#86868B] mt-0.5">
                      Size: {(b.size_bytes / 1024).toFixed(1)} KB · Created: {displayDateTime(b.created_at)}
                    </div>
                  </div>

                  <button
                    onClick={() => handleRestoreBackup(b.filepath)}
                    className="px-2.5 py-1 rounded-lg bg-[#F5F5F7] hover:bg-[#EBEBED] text-xs font-medium text-[#1D1D1F] transition"
                  >
                    Restore
                  </button>
                </div>
              ))}
              {backups.length > 10 && (
                <button
                  type="button"
                  onClick={() => setShowAllBackups((prev) => !prev)}
                  className="w-full py-2 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-xs font-semibold text-[#1D1D1F] transition cursor-pointer"
                >
                  {showAllBackups ? "Show Latest 10 Snapshots" : `Show All ${formatQuantity(backups.length)} Snapshots`}
                </button>
              )}
            </>
          )}

          {!loadingBackups && backups.length === 0 && (
            <div className="text-center py-6 text-xs text-[#86868B]">
              No backup snapshots yet. Press "Create Snapshot" to create one.
            </div>
          )}
        </div>
      </div>

      {/* SECTION: Commercial Licensing */}
      <div className="apple-card settings-scroll-card p-5 sm:p-6 rounded-3xl space-y-4">
        <div className="flex items-center justify-between border-b border-black/[0.06] pb-3">
          <div className="flex items-center gap-2">
            <ShieldCheck className="w-4 h-4 text-neutral-800" />
            <h2 className="text-sm font-semibold text-[#1D1D1F]">
              {licenseStatus?.platform === "linux" ? "Community Edition" : "Commercial License"}
            </h2>
          </div>
          <span
            className={`text-[11px] font-mono font-semibold px-2.5 py-0.5 rounded-full border ${
              licenseStatus?.platform === "linux"
                ? "bg-emerald-500/10 text-emerald-600 border-emerald-500/20"
                : licenseStatus?.is_licensed
                ? "bg-emerald-500/10 text-emerald-600 border-emerald-500/20"
                : licenseStatus?.is_expired
                ? "bg-red-500/10 text-red-600 border-red-500/20"
                : "bg-black/5 text-[#1D1D1F] border-black/10"
            }`}
          >
            {licenseStatus?.platform === "linux"
              ? "FREE"
              : licenseStatus?.is_licensed
              ? "LICENSED"
              : licenseStatus?.is_expired
              ? "EXPIRED"
              : `TRIAL · ${licenseStatus?.days_remaining ?? 7}D LEFT`}
          </span>
        </div>

        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.05]">
          <div className="space-y-1">
            <div className="text-xs font-bold text-[#1D1D1F] flex items-center gap-2">
              <span>{licenseStatus?.platform === "linux" ? "Linux Community Edition — Free Forever" : licenseStatus?.is_licensed ? "Commercial License Active" : licenseStatus?.is_expired ? "Trial Expired" : "7-Day Free Trial"}</span>
            </div>
            {licenseStatus?.platform === "linux" ? (
              <p className="text-[11px] text-[#6E6E73]">
                Full-featured. No license required on Linux.
              </p>
            ) : licenseStatus?.is_licensed ? (
              <div className="space-y-0.5">
                <p className="text-[11px] text-[#6E6E73] font-mono">
                  Key: {licenseStatus.license_key || "LYN-COMM-XXXX-XXXX-XXXX-XXXX"}
                </p>
                {licenseStatus.customer_email && (
                  <p className="text-[11px] text-[#6E6E73]">
                    Bound to <span className="font-mono text-[#1D1D1F]">{licenseStatus.customer_email}</span> &bull; {licenseStatus.device_name || "Workstation"}
                  </p>
                )}
              </div>
            ) : (
              <p className="text-[11px] text-[#6E6E73]">
                Lifetime offline license. One-time payment.
              </p>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            {licenseStatus?.platform !== "linux" && (
              <button
                type="button"
                onClick={onOpenLicenseModal}
                className="inline-flex items-center justify-center gap-1.5 px-4 py-2 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-sm transition apple-press cursor-pointer border border-neutral-300"
              >
                <span>{licenseStatus?.is_licensed ? "View License" : "Enter Key"}</span>
              </button>
            )}
            {licenseStatus?.platform !== "linux" && !licenseStatus?.is_licensed && (
              <button
                type="button"
                onClick={() =>
                  void openExternalUrl(
                    `https://lynterminal.wintershogun.tech/pricing?checkout=${
                      licenseStatus?.platform === "macos" ? "macos" : "windows"
                    }`
                  )
                }
                className="inline-flex items-center justify-center gap-1.5 px-4 py-2 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-sm transition apple-press cursor-pointer"
              >
                <span>Buy License</span>
              </button>
            )}
          </div>
        </div>
      </div>
        </>
      )}

      {/* CURRENCY SWITCH CONFIRM MODAL */}
      {pendingCurrency && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-sm border border-black/[0.08] overflow-hidden animate-in fade-in zoom-in-95 duration-150 text-black">
            <div className="px-5 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB]">
              <div className="flex items-center gap-2">
                <AlertTriangle className="w-4 h-4 text-black" />
                <h3 className="text-sm font-bold text-black tracking-tight">
                  Change Currency
                </h3>
              </div>
              <button
                onClick={() => setPendingCurrency(null)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-5 space-y-3.5 text-xs text-neutral-600">
              <p>
                Switching currency to <strong className="text-black">{pendingCurrency.name}</strong> creates an automatic backup snapshot.
              </p>

              <label className="flex items-center gap-2 cursor-pointer pt-1">
                <input
                  type="checkbox"
                  checked={preserveCatalogOnReset}
                  onChange={(e) => setPreserveCatalogOnReset(e.target.checked)}
                  className="rounded text-[#132340] focus:ring-0 accent-[#132340]"
                />
                <span className="text-neutral-700">Preserve catalog products</span>
              </label>

              <div className="flex gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setPendingCurrency(null)}
                  className="flex-1 py-2.5 rounded-full border border-black/[0.1] text-xs font-semibold text-black bg-white hover:bg-neutral-100 cursor-pointer"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={confirmCurrencySwitch}
                  disabled={isResettingCurrency}
                  className="flex-1 py-2.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer"
                >
                  {isResettingCurrency ? "Switching..." : "Confirm"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}

      {/* SET / UPDATE / DISABLE 4-DIGIT PIN MODAL */}
      {isChangePasswordOpen && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-sm border border-black/[0.08] p-6 space-y-4 animate-in fade-in zoom-in-95 duration-150 text-black">
            <div className="flex items-center justify-between border-b border-black/[0.08] pb-3">
              <div className="flex items-center gap-2">
                <div className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center border border-black/[0.08]">
                  <KeyRound className="w-4 h-4" />
                </div>
                <div>
                  <h3 className="text-sm font-bold text-black tracking-tight">
                    {pwModalMode === "forgot"
                      ? "Reset 4-Digit PIN"
                      : authState?.has_account
                      ? "Manage 4-Digit PIN"
                      : "Set 4-Digit PIN"}
                  </h3>
                  <p className="text-[11px] text-neutral-400">
                    {pwModalMode === "forgot"
                      ? "Verify 18-char recovery key"
                      : authState?.has_account
                      ? "Update or disable lock PIN"
                      : "4 numeric digits only"}
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setIsChangePasswordOpen(false)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            {changePwError && (
              <div className="p-2.5 rounded-xl bg-red-50 border border-red-200 text-xs font-medium text-red-700 flex items-center gap-2">
                <AlertTriangle className="w-4 h-4 shrink-0 text-red-600" />
                <span>{changePwError}</span>
              </div>
            )}

            <form onSubmit={handleChangePassword} className="space-y-3">
              {pwModalMode === "forgot" ? (
                <div>
                  <label className="block text-xs font-semibold text-neutral-700 mb-1">
                    Recovery Key
                  </label>
                  <input
                    type="text"
                    value={forgotRecoveryCode}
                    onChange={(e) => setForgotRecoveryCode(e.target.value)}
                    placeholder="LYN-XXXX-XXXX-XXXX-XX"
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-mono uppercase tracking-wider text-black outline-none focus:border-black placeholder:text-neutral-400"
                  />
                </div>
              ) : (
                authState?.has_account && (
                  <div>
                    <div className="flex items-center justify-between mb-1">
                      <label className="block text-xs font-semibold text-neutral-700">
                        Current 4-Digit PIN
                      </label>
                      <button
                        type="button"
                        onClick={() => {
                          setChangePwError("");
                          setPwModalMode("forgot");
                        }}
                        className="text-[11px] font-semibold text-[#132340] hover:underline cursor-pointer"
                      >
                        Forgot PIN?
                      </button>
                    </div>
                    <div className="relative">
                      <input
                        type={showOldPw ? "text" : "password"}
                        inputMode="numeric"
                        maxLength={4}
                        value={oldPassword}
                        onChange={(e) => setOldPassword(e.target.value.replace(/\D/g, "").slice(0, 4))}
                        placeholder="•••• (4 digits)"
                        className="w-full px-3.5 py-2.5 pr-9 rounded-xl border border-black/[0.08] bg-white text-xs font-mono tracking-widest text-black outline-none focus:border-black placeholder:text-neutral-400 placeholder:tracking-normal placeholder:font-sans"
                      />
                      <button
                        type="button"
                        onClick={() => setShowOldPw(!showOldPw)}
                        className="absolute right-2.5 top-1/2 -translate-y-1/2 text-neutral-400 hover:text-black cursor-pointer"
                      >
                        {showOldPw ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                      </button>
                    </div>
                  </div>
                )
              )}

              <div>
                <label className="block text-xs font-semibold text-neutral-700 mb-1">
                  New 4-Digit PIN
                </label>
                <div className="relative">
                  <input
                    type={showNewPw ? "text" : "password"}
                    inputMode="numeric"
                    maxLength={4}
                    value={newMasterPassword}
                    onChange={(e) => setNewMasterPassword(e.target.value.replace(/\D/g, "").slice(0, 4))}
                    placeholder="4 digits (e.g. 1234)"
                    className="w-full px-3.5 py-2.5 pr-9 rounded-xl border border-black/[0.08] bg-white text-xs font-mono tracking-widest text-black outline-none focus:border-black placeholder:text-neutral-400 placeholder:tracking-normal placeholder:font-sans"
                  />
                  <button
                    type="button"
                    onClick={() => setShowNewPw(!showNewPw)}
                    className="absolute right-2.5 top-1/2 -translate-y-1/2 text-neutral-400 hover:text-black cursor-pointer"
                  >
                    {showNewPw ? <EyeOff className="w-3.5 h-3.5" /> : <Eye className="w-3.5 h-3.5" />}
                  </button>
                </div>
              </div>

              <div>
                <label className="block text-xs font-semibold text-neutral-700 mb-1">
                  Confirm 4-Digit PIN
                </label>
                <input
                  type={showNewPw ? "text" : "password"}
                  inputMode="numeric"
                  maxLength={4}
                  value={confirmMasterPassword}
                  onChange={(e) => setConfirmMasterPassword(e.target.value.replace(/\D/g, "").slice(0, 4))}
                  placeholder="Re-enter 4-digit PIN"
                  className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.08] bg-white text-xs font-mono tracking-widest text-black outline-none focus:border-black placeholder:text-neutral-400 placeholder:tracking-normal placeholder:font-sans"
                />
              </div>

              <div className="pt-2 flex flex-wrap items-center justify-between gap-2">
                {authState?.has_account && pwModalMode === "pin" ? (
                  <button
                    type="button"
                    disabled={isChangingPw}
                    onClick={handleDisablePassword}
                    className="px-3.5 py-2 rounded-full border border-rose-200 bg-rose-50 hover:bg-rose-100 text-rose-700 text-xs font-semibold cursor-pointer transition"
                  >
                    Disable PIN
                  </button>
                ) : pwModalMode === "forgot" ? (
                  <button
                    type="button"
                    onClick={() => {
                      setChangePwError("");
                      setPwModalMode("pin");
                    }}
                    className="px-3.5 py-2 rounded-full border border-black/[0.1] text-xs font-semibold text-black bg-white hover:bg-neutral-100 cursor-pointer"
                  >
                    Back
                  </button>
                ) : (
                  <span />
                )}

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setIsChangePasswordOpen(false)}
                    className="px-4 py-2 rounded-full border border-black/[0.1] text-xs font-semibold text-black bg-white hover:bg-neutral-100 cursor-pointer shadow-xs"
                  >
                    Cancel
                  </button>
                  <button
                    type="submit"
                    disabled={isChangingPw}
                    className="px-5 py-2 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer"
                  >
                    {isChangingPw ? "Saving..." : "Save PIN"}
                  </button>
                </div>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* PRIVACY CHARTER MODAL */}
      {isCharterOpen && (
        <div className="fixed inset-0 z-50 bg-black/15 flex items-center justify-center p-4">
          <div className="bg-white rounded-3xl shadow-2xl w-full max-w-2xl border border-black/[0.08] flex flex-col max-h-[85vh] overflow-hidden animate-in fade-in zoom-in-95 duration-150 text-black">
            <div className="px-6 py-4 border-b border-black/[0.08] flex items-center justify-between bg-[#F9FAFB]">
              <div className="flex items-center gap-2">
                <div className="w-8 h-8 rounded-xl bg-black/5 text-black flex items-center justify-center border border-black/[0.08]">
                  <Shield className="w-4 h-4" />
                </div>
              <div>
                <h3 className="text-sm font-bold text-black tracking-tight">
                  Privacy Charter, EULA &amp; Legal Terms
                </h3>
                <p className="text-[11px] text-neutral-400">
                  Offline Client Sovereignty &amp; AS-IS Software Disclaimer
                </p>
              </div>
              </div>
              <button
                type="button"
                onClick={() => setIsCharterOpen(false)}
                className="w-7 h-7 rounded-full text-neutral-400 hover:text-black hover:bg-black/5 flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="p-6 overflow-y-auto space-y-4 text-xs text-neutral-600 leading-relaxed">
              <section className="space-y-1.5">
                <h4 className="font-bold text-sm text-black">1. Local Sovereignty</h4>
                <p>
                  LynTerminal is 100% offline-first. All records, catalog SKUs, receipts, and ledgers reside exclusively in your local SQLite WAL database.
                </p>
              </section>

              <section className="space-y-1.5">
                <h4 className="font-bold text-sm text-black">2. Zero Telemetry</h4>
                <p>
                  No tracking beacons, no analytics, no external surveillance. Zero user data leaves this machine.
                </p>
              </section>

              <section className="space-y-1.5">
                <h4 className="font-bold text-sm text-black">3. Local Cryptography</h4>
                <p>
                  Master credentials utilize salted SHA-256 hashes computed on-device. Recovery keys never leave your workstation.
                </p>
              </section>

              <section className="space-y-1.5">
                <h4 className="font-bold text-sm text-black">4. Data Portability</h4>
                <p>
                  Open standard SQLite format. Export invoices as PDF, generate snapshot backups, or migrate anytime without lock-in.
                </p>
              </section>

              <section className="space-y-1.5 p-3 rounded-2xl bg-amber-50/70 border border-amber-200/80">
                <h4 className="font-bold text-sm text-black">5. &ldquo;AS IS&rdquo; Warranty Disclaimer &amp; Limitation of Liability</h4>
                <p>
                  LynTerminal is provided strictly <strong>&ldquo;AS IS&rdquo; AND &ldquo;AS AVAILABLE&rdquo;</strong> without warranty of any kind. Neither WinterShogun Tech nor its developers/maintainers shall be liable for software bugs, calculation discrepancies, hardware or printer failures, SQLite data loss, business interruption, lost profits, or GST/tax penalties. Aggregate liability is strictly capped at the commercial license fee actually paid.
                </p>
              </section>

              <section className="space-y-1.5 p-3 rounded-2xl bg-[#FAFAFC] border border-black/[0.08]">
                <h4 className="font-bold text-sm text-black">6. User Responsibility for Backups &amp; Statutory Filings</h4>
                <p>
                  Because zero data is uploaded to WinterShogun Tech servers, <strong>you bear 100% sole responsibility</strong> for off-device SQLite backups and for verifying every GST rate, HSN/SAC code, tax invoice, GSTR-1, and GSTR-3B return with a qualified Chartered Accountant prior to filing.
                </p>
              </section>

              <section className="pt-3 border-t border-black/[0.08] space-y-2">
                <div className="text-[11px] font-semibold text-black">
                  Published by WinterShogun Tech &bull; Maintainer: chronoarchon &bull; Support: support@wintershogun.tech &bull; +91 9482895198
                </div>
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => void openExternalUrl("https://wintershogun.tech/legal/privacy")}
                    className="px-3 py-1.5 rounded-lg bg-[#F5F5F7] hover:bg-neutral-200 text-black text-[11px] font-semibold transition cursor-pointer"
                  >
                    Privacy Policy &rarr;
                  </button>
                  <button
                    type="button"
                    onClick={() => void openExternalUrl("https://wintershogun.tech/legal/eula")}
                    className="px-3 py-1.5 rounded-lg bg-[#F5F5F7] hover:bg-neutral-200 text-black text-[11px] font-semibold transition cursor-pointer"
                  >
                    EULA &rarr;
                  </button>
                  <button
                    type="button"
                    onClick={() => void openExternalUrl("https://wintershogun.tech/legal/terms")}
                    className="px-3 py-1.5 rounded-lg bg-[#F5F5F7] hover:bg-neutral-200 text-black text-[11px] font-semibold transition cursor-pointer"
                  >
                    Terms of Service &rarr;
                  </button>
                </div>
              </section>
            </div>

            <div className="px-6 py-3 border-t border-black/[0.08] bg-[#F9FAFB] flex justify-end">
              <button
                type="button"
                onClick={() => setIsCharterOpen(false)}
                className="px-5 py-2 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-md transition cursor-pointer"
              >
                Close
              </button>
            </div>
          </div>
        </div>
      )}

      {/* MANAGE MONEY MODAL */}
      <ManageMoneyModal
        isOpen={isManageMoneyOpen}
        onClose={() => setIsManageMoneyOpen(false)}
        initialTab="manage"
        settings={formData}
        summary={summary}
        onSuccess={() => {
          api.getSettings().then(onSettingsUpdated).catch(() => {});
          api.getDashboardSummary().then(setSummary).catch(() => {});
        }}
      />
    </div>
  );
};
