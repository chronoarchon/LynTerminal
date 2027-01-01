import { useState, useEffect, useCallback, useRef, lazy, Suspense } from "react";
import { Sidebar } from "./components/Sidebar";
import { Header } from "./components/Header";
import { MobileNavBar } from "./components/MobileNavBar";
import { AppLockScreen } from "./components/AppLockScreen";
import { AppleDialogProvider, useAppleDialog } from "./components/common/AppleDialog";
import ErrorBoundary from "./components/common/ErrorBoundary";
import { CurrencyProvider } from "./context/CurrencyContext";
import { gstApi } from "./modules/india_gst/gstApi";
import type { GstSettings } from "./modules/india_gst/gstTypes";
import type { Settings, Item, Party, Invoice, DashboardSummary, AuthState, LicenseStatus, BankAccount, Expense } from "./types";
import type { LedgerInvoice } from "./types/ledger";
import { api } from "./services/api";
import { isWindowsEdition } from "./utils/platform";

import { DashboardView } from "./components/DashboardView";
import { POSBilling } from "./components/POSBilling";
import { InventoryView } from "./components/InventoryView";
import { PartiesView } from "./components/PartiesView";
import { InvoicesView } from "./components/InvoicesView";
import { ExpensesView } from "./components/ExpensesView";
import { StaffView } from "./components/StaffView";
import { CreditLedgerView } from "./components/CreditLedgerView";
import { NotificationsCenter } from "./components/NotificationsCenter";
import { useNotifications } from "./hooks/useNotifications";
import { startAppUpdater } from "./hooks/useAppUpdater";
import { ReportsView } from "./components/ReportsView";
import { AuditLogView } from "./components/AuditLogView";
import { SettingsView } from "./components/SettingsView";
const AccountingHub = lazy(() =>
  import("./modules/india_gst/AccountingHub").then((m) => ({ default: m.AccountingHub }))
);
const GSTPOSBilling = lazy(() =>
  import("./modules/india_gst/GSTPOSBilling").then((m) => ({ default: m.GSTPOSBilling }))
);
const CreditManagementView = lazy(() =>
  import("./modules/india_gst/CreditManagementView").then((m) => ({ default: m.CreditManagementView }))
);
const GSTR1ReportView = lazy(() =>
  import("./modules/india_gst/GSTR1ReportView").then((m) => ({ default: m.GSTR1ReportView }))
);
const GSTR3BReportView = lazy(() =>
  import("./modules/india_gst/GSTR3BReportView").then((m) => ({ default: m.GSTR3BReportView }))
);
const BusinessLoansView = lazy(() =>
  import("./components/BusinessLoansView").then((m) => ({ default: m.BusinessLoansView }))
);
import { TrialActivationModal } from "./components/TrialActivationModal";
import { GuidedTour } from "./components/common/GuidedTour";
import { ImagePasteModal } from "./components/common/ImagePasteModal";

const SetupWizardModal = lazy(() =>
  import("./components/SetupWizardModal").then((m) => ({ default: m.SetupWizardModal }))
);


function ViewFallback() {
  return (
    <div className="flex-1 flex items-center justify-center min-h-[360px]">
      <div className="flex flex-col items-center gap-2.5">
        <div className="w-6 h-6 border-2 border-white/60 border-t-transparent rounded-full animate-spin" />
        <span className="text-xs font-semibold text-neutral-400 tracking-tight">Loading</span>
      </div>
    </div>
  );
}

const IS_WINDOWS_HOST = isWindowsEdition();

const defaultSettings: Settings = {
  id: 1,
  business_name: "LynTerminal Store",
  tagline: IS_WINDOWS_HOST ? "Retail, Wholesale & India GST POS" : "Retail, Wholesale & Cafe Management",
  address: IS_WINDOWS_HOST ? "" : "100 Commercial Way, Suite 10",
  phone: IS_WINDOWS_HOST ? "" : "+1 (555) 012-3456",
  email: IS_WINDOWS_HOST ? "" : "orders@lynterminal.local",
  tax_id: IS_WINDOWS_HOST ? "" : "TAX-102938",
  currency_symbol: IS_WINDOWS_HOST ? "₹" : "$",
  currency_code: IS_WINDOWS_HOST ? "INR" : "USD",
  tax_name: IS_WINDOWS_HOST ? "GST" : "Sales Tax",
  default_tax_rate: IS_WINDOWS_HOST ? 18.0 : 8.5,
  invoice_prefix: "INV-",
  enable_godowns: true,
  terms_and_conditions:
    "Thank you for doing business with us! Goods once sold cannot be returned without original receipt.",
  tax_mode: IS_WINDOWS_HOST ? "INCLUSIVE" : "EXCLUSIVE",
  tax_preset: IS_WINDOWS_HOST ? "INDIA_GST" : "CUSTOM",
  preview_after_sale: false,
  auto_print: false,
};

export function AppContent() {
  const [gstModeSignal, setGstModeSignal] = useState<{ mode: "SALE" | "PURCHASE"; seq: number } | null>(null);
  const [activeTab, setActiveTab] = useState<string>(() => {
    if (typeof window !== "undefined") {
      const p = new URLSearchParams(window.location.search).get("tab");
      if (p) return p;
    }
    return "pos";
  });
  const [settings, setSettings] = useState<Settings>(defaultSettings);
  const [items, setItems] = useState<Item[]>([]);
  const [parties, setParties] = useState<Party[]>([]);
  const [invoices, setInvoices] = useState<Invoice[]>([]);
  const [summary, setSummary] = useState<DashboardSummary | null>(null);
  const [dashboardDetails, setDashboardDetails] = useState<{ bankAccounts: BankAccount[]; expenses: Expense[] }>({
    bankAccounts: [],
    expenses: [],
  });
  const dashboardRequested = useRef(false);
  const dashboardRequest = useRef(0);
  const dataRequest = useRef(0);
  const isDashboardActive = useRef(false);
  const [authState, setAuthState] = useState<AuthState | null>(null);
  const [isSetupOpen, setIsSetupOpen] = useState(() => {
    if (typeof window !== "undefined") {
      const p = new URLSearchParams(window.location.search);
      if (p.get("setup") === "1" || p.get("onboarding") === "1") return true;
    }
    return false;
  });
  const [isLocked, setIsLocked] = useState(() => {
    if (typeof window !== "undefined") {
      const p = new URLSearchParams(window.location.search);
      if (p.get("locked") === "1") return true;
    }
    return false;
  });
  const [initialLoading, setInitialLoading] = useState(true);
  const [creditorsRequest, setCreditorsRequest] = useState(0);
  const [duplicateDraft, setDuplicateDraft] = useState<{ seq: number; invoice: LedgerInvoice } | null>(null);
  const [notificationsOpen, setNotificationsOpen] = useState(false);
  const [showTourButton, setShowTourButton] = useState(() => {
    if (typeof window === "undefined") return true;
    try {
      return localStorage.getItem("lynterminal_show_tour_btn") !== "0";
    } catch {
      return true;
    }
  });
  useEffect(() => {
    const syncTourPref = () => {
      try {
        setShowTourButton(localStorage.getItem("lynterminal_show_tour_btn") !== "0");
      } catch {
        setShowTourButton(true);
      }
    };
    const openTour = () => setIsTourOpen(true);
    window.addEventListener("lynterminal_tour_btn_updated", syncTourPref);
    window.addEventListener("lynterminal_start_tour", openTour);
    return () => {
      window.removeEventListener("lynterminal_tour_btn_updated", syncTourPref);
      window.removeEventListener("lynterminal_start_tour", openTour);
    };
  }, []);
  const [isTourOpen, setIsTourOpen] = useState(() => {
    if (typeof window === "undefined") return false;
    if (new URLSearchParams(window.location.search).get("tour") === "1") return true;
    try {
      return !localStorage.getItem("lynterminal_tour_done");
    } catch {
      return false;
    }
  });
  const notifications = useNotifications(!initialLoading && !isLocked && !isSetupOpen, items, parties, invoices);
  useEffect(() => { startAppUpdater(); }, []);
  const [gstSettings, setGstSettings] = useState<GstSettings | null>(null);
  const [licenseStatus, setLicenseStatus] = useState<LicenseStatus | null>(null);
  const [visitedTabs, setVisitedTabs] = useState<Set<string>>(() => new Set([activeTab]));
  const { toast } = useAppleDialog();
  const [isLicenseModalOpen, setIsLicenseModalOpen] = useState(() => {
    if (typeof window !== "undefined") {
      const p = new URLSearchParams(window.location.search).get("modal");
      if (p === "license" || p === "key") return true;
    }
    return false;
  });

  const handleDuplicateInvoice = useCallback(async (invoiceId: string) => {
    try {
      const detail = await api.getInvoice(invoiceId);
      setDuplicateDraft({ seq: Date.now(), invoice: detail });
      const targetTab = gstSettings?.is_enabled && detail.invoice.tax_preset === "INDIA_GST" ? "gst_pos" : "pos";
      setActiveTab(targetTab);
      toast({ message: `Loaded ${detail.invoice.invoice_number} into editable POS draft`, type: "success" });
    } catch (e) {
      toast({ message: `Failed to duplicate bill: ${String(e)}`, type: "error" });
    }
  }, [gstSettings?.is_enabled, toast]);

  const handleLockApp = useCallback(async () => {
    try {
      await api.setAppLocked(true);
      setIsLocked(true);
    } catch (e) {
      console.error("Lock error:", e);
    }
  }, []);

  const loadDashboardDetails = useCallback(async () => {
    const request = ++dashboardRequest.current;
    const [bankAccounts, expenses] = await Promise.allSettled([
      api.listBankAccounts(),
      api.listExpenses(),
    ]);
    if (request !== dashboardRequest.current) return;
    if (bankAccounts.status === "rejected") console.error("Error fetching bank accounts:", bankAccounts.reason);
    if (expenses.status === "rejected") console.error("Error fetching expenses:", expenses.reason);
    setDashboardDetails((previous) => ({
      bankAccounts: bankAccounts.status === "fulfilled" ? bankAccounts.value : previous.bankAccounts,
      expenses: expenses.status === "fulfilled" ? expenses.value : previous.expenses,
    }));
    if (bankAccounts.status === "rejected" || expenses.status === "rejected") dashboardRequested.current = false;
  }, []);

  // Let metadata unlock the shell while the larger datasets load.
  const loadAllData = useCallback(async () => {
    const request = ++dataRequest.current;
    dashboardRequest.current++;
    try {
      // Phase 1: Essential configuration & security check (sub-10ms)
      const [fetchedSettings, fetchedAuth, fetchedGstSettings, fetchedLicense] = await Promise.all([
        api.getSettings().catch((e) => {
          console.error("Error fetching settings:", e);
          return defaultSettings;
        }),
        api.getAuthState().catch((e) => {
          console.error("Error fetching auth state:", e);
          return null;
        }),
        gstApi.getGstSettings().catch((e) => {
          console.error("Error fetching GST settings:", e);
          return null;
        }),
        api.getLicenseStatus().catch((e) => {
          console.error("Error fetching license status:", e);
          return null;
        }),
      ]);

      if (request !== dataRequest.current) return;
      if (fetchedSettings) setSettings(fetchedSettings);
      if (fetchedGstSettings) setGstSettings(fetchedGstSettings);
      if (fetchedLicense) {
        setLicenseStatus(fetchedLicense);
        // Only auto-open the license modal on Windows (Linux is free — no trial)
        if (fetchedLicense.is_expired && !fetchedLicense.is_licensed && fetchedLicense.platform !== "linux") {
          setIsLicenseModalOpen(true);
        }
      }


      if (fetchedAuth) {
        setAuthState(fetchedAuth);
        if (!fetchedAuth.is_setup_completed) {
          setIsSetupOpen(true);
        } else if (fetchedAuth.is_locked) {
          setIsLocked(true);
        }
      } else {
        // Fail closed: if auth state cannot be read transiently, keep workstation locked.
        setIsLocked(true);
      }

      // Unblock UI skeleton immediately!
      setInitialLoading(false);

      // Privacy & battery: skip loading shop data while workstation is locked.
      if (!fetchedAuth || fetchedAuth.is_locked) {
        return;
      }

      const refreshDashboard = isDashboardActive.current;
      dashboardRequested.current = refreshDashboard;
      const [itemsResult, partiesResult, invoicesResult, summaryResult] = await Promise.allSettled([
        api.listItems(),
        api.listParties(),
        api.listInvoices(),
        api.getDashboardSummary(),
        refreshDashboard ? loadDashboardDetails() : Promise.resolve(),
      ]);

      if (request !== dataRequest.current) return;
      if (itemsResult.status === "fulfilled") setItems(itemsResult.value);
      if (partiesResult.status === "fulfilled") setParties(partiesResult.value);
      if (invoicesResult.status === "fulfilled") setInvoices(invoicesResult.value);
      if (summaryResult.status === "fulfilled") setSummary(summaryResult.value);
      for (const result of [itemsResult, partiesResult, invoicesResult, summaryResult]) {
        if (result.status === "rejected") console.error(result.reason);
      }
    } catch (err) {
      console.error("Fatal error loading LynTerminal data:", err);
      if (request === dataRequest.current) setInitialLoading(false);
    }
  }, [loadDashboardDetails]);

  const refreshOperationalData = useCallback(async () => {
    const request = ++dataRequest.current;
    dashboardRequest.current++;
    try {
      const refreshDashboard = isDashboardActive.current;
      dashboardRequested.current = refreshDashboard;
      const [itemsResult, partiesResult, invoicesResult, summaryResult] = await Promise.allSettled([
        api.listItems(),
        api.listParties(),
        api.listInvoices(),
        api.getDashboardSummary(),
        refreshDashboard ? loadDashboardDetails() : Promise.resolve(),
      ]);
      if (request !== dataRequest.current) return;
      if (itemsResult.status === "fulfilled") setItems(itemsResult.value);
      if (partiesResult.status === "fulfilled") setParties(partiesResult.value);
      if (invoicesResult.status === "fulfilled") setInvoices(invoicesResult.value);
      if (summaryResult.status === "fulfilled") setSummary(summaryResult.value);
    } catch (err) {
      console.error("Error refreshing operational data:", err);
    }
  }, [loadDashboardDetails]);

  const handleUnlocked = useCallback(() => {
    setIsLocked(false);
    void loadAllData();
  }, [loadAllData]);

  useEffect(() => {
    void loadAllData();
  }, [loadAllData]);

  useEffect(() => {
    setVisitedTabs((prev) => {
      if (prev.has(activeTab)) return prev;
      const next = new Set(prev);
      next.add(activeTab);
      return next;
    });
  }, [activeTab]);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      import("@tauri-apps/api/event")
        .then(({ listen }) =>
          listen<string>("backup-warning", (event) => {
            toast({
              message: String(event.payload || "Automatic database backup failed."),
              type: "error",
            });
          })
        )
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {});
    }
    return () => {
      if (unlisten) unlisten();
    };
  }, [toast]);

  useEffect(() => {
    isDashboardActive.current = activeTab === "dashboard";
    if (initialLoading || !isDashboardActive.current || dashboardRequested.current) return;
    dashboardRequested.current = true;
    void loadDashboardDetails();
  }, [activeTab, initialLoading, loadDashboardDetails]);

  const isGstActive = settings.currency_code === "INR" && (gstSettings?.is_enabled ?? true);

  useEffect(() => {
    if (!initialLoading && !isGstActive && ["gst_hub", "gst_pos", "gst_credit", "gstr1", "gstr3b"].includes(activeTab)) {
      setActiveTab("pos");
    }
  }, [initialLoading, isGstActive, activeTab]);

  // Global hotkeys (F1 for Accounting Hub, F2 for POS, F4 Contra, F6 Receipt/Credit, F8 GST POS, F9 Purchase, Ctrl+1..0 for tabs)
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (isLocked || isSetupOpen || isLicenseModalOpen) return;
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable)
      ) {
        return;
      }

      if (e.key === "F2") {
        e.preventDefault();
        setActiveTab("pos");
      } else if (e.key === "F8") {
        e.preventDefault();
        if (isGstActive) {
          setActiveTab("gst_pos");
          setGstModeSignal((prev) => ({ mode: "SALE", seq: (prev?.seq ?? 0) + 1 }));
        } else {
          setActiveTab("pos");
        }
      } else if (e.key === "F6") {
        e.preventDefault();
        setActiveTab(isGstActive ? "gst_credit" : "invoices");
      } else if (e.key === "F4") {
        e.preventDefault();
        setActiveTab("expenses");
      } else if (e.key === "F9") {
        e.preventDefault();
        if (isGstActive) {
          setActiveTab("gst_pos");
          setGstModeSignal((prev) => ({ mode: "PURCHASE", seq: (prev?.seq ?? 0) + 1 }));
        } else {
          setActiveTab("invoices");
        }
      } else if (e.key === "F1") {
        e.preventDefault();
        setActiveTab(isGstActive ? "gst_hub" : "dashboard");
      } else if (!e.ctrlKey && !e.metaKey && !e.altKey && (e.key === "l" || e.key === "L")) {
        e.preventDefault();
        setActiveTab("loans");
      } else if (e.ctrlKey || e.metaKey) {
        if (e.key === "1") {
          e.preventDefault();
          setActiveTab("dashboard");
        } else if (e.key === "2") {
          e.preventDefault();
          setActiveTab("pos");
        } else if (e.key === "3") {
          e.preventDefault();
          setActiveTab("inventory");
        } else if (e.key === "4") {
          e.preventDefault();
          setActiveTab("parties");
        } else if (e.key === "5") {
          e.preventDefault();
          setActiveTab("invoices");
        } else if (e.key === "6") {
          e.preventDefault();
          setActiveTab("expenses");
        } else if (e.key === "7") {
          e.preventDefault();
          setActiveTab("staff");
        } else if (e.key === "8") {
          e.preventDefault();
          setActiveTab("reports");
        } else if (e.key === "9") {
          e.preventDefault();
          setActiveTab("audit");
        } else if (e.key === "0") {
          e.preventDefault();
          setActiveTab("settings");
        } else if (e.key === "l" || e.key === "L") {
          e.preventDefault();
          handleLockApp();
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [isGstActive, isLocked, isSetupOpen, isLicenseModalOpen, handleLockApp]);

  const handleSettingsUpdated = (newSettings: Settings) => {
    setSettings(newSettings);
    loadAllData();
  };

  if (initialLoading) {
    return (
      <div className="h-screen w-screen bg-[#F5F5F7] flex flex-col items-center justify-center text-[#1D1D1F]">
        <div className="w-14 h-14 rounded-2xl bg-[#132340] flex items-center justify-center mb-4 shadow-xl">
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="white"
            strokeWidth="2.2"
            strokeLinecap="round"
            strokeLinejoin="round"
            className="w-7 h-7"
          >
            <rect x="3" y="4" width="18" height="16" rx="3" />
            <path d="M7 8h10" />
            <path d="M7 12h5" />
            <path d="M7 16h3" />
            <circle cx="16" cy="14" r="1.5" fill="white" />
          </svg>
        </div>
        <div className="text-sm font-semibold tracking-tight text-[#1D1D1F]">
          LynTerminal Business Engine
        </div>
        <div className="text-xs text-[#86868B] mt-1 font-mono">
          Embedded SQLite WAL · 100% Offline
        </div>
      </div>
    );
  }

  const renderCachedViews = () => {
    const viewConfigs: { id: string; node: React.ReactNode }[] = [
      {
        id: "dashboard",
        node: (
          <DashboardView
            summary={summary}
            settings={settings}
            parties={parties}
            items={items}
            invoices={invoices}
            bankAccounts={dashboardDetails.bankAccounts}
            expenses={dashboardDetails.expenses}
            gstSettings={gstSettings}
            onNavigate={setActiveTab}
            onRefresh={refreshOperationalData}
          />
        ),
      },
      {
        id: "pos",
        node: (
          <POSBilling
            settings={settings}
            items={items}
            parties={parties}
            invoices={invoices}
            licenseStatus={licenseStatus}
            isActive={activeTab === "pos"}
            duplicateDraft={duplicateDraft}
            onInvoiceCreated={refreshOperationalData}
            onRefreshData={refreshOperationalData}
            onOpenLicenseModal={() => setIsLicenseModalOpen(true)}
          />
        ),
      },
      {
        id: "inventory",
        node: (
          <InventoryView
            items={items}
            settings={settings}
            onRefresh={refreshOperationalData}
          />
        ),
      },
      {
        id: "parties",
        node: (
          <PartiesView
            parties={parties}
            settings={settings}
            onRefresh={refreshOperationalData}
          />
        ),
      },
      {
        id: "invoices",
        node: (
          <InvoicesView
            invoices={invoices}
            items={items}
            parties={parties}
            settings={settings}
            onRefresh={refreshOperationalData}
            onDuplicateInvoice={(id) => { void handleDuplicateInvoice(id); }}
            showGst={isGstActive}
          />
        ),
      },
      {
        id: "expenses",
        node: (
          <ExpensesView
            settings={settings}
            onRefreshSummary={refreshOperationalData}
          />
        ),
      },
      {
        id: "loans",
        node: <BusinessLoansView settings={settings} onRefresh={refreshOperationalData} />,
      },
      {
        id: "staff",
        node: (
          <StaffView
            settings={settings}
            onRefreshAll={refreshOperationalData}
          />
        ),
      },
      {
        id: "credit_ledger",
        node: <CreditLedgerView parties={parties} settings={settings} onDataRefresh={refreshOperationalData} isActive={activeTab === "credit_ledger"} />,
      },
      {
        id: "reports",
        node: (
          <ReportsView
            settings={settings}
            summary={summary}
          />
        ),
      },
      {
        id: "audit",
        node: (
          <AuditLogView
            settings={settings}
            onRefreshAll={loadAllData}
          />
        ),
      },
      {
        id: "settings",
        node: (
          <SettingsView
            settings={settings}
            gstSettings={gstSettings}
            licenseStatus={licenseStatus}
            onSettingsUpdated={handleSettingsUpdated}
            onLockApp={handleLockApp}
            onOpenLicenseModal={() => setIsLicenseModalOpen(true)}
          />
        ),
      },
    ];

    if (gstSettings) {
      viewConfigs.push(
        {
          id: "gst_hub",
          node: (
            <AccountingHub
              settings={settings}
              gstSettings={gstSettings}
              onNavigateTab={setActiveTab}
            />
          ),
        },
        {
          id: "gst_pos",
          node: (
            <GSTPOSBilling
              settings={settings}
              gstSettings={gstSettings}
              items={items}
              parties={parties}
              invoices={invoices}
              licenseStatus={licenseStatus}
              isActive={activeTab === "gst_pos"}
              requestedBillMode={gstModeSignal}
              duplicateDraft={duplicateDraft}
              onInvoiceCreated={refreshOperationalData}
              onRefreshData={refreshOperationalData}
              onOpenLicenseModal={() => setIsLicenseModalOpen(true)}
            />
          ),
        },
        {
          id: "gst_credit",
          node: (
            <CreditManagementView
              creditorsRequest={creditorsRequest}
              settings={settings}
              parties={parties}
              onRefresh={refreshOperationalData}
            />
          ),
        },
        { id: "gstr1", node: <GSTR1ReportView isActive={activeTab === "gstr1"} /> },
        { id: "gstr3b", node: <GSTR3BReportView isActive={activeTab === "gstr3b"} /> }
      );
    }

    return viewConfigs
      .filter((view) => visitedTabs.has(view.id) || activeTab === view.id)
      .map((view) => {
        const isCurrent = activeTab === view.id;
        return (
          <div key={view.id} className={isCurrent ? "contents" : "hidden"} aria-hidden={!isCurrent}>
            <ErrorBoundary
              resetKey={view.id}
              fallbackTitle="View failed to load"
              onReset={refreshOperationalData}
            >
              <Suspense fallback={<ViewFallback />}>
                {view.node}
              </Suspense>
            </ErrorBoundary>
          </div>
        );
      });
  };

  return (
    <CurrencyProvider symbol={settings.currency_symbol} code={settings.currency_code}>
      <div className="h-screen w-screen overflow-hidden flex bg-[#F5F5F7] select-none text-[#1D1D1F]">
        {/* Desktop Sidebar (Hidden on mobile/tablet < lg) */}
        <div className="hidden lg:flex h-full shrink-0">
          <Sidebar
            activeTab={activeTab}
            onSelectTab={setActiveTab}
            lowStockCount={summary?.low_stock_count ?? 0}
            showGst={isGstActive}
            licenseStatus={licenseStatus}
            onOpenLicenseModal={() => setIsLicenseModalOpen(true)}
          />
        </div>

        {/* Main Application Area */}
        <div className="flex flex-col flex-1 min-w-0 h-full overflow-hidden bg-[#F5F5F7] relative">
          <Header
            settings={settings}
            onOpenNotifications={() => { setNotificationsOpen(true); }}
            unreadNotifications={notifications.unreadCount}
            onStartTour={showTourButton ? () => setIsTourOpen(true) : undefined}
            licenseStatus={licenseStatus}
            onOpenQuickSale={() => {
              if (licenseStatus?.is_expired && !licenseStatus?.is_licensed && licenseStatus?.platform !== "linux") {
                setIsLicenseModalOpen(true);
              } else {
                setActiveTab(isGstActive ? "gst_pos" : "pos");
              }
            }}
            onLockApp={handleLockApp}
            onOpenLicenseModal={() => setIsLicenseModalOpen(true)}
          />

          {notificationsOpen && !isLocked && !isSetupOpen && <NotificationsCenter state={notifications} onClose={() => setNotificationsOpen(false)} onNavigate={tab => {
            if (tab === "gst_credit") setCreditorsRequest(n => n + 1);
            setActiveTab(tab === "gst_credit" && !isGstActive ? "parties" : tab);
          }} />}

          <main
            className={`flex-1 min-w-0 min-h-0 ${
              activeTab === "pos" || activeTab === "gst_pos"
                ? "h-[calc(100vh-3.5rem)] overflow-hidden p-0"
                : "main-scroll-container overflow-y-auto p-4 sm:p-6 lg:p-8 pb-24 lg:pb-8"
            }`}
          >
            {renderCachedViews()}
          </main>

          {/* Mobile Bottom Navigation Bar (Shows on screens < lg) */}
          <div className="lg:hidden">
            <MobileNavBar
              activeTab={activeTab}
              onSelectTab={setActiveTab}
              lowStockCount={summary?.low_stock_count ?? 0}
              showGst={isGstActive}
            />
          </div>
        </div>

        {/* First-time Onboarding & Privacy Setup Wizard */}
        <ErrorBoundary fallbackTitle="Onboarding wizard failed to load">
          <Suspense fallback={null}>
            <SetupWizardModal
              isOpen={isSetupOpen}
              platform={licenseStatus?.platform}
              onComplete={async (selectedCurrencyCode) => {
                setIsSetupOpen(false);
                await loadAllData();
                if (selectedCurrencyCode === "INR") {
                  setActiveTab("gst_pos");
                }
              }}
            />
          </Suspense>
        </ErrorBoundary>

        {/* Sovereign Master Lock Screen */}
        <AppLockScreen
          isLocked={isLocked}
          settings={settings}
          authState={authState}
          onUnlocked={handleUnlocked}
        />

        {/* Commercial License & 7-Day Trial Activation Modal — Windows only */}
        {licenseStatus?.platform !== "linux" && (
          <TrialActivationModal
            isOpen={isLicenseModalOpen}
            onClose={() => setIsLicenseModalOpen(false)}
            licenseStatus={licenseStatus}
            onActivated={(updated) => {
              setLicenseStatus(updated);
              loadAllData();
            }}
          />
        )}
        {/* Universal Clipboard Image Paste Modal */}
        {!isLocked && !isSetupOpen && <ImagePasteModal onNavigateTab={setActiveTab} />}
        {/* First-Time & Replayable Interactive Guided Tour */}
        {!isLocked && !isSetupOpen && (
          <GuidedTour
            isOpen={isTourOpen}
            onNavigate={setActiveTab}
            onClose={() => {
              setIsTourOpen(false);
              try {
                localStorage.setItem("lynterminal_tour_done", "1");
              } catch {
                // ignore storage errors
              }
            }}
          />
        )}
      </div>

    </CurrencyProvider>
  );
}

export function App() {
  return (
    <AppleDialogProvider>
      <AppContent />
    </AppleDialogProvider>
  );
}

export default App;
