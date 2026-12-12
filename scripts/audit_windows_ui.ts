import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import puppeteer, { type ElementHandle, type Page } from "puppeteer-core";

// Start a Windows LynTerminal test instance with separate APPDATA and
// WEBVIEW2_USER_DATA_FOLDER values and a loopback WebView2 debugging port.
// This audit opens views and dialogs and generates one restock purchase order.
// The test store must already have demo data and at least one employee.
const [port, output] = process.argv.slice(2);
assert(/^\d{4,5}$/.test(port ?? "") && Number(port) <= 65535 && output,
  "Usage: bun scripts/audit_windows_ui.ts <local WebView2 port> <output directory>");
const evidenceDir = resolve(output);
await mkdir(evidenceDir, { recursive: true });

type Action = string | { title: string };
type AuditCase = {
  id: string;
  tab: string;
  actions?: Action[];
  expected: string;
};

const cases: AuditCase[] = [
  { id: "dashboard", tab: "Dashboard", expected: "Capital & Balance Sheet" },
  { id: "register", tab: "Register (POS)", expected: "Walk-in Customer" },
  { id: "inventory", tab: "Inventory", expected: "Inventory & Stock" },
  { id: "parties", tab: "Customers & Vendors", expected: "All Contacts" },
  { id: "invoices", tab: "Sales & Invoices", expected: "Sales & Invoices" },
  { id: "expenses", tab: "Expenses", expected: "Operating Expenses" },
  { id: "staff", tab: "Staff & Payroll", expected: "Staff & Payroll" },
  { id: "reports", tab: "Financial Reports", expected: "Cash Daybook" },
  { id: "audit", tab: "System & Audit", expected: "Audit Journal" },
  { id: "settings", tab: "Settings", expected: "Store Settings" },
  { id: "gst-hub", tab: "Accounting Hub", expected: "STATUTORY ERP ACCOUNTING GATEWAY" },
  { id: "gst-register", tab: "GST POS Billing", expected: "Sale Rate" },
  { id: "gst-credit", tab: "Debtors & Creditors", expected: "Credit & Outstanding Management" },
  { id: "gstr1", tab: "GSTR-1 Audit", expected: "GSTR-1 Audit & Filing Return" },
  { id: "gstr3b", tab: "GSTR-3B Return", expected: "GSTR-3B Monthly Self-Declaration Return" },
  { id: "dashboard-classic", tab: "Dashboard", actions: [{ title: "Switch back to Classic Dashboard" }], expected: "Cash Drawer" },
  { id: "treasury-deposit", tab: "Settings", actions: ["Manage Money"], expected: "Owner Capital" },
  { id: "treasury-transfer", tab: "Settings", actions: ["Manage Money", "Transfer"], expected: "Transfer Direction" },
  { id: "treasury-bank-accounts", tab: "Settings", actions: ["Manage Money", "Banks"], expected: "Add Bank Account" },
  { id: "treasury-bank-new", tab: "Settings", actions: ["Manage Money", "Banks", "Add Bank Account"], expected: "New Bank Account" },
  { id: "treasury-balances", tab: "Settings", actions: ["Manage Money", "Balances"], expected: "Opening Float" },
  { id: "register-add-product", tab: "Register (POS)", actions: [{ title: "Add uncataloged product immediately" }], expected: "New Product" },
  { id: "register-add-customer", tab: "Register (POS)", actions: [{ title: "Add New Customer" }], expected: "Add Customer" },
  { id: "register-split-tender", tab: "Register (POS)", actions: ["+ Split Tender"], expected: "Card / Wallet (" },
  { id: "inventory-create", tab: "Inventory", actions: ["New Product"], expected: "New Product" },
  { id: "inventory-edit", tab: "Inventory", actions: [{ title: "Edit Item" }], expected: "Edit Product" },
  { id: "inventory-adjustment", tab: "Inventory", actions: [{ title: "Adjust Stock" }], expected: "Adjust Stock" },
  { id: "inventory-movements", tab: "Inventory", actions: [{ title: "Audit Stock Movements" }], expected: "Stock Log" },
  { id: "inventory-low-stock-po", tab: "Inventory", actions: ["Auto Restock PO"], expected: "Purchase Order" },
  { id: "inventory-transfer", tab: "Inventory", actions: ["Transfer"], expected: "Stock Transfer" },
  { id: "inventory-shelf-tags", tab: "Inventory", actions: ["Shelf Tags"], expected: "Shelf Price Tags" },
  { id: "parties-new", tab: "Customers & Vendors", actions: ["New Contact"], expected: "New Party" },
  { id: "parties-edit", tab: "Customers & Vendors", actions: [{ title: "Edit Contact" }], expected: "Edit Party" },
  { id: "parties-payment", tab: "Customers & Vendors", actions: ["Collect"], expected: "Receive Payment" },
  { id: "parties-statement", tab: "Customers & Vendors", actions: [{ title: "View Statement" }], expected: "Account Statement" },
  { id: "invoice-receipt", tab: "Sales & Invoices", actions: ["Receipt"], expected: "TOTAL:" },
  { id: "invoice-gst-rule46", tab: "Sales & Invoices", actions: [{ title: "Rule 46 CGST Tax Invoice" }], expected: "TAX INVOICE" },
  { id: "invoice-void-return", tab: "Sales & Invoices", actions: [{ title: "Process Return / Void" }], expected: "Refund Sale" },
  { id: "invoice-credit-payment", tab: "Sales & Invoices", actions: [{ title: "Collect Payment / Settle Credit Bill" }], expected: "Settle Credit" },
  { id: "invoice-quotation", tab: "Sales & Invoices", actions: ["Quotations", "New Quotation"], expected: "Price Quotation" },
  { id: "invoice-purchase-return", tab: "Sales & Invoices", actions: ["Purchase Returns", "Record Return"], expected: "Debit Note" },
  { id: "expenses-record", tab: "Expenses", actions: ["Record Expense"], expected: "New Expense" },
  { id: "expenses-edit", tab: "Expenses", actions: [{ title: "Edit" }], expected: "Edit Expense" },
  { id: "expenses-recurring", tab: "Expenses", actions: ["Monthly Bills"], expected: "Add Monthly Bill" },
  { id: "expenses-recurring-new", tab: "Expenses", actions: ["Monthly Bills", "Add Monthly Bill"], expected: "New Recurring Bill" },
  { id: "staff-roster", tab: "Staff & Payroll", actions: ["Roster", "+ New Employee"], expected: "New Staff" },
  { id: "staff-salary", tab: "Staff & Payroll", actions: ["Pay Salary"], expected: "Disburse Salary" },
  { id: "staff-vouchers", tab: "Staff & Payroll", actions: ["Payroll Vouchers"], expected: "Salary" },
  { id: "reports-pnl", tab: "Financial Reports", actions: ["Profit & Loss"], expected: "Net Operating Profit" },
  { id: "reports-stock", tab: "Financial Reports", actions: ["Stock Valuation"], expected: "Units on Hand" },
  { id: "reports-shift-closing", tab: "Financial Reports", actions: ["Shift Close (Z-Report)"], expected: "Counted Cash" },
  { id: "audit-db-reset", tab: "System & Audit", actions: ["Clear Database / Reset"], expected: "Reset Local Database" },
  { id: "settings-pin", tab: "Settings", actions: ["Set 4-Digit PIN"], expected: "Confirm 4-Digit PIN" },
  { id: "settings-privacy", tab: "Settings", actions: ["Read Privacy Charter, EULA & Terms →"], expected: "User Responsibility for Backups" },
  { id: "license-trial", tab: "Settings", actions: ["Enter Key"], expected: "Ed25519 Hardware-Bound Verification" },
];

async function click(page: Page, action: Action, tab = false) {
  const match = await page.waitForFunction((criterion, sidebar) => {
    const root = sidebar ? document.querySelector("aside nav") : document.querySelector('[aria-modal="true"]') ?? document.body;
    const candidates = Array.from((root ?? document).querySelectorAll("button"));
    return candidates.find((button) => {
      if (button.disabled || !button.getClientRects().length) return false;
      if (typeof criterion !== "string") return button.title === criterion.title || button.getAttribute("aria-label") === criterion.title;
      const label = (sidebar ? button.querySelector(".truncate")?.textContent : button.textContent)?.replace(/\s+/g, " ").trim();
      return label === criterion || (!sidebar && label?.startsWith(`${criterion} (`));
    });
  }, { timeout: 2500 }, action, tab);
  try {
    await (match.asElement() as ElementHandle<HTMLButtonElement>).click();
  } finally {
    await match.dispose();
  }
}

async function waitForText(page: Page, expected: string, scope: string) {
  await page.waitForFunction((text, selector) => {
    const element = document.querySelector<HTMLElement>(selector);
    return element?.innerText.replace(/\s+/g, " ").toLowerCase().includes(text.toLowerCase());
  }, { timeout: 3000 }, expected, scope);
}

const browser = await puppeteer.connect({
  browserURL: `http://127.0.0.1:${port}`,
  defaultViewport: null,
});
const result: object[] = [];
const errors: string[] = [];
try {
  const page = (await browser.pages()).find((candidate) => candidate.url().startsWith("http://tauri.localhost/"));
  assert(page, "No native Tauri window was found");
  page.on("pageerror", (error) => errors.push(String(error)));
  page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
  await page.evaluate(() => localStorage.setItem("lynterminal_dashboard_style", "pro"));
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.waitForSelector("aside nav button");
  const native = await page.evaluate(async () => {
    const tauri = (window as unknown as {
      __TAURI_INTERNALS__: { invoke<T>(name: string): Promise<T> };
    }).__TAURI_INTERNALS__;
    const license = await tauri.invoke<{ platform: string }>("get_license_status");
    const invoices = await tauri.invoke<unknown[]>("list_invoices");
    const employees = await tauri.invoke<unknown[]>("list_employees");
    const settings = await tauri.invoke<{ business_name: string }>("get_settings");
    return { platform: license.platform, invoiceCount: invoices.length, employeeCount: employees.length, business: settings.business_name };
  });
  assert.equal(native.platform, "windows", "Native desktop must identify as Windows");
  assert(native.invoiceCount > 0, "Seed the disposable store before running this audit");
  assert(native.employeeCount > 0, "Create a sample employee in the disposable store before running this audit");
  assert(/^LynTerminal QA\b/.test(native.business), 'Name the disposable store with a "LynTerminal QA" prefix');
  for (const test of cases) {
    try {
      if (test.actions) await page.reload({ waitUntil: "domcontentloaded" });
      await click(page, test.tab, true);
      const tabCase = cases.find((candidate) => candidate.tab === test.tab && !candidate.actions)!;
      await waitForText(page, tabCase.expected, "main");
      for (const action of test.actions ?? []) await click(page, action);
      await waitForText(page, test.expected, test.actions ? "body" : "main");
      const screenshot = `${test.id}.png`;
      const png = await page.screenshot({ path: join(evidenceDir, screenshot) });
      const presentation = await page.evaluate(() => ({
        viewport: [innerWidth, innerHeight],
        main: document.querySelector("main")?.innerText.replace(/\s+/g, " ").trim().slice(0, 385),
        visibleHeadings: Array.from(document.querySelectorAll<HTMLHeadingElement>("h1,h2,h3"))
          .filter((heading) => heading.getClientRects().length).map((heading) => heading.innerText.trim()),
        viewportOverflowX: document.documentElement.scrollWidth > innerWidth + 1,
      }));
      result.push({ id: test.id, status: "pass", screenshot, hash: createHash("sha256").update(png).digest("hex"), ...presentation });
      console.log(`PASS ${test.id}`);
    } catch (error) {
      const screenshot = `${test.id}-failure.png`;
      await page.screenshot({ path: join(evidenceDir, screenshot) }).catch(() => undefined);
      const visibleHeadings = await page.$$eval("h1,h2,h3", (headings) => headings
        .filter((heading) => heading.getClientRects().length).map((heading) => heading.textContent?.trim())).catch(() => []);
      result.push({ id: test.id, status: "fail", screenshot, error: String(error), visibleHeadings });
      console.error(`FAIL ${test.id}`);
    }
  }
  await writeFile(join(evidenceDir, "native-ui.json"), JSON.stringify({ ...native, errors, cases: result }, null, 2));
} finally {
  browser.disconnect();
}
if (errors.length > 0 || result.some((entry) => "status" in entry && entry.status === "fail")) process.exitCode = 1;
