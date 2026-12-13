import React, { useState, useEffect } from "react";
import {
  Shield,
  ServerOff,
  HardDrive,
  CheckCircle2,
  Store,
  Sparkles,
  ArrowRight,
  ArrowLeft,
  AlertTriangle,
  Lock,
  ExternalLink,
} from "lucide-react";
import { api } from "../services/api";
import { useAppleDialog } from "./common/AppleDialog";
import { AppleSelect } from "./common/AppleSelect";
import { isWindowsEdition } from "../utils/platform";
import { openExternalUrl } from "../utils/openExternal";

interface SetupWizardModalProps {
  isOpen: boolean;
  platform?: string | null;
  onComplete: (selectedCurrencyCode?: string) => void;
}

const CURRENCIES = [
  { code: "USD", symbol: "$", name: "US Dollar ($)", taxLabel: "Sales Tax (8.25% Excl.)" },
  { code: "INR", symbol: "₹", name: "Indian Rupee (₹)", taxLabel: "India GST (18% Incl. · Full Suite)" },
  { code: "EUR", symbol: "€", name: "Euro (€)", taxLabel: "VAT (20% Incl.)" },
  { code: "GBP", symbol: "£", name: "British Pound (£)", taxLabel: "VAT (20% Incl.)" },
  { code: "AED", symbol: "AED ", name: "UAE Dirham (AED)", taxLabel: "VAT (5% Excl.)" },
  { code: "CAD", symbol: "C$", name: "Canadian Dollar (C$)", taxLabel: "GST / HST (13% Excl.)" },
  { code: "AUD", symbol: "A$", name: "Australian Dollar (A$)", taxLabel: "GST (10% Incl.)" },
  { code: "JPY", symbol: "¥", name: "Japanese Yen (¥)", taxLabel: "Consumption Tax (10% Incl.)" },
  { code: "SGD", symbol: "S$", name: "Singapore Dollar (S$)", taxLabel: "GST (9% Excl.)" },
  { code: "CHF", symbol: "CHF ", name: "Swiss Franc (CHF)", taxLabel: "VAT (8.1% Incl.)" },
  { code: "PHP", symbol: "₱", name: "Philippine Peso (₱)", taxLabel: "VAT (12% Incl.)" },
  { code: "THB", symbol: "฿", name: "Thai Baht (฿)", taxLabel: "VAT (7% Incl.)" },
];

const QUICK_CURRENCY_CODES = ["USD", "INR", "EUR", "GBP"];

export const SetupWizardModal: React.FC<SetupWizardModalProps> = ({
  isOpen,
  platform,
  onComplete,
}) => {
  const { alert } = useAppleDialog();
  const windowsOnly = isWindowsEdition(platform);

  // Streamlined 2-Step Flow: 1. Store Identity -> 2. Review & Launch
  const [currentStep, setCurrentStep] = useState<number>(1);

  // Step 1: Store & Currency
  const [businessName, setBusinessName] = useState("");
  const [businessTagline, setBusinessTagline] = useState("");
  const [currencySymbol, setCurrencySymbol] = useState(windowsOnly ? "₹" : "$");
  const [currencyCode, setCurrencyCode] = useState(windowsOnly ? "INR" : "USD");
  const [gstRegistered, setGstRegistered] = useState(true);
  const [storeError, setStoreError] = useState("");

  // Step 2: Offline Privacy, AS-IS EULA & Launch
  const [privacyAgreed, setPrivacyAgreed] = useState(false);
  const [isSubmitting, setIsSubmitting] = useState(false);

  useEffect(() => {
    if (windowsOnly) {
      setCurrencyCode("INR");
      setCurrencySymbol("₹");
    }
  }, [windowsOnly]);

  if (!isOpen) return null;

  const effectiveCurrencyCode = windowsOnly ? "INR" : currencyCode;
  const effectiveCurrencySymbol = windowsOnly ? "₹" : currencySymbol;

  const handleStep1Next = () => {
    setStoreError("");
    if (!businessName.trim()) {
      setStoreError("Please enter your store or business name.");
      return;
    }
    setCurrentStep(2);
  };

  const handleFinalLaunch = async () => {
    if (!windowsOnly && !privacyAgreed) {
      alert({
        title: "Accept Terms Required",
        message: "Please confirm you accept the AS IS EULA and local backup / tax responsibility terms.",
        type: "info",
      });
      return;
    }
    try {
      setIsSubmitting(true);
      await api.completeSetup({
        username: "admin",
        password: "",
        recovery_code: "",
        business_name: businessName.trim() || "LynTerminal Store",
        tagline: businessTagline.trim() || "Retail & Business OS",
        currency_symbol: effectiveCurrencySymbol,
        currency_code: effectiveCurrencyCode,
        gst_registered: windowsOnly ? gstRegistered : true,
      });

      onComplete(effectiveCurrencyCode);
    } catch (err) {
      alert({
        title: "Setup Error",
        message: String(err),
        type: "error",
      });
    } finally {
      setIsSubmitting(false);
    }
  };

  const selectCurrency = (code: string) => {
    const found = CURRENCIES.find((c) => c.code === code);
    if (found) {
      setCurrencyCode(found.code);
      setCurrencySymbol(found.symbol);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4 overflow-y-auto">
      <div className="w-full max-w-xl bg-white text-black rounded-3xl shadow-2xl border border-black/[0.08] flex flex-col max-h-[90vh] overflow-hidden animate-in fade-in zoom-in-95 duration-200 lux-modal-card">
        {/* Header & Minimal Step Indicator */}
        <div className="px-6 py-4 border-b border-black/[0.06] bg-[#FAFAFC] flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <div className="w-8 h-8 rounded-xl bg-[#18191E] text-white flex items-center justify-center font-bold text-sm shadow-xs">
              L
            </div>
            <div>
              <h2 className="text-xs font-bold text-black tracking-tight">
                LynTerminal Setup
              </h2>
              <p className="text-[11px] text-neutral-500">
                Step {currentStep} of 2 · {currentStep === 1 ? "Store Identity" : "Launch"}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-1.5">
            {[1, 2].map((step) => (
              <div
                key={step}
                className={`h-1.5 rounded-full transition-all duration-300 ${
                  currentStep === step
                    ? "w-6 bg-[#0071E3]"
                    : currentStep > step
                    ? "w-2.5 bg-emerald-500"
                    : "w-2 bg-black/10"
                }`}
              />
            ))}
          </div>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-6 sm:p-7 space-y-5 bg-white">
          {/* STEP 1: STORE IDENTITY & CURRENCY */}
          {currentStep === 1 && (
            <div className="space-y-5">
              <div>
                <div className="inline-flex items-center gap-1.5 text-[11px] font-semibold text-[#0071E3] mb-1">
                  <Store className="w-3.5 h-3.5" />
                  <span>Workspace Setup</span>
                </div>
                <h1 className="text-xl sm:text-2xl font-bold text-black tracking-tight">
                  Name your store
                </h1>
                <p className="text-xs text-neutral-500 mt-1">
                  Shown on receipts, tax invoices, and financial reports. Editable anytime.
                </p>
              </div>

              {storeError && (
                <div className="p-2.5 rounded-xl bg-rose-50 border border-rose-200 text-xs font-medium text-rose-700 flex items-center gap-2">
                  <AlertTriangle className="w-4 h-4 shrink-0" />
                  <span>{storeError}</span>
                </div>
              )}

              <div className="space-y-3.5">
                <div>
                  <label className="block text-xs font-semibold text-neutral-700 mb-1.5">
                    Business / Store Name <span className="text-rose-500">*</span>
                  </label>
                  <input
                    type="text"
                    autoFocus
                    value={businessName}
                    onChange={(e) => {
                      setBusinessName(e.target.value);
                      if (storeError) setStoreError("");
                    }}
                    onKeyDown={(e) => e.key === "Enter" && handleStep1Next()}
                    placeholder={windowsOnly ? "e.g. Bharat Retail & Mart" : "e.g. Apex Global Trading"}
                    className="w-full px-3.5 py-2.5 rounded-xl border border-black/[0.1] bg-[#FAFAFC] focus:bg-white text-sm font-medium text-black placeholder-neutral-400 outline-none focus:border-[#0071E3] focus:ring-2 focus:ring-[#0071E3]/15 transition"
                  />
                </div>

                <div>
                  <label className="block text-xs font-semibold text-neutral-700 mb-1.5">
                    Tagline <span className="text-neutral-400 font-normal">(optional)</span>
                  </label>
                  <input
                    type="text"
                    value={businessTagline}
                    onChange={(e) => setBusinessTagline(e.target.value)}
                    placeholder="e.g. Retail & Wholesale Store"
                    className="w-full px-3.5 py-2 rounded-xl border border-black/[0.1] bg-[#FAFAFC] focus:bg-white text-xs text-black placeholder-neutral-400 outline-none focus:border-[#0071E3] transition"
                  />
                </div>

                <div className="pt-1 space-y-2">
                  <label className="block text-xs font-semibold text-neutral-700">
                    Primary Currency &amp; Tax Engine
                  </label>

                  {windowsOnly ? (
                    <>
                      <div className="flex items-center justify-between p-3 rounded-xl border border-[#0071E3]/30 bg-[#0071E3]/6">
                        <div className="flex items-center gap-2.5">
                          <span className="w-8 h-8 rounded-lg bg-white border border-black/[0.08] flex items-center justify-center font-mono font-bold text-sm text-black">
                            ₹
                          </span>
                          <div>
                            <div className="text-xs font-bold text-black">Indian Rupee (₹ INR)</div>
                            <div className="text-[10px] text-neutral-500">
                              LynTerminal Windows Edition · India INR &amp; GST Exclusive Mode
                            </div>
                          </div>
                        </div>
                        <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-white border border-black/[0.08] text-[10px] font-semibold text-neutral-700">
                          <Lock className="w-3 h-3" />
                          India Edition
                        </span>
                      </div>
                      <div className="space-y-2 rounded-xl border border-black/[0.08] bg-[#FAFAFC] p-3">
                        <p className="text-xs font-semibold text-neutral-800">Is your business registered for GST?</p>
                        <label className="flex cursor-pointer items-start gap-2 rounded-lg bg-white p-2.5 text-xs">
                          <input type="radio" checked={gstRegistered} onChange={() => setGstRegistered(true)} className="mt-0.5 accent-[#0071E3]" />
                          <span><strong>Yes, GST registered</strong><span className="mt-0.5 block text-[10px] text-neutral-500">Enable GST billing and reports, including GST POS. You can still use Standard POS.</span></span>
                        </label>
                        <label className="flex cursor-pointer items-start gap-2 rounded-lg bg-white p-2.5 text-xs">
                          <input type="radio" checked={!gstRegistered} onChange={() => setGstRegistered(false)} className="mt-0.5 accent-[#0071E3]" />
                          <span><strong>No, not GST registered</strong><span className="mt-0.5 block text-[10px] text-neutral-500">Use simple Standard POS bills with no GST charged or displayed. GST POS starts disabled; you can enable it later in Settings.</span></span>
                        </label>
                      </div>
                    </>
                  ) : (
                    <>
                      {/* Quick Pills (Linux Multi-Currency Freedom) */}
                      <div className="grid grid-cols-4 gap-2">
                        {QUICK_CURRENCY_CODES.map((code) => {
                          const item = CURRENCIES.find((c) => c.code === code)!;
                          const active = currencyCode === item.code;
                          return (
                            <button
                              key={item.code}
                              type="button"
                              onClick={() => selectCurrency(item.code)}
                              className={`py-2 px-2.5 rounded-xl border text-xs font-semibold transition cursor-pointer flex items-center justify-center gap-1.5 ${
                                active
                                  ? "border-[#0071E3] bg-[#0071E3]/8 text-[#0071E3] shadow-2xs"
                                  : "border-black/[0.08] bg-[#FAFAFC] text-neutral-700 hover:bg-neutral-100"
                              }`}
                            >
                              <span className="font-mono font-bold">{item.symbol}</span>
                              <span>{item.code}</span>
                            </button>
                          );
                        })}
                      </div>

                      {/* Full Global Currency Selector */}
                      <AppleSelect
                        value={currencyCode}
                        onChange={selectCurrency}
                        options={CURRENCIES.map((curr) => ({
                          value: curr.code,
                          label: curr.name,
                        }))}
                      />

                      {currencyCode === "INR" ? (
                        <div className="p-2.5 rounded-xl bg-amber-50/90 border border-amber-200/80 text-[11px] text-amber-900 leading-snug">
                          <span className="font-semibold">Full India GST Suite Included:</span>{" "}
                          CGST/SGST/IGST billing register, HSN/SAC codes, Rule 46 tax invoices, GSTR-1 &amp; GSTR-3B are enabled automatically.
                        </div>
                      ) : (
                        <div className="p-2.5 rounded-xl bg-[#FAFAFC] border border-black/[0.06] text-[11px] text-neutral-600 leading-snug">
                          <span className="font-semibold text-black">Global Business Mode:</span>{" "}
                          Multi-currency POS, decimal precision &amp; regional tax defaults applied automatically.
                        </div>
                      )}
                    </>
                  )}
                </div>
              </div>
            </div>
          )}

          {/* STEP 2: PRIVACY SUMMARY & LAUNCH */}
          {currentStep === 2 && (
            <div className="space-y-5">
              <div>
                <div className="inline-flex items-center gap-1.5 text-[11px] font-semibold text-emerald-600 mb-1">
                  <Sparkles className="w-3.5 h-3.5" />
                  <span>Ready to Launch</span>
                </div>
                <h1 className="text-xl sm:text-2xl font-bold text-black tracking-tight">
                  Review &amp; start selling
                </h1>
                <p className="text-xs text-neutral-500 mt-1">
                  Everything runs privately on this machine with zero cloud dependencies.
                </p>
              </div>

              {/* Clean Summary Card */}
              <div className="p-4 rounded-2xl bg-[#FAFAFC] border border-black/[0.08] text-xs space-y-2.5">
                <div className="flex items-center justify-between py-1 border-b border-black/[0.06]">
                  <span className="text-neutral-500">Store</span>
                  <span className="font-bold text-black">{businessName.trim() || "LynTerminal Store"}</span>
                </div>
                <div className="flex items-center justify-between py-1 border-b border-black/[0.06]">
                  <span className="text-neutral-500">Currency</span>
                  <span className="font-mono font-semibold text-black">{effectiveCurrencyCode} ({effectiveCurrencySymbol.trim()})</span>
                </div>
                <div className="flex items-center justify-between py-1">
                  <span className="text-neutral-500">Tax &amp; Compliance</span>
                  <span className="font-semibold text-black">
                    {CURRENCIES.find((c) => c.code === effectiveCurrencyCode)?.taxLabel || "Sales Tax"}
                  </span>
                </div>
              </div>

              {/* Minimalist 3-Pledge Strip */}
              <div className="grid grid-cols-3 gap-2 text-[11px]">
                <div className="p-3 rounded-xl bg-white border border-black/[0.07] space-y-1">
                  <ServerOff className="w-4 h-4 text-neutral-700" />
                  <div className="font-semibold text-black">Offline First</div>
                  <div className="text-neutral-400 text-[10px]">No cloud sync</div>
                </div>
                <div className="p-3 rounded-xl bg-white border border-black/[0.07] space-y-1">
                  <Shield className="w-4 h-4 text-neutral-700" />
                  <div className="font-semibold text-black">Zero Tracking</div>
                  <div className="text-neutral-400 text-[10px]">0% telemetry</div>
                </div>
                <div className="p-3 rounded-xl bg-white border border-black/[0.07] space-y-1">
                  <HardDrive className="w-4 h-4 text-neutral-700" />
                  <div className="font-semibold text-black">Local SQLite</div>
                  <div className="text-neutral-400 text-[10px]">User-owned backups</div>
                </div>
              </div>

              {windowsOnly && (
                <div className="p-3 rounded-xl bg-[#F4F7FB] border border-[#E5EAF1] text-[11px] text-neutral-600 leading-relaxed space-y-1.5">
                  <p>
                    Your business data stays on this computer. Keep regular backups. LynTerminal prepares GST invoices and reports but does not file returns or generate IRNs; review filings with your GST adviser.
                  </p>
                  <div className="flex flex-wrap gap-3 pt-0.5 font-medium text-[#0071E3]">
                    <button type="button" onClick={() => void openExternalUrl("https://wintershogun.tech/legal/eula")} className="hover:underline cursor-pointer">EULA</button>
                    <button type="button" onClick={() => void openExternalUrl("https://wintershogun.tech/legal/terms")} className="hover:underline cursor-pointer">Terms</button>
                    <button type="button" onClick={() => void openExternalUrl("https://wintershogun.tech/legal/privacy")} className="hover:underline cursor-pointer">Privacy</button>
                  </div>
                </div>
              )}

              {!windowsOnly && (
                <>
              <div className="p-3 rounded-xl bg-amber-50/70 border border-amber-200/80 text-[11px] text-amber-950 leading-relaxed space-y-1.5">
                <div className="font-semibold text-black">
                  Provided Strictly &ldquo;AS IS&rdquo; · User Responsibility Notice
                </div>
                <p>
                  LynTerminal is provided <strong>&ldquo;AS IS&rdquo;</strong> without warranty. WinterShogun Tech and developers are not liable for software bugs, data loss, hardware failures, or tax/GST penalties. You are <strong>100% responsible</strong> for off-device database backups and verifying all GST/statutory filings with a Chartered Accountant.
                </p>
                <div className="flex flex-wrap gap-3 pt-0.5 font-semibold text-[#0071E3]">
                  <button
                    type="button"
                    onClick={() => void openExternalUrl("https://wintershogun.tech/legal/eula")}
                    className="inline-flex items-center gap-1 hover:underline cursor-pointer"
                  >
                    <span>EULA</span>
                    <ExternalLink className="w-2.5 h-2.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void openExternalUrl("https://wintershogun.tech/legal/terms")}
                    className="inline-flex items-center gap-1 hover:underline cursor-pointer"
                  >
                    <span>Terms of Service</span>
                    <ExternalLink className="w-2.5 h-2.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void openExternalUrl("https://wintershogun.tech/legal/privacy")}
                    className="inline-flex items-center gap-1 hover:underline cursor-pointer"
                  >
                    <span>Privacy Policy</span>
                    <ExternalLink className="w-2.5 h-2.5" />
                  </button>
                </div>
              </div>

              <label className="flex items-start gap-2.5 p-3 rounded-xl bg-[#FAFAFC] border border-black/[0.08] cursor-pointer text-xs text-neutral-700 select-none">
                <input
                  type="checkbox"
                  checked={privacyAgreed}
                  onChange={(e) => setPrivacyAgreed(e.target.checked)}
                  className="mt-0.5 h-4 w-4 rounded accent-[#0071E3] cursor-pointer"
                />
                <span>
                  I accept the <strong className="text-black">AS IS EULA &amp; Terms</strong> and confirm that I am solely responsible for local SQLite backups, hardware, and statutory tax/GST filings.
                </span>
              </label>
                </>
              )}
            </div>
          )}
        </div>

        {/* Footer Controls */}
        <div className="px-6 py-4 border-t border-black/[0.06] bg-[#FAFAFC] flex items-center justify-between">
          <div>
            {currentStep > 1 && (
              <button
                type="button"
                onClick={() => setCurrentStep((prev) => prev - 1)}
                className="inline-flex items-center gap-1.5 px-4 py-2 rounded-xl border border-black/[0.08] bg-white hover:bg-neutral-100 text-xs font-semibold text-black transition cursor-pointer"
              >
                <ArrowLeft className="w-3.5 h-3.5" />
                <span>Back</span>
              </button>
            )}
          </div>

          <div>
            {currentStep === 1 && (
              <button
                type="button"
                onClick={handleStep1Next}
                className="inline-flex items-center gap-1.5 px-5 py-2.5 rounded-xl bg-[#0071E3] hover:bg-[#0077ED] text-white text-xs font-semibold shadow-sm transition active:scale-95 cursor-pointer"
              >
                <span>Continue</span>
                <ArrowRight className="w-3.5 h-3.5" />
              </button>
            )}

            {currentStep === 2 && (
              <button
                type="button"
                disabled={isSubmitting || (!windowsOnly && !privacyAgreed)}
                onClick={handleFinalLaunch}
                className="inline-flex items-center gap-2 px-6 py-2.5 rounded-xl bg-[#0071E3] hover:bg-[#0077ED] text-white text-xs font-semibold shadow-sm transition active:scale-95 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed"
              >
                <CheckCircle2 className="w-3.5 h-3.5" />
                <span>{isSubmitting ? "Launching..." : "Launch Terminal"}</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
