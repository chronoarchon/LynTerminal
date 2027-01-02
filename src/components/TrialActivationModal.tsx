import React, { useState, useEffect, useRef } from "react";
import {
  Key,
  ShieldCheck,
  ExternalLink,
  CheckCircle2,
  AlertTriangle,
  X,
  Lock,
  ArrowRight,
  Copy,
  Check,
  Laptop,
} from "lucide-react";
import { api } from "../services/api";
import { openExternalUrl } from "../utils/openExternal";
import { isWindowsEdition } from "../utils/platform";
import type { LicenseStatus } from "../types";

interface TrialActivationModalProps {
  isOpen: boolean;
  onClose: () => void;
  licenseStatus: LicenseStatus | null;
  onActivated: (updated: LicenseStatus) => void;
}

const LICENSE_ACTIVATE_ENDPOINT = "https://wintershogun.tech/api/license/activate";
const ACCOUNT_PORTAL_URL = "https://wintershogun.tech/account";

export const TrialActivationModal: React.FC<TrialActivationModalProps> = ({
  isOpen,
  onClose,
  licenseStatus,
  onActivated,
}) => {
  const [licenseKeyInput, setLicenseKeyInput] = useState(() => {
    if (typeof window !== "undefined") {
      const p = new URLSearchParams(window.location.search).get("key_input");
      if (p) return p;
    }
    return "";
  });
  const [customerEmail, setCustomerEmail] = useState("");
  const [isSubmitting, setIsSubmitting] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [showManageDevicesHint, setShowManageDevicesHint] = useState(false);
  const [successMessage, setSuccessMessage] = useState<string | null>(null);
  const [copiedKey, setCopiedKey] = useState(false);
  const closeTimerRef = useRef<number | null>(null);

  useEffect(() => {
    if (!isOpen && closeTimerRef.current) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
    return () => {
      if (closeTimerRef.current) {
        window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = null;
      }
    };
  }, [isOpen]);

  if (!isOpen) return null;

  const isExpired = licenseStatus?.is_expired ?? false;
  const isLicensed = licenseStatus?.is_licensed ?? false;
  const trialDaysLimit = licenseStatus?.trial_days_limit ?? 7;
  const daysRemaining = licenseStatus?.days_remaining ?? trialDaysLimit;
  const daysElapsed = licenseStatus?.days_elapsed ?? 0;

  const handleOpenStore = async () => {
    await openExternalUrl(
      "https://lynterminal.wintershogun.tech/products/lynterminal"
    );
  };

  const handleActivate = async (e: React.FormEvent) => {
    e.preventDefault();
    const key = licenseKeyInput.trim().toUpperCase().replace(/\s+/g, "-");
    const email = customerEmail.trim().toLowerCase();

    if (!key) {
      setErrorMessage("Please enter your commercial license key.");
      return;
    }
    if (!email || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) {
      setErrorMessage("Please enter the exact buyer email linked to your WinterShogun account.");
      return;
    }

    setIsSubmitting(true);
    setErrorMessage(null);
    setShowManageDevicesHint(false);
    setSuccessMessage(null);

    try {
      const currentStatus = licenseStatus ?? (await api.getLicenseStatus());
      const machineHash = currentStatus.machine_hash;
      const deviceName = currentStatus.device_name || "Workstation";
      const platform = currentStatus.platform || "windows";

      if (!machineHash || machineHash.length !== 64) {
        throw new Error("Could not read hardware workstation ID. Please restart LynTerminal and try again.");
      }

      let serverResp: Response;
      const controller = new AbortController();
      const timeoutId = window.setTimeout(() => controller.abort(), 15000);
      try {
        serverResp = await fetch(LICENSE_ACTIVATE_ENDPOINT, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          signal: controller.signal,
          body: JSON.stringify({
            license_key: key,
            customer_email: email,
            machine_hash: machineHash,
            device_name: deviceName,
            platform,
            product_id: "lynterminal",
          }),
        });
      } catch (fetchErr) {
        if ((fetchErr as { name?: string } | null)?.name === "AbortError") {
          throw new Error("Activation request timed out after 15 seconds. Please check your internet connection and retry.");
        }
        throw new Error(
          "Could not reach wintershogun.tech. Internet access is needed once to bind your key to this PC; after activation billing runs 100% offline on this workstation (hardware or OS changes can unlink & re-activate via wintershogun.tech/account)."
        );
      } finally {
        window.clearTimeout(timeoutId);
      }

      const data = (await serverResp.json().catch(() => ({}))) as {
        success?: boolean;
        code?: string;
        message?: string;
        activation_cert?: string;
        license_key?: string;
      };

      if (!serverResp.ok || !data.success || !data.activation_cert) {
        if (data.code === "DEVICE_LIMIT_REACHED") {
          setShowManageDevicesHint(true);
        }
        throw new Error(
          data.message || "Activation verification failed. Confirm your license key and buyer email match your WinterShogun account."
        );
      }

      const updated = await api.activateLicense(
        data.license_key || key,
        email,
        data.activation_cert
      );

      if (updated.is_licensed) {
        setSuccessMessage("License verified & bound to this PC! Works 100% offline forever.");
        onActivated(updated);
        if (closeTimerRef.current) window.clearTimeout(closeTimerRef.current);
        closeTimerRef.current = window.setTimeout(() => {
          closeTimerRef.current = null;
          onClose();
        }, 1800);
      } else {
        setErrorMessage("Cryptographic certificate verification did not unlock workstation.");
      }
    } catch (err: unknown) {
      const msg =
        typeof err === "string"
          ? err
          : err instanceof Error
            ? err.message
            : "Failed to activate license key.";
      setErrorMessage(msg);
    } finally {
      setIsSubmitting(false);
    }
  };

  const handleCopyExistingKey = () => {
    if (licenseStatus?.license_key) {
      navigator.clipboard.writeText(licenseStatus.license_key).catch(() => {});
      setCopiedKey(true);
      setTimeout(() => setCopiedKey(false), 2000);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/20 backdrop-blur-[2px] animate-in fade-in duration-200">
      <div className="relative w-full max-w-[520px] rounded-3xl bg-white p-6 shadow-2xl border border-black/[0.08] text-black overflow-hidden lux-modal-card">
        {/* Close Button */}
        <button
          onClick={onClose}
          className="absolute top-4 right-4 p-1.5 text-neutral-400 hover:text-black rounded-full bg-black/5 hover:bg-black/10 transition-colors cursor-pointer"
          title="Close"
          aria-label="Close"
        >
          <X className="h-4 w-4" />
        </button>

        <div>
          {/* Header Status Crest */}
          <div className="flex items-center gap-3 mb-4 pr-8">
            <div
              className={`w-10 h-10 rounded-2xl flex items-center justify-center shrink-0 border ${
                isLicensed
                  ? "bg-emerald-50 text-emerald-600 border-emerald-200"
                  : isExpired
                  ? "bg-red-50 text-red-600 border-red-200"
                  : "bg-[#F5F5F7] text-neutral-900 border-black/[0.08]"
              }`}
            >
              {isLicensed ? (
                <ShieldCheck className="w-5 h-5" />
              ) : isExpired ? (
                <Lock className="w-5 h-5" />
              ) : (
                <Key className="w-5 h-5" />
              )}
            </div>

            <div className="min-w-0">
              <div className="flex items-center gap-2">
                <h2 className="text-lg font-extrabold text-neutral-900 tracking-tight leading-tight">
                  {isLicensed
                    ? "License Active"
                    : isExpired
                    ? "Trial Expired"
                    : `${trialDaysLimit}-Day Free Trial`}
                </h2>
                <span
                  className={`text-[10px] font-bold uppercase tracking-wider px-2 py-0.5 rounded-full border whitespace-nowrap ${
                    isLicensed
                      ? "bg-emerald-50 text-emerald-700 border-emerald-200"
                      : isExpired
                      ? "bg-red-50 text-red-700 border-red-200"
                      : "bg-[#F5F5F7] text-neutral-600 border-black/[0.08]"
                  }`}
                >
                  {isLicensed
                    ? "Verified"
                    : isExpired
                    ? "Locked"
                    : `${daysRemaining}d left`}
                </span>
              </div>
              <p className="text-xs text-neutral-500 mt-0.5 truncate">
                {isLicensed
                  ? "Perpetual offline license bound to this PC."
                  : isExpired
                  ? "Activate with your WinterShogun email & key to resume billing."
                  : `Day ${daysElapsed + 1} of ${trialDaysLimit} · All features unlocked.`}
              </p>
            </div>
          </div>

          {/* Expired Notice */}
          {isExpired && !isLicensed && (
            <div className="mb-3 rounded-xl bg-red-50 border border-red-200 px-3 py-2 text-[11px] text-red-700 flex items-center gap-2">
              <AlertTriangle className="w-3.5 h-3.5 text-red-600 shrink-0" />
              <span><strong>Billing locked.</strong> Past invoices remain safe.</span>
            </div>
          )}

          {/* Already Licensed Info Box */}
          {isLicensed ? (
            <div className="rounded-2xl bg-[#F9FAFB] border border-black/[0.06] p-4 space-y-2.5 font-mono text-xs text-black">
              <div className="flex items-center justify-between gap-2">
                <span className="text-neutral-500 text-[11px]">TIER</span>
                <span className="font-bold text-black text-[11px]">
                  {licenseStatus?.license_tier || "Commercial Lifetime"}
                </span>
              </div>
              <div className="flex items-center justify-between gap-2">
                <span className="text-neutral-500 text-[11px]">KEY</span>
                <div className="flex items-center gap-1.5 font-bold text-black">
                  <span className="text-[11px]">{licenseStatus?.license_key || "LYN-COMM-XXXX-XXXX-XXXX-XXXX"}</span>
                  <button
                    onClick={handleCopyExistingKey}
                    className="p-1 rounded bg-black/5 hover:bg-black/10 border border-black/10 text-black cursor-pointer"
                    title="Copy Key"
                  >
                    {copiedKey ? <Check className="w-3 h-3 text-emerald-600" /> : <Copy className="w-3 h-3" />}
                  </button>
                </div>
              </div>
              {licenseStatus?.customer_email && (
                <div className="flex items-center justify-between gap-2">
                  <span className="text-neutral-500 text-[11px]">ACCOUNT</span>
                  <span className="font-semibold text-black text-[11px] truncate">
                    {licenseStatus.customer_email}
                  </span>
                </div>
              )}
              <div className="flex items-center justify-between gap-2">
                <span className="text-neutral-500 text-[11px]">PC</span>
                <span className="inline-flex items-center gap-1 font-semibold text-black text-[11px]">
                  <Laptop className="w-3 h-3 text-neutral-600" />
                  <span>{licenseStatus?.device_name || "Workstation"}</span>
                </span>
              </div>
            </div>
          ) : (
            <div className="space-y-3">
              {/* Compact Purchase Strip */}
              <div className="rounded-2xl bg-[#F5F5F7] border border-black/[0.06] px-4 py-3 flex items-center justify-between gap-3">
                <div>
                  <span className="text-[10px] font-bold uppercase tracking-wider text-neutral-500 block">
                    Commercial License
                  </span>
                  <span className="text-sm font-extrabold text-neutral-900">
                    {isWindowsEdition(licenseStatus?.platform) ? "₹1,999" : "₹1,999 / $49"}
                  </span>
                  <span className="text-[11px] text-neutral-500 ml-1.5">one-time · lifetime</span>
                </div>

                <button
                  type="button"
                  onClick={() => void handleOpenStore()}
                  className="h-9 px-4 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white font-bold uppercase tracking-wider text-[11px] inline-flex items-center gap-1.5 shadow-sm transition active:scale-95 cursor-pointer shrink-0"
                >
                  <span>Buy Online</span>
                  <ExternalLink className="w-3 h-3" />
                </button>
              </div>

              {/* Activation Form Card */}
              <div className="rounded-2xl border border-black/[0.07] p-4 bg-white">
                <div className="flex items-center justify-between gap-2 mb-2.5">
                  <span className="text-[11px] font-bold uppercase tracking-wider text-neutral-900">
                    Activate Key
                  </span>
                  <button
                    type="button"
                    onClick={() => void openExternalUrl(ACCOUNT_PORTAL_URL)}
                    className="text-[11px] font-medium text-[#132340] hover:underline cursor-pointer inline-flex items-center gap-1"
                  >
                    <span>WinterShogun Account</span>
                    <ExternalLink className="w-3 h-3" />
                  </button>
                </div>

                <form onSubmit={handleActivate} className="space-y-2.5">
                  <div>
                    <label className="block text-[10px] font-semibold uppercase tracking-wide text-neutral-500 mb-1">
                      Account Email
                    </label>
                    <input
                      type="email"
                      required
                      placeholder="buyer@business.com"
                      value={customerEmail}
                      onChange={(e) => {
                        setCustomerEmail(e.target.value);
                        setErrorMessage(null);
                      }}
                      className="w-full rounded-xl border border-black/10 px-3 py-2 text-xs text-black placeholder-neutral-400 focus:outline-none focus:border-[#132340] focus:ring-2 focus:ring-[#132340]/15 bg-[#FAFAFA] focus:bg-white transition"
                    />
                  </div>

                  <div>
                    <label className="block text-[10px] font-semibold uppercase tracking-wide text-neutral-500 mb-1">
                      License Key
                    </label>
                    <input
                      type="text"
                      required
                      placeholder="LYN-COMM-XXXX-XXXX-XXXX-XXXX"
                      value={licenseKeyInput}
                      onChange={(e) => {
                        setLicenseKeyInput(e.target.value.toUpperCase());
                        setErrorMessage(null);
                      }}
                      className="w-full rounded-xl border border-black/10 px-3 py-2 text-xs font-mono text-black placeholder-neutral-400 focus:outline-none focus:border-[#132340] focus:ring-2 focus:ring-[#132340]/15 bg-[#FAFAFA] focus:bg-white transition uppercase tracking-wider"
                    />
                  </div>

                  {errorMessage && (
                    <div className="p-2 rounded-xl bg-red-50 border border-red-200 text-red-600 text-[11px] space-y-1.5">
                      <div className="flex items-start gap-1.5">
                        <AlertTriangle className="w-3.5 h-3.5 shrink-0 mt-0.5" />
                        <span>{errorMessage}</span>
                      </div>
                      {showManageDevicesHint && (
                        <button
                          type="button"
                          onClick={() => void openExternalUrl(ACCOUNT_PORTAL_URL)}
                          className="inline-flex items-center gap-1 px-2.5 py-0.5 rounded-full bg-red-600 hover:bg-red-700 text-white text-[10px] font-semibold cursor-pointer"
                        >
                          <span>Unlink Old PC</span>
                          <ExternalLink className="w-2.5 h-2.5" />
                        </button>
                      )}
                    </div>
                  )}

                  {successMessage && (
                    <div className="p-2 rounded-xl bg-emerald-50 border border-emerald-200 text-emerald-700 text-[11px] flex items-center gap-1.5 font-medium">
                      <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
                      <span>{successMessage}</span>
                    </div>
                  )}

                  <button
                    type="submit"
                    disabled={isSubmitting}
                    className="w-full h-10 rounded-full bg-neutral-900 hover:bg-black text-white font-bold uppercase tracking-wider text-[11px] flex items-center justify-center gap-1.5 transition active:scale-[0.98] disabled:opacity-60 cursor-pointer shadow-sm mt-1"
                  >
                    {isSubmitting ? (
                      <span>Verifying...</span>
                    ) : (
                      <>
                        <span>Verify &amp; Activate</span>
                        <ArrowRight className="w-3.5 h-3.5" />
                      </>
                    )}
                  </button>
                </form>
              </div>
            </div>
          )}
        </div>

        {/* Minimal Single-Line Footer */}
        <div className="mt-4 pt-3 border-t border-black/[0.06] flex flex-wrap items-center justify-between gap-2 text-[10px] text-neutral-500">
          <div className="flex items-center gap-1.5">
            <ShieldCheck className="w-3.5 h-3.5 text-emerald-600 shrink-0" />
            <span>Ed25519 Offline Verified</span>
          </div>
          <div className="flex items-center gap-2 font-semibold text-[#132340]">
            <button type="button" onClick={() => void openExternalUrl("https://wintershogun.tech/legal/eula")} className="hover:underline cursor-pointer">EULA</button>
            <span className="text-neutral-300">&middot;</span>
            <button type="button" onClick={() => void openExternalUrl("https://wintershogun.tech/legal/terms")} className="hover:underline cursor-pointer">Terms</button>
            <span className="text-neutral-300">&middot;</span>
            <button type="button" onClick={() => void openExternalUrl("https://wintershogun.tech/legal/privacy")} className="hover:underline cursor-pointer">Privacy</button>
          </div>
          <a href="mailto:support@wintershogun.tech" className="text-neutral-500 hover:text-black hover:underline">
            support@wintershogun.tech
          </a>
        </div>
      </div>
    </div>
  );
};
