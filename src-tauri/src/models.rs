use serde::{Deserialize, Serialize};

fn default_tax_mode() -> String { "EXCLUSIVE".into() }
fn default_show_tax_on_invoice() -> bool { true }
fn default_tax_preset() -> String { "CUSTOM".into() }
fn default_opening_cash() -> f64 { 0.0 }
fn default_opening_bank() -> f64 { 0.0 }
fn default_opening_balance_mode() -> String { "CASH".into() }
fn default_capital_mode() -> String { "CASH".into() }
fn default_custom_payment_1_name() -> String { "UPI".into() }
fn default_custom_payment_2_name() -> String { "Bank Transfer".into() }
fn default_delivery_charge_label() -> String { "Delivery Charge".into() }
fn default_custom_charge_label() -> String { "Service Charge".into() }
fn default_printer_type() -> String { "BROWSER_DIALOG".into() }
fn default_paper_width() -> String { "80mm".into() }
fn default_auto_cut() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub id: i32,
    pub business_name: String,
    pub tagline: String,
    pub address: String,
    pub phone: String,
    pub email: String,
    pub tax_id: String,
    pub currency_symbol: String,
    pub currency_code: String,
    pub tax_name: String,
    #[serde(default)]
    pub default_tax_rate: f64,
    pub invoice_prefix: String,
    #[serde(default)]
    pub enable_godowns: bool,
    pub terms_and_conditions: String,
    #[serde(default = "default_tax_mode")]
    pub tax_mode: String,       // "EXCLUSIVE" | "INCLUSIVE"
    #[serde(default = "default_show_tax_on_invoice")]
    pub show_tax_on_invoice: bool,
    #[serde(default = "default_tax_preset")]
    pub tax_preset: String,     // "US_SALES_TAX" | "EU_UK_VAT" | "JAPAN_JCT" | "INDIA_GST" | "NO_TAX" | "CUSTOM"
    #[serde(default)]
    pub preview_after_sale: bool,
    #[serde(default)]
    pub auto_print: bool,
    #[serde(default = "default_opening_cash")]
    pub opening_cash: f64,
    #[serde(default = "default_opening_bank")]
    pub opening_bank: f64,
    #[serde(default = "default_opening_balance_mode")]
    pub opening_balance_mode: String, // "CASH" | "BANK" | "SPLIT"
    #[serde(default)]
    pub capital_cash: f64,
    #[serde(default)]
    pub capital_bank: f64,
    #[serde(default = "default_capital_mode")]
    pub capital_mode: String,         // "CASH" | "BANK" | "SPLIT"
    #[serde(default = "default_custom_payment_1_name")]
    pub custom_payment_1_name: String,
    #[serde(default)]
    pub custom_payment_1_enabled: bool,
    #[serde(default = "default_custom_payment_2_name")]
    pub custom_payment_2_name: String,
    #[serde(default)]
    pub custom_payment_2_enabled: bool,
    #[serde(default = "default_delivery_charge_label")]
    pub delivery_charge_label: String,
    #[serde(default)]
    pub enable_delivery_charge: bool,
    #[serde(default)]
    pub delivery_charge_tax_rate: f64,
    #[serde(default)]
    pub delivery_charge_sac: String,
    #[serde(default = "default_custom_charge_label")]
    pub custom_charge_label: String,
    #[serde(default)]
    pub enable_custom_charge: bool,
    #[serde(default)]
    pub custom_charge_tax_rate: f64,
    #[serde(default)]
    pub custom_charge_sac: String,
    #[serde(default = "default_printer_type")]
    pub printer_type: String,         // "BROWSER_DIALOG" | "OS_SPOOLER" | "NETWORK_9100" | "SERIAL" | "USB_RAW"
    #[serde(default)]
    pub printer_target: String,       // Printer name, IP:port, COM port, or /dev/usb/lp0
    #[serde(default = "default_paper_width")]
    pub paper_width: String,          // "58mm" | "80mm" | "A4"
    #[serde(default = "default_auto_cut")]
    pub auto_cut: bool,
    #[serde(default)]
    pub open_cash_drawer: bool,
}

impl Default for Settings {
    fn default() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self {
                id: 1,
                business_name: "LynTerminal Store".into(),
                tagline: "Retail, Wholesale & GST Billing".into(),
                address: "".into(),
                phone: "".into(),
                email: "".into(),
                tax_id: "".into(),
                currency_symbol: "₹".into(),
                currency_code: "INR".into(),
                tax_name: "GST".into(),
                default_tax_rate: 18.0,
                invoice_prefix: "INV-".into(),
                enable_godowns: true,
                terms_and_conditions: "Goods once sold will be subject to store terms. Software provided strictly AS IS.".into(),
                tax_mode: "INCLUSIVE".into(),
                show_tax_on_invoice: true,
                tax_preset: "INDIA_GST".into(),
                preview_after_sale: false,
                auto_print: false,
                opening_cash: 0.0,
                opening_bank: 0.0,
                opening_balance_mode: "CASH".into(),
                capital_cash: 0.0,
                capital_bank: 0.0,
                capital_mode: "CASH".into(),
                custom_payment_1_name: "UPI".into(),
                custom_payment_1_enabled: true,
                custom_payment_2_name: "Bank Transfer".into(),
                custom_payment_2_enabled: true,
                delivery_charge_label: "Delivery Charge".into(),
                enable_delivery_charge: true,
                delivery_charge_tax_rate: 18.0,
                delivery_charge_sac: "".into(),
                custom_charge_label: "Service Charge".into(),
                enable_custom_charge: true,
                custom_charge_tax_rate: 18.0,
                custom_charge_sac: "".into(),
                printer_type: "BROWSER_DIALOG".into(),
                printer_target: "".into(),
                paper_width: "80mm".into(),
                auto_cut: true,
                open_cash_drawer: false,
            }
        }

        #[cfg(not(target_os = "windows"))]
        Self {
            id: 1,
            business_name: "LynTerminal Merchant".into(),
            tagline: "Point of Sale & Enterprise Hub".into(),
            address: "100 Market Street, Suite 400".into(),
            phone: "+1 (555) 019-2834".into(),
            email: "contact@lynterminal.store".into(),
            tax_id: "TAX-US-992014".into(),
            currency_symbol: "$".into(),
            currency_code: "USD".into(),
            tax_name: "Sales Tax".into(),
            default_tax_rate: 5.0,
            invoice_prefix: "INV-".into(),
            enable_godowns: true,
            terms_and_conditions: "Thank you for your business. Returns accepted within 14 days.".into(),
            tax_mode: "EXCLUSIVE".into(),
            show_tax_on_invoice: true,
            tax_preset: "CUSTOM".into(),
            preview_after_sale: false,
            auto_print: false,
            opening_cash: 0.0,
            opening_bank: 0.0,
            opening_balance_mode: "CASH".into(),
            capital_cash: 0.0,
            capital_bank: 0.0,
            capital_mode: "CASH".into(),
            custom_payment_1_name: "UPI".into(),
            custom_payment_1_enabled: false,
            custom_payment_2_name: "Bank Transfer".into(),
            custom_payment_2_enabled: false,
            delivery_charge_label: "Delivery Charge".into(),
            enable_delivery_charge: true,
            delivery_charge_tax_rate: 5.0,
            delivery_charge_sac: "".into(),
            custom_charge_label: "Service Charge".into(),
            enable_custom_charge: true,
            custom_charge_tax_rate: 5.0,
            custom_charge_sac: "".into(),
            printer_type: "BROWSER_DIALOG".into(),
            printer_target: "".into(),
            paper_width: "80mm".into(),
            auto_cut: true,
            open_cash_drawer: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub sku: String,
    pub barcode: String,
    pub category: String,
    pub unit: String,
    pub purchase_price: f64,
    pub sale_price: f64,
    pub stock_quantity: f64,
    pub min_stock_alert: f64,
    pub godown: String,
    pub created_at: String,
    pub size: Option<String>,
    pub brand: Option<String>,
    pub tax_rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Party {
    pub id: String,
    pub name: String,
    pub party_type: String, // "CUSTOMER" | "VENDOR"
    pub phone: String,
    pub email: String,
    pub address: String,
    pub tax_number: String,
    pub opening_balance: f64,
    pub current_balance: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invoice {
    pub id: String,
    pub invoice_number: String,
    pub invoice_type: String, // "SALE" | "PURCHASE" | "RETURN" | "ESTIMATE"
    pub party_id: Option<String>,
    pub party_name: String,
    pub invoice_date: String,
    pub due_date: String,
    pub subtotal: f64,
    pub discount_amount: f64,
    #[serde(default)]
    pub gross_discount_amount: f64,
    #[serde(default)]
    pub discount_percent: f64,
    pub tax_amount: f64,
    pub total_amount: f64,
    pub paid_amount: f64,
    pub status: String, // "PAID" | "PARTIAL" | "UNPAID" | "RETURNED"
    pub payment_method: String,
    pub notes: String,
    pub created_at: String,
    pub reference: Option<String>,
    #[serde(default)]
    pub tax_mode: String,
    #[serde(default)]
    pub tax_preset: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceItem {
    pub brand: Option<String>,
    pub size: Option<String>,
    pub id: String,
    pub invoice_id: String,
    pub item_id: Option<String>,
    pub item_name: String,
    pub quantity: f64,
    pub unit: String,
    pub unit_price: f64,
    pub discount_percent: f64,
    pub tax_rate: f64,
    pub line_total: f64,
    #[serde(default)]
    pub is_additional_charge: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoicePayload {
    pub invoice_type: String,
    pub party_id: Option<String>,
    pub party_name: String,
    pub invoice_date: String,
    pub due_date: String,
    pub subtotal: f64,
    pub discount_amount: f64,
    #[serde(default)]
    pub gross_discount_amount: f64,
    #[serde(default)]
    pub discount_percent: f64,
    pub tax_amount: f64,
    pub total_amount: f64,
    pub paid_amount: f64,
    pub payment_method: String,
    pub notes: String,
    pub items: Vec<InvoiceItemPayload>,
    pub reference: Option<String>,
    #[serde(default)]
    pub bank_account_id: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceItemPayload {
    pub item_id: Option<String>,
    pub item_name: String,
    pub quantity: f64,
    pub unit: String,
    pub unit_price: f64,
    pub discount_percent: f64,
    pub tax_rate: f64,
    pub line_total: f64,
    #[serde(default)]
    pub is_additional_charge: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvoiceDetail {
    pub invoice: Invoice,
    pub items: Vec<InvoiceItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Payment {
    pub id: String,
    pub invoice_id: Option<String>,
    pub party_id: String,
    pub party_name: String,
    pub amount: f64,
    pub payment_type: String, // "IN" | "OUT"
    pub payment_method: String,
    pub payment_date: String,
    pub reference: String,
    pub notes: String,
    #[serde(default)]
    pub bank_account_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expense {
    pub id: String,
    pub title: String,
    pub category: String,
    pub amount: f64,
    pub expense_date: String,
    pub payment_method: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockMovement {
    pub id: String,
    pub item_id: String,
    pub item_name: String,
    pub change_quantity: f64,
    pub quantity_after: f64,
    pub movement_type: String,
    pub reference_id: String,
    pub timestamp: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLog {
    pub id: i64,
    pub action: String,
    pub entity: String,
    pub entity_id: String,
    pub details: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummary {
    pub total_sales: f64,
    #[serde(default)]
    pub net_sales_ex_tax: f64,
    #[serde(default)]
    pub total_tax_collected: f64,
    pub total_purchases: f64,
    #[serde(default)]
    pub cogs: f64,
    pub total_receivables: f64,
    pub total_payables: f64,
    pub total_expenses: f64,
    pub net_profit: f64,
    pub total_stock_value: f64,
    pub sales_count: i64,
    pub low_stock_count: i64,
    pub recent_invoices: Vec<Invoice>,
    pub low_stock_items: Vec<Item>,
    pub cash_in_hand: f64,
    pub cash_in_bank: f64,
    #[serde(default)]
    pub card_receivable: f64,
    #[serde(default)]
    pub card_payable: f64,
    #[serde(default)]
    pub gst_output_liability: f64,
    #[serde(default)]
    pub gst_itc_asset: f64,
    #[serde(default)]
    pub gst_rcm_payable: f64,
    pub total_assets: f64,
    pub active_loans: f64,
    pub total_liabilities: f64,
    pub net_worth: f64,
    pub working_capital: f64,
    #[serde(default)]
    pub opening_balance: f64,
    #[serde(default)]
    pub opening_cash: f64,
    #[serde(default)]
    pub opening_bank: f64,
    #[serde(default)]
    pub capital: f64,
    #[serde(default)]
    pub capital_cash: f64,
    #[serde(default)]
    pub capital_bank: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DaybookEntry {
    pub date: String,
    pub reference: String,
    pub title: String,
    pub entry_type: String, // "SALE" | "PURCHASE" | "PAYMENT_IN" | "PAYMENT_OUT" | "EXPENSE" | "SALARY" | "TRANSFER" | "LOAN_DRAWDOWN" | "LOAN_REPAYMENT"
    pub cash_in: f64,
    pub cash_out: f64,
    #[serde(default)]
    pub bank_in: f64,
    #[serde(default)]
    pub bank_out: f64,
    #[serde(default)]
    pub payment_channel: String, // "CASH" | "BANK" | "SPLIT"
    pub balance: f64,
}

// ----------------------------------------------------------------------------
// EXTENDED BUSINESS MODELS
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub filename: String,
    pub filepath: String,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashClosing {
    pub id: String,
    pub shift_date: String,
    pub opening_cash: f64,
    pub sales_cash: f64,
    pub expected_cash: f64,
    pub actual_cash: f64,
    pub variance: f64,
    pub notes: String,
    pub closed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CashShift {
    pub opening_cash: f64,
    pub net_cash: f64,
    pub expected_cash: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseOrder {
    pub id: String,
    pub po_number: String,
    pub vendor_name: String,
    pub total_cost: f64,
    pub status: String,
    pub items_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferPayload {
    pub item_id: String,
    pub from_godown: String,
    pub to_godown: String,
    pub quantity: f64,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickProductPayload {
    pub name: String,
    pub size: Option<String>,
    pub brand: Option<String>,
    pub sale_price: f64,
    pub purchase_price: Option<f64>,
    pub category: String,
    pub tax_rate: Option<f64>,
    pub stock_quantity: f64,
    pub unit: String,
    #[serde(default)]
    pub barcode: Option<String>,
}

// ----------------------------------------------------------------------------
// FEATURE 2: ESTIMATES & QUOTATIONS
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Estimate {
    pub id: String,
    pub estimate_number: String,
    pub party_id: Option<String>,
    pub party_name: String,
    pub estimate_date: String,
    pub expiry_date: String,
    pub subtotal: f64,
    pub tax_amount: f64,
    pub total_amount: f64,
    pub status: String, // "DRAFT" | "SENT" | "ACCEPTED" | "CONVERTED" | "EXPIRED"
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EstimateItem {
    pub id: String,
    pub estimate_id: String,
    pub item_id: Option<String>,
    pub item_name: String,
    pub quantity: f64,
    pub unit: String,
    pub unit_price: f64,
    pub discount_percent: f64,
    pub tax_rate: f64,
    pub line_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EstimatePayload {
    pub party_id: Option<String>,
    pub party_name: String,
    pub estimate_date: String,
    pub expiry_date: String,
    pub items: Vec<InvoiceItemPayload>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EstimateDetail {
    pub estimate: Estimate,
    pub items: Vec<EstimateItem>,
}

// ----------------------------------------------------------------------------
// FEATURE 4: CUSTOMER CREDIT AGING ANALYSIS
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomerAging {
    pub party_id: String,
    pub party_name: String,
    pub phone: String,
    pub email: String,
    pub current_30: f64,
    pub days_60: f64,
    pub days_90: f64,
    pub over_90: f64,
    pub total_due: f64,
    pub overdue_invoices_count: i64,
}

// ----------------------------------------------------------------------------
// FEATURE 14: PURCHASE RETURNS & DEBIT NOTES
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseReturn {
    pub id: String,
    pub return_number: String,
    pub party_id: Option<String>,
    pub party_name: String,
    pub return_date: String,
    pub total_amount: f64,
    pub reason: String,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseReturnItem {
    pub id: String,
    pub return_id: String,
    pub item_id: Option<String>,
    pub item_name: String,
    pub quantity: f64,
    pub unit: String,
    pub unit_price: f64,
    pub line_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurchaseReturnPayload {
    pub party_id: Option<String>,
    pub party_name: String,
    pub return_date: String,
    pub items: Vec<InvoiceItemPayload>,
    pub reason: String,
    pub notes: String,
    #[serde(default)]
    pub return_of_invoice_id: Option<String>,
    #[serde(default)]
    pub source_gstin: Option<String>,
    #[serde(default)]
    pub cess_amount: f64,
    #[serde(default)]
    pub is_reverse_charge: bool,
}

// ----------------------------------------------------------------------------
// BANKING & BUSINESS LOANS (CASH IN HAND, CASH AT BANK, LIABILITIES)
// ----------------------------------------------------------------------------

fn default_account_type() -> String {
    "Current Account".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankAccount {
    pub id: String,
    pub account_name: String,
    pub bank_name: String,
    pub account_number: String,
    #[serde(default = "default_account_type")]
    pub account_type: String,
    pub current_balance: f64,
    pub is_primary: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusinessLoan {
    pub id: String,
    pub loan_name: String,
    pub lender_name: String,
    pub principal_amount: f64,
    pub interest_rate: f64,
    pub current_balance: f64,
    pub monthly_emi: f64,
    pub disbursed_date: String,
    pub due_date: String,
    pub status: String, // "ACTIVE" | "PAID_OFF"
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoanTransactionPayload {
    pub loan_id: String,
    pub transaction_type: String, // "DRAWDOWN" (capital in) | "REPAYMENT" (pay debt)
    pub amount: f64,
    #[serde(default)]
    pub interest_amount: f64,
    pub account_type: String,     // "BANK" | "CASH"
    pub bank_account_id: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBusinessLoanPayload {
    pub loan_name: String,
    pub lender_name: String,
    pub principal_amount: f64,
    #[serde(default)]
    pub interest_rate: f64,
    #[serde(default)]
    pub monthly_emi: f64,
    pub disbursed_date: String,
    pub due_date: String,
    #[serde(default)]
    pub notes: String,
    pub account_type: String, // "CASH" | "BANK"
    pub bank_account_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupplierPaymentPayload {
    pub invoice_id: Option<String>,
    pub party_id: String,
    pub party_name: String,
    pub amount: f64,
    pub payment_method: String, // "CASH" | "BANK" | "UPI" | "Card" etc.
    pub bank_account_id: Option<String>,
    #[serde(default)]
    pub payment_date: Option<String>,
    pub reference: String,
    pub notes: String,
}

// ----------------------------------------------------------------------------
// MONTHLY RECURRING BILLS (RENT, LOAN INTEREST, ELECTRICITY, SUBSCRIPTIONS)
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringBill {
    pub id: String,
    pub title: String,
    pub category: String, // "RENT" | "LOAN_INTEREST" | "ELECTRICITY" | "INTERNET" | "SUBSCRIPTION" | "MAINTENANCE" | "OTHER"
    pub due_day: i32,      // day of month (1-31)
    pub estimated_amount: Option<f64>,
    pub status: String,   // "DUE" | "PAID"
    pub last_paid_date: Option<String>,
    pub last_paid_amount: Option<f64>,
    pub payment_method: Option<String>, // "CASH" | "BANK"
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecurringBillPayload {
    pub id: Option<String>,
    pub title: String,
    pub category: String,
    pub due_day: i32,
    pub estimated_amount: Option<f64>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PayRecurringBillPayload {
    pub bill_id: String,
    pub amount: f64,
    pub payment_source: String, // "CASH" | "BANK"
    pub bank_account_id: Option<String>,
    pub payment_date: String,
    pub reference: String,
    pub notes: String,
}

// ----------------------------------------------------------------------------
// OWNER MODE: EMPLOYEE ATTENDANCE, WORK, SALARY & STATS
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Employee {
    pub id: String,
    pub name: String,
    pub role: String, // "CASHIER" | "BARISTA" | "STORE_MANAGER" | "KITCHEN" | "DELIVERY" | "OTHER"
    pub phone: String,
    pub email: String,
    pub monthly_salary: f64,
    pub salary_type: String, // "MONTHLY" | "DAILY" | "WEEKLY" | "HOURLY"
    pub status: String,      // "ACTIVE" | "INACTIVE"
    pub joining_date: String,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeePayload {
    pub id: Option<String>,
    pub name: String,
    pub role: String,
    pub phone: String,
    pub email: String,
    pub monthly_salary: f64,
    pub salary_type: String,
    pub status: String,
    pub joining_date: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmployeeAttendance {
    pub id: String,
    pub employee_id: String,
    pub employee_name: String,
    pub attendance_date: String, // YYYY-MM-DD
    pub status: String,          // "PRESENT" | "HALF_DAY" | "ABSENT" | "ON_LEAVE"
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordAttendancePayload {
    pub employee_id: String,
    pub attendance_date: String,
    pub status: String,
    pub check_in: Option<String>,
    pub check_out: Option<String>,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalaryPayment {
    pub id: String,
    pub voucher_number: String,
    pub employee_id: String,
    pub employee_name: String,
    pub amount: f64,
    pub payment_date: String,
    pub payment_source: String, // "CASH" | "BANK"
    pub for_month: String,       // e.g. "2026-11"
    pub days_present: f64,
    pub bonus: f64,
    pub deductions: f64,
    pub reference: String,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaySalaryPayload {
    pub employee_id: String,
    pub amount: f64,
    pub payment_source: String,
    pub bank_account_id: Option<String>,
    pub payment_date: String,
    pub for_month: String,
    pub days_present: f64,
    pub bonus: f64,
    pub deductions: f64,
    pub reference: String,
    pub notes: String,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaffSummaryStats {
    pub total_active_employees: i32,
    pub present_today: i32,
    pub total_monthly_payroll_due: f64,
    pub total_payroll_paid_this_month: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningCapitalPayload {
    pub opening_cash: f64,
    pub opening_bank: f64,
    #[serde(default)]
    pub capital_cash: f64,
    #[serde(default)]
    pub capital_bank: f64,
    #[serde(default = "default_opening_balance_mode")]
    pub opening_balance_mode: String,
    #[serde(default = "default_capital_mode")]
    pub capital_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_notes: String,
    pub published_at: String,
    pub html_url: String,
    pub download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwitchCurrencyPayload {
    pub new_currency_code: String,
    pub new_currency_symbol: String,
    pub preserve_catalog: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthState {
    pub is_setup_completed: bool,
    pub is_locked: bool,
    pub username: String,
    pub has_account: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetupPayload {
    pub username: String,
    pub password: String,
    pub recovery_code: String,
    pub business_name: String,
    pub tagline: Option<String>,
    pub currency_symbol: Option<String>,
    pub currency_code: Option<String>,
    #[serde(default = "default_registered_gst")]
    pub gst_registered: bool,
}
fn default_registered_gst() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepositPayload {
    pub destination: String, // "CASH" | "BANK" | "CAPITAL"
    pub amount: f64,
    pub source: String,
    pub reference: String,
    pub date: String,
    pub bank_account_id: Option<String>,
    pub notes: String,
}

// ----------------------------------------------------------------------------
// COMMERCIAL LICENSING & 7-DAY TRIAL ENGINE
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseStatus {
    pub is_licensed: bool,
    pub is_trial: bool,
    pub is_expired: bool,
    pub days_elapsed: i64,
    pub days_remaining: i64,
    pub trial_days_limit: i64,
    pub first_run_date: String,
    pub license_key: Option<String>,
    pub license_tier: Option<String>,
    pub customer_email: Option<String>,
    pub activated_at: Option<String>,
    pub platform: String,
    pub machine_hash: String,
    pub device_name: String,
    pub device_bound: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseActivationPayload {
    pub license_key: String,
    pub customer_email: Option<String>,
    #[serde(default)]
    pub activation_cert: Option<String>,
}

// ----------------------------------------------------------------------------
// HARDWARE PRINTERS, ESC/POS & CASH DRAWER MODELS
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterDeviceInfo {
    pub name: String,
    pub printer_type: String, // "OS_SPOOLER" | "SERIAL" | "USB_RAW" | "NETWORK_9100" | "BROWSER_DIALOG"
    pub target: String,
    pub is_default: bool,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiptPrintLine {
    pub name: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub line_total: f64,
    #[serde(default)]
    pub tax_rate: Option<f64>,
    #[serde(default)]
    pub is_additional_charge: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiptPrintPayload {
    pub invoice_number: String,
    pub invoice_date: String,
    pub invoice_type: String,
    pub party_name: String,
    pub payment_method: String,
    pub subtotal: f64,
    pub discount_amount: f64,
    #[serde(default)]
    pub gross_discount_amount: f64,
    #[serde(default)]
    pub discount_percent: f64,
    pub tax_amount: f64,
    pub round_off: f64,
    pub total_amount: f64,
    pub paid_amount: f64,
    pub items: Vec<ReceiptPrintLine>,
    #[serde(default)]
    pub gstin: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub paper_width: Option<String>, // override "58mm" | "80mm"
    #[serde(default)]
    pub open_drawer: Option<bool>,
    #[serde(default)]
    pub force_show_tax: bool,
    #[serde(default)]
    pub tax_mode: Option<String>,
    #[serde(default)]
    pub tax_preset: Option<String>,
    #[serde(default)]
    pub cgst_amount: Option<f64>,
    #[serde(default)]
    pub sgst_amount: Option<f64>,
    #[serde(default)]
    pub igst_amount: Option<f64>,
    #[serde(default)]
    pub cess_amount: Option<f64>,
    #[serde(default)]
    pub is_reverse_charge: bool,
}





// The wire format remains {invoice, items, ...}. Keep the older literal-constructible
// models for native printing, imports and existing Rust integrations.
#[derive(Debug, Clone, Serialize)]
pub struct LedgerInvoiceDetail {
    pub invoice: Invoice,
    pub items: Vec<LedgerInvoiceItem>,
    pub revision: i64,
    pub supplier_bill_no: Option<String>,
    pub previous_due_paise: i64,
    pub cash_paid_amount: f64,
    pub credit_adjusted_amount: f64,
    pub balance_due: f64,
    pub return_of_invoice_id: Option<String>,
    pub party_snapshot_json: Option<String>,
    pub updated_at: Option<String>,
    pub gst_info: Option<crate::gst::GstInvoiceRecord>,
    pub gst_items: Vec<crate::gst::GstInvoiceItemRecord>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LedgerInvoiceItem {
    #[serde(flatten)]
    pub line: InvoiceItem,
    pub source_invoice_item_id: Option<String>,
    pub returnable_qty: f64,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct MutationLine {
    pub id: Option<String>,
    pub item_id: Option<String>,
    pub item_name: String,
    pub unit: String,
    pub quantity: f64,
    #[serde(alias="rate")]
    pub unit_price: f64,
    pub discount_percent: f64,
    pub tax_rate: f64,
    pub cess_rate: f64,
    pub hsn_code: Option<String>,
    pub is_additional_charge: bool,
    pub sale_price: Option<f64>,
}

#[derive(Debug, Default, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ExpectedItemSnapshot {
    pub item_id: String,
    pub stock_before: f64,
    pub cost_before_paise: i64,
    pub sale_before_paise: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct InvoiceMutation {
    pub invoice_id: Option<String>,
    pub revision: Option<i64>,
    pub invoice_type: String,
    pub party_id: Option<String>,
    pub party_name: String,
    pub invoice_date: String,
    pub due_date: String,
    pub items: Vec<MutationLine>,
    pub discount_percent: f64,
    pub discount_amount: f64,
    pub tax_mode: String,
    pub tax_preset: String,
    pub is_interstate: Option<bool>,
    pub is_reverse_charge: Option<bool>,
    pub customer_gstin: Option<String>,
    pub pos_state_code: Option<String>,
    pub pos_state_name: Option<String>,
    pub place_of_supply: Option<String>,
    pub eway_bill_no: Option<String>,
    pub vehicle_no: Option<String>,
    pub transporter_name: Option<String>,
    pub round_off: f64,
    pub notes: String,
    pub reference: Option<String>,
    pub supplier_bill_no: Option<String>,
    pub schedule: Option<ScheduleInput>,
    pub paid_amount: f64,
    pub payment_method: String,
    pub bank_account_id: Option<String>,
    pub previous_invoice_ids: Vec<String>,
    pub opening_due_paise: i64,
    pub advance_paise: i64,
    pub idempotency_key: Option<String>,
    pub expected_inventory: Vec<ExpectedItemSnapshot>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ScheduleInput {
    pub frequency: String,
    pub first_due_date: String,
    pub interval_days: Option<i32>,
    pub installment_paise: Option<i64>,
    #[serde(default)]
    pub anchor_day: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct SupplierCreditSchedule {
    pub id: String,
    pub invoice_id: String,
    pub party_id: String,
    #[serde(flatten)]
    pub terms: ScheduleInput,
    pub next_due_date: String,
    pub status: String,
    pub balance_due: f64,
}

#[derive(Debug, Deserialize)]
pub struct PartialReturn {
    pub invoice_id: String,
    pub items: Vec<ReturnQuantity>,
    pub reason: Option<String>,
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub refund_method: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReturnQuantity {
    pub source_invoice_item_id: String,
    pub quantity: f64,
}
