import type { Invoice, InvoiceDetail } from "./types";
import type { CompleteGstInvoice } from "./modules/india_gst/gstTypes";
import { getLocalDateString, getLocalDateOffset } from "./utils/date";
import { APP_VERSION } from "./version";

export const mockSettings = {
  id: 1,
  business_name: "LynTerminal Flagship Store",
  tagline: "Autonomous Retail & Specialty Cafe POS",
  address: "742 Commercial District, Suite 100",
  phone: "+1 (555) 234-5678",
  email: "counter@lynterminal.store",
  tax_id: "US-TAX-8829104",
  currency_symbol: "$",
  currency_code: "USD",
  tax_name: "Sales Tax",
  default_tax_rate: 8.5,
  invoice_prefix: "INV-2026-",
  enable_godowns: true,
  terms_and_conditions: "All sales final. Goods covered under 100% offline guarantee.",
  tax_mode: "EXCLUSIVE" as const,
  tax_preset: "CUSTOM" as const,
  preview_after_sale: false,
  auto_print: false,
  opening_cash: 500.0,
  opening_bank: 12000.0,
  capital_cash: 500.0,
  capital_bank: 12000.0,
  capital_mode: "SPLIT" as "CASH" | "BANK" | "SPLIT",
  opening_balance_mode: "SPLIT" as "CASH" | "BANK" | "SPLIT",
  printer_type: "BROWSER_DIALOG" as const,
  printer_target: "",
  paper_width: "80mm" as const,
  auto_cut: true,
  open_cash_drawer: false,
};

export const mockItems = [
  {
    id: "it-1",
    name: "Ethiopian Yirgacheffe Beans (500g)",
    brand: "Yirgacheffe",
    size: "500g",
    sku: "COF-001",
    barcode: "8901001",
    category: "Specialty Coffee",
    unit: "pack",
    purchase_price: 11.5,
    sale_price: 22.0,
    stock_quantity: 48,
    min_stock_alert: 10,
    godown: "Front Display",
    created_at: "2026-11-01",
  },
  {
    id: "it-2",
    name: "Cold Brew Concentrate (1L)",
    sku: "COF-002",
    barcode: "8901002",
    category: "Specialty Coffee",
    unit: "bottle",
    purchase_price: 7.8,
    sale_price: 16.0,
    stock_quantity: 24,
    min_stock_alert: 8,
    godown: "Cold Storage",
    created_at: "2026-11-01",
  },
  {
    id: "it-3",
    name: "Ceremonial Grade Uji Matcha Jar",
    sku: "TEA-001",
    barcode: "8901003",
    category: "Artisan Tea",
    unit: "jar",
    purchase_price: 14.0,
    sale_price: 28.0,
    stock_quantity: 18,
    min_stock_alert: 5,
    godown: "Front Display",
    created_at: "2026-11-02",
  },
  {
    id: "it-4",
    name: "Artisan Almond Croissant",
    sku: "BAK-001",
    barcode: "8901004",
    category: "Bakery",
    unit: "pcs",
    purchase_price: 1.8,
    sale_price: 4.75,
    stock_quantity: 42,
    min_stock_alert: 12,
    godown: "Bakery Case",
    created_at: "2026-11-03",
  },
  {
    id: "it-5",
    name: "Sourdough Country Loaf",
    sku: "BAK-002",
    barcode: "8901005",
    category: "Bakery",
    unit: "loaf",
    purchase_price: 2.8,
    sale_price: 7.5,
    stock_quantity: 26,
    min_stock_alert: 6,
    godown: "Bakery Case",
    created_at: "2026-11-03",
  },
  {
    id: "it-6",
    name: "Dark Chocolate Espresso Truffles",
    sku: "BAK-003",
    barcode: "8901006",
    category: "Bakery",
    unit: "box",
    purchase_price: 5.5,
    sale_price: 12.0,
    stock_quantity: 16,
    min_stock_alert: 8,
    godown: "Front Display",
    created_at: "2026-11-04",
  },
  {
    id: "it-7",
    name: "Matte Charcoal Ceramic Mug (12oz)",
    sku: "MRC-001",
    barcode: "8901007",
    category: "Merchandise",
    unit: "pcs",
    purchase_price: 5.2,
    sale_price: 16.0,
    stock_quantity: 35,
    min_stock_alert: 8,
    godown: "Warehouse A",
    created_at: "2026-11-05",
  },
  {
    id: "it-8",
    name: "Stainless Insulated Tumbler 16oz",
    sku: "MRC-002",
    barcode: "8901008",
    category: "Merchandise",
    unit: "pcs",
    purchase_price: 9.0,
    sale_price: 24.5,
    stock_quantity: 30,
    min_stock_alert: 6,
    godown: "Warehouse A",
    created_at: "2026-11-05",
  },
  {
    id: "it-9",
    name: "Hand Drip Glass Carafe & Filter Set",
    sku: "MRC-003",
    barcode: "8901009",
    category: "Merchandise",
    unit: "set",
    purchase_price: 17.5,
    sale_price: 38.0,
    stock_quantity: 12,
    min_stock_alert: 4,
    godown: "Warehouse B",
    created_at: "2026-11-06",
  },
  {
    id: "it-10",
    name: "Oat Milk Barista Blend (6x1L Box)",
    sku: "SUP-001",
    barcode: "8901010",
    category: "Supplies",
    unit: "box",
    purchase_price: 13.0,
    sale_price: 21.0,
    stock_quantity: 28,
    min_stock_alert: 8,
    godown: "Cold Storage",
    created_at: "2026-11-07",
  },
];

export const mockParties = [
  {
    id: "pa-1",
    name: "Alexander Wright",
    party_type: "CUSTOMER" as const,
    phone: "+1 (555) 0121",
    email: "alexander.w@studio.design",
    address: "142 Beverly Blvd",
    tax_number: "CUST-901",
    opening_balance: 0,
    current_balance: 0,
    created_at: "2026-11-01",
  },
  {
    id: "pa-2",
    name: "Sophia Lin & Partners",
    party_type: "CUSTOMER" as const,
    phone: "+1 (555) 0134",
    email: "sophia@linarchitects.com",
    address: "88 Design District Ave",
    tax_number: "CUST-902",
    opening_balance: 0,
    current_balance: 145.0,
    created_at: "2026-11-02",
  },
  {
    id: "pa-3",
    name: "Marcus Vance",
    party_type: "CUSTOMER" as const,
    phone: "+1 (555) 0145",
    email: "marcus.v@acme.org",
    address: "45 Wall Street",
    tax_number: "CUST-903",
    opening_balance: 0,
    current_balance: 0,
    created_at: "2026-11-02",
  },
  {
    id: "pa-4",
    name: "Bella Terra Roasters",
    party_type: "VENDOR" as const,
    phone: "+1 (555) 0188",
    email: "orders@bellaterra.coffee",
    address: "400 Harbor Pier",
    tax_number: "VEN-401",
    opening_balance: 0,
    current_balance: -380.0,
    created_at: "2026-11-01",
  },
  {
    id: "pa-5",
    name: "Alpine Artisan Flour Mills",
    party_type: "VENDOR" as const,
    phone: "+1 (555) 0192",
    email: "sales@alpineflour.io",
    address: "12 Mill Road",
    tax_number: "VEN-402",
    opening_balance: 0,
    current_balance: 0,
    created_at: "2026-11-01",
  },
];

export const mockInvoices: Invoice[] = [
  {
    id: "inv-1",
    invoice_number: "INV-2026-0045",
    invoice_type: "SALE" as const,
    party_id: "pa-1",
    party_name: "Alexander Wright",
    invoice_date: getLocalDateOffset(0),
    due_date: getLocalDateOffset(0),
    subtotal: 58.75,
    discount_amount: 0.0,
    tax_amount: 4.99,
    total_amount: 63.74,
    paid_amount: 63.74,
    status: "PAID",
    payment_method: "CARD",
    notes: "Counter register receipt",
    created_at: `${getLocalDateOffset(0)}T14:32:00`,
  },
  {
    id: "inv-2",
    invoice_number: "INV-2026-0044",
    invoice_type: "SALE" as const,
    party_id: "pa-2",
    party_name: "Sophia Lin & Partners",
    invoice_date: getLocalDateOffset(2),
    due_date: getLocalDateOffset(-5),
    subtotal: 133.64,
    discount_amount: 0.0,
    tax_amount: 11.36,
    total_amount: 145.0,
    paid_amount: 0.0,
    status: "UNPAID",
    payment_method: "TRANSFER",
    notes: "Office catering & weekly roast beans",
    created_at: `${getLocalDateOffset(2)}T11:15:00`,
  },
  {
    id: "inv-3",
    invoice_number: "INV-2026-0043",
    invoice_type: "SALE" as const,
    party_id: "pa-3",
    party_name: "Marcus Vance",
    invoice_date: getLocalDateOffset(5),
    due_date: getLocalDateOffset(5),
    subtotal: 26.73,
    discount_amount: 0.0,
    tax_amount: 2.27,
    total_amount: 29.0,
    paid_amount: 29.0,
    status: "PAID",
    payment_method: "CASH",
    notes: "Express counter pickup",
    created_at: `${getLocalDateOffset(5)}T16:45:00`,
  },
  {
    id: "inv-4",
    invoice_number: "INV-2026-0039",
    invoice_type: "SALE" as const,
    party_id: "pa-1",
    party_name: "Alexander Wright",
    invoice_date: getLocalDateOffset(14),
    due_date: getLocalDateOffset(14),
    subtotal: 276.50,
    discount_amount: 0.0,
    tax_amount: 23.50,
    total_amount: 300.0,
    paid_amount: 300.0,
    status: "PAID",
    payment_method: "BANK",
    notes: "Wholesale monthly coffee order",
    created_at: `${getLocalDateOffset(14)}T10:15:00`,
  },
];

export const mockBankAccounts = [
  {
    id: "BANK-PRIMARY",
    account_name: "Primary Operating Account",
    bank_name: "Commercial Bank",
    account_number: "4821",
    account_type: "Current Account",
    current_balance: 14500.0,
    is_primary: true,
    created_at: "2026-11-01T09:00:00Z",
  },
];

export const mockSummary = {
  total_sales: 3240.5,
  net_sales_ex_tax: 3060.5,
  total_tax_collected: 180.0,
  total_purchases: 1850.0,
  total_receivables: 145.0,
  total_payables: 380.0,
  total_expenses: 1600.0,
  net_profit: 1420.0,
  total_stock_value: 4890.0,
  sales_count: 38,
  low_stock_count: 2,
  recent_invoices: mockInvoices,
  low_stock_items: [mockItems[2], mockItems[8]],
  cash_in_hand: 850.0,
  cash_in_bank: 14500.0,
  total_assets: 20385.0,
  active_loans: 0,
  total_liabilities: 380.0,
  net_worth: 20005.0,
  working_capital: 15350.0,
  today_revenue: 63.74,
  month_revenue: 537.74,
  today_orders: 1,
  month_orders: 4,
};

export const mockExpenses = [
  {
    id: "exp-1",
    title: "Prime Location Retail Store Lease",
    category: "Store Lease",
    amount: 1400.0,
    payment_method: "BANK",
    notes: "Prime counter location lease",
    expense_date: getLocalDateOffset(15),
    created_at: `${getLocalDateOffset(15)}T09:00:00`,
  },
  {
    id: "exp-2",
    title: "Commercial Gigabit Dedicated Fiber",
    category: "Utilities & Fiber",
    amount: 115.0,
    payment_method: "BANK",
    notes: "Commercial gigabit fiber line",
    expense_date: getLocalDateOffset(4),
    created_at: `${getLocalDateOffset(4)}T10:30:00`,
  },
  {
    id: "exp-3",
    title: "80mm Thermal Receipt Rolls (Box of 50)",
    category: "Store Supplies",
    amount: 85.0,
    payment_method: "CASH",
    notes: "Receipt paper rolls 80mm & bags",
    expense_date: getLocalDateOffset(0),
    created_at: `${getLocalDateOffset(0)}T14:15:00`,
  },
];

export const mockEmployees = [
  {
    id: "emp-1",
    name: "Elena Rostova",
    role: "Store Manager",
    phone: "+1 (555) 0110",
    email: "elena@lynterminal.store",
    monthly_salary: 4500.0,
    salary_type: "MONTHLY",
    status: "ACTIVE",
    joining_date: "2026-10-01",
    notes: "Primary floor supervisor",
    created_at: "2026-10-01",
  },
  {
    id: "emp-2",
    name: "Julian Hayes",
    role: "Lead Barista / Cashier",
    phone: "+1 (555) 0114",
    email: "julian@lynterminal.store",
    monthly_salary: 180.0,
    salary_type: "DAILY",
    status: "ACTIVE",
    joining_date: "2026-10-15",
    notes: "Opening shift POS register",
    created_at: "2026-10-15",
  },
  {
    id: "emp-3",
    name: "Maya Patel",
    role: "Inventory Lead",
    phone: "+1 (555) 0118",
    email: "maya@lynterminal.store",
    monthly_salary: 880.0,
    salary_type: "WEEKLY",
    status: "ACTIVE",
    joining_date: "2026-10-20",
    notes: "Warehouse & stock audits",
    created_at: "2026-10-20",
  },
];

export const mockAuditLogs = [
  {
    id: "aud-1",
    action: "SQLITE_WAL_CHECKPOINT",
    entity: "DATABASE",
    entity_id: "wal-checkpoint",
    details: "Air-gapped database committed 48 transactions in 0.28ms",
    ip_address: "127.0.0.1",
    timestamp: "2026-11-17 14:32:05",
  },
  {
    id: "aud-2",
    action: "THERMAL_RECEIPT_EMITTED",
    entity: "PRINTER",
    entity_id: "escpos-lp0",
    details: "Raw ESC/POS raster print to USB-HID /dev/usb/lp0 (58ms)",
    ip_address: "127.0.0.1",
    timestamp: "2026-11-17 14:32:02",
  },
  {
    id: "aud-3",
    action: "VAULT_BACKUP_SNAPSHOT",
    entity: "BACKUP",
    entity_id: "snap-20261117",
    details: "Cryptographic hash verified: /vault/lynterminal_20261117.db",
    ip_address: "127.0.0.1",
    timestamp: "2026-11-17 12:00:00",
  },
  {
    id: "aud-4",
    action: "COUNTER_DRAWER_OPENED",
    entity: "HARDWARE",
    entity_id: "drawer-pin2",
    details: "RJ11 24V solenoid pulse dispatched via printer pin 2",
    ip_address: "127.0.0.1",
    timestamp: "2026-11-17 11:15:02",
  },
];

export function initBrowserMock() {
  if (typeof window === "undefined") return;
  if ((window as any).__TAURI_INTERNALS__) return;

  const issued = new Map<string, InvoiceDetail | CompleteGstInvoice>();
  function rememberBill(detail: InvoiceDetail | CompleteGstInvoice) {
    const { invoice } = detail;
    invoice.status = invoice.paid_amount >= invoice.total_amount ? "PAID" : invoice.paid_amount > 0 ? "PARTIAL" : "CREDIT";
    mockInvoices.unshift(invoice);
    issued.set(invoice.id, detail);
    return detail;
  }

  (window as any).__TAURI_INTERNALS__ = {
    invoke: async (cmd: string, _args?: any) => {
      switch (cmd) {
        case "get_settings": {
          const urlParams = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : null;
          const isLinuxMock = urlParams?.get("platform") === "linux";
          const isGst =
            !isLinuxMock ||
            urlParams?.get("tab")?.startsWith("gst") ||
            urlParams?.get("currency") === "INR" ||
            urlParams?.get("gst") === "1";
          if (isGst) {
            return {
              ...mockSettings,
              currency_code: "INR",
              currency_symbol: "₹",
              tax_name: "GST",
              default_tax_rate: 18.0,
              tax_mode: "INCLUSIVE",
              tax_preset: "INDIA_GST",
              business_name: "LynTerminal India Flagship",
              address: "108 Brigade Road, Bengaluru, KA 560001",
              phone: "+91 98450 12345",
              tax_id: "",
            };
          }
          return mockSettings;
        }
        case "get_auth_state": {
          const urlParams = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : null;
          const isSetup = urlParams?.get("setup") === "1" || urlParams?.get("onboarding") === "1";
          const hasPassword = (window as any).__mockHasPassword ?? (urlParams?.get("has_password") === "1");
          const isLocked = (window as any).__mockAppLocked ?? (urlParams?.get("locked") === "1");
          if (isSetup) {
            return { has_account: false, is_setup_completed: false, is_locked: false };
          }
          return { has_account: hasPassword, is_setup_completed: true, is_locked: isLocked };
        }
        case "set_app_locked": {
          const hasPassword = Boolean((window as any).__mockHasPassword);
          if (!_args?.locked && hasPassword) {
            throw new Error("A 4-digit PIN is active. Unlock via verified PIN.");
          }
          (window as any).__mockAppLocked = Boolean(_args?.locked);
          return true;
        }
        case "get_recovery_code": {
          const hasPassword = Boolean((window as any).__mockHasPassword);
          if (hasPassword) {
            const expected = (window as any).__mockPin || "1234";
            if (String(_args?.password ?? "").trim() !== expected) {
              throw new Error("Current 4-digit PIN is required to reveal the recovery key.");
            }
          }
          if (!(window as any).__mockRecoveryCode) {
            (window as any).__mockRecoveryCode = "LYN-7F3A-9B2C-4D8E-1A";
          }
          return (window as any).__mockRecoveryCode;
        }
        case "change_password": {
          const newPw = String(_args?.newPassword || "");
          if (!/^\d{4}$/.test(newPw)) throw new Error("PIN must be exactly 4 numeric digits");
          (window as any).__mockHasPassword = true;
          (window as any).__mockPin = newPw;
          return true;
        }
        case "disable_password": {
          (window as any).__mockHasPassword = false;
          (window as any).__mockPin = "";
          (window as any).__mockAppLocked = false;
          return true;
        }
        case "reset_password_with_recovery_code": {
          const newPw = String(_args?.newPassword || "");
          if (!/^\d{4}$/.test(newPw)) throw new Error("PIN must be exactly 4 numeric digits");
          (window as any).__mockHasPassword = true;
          (window as any).__mockPin = newPw;
          (window as any).__mockAppLocked = false;
          return true;
        }
        case "verify_unlock_password": {
          const expected = (window as any).__mockPin || "1234";
          if (String(_args?.password || "") !== expected) {
            throw new Error("Incorrect 4-digit PIN");
          }
          (window as any).__mockAppLocked = false;
          return true;
        }
        case "check_app_update": {
          return {
            current_version: APP_VERSION,
            latest_version: APP_VERSION,
            has_update: false,
            release_notes: "",
            published_at: "",
            html_url: "",
            download_url: "",
          };
        }
        case "get_gst_settings": {
          const urlParams = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : null;
          const enableGst = urlParams?.get("gst") === "1" || Boolean(urlParams?.get("tab")?.startsWith("gst")) || urlParams?.get("currency") === "INR";
          return {
            is_enabled: enableGst,
            gstin: "",
            legal_name: "",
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
          };
        }
        case "get_party_gst_profile":
        case "get_item_gst_profile":
          return null;
        case "create_gst_invoice": {
          const payload = _args?.payload || {};
          const now = new Date().toISOString();
          const invoiceId = "gst-inv-" + Date.now();
          const invoiceNumber = "INV-" + Math.floor(10000 + Math.random() * 90000);
          const invoice = {
            id: invoiceId,
            invoice_number: invoiceNumber,
            party_id: payload.party_id || null,
            party_name: payload.party_name || "Cash Walk-in Consumer",
            invoice_date: payload.invoice_date || getLocalDateString(),
            due_date: payload.due_date || getLocalDateString(),
            subtotal: payload.subtotal ?? 0,
            discount_amount: payload.discount_amount ?? 0,
            tax_amount: payload.total_tax ?? 0,
            total_amount: payload.total_amount ?? 0,
            paid_amount: payload.paid_amount ?? payload.total_amount ?? 0,
            payment_method: payload.payment_method || "CASH",
            status: "PAID" as const,
            invoice_type: payload.invoice_type || ("SALE" as const),
            notes: payload.notes || "",
            reference: payload.reference || null,
            created_at: now,
            updated_at: now,
          };
          const rawItems = payload.items || [];
          const items = rawItems.map((it: any, idx: number) => ({
            id: "gst-ii-" + idx,
            invoice_id: invoiceId,
            item_id: it.item_id ?? null,
            item_name: it.item_name || `Item ${idx + 1}`,
            brand: mockItems.find(item => item.id === it.item_id)?.brand,
            size: mockItems.find(item => item.id === it.item_id)?.size,
            is_additional_charge: Boolean(it.is_additional_charge),
            sku: it.sku || "SKU-001",
            quantity: it.quantity ?? 1,
            unit: it.unit || "pcs",
            unit_price: it.rate ?? 0,
            discount_percent: 0,
            tax_rate: it.tax_rate ?? 0,
            line_total: it.line_total ?? 0,
          }));
          const gst_items = rawItems.map((it: any, idx: number) => ({
            id: "gst-ii-" + idx,
            invoice_id: invoiceId,
            item_id: it.item_id ?? null,
            hsn_code: it.hsn_code || "8471",
            quantity: it.quantity ?? 1,
            unit: it.unit || "pcs",
            rate: it.rate ?? 0,
            discount_amount: it.discount_amount ?? 0,
            taxable_amount: it.taxable_amount ?? 0,
            tax_rate: it.tax_rate ?? 0,
            cgst_rate: it.cgst_rate ?? 0,
            cgst_amount: it.cgst_amount ?? 0,
            sgst_rate: it.sgst_rate ?? 0,
            sgst_amount: it.sgst_amount ?? 0,
            igst_rate: it.igst_rate ?? 0,
            igst_amount: it.igst_amount ?? 0,
            cess_rate: it.cess_rate ?? 0,
            cess_amount: it.cess_amount ?? 0,
            line_total: it.line_total ?? 0,
          }));
          const gst_info = {
            invoice_id: invoiceId,
            place_of_supply: payload.place_of_supply || "Maharashtra (27)",
            pos_state_code: payload.pos_state_code || "27",
            pos_state_name: payload.pos_state_name || "Maharashtra",
            supplier_gstin: "",
            customer_gstin: payload.customer_gstin || "",
            is_interstate: Boolean(payload.is_interstate),
            is_reverse_charge: Boolean(payload.is_reverse_charge),
            cgst_amount: payload.cgst_amount ?? 0,
            sgst_amount: payload.sgst_amount ?? 0,
            igst_amount: payload.igst_amount ?? 0,
            cess_amount: payload.cess_amount ?? 0,
            round_off: payload.round_off ?? 0,
            eway_bill_no: payload.eway_bill_no || null,
            vehicle_no: payload.vehicle_no || null,
            transporter_name: payload.transporter_name || null,
            bill_reference_type: payload.bill_reference_type || "New Ref",
          };
          return rememberBill({ invoice, items, gst_info, gst_items });
        }
        case "list_items":
          return mockItems;
        case "list_parties":
          return mockParties;
        case "update_invoice_details": {
          const index = mockInvoices.findIndex(invoice => invoice.id === _args?.id);
          if (index < 0) throw new Error("Invoice not found");
          mockInvoices[index] = { ...mockInvoices[index], party_name: _args.partyName, due_date: _args.dueDate, notes: _args.notes };
          return;
        }
        case "get_gst_invoice":
        case "get_invoice": {
          const id = _args?.invoiceId ?? _args?.id;
          const invoice = mockInvoices.find(entry => entry.id === id);
          if (!invoice) throw new Error("Invoice not found");
          const detail = issued.get(id);
          if (cmd === "get_gst_invoice" && (!detail || !("gst_info" in detail))) {
            throw new Error("GST details are unavailable for this preview bill.");
          }
          return { items: [], ...detail, invoice };
        }
        case "list_invoices":
          return [...mockInvoices];
        case "create_invoice": {
          const payload = _args?.payload || {};
          const now = new Date().toISOString();
          const invoiceNum = "INV-" + Math.floor(10000 + Math.random() * 90000);
          const invoice = {
            id: "inv-" + Date.now(),
            invoice_number: invoiceNum,
            party_id: payload.party_id || null,
            party_name: payload.party_name || "Walk-in Customer",
            invoice_date: payload.invoice_date || getLocalDateString(),
            due_date: payload.due_date || "",
            subtotal: payload.subtotal ?? 0,
            discount_amount: payload.discount_amount || 0,
            tax_amount: payload.tax_amount ?? 0,
            total_amount: payload.total_amount ?? 0,
            paid_amount: payload.paid_amount ?? payload.total_amount ?? 0,
            payment_method: payload.payment_method || "CASH",
            status: "PAID" as const,
            invoice_type: payload.invoice_type || "SALE",
            notes: payload.notes || "Counter POS Sale",
            reference: payload.reference || null,
            created_at: now,
            updated_at: now,
          };
          const items = (payload.items || []).map((it: any, idx: number) => ({
            id: "ii-" + idx,
            invoice_id: invoice.id,
            item_id: it.item_id,
            item_name: it.item_name,
            brand: mockItems.find(item => item.id === it.item_id)?.brand,
            size: mockItems.find(item => item.id === it.item_id)?.size,
            is_additional_charge: Boolean(it.is_additional_charge),
            sku: it.sku || "SKU-001",
            quantity: it.quantity,
            unit: it.unit,
            unit_price: it.unit_price,
            discount_percent: it.discount_percent,
            tax_rate: it.tax_rate,
            line_total: it.line_total,
          }));
          return rememberBill({ invoice, items });
        }
        case "get_dashboard_summary":
          return mockSummary;
        case "list_expenses":
        case "get_expenses":
          return mockExpenses;
        case "list_employees":
          return mockEmployees;
        case "get_audit_logs":
          return mockAuditLogs;
        case "get_customer_aging_analysis":
          return [
            {
              party_id: "pa-2",
              party_name: "Sophia Lin & Partners",
              phone: "+1 (555) 0134",
              current_balance: 145.0,
              bucket_0_30: 145.0,
              bucket_31_60: 0,
              bucket_61_90: 0,
              bucket_90_plus: 0,
              last_invoice_date: "2026-11-17",
              overdue_days: 0,
            },
          ];
        case "get_staff_stats":
          return {
            total_active_employees: 3,
            present_today: 3,
            total_monthly_payroll_due: 4850.0,
            total_payroll_paid_this_month: 2400.0,
          };
        case "list_attendance":
          return [
            { id: "att-1", employee_id: "emp-1", employee_name: "Elena Rostova", attendance_date: "2026-11-17", status: "PRESENT", check_in: "08:00", check_out: null, notes: "Morning register open", created_at: "2026-11-17T08:00:00" },
            { id: "att-2", employee_id: "emp-2", employee_name: "Julian Hayes", attendance_date: "2026-11-17", status: "PRESENT", check_in: "08:15", check_out: null, notes: "Counter billing", created_at: "2026-11-17T08:15:00" },
            { id: "att-3", employee_id: "emp-3", employee_name: "Maya Patel", attendance_date: "2026-11-17", status: "PRESENT", check_in: "09:00", check_out: null, notes: "Stock audit", created_at: "2026-11-17T09:00:00" },
          ];
        case "list_salary_payments":
          return [
            {
              id: "sal-1",
              voucher_number: "SAL-NOV-01",
              employee_id: "emp-1",
              employee_name: "Elena Rostova",
              amount: 2400.0,
              payment_date: "2026-11-01",
              payment_source: "BANK",
              for_month: "2026-11",
              days_present: 26,
              bonus: 0,
              deductions: 0,
              reference: "SAL-NOV-01",
              notes: "Monthly base",
              created_at: "2026-11-01T10:00:00",
            },
          ];
        case "getDaybook":
        case "get_daybook": {
          const targetDate = String(_args?.date || getLocalDateString()).slice(0, 10);
          const allEntries = [
            {
              id: "db-1",
              date: getLocalDateString(),
              entry_type: "SALE",
              reference: "INV-2026-0045",
              title: "Counter sale - Alexander Wright",
              payment_channel: "BANK",
              cash_in: 0,
              bank_in: 63.74,
              cash_out: 0,
              bank_out: 0,
            },
            {
              id: "db-exp-1",
              date: getLocalDateString(),
              entry_type: "EXPENSE",
              reference: "EXP-001",
              title: "80mm Thermal Receipt Rolls (Box of 50)",
              payment_channel: "CASH",
              cash_in: 0,
              bank_in: 0,
              cash_out: 85.0,
              bank_out: 0,
            },
            {
              id: "db-2",
              date: getLocalDateOffset(5),
              entry_type: "SALE",
              reference: "INV-2026-0043",
              title: "Counter sale - Marcus Vance",
              payment_channel: "CASH",
              cash_in: 29.0,
              bank_in: 0,
              cash_out: 0,
              bank_out: 0,
            },
          ];
          let runningCash = 500.0;
          return allEntries
            .filter((e) => e.date === targetDate)
            .map((e) => {
              runningCash = Math.round((runningCash + e.cash_in - e.cash_out) * 100) / 100;
              return { ...e, balance: runningCash };
            });
        }
        case "get_cash_shift":
          return { opening_cash: 620, net_cash: 29, expected_cash: 649 };
        case "listCashClosings":
        case "list_cash_closings":
          return [
            { id: "cc-1", closing_date: "2026-11-16", expected_cash: 620.0, actual_cash: 620.0, difference: 0.0, notes: "Day shift register balanced", closed_by: "Julian Hayes", created_at: "2026-11-16 21:00:00" }
          ];
        case "list_database_backups":
          return [
            { path: "/vault/backup_20261117.db", size_bytes: 482100, created_at: "2026-11-17T12:00:00" },
            { path: "/vault/backup_20261116.db", size_bytes: 478900, created_at: "2026-11-16T23:59:00" },
          ];
        case "list_bank_accounts":
          return mockBankAccounts;
        case "save_bank_account": {
          const acct = _args?.account;
          if (!acct?.account_name?.trim()) throw new Error("Account name is required.");
          const id = acct.id?.trim() || `BANK-${Math.random().toString(36).slice(2, 8).toUpperCase()}`;
          let nextPrimary = !!acct.is_primary;
          if (nextPrimary) {
            mockBankAccounts.forEach((b) => { b.is_primary = false; });
          } else if (!mockBankAccounts.some((b) => b.id !== id && b.is_primary)) {
            nextPrimary = true;
          }
          const existing = mockBankAccounts.find((b) => b.id === id);
          if (existing) {
            existing.account_name = acct.account_name.trim();
            existing.bank_name = acct.bank_name?.trim() || "Commercial Bank";
            existing.account_number = acct.account_number?.trim() || "";
            existing.account_type = acct.account_type?.trim() || "Current Account";
            existing.is_primary = nextPrimary;
            return { ...existing };
          }
          const created = {
            id,
            account_name: acct.account_name.trim(),
            bank_name: acct.bank_name?.trim() || "Commercial Bank",
            account_number: acct.account_number?.trim() || "",
            account_type: acct.account_type?.trim() || "Current Account",
            current_balance: Number(acct.current_balance || 0),
            is_primary: nextPrimary,
            created_at: new Date().toISOString(),
          };
          mockBankAccounts.push(created);
          return { ...created };
        }
        case "delete_bank_account": {
          const id = _args?.id;
          if (mockBankAccounts.length <= 1) throw new Error("At least one bank account must remain active.");
          const idx = mockBankAccounts.findIndex((b) => b.id === id);
          if (idx === -1) throw new Error("Bank account not found.");
          if (Math.abs(mockBankAccounts[idx].current_balance) > 0.01) {
            throw new Error("Transfer or withdraw remaining funds before deleting this bank account.");
          }
          const wasPrimary = mockBankAccounts[idx].is_primary;
          mockBankAccounts.splice(idx, 1);
          if (wasPrimary && mockBankAccounts[0]) mockBankAccounts[0].is_primary = true;
          return true;
        }
        case "record_deposit": {
          const p = _args?.payload;
          const amt = Number(p?.amount || 0);
          if (amt <= 0) throw new Error("Deposit amount must be greater than zero");
          const dest = String(p?.destination || "CASH").toUpperCase();
          if (dest === "CASH") {
            mockSummary.cash_in_hand = Number((mockSummary.cash_in_hand + amt).toFixed(2));
          } else if (dest === "BANK") {
            mockSummary.cash_in_bank = Number((mockSummary.cash_in_bank + amt).toFixed(2));
            const target = mockBankAccounts.find((b) => b.id === p?.bank_account_id)
              || mockBankAccounts.find((b) => b.is_primary)
              || mockBankAccounts[0];
            if (target) target.current_balance = Number((target.current_balance + amt).toFixed(2));
          } else {
            const cMode: string = mockSettings.capital_mode;
            const cShare = cMode === "BANK" ? 0 : cMode === "SPLIT" ? amt / 2 : amt;
            const bShare = amt - cShare;
            mockSettings.capital_cash = Number((mockSettings.capital_cash + cShare).toFixed(2));
            mockSettings.capital_bank = Number((mockSettings.capital_bank + bShare).toFixed(2));
            mockSummary.cash_in_hand = Number((mockSummary.cash_in_hand + cShare).toFixed(2));
            mockSummary.cash_in_bank = Number((mockSummary.cash_in_bank + bShare).toFixed(2));
            const primary = mockBankAccounts.find((b) => b.is_primary) || mockBankAccounts[0];
            if (bShare > 0 && primary) {
              primary.current_balance = Number((primary.current_balance + bShare).toFixed(2));
            }
          }
          return [mockSummary.cash_in_hand, mockSummary.cash_in_bank];
        }
        case "transfer_cash_bank": {
          const dir = _args?.direction;
          const bid = _args?.bankAccountId;
          const amt = Number(_args?.amount || 0);
          if (amt <= 0) throw new Error("Transfer amount must be greater than zero");
          const target = mockBankAccounts.find((b) => b.id === bid)
            || mockBankAccounts.find((b) => b.is_primary)
            || mockBankAccounts[0];
          if (dir === "CASH_TO_BANK") {
            mockSummary.cash_in_hand = Number((mockSummary.cash_in_hand - amt).toFixed(2));
            mockSummary.cash_in_bank = Number((mockSummary.cash_in_bank + amt).toFixed(2));
            if (target) target.current_balance = Number((target.current_balance + amt).toFixed(2));
          } else {
            mockSummary.cash_in_hand = Number((mockSummary.cash_in_hand + amt).toFixed(2));
            mockSummary.cash_in_bank = Number((mockSummary.cash_in_bank - amt).toFixed(2));
            if (target) target.current_balance = Number((target.current_balance - amt).toFixed(2));
          }
          return true;
        }
        case "update_opening_capital": {
          const p = _args?.payload || {};
          const prevOpenC = mockSettings.opening_cash;
          const prevOpenB = mockSettings.opening_bank;
          const prevCapC = mockSettings.capital_cash;
          const prevCapB = mockSettings.capital_bank;
          mockSettings.opening_cash = Number(p.opening_cash || 0);
          mockSettings.opening_bank = Number(p.opening_bank || 0);
          mockSettings.opening_balance_mode = p.opening_balance_mode || "CASH";
          mockSettings.capital_cash = Number(p.capital_cash || 0);
          mockSettings.capital_bank = Number(p.capital_bank || 0);
          mockSettings.capital_mode = p.capital_mode || "CASH";
          mockSummary.cash_in_hand = Number((mockSummary.cash_in_hand - prevOpenC - prevCapC + mockSettings.opening_cash + mockSettings.capital_cash).toFixed(2));
          mockSummary.cash_in_bank = Number((mockSummary.cash_in_bank - prevOpenB - prevCapB + mockSettings.opening_bank + mockSettings.capital_bank).toFixed(2));
          const bankDelta = (mockSettings.opening_bank + mockSettings.capital_bank) - (prevOpenB + prevCapB);
          const primaryAcc = mockBankAccounts.find((b) => b.is_primary) || mockBankAccounts[0];
          if (primaryAcc && Math.abs(bankDelta) > 0.001) {
            primaryAcc.current_balance = Number((primaryAcc.current_balance + bankDelta).toFixed(2));
          }
          return { ...mockSettings };
        }
        case "get_license_status": {
          const urlParams = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : null;
          const isLinuxMock = urlParams?.get("platform") === "linux";
          const isExpired = urlParams?.get("trial") === "expired" || urlParams?.get("expired") === "1";
          const isLicensed = urlParams?.get("licensed") === "1" || urlParams?.get("activated") === "1";

          if (isLinuxMock) {
            return {
              is_licensed: true,
              is_trial: false,
              is_expired: false,
              days_elapsed: 0,
              days_remaining: 9999,
              trial_days_limit: 9999,
              first_run_date: new Date(Date.now() - 2 * 86400000).toISOString(),
              license_key: "LINUX-FREE",
              license_tier: "community",
              customer_email: null,
              activated_at: null,
              platform: "linux",
              machine_hash: "a".repeat(64),
              device_name: "LINUX-WORKSTATION",
              device_bound: false,
            };
          }

          if (isLicensed) {
            return {
              is_licensed: true,
              is_trial: false,
              is_expired: false,
              days_elapsed: 2,
              days_remaining: 5,
              trial_days_limit: 7,
              first_run_date: new Date(Date.now() - 2 * 86400000).toISOString(),
              license_key: "LYN-COMM-RZP8-COMM-4892-1082",
              license_tier: "Commercial Windows Lifetime",
              customer_email: "support@wintershogun.tech",
              activated_at: new Date(Date.now() - 86400000).toISOString(),
              platform: "windows",
              machine_hash: "a".repeat(64),
              device_name: "MOCK-WORKSTATION",
              device_bound: true,
            };
          }
          if (isExpired) {
            return {
              is_licensed: false,
              is_trial: true,
              is_expired: true,
              days_elapsed: 8,
              days_remaining: 0,
              trial_days_limit: 7,
              first_run_date: new Date(Date.now() - 8 * 86400000).toISOString(),
              license_key: null,
              license_tier: null,
              customer_email: null,
              activated_at: null,
              platform: "windows",
              machine_hash: "a".repeat(64),
              device_name: "MOCK-WORKSTATION",
              device_bound: false,
            };
          }
          return {
            is_licensed: false,
            is_trial: true,
            is_expired: false,
            days_elapsed: 2,
            days_remaining: 5,
            trial_days_limit: 7,
            first_run_date: new Date(Date.now() - 2 * 86400000).toISOString(),
            license_key: null,
            license_tier: null,
            customer_email: null,
            activated_at: null,
            platform: "windows",
            machine_hash: "a".repeat(64),
            device_name: "MOCK-WORKSTATION",
            device_bound: false,
          };
        }
        case "activate_license": {
          const rawKey = (_args?.payload?.license_key || "").trim().toUpperCase();
          const email = (_args?.payload?.customer_email || "").trim().toLowerCase();
          const cert = (_args?.payload?.activation_cert || "").trim();
          if (!rawKey.includes("COMM") || rawKey.length < 15) {
            throw new Error("Invalid license key format. Expected format: LYN-COMM-XXXX-XXXX-XXXX-XXXX");
          }
          if (!email || !cert) {
            throw new Error("Account email and signed workstation certificate are required.");
          }
          return {
            is_licensed: true,
            is_trial: false,
            is_expired: false,
            days_elapsed: 2,
            days_remaining: 5,
            trial_days_limit: 7,
            first_run_date: new Date(Date.now() - 2 * 86400000).toISOString(),
            license_key: rawKey,
            license_tier: "Commercial Windows Lifetime",
            customer_email: email,
            activated_at: new Date().toISOString(),
            platform: "windows",
            machine_hash: "a".repeat(64),
            device_name: "MOCK-WORKSTATION",
            device_bound: true,
          };
        }
        case "list_printers":
          return [
            {
              name: "Browser / PDF Print Dialog (Default)",
              printer_type: "BROWSER_DIALOG",
              target: "",
              is_default: true,
              platform: "web",
            },
            {
              name: "Epson TM-T82III (Mock Spooler)",
              printer_type: "OS_SPOOLER",
              target: "Epson TM-T82III",
              is_default: false,
              platform: "web",
            },
          ];
        case "print_raw_escpos":
          return "Sent mock ESC/POS receipt bytes (Browser preview mode)";
        case "test_print_receipt":
          return "Sent mock test receipt bytes (Browser preview mode)";
        case "open_cash_drawer":
          return "Cash drawer pulse dispatched (Browser preview mode)";
        case "show_main_window":
          return null;
        case "seed_demo_data": {
          const days = _args?.days || 90;
          return `Successfully synthesized ${days} days (3 months) of realistic retail operations, daily POS invoices, customer credit tracking, inventory receipts, and double-entry liquidity ledgers.`;
        }
        case "get_gstr1_report":
          return {
            gstin: "27AABCU9603R1ZN",
            legal_name: "Aether Enterprise",
            fp: "112026",
            start_date: _args?.startDate || "2026-11-01",
            end_date: _args?.endDate || "2026-11-30",
            total_turnover: 88.24,
            total_taxable: 74.78,
            total_igst: 0,
            total_cgst: 6.73,
            total_sgst: 6.73,
            total_cess: 0,
            b2b: [],
            b2cl: [],
            b2cs: [
              {
                place_of_supply: "27-Maharashtra",
                tax_rate: 18,
                taxable_value: 74.78,
                igst_amount: 0,
                cgst_amount: 6.73,
                sgst_amount: 6.73,
                cess_amount: 0,
              },
            ],
            hsn_summary: [],
            doc_summary: [
              {
                doc_type: "Invoices for outward supply",
                from_serial: "INV-2026-0043",
                to_serial: "INV-2026-0045",
                total_count: 2,
                cancelled_count: 0,
                net_count: 2,
              },
            ],
          };
        case "get_gstr3b_report":
          return {
            gstin: "27AABCU9603R1ZN",
            legal_name: "Aether Enterprise",
            fp: "112026",
            start_date: _args?.startDate || "2026-11-01",
            end_date: _args?.endDate || "2026-11-30",
            table31: {
              outward_taxable_value: 74.78,
              outward_igst: 0,
              outward_cgst: 6.73,
              outward_sgst: 6.73,
              outward_cess: 0,
              zero_rated_taxable: 0,
              nil_exempt_taxable: 0,
              reverse_charge_taxable: 0,
              reverse_charge_igst: 0,
              reverse_charge_cgst: 0,
              reverse_charge_sgst: 0,
              reverse_charge_cess: 0,
            },
            table4_itc: {
              itc_igst: 0,
              itc_cgst: 2.0,
              itc_sgst: 2.0,
              itc_cess: 0,
              itc_ineligible: 0,
              gross_itc_igst: 0,
              gross_itc_cgst: 2.0,
              gross_itc_sgst: 2.0,
              gross_itc_cess: 0,
              dn_reversal_igst: 0,
              dn_reversal_cgst: 0,
              dn_reversal_sgst: 0,
              dn_reversal_cess: 0,
            },
            table32: [],
            net_igst_payable: 0,
            net_cgst_payable: 4.73,
            net_sgst_payable: 4.73,
            net_cess_payable: 0,
            itc_utilized_igst: 0,
            itc_utilized_cgst: 2.0,
            itc_utilized_sgst: 2.0,
            itc_utilized_cess: 0,
            total_itc_utilized: 4.0,
            total_tax_payable: 13.46,
            total_itc_available: 4.0,
            net_cash_payable: 9.46,
          };
        case "list_rcm_purchases":
          return [];
        case "mark_rcm_tax_paid":
          return true;
        case "get_sundry_debtors_aging":
          return [
            {
              party_id: "pa-2",
              party_name: "Sophia Lin & Partners",
              party_type: "CUSTOMER",
              tally_ledger_group: "Sundry Debtors",
              phone: "+1 (555) 0134",
              email: "ap@sophialin.co",
              gstin: "27AABCU9603R1ZM",
              state_name: "Maharashtra",
              total_outstanding: 145.0,
              credit_limit: 5000.0,
              credit_period_days: 30,
              is_over_limit: false,
              current_30: 145.0,
              days_60: 0,
              days_90: 0,
              over_90: 0,
              overdue_count: 0,
              pending_bills_count: 1,
            },
          ];
        case "get_sundry_creditors_aging":
          return [];
        case "get_party_pending_bills":
          return [];
        case "list_business_loans":
          return [];
        case "create_business_loan_with_drawdown":
          return {
            id: `LOAN-${Date.now()}`,
            loan_name: _args?.payload?.loan_name || "Mock Loan",
            lender_name: _args?.payload?.lender_name || "Mock Bank",
            principal_amount: Number(_args?.payload?.principal_amount || 0),
            interest_rate: Number(_args?.payload?.interest_rate || 0),
            current_balance: Number(_args?.payload?.principal_amount || 0),
            monthly_emi: Number(_args?.payload?.monthly_emi || 0),
            disbursed_date: _args?.payload?.disbursed_date || "2026-12-01",
            due_date: _args?.payload?.due_date || "2027-12-01",
            status: "ACTIVE",
            notes: _args?.payload?.notes || "",
            created_at: new Date().toISOString(),
          };
        case "list_estimates":
        case "list_purchase_orders":
        case "list_purchase_returns":
        case "list_recurring_bills":
        case "list_payments":
          return [];
        case "clear_all_data":
          return "Database purged and re-indexed successfully.";
        default:
          return [];
      }
    },
  };
}
