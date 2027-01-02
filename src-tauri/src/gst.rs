use chrono::{DateTime, Local, NaiveDate};
use rusqlite::{params, Connection, Statement};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::State;
use uuid::Uuid;

use crate::commands::{parse_payment_liquidity, AppState};
use crate::db::DatabaseManager;
use crate::models::{Invoice, InvoiceItem};

fn parse_flexible_date(raw: &str) -> Option<NaiveDate> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Some(d);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt.date_naive());
    }
    if let Some(date) = trimmed.get(..10)
        && let Ok(d) = NaiveDate::parse_from_str(date, "%Y-%m-%d") {
            return Some(d);
        }
    None
}

pub(crate) fn gstin_state_code(gstin: &str) -> Option<&str> {
    gstin.trim().get(..2).filter(|code| code.bytes().all(|b| b.is_ascii_digit()))
}

fn normalize_date_range(start_date: &str, end_date: &str) -> (String, String) {
    let start = parse_flexible_date(start_date)
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| start_date.trim().to_string());
    let end_exclusive = parse_flexible_date(end_date)
        .and_then(|d| d.succ_opt())
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| format!("{}Z", end_date.trim()));
    (start, end_exclusive)
}

fn doc_serial_sort_key(serial: &str) -> (&str, u64, &str) {
    let trimmed = serial.trim();
    let prefix = trimmed.trim_end_matches(|c: char| c.is_ascii_digit());
    let num = trimmed[prefix.len()..].parse::<u64>().unwrap_or(0);
    (prefix, num, trimmed)
}

fn snap_gst_rate(raw_rate: f64) -> f64 {
    const SLABS: [f64; 13] = [
        0.0, 0.1, 0.25, 1.0, 1.5, 3.0, 5.0, 6.0, 7.5, 12.0, 18.0, 28.0, 40.0,
    ];
    let r = raw_rate.max(0.0);
    let mut best = SLABS[0];
    let mut best_diff = (r - best).abs();
    for &slab in &SLABS[1..] {
        let diff = (r - slab).abs();
        if diff < best_diff {
            best = slab;
            best_diff = diff;
        }
    }
    if best_diff <= 0.15 {
        best
    } else {
        (r * 100.0).round() / 100.0
    }
}

pub fn validate_gstin(raw: &str) -> bool {
    let g = raw.trim().to_ascii_uppercase();
    if g.len() != 15 || !g.is_ascii() {
        return false;
    }
    let bytes = g.as_bytes();
    let state_num: u8 = match (bytes[0], bytes[1]) {
        (d1 @ b'0'..=b'9', d2 @ b'0'..=b'9') => (d1 - b'0') * 10 + (d2 - b'0'),
        _ => return false,
    };
    if !matches!(state_num, 1..=38 | 96 | 97) {
        return false;
    }
    if !bytes[2..7].iter().all(u8::is_ascii_uppercase)
        || !bytes[7..11].iter().all(u8::is_ascii_digit)
        || !bytes[11].is_ascii_uppercase()
        || !((b'1'..=b'9').contains(&bytes[12]) || bytes[12].is_ascii_uppercase())
        || bytes[13] != b'Z'
    {
        return false;
    }
    const ALPHABET: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut sum: usize = 0;
    for (i, &b) in bytes[..14].iter().enumerate() {
        let val = match b {
            b'0'..=b'9' => (b - b'0') as usize,
            b'A'..=b'Z' => (b - b'A' + 10) as usize,
            _ => return false,
        };
        let factor = if i % 2 == 0 { 1 } else { 2 };
        let product = val * factor;
        sum += (product / 36) + (product % 36);
    }
    bytes[14] == ALPHABET[(36 - (sum % 36)) % 36]
}

fn normalize_gstn_uqc(raw: &str, hsn: &str) -> String {
    let u = raw.trim().to_uppercase();
    if hsn.trim().starts_with("99") || matches!(u.as_str(), "JOB" | "SRV" | "SERVICE") {
        return "NA".to_string();
    }
    match u.as_str() {
        "KG" | "KILO" | "KILOS" | "KILOGRAM" => "KGS".to_string(),
        "G" | "GM" | "GRAM" => "GMS".to_string(),
        "L" | "LT" | "LTR" | "LITRE" | "LITER" => "LTR".to_string(),
        "ML" | "MILLILITRE" => "MLT".to_string(),
        "M" | "MTR" | "METER" => "MTR".to_string(),
        "PC" | "PIECE" | "PIECES" | "EA" | "EACH" => "PCS".to_string(),
        "PK" | "PKT" | "PACK" | "PACKET" => "PAC".to_string(),
        "BX" | "BOXES" => "BOX".to_string(),
        "DZ" | "DOZEN" => "DOZ".to_string(),
        "NO" | "NOS" | "NUM" | "NUMBER" => "NOS".to_string(),
        "PR" | "PAIR" | "PAIRS" => "PRS".to_string(),
        "ST" | "SETS" => "SET".to_string(),
        "BT" | "BTL" | "BOTTLE" => "BTL".to_string(),
        "BAG" | "BAGS" => "BAG".to_string(),
        "ROL" | "ROLL" | "ROLLS" => "ROL".to_string(),
        "NA" | "N/A" => "NA".to_string(),
        "" => "OTH".to_string(),
        _ => u,
    }
}

fn indian_fy_bounds(date_str: &str) -> Option<(String, String, String, String)> {
    use chrono::Datelike;
    let d = parse_flexible_date(date_str)?;
    let fy_start_year = if d.month() >= 4 { d.year() } else { d.year() - 1 };
    let cur_start = format!("{fy_start_year:04}-04-01");
    let cur_end = format!("{:04}-03-31", fy_start_year + 1);
    let prev_start = format!("{:04}-04-01", fy_start_year - 1);
    let prev_end = format!("{fy_start_year:04}-03-31");
    Some((prev_start, prev_end, cur_start, cur_end))
}

fn party_supply_state<'a>(profile_state: &'a str, gstin: &'a str, store_state: &'a str) -> &'a str {
    let profile_state = profile_state.trim();
    if profile_state.is_empty() {
        gstin_state_code(gstin).unwrap_or(store_state.trim())
    } else {
        profile_state
    }
}

fn split_core_gst_tax(tax: f64, is_interstate: bool) -> (f64, f64, f64) {
    let tax_paisa = (tax * 100.0).round() as i64;
    if is_interstate {
        (0.0, 0.0, tax_paisa as f64 / 100.0)
    } else {
        let cgst_paisa = tax_paisa / 2 + tax_paisa % 2;
        (cgst_paisa as f64 / 100.0, (tax_paisa - cgst_paisa) as f64 / 100.0, 0.0)
    }
}

fn b2cl_threshold(invoice_date: &str) -> f64 {
    let august_2024 = NaiveDate::from_ymd_opt(2024, 8, 1).unwrap();
    if parse_flexible_date(invoice_date).is_some_and(|date| date < august_2024) {
        250_000.0
    } else {
        100_000.0
    }
}

fn extract_core_item_taxable_and_tax(
    unit_price: f64,
    quantity: f64,
    discount_percent: f64,
    tax_rate: f64,
    line_total: f64,
    is_tax_inclusive: bool,
    bill_disc_factor: f64,
) -> (f64, f64, f64) {
    let rate = tax_rate.max(0.0);
    let gross = unit_price * quantity;
    let net_before_tax = (gross * (1.0 - discount_percent / 100.0)).max(0.0);
    let expected_inclusive = net_before_tax * (1.0 + rate / 100.0);
    let already_includes_tax = is_tax_inclusive
        || (rate > 0.0
            && ((line_total - expected_inclusive).abs() <= 0.05
                || line_total > net_before_tax + 0.05));

    let scaled_line = line_total * bill_disc_factor;
    if already_includes_tax {
        let taxable = if rate > 0.0 {
            scaled_line / (1.0 + rate / 100.0)
        } else {
            scaled_line
        };
        let tax = (scaled_line - taxable).max(0.0);
        (taxable, tax, scaled_line)
    } else {
        let taxable = scaled_line;
        let tax = (taxable * (rate / 100.0)).max(0.0);
        (taxable, tax, taxable + tax)
    }
}

// ----------------------------------------------------------------------------
// GST DATA STRUCTURES
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GstSettings {
    pub is_enabled: bool,
    pub gstin: String,
    pub legal_name: String,
    pub trade_name: String,
    pub state_code: String,
    pub state_name: String,
    pub pan: String,
    pub gst_composition: bool,
    pub einvoice_enabled: bool,
    pub eway_bill_threshold: f64,
    pub lut_number: String,
    pub bank_name: String,
    pub bank_account_no: String,
    pub bank_ifsc: String,
    pub bank_branch: String,
    pub upi_id: String,
}

impl Default for GstSettings {
    fn default() -> Self {
        Self {
            is_enabled: false,
            gstin: "".into(),
            legal_name: "".into(),
            trade_name: "".into(),
            state_code: "".into(),
            state_name: "".into(),
            pan: "".into(),
            gst_composition: false,
            einvoice_enabled: false,
            eway_bill_threshold: 50000.0,
            lut_number: "".into(),
            bank_name: "".into(),
            bank_account_no: "".into(),
            bank_ifsc: "".into(),
            bank_branch: "".into(),
            upi_id: "".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GstPartyProfile {
    pub party_id: String,
    pub gstin: String,
    pub state_code: String,
    pub state_name: String,
    pub pan: String,
    pub gst_type: String, // REGULAR, COMPOSITION, UNREGISTERED, CONSUMER, OVERSEAS
    pub credit_limit: f64,
    pub credit_period_days: i32,
    pub tally_ledger_group: String, // "Sundry Debtors" | "Sundry Creditors"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GstItemProfile {
    pub item_id: String,
    pub hsn_code: String,
    pub description: String,
    pub is_service: bool,
    pub cess_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GstInvoiceRecord {
    pub invoice_id: String,
    pub place_of_supply: String,
    pub pos_state_code: String,
    pub pos_state_name: String,
    pub supplier_gstin: String,
    pub customer_gstin: String,
    pub is_interstate: bool,
    pub is_reverse_charge: bool,
    pub cgst_amount: f64,
    pub sgst_amount: f64,
    pub igst_amount: f64,
    pub cess_amount: f64,
    pub round_off: f64,
    pub eway_bill_no: Option<String>,
    pub vehicle_no: Option<String>,
    pub transporter_name: Option<String>,
    pub bill_reference_type: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GstInvoiceItemRecord {
    pub id: String,
    pub invoice_id: String,
    pub item_id: Option<String>,
    pub hsn_code: String,
    pub quantity: f64,
    pub unit: String,
    pub rate: f64,
    pub discount_amount: f64,
    pub taxable_amount: f64,
    pub tax_rate: f64,
    pub cgst_rate: f64,
    pub cgst_amount: f64,
    pub sgst_rate: f64,
    pub sgst_amount: f64,
    pub igst_rate: f64,
    pub igst_amount: f64,
    pub cess_rate: f64,
    pub cess_amount: f64,
    pub line_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteGstInvoice {
    pub invoice: Invoice,
    pub items: Vec<InvoiceItem>,
    pub gst_info: GstInvoiceRecord,
    pub gst_items: Vec<GstInvoiceItemRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateGstItemPayload {
    pub item_id: Option<String>,
    pub item_name: String,
    pub hsn_code: String,
    pub quantity: f64,
    pub unit: String,
    pub rate: f64,
    pub discount_amount: f64,
    pub taxable_amount: f64,
    pub tax_rate: f64,
    pub cgst_rate: f64,
    pub cgst_amount: f64,
    pub sgst_rate: f64,
    pub sgst_amount: f64,
    pub igst_rate: f64,
    pub igst_amount: f64,
    pub cess_rate: f64,
    pub cess_amount: f64,
    pub line_total: f64,
    #[serde(default)]
    pub is_additional_charge: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateGstInvoicePayload {
    pub invoice_type: String, // "SALE" | "PURCHASE" | "RETURN"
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
    pub total_tax: f64,
    pub cgst_amount: f64,
    pub sgst_amount: f64,
    pub igst_amount: f64,
    pub cess_amount: f64,
    pub round_off: f64,
    pub total_amount: f64,
    pub paid_amount: f64,
    pub payment_method: String,
    pub notes: String,
    pub reference: Option<String>,
    // GST metadata
    pub place_of_supply: String,
    pub pos_state_code: String,
    pub pos_state_name: String,
    pub customer_gstin: String,
    pub is_interstate: bool,
    pub is_reverse_charge: bool,
    pub eway_bill_no: Option<String>,
    pub vehicle_no: Option<String>,
    pub transporter_name: Option<String>,
    pub bill_reference_type: String, // "New Ref", "Agst Ref", "Advance", "On Account"
    pub items: Vec<CreateGstItemPayload>,
    #[serde(default)]
    pub bank_account_id: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingBill {
    pub invoice_id: String,
    pub invoice_number: String,
    pub invoice_type: String,
    pub party_id: String,
    pub party_name: String,
    pub invoice_date: String,
    pub due_date: String,
    pub total_amount: f64,
    pub paid_amount: f64,
    pub balance_due: f64,
    pub overdue_days: i64,
    pub status: String,
    pub bill_ref: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyCreditAging {
    pub party_id: String,
    pub party_name: String,
    pub party_type: String, // "CUSTOMER" or "VENDOR"
    pub tally_ledger_group: String, // "Sundry Debtors" or "Sundry Creditors"
    pub phone: String,
    pub email: String,
    pub gstin: String,
    pub state_name: String,
    pub total_outstanding: f64,
    pub credit_limit: f64,
    pub credit_period_days: i32,
    pub is_over_limit: bool,
    pub current_30: f64,
    pub days_60: f64,
    pub days_90: f64,
    pub over_90: f64,
    pub overdue_count: usize,
    pub pending_bills_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillAllocationPayload {
    pub invoice_id: String,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillSettlementPayload {
    pub party_id: String,
    pub party_name: String,
    pub total_amount: f64,
    pub payment_type: String, // "IN" (Receipt from Customer) | "OUT" (Payment to Vendor)
    pub payment_method: String,
    pub payment_date: String,
    pub reference: String,
    pub notes: String,
    #[serde(default)]
    pub bank_account_id: Option<String>,
    pub allocations: Vec<BillAllocationPayload>,
}

// ----------------------------------------------------------------------------
// GSTR-1 AUDIT STRUCTS
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr1B2bInvoice {
    pub customer_gstin: String,
    pub customer_name: String,
    pub invoice_number: String,
    pub invoice_date: String,
    pub invoice_value: f64,
    pub place_of_supply: String,
    pub reverse_charge: String,
    pub invoice_type: String,
    pub taxable_value: f64,
    pub igst_amount: f64,
    pub cgst_amount: f64,
    pub sgst_amount: f64,
    pub cess_amount: f64,
    pub rate_items: Vec<Gstr1RateItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr1RateItem {
    pub tax_rate: f64,
    pub taxable_value: f64,
    pub igst_amount: f64,
    pub cgst_amount: f64,
    pub sgst_amount: f64,
    pub cess_amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr1B2csSummary {
    pub place_of_supply: String,
    pub tax_rate: f64,
    pub taxable_value: f64,
    pub igst_amount: f64,
    pub cgst_amount: f64,
    pub sgst_amount: f64,
    pub cess_amount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr1HsnSummary {
    pub hsn_code: String,
    pub description: String,
    pub uqc: String,
    pub tax_rate: f64,
    pub total_quantity: f64,
    pub total_value: f64,
    pub taxable_value: f64,
    pub igst_amount: f64,
    pub cgst_amount: f64,
    pub sgst_amount: f64,
    pub cess_amount: f64,
    #[serde(default)]
    pub supply_type: String,
}

struct OutwardReportLines<'conn> {
    gst: Statement<'conn>,
    core: Statement<'conn>,
}

impl<'conn> OutwardReportLines<'conn> {
    fn new(conn: &'conn Connection) -> rusqlite::Result<Self> {
        Ok(Self {
            gst: conn.prepare(
                "SELECT gi.hsn_code, COALESCE(ii.item_name, 'Goods / Services'),
                        COALESCE(NULLIF(gi.unit, ''), 'PCS'), gi.tax_rate, gi.quantity,
                        gi.line_total, gi.taxable_amount, gi.igst_amount, gi.cgst_amount,
                        gi.sgst_amount, gi.cess_amount
                 FROM gst_invoice_items gi LEFT JOIN invoice_items ii ON gi.id = ii.id
                 WHERE gi.invoice_id = ?1 ORDER BY gi.rowid",
            )?,
            core: conn.prepare(
                "SELECT COALESCE(NULLIF(TRIM(gi.hsn_code), ''), ''), ii.item_name,
                        COALESCE(NULLIF(ii.unit, ''), 'PCS'), ii.tax_rate, ii.quantity,
                        ii.line_total, ii.unit_price, ii.discount_percent
                 FROM invoice_items ii LEFT JOIN gst_items gi ON ii.item_id = gi.item_id
                 WHERE ii.invoice_id = ?1 ORDER BY ii.rowid",
            )?,
        })
    }

    fn for_invoice_with_mode(
        &mut self,
        id: &str,
        subtotal: f64,
        taxable: f64,
        tax: (f64, f64, f64, f64),
        inclusive_mode: bool,
    ) -> rusqlite::Result<Vec<Gstr1HsnSummary>> {
        let rows = self.gst.query_map([id], |r| {
            Ok(Gstr1HsnSummary {
                hsn_code: r.get(0)?,
                description: r.get(1)?,
                uqc: r.get(2)?,
                tax_rate: r.get(3)?,
                total_quantity: r.get(4)?,
                total_value: r.get(5)?,
                taxable_value: r.get(6)?,
                igst_amount: r.get(7)?,
                cgst_amount: r.get(8)?,
                sgst_amount: r.get(9)?,
                cess_amount: r.get(10)?,
                supply_type: String::new(),
            })
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        if !rows.is_empty() {
            return Ok(rows);
        }

        let mut core = self.core.query_map([id], |r| {
            Ok((
                Gstr1HsnSummary {
                    hsn_code: r.get(0)?,
                    description: r.get(1)?,
                    uqc: r.get(2)?,
                    tax_rate: r.get(3)?,
                    total_quantity: r.get(4)?,
                    total_value: r.get(5)?,
                    taxable_value: 0.0,
                    igst_amount: 0.0,
                    cgst_amount: 0.0,
                    sgst_amount: 0.0,
                    cess_amount: 0.0,
                    supply_type: String::new(),
                },
                r.get::<_, f64>(6)?,
                r.get::<_, f64>(7)?,
            ))
        })?.collect::<rusqlite::Result<Vec<_>>>()?;
        let line_total: f64 = core.iter().map(|(line, _, _)| line.total_value).sum();
        let inclusive = inclusive_mode && subtotal < line_total - 0.005;
        let mut taxable_weight = 0.0;
        let mut tax_weight = 0.0;
        for (line, unit_price, discount) in &mut core {
            let (base, line_tax, _) = extract_core_item_taxable_and_tax(
                *unit_price, line.total_quantity, *discount, line.tax_rate, line.total_value, inclusive, 1.0,
            );
            taxable_weight += base;
            tax_weight += line_tax;
            line.taxable_value = taxable_weight;
            line.igst_amount = tax_weight;
        }

        // Allocate from the recorded invoice totals in whole paisa. Rounding cumulative
        // shares keeps the last allocated share exact across HSN, rate and tax groups.
        let mut previous = [0_i64; 5];
        let line_count = core.len();
        for (index, (line, _, _)) in core.iter_mut().enumerate() {
            let base_share = if taxable_weight > 0.0 {
                line.taxable_value / taxable_weight
            } else {
                (index + 1) as f64 / line_count as f64
            };
            let tax_share = if tax_weight > 0.0 { line.igst_amount / tax_weight } else { base_share };
            let targets = [taxable * base_share, tax.0 * tax_share, tax.1 * tax_share, tax.2 * tax_share, tax.3 * tax_share];
            let mut amounts = [0_i64; 5];
            for (slot, target) in targets.into_iter().enumerate() {
                let paisa = (target * 100.0).round() as i64;
                amounts[slot] = paisa - previous[slot];
                previous[slot] = paisa;
            }
            line.total_value = amounts.iter().sum::<i64>() as f64 / 100.0;
            line.taxable_value = amounts[0] as f64 / 100.0;
            line.igst_amount = amounts[1] as f64 / 100.0;
            line.cgst_amount = amounts[2] as f64 / 100.0;
            line.sgst_amount = amounts[3] as f64 / 100.0;
            line.cess_amount = amounts[4] as f64 / 100.0;
        }
        Ok(core.into_iter().map(|(line, _, _)| line).collect())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr1DocSummary {
    #[serde(default)]
    pub doc_num: u32,
    pub doc_type: String,
    pub from_serial: String,
    pub to_serial: String,
    pub total_count: usize,
    pub cancelled_count: usize,
    pub net_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr1ReportData {
    pub gstin: String,
    pub legal_name: String,
    pub fp: String,
    pub start_date: String,
    pub end_date: String,
    pub total_turnover: f64,
    pub total_taxable: f64,
    pub total_igst: f64,
    pub total_cgst: f64,
    pub total_sgst: f64,
    pub total_cess: f64,
    pub b2b: Vec<Gstr1B2bInvoice>,
    pub b2cl: Vec<Gstr1B2bInvoice>,
    pub b2cs: Vec<Gstr1B2csSummary>,
    pub hsn_summary: Vec<Gstr1HsnSummary>,
    pub doc_summary: Vec<Gstr1DocSummary>,
    #[serde(default)]
    pub nil_exempt_intra: f64,
    #[serde(default)]
    pub nil_exempt_inter: f64,
    #[serde(default)]
    pub nil_exempt_intrab2b: f64,
    #[serde(default)]
    pub nil_exempt_interb2b: f64,
    #[serde(default)]
    pub nil_exempt_intrab2c: f64,
    #[serde(default)]
    pub nil_exempt_interb2c: f64,
    #[serde(default)]
    pub ngsup_intrab2b: f64,
    #[serde(default)]
    pub ngsup_interb2b: f64,
    #[serde(default)]
    pub ngsup_intrab2c: f64,
    #[serde(default)]
    pub ngsup_interb2c: f64,
    #[serde(default)]
    pub exports: Vec<Gstr1B2bInvoice>,
    #[serde(default)]
    pub prev_fy_turnover: f64,
    #[serde(default)]
    pub cur_fy_turnover: f64,
}

// ----------------------------------------------------------------------------
// GSTR-3B AUDIT STRUCTS
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr3bTable31 {
    pub outward_taxable_value: f64,
    pub outward_igst: f64,
    pub outward_cgst: f64,
    pub outward_sgst: f64,
    pub outward_cess: f64,
    pub zero_rated_taxable: f64,
    #[serde(default)]
    pub zero_rated_igst: f64,
    #[serde(default)]
    pub zero_rated_cess: f64,
    pub nil_exempt_taxable: f64,
    pub reverse_charge_taxable: f64,
    pub reverse_charge_igst: f64,
    pub reverse_charge_cgst: f64,
    pub reverse_charge_sgst: f64,
    pub reverse_charge_cess: f64,
    #[serde(default)]
    pub non_gst_taxable: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr3bTable32Row {
    pub place_of_supply: String,
    pub taxable_value: f64,
    pub igst_amount: f64,
    #[serde(default)]
    pub recipient_category: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Gstr3bTable5ExemptInward {
    pub exempt_nil_comp_intra: f64,
    pub exempt_nil_comp_inter: f64,
    pub non_gst_intra: f64,
    pub non_gst_inter: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Gstr3bTable61 {
    pub igst_to_igst: f64,
    pub igst_to_cgst: f64,
    pub igst_to_sgst: f64,
    pub cgst_to_cgst: f64,
    pub cgst_to_igst: f64,
    pub sgst_to_sgst: f64,
    pub sgst_to_igst: f64,
    pub cess_to_cess: f64,
    pub cash_paid_igst: f64,
    pub cash_paid_cgst: f64,
    pub cash_paid_sgst: f64,
    pub cash_paid_cess: f64,
    pub excess_reversal_igst: f64,
    pub excess_reversal_cgst: f64,
    pub excess_reversal_sgst: f64,
    pub excess_reversal_cess: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RcmPurchaseRow {
    pub invoice_id: String,
    pub invoice_number: String,
    pub invoice_date: String,
    pub party_name: String,
    pub taxable_value: f64,
    pub tax_amount: f64,
    pub rcm_tax_paid: bool,
    #[serde(default)]
    pub rcm_paid_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr3bTable4Itc {
    pub itc_igst: f64,
    pub itc_cgst: f64,
    pub itc_sgst: f64,
    pub itc_cess: f64,
    pub itc_ineligible: f64,
    #[serde(default)]
    pub rcm_itc_igst: f64,
    #[serde(default)]
    pub rcm_itc_cgst: f64,
    #[serde(default)]
    pub rcm_itc_sgst: f64,
    #[serde(default)]
    pub rcm_itc_cess: f64,
    #[serde(default)]
    pub impg_igst: f64,
    #[serde(default)]
    pub impg_cess: f64,
    #[serde(default)]
    pub imps_igst: f64,
    #[serde(default)]
    pub imps_cess: f64,
    #[serde(default)]
    pub isd_igst: f64,
    #[serde(default)]
    pub isd_cgst: f64,
    #[serde(default)]
    pub isd_sgst: f64,
    #[serde(default)]
    pub isd_cess: f64,
    #[serde(default)]
    pub rule_reversal_igst: f64,
    #[serde(default)]
    pub rule_reversal_cgst: f64,
    #[serde(default)]
    pub rule_reversal_sgst: f64,
    #[serde(default)]
    pub rule_reversal_cess: f64,
    #[serde(default)]
    pub ineligible_igst: f64,
    #[serde(default)]
    pub ineligible_cgst: f64,
    #[serde(default)]
    pub ineligible_sgst: f64,
    #[serde(default)]
    pub ineligible_cess: f64,
    #[serde(default)]
    pub itc_inelg_igst: f64,
    #[serde(default)]
    pub itc_inelg_cgst: f64,
    #[serde(default)]
    pub itc_inelg_sgst: f64,
    #[serde(default)]
    pub itc_inelg_cess: f64,
    #[serde(default)]
    pub pending_rcm_igst: f64,
    #[serde(default)]
    pub pending_rcm_cgst: f64,
    #[serde(default)]
    pub pending_rcm_sgst: f64,
    #[serde(default)]
    pub pending_rcm_cess: f64,
    #[serde(default)]
    pub pending_rcm_total: f64,
    #[serde(default)]
    pub itc_reversal_igst: f64,
    #[serde(default)]
    pub itc_reversal_cgst: f64,
    #[serde(default)]
    pub itc_reversal_sgst: f64,
    #[serde(default)]
    pub itc_reversal_cess: f64,
    #[serde(default)]
    pub gross_itc_igst: f64,
    #[serde(default)]
    pub gross_itc_cgst: f64,
    #[serde(default)]
    pub gross_itc_sgst: f64,
    #[serde(default)]
    pub gross_itc_cess: f64,
    #[serde(default)]
    pub dn_reversal_igst: f64,
    #[serde(default)]
    pub dn_reversal_cgst: f64,
    #[serde(default)]
    pub dn_reversal_sgst: f64,
    #[serde(default)]
    pub dn_reversal_cess: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gstr3bReportData {
    pub gstin: String,
    pub legal_name: String,
    pub fp: String,
    pub start_date: String,
    pub end_date: String,
    pub table31: Gstr3bTable31,
    pub table4_itc: Gstr3bTable4Itc,
    pub net_igst_payable: f64,
    pub net_cgst_payable: f64,
    pub net_sgst_payable: f64,
    pub net_cess_payable: f64,
    pub itc_utilized_igst: f64,
    pub itc_utilized_cgst: f64,
    pub itc_utilized_sgst: f64,
    pub itc_utilized_cess: f64,
    pub total_itc_utilized: f64,
    pub total_tax_payable: f64,
    pub total_itc_available: f64,
    pub net_cash_payable: f64,
    #[serde(default)]
    pub table32: Vec<Gstr3bTable32Row>,
    #[serde(default)]
    pub table32_unreg_details: Vec<Gstr3bTable32Row>,
    #[serde(default)]
    pub table32_comp_details: Vec<Gstr3bTable32Row>,
    #[serde(default)]
    pub table32_uin_details: Vec<Gstr3bTable32Row>,
    #[serde(default)]
    pub table5_exempt_inward: Gstr3bTable5ExemptInward,
    #[serde(default)]
    pub table61: Gstr3bTable61,
}

// ----------------------------------------------------------------------------
// INTERNAL CORE ENGINES
// ----------------------------------------------------------------------------

pub fn get_gst_settings_internal(conn: &Connection) -> Result<GstSettings, String> {
    let res = conn.query_row(
        "SELECT is_enabled, gstin, legal_name, trade_name, state_code, state_name,
                pan, gst_composition, einvoice_enabled, eway_bill_threshold,
                lut_number, bank_name, bank_account_no, bank_ifsc, bank_branch, upi_id
         FROM gst_settings WHERE id = 1",
        [],
        |row| {
            Ok(GstSettings {
                is_enabled: row.get::<_, i32>(0)? == 1,
                gstin: row.get(1)?,
                legal_name: row.get(2)?,
                trade_name: row.get(3)?,
                state_code: row.get(4)?,
                state_name: row.get(5)?,
                pan: row.get(6)?,
                gst_composition: row.get::<_, i32>(7)? == 1,
                einvoice_enabled: row.get::<_, i32>(8)? == 1,
                eway_bill_threshold: row.get(9)?,
                lut_number: row.get(10)?,
                bank_name: row.get(11)?,
                bank_account_no: row.get(12)?,
                bank_ifsc: row.get(13)?,
                bank_branch: row.get(14)?,
                upi_id: row.get(15)?,
            })
        },
    );

    Ok(res.unwrap_or_else(|_| GstSettings::default()))
}

pub fn save_gst_settings_internal(conn: &Connection, settings: GstSettings) -> Result<GstSettings, String> {
    if !settings.gstin.trim().is_empty() && !validate_gstin(&settings.gstin) {
        return Err(format!(
            "Invalid supplier GSTIN '{}': must be 15 characters with valid state code, entity code, and Mod-36 checksum",
            settings.gstin.trim()
        ));
    }
    let now = Local::now().to_rfc3339();

    conn.execute(
        "INSERT INTO gst_settings (
            id, is_enabled, gstin, legal_name, trade_name, state_code, state_name,
            pan, gst_composition, einvoice_enabled, eway_bill_threshold,
            lut_number, bank_name, bank_account_no, bank_ifsc, bank_branch, upi_id, updated_at
        ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
        ON CONFLICT(id) DO UPDATE SET
            is_enabled = excluded.is_enabled,
            gstin = excluded.gstin,
            legal_name = excluded.legal_name,
            trade_name = excluded.trade_name,
            state_code = excluded.state_code,
            state_name = excluded.state_name,
            pan = excluded.pan,
            gst_composition = excluded.gst_composition,
            einvoice_enabled = excluded.einvoice_enabled,
            eway_bill_threshold = excluded.eway_bill_threshold,
            lut_number = excluded.lut_number,
            bank_name = excluded.bank_name,
            bank_account_no = excluded.bank_account_no,
            bank_ifsc = excluded.bank_ifsc,
            bank_branch = excluded.bank_branch,
            upi_id = excluded.upi_id,
            updated_at = excluded.updated_at",
        params![
            if settings.is_enabled { 1 } else { 0 },
            settings.gstin,
            settings.legal_name,
            settings.trade_name,
            settings.state_code,
            settings.state_name,
            settings.pan,
            if settings.gst_composition { 1 } else { 0 },
            if settings.einvoice_enabled { 1 } else { 0 },
            settings.eway_bill_threshold,
            settings.lut_number,
            settings.bank_name,
            settings.bank_account_no,
            settings.bank_ifsc,
            settings.bank_branch,
            settings.upi_id,
            now,
        ],
    )
    .map_err(|e| e.to_string())?;

    if settings.is_enabled {
        if !settings.gstin.trim().is_empty() {
            let _ = conn.execute(
                "UPDATE settings SET
                    tax_preset = 'INDIA_GST',
                    tax_name = 'GST',
                    currency_symbol = '₹',
                    currency_code = 'INR',
                    tax_id = ?1
                 WHERE id = 1",
                params![settings.gstin.trim().to_uppercase()],
            );
        } else {
            let _ = conn.execute(
                "UPDATE settings SET
                    tax_preset = 'INDIA_GST',
                    tax_name = 'GST',
                    currency_symbol = '₹',
                    currency_code = 'INR'
                 WHERE id = 1",
                [],
            );
        }
    }

    Ok(settings)
}

pub fn get_party_gst_profile_internal(conn: &Connection, party_id: &str) -> Result<Option<GstPartyProfile>, String> {
    let res = conn.query_row(
        "SELECT party_id, gstin, state_code, state_name, pan, gst_type,
                credit_limit, credit_period_days, tally_ledger_group
         FROM gst_parties WHERE party_id = ?1",
        params![party_id],
        |row| {
            Ok(GstPartyProfile {
                party_id: row.get(0)?,
                gstin: row.get(1)?,
                state_code: row.get(2)?,
                state_name: row.get(3)?,
                pan: row.get(4)?,
                gst_type: row.get(5)?,
                credit_limit: row.get(6)?,
                credit_period_days: row.get(7)?,
                tally_ledger_group: row.get(8)?,
            })
        },
    );

    match res {
        Ok(prof) => Ok(Some(prof)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn save_party_gst_profile_internal(conn: &Connection, profile: GstPartyProfile) -> Result<GstPartyProfile, String> {
    if !profile.gstin.trim().is_empty() && !validate_gstin(&profile.gstin) {
        return Err(format!(
            "Invalid party GSTIN '{}': must be 15 characters with valid state code, entity code, and Mod-36 checksum",
            profile.gstin.trim()
        ));
    }
    conn.execute(
        "INSERT INTO gst_parties (
            party_id, gstin, state_code, state_name, pan, gst_type,
            credit_limit, credit_period_days, tally_ledger_group
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
        ON CONFLICT(party_id) DO UPDATE SET
            gstin = excluded.gstin,
            state_code = excluded.state_code,
            state_name = excluded.state_name,
            pan = excluded.pan,
            gst_type = excluded.gst_type,
            credit_limit = excluded.credit_limit,
            credit_period_days = excluded.credit_period_days,
            tally_ledger_group = excluded.tally_ledger_group",
        params![
            profile.party_id,
            profile.gstin,
            profile.state_code,
            profile.state_name,
            profile.pan,
            profile.gst_type,
            profile.credit_limit,
            profile.credit_period_days,
            profile.tally_ledger_group,
        ],
    )
    .map_err(|e| e.to_string())?;

    if !profile.gstin.is_empty() {
        let _ = conn.execute(
            "UPDATE parties SET tax_number = ?1 WHERE id = ?2",
            params![profile.gstin, profile.party_id],
        );
    }

    Ok(profile)
}

pub fn get_item_gst_profile_internal(conn: &Connection, item_id: &str) -> Result<Option<GstItemProfile>, String> {
    let res = conn.query_row(
        "SELECT item_id, hsn_code, description, is_service, cess_rate
         FROM gst_items WHERE item_id = ?1",
        params![item_id],
        |row| {
            Ok(GstItemProfile {
                item_id: row.get(0)?,
                hsn_code: row.get(1)?,
                description: row.get(2)?,
                is_service: row.get::<_, i32>(3)? == 1,
                cess_rate: row.get(4)?,
            })
        },
    );

    match res {
        Ok(prof) => Ok(Some(prof)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

pub fn save_item_gst_profile_internal(conn: &Connection, profile: GstItemProfile) -> Result<GstItemProfile, String> {
    conn.execute(
        "INSERT INTO gst_items (item_id, hsn_code, description, is_service, cess_rate)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(item_id) DO UPDATE SET
            hsn_code = excluded.hsn_code,
            description = excluded.description,
            is_service = excluded.is_service,
            cess_rate = excluded.cess_rate",
        params![
            profile.item_id,
            profile.hsn_code,
            profile.description,
            if profile.is_service { 1 } else { 0 },
            profile.cess_rate,
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(profile)
}

pub fn create_gst_invoice_internal(
    conn: &mut Connection,
    mut payload: CreateGstInvoicePayload,
) -> Result<CompleteGstInvoice, String> {
    if payload.items.is_empty() { return Err("Add at least one GST invoice item".into()); }
    let is_comp_supplier: bool = conn
        .query_row("SELECT COALESCE(gst_composition, 0) FROM gst_settings WHERE id = 1", [], |r| r.get::<_, i32>(0))
        .map(|v| v == 1)
        .unwrap_or(false);
    if is_comp_supplier && payload.invoice_type.eq_ignore_ascii_case("SALE") && payload.total_tax > 0.001 {
        return Err("Composition scheme taxpayers cannot charge GST on outward sales. Issue a Bill of Supply (0% tax).".into());
    }
    if !payload.customer_gstin.trim().is_empty() && !validate_gstin(&payload.customer_gstin) {
        return Err(format!(
            "Invalid customer/supplier GSTIN '{}': must be 15 characters with valid state code, entity code, and Mod-36 checksum",
            payload.customer_gstin.trim()
        ));
    }
    let amounts = [payload.subtotal, payload.discount_amount, payload.gross_discount_amount,
        payload.total_tax, payload.cgst_amount, payload.sgst_amount, payload.igst_amount,
        payload.cess_amount, payload.total_amount];
    if amounts.iter().any(|v| !v.is_finite() || *v < 0.0) || !payload.paid_amount.is_finite()
        || !payload.round_off.is_finite() || !payload.discount_percent.is_finite()
        || !(0.0..=100.0).contains(&payload.discount_percent) {
        return Err("GST invoice amounts must be finite and nonnegative".into());
    }
    payload.paid_amount = payload.paid_amount.max(0.0);
    if payload.paid_amount > payload.total_amount + 0.01 { return Err("Paid amount exceeds GST invoice total".into()); }
    crate::commands::validate_explicit_payment_split(&payload.payment_method, payload.paid_amount)?;
    let tolerance = 0.05 + payload.items.len() as f64 * 0.02;
    let tax_mode: String = conn.query_row("SELECT COALESCE(tax_mode, 'EXCLUSIVE') FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "EXCLUSIVE".into());
    let exclusive_subtotal: f64 = payload.items.iter().map(|it| it.quantity * it.rate - it.discount_amount).sum();
    let inclusive_subtotal: f64 = payload.items.iter().map(|it| {
        (it.quantity * it.rate - it.discount_amount) / (1.0 + (it.tax_rate + it.cess_rate) / 100.0)
    }).sum();
    let inclusive = if (exclusive_subtotal - inclusive_subtotal).abs() <= 0.01 {
        tax_mode.eq_ignore_ascii_case("INCLUSIVE")
    } else {
        (inclusive_subtotal - payload.subtotal).abs() < (exclusive_subtotal - payload.subtotal).abs()
    };
    let pre_taxable: f64 = payload.items.iter().map(|it| {
        let net = it.quantity * it.rate - it.discount_amount;
        if inclusive { net / (1.0 + (it.tax_rate + it.cess_rate) / 100.0) } else { net }
    }).sum();
    let pre_gross: f64 = payload.items.iter().map(|it| {
        let net = it.quantity * it.rate - it.discount_amount;
        if inclusive { net } else { net * (1.0 + (it.tax_rate + it.cess_rate) / 100.0) }
    }).sum();
    if payload.discount_amount > payload.subtotal + tolerance
        || !pre_taxable.is_finite() || !pre_gross.is_finite() || pre_gross < payload.gross_discount_amount - tolerance {
        return Err("Invalid GST invoice discount".into());
    }
    let discount_factor = if pre_gross > 0.0 { (pre_gross - payload.gross_discount_amount) / pre_gross } else { 1.0 };
    let mut taxable = 0.0;
    let mut cgst = 0.0;
    let mut sgst = 0.0;
    let mut igst = 0.0;
    let mut cess = 0.0;
    for it in &payload.items {
        let values = [it.quantity, it.rate, it.discount_amount, it.taxable_amount, it.tax_rate,
            it.cgst_rate, it.cgst_amount, it.sgst_rate, it.sgst_amount, it.igst_rate,
            it.igst_amount, it.cess_rate, it.cess_amount, it.line_total];
        if values.iter().any(|v| !v.is_finite() || *v < 0.0) || it.quantity <= 0.0 {
            return Err(format!("Invalid quantity, price, discount or tax for {}", it.item_name));
        }
        let gross = it.quantity * it.rate;
        let before_bill = if inclusive {
            (gross - it.discount_amount) / (1.0 + (it.tax_rate + it.cess_rate) / 100.0)
        } else { gross - it.discount_amount };
        if it.discount_amount > gross + tolerance || it.taxable_amount > gross + tolerance
            || (it.taxable_amount - before_bill * discount_factor).abs() > tolerance
            || (it.cgst_rate + it.sgst_rate + it.igst_rate - it.tax_rate).abs() > 0.01
            || (it.cgst_amount - it.taxable_amount * it.cgst_rate / 100.0).abs() > tolerance
            || (it.sgst_amount - it.taxable_amount * it.sgst_rate / 100.0).abs() > tolerance
            || (it.igst_amount - it.taxable_amount * it.igst_rate / 100.0).abs() > tolerance
            || (it.cess_amount - it.taxable_amount * it.cess_rate / 100.0).abs() > tolerance
            || (it.line_total - it.taxable_amount - it.cgst_amount - it.sgst_amount - it.igst_amount - it.cess_amount).abs() > tolerance {
            return Err(format!("GST line amounts do not reconcile for {}", it.item_name));
        }
        taxable += it.taxable_amount;
        cgst += it.cgst_amount;
        sgst += it.sgst_amount;
        igst += it.igst_amount;
        cess += it.cess_amount;
    }
    let tax = cgst + sgst + igst + cess;
    let header_tax = payload.cgst_amount + payload.sgst_amount + payload.igst_amount + payload.cess_amount;
    let header_taxable = payload.subtotal - payload.discount_amount;
    let payable_tax = if payload.is_reverse_charge && payload.invoice_type == "PURCHASE" { 0.0 } else { header_tax };
    if (payload.subtotal - pre_taxable).abs() > tolerance
        || (header_taxable - taxable).abs() > tolerance
        || (payload.total_tax - tax).abs() > tolerance
        || (payload.cgst_amount - cgst).abs() > tolerance
        || (payload.sgst_amount - sgst).abs() > tolerance
        || (payload.igst_amount - igst).abs() > tolerance
        || (payload.cess_amount - cess).abs() > tolerance
        || (payload.total_tax - header_tax).abs() > tolerance
        || (payload.total_amount - header_taxable - payable_tax - payload.round_off).abs() > tolerance {
        return Err("GST invoice totals do not match line items".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if let Some(existing_id) = crate::commands::lookup_idempotent_entity(
        &tx,
        payload.idempotency_key.as_deref(),
        "GST_INVOICE",
    )? {
        return get_gst_invoice_internal(&tx, &existing_id);
    }

    let invoice_id = Uuid::new_v4().to_string();
    let now = Local::now().to_rfc3339();

    let prefix: String = tx
        .query_row(
            "SELECT invoice_prefix FROM settings WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "INV-".into());

    let next_num = crate::commands::reserve_sequence_number(&tx, "invoices", "invoice_number", &prefix)?;
    let invoice_number = format!("{}{:05}", prefix, next_num);

    let (gst_enabled, supplier_gstin, supplier_state_code, legal_name): (bool, String, String, String) = tx
        .query_row(
            "SELECT is_enabled, gstin, state_code, legal_name FROM gst_settings WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| "GST settings are not configured".to_string())?;
    if !gst_enabled || legal_name.trim().is_empty() {
        return Err("GST invoicing requires enabled GST settings and a configured supplier legal name".into());
    }

    let status = invoice_payment_status(
        (payload.paid_amount * 100.0).round() as i64,
        (payload.total_amount * 100.0).round() as i64,
    );

    let valid_party_id: Option<String> = match payload.party_id.as_deref().map(str::trim) {
        Some(pid) if !pid.is_empty() => {
            let p_type: Option<String> = tx
                .query_row("SELECT party_type FROM parties WHERE id = ?1", params![pid], |r| r.get(0))
                .ok();
            match p_type.as_deref() {
                Some(pt) if payload.invoice_type == "PURCHASE" && pt != "VENDOR" && pt != "SUPPLIER" => {
                    return Err("GST purchase vouchers require selecting a VENDOR party".into());
                }
                Some(pt) if payload.invoice_type != "PURCHASE" && pt != "CUSTOMER" => {
                    return Err("GST sales invoices require selecting a CUSTOMER party".into());
                }
                Some(_) => Some(pid.to_string()),
                None => return Err("Selected party does not exist".into()),
            }
        }
        _ => None,
    };

    let effective_bank_id: String = if payload.paid_amount > 0.0 {
        let (_, bank_part) = parse_payment_liquidity(&payload.payment_method, payload.paid_amount);
        if bank_part > 0.0 {
            payload
                .bank_account_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| crate::commands::ensure_primary_bank_account(&tx))
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    if !effective_bank_id.is_empty() && !tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM bank_accounts WHERE id = ?1)",
        params![effective_bank_id], |r| r.get::<_, bool>(0)).map_err(|e| e.to_string())? {
        return Err(format!("Selected bank account {} does not exist", effective_bank_id));
    }

    let inv_tax_preset: String = tx
        .query_row(
            "SELECT COALESCE(tax_preset, 'CUSTOM') FROM settings WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "CUSTOM".into());
    let inv_tax_mode: String = if inclusive { "INCLUSIVE".into() } else { "EXCLUSIVE".into() };

    let snap_party_gst_type: String = valid_party_id
        .as_deref()
        .and_then(|pid| {
            tx.query_row(
                "SELECT COALESCE(gst_type, '') FROM gst_parties WHERE party_id = ?1",
                params![pid],
                |r| r.get(0),
            )
            .ok()
        })
        .unwrap_or_default();

    let is_purchase_inv = payload.invoice_type.eq_ignore_ascii_case("PURCHASE");
    let vendor_gstin_sc = gstin_state_code(payload.customer_gstin.trim()).unwrap_or("");
    let eff_supp_sc = if is_purchase_inv {
        if !vendor_gstin_sc.is_empty() {
            vendor_gstin_sc
        } else {
            ""
        }
    } else if !supplier_state_code.trim().is_empty() {
        supplier_state_code.trim()
    } else {
        gstin_state_code(&supplier_gstin).unwrap_or("")
    };
    let eff_pos_sc = payload.pos_state_code.trim();
    let is_sez_party = snap_party_gst_type.eq_ignore_ascii_case("SEZ");
    let is_overseas_party = snap_party_gst_type.eq_ignore_ascii_case("OVERSEAS")
        || eff_pos_sc == "96"
        || payload.place_of_supply.trim().starts_with("96");
    if is_comp_supplier
        && payload.invoice_type.eq_ignore_ascii_case("SALE")
        && (payload.is_interstate
            || is_overseas_party
            || is_sez_party
            || (!eff_supp_sc.is_empty() && !eff_pos_sc.is_empty() && eff_supp_sc != eff_pos_sc))
    {
        return Err("Composition scheme taxpayers cannot make inter-state outward supplies, SEZ supplies, or exports.".into());
    }
    if !is_sez_party && !eff_supp_sc.is_empty() && !eff_pos_sc.is_empty() {
        let expected_interstate = eff_supp_sc != eff_pos_sc;
        if payload.is_interstate != expected_interstate {
            return Err(format!(
                "Invalid supply type: is_interstate={} does not match supplier state ({}) vs place of supply ({})",
                payload.is_interstate, eff_supp_sc, eff_pos_sc
            ));
        }
    }

    tx.execute(
        "INSERT INTO invoices (
            id, invoice_number, invoice_type, party_id, party_name,
            invoice_date, due_date, subtotal, discount_amount, tax_amount,
            total_amount, paid_amount, status, payment_method, notes,
            created_at, reference, bank_account_id, gross_discount_amount, discount_percent,
            tax_mode, tax_preset
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
        params![
            invoice_id,
            invoice_number,
            payload.invoice_type,
            valid_party_id,
            payload.party_name,
            payload.invoice_date,
            payload.due_date,
            payload.subtotal,
            payload.discount_amount,
            payload.total_tax,
            payload.total_amount,
            payload.paid_amount,
            status,
            payload.payment_method,
            payload.notes,
            now,
            payload.reference.as_deref().unwrap_or(""),
            effective_bank_id,
            payload.gross_discount_amount,
            payload.discount_percent,
            inv_tax_mode,
            inv_tax_preset,
        ],
    )
    .map_err(|e| e.to_string())?;

    tx.execute(
        "INSERT INTO gst_invoices (
            invoice_id, place_of_supply, pos_state_code, pos_state_name,
            supplier_gstin, customer_gstin, is_interstate, is_reverse_charge,
            cgst_amount, sgst_amount, igst_amount, cess_amount, round_off,
            eway_bill_no, vehicle_no, transporter_name, bill_reference_type, vendor_gst_type
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        params![
            invoice_id,
            payload.place_of_supply,
            payload.pos_state_code,
            payload.pos_state_name,
            supplier_gstin,
            payload.customer_gstin,
            if payload.is_interstate { 1 } else { 0 },
            if payload.is_reverse_charge { 1 } else { 0 },
            payload.cgst_amount,
            payload.sgst_amount,
            payload.igst_amount,
            payload.cess_amount,
            payload.round_off,
            payload.eway_bill_no.as_deref().unwrap_or(""),
            payload.vehicle_no.as_deref().unwrap_or(""),
            payload.transporter_name.as_deref().unwrap_or(""),
            payload.bill_reference_type,
            snap_party_gst_type,
        ],
    )
    .map_err(|e| e.to_string())?;

    let mut created_core_items = Vec::new();
    let mut created_gst_items = Vec::new();

    for item_payload in payload.items {
        let line_id = Uuid::new_v4().to_string();

        let valid_item_id: Option<String> = match item_payload.item_id.as_deref().map(str::trim) {
            Some(it_id) if !it_id.is_empty() => {
                let (stock, is_service): (f64, bool) = tx.query_row(
                    "SELECT stock_quantity, NOT track_stock OR EXISTS(SELECT 1 FROM gst_items WHERE item_id = items.id AND is_service = 1) FROM items WHERE id = ?1",
                    params![it_id], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|_| format!("Item {} not found", it_id))?;
                if payload.invoice_type == "SALE" && !is_service && stock + 0.0001 < item_payload.quantity {
                    return Err(format!("Insufficient stock for {}", item_payload.item_name));
                }
                Some(it_id.to_string())
            }
            _ => None,
        };
        let (cost_price, brand, size) = if let Some(ref it_id) = valid_item_id {
            tx.query_row(
                "SELECT purchase_price, brand, size FROM items WHERE id = ?1",
                params![it_id],
                |r| Ok((r.get::<_, f64>(0)?, r.get(1)?, r.get(2)?)),
            ).map_err(|e| e.to_string())?
        } else {
            (0.0, None, None)
        };

        let gross_line = item_payload.rate * item_payload.quantity;
        let disc_pct = if gross_line > 0.0 && item_payload.discount_amount > 0.0 {
            ((item_payload.discount_amount / gross_line) * 100.0).min(100.0)
        } else {
            0.0
        };

        tx.execute(
            "INSERT INTO invoice_items (
                id, invoice_id, item_id, item_name, quantity, unit,
                unit_price, discount_percent, tax_rate, line_total, is_additional_charge, cost_price, cost_price_known, brand, size
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13, ?14)",
            params![
                line_id,
                invoice_id,
                valid_item_id,
                item_payload.item_name,
                item_payload.quantity,
                item_payload.unit,
                item_payload.rate,
                disc_pct,
                item_payload.tax_rate,
                item_payload.line_total,
                item_payload.is_additional_charge,
                cost_price,
                brand,
                size,
            ],
        )
        .map_err(|e| e.to_string())?;

        tx.execute(
            "INSERT INTO gst_invoice_items (
                id, invoice_id, item_id, hsn_code, quantity, unit, rate,
                discount_amount, taxable_amount, tax_rate,
                cgst_rate, cgst_amount, sgst_rate, sgst_amount,
                igst_rate, igst_amount, cess_rate, cess_amount, line_total, cost_price
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                line_id,
                invoice_id,
                valid_item_id,
                item_payload.hsn_code,
                item_payload.quantity,
                item_payload.unit,
                item_payload.rate,
                item_payload.discount_amount,
                item_payload.taxable_amount,
                item_payload.tax_rate,
                item_payload.cgst_rate,
                item_payload.cgst_amount,
                item_payload.sgst_rate,
                item_payload.sgst_amount,
                item_payload.igst_rate,
                item_payload.igst_amount,
                item_payload.cess_rate,
                item_payload.cess_amount,
                item_payload.line_total,
                cost_price,
            ],
        )
        .map_err(|e| e.to_string())?;

        if let Some(ref it_id) = valid_item_id {
            let is_service: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM gst_items WHERE item_id = ?1 AND is_service = 1) OR EXISTS(SELECT 1 FROM items WHERE id=?1 AND track_stock=0)",
                params![it_id], |r| r.get(0)).map_err(|e| e.to_string())?;
            if payload.invoice_type == "SALE" && !is_service {
                tx.execute(
                    "UPDATE items SET stock_quantity = stock_quantity - ?1 WHERE id = ?2",
                    params![item_payload.quantity, it_id],
                )
                .map_err(|e| e.to_string())?;

                let current: f64 = tx
                    .query_row(
                        "SELECT stock_quantity FROM items WHERE id = ?1",
                        params![it_id],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;

                tx.execute(
                    "INSERT INTO stock_movements (
                        id, item_id, item_name, change_quantity, quantity_after,
                        movement_type, reference_id, timestamp, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        Uuid::new_v4().to_string(),
                        it_id,
                        item_payload.item_name,
                        -item_payload.quantity,
                        current,
                        "SALE",
                        invoice_number,
                        now,
                        format!("GST Tax Invoice #{}", invoice_number),
                    ],
                )
                .map_err(|e| e.to_string())?;
            } else if payload.invoice_type == "PURCHASE" && !is_service {
                let (old_qty, old_cost): (f64, f64) = tx
                    .query_row(
                        "SELECT COALESCE(stock_quantity, 0.0), COALESCE(purchase_price, 0.0) FROM items WHERE id = ?1",
                        params![it_id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .map_err(|e| e.to_string())?;
                let recv_qty = item_payload.quantity.max(0.0);
                let eff_unit_cost = if recv_qty > 0.0 && item_payload.taxable_amount > 0.0 {
                    (item_payload.taxable_amount / recv_qty).max(0.0)
                } else {
                    (item_payload.rate - (item_payload.discount_amount / recv_qty.max(1.0))).max(0.0)
                };
                let new_cost = if recv_qty > 0.0 && eff_unit_cost > 0.0 {
                    if old_qty <= 0.0001 {
                        (eff_unit_cost * 100.0).round() / 100.0
                    } else {
                        (((old_qty * old_cost) + (recv_qty * eff_unit_cost)) / (old_qty + recv_qty) * 100.0).round() / 100.0
                    }
                } else {
                    old_cost
                };
                tx.execute(
                    "UPDATE items SET stock_quantity = stock_quantity + ?1, purchase_price = ?2 WHERE id = ?3",
                    params![item_payload.quantity, new_cost, it_id],
                )
                .map_err(|e| e.to_string())?;

                let current: f64 = tx
                    .query_row(
                        "SELECT stock_quantity FROM items WHERE id = ?1",
                        params![it_id],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;

                tx.execute(
                    "INSERT INTO stock_movements (
                        id, item_id, item_name, change_quantity, quantity_after,
                        movement_type, reference_id, timestamp, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        Uuid::new_v4().to_string(),
                        it_id,
                        item_payload.item_name,
                        item_payload.quantity,
                        current,
                        "PURCHASE",
                        invoice_number,
                        now,
                        format!("GST Inward Bill #{}", invoice_number),
                    ],
                )
                .map_err(|e| e.to_string())?;
            } else if payload.invoice_type == "RETURN" && !is_service {
                tx.execute(
                    "UPDATE items SET stock_quantity = stock_quantity + ?1 WHERE id = ?2",
                    params![item_payload.quantity, it_id],
                )
                .map_err(|e| e.to_string())?;

                let current: f64 = tx
                    .query_row(
                        "SELECT stock_quantity FROM items WHERE id = ?1",
                        params![it_id],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;

                tx.execute(
                    "INSERT INTO stock_movements (
                        id, item_id, item_name, change_quantity, quantity_after,
                        movement_type, reference_id, timestamp, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        Uuid::new_v4().to_string(),
                        it_id,
                        item_payload.item_name,
                        item_payload.quantity,
                        current,
                        "RETURN",
                        invoice_number,
                        now,
                        format!("GST Credit Note / Return #{}", invoice_number),
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        created_core_items.push(InvoiceItem {
            brand,
            size,
            id: line_id.clone(),
            invoice_id: invoice_id.clone(),
            item_id: valid_item_id.clone(),
            item_name: item_payload.item_name.clone(),
            quantity: item_payload.quantity,
            unit: item_payload.unit.clone(),
            unit_price: item_payload.rate,
            discount_percent: disc_pct,
            tax_rate: item_payload.tax_rate,
            line_total: item_payload.line_total,
            is_additional_charge: item_payload.is_additional_charge,
        });

        created_gst_items.push(GstInvoiceItemRecord {
            id: line_id,
            invoice_id: invoice_id.clone(),
            item_id: valid_item_id,
            hsn_code: item_payload.hsn_code,
            quantity: item_payload.quantity,
            unit: item_payload.unit,
            rate: item_payload.rate,
            discount_amount: item_payload.discount_amount,
            taxable_amount: item_payload.taxable_amount,
            tax_rate: item_payload.tax_rate,
            cgst_rate: item_payload.cgst_rate,
            cgst_amount: item_payload.cgst_amount,
            sgst_rate: item_payload.sgst_rate,
            sgst_amount: item_payload.sgst_amount,
            igst_rate: item_payload.igst_rate,
            igst_amount: item_payload.igst_amount,
            cess_rate: item_payload.cess_rate,
            cess_amount: item_payload.cess_amount,
            line_total: item_payload.line_total,
        });
    }

    if let Some(ref p_id) = valid_party_id {
        let unpaid = payload.total_amount - payload.paid_amount;
        if payload.invoice_type == "SALE" {
            tx.execute(
                "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
                params![unpaid, p_id],
            )
            .map_err(|e| e.to_string())?;

            if payload.paid_amount > 0.0 {
                let payment_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO payments (
                        id, invoice_id, party_id, party_name, amount,
                        payment_type, payment_method, payment_date, reference, notes, bank_account_id
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        payment_id,
                        invoice_id,
                        p_id,
                        payload.party_name,
                        payload.paid_amount,
                        "IN",
                        payload.payment_method,
                        payload.invoice_date,
                        invoice_number,
                        format!("Payment for GST Tax Invoice #{}", invoice_number),
                        effective_bank_id,
                    ],
                )
                .map_err(|e| e.to_string())?;

                tx.execute(
                    "INSERT INTO bill_settlements (
                        id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        Uuid::new_v4().to_string(),
                        payment_id,
                        invoice_id,
                        p_id,
                        payload.paid_amount,
                        payload.invoice_date,
                        "Settled at bill generation",
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        } else if payload.invoice_type == "PURCHASE" {
            tx.execute(
                "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                params![unpaid, p_id],
            )
            .map_err(|e| e.to_string())?;

            if payload.paid_amount > 0.0 {
                let payment_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO payments (
                        id, invoice_id, party_id, party_name, amount,
                        payment_type, payment_method, payment_date, reference, notes, bank_account_id
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        payment_id,
                        invoice_id,
                        p_id,
                        payload.party_name,
                        payload.paid_amount,
                        "OUT",
                        payload.payment_method,
                        payload.invoice_date,
                        invoice_number,
                        format!("Payment for Purchase Bill #{}", invoice_number),
                        effective_bank_id,
                    ],
                )
                .map_err(|e| e.to_string())?;

                tx.execute(
                    "INSERT INTO bill_settlements (
                        id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        Uuid::new_v4().to_string(),
                        payment_id,
                        invoice_id,
                        p_id,
                        payload.paid_amount,
                        payload.invoice_date,
                        "Settled at bill entry",
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        } else if payload.invoice_type == "RETURN" {
            tx.execute(
                "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                params![unpaid, p_id],
            )
            .map_err(|e| e.to_string())?;

            if payload.paid_amount > 0.0 {
                let payment_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO payments (
                        id, invoice_id, party_id, party_name, amount,
                        payment_type, payment_method, payment_date, reference, notes, bank_account_id
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        payment_id,
                        invoice_id,
                        p_id,
                        payload.party_name,
                        payload.paid_amount,
                        "OUT",
                        payload.payment_method,
                        payload.invoice_date,
                        invoice_number,
                        format!("Refund for GST Credit Note #{}", invoice_number),
                        effective_bank_id,
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }

    // Update target bank account balance when GST invoice involves bank/digital tender
    if payload.paid_amount > 0.0 {
        let (_, bank_part) = parse_payment_liquidity(&payload.payment_method, payload.paid_amount);
        if bank_part > 0.0 {
            let bank_delta = if payload.invoice_type == "SALE" {
                bank_part
            } else if payload.invoice_type == "PURCHASE" || payload.invoice_type == "RETURN" {
                -bank_part
            } else {
                0.0
            };
            if bank_delta != 0.0 {
                let updated = if !effective_bank_id.is_empty() {
                    tx.execute(
                        "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
                        params![bank_delta, effective_bank_id],
                    )
                    .map_err(|e| e.to_string())?
                } else {
                    tx.execute(
                        "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE is_primary = 1",
                        params![bank_delta],
                    )
                    .map_err(|e| e.to_string())?
                };
                if !effective_bank_id.is_empty() && updated != 1 {
                    return Err("Selected bank account does not exist".into());
                }
            }
        }
    }

    crate::ledger::capture(&tx, &invoice_id)?;
    DatabaseManager::log_audit(
        &tx,
        "CREATE",
        "GST_INVOICE",
        &invoice_id,
        &format!(
            "Generated GST Tax Invoice {} for {} (₹{:.2})",
            invoice_number, payload.party_name, payload.total_amount
        ),
    )
    .map_err(|e| e.to_string())?;

    crate::commands::record_idempotent_entity(
        &tx,
        payload.idempotency_key.as_deref(),
        "GST_INVOICE",
        &invoice_id,
        &now,
    )?;

    tx.commit().map_err(|e| e.to_string())?;

    let gst_info = GstInvoiceRecord {
        invoice_id: invoice_id.clone(),
        place_of_supply: payload.place_of_supply,
        pos_state_code: payload.pos_state_code,
        pos_state_name: payload.pos_state_name,
        supplier_gstin,
        customer_gstin: payload.customer_gstin,
        is_interstate: payload.is_interstate,
        is_reverse_charge: payload.is_reverse_charge,
        cgst_amount: payload.cgst_amount,
        sgst_amount: payload.sgst_amount,
        igst_amount: payload.igst_amount,
        cess_amount: payload.cess_amount,
        round_off: payload.round_off,
        eway_bill_no: payload.eway_bill_no,
        vehicle_no: payload.vehicle_no,
        transporter_name: payload.transporter_name,
        bill_reference_type: payload.bill_reference_type,
    };

    let core_invoice = Invoice {
        id: invoice_id,
        invoice_number,
        invoice_type: payload.invoice_type,
        party_id: valid_party_id,
        party_name: payload.party_name,
        invoice_date: payload.invoice_date,
        due_date: payload.due_date,
        subtotal: payload.subtotal,
        discount_amount: payload.discount_amount,
        gross_discount_amount: payload.gross_discount_amount,
        discount_percent: payload.discount_percent,
        tax_amount: payload.total_tax,
        total_amount: payload.total_amount,
        paid_amount: payload.paid_amount,
        status: status.to_string(),
        payment_method: payload.payment_method,
        notes: payload.notes,
        created_at: now,
        reference: payload.reference,
        tax_mode: inv_tax_mode,
        tax_preset: inv_tax_preset,
    };

    Ok(CompleteGstInvoice {
        invoice: core_invoice,
        items: created_core_items,
        gst_info,
        gst_items: created_gst_items,
    })
}

pub fn get_gst_invoice_internal(conn: &Connection, invoice_id: &str) -> Result<CompleteGstInvoice, String> {
    let core_invoice = conn.query_row(
        "SELECT id, invoice_number, invoice_type, party_id, party_name,
                invoice_date, due_date, subtotal, discount_amount,
                tax_amount, total_amount, paid_amount, status,
                payment_method, notes, created_at, reference,
                gross_discount_amount, discount_percent,
                COALESCE(tax_mode, ''), COALESCE(tax_preset, '')
         FROM invoices WHERE id = ?1",
        params![invoice_id],
        |row| {
            Ok(Invoice {
                id: row.get(0)?,
                invoice_number: row.get(1)?,
                invoice_type: row.get(2)?,
                party_id: row.get(3)?,
                party_name: row.get(4)?,
                invoice_date: row.get(5)?,
                due_date: row.get(6)?,
                subtotal: row.get(7)?,
                discount_amount: row.get(8)?,
                tax_amount: row.get(9)?,
                total_amount: row.get(10)?,
                paid_amount: row.get(11)?,
                status: row.get(12)?,
                payment_method: row.get(13)?,
                notes: row.get(14)?,
                created_at: row.get(15)?,
                reference: row.get(16)?,
                gross_discount_amount: row.get(17)?,
                discount_percent: row.get(18)?,
                tax_mode: row.get(19)?,
                tax_preset: row.get(20)?,
            })
        },
    )
    .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT id, invoice_id, item_id, item_name, quantity, unit,
                    unit_price, discount_percent, tax_rate, line_total, is_additional_charge, brand, size
             FROM invoice_items WHERE invoice_id = ?1 ORDER BY rowid",
        )
        .map_err(|e| e.to_string())?;

    let core_items = stmt
        .query_map(params![invoice_id], |row| {
            Ok(InvoiceItem {
                id: row.get(0)?,
                invoice_id: row.get(1)?,
                item_id: row.get(2)?,
                item_name: row.get(3)?,
                quantity: row.get(4)?,
                unit: row.get(5)?,
                unit_price: row.get(6)?,
                discount_percent: row.get(7)?,
                tax_rate: row.get(8)?,
                line_total: row.get(9)?,
                is_additional_charge: row.get(10)?,
                brand: row.get(11)?,
                size: row.get(12)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect::<Vec<_>>();

    let gst_info = conn.query_row(
        "SELECT invoice_id, place_of_supply, pos_state_code, pos_state_name,
                supplier_gstin, customer_gstin, is_interstate, is_reverse_charge,
                cgst_amount, sgst_amount, igst_amount, cess_amount, round_off,
                eway_bill_no, vehicle_no, transporter_name, bill_reference_type
         FROM gst_invoices WHERE invoice_id = ?1",
        params![invoice_id],
        |row| {
            Ok(GstInvoiceRecord {
                invoice_id: row.get(0)?,
                place_of_supply: row.get(1)?,
                pos_state_code: row.get(2)?,
                pos_state_name: row.get(3)?,
                supplier_gstin: row.get(4)?,
                customer_gstin: row.get(5)?,
                is_interstate: row.get::<_, i32>(6)? == 1,
                is_reverse_charge: row.get::<_, i32>(7)? == 1,
                cgst_amount: row.get(8)?,
                sgst_amount: row.get(9)?,
                igst_amount: row.get(10)?,
                cess_amount: row.get(11)?,
                round_off: row.get(12)?,
                eway_bill_no: row.get(13)?,
                vehicle_no: row.get(14)?,
                transporter_name: row.get(15)?,
                bill_reference_type: row.get(16)?,
            })
        },
    ).unwrap_or_else(|_| {
        let (supp_gstin, supp_sc, supp_sn) = conn
            .query_row(
                "SELECT gstin, state_code, state_name FROM gst_settings WHERE id = 1",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )
            .unwrap_or_default();

        let (cust_gstin, mut pos_sc, pos_sn) = if let Some(ref pid) = core_invoice.party_id {
            conn.query_row(
                "SELECT COALESCE(NULLIF(TRIM(gp.gstin), ''), TRIM(p.tax_number), ''),
                        COALESCE(NULLIF(TRIM(gp.state_code), ''), ''),
                        COALESCE(NULLIF(TRIM(gp.state_name), ''), '')
                 FROM parties p
                 LEFT JOIN gst_parties gp ON p.id = gp.party_id
                 WHERE p.id = ?1",
                params![pid],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
            )
            .unwrap_or(("".into(), "".into(), "".into()))
        } else {
            ("".into(), "".into(), "".into())
        };

        if pos_sc.trim().is_empty() && let Some(code) = gstin_state_code(&cust_gstin) {
            pos_sc = code.to_string();
        }
        if pos_sc.trim().is_empty() {
            pos_sc = supp_sc.clone();
        }
        let pos_sn = if pos_sn.trim().is_empty() { supp_sn.clone() } else { pos_sn };

        let is_interstate = !pos_sc.trim().is_empty() && !supp_sc.trim().is_empty() && pos_sc.trim() != supp_sc.trim();
        let (cgst_amount, sgst_amount, igst_amount) = split_core_gst_tax(core_invoice.tax_amount, is_interstate);

        GstInvoiceRecord {
            invoice_id: invoice_id.to_string(),
            place_of_supply: format!("{}-{}", pos_sc, pos_sn),
            pos_state_code: pos_sc,
            pos_state_name: pos_sn,
            supplier_gstin: supp_gstin,
            customer_gstin: cust_gstin,
            is_interstate,
            is_reverse_charge: false,
            cgst_amount,
            sgst_amount,
            igst_amount,
            cess_amount: 0.0,
            round_off: 0.0,
            eway_bill_no: None,
            vehicle_no: None,
            transporter_name: None,
            bill_reference_type: "New Ref".into(),
        }
    });

    let mut gst_item_stmt = conn
        .prepare(
            "SELECT id, invoice_id, item_id, hsn_code, quantity, unit, rate,
                    discount_amount, taxable_amount, tax_rate,
                    cgst_rate, cgst_amount, sgst_rate, sgst_amount,
                    igst_rate, igst_amount, cess_rate, cess_amount, line_total
             FROM gst_invoice_items WHERE invoice_id = ?1",
        )
        .map_err(|e| e.to_string())?;

    let mut gst_items: Vec<GstInvoiceItemRecord> = gst_item_stmt
        .query_map(params![invoice_id], |row| {
            Ok(GstInvoiceItemRecord {
                id: row.get(0)?,
                invoice_id: row.get(1)?,
                item_id: row.get(2)?,
                hsn_code: row.get(3)?,
                quantity: row.get(4)?,
                unit: row.get(5)?,
                rate: row.get(6)?,
                discount_amount: row.get(7)?,
                taxable_amount: row.get(8)?,
                tax_rate: row.get(9)?,
                cgst_rate: row.get(10)?,
                cgst_amount: row.get(11)?,
                sgst_rate: row.get(12)?,
                sgst_amount: row.get(13)?,
                igst_rate: row.get(14)?,
                igst_amount: row.get(15)?,
                cess_rate: row.get(16)?,
                cess_amount: row.get(17)?,
                line_total: row.get(18)?,
            })
        })
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();

    // If invoice was created via standard POS, synthesize GST items from core items so bill rendering is 100% complete
    if gst_items.is_empty() && !core_items.is_empty() {
        let is_inter = gst_info.is_interstate;
        let tax_mode: String = if core_invoice.tax_mode.trim().is_empty() { conn
            .query_row("SELECT COALESCE(tax_mode, 'EXCLUSIVE') FROM settings WHERE id = 1", [], |r| r.get(0))
            .unwrap_or_else(|_| "EXCLUSIVE".into()) } else { core_invoice.tax_mode.clone() };
        let is_inclusive = tax_mode.eq_ignore_ascii_case("INCLUSIVE");
        let discount_factor = if core_invoice.subtotal > 0.0 {
            (1.0 - core_invoice.discount_amount / core_invoice.subtotal).clamp(0.0, 1.0)
        } else { 1.0 };

        for ci in &core_items {
            let hsn = if let Some(ref it_id) = ci.item_id {
                conn.query_row(
                    "SELECT COALESCE(NULLIF(TRIM(hsn_code), ''), '') FROM gst_items WHERE item_id = ?1",
                    params![it_id],
                    |r| r.get(0),
                )
                .unwrap_or_default()
            } else {
                String::new()
            };

            let tax_rate = ci.tax_rate;
            let gross = ci.unit_price * ci.quantity;
            let discount_amount = ((gross * (ci.discount_percent / 100.0)) * 100.0).round() / 100.0;
            let (taxable_amount, total_tax, line_total) = extract_core_item_taxable_and_tax(
                ci.unit_price, ci.quantity, ci.discount_percent, tax_rate, ci.line_total,
                is_inclusive, discount_factor,
            );

            let (cg_amt, sg_amt, ig_amt) = split_core_gst_tax(total_tax, is_inter);
            let (cgst_rate, cgst_amount, sgst_rate, sgst_amount, igst_rate, igst_amount) = if is_inter {
                (0.0, 0.0, 0.0, 0.0, tax_rate, ig_amt)
            } else {
                (tax_rate / 2.0, cg_amt, tax_rate / 2.0, sg_amt, 0.0, 0.0)
            };

            gst_items.push(GstInvoiceItemRecord {
                id: ci.id.clone(),
                invoice_id: invoice_id.to_string(),
                item_id: ci.item_id.clone(),
                hsn_code: hsn,
                quantity: ci.quantity,
                unit: ci.unit.clone(),
                rate: ci.unit_price,
                discount_amount,
                taxable_amount,
                tax_rate,
                cgst_rate,
                cgst_amount,
                sgst_rate,
                sgst_amount,
                igst_rate,
                igst_amount,
                cess_rate: 0.0,
                cess_amount: 0.0,
                line_total,
            });
        }
    }

    Ok(CompleteGstInvoice {
        invoice: core_invoice,
        items: core_items,
        gst_info,
        gst_items,
    })
}

pub fn list_gst_invoices_internal(
    conn: &Connection,
    invoice_type: Option<String>,
    status: Option<String>,
    search: Option<String>,
) -> Result<Vec<CompleteGstInvoice>, String> {
    let mut query = "SELECT id FROM invoices WHERE 1=1".to_string();
    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(t) = invoice_type
        && !t.is_empty() && t != "ALL" {
            query.push_str(" AND invoice_type = ?");
            params_vec.push(Box::new(t));
        }

    if let Some(st) = status
        && !st.is_empty() && st != "ALL" {
            query.push_str(" AND status = ?");
            params_vec.push(Box::new(st));
        }

    if let Some(s) = search
        && !s.trim().is_empty() {
            query.push_str(" AND (invoice_number LIKE ? ESCAPE '\\' OR party_name LIKE ? ESCAPE '\\')");
            let escaped = s
                .trim()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_");
            let pattern = format!("%{}%", escaped);
            params_vec.push(Box::new(pattern.clone()));
            params_vec.push(Box::new(pattern));
        }

    query.push_str(" ORDER BY invoice_date DESC, created_at DESC LIMIT 10000");

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let slice: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();

    let invoice_ids: Vec<String> = stmt
        .query_map(slice.as_slice(), |r| r.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();

    drop(stmt);

    let mut results = Vec::new();
    for id in invoice_ids {
        if let Ok(item) = get_gst_invoice_internal(conn, &id) {
            results.push(item);
        }
    }

    Ok(results)
}

pub fn get_sundry_debtors_aging_internal(conn: &Connection) -> Result<Vec<PartyCreditAging>, String> {
    let today = Local::now().date_naive();

    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.name, p.phone, p.email, p.current_balance,
                    COALESCE(g.gstin, p.tax_number, ''),
                    COALESCE(g.state_name, 'Maharashtra'),
                    COALESCE(g.credit_limit, 0.0),
                    COALESCE(g.credit_period_days, 30),
                    COALESCE(g.tally_ledger_group, 'Sundry Debtors')
             FROM parties p
             LEFT JOIN gst_parties g ON p.id = g.party_id
             WHERE p.party_type = 'CUSTOMER'
             ORDER BY p.current_balance DESC, p.name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, f64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, f64>(7)?,
                r.get::<_, i32>(8)?,
                r.get::<_, String>(9)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();

    for row in rows.filter_map(Result::ok) {
        let (party_id, party_name, phone, email, current_balance, gstin, state_name, credit_limit, credit_period_days, tally_ledger_group) = row;

        let mut inv_stmt = conn
            .prepare(
                "SELECT invoice_date, due_date, total_amount, paid_amount
                 FROM invoices
                 WHERE party_id = ?1 AND invoice_type = 'SALE' AND status NOT IN ('RETURNED', 'CANCELLED')
                 ORDER BY invoice_date ASC",
            )
            .map_err(|e| e.to_string())?;

        let unpaid = inv_stmt
            .query_map(params![party_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, f64>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut current_30 = 0.0;
        let mut days_60 = 0.0;
        let mut days_90 = 0.0;
        let mut over_90 = 0.0;
        let mut overdue_count = 0;
        let mut pending_bills_count = 0;

        for inv in unpaid.filter_map(Result::ok) {
            let (date_str, due_date_str, total, paid) = inv;
            let due_val = total - paid;
            if due_val <= 0.001 {
                continue;
            }

            pending_bills_count += 1;
            let inv_parsed = parse_flexible_date(&date_str);
            let days_old = if let Some(parsed) = inv_parsed {
                (today - parsed).num_days()
            } else {
                0
            };

            let due_parsed = parse_flexible_date(&due_date_str)
                .or_else(|| inv_parsed.map(|d| d + chrono::Duration::days(credit_period_days.max(0) as i64)))
                .unwrap_or(today);
            if (today - due_parsed).num_days() > 0 {
                overdue_count += 1;
            }

            if days_old <= 30 {
                current_30 += due_val;
            } else if days_old <= 60 {
                days_60 += due_val;
            } else if days_old <= 90 {
                days_90 += due_val;
            } else {
                over_90 += due_val;
            }
        }

        let billed_due = current_30 + days_60 + days_90 + over_90;
        if current_balance > billed_due + 0.005 {
            current_30 += current_balance - billed_due;
        }

        let is_over_limit = credit_limit > 0.0 && current_balance > credit_limit;

        list.push(PartyCreditAging {
            party_id,
            party_name,
            party_type: "CUSTOMER".into(),
            tally_ledger_group,
            phone,
            email,
            gstin,
            state_name,
            total_outstanding: current_balance,
            credit_limit,
            credit_period_days,
            is_over_limit,
            current_30,
            days_60,
            days_90,
            over_90,
            overdue_count,
            pending_bills_count,
        });
    }

    Ok(list)
}

pub fn get_sundry_creditors_aging_internal(conn: &Connection) -> Result<Vec<PartyCreditAging>, String> {
    let today = Local::now().date_naive();

    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.name, p.phone, p.email, p.current_balance,
                    COALESCE(g.gstin, p.tax_number, ''),
                    COALESCE(g.state_name, 'Maharashtra'),
                    COALESCE(g.credit_limit, 0.0),
                    COALESCE(g.credit_period_days, 30),
                    COALESCE(g.tally_ledger_group, 'Sundry Creditors')
             FROM parties p
             LEFT JOIN gst_parties g ON p.id = g.party_id
             WHERE p.party_type = 'VENDOR'
             ORDER BY p.current_balance ASC, p.name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, f64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, f64>(7)?,
                r.get::<_, i32>(8)?,
                r.get::<_, String>(9)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();

    for row in rows.filter_map(Result::ok) {
        let (party_id, party_name, phone, email, current_balance, gstin, state_name, credit_limit, credit_period_days, tally_ledger_group) = row;

        // Vendor payables are negative; positive current_balance is a supplier advance, not payable debt
        let total_payable = if current_balance < 0.0 { current_balance.abs() } else { 0.0 };

        let mut inv_stmt = conn
            .prepare(
                "SELECT invoice_date, due_date, total_amount, paid_amount
                 FROM invoices
                 WHERE party_id = ?1 AND invoice_type = 'PURCHASE' AND status NOT IN ('RETURNED', 'CANCELLED')
                 ORDER BY invoice_date ASC",
            )
            .map_err(|e| e.to_string())?;

        let unpaid = inv_stmt
            .query_map(params![party_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, f64>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut current_30 = 0.0;
        let mut days_60 = 0.0;
        let mut days_90 = 0.0;
        let mut over_90 = 0.0;
        let mut overdue_count = 0;
        let mut pending_bills_count = 0;

        for inv in unpaid.filter_map(Result::ok) {
            let (date_str, due_date_str, total, paid) = inv;
            let due_val = total - paid;
            if due_val <= 0.001 {
                continue;
            }

            pending_bills_count += 1;
            let inv_parsed = parse_flexible_date(&date_str);
            let days_old = if let Some(parsed) = inv_parsed {
                (today - parsed).num_days()
            } else {
                0
            };

            let due_parsed = parse_flexible_date(&due_date_str)
                .or_else(|| inv_parsed.map(|d| d + chrono::Duration::days(credit_period_days.max(0) as i64)))
                .unwrap_or(today);
            if (today - due_parsed).num_days() > 0 {
                overdue_count += 1;
            }

            if days_old <= 30 {
                current_30 += due_val;
            } else if days_old <= 60 {
                days_60 += due_val;
            } else if days_old <= 90 {
                days_90 += due_val;
            } else {
                over_90 += due_val;
            }
        }

        let billed_due = current_30 + days_60 + days_90 + over_90;
        if total_payable > billed_due + 0.005 {
            current_30 += total_payable - billed_due;
        }

        list.push(PartyCreditAging {
            party_id,
            party_name,
            party_type: "VENDOR".into(),
            tally_ledger_group,
            phone,
            email,
            gstin,
            state_name,
            total_outstanding: total_payable,
            credit_limit,
            credit_period_days,
            is_over_limit: false,
            current_30,
            days_60,
            days_90,
            over_90,
            overdue_count,
            pending_bills_count,
        });
    }

    Ok(list)
}

pub fn get_party_pending_bills_internal(conn: &Connection, party_id: &str) -> Result<Vec<PendingBill>, String> {
    let today = Local::now().date_naive();

    let party_type: String = conn
        .query_row(
            "SELECT party_type FROM parties WHERE id = ?1",
            params![party_id],
            |r| r.get(0),
        )
        .unwrap_or_default();

    let expected_inv_type: Option<&str> = match party_type.as_str() {
        "VENDOR" => Some("PURCHASE"),
        "CUSTOMER" => Some("SALE"),
        _ => None,
    };

    let sql = if expected_inv_type.is_some() {
        "SELECT i.id, i.invoice_number, i.invoice_type, i.party_id, i.party_name,
                i.invoice_date, i.due_date, i.total_amount, i.paid_amount, i.status,
                COALESCE(g.bill_reference_type, 'New Ref')
         FROM invoices i
         LEFT JOIN gst_invoices g ON i.id = g.invoice_id
         WHERE i.party_id = ?1
           AND i.invoice_type = ?2
           AND i.status NOT IN ('RETURNED', 'CANCELLED')
           AND (i.total_amount - i.paid_amount) >= 0.005
         ORDER BY i.invoice_date ASC, i.created_at ASC"
    } else {
        "SELECT i.id, i.invoice_number, i.invoice_type, i.party_id, i.party_name,
                i.invoice_date, i.due_date, i.total_amount, i.paid_amount, i.status,
                COALESCE(g.bill_reference_type, 'New Ref')
         FROM invoices i
         LEFT JOIN gst_invoices g ON i.id = g.invoice_id
         WHERE i.party_id = ?1
           AND i.invoice_type IN ('SALE', 'PURCHASE')
           AND i.status NOT IN ('RETURNED', 'CANCELLED')
           AND (i.total_amount - i.paid_amount) >= 0.005
         ORDER BY i.invoice_date ASC, i.created_at ASC"
    };

    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<PendingBill> {
        let inv_id: String = r.get(0)?;
        let inv_num: String = r.get(1)?;
        let inv_type: String = r.get(2)?;
        let p_id: String = r.get(3)?;
        let p_name: String = r.get(4)?;
        let inv_date: String = r.get(5)?;
        let due_date: String = r.get(6)?;
        let total: f64 = r.get(7)?;
        let paid: f64 = r.get(8)?;
        let status: String = r.get(9)?;
        let bill_ref: String = r.get(10)?;

        let balance_due = total - paid;
        let due_parsed = parse_flexible_date(&due_date)
            .or_else(|| parse_flexible_date(&inv_date))
            .unwrap_or(today);

        let overdue_days = (today - due_parsed).num_days();

        Ok(PendingBill {
            invoice_id: inv_id,
            invoice_number: inv_num,
            invoice_type: inv_type,
            party_id: p_id,
            party_name: p_name,
            invoice_date: inv_date,
            due_date,
            total_amount: total,
            paid_amount: paid,
            balance_due,
            overdue_days,
            status,
            bill_ref,
        })
    };

    let bills: Vec<PendingBill> = if let Some(inv_t) = expected_inv_type {
        stmt.query_map(params![party_id, inv_t], map_row)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect()
    } else {
        stmt.query_map(params![party_id], map_row)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect()
    };

    Ok(bills)
}

fn invoice_payment_status(paid: i64, total: i64) -> &'static str {
    if paid >= total { "PAID" } else if paid > 0 { "PARTIAL" } else { "UNPAID" }
}

fn save_bill_allocation(
    conn: &Connection,
    payment_id: &str,
    payload: &BillSettlementPayload,
    invoice_id: &str,
    total_paisa: i64,
    paid_paisa: i64,
    requested_paisa: i64,
) -> Result<i64, String> {
    let applied = requested_paisa.min((total_paisa - paid_paisa).max(0));
    if applied == 0 {
        return Ok(0);
    }
    let new_paid = paid_paisa + applied;
    conn.execute(
        "INSERT INTO bill_settlements (id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![Uuid::new_v4().to_string(), payment_id, invoice_id, payload.party_id, applied as f64 / 100.0,
                payload.payment_date, format!("Settled against {}", payload.reference)],
    ).map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE invoices SET paid_amount = ?1, status = ?2 WHERE id = ?3",
        params![new_paid as f64 / 100.0, invoice_payment_status(new_paid, total_paisa), invoice_id],
    ).map_err(|e| e.to_string())?;
    Ok(applied)
}

pub fn settle_bill_by_bill_internal(
    conn: &mut Connection,
    payload: BillSettlementPayload,
) -> Result<bool, String> {
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    settle_in_transaction(&tx, &payload)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

pub(crate) fn settle_in_transaction(tx: &Connection, payload: &BillSettlementPayload) -> Result<(), String> {
    settle_allocations(tx, payload, true)
}

// Ledger checkout already computed every invoice allocation. Any remainder
// pays an opening balance, and must not be swept onto another invoice.
pub(crate) fn settle_explicit_allocations(tx: &Connection, payload: &BillSettlementPayload) -> Result<(), String> {
    settle_allocations(tx, payload, false)
}

fn settle_allocations(tx: &Connection, payload: &BillSettlementPayload, sweep: bool) -> Result<(), String> {
    let to_paisa = |amount: f64| (amount * 100.0).round() as i64;
    let payment_paisa = to_paisa(payload.total_amount);
    if !payload.total_amount.is_finite() || payment_paisa <= 0 {
        return Err("Settlement total amount must be at least ?0.01".into());
    }
    crate::commands::validate_explicit_payment_split(&payload.payment_method, payload.total_amount)?;
    let target_type = match payload.payment_type.as_str() {
        "IN" => "SALE",
        "OUT" => "PURCHASE",
        _ => return Err("Select a valid settlement payment type".into()),
    };
    let mut allocated_paisa = 0_i64;
    for allocation in &payload.allocations {
        if !allocation.amount.is_finite() || allocation.amount < 0.0 {
            return Err("Bill allocation amounts must be zero or greater".into());
        }
        allocated_paisa = allocated_paisa.saturating_add(to_paisa(allocation.amount));
    }
    if allocated_paisa > payment_paisa {
        return Err("Total allocated amount cannot exceed the settlement payment amount".into());
    }
    let amount = payment_paisa as f64 / 100.0;
    let (cash_part, bank_part) = parse_payment_liquidity(&payload.payment_method, amount);
    if to_paisa(cash_part + bank_part) != payment_paisa {
        return Err("Settlement tender must cover the payment amount".into());
    }

    let party_exists: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM parties WHERE id = ?1)",
        [&payload.party_id], |r| r.get(0),
    ).map_err(|e| e.to_string())?;
    if !party_exists {
        return Err(format!("Party with ID {} does not exist", payload.party_id));
    }
    let bank_id = if bank_part > 0.0 {
        payload.bank_account_id.as_deref().map(str::trim).filter(|id| !id.is_empty())
            .map(str::to_string).unwrap_or_else(|| crate::commands::ensure_primary_bank_account(tx))
    } else {
        String::new()
    };
    let payment_id = Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO payments (id, invoice_id, party_id, party_name, amount, payment_type,
            payment_method, payment_date, reference, notes, bank_account_id)
         VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![payment_id, payload.party_id, payload.party_name, amount, payload.payment_type,
                payload.payment_method, payload.payment_date, payload.reference, payload.notes, bank_id],
    ).map_err(|e| e.to_string())?;

    let mut remaining_paisa = payment_paisa;
    for allocation in &payload.allocations {
        let requested = to_paisa(allocation.amount);
        if requested == 0 {
            continue;
        }
        let (total, paid): (f64, f64) = tx.query_row(
            "SELECT total_amount, paid_amount FROM invoices
             WHERE id = ?1 AND party_id = ?2 AND invoice_type = ?3
               AND status NOT IN ('RETURNED', 'CANCELLED')",
            params![allocation.invoice_id, payload.party_id, target_type],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ).map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => format!("Invoice {} cannot be settled by this payment", allocation.invoice_id),
            _ => e.to_string(),
        })?;
        remaining_paisa -= save_bill_allocation(
            tx, &payment_id, payload, &allocation.invoice_id, to_paisa(total), to_paisa(paid), requested,
        )?;
    }
    if sweep && remaining_paisa > 0 {
        let open_bills = {
            let mut stmt = tx.prepare(
                "SELECT id, total_amount, paid_amount FROM invoices
                 WHERE party_id = ?1 AND invoice_type = ?2
                   AND status NOT IN ('RETURNED', 'CANCELLED')
                   AND (total_amount - paid_amount) >= 0.005
                 ORDER BY invoice_date, created_at, rowid",
            ).map_err(|e| e.to_string())?;
            let rows = stmt.query_map(params![payload.party_id, target_type], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?))
            }).map_err(|e| e.to_string())?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
        };
        for (invoice_id, total, paid) in open_bills {
            if remaining_paisa == 0 {
                break;
            }
            remaining_paisa -= save_bill_allocation(
                tx, &payment_id, payload, &invoice_id, to_paisa(total), to_paisa(paid), remaining_paisa,
            )?;
        }
    }

    let direction = if payload.payment_type == "IN" { 1.0 } else { -1.0 };
    if bank_part > 0.0 {
        let updated = tx.execute(
            "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
            params![direction * bank_part, bank_id],
        ).map_err(|e| e.to_string())?;
        if updated != 1 {
            return Err("Selected bank account does not exist".into());
        }
    }
    tx.execute(
        "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
        params![direction * amount, payload.party_id],
    ).map_err(|e| e.to_string())?;
    DatabaseManager::log_audit(
        tx, "SETTLE_BILLS", "PARTY", &payload.party_id,
        &format!("Settled bills for {} with amount ?{amount:.2} ({})", payload.party_name, payload.payment_type),
    ).map_err(|e| e.to_string())?;
    Ok(())
}

fn state_name_from_gst_code(code: &str) -> &'static str {
    match code {
        "01" => "Jammu and Kashmir",
        "02" => "Himachal Pradesh",
        "03" => "Punjab",
        "04" => "Chandigarh",
        "05" => "Uttarakhand",
        "06" => "Haryana",
        "07" => "Delhi",
        "08" => "Rajasthan",
        "09" => "Uttar Pradesh",
        "10" => "Bihar",
        "11" => "Sikkim",
        "12" => "Arunachal Pradesh",
        "13" => "Nagaland",
        "14" => "Manipur",
        "15" => "Mizoram",
        "16" => "Tripura",
        "17" => "Meghalaya",
        "18" => "Assam",
        "19" => "West Bengal",
        "20" => "Jharkhand",
        "21" => "Odisha",
        "22" => "Chhattisgarh",
        "23" => "Madhya Pradesh",
        "24" => "Gujarat",
        // Code "25" (Daman and Diu) merged into "26" effective Jan 26, 2020; retained for legacy GSTINs
        "25" => "Dadra and Nagar Haveli and Daman and Diu (Legacy Daman and Diu)",
        "26" => "Dadra and Nagar Haveli and Daman and Diu",
        "27" => "Maharashtra",
        "28" => "Andhra Pradesh",
        "29" => "Karnataka",
        "30" => "Goa",
        "31" => "Lakshadweep",
        "32" => "Kerala",
        "33" => "Tamil Nadu",
        "34" => "Puducherry",
        "35" => "Andaman and Nicobar Islands",
        "36" => "Telangana",
        "37" => "Andhra Pradesh",
        "38" => "Ladakh",
        "96" => "Foreign Country",
        "97" => "Other Territory",
        _ => "",
    }
}

pub fn get_gstr1_report_internal(
    conn: &Connection,
    start_date: &str,
    end_date: &str,
) -> Result<Gstr1ReportData, String> {
    let (my_gstin, legal_name, state_code, state_name): (String, String, String, String) = conn
        .query_row(
            "SELECT gstin, legal_name, state_code, state_name FROM gst_settings WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap_or_default();

    let default_pos = format!("{}-{}", state_code.trim(), state_name.trim());
    let tax_mode: String = conn
        .query_row("SELECT COALESCE(tax_mode, 'EXCLUSIVE') FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "EXCLUSIVE".into());
    let is_tax_inclusive = tax_mode.eq_ignore_ascii_case("INCLUSIVE");

    let (range_start, range_end_excl) = normalize_date_range(start_date, end_date);
    let fp = if let Some(parsed) = parse_flexible_date(&range_start) {
        parsed.format("%m%Y").to_string()
    } else {
        "042026".to_string()
    };

    let mut stmt = conn
        .prepare(
            "SELECT i.id, i.invoice_number, i.invoice_type, i.invoice_date, i.total_amount,
                    i.subtotal, i.discount_amount, i.tax_amount, i.party_name,
                    CASE WHEN g.invoice_id IS NOT NULL THEN 1 ELSE 0 END AS has_gst_row,
                    CASE WHEN g.invoice_id IS NOT NULL THEN TRIM(COALESCE(g.customer_gstin, ''))
                         ELSE COALESCE(NULLIF(TRIM(gp.gstin), ''), TRIM(p.tax_number), '')
                    END,
                    COALESCE(g.place_of_supply, ''),
                    COALESCE(gp.state_code, ''),
                    COALESCE(gp.state_name, ''),
                    COALESCE(g.is_interstate, 0),
                    COALESCE(g.is_reverse_charge, 0),
                    COALESCE(g.cgst_amount, 0.0),
                    COALESCE(g.sgst_amount, 0.0),
                    COALESCE(g.igst_amount, 0.0),
                    COALESCE(g.cess_amount, 0.0),
                    COALESCE(source.invoice_date, i.invoice_date),
                    COALESCE(source.total_amount, i.total_amount),
                    COALESCE(i.tax_mode, ''),
                    COALESCE(gp.gst_type, ''),
                    UPPER(COALESCE(i.tax_preset, ''))
             FROM invoices i
             LEFT JOIN invoices source ON i.return_of_invoice_id = source.id
             LEFT JOIN gst_invoices g ON i.id = g.invoice_id
             LEFT JOIN parties p ON i.party_id = p.id
             LEFT JOIN gst_parties gp ON i.party_id = gp.party_id
             WHERE i.invoice_type IN ('SALE', 'RETURN')
               AND i.status != 'CANCELLED'
               AND (i.status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = i.id))
               AND i.invoice_date >= ?1 AND i.invoice_date < ?2
             ORDER BY i.invoice_date ASC, i.invoice_number ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![range_start, range_end_excl], |r| {
            let has_gst_row = r.get::<_, i32>(9)? == 1;
            let eff_gstin: String = r.get(10)?;
            let raw_pos: String = r.get(11)?;
            let gp_sc: String = r.get(12)?;
            let gp_sn: String = r.get(13)?;
            let g_interstate = r.get::<_, i32>(14)? == 1;
            let is_reverse_charge = r.get::<_, i32>(15)? == 1;
            let i_tax: f64 = r.get(7)?;
            let (place_of_supply, is_interstate, cgst, sgst, igst, cess) = if has_gst_row {
                let pos = if raw_pos.trim().is_empty() {
                    default_pos.clone()
                } else {
                    raw_pos
                };
                (pos, g_interstate, r.get(16)?, r.get(17)?, r.get(18)?, r.get(19)?)
            } else {
                let pos_sc = party_supply_state(&gp_sc, &eff_gstin, &state_code);
                let pos_sn = if !gp_sn.trim().is_empty() {
                    gp_sn.trim().to_string()
                } else if pos_sc == state_code.trim() {
                    state_name.trim().to_string()
                } else {
                    state_name_from_gst_code(pos_sc).to_string()
                };
                let pos = if pos_sn.is_empty() {
                    if pos_sc.is_empty() { default_pos.clone() } else { pos_sc.to_string() }
                } else {
                    format!("{}-{}", pos_sc, pos_sn)
                };
                let inter = !pos_sc.is_empty() && !state_code.trim().is_empty() && pos_sc != state_code.trim();
                let (c, s, i) = split_core_gst_tax(i_tax, inter);
                (pos, inter, c, s, i, 0.0)
            };

            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, f64>(4)?,
                r.get::<_, f64>(5)?,
                r.get::<_, f64>(6)?,
                r.get::<_, String>(8)?,
                eff_gstin,
                place_of_supply,
                is_interstate,
                is_reverse_charge,
                cgst,
                sgst,
                igst,
                cess,
                r.get::<_, String>(20)?,
                r.get::<_, f64>(21)?,
                r.get::<_, String>(22)?,
                r.get::<_, String>(23)?,
                r.get::<_, String>(24)?,
                i_tax,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut b2b = Vec::new();
    let mut b2cl = Vec::new();
    let mut exports = Vec::new();
    type B2csAmounts = (f64, f64, f64, f64, f64);
    let mut b2cs_map: std::collections::HashMap<(String, i64), B2csAmounts> =
        std::collections::HashMap::new();

    let mut total_turnover = 0.0;
    let mut total_taxable = 0.0;
    let mut nil_exempt_intrab2b = 0.0;
    let mut nil_exempt_interb2b = 0.0;
    let mut nil_exempt_intrab2c = 0.0;
    let mut nil_exempt_interb2c = 0.0;
    let mut ngsup_intrab2b = 0.0;
    let mut ngsup_interb2b = 0.0;
    let mut ngsup_intrab2c = 0.0;
    let mut ngsup_interb2c = 0.0;
    let mut total_igst = 0.0;
    let mut total_cgst = 0.0;
    let mut total_sgst = 0.0;
    let mut total_cess = 0.0;

    let mut report_lines = OutwardReportLines::new(conn).map_err(|e| e.to_string())?;
    let mut hsn = std::collections::BTreeMap::<(String, String, i64, String), Gstr1HsnSummary>::new();

    for row in rows {
        let (
            inv_id,
            inv_number,
            inv_type,
            inv_date,
            total_amt,
            subtotal,
            discount,
            party_name,
            cust_gstin,
            place_of_supply,
            is_interstate,
            is_reverse_charge,
            cgst,
            sgst,
            igst,
            cess,
            source_date,
            source_total,
            inv_tax_mode,
            party_gst_type,
            inv_tax_preset,
            raw_tax_amount,
        ) = row.map_err(|e| e.to_string())?;
        let row_inclusive = if inv_tax_mode.trim().is_empty() {
            is_tax_inclusive
        } else {
            inv_tax_mode.eq_ignore_ascii_case("INCLUSIVE")
        };

        let sign = if inv_type == "RETURN" { -1.0 } else { 1.0 };
        let taxable = (subtotal - discount).max(0.0);
        let has_valid_gstin = validate_gstin(&cust_gstin);
        let is_sez_party = party_gst_type.eq_ignore_ascii_case("SEZ");
        let is_overseas_export = party_gst_type.eq_ignore_ascii_case("OVERSEAS")
            || (place_of_supply.starts_with("96") && !is_sez_party)
            || (is_sez_party && !has_valid_gstin);
        let is_non_gst = inv_tax_preset == "NO_TAX" && raw_tax_amount.abs() <= 0.001;

        total_turnover += sign * total_amt;
        if !is_non_gst {
            total_taxable += sign * taxable;
        }
        if !is_reverse_charge && !is_non_gst {
            total_igst += sign * igst;
            if !is_overseas_export {
                total_cgst += sign * cgst;
                total_sgst += sign * sgst;
            }
            total_cess += sign * cess;
        }

        let supply_type = if is_overseas_export {
            "EXP".to_string()
        } else if has_valid_gstin {
            "B2B".to_string()
        } else {
            "B2C".to_string()
        };
        let lines = report_lines
            .for_invoice_with_mode(&inv_id, subtotal, taxable, (igst, cgst, sgst, cess), row_inclusive)
            .map_err(|e| e.to_string())?;
        for line in &lines {
            let eff_rate = if is_non_gst { 0.0 } else { line.tax_rate };
            let rate_bps = (eff_rate * 100.0).round() as i64;
            let uqc_norm = normalize_gstn_uqc(&line.uqc, &line.hsn_code);
            let is_na_uqc = uqc_norm == "NA";
            let entry = hsn.entry((line.hsn_code.clone(), uqc_norm.clone(), rate_bps, supply_type.clone()))
                .or_insert_with(|| Gstr1HsnSummary {
                    hsn_code: line.hsn_code.clone(),
                    description: line.description.clone(),
                    uqc: uqc_norm,
                    tax_rate: eff_rate,
                    total_quantity: 0.0,
                    total_value: 0.0,
                    taxable_value: 0.0,
                    igst_amount: 0.0,
                    cgst_amount: 0.0,
                    sgst_amount: 0.0,
                    cess_amount: 0.0,
                    supply_type: supply_type.clone(),
                });
            if entry.description.trim().is_empty() && !line.description.trim().is_empty() {
                entry.description.clone_from(&line.description);
            }
            if !is_na_uqc {
                entry.total_quantity += sign * line.total_quantity;
            }
            entry.total_value += sign * line.total_value;
            entry.taxable_value += sign * line.taxable_value;
            if !is_non_gst {
                entry.igst_amount += sign * line.igst_amount;
                if !is_overseas_export {
                    entry.cgst_amount += sign * line.cgst_amount;
                    entry.sgst_amount += sign * line.sgst_amount;
                }
                entry.cess_amount += sign * line.cess_amount;
            }
        }

        if is_non_gst {
            match (has_valid_gstin, is_interstate) {
                (true, false) => ngsup_intrab2b += sign * taxable,
                (true, true) => ngsup_interb2b += sign * taxable,
                (false, false) => ngsup_intrab2c += sign * taxable,
                (false, true) => ngsup_interb2c += sign * taxable,
            }
            continue;
        }

        let mut by_rate: std::collections::BTreeMap<i64, Gstr1RateItem> = std::collections::BTreeMap::new();
        for line in &lines {
            let rate_key = (line.tax_rate * 100.0).round() as i64;
            let bucket = by_rate.entry(rate_key).or_insert_with(|| Gstr1RateItem {
                tax_rate: line.tax_rate, taxable_value: 0.0, igst_amount: 0.0,
                cgst_amount: 0.0, sgst_amount: 0.0, cess_amount: 0.0,
            });
            bucket.taxable_value += sign * line.taxable_value;
            bucket.igst_amount += sign * line.igst_amount;
            if !is_overseas_export {
                bucket.cgst_amount += sign * line.cgst_amount;
                bucket.sgst_amount += sign * line.sgst_amount;
            }
            bucket.cess_amount += sign * line.cess_amount;
        }
        if by_rate.is_empty() {
            let raw_rate = if taxable > 0.0 { (igst + if is_overseas_export { 0.0 } else { cgst + sgst }) * 100.0 / taxable } else { 0.0 };
            let rate = snap_gst_rate(raw_rate);
            by_rate.insert((rate * 100.0).round() as i64, Gstr1RateItem {
                tax_rate: rate,
                taxable_value: sign * taxable,
                igst_amount: sign * igst,
                cgst_amount: if is_overseas_export { 0.0 } else { sign * cgst },
                sgst_amount: if is_overseas_export { 0.0 } else { sign * sgst },
                cess_amount: sign * cess,
            });
        }
        let rate_items: Vec<Gstr1RateItem> = by_rate.into_values().collect();

        if is_overseas_export {
            exports.push(Gstr1B2bInvoice {
                customer_gstin: cust_gstin.trim().to_string(),
                customer_name: party_name,
                invoice_number: inv_number,
                invoice_date: inv_date,
                invoice_value: sign * total_amt,
                place_of_supply,
                reverse_charge: "N".into(),
                invoice_type: if igst > 0.001 { "WPAY".into() } else { "WOPAY".into() },
                taxable_value: sign * taxable,
                igst_amount: sign * igst,
                cgst_amount: 0.0,
                sgst_amount: 0.0,
                cess_amount: sign * cess,
                rate_items,
            });
        } else if has_valid_gstin {
            // Non-SEZ B2B 0%-rated nil/exempt lines belong in Table 8 (INTRAB2B/INTERB2B),
            // not Table 4 B2B. SEZ 0% (SEWOP) stays in Table 4 as zero-rated supply.
            let mut b2b_rate_items = Vec::new();
            let mut b2b_taxable = 0.0;
            let mut b2b_igst = 0.0;
            let mut b2b_cgst = 0.0;
            let mut b2b_sgst = 0.0;
            let mut b2b_cess = 0.0;
            if is_sez_party {
                b2b_taxable = sign * taxable;
                b2b_igst = sign * igst;
                b2b_cgst = sign * cgst;
                b2b_sgst = sign * sgst;
                b2b_cess = sign * cess;
                b2b_rate_items = rate_items;
            } else {
                for ri in rate_items {
                    let ri_tax = ri.igst_amount.abs() + ri.cgst_amount.abs() + ri.sgst_amount.abs() + ri.cess_amount.abs();
                    if ri.tax_rate <= 0.001 && ri_tax <= 0.001 {
                        if is_interstate {
                            nil_exempt_interb2b += ri.taxable_value;
                        } else {
                            nil_exempt_intrab2b += ri.taxable_value;
                        }
                    } else {
                        b2b_taxable += ri.taxable_value;
                        b2b_igst += ri.igst_amount;
                        b2b_cgst += ri.cgst_amount;
                        b2b_sgst += ri.sgst_amount;
                        b2b_cess += ri.cess_amount;
                        b2b_rate_items.push(ri);
                    }
                }
            }
            if !b2b_rate_items.is_empty() {
                let b2b_inv_type = if is_sez_party {
                    if inv_type == "RETURN" {
                        if igst > 0.001 { "Credit Note (SEWP)" } else { "Credit Note (SEWOP)" }
                    } else if igst > 0.001 {
                        "SEWP"
                    } else {
                        "SEWOP"
                    }
                } else if inv_type == "RETURN" {
                    "Credit Note"
                } else {
                    "Regular"
                };
                b2b.push(Gstr1B2bInvoice {
                    customer_gstin: cust_gstin.trim().to_string(),
                    customer_name: party_name,
                    invoice_number: inv_number,
                    invoice_date: inv_date,
                    invoice_value: sign * total_amt,
                    place_of_supply,
                    reverse_charge: if is_reverse_charge { "Y".into() } else { "N".into() },
                    invoice_type: b2b_inv_type.into(),
                    taxable_value: b2b_taxable,
                    igst_amount: b2b_igst,
                    cgst_amount: b2b_cgst,
                    sgst_amount: b2b_sgst,
                    cess_amount: b2b_cess,
                    rate_items: b2b_rate_items,
                });
            }
        } else if is_interstate && source_total > b2cl_threshold(&source_date) {
            b2cl.push(Gstr1B2bInvoice {
                customer_gstin: "".into(),
                customer_name: party_name,
                invoice_number: inv_number,
                invoice_date: inv_date,
                invoice_value: sign * total_amt,
                place_of_supply,
                reverse_charge: "N".into(),
                invoice_type: if inv_type == "RETURN" { "Credit Note".into() } else { "Regular".into() },
                taxable_value: sign * taxable,
                igst_amount: sign * igst,
                cgst_amount: sign * cgst,
                sgst_amount: sign * sgst,
                cess_amount: sign * cess,
                rate_items,
            });
        } else if lines.is_empty() {
            if igst + cgst + sgst + cess <= 0.001 {
                if is_interstate {
                    nil_exempt_interb2c += sign * taxable;
                } else {
                    nil_exempt_intrab2c += sign * taxable;
                }
            } else {
                let raw_rate = if taxable > 0.0 { (igst + cgst + sgst) * 100.0 / taxable } else { 0.0 };
                let rate = snap_gst_rate(raw_rate);
                let rate_bps = (rate.max(0.0) * 100.0).round() as i64;
                let entry = b2cs_map.entry((place_of_supply, rate_bps)).or_default();
                entry.0 += sign * taxable;
                entry.1 += sign * igst;
                entry.2 += sign * cgst;
                entry.3 += sign * sgst;
                entry.4 += sign * cess;
            }
        } else {
            for line in lines {
                let line_tax = line.igst_amount + line.cgst_amount + line.sgst_amount + line.cess_amount;
                if line.tax_rate <= 0.001 && line_tax <= 0.001 {
                    if is_interstate {
                        nil_exempt_interb2c += sign * line.taxable_value;
                    } else {
                        nil_exempt_intrab2c += sign * line.taxable_value;
                    }
                } else {
                    let rate_bps = (line.tax_rate.max(0.0) * 100.0).round() as i64;
                    let entry = b2cs_map.entry((place_of_supply.clone(), rate_bps)).or_default();
                    entry.0 += sign * line.taxable_value;
                    entry.1 += sign * line.igst_amount;
                    entry.2 += sign * line.cgst_amount;
                    entry.3 += sign * line.sgst_amount;
                    entry.4 += sign * line.cess_amount;
                }
            }
        }
    }

    let mut b2cs: Vec<Gstr1B2csSummary> = b2cs_map
        .into_iter()
        .map(|((pos, rate_bps), (taxable, igst, cgst, sgst, cess))| Gstr1B2csSummary {
            place_of_supply: pos,
            tax_rate: (rate_bps as f64) / 100.0,
            taxable_value: taxable,
            igst_amount: igst,
            cgst_amount: cgst,
            sgst_amount: sgst,
            cess_amount: cess,
        })
        .collect();
    b2cs.sort_by(|a, b| {
        a.place_of_supply
            .cmp(&b.place_of_supply)
            .then_with(|| a.tax_rate.partial_cmp(&b.tax_rate).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut hsn_summary: Vec<_> = hsn.into_values().collect();
    hsn_summary.sort_by(|a, b| {
        a.supply_type
            .cmp(&b.supply_type)
            .then_with(|| a.hsn_code.cmp(&b.hsn_code))
            .then_with(|| a.tax_rate.total_cmp(&b.tax_rate))
    });

    let mut doc_summary = Vec::new();
    let push_doc_series = |out: &mut Vec<Gstr1DocSummary>,
                           doc_num: u32,
                           base_label: &str,
                           rows: Vec<(String, bool)>| {
        let mut series_map: std::collections::BTreeMap<String, (String, String, usize, usize)> =
            std::collections::BTreeMap::new();
        for (serial, is_canc) in rows {
            let (prefix, _, _) = doc_serial_sort_key(&serial);
            let entry = series_map
                .entry(prefix.to_string())
                .or_insert_with(|| (serial.clone(), serial.clone(), 0, 0));
            if doc_serial_sort_key(&serial).1 < doc_serial_sort_key(&entry.0).1
                || (doc_serial_sort_key(&serial).1 == doc_serial_sort_key(&entry.0).1
                    && serial < entry.0)
            {
                entry.0 = serial.clone();
            }
            if doc_serial_sort_key(&serial).1 > doc_serial_sort_key(&entry.1).1
                || (doc_serial_sort_key(&serial).1 == doc_serial_sort_key(&entry.1).1
                    && serial > entry.1)
            {
                entry.1 = serial.clone();
            }
            entry.2 += 1;
            if is_canc {
                entry.3 += 1;
            }
        }
        let multi_series = series_map.len() > 1;
        for (prefix, (from_s, to_s, tot, canc)) in series_map {
            if tot == 0 {
                continue;
            }
            let label = if multi_series && !prefix.is_empty() {
                format!("{} ({})", base_label, prefix)
            } else {
                base_label.to_string()
            };
            out.push(Gstr1DocSummary {
                doc_num,
                doc_type: label,
                from_serial: from_s,
                to_serial: to_s,
                total_count: tot,
                cancelled_count: canc,
                net_count: tot.saturating_sub(canc),
            });
        }
    };

    {
        let mut doc_stmt = conn
            .prepare(
                "SELECT i.invoice_number,
                        CASE WHEN i.status = 'CANCELLED' OR (i.status = 'RETURNED' AND NOT EXISTS (
                            SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = i.id
                        )) THEN 1 ELSE 0 END AS is_cancelled
                 FROM invoices i
                 WHERE i.invoice_type = 'SALE' AND i.invoice_date >= ?1 AND i.invoice_date < ?2
                 ORDER BY i.invoice_number ASC",
            )
            .map_err(|e| e.to_string())?;
        let doc_rows: Vec<(String, bool)> = doc_stmt
            .query_map(params![range_start, range_end_excl], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)? == 1))
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        push_doc_series(&mut doc_summary, 1, "Invoices for Outward Supply", doc_rows);
    }

    // Outward Debit Notes (doc_num: 4) — kept strictly separate from purchase returns
    {
        let mut odn_stmt = conn
            .prepare(
                "SELECT invoice_number,
                        CASE WHEN status = 'CANCELLED' THEN 1 ELSE 0 END
                 FROM invoices
                 WHERE invoice_type = 'DEBIT_NOTE' AND invoice_date >= ?1 AND invoice_date < ?2",
            )
            .map_err(|e| e.to_string())?;
        let odn_rows: Vec<(String, bool)> = odn_stmt
            .query_map(params![range_start, range_end_excl], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)? == 1))
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        push_doc_series(&mut doc_summary, 4, "Debit Note", odn_rows);
    }

    // Credit Notes (doc_num: 5) — only count status = 'CANCELLED' (not 'RETURNED')
    {
        let mut cn_stmt = conn
            .prepare(
                "SELECT invoice_number,
                        CASE WHEN status = 'CANCELLED' THEN 1 ELSE 0 END
                 FROM invoices
                 WHERE invoice_type = 'RETURN' AND invoice_date >= ?1 AND invoice_date < ?2",
            )
            .map_err(|e| e.to_string())?;
        let cn_rows: Vec<(String, bool)> = cn_stmt
            .query_map(params![range_start, range_end_excl], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)? == 1))
            })
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        push_doc_series(&mut doc_summary, 5, "Credit Note", cn_rows);
    }

    // Inward Purchase Returns (separated from outward Table 13 doc_num: 4 Debit Notes)
    {
        let mut pr_stmt = conn
            .prepare(
                "SELECT return_number FROM purchase_returns
                 WHERE return_date >= ?1 AND return_date < ?2",
            )
            .map_err(|e| e.to_string())?;
        let pr_rows: Vec<(String, bool)> = pr_stmt
            .query_map(params![range_start, range_end_excl], |r| Ok((r.get::<_, String>(0)?, false)))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        push_doc_series(&mut doc_summary, 0, "Purchase Return (Debit Note)", pr_rows);
    }

    let (prev_fy_turnover, cur_fy_turnover) = if let Some((ps, pe, cs, ce)) = indian_fy_bounds(&range_start) {
        let sum_turn = |s: &str, e: &str| -> f64 {
            let (ns, ne_excl) = normalize_date_range(s, e);
            conn.query_row(
                "SELECT COALESCE(SUM(CASE WHEN invoice_type = 'RETURN' THEN -total_amount ELSE total_amount END), 0.0)
                 FROM invoices
                 WHERE invoice_type IN ('SALE', 'RETURN')
                   AND status != 'CANCELLED'
                   AND (status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = invoices.id))
                   AND invoice_date >= ?1 AND invoice_date < ?2",
                params![ns, ne_excl],
                |r| r.get(0),
            )
            .unwrap_or(0.0_f64)
            .max(0.0)
        };
        (sum_turn(&ps, &pe), sum_turn(&cs, &ce))
    } else {
        (0.0, total_turnover.max(0.0))
    };

    let nil_exempt_intrab2b = nil_exempt_intrab2b.max(0.0);
    let nil_exempt_interb2b = nil_exempt_interb2b.max(0.0);
    let nil_exempt_intrab2c = nil_exempt_intrab2c.max(0.0);
    let nil_exempt_interb2c = nil_exempt_interb2c.max(0.0);
    let nil_exempt_intra = nil_exempt_intrab2b + nil_exempt_intrab2c;
    let nil_exempt_inter = nil_exempt_interb2b + nil_exempt_interb2c;

    Ok(Gstr1ReportData {
        gstin: my_gstin,
        legal_name,
        fp,
        start_date: start_date.to_string(),
        end_date: end_date.to_string(),
        total_turnover,
        total_taxable,
        total_igst,
        total_cgst,
        total_sgst,
        total_cess,
        b2b,
        b2cl,
        b2cs,
        hsn_summary,
        doc_summary,
        nil_exempt_intra,
        nil_exempt_inter,
        nil_exempt_intrab2b,
        nil_exempt_interb2b,
        nil_exempt_intrab2c,
        nil_exempt_interb2c,
        ngsup_intrab2b: ngsup_intrab2b.max(0.0),
        ngsup_interb2b: ngsup_interb2b.max(0.0),
        ngsup_intrab2c: ngsup_intrab2c.max(0.0),
        ngsup_interb2c: ngsup_interb2c.max(0.0),
        exports,
        prev_fy_turnover,
        cur_fy_turnover,
    })
}

pub fn get_gstr3b_report_internal(
    conn: &Connection,
    start_date: &str,
    end_date: &str,
) -> Result<Gstr3bReportData, String> {
    let (my_gstin, legal_name, my_state_code, gst_composition): (String, String, String, bool) = conn
        .query_row(
            "SELECT gstin, legal_name, state_code, COALESCE(gst_composition, 0) FROM gst_settings WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i32>(3)? == 1)),
        )
        .unwrap_or_default();

    let tax_mode: String = conn
        .query_row("SELECT COALESCE(tax_mode, 'EXCLUSIVE') FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "EXCLUSIVE".into());
    let is_tax_inclusive = tax_mode.eq_ignore_ascii_case("INCLUSIVE");

    let (range_start, range_end_excl) = normalize_date_range(start_date, end_date);
    let fp = if let Some(parsed) = parse_flexible_date(&range_start) {
        parsed.format("%m%Y").to_string()
    } else {
        "042026".to_string()
    };

    let mut outward_taxable = 0.0_f64;
    let mut outward_igst = 0.0_f64;
    let mut outward_cgst = 0.0_f64;
    let mut outward_sgst = 0.0_f64;
    let mut outward_cess = 0.0_f64;
    let mut zero_rated_taxable = 0.0_f64;
    let mut zero_rated_igst = 0.0_f64;
    let mut zero_rated_cess = 0.0_f64;
    let mut nil_exempt_taxable = 0.0_f64;
    let mut non_gst_taxable = 0.0_f64;
    let mut table32_unreg_map: std::collections::BTreeMap<String, (f64, f64)> =
        std::collections::BTreeMap::new();
    let mut table32_comp_map: std::collections::BTreeMap<String, (f64, f64)> =
        std::collections::BTreeMap::new();
    let mut table32_uin_map: std::collections::BTreeMap<String, (f64, f64)> =
        std::collections::BTreeMap::new();

    {
        let mut out_stmt = conn
            .prepare(
                "SELECT i.id, i.invoice_type, i.subtotal, i.discount_amount,
                        g.is_interstate,
                        COALESCE(g.is_reverse_charge, 0),
                        COALESCE(g.pos_state_code, ''),
                        COALESCE(gp.gst_type, ''),
                        COALESCE(g.igst_amount, 0.0),
                        COALESCE(g.cgst_amount, 0.0),
                        COALESCE(g.sgst_amount, 0.0),
                        COALESCE(g.cess_amount, 0.0),
                        COALESCE(gp.state_code, ''),
                        COALESCE(NULLIF(TRIM(gp.gstin), ''), TRIM(p.tax_number), ''),
                        i.tax_amount,
                        COALESCE(i.tax_mode, ''),
                        UPPER(COALESCE(i.tax_preset, '')),
                        COALESCE(g.place_of_supply, ''),
                        COALESCE(gp.state_name, ''),
                        CASE WHEN g.invoice_id IS NOT NULL THEN TRIM(COALESCE(g.customer_gstin, ''))
                             ELSE COALESCE(NULLIF(TRIM(gp.gstin), ''), TRIM(p.tax_number), '')
                        END
                 FROM invoices i
                 LEFT JOIN gst_invoices g ON i.id = g.invoice_id
                 LEFT JOIN gst_parties gp ON i.party_id = gp.party_id
                 LEFT JOIN parties p ON i.party_id = p.id
                 WHERE i.invoice_type IN ('SALE', 'RETURN')
                   AND i.status != 'CANCELLED'
                   AND (i.status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = i.id))
                   AND i.invoice_date >= ?1 AND i.invoice_date < ?2",
            )
            .map_err(|e| e.to_string())?;

        let mut report_lines = OutwardReportLines::new(conn).map_err(|e| e.to_string())?;

        let rows = out_stmt
            .query_map(params![range_start, range_end_excl], |r| {
                let mut pos_code: String = r.get(6)?;
                let raw_tax_amount: f64 = r.get(14)?;
                let has_gst_row = r.get::<_, Option<i32>>(4)?.is_some();
                let (igst, cgst, sgst, is_interstate) = if has_gst_row {
                    (
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get::<_, Option<i32>>(4)?.unwrap_or(0) == 1,
                    )
                } else {
                    let profile_state: String = r.get(12)?;
                    let gstin: String = r.get(13)?;
                    pos_code = party_supply_state(&profile_state, &gstin, &my_state_code).to_string();
                    let interstate = !my_state_code.trim().is_empty() && pos_code != my_state_code.trim();
                    let (cgst, sgst, igst) = split_core_gst_tax(raw_tax_amount, interstate);
                    (igst, cgst, sgst, interstate)
                };
                let raw_pos: String = r.get(17)?;
                let gp_sn: String = r.get(18)?;
                let pos_display = if !raw_pos.trim().is_empty() {
                    raw_pos
                } else if !gp_sn.trim().is_empty() {
                    format!("{}-{}", pos_code.trim(), gp_sn.trim())
                } else {
                    let sn = state_name_from_gst_code(pos_code.trim());
                    if !sn.is_empty() {
                        format!("{}-{}", pos_code.trim(), sn)
                    } else {
                        pos_code.trim().to_string()
                    }
                };
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, f64>(3)?,
                    r.get::<_, i32>(5)? == 1,
                    pos_code,
                    r.get::<_, String>(7)?,
                    igst,
                    cgst,
                    sgst,
                    r.get::<_, f64>(11)?,
                    r.get::<_, String>(15)?,
                    r.get::<_, String>(16)?,
                    raw_tax_amount,
                    is_interstate,
                    pos_display,
                    r.get::<_, String>(19)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for row in rows {
            let (
                inv_id,
                inv_type,
                subtotal,
                discount,
                is_rcm,
                pos_code,
                party_gst_type,
                inv_igst,
                inv_cgst,
                inv_sgst,
                inv_cess,
                inv_tax_mode,
                inv_tax_preset,
                raw_tax_amount,
                is_interstate,
                pos_display,
                eff_gstin,
            ) = row.map_err(|e| e.to_string())?;
            let row_inclusive = if inv_tax_mode.trim().is_empty() {
                is_tax_inclusive
            } else {
                inv_tax_mode.eq_ignore_ascii_case("INCLUSIVE")
            };

            if is_rcm {
                // Outward RCM supplies are paid by recipient, not supplier's Table 3.1(a) tax liability
                continue;
            }

            let sign = if inv_type == "RETURN" { -1.0 } else { 1.0 };
            let taxable = (subtotal - discount).max(0.0);
            if inv_tax_preset == "NO_TAX" && raw_tax_amount.abs() <= 0.001 {
                // Non-GST outward supplies belong exclusively in GSTR-3B Table 3.1(e)
                non_gst_taxable += sign * taxable;
                continue;
            }
            let gst_type_upper = party_gst_type.trim().to_ascii_uppercase();
            let is_zero_rated = gst_type_upper == "OVERSEAS"
                || gst_type_upper == "SEZ"
                || pos_code.trim() == "96";

            if is_zero_rated {
                zero_rated_taxable += sign * taxable;
                zero_rated_igst += sign * inv_igst;
                zero_rated_cess += sign * inv_cess;
                continue;
            }

            let t32_target = if is_interstate || inv_igst.abs() > 0.001 {
                match gst_type_upper.as_str() {
                    "COMPOSITION" => Some(&mut table32_comp_map),
                    "UIN" => Some(&mut table32_uin_map),
                    "UNREGISTERED" | "CONSUMER" => Some(&mut table32_unreg_map),
                    "" if !validate_gstin(&eff_gstin) => Some(&mut table32_unreg_map),
                    _ if !validate_gstin(&eff_gstin) => Some(&mut table32_unreg_map),
                    _ => None,
                }
            } else {
                None
            };

            let lines = report_lines
                .for_invoice_with_mode(&inv_id, subtotal, taxable, (inv_igst, inv_cgst, inv_sgst, inv_cess), row_inclusive)
                .map_err(|e| e.to_string())?;
            if lines.is_empty() {
                if inv_igst + inv_cgst + inv_sgst + inv_cess <= 0.001 {
                    nil_exempt_taxable += sign * taxable;
                } else {
                    outward_taxable += sign * taxable;
                    outward_igst += sign * inv_igst;
                    outward_cgst += sign * inv_cgst;
                    outward_sgst += sign * inv_sgst;
                    outward_cess += sign * inv_cess;
                    if let Some(m) = t32_target {
                        let e = m.entry(pos_display.clone()).or_default();
                        e.0 += sign * taxable;
                        e.1 += sign * inv_igst;
                    }
                }
            } else {
                let mut t32_tx = 0.0;
                let mut t32_ig = 0.0;
                for line in lines {
                    let line_tax = line.igst_amount + line.cgst_amount + line.sgst_amount + line.cess_amount;
                    if line.tax_rate <= 0.001 && line_tax <= 0.001 {
                        nil_exempt_taxable += sign * line.taxable_value;
                    } else {
                        outward_taxable += sign * line.taxable_value;
                        outward_igst += sign * line.igst_amount;
                        outward_cgst += sign * line.cgst_amount;
                        outward_sgst += sign * line.sgst_amount;
                        outward_cess += sign * line.cess_amount;
                        t32_tx += sign * line.taxable_value;
                        t32_ig += sign * line.igst_amount;
                    }
                }
                if let Some(m) = t32_target && (t32_tx.abs() > 0.001 || t32_ig.abs() > 0.001) {
                    let e = m.entry(pos_display.clone()).or_default();
                    e.0 += t32_tx;
                    e.1 += t32_ig;
                }
            }
        }
    }

    // Table 3.1(d): Inward supplies liable to reverse charge (net of RCM purchase returns in the period)
    let (reverse_charge_taxable, rcm_igst, rcm_cgst, rcm_sgst, rcm_cess): (f64, f64, f64, f64, f64) = {
        let (orig_tx, orig_i, orig_c, orig_s, orig_cs): (f64, f64, f64, f64, f64) = conn
            .query_row(
                "SELECT COALESCE(SUM(MAX(0.0, i.subtotal - i.discount_amount)), 0.0),
                        COALESCE(SUM(COALESCE(g.igst_amount, 0.0)), 0.0),
                        COALESCE(SUM(COALESCE(g.cgst_amount, CASE WHEN g.invoice_id IS NOT NULL THEN g.cgst_amount ELSE i.tax_amount / 2.0 END)), 0.0),
                        COALESCE(SUM(COALESCE(g.sgst_amount, CASE WHEN g.invoice_id IS NOT NULL THEN g.sgst_amount ELSE i.tax_amount / 2.0 END)), 0.0),
                        COALESCE(SUM(COALESCE(g.cess_amount, 0.0)), 0.0)
                 FROM invoices i
                 JOIN gst_invoices g ON i.id = g.invoice_id
                 WHERE i.invoice_type = 'PURCHASE'
                   AND (i.status NOT IN ('RETURNED', 'CANCELLED')
                        OR (i.status = 'RETURNED' AND EXISTS (
                            SELECT 1 FROM purchase_returns pr
                            WHERE pr.return_of_invoice_id = i.id
                               OR (NULLIF(TRIM(COALESCE(pr.return_of_invoice_id, '')), '') IS NULL
                                   AND i.invoice_number != ''
                                   AND pr.notes LIKE '%[' || i.invoice_number || ']%')
                        )))
                   AND g.is_reverse_charge = 1
                   AND i.invoice_date >= ?1 AND i.invoice_date < ?2",
                params![range_start, range_end_excl],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap_or((0.0, 0.0, 0.0, 0.0, 0.0));

        let (ret_tx, ret_i, ret_c, ret_s, ret_cs): (f64, f64, f64, f64, f64) = {
            // Use integer-paisa split_core_gst_tax in Rust so CGST gets the odd paisa (GST-M1)
            // and read line-level pri.cess_amount with fallback to pr.cess_amount header (GST-M2).
            let mut rcm_ret_stmt = conn
                .prepare(
                    "SELECT CASE WHEN pri.line_total > (pri.unit_price * pri.quantity) + 0.01
                                 THEN MAX(0.0, pri.line_total - COALESCE(pri.tax_amount, 0.0) - COALESCE(pri.cess_amount, 0.0))
                                 ELSE MAX(0.0, pri.line_total)
                            END,
                            COALESCE(pri.tax_amount, 0.0),
                            COALESCE(pri.cess_amount, 0.0),
                            COALESCE(g.is_interstate, 0),
                            pr.id,
                            COALESCE(pr.cess_amount, 0.0),
                            COALESCE(g.cess_amount, 0.0),
                            pr.total_amount,
                            COALESCE(i.total_amount, 0.0),
                            EXISTS(SELECT 1 FROM purchase_return_items pri2 WHERE pri2.return_id = pr.id AND COALESCE(pri2.cess_amount, 0.0) > 0.001)
                     FROM purchase_return_items pri
                     JOIN purchase_returns pr ON pr.id = pri.return_id
                     JOIN invoices i ON i.invoice_type = 'PURCHASE'
                          AND (i.id = pr.return_of_invoice_id
                               OR (NULLIF(TRIM(COALESCE(pr.return_of_invoice_id, '')), '') IS NULL
                                   AND i.invoice_number != ''
                                   AND pr.notes LIKE '%[' || i.invoice_number || ']%'))
                     JOIN gst_invoices g ON i.id = g.invoice_id
                     WHERE g.is_reverse_charge = 1
                       AND COALESCE(pri.tax_amount, 0.0) > 0.001
                       AND pr.return_date >= ?1 AND pr.return_date < ?2",
                )
                .map_err(|e| e.to_string())?;
            let rcm_ret_rows = rcm_ret_stmt
                .query_map(params![range_start, range_end_excl], |r| {
                    Ok((
                        r.get::<_, f64>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, f64>(2)?,
                        r.get::<_, i32>(3)? == 1,
                        r.get::<_, String>(4)?,
                        r.get::<_, f64>(5)?,
                        r.get::<_, f64>(6)?,
                        r.get::<_, f64>(7)?,
                        r.get::<_, f64>(8)?,
                        r.get::<_, bool>(9)?,
                    ))
                })
                .map_err(|e| e.to_string())?;

            let mut line_tx = 0.0;
            let mut line_i = 0.0;
            let mut line_c = 0.0;
            let mut line_s = 0.0;
            let mut line_cs = 0.0;
            let mut seen_rcm_pr_cess: std::collections::HashSet<String> = std::collections::HashSet::new();
            for row in rcm_ret_rows.filter_map(Result::ok) {
                let (taxable, tax_amt, pri_cess, is_inter, pr_id, pr_cess, src_cess, pr_total, src_total, has_line_cess) = row;
                line_tx += taxable;
                let (c, s, ig) = split_core_gst_tax(tax_amt, is_inter);
                line_c += c;
                line_s += s;
                line_i += ig;
                if has_line_cess {
                    line_cs += pri_cess;
                } else if seen_rcm_pr_cess.insert(pr_id) {
                    if pr_cess > 0.001 {
                        line_cs += pr_cess;
                    } else if src_cess > 0.001 {
                        let ratio = if src_total > 0.001 { (pr_total / src_total).clamp(0.0, 1.0) } else { 1.0 };
                        line_cs += src_cess * ratio;
                    }
                }
            }

            let (hdr_tx, hdr_i, hdr_c, hdr_s, hdr_cs): (f64, f64, f64, f64, f64) = conn
                .query_row(
                    "SELECT COALESCE(SUM(MAX(0.0, i.subtotal - i.discount_amount) * CASE WHEN i.total_amount > 0 THEN MIN(1.0, MAX(0.0, pr.total_amount / i.total_amount)) ELSE 1.0 END), 0.0),
                            COALESCE(SUM(COALESCE(g.igst_amount, 0.0) * CASE WHEN i.total_amount > 0 THEN MIN(1.0, MAX(0.0, pr.total_amount / i.total_amount)) ELSE 1.0 END), 0.0),
                            COALESCE(SUM(COALESCE(g.cgst_amount, 0.0) * CASE WHEN i.total_amount > 0 THEN MIN(1.0, MAX(0.0, pr.total_amount / i.total_amount)) ELSE 1.0 END), 0.0),
                            COALESCE(SUM(COALESCE(g.sgst_amount, 0.0) * CASE WHEN i.total_amount > 0 THEN MIN(1.0, MAX(0.0, pr.total_amount / i.total_amount)) ELSE 1.0 END), 0.0),
                            COALESCE(SUM(COALESCE(g.cess_amount, 0.0) * CASE WHEN i.total_amount > 0 THEN MIN(1.0, MAX(0.0, pr.total_amount / i.total_amount)) ELSE 1.0 END), 0.0)
                     FROM purchase_returns pr
                     JOIN invoices i ON i.invoice_type = 'PURCHASE'
                          AND (i.id = pr.return_of_invoice_id
                               OR (NULLIF(TRIM(COALESCE(pr.return_of_invoice_id, '')), '') IS NULL
                                   AND i.invoice_number != ''
                                   AND pr.notes LIKE '%[' || i.invoice_number || ']%'))
                     JOIN gst_invoices g ON i.id = g.invoice_id
                     WHERE g.is_reverse_charge = 1
                       AND NOT EXISTS (SELECT 1 FROM purchase_return_items pri WHERE pri.return_id = pr.id AND COALESCE(pri.tax_amount, 0.0) > 0.001)
                       AND pr.return_date >= ?1 AND pr.return_date < ?2",
                    params![range_start, range_end_excl],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .unwrap_or((0.0, 0.0, 0.0, 0.0, 0.0));

            (
                line_tx + hdr_tx,
                line_i + hdr_i,
                line_c + hdr_c,
                line_s + hdr_s,
                line_cs + hdr_cs,
            )
        };

        (
            orig_tx - ret_tx,
            orig_i - ret_i,
            orig_c - ret_c,
            orig_s - ret_s,
            orig_cs - ret_cs,
        )
    };

    // Table 4: Eligible ITC & Table 5: Exempt / Nil / Non-GST inward supplies
    let mut cess_reversal = 0.0;
    let mut table5_exempt_inward = Gstr3bTable5ExemptInward::default();
    let table4_itc = {
        let mut pur_stmt = conn
            .prepare(
                "SELECT COALESCE(NULLIF(TRIM(g.customer_gstin), ''), NULLIF(TRIM(gp.gstin), ''), TRIM(p.tax_number), ''),
                        COALESCE(NULLIF(TRIM(g.vendor_gst_type), ''), gp.gst_type, ''),
                        COALESCE(g.is_reverse_charge, 0),
                        COALESCE(g.rcm_tax_paid, 0),
                        g.invoice_id IS NOT NULL,
                        COALESCE(NULLIF(TRIM(gp.state_code), ''), ''),
                        i.tax_amount,
                        COALESCE(g.igst_amount, 0.0),
                        COALESCE(g.cgst_amount, 0.0),
                        COALESCE(g.sgst_amount, 0.0),
                        COALESCE(g.cess_amount, 0.0),
                        MAX(0.0, i.subtotal - i.discount_amount),
                        UPPER(COALESCE(i.tax_preset, '')),
                        COALESCE(g.is_interstate, 0),
                        i.invoice_date,
                        COALESCE(g.pos_state_code, ''),
                        EXISTS(SELECT 1 FROM gst_invoice_items gii WHERE gii.invoice_id = i.id AND gii.hsn_code LIKE '99%')
                 FROM invoices i
                 LEFT JOIN gst_invoices g ON i.id = g.invoice_id
                 LEFT JOIN parties p ON i.party_id = p.id
                 LEFT JOIN gst_parties gp ON i.party_id = gp.party_id
                 WHERE i.invoice_type = 'PURCHASE'
                   AND (i.status NOT IN ('RETURNED', 'CANCELLED')
                        OR (i.status = 'RETURNED' AND EXISTS (
                            SELECT 1 FROM purchase_returns pr
                            WHERE pr.return_of_invoice_id = i.id
                               OR (NULLIF(TRIM(COALESCE(pr.return_of_invoice_id, '')), '') IS NULL
                                   AND i.invoice_number != ''
                                   AND pr.notes LIKE '%[' || i.invoice_number || ']%')
                        )))
                   AND (
                       (COALESCE(g.is_reverse_charge, 0) = 0 AND i.invoice_date >= ?1 AND i.invoice_date < ?2)
                       OR (COALESCE(g.is_reverse_charge, 0) = 1 AND COALESCE(g.rcm_tax_paid, 0) = 1
                           AND COALESCE(NULLIF(TRIM(g.rcm_paid_date), ''), i.invoice_date) >= ?1
                           AND COALESCE(NULLIF(TRIM(g.rcm_paid_date), ''), i.invoice_date) < ?2)
                       OR (COALESCE(g.is_reverse_charge, 0) = 1 AND COALESCE(g.rcm_tax_paid, 0) = 0
                           AND i.invoice_date >= ?1 AND i.invoice_date < ?2)
                   )",
            )
            .map_err(|e| e.to_string())?;

        let pur_rows = pur_stmt
            .query_map(params![range_start, range_end_excl], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i32>(2)? == 1,
                    r.get::<_, i32>(3)? == 1,
                    r.get::<_, bool>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, f64>(6)?,
                    r.get::<_, f64>(7)?,
                    r.get::<_, f64>(8)?,
                    r.get::<_, f64>(9)?,
                    r.get::<_, f64>(10)?,
                    r.get::<_, f64>(11)?,
                    r.get::<_, String>(12)?,
                    r.get::<_, i32>(13)? == 1,
                    r.get::<_, String>(14)?,
                    r.get::<_, String>(15)?,
                    r.get::<_, bool>(16)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut elig_i = 0.0;
        let mut elig_c = 0.0;
        let mut elig_s = 0.0;
        let mut elig_cs = 0.0;
        let mut rcm_i = 0.0;
        let mut rcm_c = 0.0;
        let mut rcm_s = 0.0;
        let mut rcm_cs = 0.0;
        let mut impg_i = 0.0;
        let mut impg_cs = 0.0;
        let mut imps_i = 0.0;
        let mut imps_cs = 0.0;
        let mut isd_i = 0.0;
        let mut isd_c = 0.0;
        let mut isd_s = 0.0;
        let mut isd_cs = 0.0;
        let mut inelig = 0.0;
        let mut inelig_i = 0.0;
        let mut inelig_c = 0.0;
        let mut inelig_s = 0.0;
        let mut inelig_cs = 0.0;
        let mut pending_rcm_i = 0.0;
        let mut pending_rcm_c = 0.0;
        let mut pending_rcm_s = 0.0;
        let mut pending_rcm_cs = 0.0;
        let mut dn_rev_i = 0.0;
        let mut dn_rev_c = 0.0;
        let mut dn_rev_s = 0.0;
        let mut dn_rev_cs = 0.0;

        for r in pur_rows.filter_map(Result::ok) {
            let (
                gstin,
                vendor_gst_type,
                is_rcm_pur,
                rcm_tax_paid,
                has_gst_row,
                vendor_state,
                core_tax,
                g_igst,
                g_cgst,
                g_sgst,
                i_cess,
                pur_taxable,
                pur_tax_preset,
                g_interstate,
                inv_date,
                pos_code,
                has_service_hsn,
            ) = r;
            let v_sc = if !vendor_state.is_empty() {
                vendor_state
            } else {
                gstin_state_code(&gstin).unwrap_or(&my_state_code).to_string()
            };
            let is_inter = if has_gst_row {
                g_interstate
            } else {
                !v_sc.is_empty() && v_sc != my_state_code
            };
            let (i_cgst, i_sgst, i_igst) = if has_gst_row {
                (g_cgst, g_sgst, g_igst)
            } else {
                split_core_gst_tax(core_tax, is_inter)
            };
            let valid_vendor = validate_gstin(&gstin);
            let vtype_upper = vendor_gst_type.trim().to_ascii_uppercase();
            let is_comp_vendor = vtype_upper == "COMPOSITION";
            let is_isd_vendor = vtype_upper == "ISD";
            let is_import_vendor = vtype_upper == "OVERSEAS" || pos_code.trim() == "96";
            let total_line_tax = i_igst + i_cgst + i_sgst + i_cess;

            // Table 5: Exempt / Nil-rated / Composition / Unregistered / Non-GST inward supplies (invoice period only)
            let in_invoice_period = inv_date >= range_start && inv_date < range_end_excl;
            if in_invoice_period && !is_rcm_pur {
                if pur_tax_preset == "NO_TAX" && core_tax.abs() <= 0.001 {
                    if is_inter {
                        table5_exempt_inward.non_gst_inter += pur_taxable;
                    } else {
                        table5_exempt_inward.non_gst_intra += pur_taxable;
                    }
                } else if is_comp_vendor
                    || (!valid_vendor && !is_import_vendor)
                    || total_line_tax <= 0.001
                {
                    if is_inter {
                        table5_exempt_inward.exempt_nil_comp_inter += pur_taxable;
                    } else {
                        table5_exempt_inward.exempt_nil_comp_intra += pur_taxable;
                    }
                }
            }

            if is_rcm_pur {
                // Section 9(3)/9(4): Inward RCM ITC is eligible ONLY after RCM tax is paid in cash.
                // Unpaid RCM is tracked separately as pending_rcm_*, NOT Sec 17(5) blocked credits (GST-H4).
                if gst_composition {
                    inelig += total_line_tax;
                    inelig_i += i_igst;
                    inelig_c += i_cgst;
                    inelig_s += i_sgst;
                    inelig_cs += i_cess;
                } else if rcm_tax_paid {
                    elig_i += i_igst;
                    elig_c += i_cgst;
                    elig_s += i_sgst;
                    elig_cs += i_cess;
                    rcm_i += i_igst;
                    rcm_c += i_cgst;
                    rcm_s += i_sgst;
                    rcm_cs += i_cess;
                    if is_import_vendor {
                        imps_i += i_igst;
                        imps_cs += i_cess;
                    }
                } else {
                    pending_rcm_i += i_igst;
                    pending_rcm_c += i_cgst;
                    pending_rcm_s += i_sgst;
                    pending_rcm_cs += i_cess;
                }
            } else if !gst_composition && is_import_vendor && total_line_tax > 0.001 {
                elig_i += i_igst;
                elig_c += i_cgst;
                elig_s += i_sgst;
                elig_cs += i_cess;
                if has_service_hsn {
                    imps_i += i_igst;
                    imps_cs += i_cess;
                } else {
                    impg_i += i_igst;
                    impg_cs += i_cess;
                }
            } else if !gst_composition && is_isd_vendor && valid_vendor {
                elig_i += i_igst;
                elig_c += i_cgst;
                elig_s += i_sgst;
                elig_cs += i_cess;
                isd_i += i_igst;
                isd_c += i_cgst;
                isd_s += i_sgst;
                isd_cs += i_cess;
            } else if !gst_composition && valid_vendor && !is_comp_vendor {
                elig_i += i_igst;
                elig_c += i_cgst;
                elig_s += i_sgst;
                elig_cs += i_cess;
            } else {
                inelig += total_line_tax;
                inelig_i += i_igst;
                inelig_c += i_cgst;
                inelig_s += i_sgst;
                inelig_cs += i_cess;
            }
        }

        // Deduct Purchase Returns (Debit Notes) ITC reversal (preserving saved GSTIN, cess & RCM)
        // GST-C6: do NOT decrement rcm_i/c/s/cs here — keep Table 4(A)(3) gross RCM separate from DN reversals.
        if !gst_composition {
            let mut dn_stmt = conn
                .prepare(
                    "SELECT COALESCE(NULLIF(TRIM(pr.source_gstin), ''), NULLIF(TRIM(src_g.customer_gstin), ''), NULLIF(TRIM(gp.gstin), ''), TRIM(p.tax_number), ''),
                            COALESCE(NULLIF(TRIM(src_g.vendor_gst_type), ''), gp.gst_type, ''),
                            COALESCE(NULLIF(TRIM(gp.state_code), ''), ''),
                            pri.unit_price * pri.quantity,
                            pri.line_total,
                            COALESCE(pri.tax_rate, it.tax_rate, 0.0),
                            pri.tax_amount,
                            COALESCE(pri.cess_amount, 0.0),
                            COALESCE(pr.cess_amount, 0.0),
                            EXISTS(SELECT 1 FROM purchase_return_items pri3 WHERE pri3.return_id = pr.id AND COALESCE(pri3.cess_amount, 0.0) > 0.001),
                            (COALESCE(src_g.is_reverse_charge, 0) = 1 OR COALESCE(pr.is_reverse_charge, 0) = 1),
                            COALESCE(src_g.rcm_tax_paid, 0),
                            COALESCE(src_g.igst_amount, 0.0),
                            COALESCE(src_g.cgst_amount, 0.0),
                            COALESCE(src_g.sgst_amount, 0.0),
                            COALESCE(src_g.cess_amount, 0.0),
                            (SELECT COUNT(*) FROM purchase_return_items pri2 WHERE pri2.return_id = pr.id),
                            pr.id,
                            pr.total_amount,
                            COALESCE(src_i.total_amount, 0.0),
                            COALESCE(src_g.is_interstate, 0)
                     FROM purchase_returns pr
                     JOIN purchase_return_items pri ON pri.return_id = pr.id
                     LEFT JOIN invoices src_i ON src_i.invoice_type = 'PURCHASE'
                          AND (src_i.id = pr.return_of_invoice_id
                               OR (NULLIF(TRIM(COALESCE(pr.return_of_invoice_id, '')), '') IS NULL
                                   AND src_i.invoice_number != ''
                                   AND pr.notes LIKE '%[' || src_i.invoice_number || ']%'))
                     LEFT JOIN gst_invoices src_g ON src_g.invoice_id = src_i.id
                     LEFT JOIN items it ON pri.item_id = it.id
                     LEFT JOIN parties p ON pr.party_id = p.id
                     LEFT JOIN gst_parties gp ON pr.party_id = gp.party_id
                     WHERE pr.return_date >= ?1 AND pr.return_date < ?2",
                )
                .map_err(|e| e.to_string())?;

            let dn_rows = dn_stmt
                .query_map(params![range_start, range_end_excl], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, f64>(3)?,
                        r.get::<_, f64>(4)?,
                        r.get::<_, f64>(5)?,
                        r.get::<_, Option<f64>>(6)?,
                        r.get::<_, f64>(7)?,
                        r.get::<_, f64>(8)?,
                        r.get::<_, bool>(9)?,
                        r.get::<_, i32>(10)? == 1,
                        r.get::<_, i32>(11)? == 1,
                        r.get::<_, f64>(12)?,
                        r.get::<_, f64>(13)?,
                        r.get::<_, f64>(14)?,
                        r.get::<_, f64>(15)?,
                        r.get::<_, i64>(16)?,
                        r.get::<_, String>(17)?,
                        r.get::<_, f64>(18)?,
                        r.get::<_, f64>(19)?,
                        r.get::<_, i32>(20)? == 1,
                    ))
                })
                .map_err(|e| e.to_string())?;

            let mut seen_pr_header_cess: std::collections::HashSet<String> = std::collections::HashSet::new();
            for r in dn_rows.filter_map(Result::ok) {
                let (
                    gstin, vendor_gst_type, vendor_state, base_amt, line_total,
                    item_tax_rate, saved_tax, line_cess, pr_cess, has_line_cess,
                    src_rcm, src_rcm_paid, src_igst, src_cgst, src_sgst, src_cess,
                    item_count, pr_id, pr_total, src_total, src_interstate
                ) = r;
                let valid_vendor = validate_gstin(&gstin);
                let is_comp_vendor = vendor_gst_type.eq_ignore_ascii_case("COMPOSITION");
                if !src_rcm && (!valid_vendor || is_comp_vendor) {
                    continue;
                }
                if src_rcm && !src_rcm_paid {
                    continue;
                }
                let ratio = if src_total > 0.001 && pr_total + 0.05 < src_total {
                    (pr_total / src_total).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                if has_line_cess && line_cess > 0.001 {
                    elig_cs -= line_cess;
                    dn_rev_cs += line_cess;
                }
                if seen_pr_header_cess.insert(pr_id) {
                    if !has_line_cess {
                        let effective_cess = if pr_cess > 0.001 {
                            pr_cess
                        } else if src_cess > 0.001 && (ratio >= 0.999 || (saved_tax.is_none() && item_tax_rate <= 0.001)) {
                            src_cess * ratio
                        } else {
                            0.0
                        };
                        if effective_cess > 0.001 {
                            elig_cs -= effective_cess;
                            dn_rev_cs += effective_cess;
                        }
                    }
                    // Fall back to source-header ratio ONLY when line-level tax is absent (legacy rows).
                    if saved_tax.is_none() && item_tax_rate <= 0.001 && item_count > 0 && (src_igst + src_cgst + src_sgst) > 0.001 {
                        let rev_i = src_igst * ratio;
                        let rev_c = src_cgst * ratio;
                        let rev_s = src_sgst * ratio;
                        elig_i -= rev_i;
                        elig_c -= rev_c;
                        elig_s -= rev_s;
                        dn_rev_i += rev_i;
                        dn_rev_c += rev_c;
                        dn_rev_s += rev_s;
                        continue;
                    }
                } else if saved_tax.is_none() && item_tax_rate <= 0.001 && (src_igst + src_cgst + src_sgst) > 0.001 {
                    continue;
                }

                let tax_amt = if let Some(tax) = saved_tax { tax } else if item_tax_rate > 0.0 {
                    (line_total - (line_total / (1.0 + item_tax_rate / 100.0))).max(0.0)
                } else if line_total > base_amt + 0.01 && base_amt > 0.0 {
                    (line_total - base_amt).max(0.0)
                } else {
                    0.0
                };
                if tax_amt <= 0.001 {
                    continue;
                }
                let use_interstate = if (src_igst + src_cgst + src_sgst) > 0.001 {
                    src_interstate || src_igst > 0.001
                } else {
                    let v_sc = if !vendor_state.is_empty() {
                        vendor_state
                    } else {
                        gstin_state_code(&gstin).unwrap_or(&my_state_code).to_string()
                    };
                    v_sc != my_state_code
                };
                let (dn_cgst, dn_sgst, dn_igst) = split_core_gst_tax(tax_amt, use_interstate);
                elig_i -= dn_igst;
                elig_c -= dn_cgst;
                elig_s -= dn_sgst;
                dn_rev_i += dn_igst;
                dn_rev_c += dn_cgst;
                dn_rev_s += dn_sgst;
            }
            cess_reversal = (-elig_cs).max(0.0);
        }

        Gstr3bTable4Itc {
            itc_igst: elig_i.max(0.0),
            itc_cgst: elig_c.max(0.0),
            itc_sgst: elig_s.max(0.0),
            itc_cess: elig_cs.max(0.0),
            itc_ineligible: inelig,
            rcm_itc_igst: rcm_i,
            rcm_itc_cgst: rcm_c,
            rcm_itc_sgst: rcm_s,
            rcm_itc_cess: rcm_cs,
            impg_igst: impg_i,
            impg_cess: impg_cs,
            imps_igst: imps_i,
            imps_cess: imps_cs,
            isd_igst: isd_i,
            isd_cgst: isd_c,
            isd_sgst: isd_s,
            isd_cess: isd_cs,
            rule_reversal_igst: 0.0,
            rule_reversal_cgst: 0.0,
            rule_reversal_sgst: 0.0,
            rule_reversal_cess: 0.0,
            ineligible_igst: inelig_i,
            ineligible_cgst: inelig_c,
            ineligible_sgst: inelig_s,
            ineligible_cess: inelig_cs,
            itc_inelg_igst: inelig_i,
            itc_inelg_cgst: inelig_c,
            itc_inelg_sgst: inelig_s,
            itc_inelg_cess: inelig_cs,
            pending_rcm_igst: pending_rcm_i,
            pending_rcm_cgst: pending_rcm_c,
            pending_rcm_sgst: pending_rcm_s,
            pending_rcm_cess: pending_rcm_cs,
            pending_rcm_total: pending_rcm_i + pending_rcm_c + pending_rcm_s + pending_rcm_cs,
            itc_reversal_igst: (-elig_i).max(0.0),
            itc_reversal_cgst: (-elig_c).max(0.0),
            itc_reversal_sgst: (-elig_s).max(0.0),
            itc_reversal_cess: cess_reversal,
            gross_itc_igst: (elig_i + dn_rev_i).max(0.0),
            gross_itc_cgst: (elig_c + dn_rev_c).max(0.0),
            gross_itc_sgst: (elig_s + dn_rev_s).max(0.0),
            gross_itc_cess: (elig_cs + dn_rev_cs).max(0.0),
            dn_reversal_igst: dn_rev_i,
            dn_reversal_cgst: dn_rev_c,
            dn_reversal_sgst: dn_rev_s,
            dn_reversal_cess: dn_rev_cs,
        }
    };

    let table31 = Gstr3bTable31 {
        outward_taxable_value: outward_taxable,
        outward_igst,
        outward_cgst,
        outward_sgst,
        outward_cess,
        zero_rated_taxable,
        zero_rated_igst,
        zero_rated_cess,
        nil_exempt_taxable,
        reverse_charge_taxable,
        reverse_charge_igst: rcm_igst,
        reverse_charge_cgst: rcm_cgst,
        reverse_charge_sgst: rcm_sgst,
        reverse_charge_cess: rcm_cess,
        non_gst_taxable: non_gst_taxable.max(0.0),
    };

    // Table 6.1: Section 49(5) / Rule 88A Cross-Utilization Set-Off
    let itc_igst = table4_itc.itc_igst;
    let itc_cgst = table4_itc.itc_cgst;
    let itc_sgst = table4_itc.itc_sgst;
    let itc_cess = table4_itc.itc_cess;
    let out_igst = (outward_igst + zero_rated_igst + table4_itc.itc_reversal_igst).max(0.0);
    let out_cgst = (outward_cgst + table4_itc.itc_reversal_cgst).max(0.0);
    let out_sgst = (outward_sgst + table4_itc.itc_reversal_sgst).max(0.0);
    let out_cess = (outward_cess + zero_rated_cess + cess_reversal).max(0.0);

    // 1. IGST ITC -> IGST, then allocate remaining IGST against CGST/SGST deficits after own-head credits
    // so SGST isn't left short when combined IGST credit can cover both heads.
    let igst_on_igst = itc_igst.min(out_igst);
    let rem_igst_1 = (itc_igst - igst_on_igst).max(0.0);
    let cgst_deficit_after_own = (out_cgst - itc_cgst).max(0.0);
    let sgst_deficit_after_own = (out_sgst - itc_sgst).max(0.0);
    let igst_to_cgst_def = rem_igst_1.min(cgst_deficit_after_own);
    let rem_igst_2 = (rem_igst_1 - igst_to_cgst_def).max(0.0);
    let igst_to_sgst_def = rem_igst_2.min(sgst_deficit_after_own);
    let rem_igst_3 = (rem_igst_2 - igst_to_sgst_def).max(0.0);
    let igst_extra_cgst = rem_igst_3.min((out_cgst - igst_to_cgst_def).max(0.0));
    let rem_igst_4 = (rem_igst_3 - igst_extra_cgst).max(0.0);
    let igst_extra_sgst = rem_igst_4.min((out_sgst - igst_to_sgst_def).max(0.0));
    let igst_on_cgst = igst_to_cgst_def + igst_extra_cgst;
    let igst_on_sgst = igst_to_sgst_def + igst_extra_sgst;

    let rem_out_igst = (out_igst - igst_on_igst).max(0.0);
    let rem_out_cgst = (out_cgst - igst_on_cgst).max(0.0);
    let rem_out_sgst = (out_sgst - igst_on_sgst).max(0.0);

    // 2. CGST ITC -> CGST, then IGST (NEVER SGST)
    let cgst_on_cgst = itc_cgst.min(rem_out_cgst);
    let rem_cgst_itc = (itc_cgst - cgst_on_cgst).max(0.0);
    let cgst_on_igst = rem_cgst_itc.min(rem_out_igst);

    // 3. SGST ITC -> SGST, then IGST (NEVER CGST)
    let rem_out_igst_after_cgst = (rem_out_igst - cgst_on_igst).max(0.0);
    let sgst_on_sgst = itc_sgst.min(rem_out_sgst);
    let rem_sgst_itc = (itc_sgst - sgst_on_sgst).max(0.0);
    let sgst_on_igst = rem_sgst_itc.min(rem_out_igst_after_cgst);

    // 4. Cess ITC -> Cess ONLY
    let cess_on_cess = itc_cess.min(out_cess);

    let itc_utilized_igst = igst_on_igst + cgst_on_igst + sgst_on_igst;
    let itc_utilized_cgst = igst_on_cgst + cgst_on_cgst;
    let itc_utilized_sgst = igst_on_sgst + sgst_on_sgst;
    let itc_utilized_cess = cess_on_cess;
    let total_itc_utilized = itc_utilized_igst + itc_utilized_cgst + itc_utilized_sgst + itc_utilized_cess;

    // RCM liability cannot be paid with ITC; it must be paid in cash
    let net_igst_payable = (out_igst - itc_utilized_igst).max(0.0) + rcm_igst.max(0.0);
    let net_cgst_payable = (out_cgst - itc_utilized_cgst).max(0.0) + rcm_cgst.max(0.0);
    let net_sgst_payable = (out_sgst - itc_utilized_sgst).max(0.0) + rcm_sgst.max(0.0);
    let net_cess_payable = (out_cess - itc_utilized_cess).max(0.0) + rcm_cess.max(0.0);

    let table61 = Gstr3bTable61 {
        igst_to_igst: igst_on_igst,
        igst_to_cgst: igst_on_cgst,
        igst_to_sgst: igst_on_sgst,
        cgst_to_cgst: cgst_on_cgst,
        cgst_to_igst: cgst_on_igst,
        sgst_to_sgst: sgst_on_sgst,
        sgst_to_igst: sgst_on_igst,
        cess_to_cess: cess_on_cess,
        cash_paid_igst: net_igst_payable,
        cash_paid_cgst: net_cgst_payable,
        cash_paid_sgst: net_sgst_payable,
        cash_paid_cess: net_cess_payable,
        excess_reversal_igst: table4_itc.itc_reversal_igst,
        excess_reversal_cgst: table4_itc.itc_reversal_cgst,
        excess_reversal_sgst: table4_itc.itc_reversal_sgst,
        excess_reversal_cess: table4_itc.itc_reversal_cess,
    };

    let total_tax_payable = out_igst + out_cgst + out_sgst + out_cess + rcm_igst.max(0.0) + rcm_cgst.max(0.0) + rcm_sgst.max(0.0) + rcm_cess.max(0.0);
    let total_itc_available = itc_igst + itc_cgst + itc_sgst + itc_cess;
    let net_cash_payable = net_igst_payable + net_cgst_payable + net_sgst_payable + net_cess_payable;

    let build_t32 = |map: std::collections::BTreeMap<String, (f64, f64)>, cat: &str| -> Vec<Gstr3bTable32Row> {
        map.into_iter()
            .filter(|(_, (tx, ig))| tx.abs() > 0.001 || ig.abs() > 0.001)
            .map(|(place_of_supply, (taxable_value, igst_amount))| Gstr3bTable32Row {
                place_of_supply,
                taxable_value,
                igst_amount,
                recipient_category: cat.to_string(),
            })
            .collect()
    };
    let table32_unreg_details = build_t32(table32_unreg_map, "UNREGISTERED");
    let table32_comp_details = build_t32(table32_comp_map, "COMPOSITION");
    let table32_uin_details = build_t32(table32_uin_map, "UIN");
    let table32 = table32_unreg_details.clone();

    Ok(Gstr3bReportData {
        gstin: my_gstin,
        legal_name,
        fp,
        start_date: start_date.to_string(),
        end_date: end_date.to_string(),
        table31,
        table4_itc,
        net_igst_payable,
        net_cgst_payable,
        net_sgst_payable,
        net_cess_payable,
        itc_utilized_igst,
        itc_utilized_cgst,
        itc_utilized_sgst,
        itc_utilized_cess,
        total_itc_utilized,
        total_tax_payable,
        total_itc_available,
        net_cash_payable,
        table32,
        table32_unreg_details,
        table32_comp_details,
        table32_uin_details,
        table5_exempt_inward,
        table61,
    })
}

// ----------------------------------------------------------------------------
// TAURI COMMAND HANDLERS
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn get_gst_settings(state: State<'_, Mutex<AppState>>) -> Result<GstSettings, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_gst_settings_internal(&conn)
}

#[tauri::command]
pub fn save_gst_settings(
    settings: GstSettings,
    state: State<'_, Mutex<AppState>>,
) -> Result<GstSettings, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    save_gst_settings_internal(&conn, settings)
}

#[tauri::command]
pub fn get_party_gst_profile(
    party_id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Option<GstPartyProfile>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_party_gst_profile_internal(&conn, &party_id)
}

#[tauri::command]
pub fn save_party_gst_profile(
    profile: GstPartyProfile,
    state: State<'_, Mutex<AppState>>,
) -> Result<GstPartyProfile, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    save_party_gst_profile_internal(&conn, profile)
}

#[tauri::command]
pub fn get_item_gst_profile(
    item_id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Option<GstItemProfile>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_item_gst_profile_internal(&conn, &item_id)
}

#[tauri::command]
pub fn save_item_gst_profile(
    profile: GstItemProfile,
    state: State<'_, Mutex<AppState>>,
) -> Result<GstItemProfile, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    save_item_gst_profile_internal(&conn, profile)
}

pub fn create_gst_invoice_and_backup_internal(
    conn: &mut Connection,
    payload: CreateGstInvoicePayload,
) -> Result<CompleteGstInvoice, String> {
    let res = create_gst_invoice_internal(conn, payload)?;
    crate::commands::run_post_mutation_auto_backup(conn, None, "GST Invoice");
    Ok(res)
}

#[tauri::command]
pub fn create_gst_invoice(
    payload: CreateGstInvoicePayload,
    app_handle: tauri::AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<CompleteGstInvoice, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    if app.db.check_trial_expired()? {
        return Err("7-Day Free Trial has expired. Please acquire and activate a perpetual commercial license to issue new sales and invoices.".into());
    }
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    let res = create_gst_invoice_internal(&mut conn, payload)?;
    crate::commands::run_post_mutation_auto_backup(&conn, Some(&app_handle), "GST Invoice");
    Ok(res)
}

#[tauri::command]
pub fn get_gst_invoice(
    invoice_id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<CompleteGstInvoice, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_gst_invoice_internal(&conn, &invoice_id)
}

#[tauri::command]
pub fn list_gst_invoices(
    invoice_type: Option<String>,
    status: Option<String>,
    search: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<CompleteGstInvoice>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    list_gst_invoices_internal(&conn, invoice_type, status, search)
}

#[tauri::command]
pub fn get_sundry_debtors_aging(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<PartyCreditAging>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_sundry_debtors_aging_internal(&conn)
}

#[tauri::command]
pub fn get_sundry_creditors_aging(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<PartyCreditAging>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_sundry_creditors_aging_internal(&conn)
}

#[tauri::command]
pub fn get_party_pending_bills(
    party_id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<PendingBill>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_party_pending_bills_internal(&conn, &party_id)
}

#[tauri::command]
pub fn settle_bill_by_bill(
    payload: BillSettlementPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    settle_bill_by_bill_internal(&mut conn, payload).inspect(|_| crate::notifications::wake())
}

#[tauri::command]
pub fn get_gstr1_report(
    start_date: String,
    end_date: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Gstr1ReportData, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_gstr1_report_internal(&conn, &start_date, &end_date)
}

#[tauri::command]
pub fn get_gstr3b_report(
    start_date: String,
    end_date: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Gstr3bReportData, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    get_gstr3b_report_internal(&conn, &start_date, &end_date)
}

pub fn list_rcm_purchases_internal(
    conn: &Connection,
    start_date: &str,
    end_date: &str,
) -> Result<Vec<RcmPurchaseRow>, String> {
    let (range_start, range_end_excl) = normalize_date_range(start_date, end_date);
    let mut stmt = conn
        .prepare(
            "SELECT i.id, i.invoice_number, i.invoice_date, i.party_name,
                    MAX(0.0, i.subtotal - i.discount_amount),
                    COALESCE(g.igst_amount, 0.0) + COALESCE(g.cgst_amount, 0.0) + COALESCE(g.sgst_amount, 0.0) + COALESCE(g.cess_amount, 0.0),
                    COALESCE(g.rcm_tax_paid, 0),
                    g.rcm_paid_date
             FROM invoices i
             JOIN gst_invoices g ON g.invoice_id = i.id
             WHERE i.invoice_type = 'PURCHASE'
               AND g.is_reverse_charge = 1
               AND i.status != 'CANCELLED'
               AND i.invoice_date >= ?1 AND i.invoice_date < ?2
             ORDER BY i.invoice_date ASC, i.invoice_number ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![range_start, range_end_excl], |r| {
            Ok(RcmPurchaseRow {
                invoice_id: r.get(0)?,
                invoice_number: r.get(1)?,
                invoice_date: r.get(2)?,
                party_name: r.get(3)?,
                taxable_value: r.get(4)?,
                tax_amount: r.get(5)?,
                rcm_tax_paid: r.get::<_, i32>(6)? == 1,
                rcm_paid_date: r.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

pub fn mark_rcm_tax_paid_internal(
    conn: &Connection,
    invoice_id: &str,
    paid: bool,
) -> Result<bool, String> {
    let paid_date: Option<String> = if paid {
        Some(Local::now().format("%Y-%m-%d").to_string())
    } else {
        None
    };
    let updated = conn
        .execute(
            "UPDATE gst_invoices SET rcm_tax_paid = ?1, rcm_paid_date = ?2 WHERE invoice_id = ?3 AND is_reverse_charge = 1",
            params![if paid { 1 } else { 0 }, paid_date, invoice_id],
        )
        .map_err(|e| e.to_string())?;
    if updated != 1 {
        return Err("RCM purchase invoice not found.".into());
    }
    DatabaseManager::log_audit(
        conn,
        if paid { "RCM_TAX_PAID" } else { "RCM_TAX_UNPAID" },
        "GST_INVOICE",
        invoice_id,
        if paid {
            "Marked RCM tax paid in cash (ITC eligible in Table 4(A)(3))"
        } else {
            "Reverted RCM tax paid status"
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
pub fn list_rcm_purchases(
    start_date: String,
    end_date: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<RcmPurchaseRow>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    list_rcm_purchases_internal(&conn, &start_date, &end_date)
}

#[tauri::command]
pub fn mark_rcm_tax_paid(
    invoice_id: String,
    paid: bool,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    crate::commands::ensure_app_unlocked(&conn)?;
    mark_rcm_tax_paid_internal(&conn, &invoice_id, paid)
}
