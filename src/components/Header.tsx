import { displayDate } from "../utils/dateUtils";
import React from "react";
import {
  Plus,
  Store,
  Calendar,
  CheckCircle2,
  Lock,
  Key,
  ShieldCheck,
  AlertTriangle,
  Bell,
  ArrowUpCircle,
  Compass,
} from "lucide-react";
import type { Settings, LicenseStatus } from "../types";
import { Logo } from "./Logo";
import { useCurrency } from "../context/CurrencyContext";
import { formatShortcut, isWindowsEdition } from "../utils/platform";
import { useAppUpdater } from "../hooks/useAppUpdater";

interface HeaderProps {
  settings: Settings | null;
  licenseStatus?: LicenseStatus | null;
  onOpenQuickSale: () => void;
  onLockApp?: () => void;
  onOpenLicenseModal?: () => void;
  onOpenNotifications: () => void;
  unreadNotifications: number;
  onStartTour?: () => void;
}

export const Header: React.FC<HeaderProps> = ({
  settings,
  licenseStatus,
  onOpenQuickSale,
  onLockApp,
  onOpenLicenseModal,
  onOpenNotifications,
  unreadNotifications,
  onStartTour,
}) => {
  const { currencyCode } = useCurrency();
  const update = useAppUpdater();
  const [customLogo, setCustomLogo] = React.useState<string | null>(() => {
    if (typeof window !== "undefined") {
      return localStorage.getItem("lynterminal_custom_logo");
    }
    return null;
  });

  React.useEffect(() => {
    const handleLogoUpdate = (e: Event) => {
      const customEvent = e as CustomEvent<string | null>;
      setCustomLogo(customEvent.detail || null);
    };
    window.addEventListener("lynterminal_logo_updated", handleLogoUpdate);
    return () => window.removeEventListener("lynterminal_logo_updated", handleLogoUpdate);
  }, []);

  const today = displayDate(new Date());

  return (
    <header className="h-14 border-b border-black/[0.07] bg-white px-3 sm:px-6 flex items-center justify-between gap-2 select-none shrink-0 z-20 overflow-hidden">
      {/* Left: Mobile Brand / Store Identifier */}
      <div className="flex items-center gap-2 sm:gap-3 min-w-0">
        <div className="lg:hidden shrink-0">
          <Logo showText={false} size={28} light />
        </div>

        <div
          className="flex items-center gap-1.5 sm:gap-2 px-2 sm:px-2.5 py-1 rounded-xl bg-[#F5F5F7] border border-black/[0.05] group transition cursor-pointer hover:bg-neutral-200/70 min-w-0"
          title={`Store Profile & Logo Active (${formatShortcut("V")} anywhere to paste image)`}
          onClick={() => {
            window.dispatchEvent(new CustomEvent("lynterminal_open_image_paste"));
          }}
        >
          <div className="w-2 h-2 rounded-full bg-[#34C759] shrink-0" />
          {customLogo ? (
            <img
              src={customLogo}
              alt="Store Logo"
              className="w-4 h-4 rounded-md object-cover border border-black/10 shrink-0 shadow-2xs"
            />
          ) : (
            <Store className="w-3.5 h-3.5 text-[#6E6E73] shrink-0" />
          )}
          <span className="text-xs font-semibold text-[#1D1D1F] max-w-[78px] sm:max-w-[200px] truncate">
            {settings?.business_name || "LynTerminal Store"}
          </span>
          <span className="hidden sm:inline text-[10px] text-[#6E6E73] font-mono font-medium bg-white px-1.5 py-0.5 rounded border border-black/[0.06] shrink-0">
            {isWindowsEdition(licenseStatus?.platform)
              ? "INR"
              : currencyCode || settings?.currency_code || "USD"}
          </span>
        </div>

        <div className="hidden md:flex items-center gap-1.5 text-xs text-[#86868B] font-medium ml-2 whitespace-nowrap">
          <Calendar className="w-3.5 h-3.5 text-[#86868B]" />
          <span>{today}</span>
        </div>
      </div>

      {/* Right Controls: Trial / License Badge + Offline Status + Actions */}
      <div className="flex items-center gap-1.5 sm:gap-2.5 shrink-0">
        {/* Trial & License Badge — hidden on Linux (community edition is free) */}
        {licenseStatus && licenseStatus.platform !== "linux" && (
          <button
            onClick={onOpenLicenseModal}
            className={`inline-flex items-center gap-1.5 px-2.5 sm:px-3 py-1 rounded-full text-[11px] font-semibold border transition apple-press cursor-pointer whitespace-nowrap shrink-0 ${
              licenseStatus.is_licensed
                ? "bg-white text-emerald-600 border-emerald-200 hover:bg-neutral-50 shadow-2xs"
                : licenseStatus.is_expired
                ? "bg-red-50 text-red-600 border-red-200 animate-pulse"
                : "bg-white text-black border-black/10 hover:bg-neutral-50 shadow-2xs"
            }`}
            title="Commercial License"
          >
            {licenseStatus.is_licensed ? (
              <>
                <ShieldCheck className="w-3 h-3 text-emerald-600 shrink-0" />
                <span>Licensed</span>
              </>
            ) : licenseStatus.is_expired ? (
              <>
                <AlertTriangle className="w-3 h-3 text-red-600 shrink-0" />
                <span>Expired</span>
              </>
            ) : (
              <>
                <Key className="w-3 h-3 text-neutral-600 shrink-0" />
                <span>Trial · {licenseStatus.days_remaining}d<span className="hidden sm:inline"> Left</span></span>
              </>
            )}
          </button>
        )}

        <div className="hidden sm:flex items-center gap-1.5 px-2.5 py-1 text-xs text-neutral-500 font-medium whitespace-nowrap">
          <CheckCircle2 className="w-3.5 h-3.5 text-emerald-600" />
          <span>Offline & Private</span>
        </div>

        {onStartTour && (
          <button
            type="button"
            data-tour="tour-btn"
            onClick={onStartTour}
            className="hidden sm:inline-flex items-center gap-1 px-2.5 py-1.5 rounded-full border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#132340] text-xs font-semibold shadow-2xs transition apple-press cursor-pointer whitespace-nowrap shrink-0"
            title="Start Interactive Walkthrough Tour"
          >
            <Compass className="w-3.5 h-3.5 shrink-0" />
            <span>Tour</span>
          </button>
        )}

        <button type="button" onClick={onOpenNotifications} aria-label={`Notifications, ${unreadNotifications} unread`} aria-haspopup="dialog" title="Notifications" className="relative p-2 rounded-full border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-neutral-600">
          <Bell className="w-4 h-4" />
          {unreadNotifications > 0 && <span className="absolute -top-1 -right-1 min-w-4 h-4 px-1 rounded-full bg-red-500 text-white text-[9px] font-bold flex items-center justify-center">{unreadNotifications > 99 ? "99+" : unreadNotifications}</span>}
        </button>

        {update.available && (
          <button type="button" onClick={onOpenNotifications} title={`LynTerminal ${update.version} is available`} aria-label={`Update Available: LynTerminal ${update.version}. Open notifications`} className="inline-flex items-center gap-1.5 rounded-full border border-blue-200/70 bg-blue-50 px-2.5 py-1 text-[11px] font-semibold text-[#132340] hover:bg-blue-100 transition-colors">
            <ArrowUpCircle className="h-3.5 w-3.5" />
            <span className="hidden sm:inline">Update Available</span>
          </button>
        )}

        {onLockApp && (
          <button
            data-tour="lock-btn"
            onClick={onLockApp}
            className="inline-flex items-center gap-1.5 px-2.5 sm:px-3 py-1.5 rounded-full border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-2xs transition apple-press cursor-pointer whitespace-nowrap shrink-0"
            title={`Lock Workstation (${formatShortcut("L")})`}
          >
            <Lock className="w-3.5 h-3.5 text-neutral-600 shrink-0" />
            <span className="hidden sm:inline">Lock</span>
            <kbd className="hidden md:inline-block ml-0.5 px-1 py-0.5 bg-black/[0.05] rounded text-[9px] font-mono text-neutral-500">
              {formatShortcut("L")}
            </kbd>
          </button>
        )}

        <button
          onClick={onOpenQuickSale}
          className="inline-flex items-center gap-1 sm:gap-1.5 px-2.5 sm:px-3.5 py-1.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-bold uppercase tracking-wider shadow-xs transition apple-press cursor-pointer whitespace-nowrap shrink-0"
          title="Open Register (F2)"
        >
          <Plus className="w-3.5 h-3.5 stroke-[2.5] shrink-0" />
          <span><span className="hidden sm:inline">New </span>Sale</span>
          <kbd className="hidden sm:inline-block ml-1 px-1.5 py-0.5 bg-white/20 rounded text-[9px] font-mono text-white">
            F2
          </kbd>
        </button>
      </div>
    </header>
  );
};

