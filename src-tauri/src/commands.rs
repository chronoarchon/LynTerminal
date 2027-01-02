use crate::db::DatabaseManager;
use crate::models::*;
use crate::printer::{bill_date, bill_number, bill_quantity, wrap_text};
use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Mutex;
use tauri::{Emitter, State};
use uuid::Uuid;

#[inline]
fn to_paise(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
}

#[inline]
fn from_paise(paise: i64) -> f64 {
    paise as f64 / 100.0
}

fn escape_like_pattern(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

fn validate_iso_date(date_str: &str, field_name: &str) -> Result<String, String> {
    let trimmed = date_str.trim();
    let parsed = chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .map_err(|_| format!("{} must be a valid YYYY-MM-DD date.", field_name))?;
    if parsed.to_string() != trimmed {
        return Err(format!("{} must be a valid YYYY-MM-DD date.", field_name));
    }
    Ok(trimmed.to_string())
}

const MAX_PDF_BYTES: usize = 25 * 1024 * 1024;
const MAX_LIST_LIMIT: usize = 10_000;
const MAX_INVOICE_ITEMS: usize = 500;

pub struct AppState {
    pub db: DatabaseManager,
}

pub fn ensure_app_unlocked(conn: &Connection) -> Result<(), String> {
    let is_locked: bool = conn
        .query_row(
            "SELECT COALESCE(is_locked, 0) != 0 AND
                    (TRIM(COALESCE(password_hash, '')) != '' OR is_setup_completed = 1)
             FROM app_auth WHERE id = 1",
            [],
            |r| Ok(r.get::<_, i32>(0)? != 0),
        )
        .map_err(|e| format!("Failed verifying application lock state: {}", e))?;
    if is_locked {
        return Err("Application is locked. Unlock LynTerminal before performing sensitive actions.".into());
    }
    Ok(())
}

pub fn run_post_mutation_auto_backup(
    conn: &Connection,
    app_handle: Option<&tauri::AppHandle>,
    context: &str,
) {
    if app_handle.is_some() { crate::notifications::wake(); }
    if let Err(err) = create_database_backup_internal(conn) {
        let msg = format!("{} saved, but automatic backup failed: {}", context, err);
        eprintln!("[LynTerminal Backup Warning] {}", msg);
        let _ = DatabaseManager::log_audit(conn, "AUTO_BACKUP_FAILED", "BACKUP", context, &msg);
        if let Some(app) = app_handle {
            let _ = app.emit("backup-warning", msg);
        }
    }
}

// ----------------------------------------------------------------------------
// SETTINGS COMMANDS
// ----------------------------------------------------------------------------

pub fn get_settings_internal(conn: &rusqlite::Connection) -> Result<Settings, String> {
    conn.query_row(
        "SELECT id, business_name, tagline, address, phone, email, tax_id,
                currency_symbol, currency_code, tax_name, default_tax_rate,
                invoice_prefix, enable_godowns, terms_and_conditions,
                tax_mode, tax_preset, preview_after_sale, auto_print,
                opening_cash, opening_bank, opening_balance_mode,
                capital_cash, capital_bank, capital_mode,
                custom_payment_1_name, custom_payment_1_enabled,
                custom_payment_2_name, custom_payment_2_enabled,
                printer_type, printer_target, paper_width, auto_cut, open_cash_drawer,
                enable_delivery_charge, delivery_charge_label, delivery_charge_tax_rate, delivery_charge_sac,
                enable_custom_charge, custom_charge_label, custom_charge_tax_rate, custom_charge_sac,
                show_tax_on_invoice
         FROM settings WHERE id = 1",
        [],
        |row| {
            Ok(Settings {
                id: row.get(0)?,
                business_name: row.get(1)?,
                tagline: row.get(2)?,
                address: row.get(3)?,
                phone: row.get(4)?,
                email: row.get(5)?,
                tax_id: row.get(6)?,
                currency_symbol: row.get(7)?,
                currency_code: row.get(8)?,
                tax_name: row.get(9)?,
                default_tax_rate: row.get(10)?,
                invoice_prefix: row.get(11)?,
                enable_godowns: row.get::<_, i32>(12)? == 1,
                terms_and_conditions: row.get(13)?,
                tax_mode: row.get::<_, Option<String>>(14)?.unwrap_or_else(|| "EXCLUSIVE".into()),
                tax_preset: row.get::<_, Option<String>>(15)?.unwrap_or_else(|| "CUSTOM".into()),
                preview_after_sale: row.get::<_, Option<i32>>(16)?.unwrap_or(0) == 1,
                auto_print: row.get::<_, Option<i32>>(17)?.unwrap_or(0) == 1,
                opening_cash: row.get::<_, Option<f64>>(18)?.unwrap_or(0.0),
                opening_bank: row.get::<_, Option<f64>>(19)?.unwrap_or(0.0),
                opening_balance_mode: row.get::<_, Option<String>>(20)?.unwrap_or_else(|| "CASH".into()),
                capital_cash: row.get::<_, Option<f64>>(21)?.unwrap_or(0.0),
                capital_bank: row.get::<_, Option<f64>>(22)?.unwrap_or(0.0),
                capital_mode: row.get::<_, Option<String>>(23)?.unwrap_or_else(|| "CASH".into()),
                custom_payment_1_name: row.get::<_, Option<String>>(24)?.unwrap_or_else(|| "UPI".into()),
                custom_payment_1_enabled: row.get::<_, Option<i32>>(25)?.unwrap_or(0) == 1,
                custom_payment_2_name: row.get::<_, Option<String>>(26)?.unwrap_or_else(|| "Bank Transfer".into()),
                custom_payment_2_enabled: row.get::<_, Option<i32>>(27)?.unwrap_or(0) == 1,
                printer_type: row.get::<_, Option<String>>(28)?.unwrap_or_else(|| "BROWSER_DIALOG".into()),
                printer_target: row.get::<_, Option<String>>(29)?.unwrap_or_default(),
                paper_width: row.get::<_, Option<String>>(30)?.unwrap_or_else(|| "80mm".into()),
                auto_cut: row.get::<_, Option<i32>>(31)?.unwrap_or(1) == 1,
                open_cash_drawer: row.get::<_, Option<i32>>(32)?.unwrap_or(0) == 1,
                enable_delivery_charge: row.get::<_, Option<i32>>(33)?.unwrap_or(1) == 1,
                delivery_charge_label: row.get::<_, Option<String>>(34)?.unwrap_or_else(|| "Delivery Charge".into()),
                delivery_charge_tax_rate: row.get::<_, Option<f64>>(35)?.unwrap_or(18.0),
                delivery_charge_sac: row.get::<_, Option<String>>(36)?.unwrap_or_default(),
                enable_custom_charge: row.get::<_, Option<i32>>(37)?.unwrap_or(1) == 1,
                custom_charge_label: row.get::<_, Option<String>>(38)?.unwrap_or_else(|| "Service Charge".into()),
                custom_charge_tax_rate: row.get::<_, Option<f64>>(39)?.unwrap_or(18.0),
                custom_charge_sac: row.get::<_, Option<String>>(40)?.unwrap_or_default(),
                show_tax_on_invoice: row.get::<_, Option<i32>>(41)?.unwrap_or(1) == 1,
            })
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings(state: State<'_, Mutex<AppState>>) -> Result<Settings, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    get_settings_internal(&conn)
}

/// Enforce India-only INR & GST rules on Windows while keeping Linux free/multi-currency.
pub fn normalize_settings_for_platform(settings: &mut Settings) {
    #[cfg(target_os = "windows")]
    {
        settings.currency_symbol = "₹".into();
        settings.currency_code = "INR".into();
        if settings.tax_preset.trim() != "NO_TAX" {
            settings.tax_preset = "INDIA_GST".into();
        }
        let upper_tax = settings.tax_name.trim().to_uppercase();
        if upper_tax.is_empty()
            || matches!(upper_tax.as_str(), "SALES TAX" | "VAT" | "CONSUMPTION TAX" | "GST / HST")
        {
            settings.tax_name = "GST".into();
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = settings;
}

pub fn save_settings_internal(
    conn: &rusqlite::Connection,
    mut settings: Settings,
) -> Result<Settings, String> {
    normalize_settings_for_platform(&mut settings);

    let old_business_name: String = conn
        .query_row("SELECT COALESCE(business_name, '') FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_default();

    conn.execute(
        "UPDATE settings SET
            business_name = ?1,
            tagline = ?2,
            address = ?3,
            phone = ?4,
            email = ?5,
            tax_id = ?6,
            currency_symbol = ?7,
            currency_code = ?8,
            tax_name = ?9,
            default_tax_rate = ?10,
            invoice_prefix = ?11,
            enable_godowns = ?12,
            terms_and_conditions = ?13,
            tax_mode = ?14,
            tax_preset = ?15,
            preview_after_sale = ?16,
            auto_print = ?17,
            opening_cash = ?18,
            opening_bank = ?19,
            opening_balance_mode = ?20,
            capital_cash = ?21,
            capital_bank = ?22,
            capital_mode = ?23,
            custom_payment_1_name = ?24,
            custom_payment_1_enabled = ?25,
            custom_payment_2_name = ?26,
            custom_payment_2_enabled = ?27,
            printer_type = ?28,
            printer_target = ?29,
            paper_width = ?30,
            auto_cut = ?31,
            open_cash_drawer = ?32,
            enable_delivery_charge = ?33,
            delivery_charge_label = ?34,
            delivery_charge_tax_rate = ?35,
            delivery_charge_sac = ?36,
            enable_custom_charge = ?37,
            custom_charge_label = ?38,
            custom_charge_tax_rate = ?39,
            custom_charge_sac = ?40
            , show_tax_on_invoice = ?41
         WHERE id = 1",
        params![
            settings.business_name,
            settings.tagline,
            settings.address,
            settings.phone,
            settings.email,
            settings.tax_id,
            settings.currency_symbol,
            settings.currency_code,
            settings.tax_name,
            settings.default_tax_rate,
            settings.invoice_prefix,
            if settings.enable_godowns { 1 } else { 0 },
            settings.terms_and_conditions,
            settings.tax_mode,
            settings.tax_preset,
            if settings.preview_after_sale { 1 } else { 0 },
            if settings.auto_print { 1 } else { 0 },
            settings.opening_cash,
            settings.opening_bank,
            settings.opening_balance_mode,
            settings.capital_cash,
            settings.capital_bank,
            settings.capital_mode,
            settings.custom_payment_1_name,
            if settings.custom_payment_1_enabled { 1 } else { 0 },
            settings.custom_payment_2_name,
            if settings.custom_payment_2_enabled { 1 } else { 0 },
            settings.printer_type,
            settings.printer_target,
            settings.paper_width,
            if settings.auto_cut { 1 } else { 0 },
            if settings.open_cash_drawer { 1 } else { 0 },
            if settings.enable_delivery_charge { 1 } else { 0 },
            settings.delivery_charge_label,
            settings.delivery_charge_tax_rate,
            settings.delivery_charge_sac,
            if settings.enable_custom_charge { 1 } else { 0 },
            settings.custom_charge_label,
            settings.custom_charge_tax_rate,
            settings.custom_charge_sac,
            if settings.show_tax_on_invoice { 1 } else { 0 },
        ],
    )
    .map_err(|e| e.to_string())?;

    // Sync GST legal_name / trade_name when Store / Business Name changes and GST names still match old store name or are empty
    if !settings.business_name.trim().is_empty() && settings.business_name != old_business_name {
        conn.execute(
            "UPDATE gst_settings
             SET legal_name = CASE WHEN TRIM(COALESCE(legal_name, '')) = '' OR TRIM(legal_name) = TRIM(?1) THEN ?2 ELSE legal_name END,
                 trade_name = CASE WHEN TRIM(COALESCE(trade_name, '')) = '' OR TRIM(trade_name) = TRIM(?1) THEN ?2 ELSE trade_name END
             WHERE id = 1",
            params![old_business_name, settings.business_name],
        ).ok();
    }

    // Sync GSTIN into gst_settings when Store Tax Registration ID is saved in INR mode
    if settings.currency_code.eq_ignore_ascii_case("INR") && !settings.tax_id.trim().is_empty() {
        let upper_gstin = settings.tax_id.trim().to_uppercase();
        conn.execute(
            "UPDATE gst_settings SET gstin = ?1 WHERE id = 1 AND TRIM(COALESCE(gstin, '')) = ''",
            params![upper_gstin],
        ).ok();
    }


    // Sync primary bank balance only when a single bank account exists (avoid clobbering multi-bank balances)
    let (_, cash_in_bank) = calculate_liquidity_internal(conn)?;
    let bank_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM bank_accounts", [], |r| r.get(0))
        .unwrap_or(0);
    if bank_count == 0 {
        let now = chrono::Local::now().to_rfc3339();
        conn.execute(
            "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
             VALUES ('BANK-PRIMARY', 'Primary Operating Account', 'Commercial Bank', '0001', ?1, 1, ?2)",
            params![cash_in_bank, now],
        ).ok();
    } else if bank_count == 1 {
        conn.execute(
            "UPDATE bank_accounts SET current_balance = ?1 WHERE is_primary = 1",
            params![cash_in_bank],
        ).ok();
    }

    DatabaseManager::log_audit(
        conn,
        "UPDATE",
        "SETTINGS",
        "1",
        "Updated business settings, tax configuration, and checkout preferences",
    )
    .ok();

    // Trigger auto-backup after settings change
    let _ = create_database_backup_internal(conn);

    get_settings_internal(conn)
}

#[tauri::command]
pub fn save_settings(
    settings: Settings,
    state: State<'_, Mutex<AppState>>,
) -> Result<Settings, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    save_settings_internal(&conn, settings)
}

// ----------------------------------------------------------------------------
// ITEMS & INVENTORY COMMANDS
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn list_items(
    search: Option<String>,
    category: Option<String>,
    godown: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<Item>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut query = "SELECT id, name, sku, barcode, category, unit, purchase_price,
                            sale_price, stock_quantity, min_stock_alert, godown, created_at,
                            size, brand, tax_rate
                     FROM items WHERE 1=1".to_string();

    let mut param_values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(s) = search
        && !s.trim().is_empty() {
            query.push_str(" AND (name LIKE ? ESCAPE '\\' OR sku LIKE ? ESCAPE '\\' OR barcode LIKE ? ESCAPE '\\')");
            let pattern = format!("%{}%", escape_like_pattern(s.trim()));
            param_values.push(Box::new(pattern.clone()));
            param_values.push(Box::new(pattern.clone()));
            param_values.push(Box::new(pattern));
        }

    if let Some(c) = category
        && !c.trim().is_empty() && c != "All" {
            query.push_str(" AND category = ?");
            param_values.push(Box::new(c));
        }

    if let Some(g) = godown
        && !g.trim().is_empty() && g != "All" {
            query.push_str(" AND godown = ?");
            param_values.push(Box::new(g));
        }

    query.push_str(&format!(" ORDER BY name ASC LIMIT {}", MAX_LIST_LIMIT));

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let slice_params: Vec<&dyn rusqlite::ToSql> = param_values.iter().map(|b| b.as_ref()).collect();

    let rows = stmt
        .query_map(&slice_params[..], |row| {
            Ok(Item {
                id: row.get(0)?,
                name: row.get(1)?,
                sku: row.get(2)?,
                barcode: row.get(3)?,
                category: row.get(4)?,
                unit: row.get(5)?,
                purchase_price: row.get(6)?,
                sale_price: row.get(7)?,
                stock_quantity: row.get(8)?,
                min_stock_alert: row.get(9)?,
                godown: row.get(10)?,
                created_at: row.get(11)?,
                size: row.get::<_, Option<String>>(12).unwrap_or(None),
                brand: row.get::<_, Option<String>>(13).unwrap_or(None),
                tax_rate: row.get::<_, Option<f64>>(14).unwrap_or(None),
            })
        })
        .map_err(|e| e.to_string())?;

    let mut items = Vec::new();
    for item in rows {
        items.push(item.map_err(|e| e.to_string())?);
    }
    Ok(items)
}

#[tauri::command]
pub fn save_item(item: Item, state: State<'_, Mutex<AppState>>) -> Result<Item, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    save_item_internal(&conn, item).inspect(|_| crate::notifications::wake())
}

pub fn save_item_internal(conn: &Connection, mut item: Item) -> Result<Item, String> {

    if item.id.is_empty() {
        item.id = Uuid::new_v4().to_string();
        item.created_at = Local::now().to_rfc3339();

        conn.execute(
            "INSERT INTO items (id, name, sku, barcode, category, unit,
                                purchase_price, sale_price, stock_quantity,
                                min_stock_alert, godown, created_at,
                                size, brand, tax_rate)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                item.id,
                item.name,
                item.sku,
                item.barcode,
                item.category,
                item.unit,
                item.purchase_price,
                item.sale_price,
                item.stock_quantity,
                item.min_stock_alert,
                item.godown,
                item.created_at,
                item.size,
                item.brand,
                item.tax_rate,
            ],
        )
        .map_err(|e| e.to_string())?;

        // Stock movement entry
        if item.stock_quantity != 0.0 {
            conn.execute(
                "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                              quantity_after, movement_type, reference_id,
                                              timestamp, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    Uuid::new_v4().to_string(),
                    item.id,
                    item.name,
                    item.stock_quantity,
                    item.stock_quantity,
                    "OPENING",
                    "OPENING_STOCK",
                    Local::now().to_rfc3339(),
                    "Opening stock initialized",
                ],
            )
            .ok();
        }

        DatabaseManager::log_audit(
            conn,
            "CREATE",
            "ITEM",
            &item.id,
            &format!("Created product {}", item.name),
        )
        .ok();
    } else {
        // Stock is adjusted through adjust_stock, never through a stale catalog form.
        conn.execute(
            "UPDATE items SET
                name = ?1, sku = ?2, barcode = ?3, category = ?4, unit = ?5,
                purchase_price = ?6, sale_price = ?7,
                min_stock_alert = ?8, godown = ?9, size = ?10, brand = ?11, tax_rate = ?12
             WHERE id = ?13",
            params![
                item.name,
                item.sku,
                item.barcode,
                item.category,
                item.unit,
                item.purchase_price,
                item.sale_price,
                item.min_stock_alert,
                item.godown,
                item.size,
                item.brand,
                item.tax_rate,
                item.id,
            ],
        )
        .map_err(|e| e.to_string())?;

        item.stock_quantity = conn.query_row("SELECT stock_quantity FROM items WHERE id=?1", [&item.id], |r| r.get(0))
            .map_err(|e| e.to_string())?;

        DatabaseManager::log_audit(
            conn,
            "UPDATE",
            "ITEM",
            &item.id,
            &format!("Updated product {}", item.name),
        )
        .ok();
    }

    Ok(item)
}

pub fn try_ensure_primary_bank_account(conn: &Connection) -> Result<String, String> {
    match conn.query_row(
        "SELECT id FROM bank_accounts WHERE is_primary = 1 LIMIT 1",
        [],
        |r| r.get::<_, String>(0),
    ) {
        Ok(id) => return Ok(id),
        Err(rusqlite::Error::QueryReturnedNoRows) => {}
        Err(e) => return Err(format!("Failed querying primary bank account: {}", e)),
    }
    match conn.query_row(
        "SELECT id FROM bank_accounts ORDER BY created_at ASC LIMIT 1",
        [],
        |r| r.get::<_, String>(0),
    ) {
        Ok(id) => {
            conn.execute(
                "UPDATE bank_accounts SET is_primary = 1 WHERE id = ?1",
                params![id],
            )
            .map_err(|e| format!("Failed promoting primary bank account: {}", e))?;
            return Ok(id);
        }
        Err(rusqlite::Error::QueryReturnedNoRows) => {}
        Err(e) => return Err(format!("Failed querying bank accounts: {}", e)),
    }
    let now = Local::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
         VALUES ('BANK-PRIMARY', 'Primary Operating Account', 'Commercial Bank', '0001', 0.0, 1, ?1)",
        params![now],
    )
    .map_err(|e| format!("Failed creating primary bank account: {}", e))?;
    Ok("BANK-PRIMARY".to_string())
}

pub fn ensure_primary_bank_account(conn: &Connection) -> String {
    match try_ensure_primary_bank_account(conn) {
        Ok(id) => id,
        Err(err) => {
            eprintln!("[LynTerminal Warning] {}", err);
            "BANK-PRIMARY".to_string()
        }
    }
}

pub fn delete_item_internal(conn: &Connection, id: &str) -> Result<bool, String> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err("Item ID is required.".into());
    }

    let inv_refs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM invoice_items WHERE item_id = ?1",
            params![trimmed],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if inv_refs > 0 {
        return Err(
            "Cannot delete product: it is referenced by existing invoices/bills.".into(),
        );
    }

    let gst_refs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM gst_invoice_items WHERE item_id = ?1",
            params![trimmed],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if gst_refs > 0 {
        return Err(
            "Cannot delete product: it is referenced by existing GST invoices.".into(),
        );
    }

    let mov_refs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stock_movements WHERE item_id = ?1",
            params![trimmed],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    if mov_refs > 0 {
        return Err(
            "Cannot delete product: it has historical stock movements and audit records.".into(),
        );
    }

    conn.execute("DELETE FROM items WHERE id = ?1", params![trimmed])
        .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(conn, "DELETE", "ITEM", trimmed, "Deleted product").ok();

    Ok(true)
}

#[tauri::command]
pub fn delete_item(id: String, state: State<'_, Mutex<AppState>>) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    delete_item_internal(&conn, &id)
}

#[tauri::command]
pub fn adjust_stock(
    item_id: String,
    adjustment: f64,
    reason: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Item, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    let (name, current_stock): (String, f64) = tx
        .query_row(
            "SELECT name, stock_quantity FROM items WHERE id = ?1",
            params![item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| e.to_string())?;

    if !adjustment.is_finite() {
        return Err("Stock adjustment must be a valid finite number.".to_string());
    }
    let new_stock = current_stock + adjustment;
    if new_stock < -0.0001 {
        return Err(format!(
            "Cannot reduce stock below 0 for '{}' (available: {}, requested change: {}).",
            name, current_stock, adjustment
        ));
    }
    let new_stock = if new_stock.abs() < 0.000001 { 0.0 } else { new_stock };

    tx.execute(
        "UPDATE items SET stock_quantity = ?1 WHERE id = ?2",
        params![new_stock, item_id],
    )
    .map_err(|e| e.to_string())?;

    let movement_type = if adjustment >= 0.0 { "ADJUSTMENT_ADD" } else { "ADJUSTMENT_REDUCE" };
    tx.execute(
        "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                      quantity_after, movement_type, reference_id,
                                      timestamp, notes)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            Uuid::new_v4().to_string(),
            item_id,
            name,
            adjustment,
            new_stock,
            movement_type,
            "MANUAL_ADJUSTMENT",
            Local::now().to_rfc3339(),
            reason,
        ],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        &tx,
        "ADJUST",
        "STOCK",
        &item_id,
        &format!("Adjusted {} by {} (New: {}) - {}", name, adjustment, new_stock, reason),
    )
    .ok();

    tx.commit().map_err(|e| e.to_string())?;

    crate::notifications::wake();
    // Return updated item
    let updated_item = conn
        .query_row(
            "SELECT id, name, sku, barcode, category, unit, purchase_price,
                    sale_price, stock_quantity, min_stock_alert, godown, created_at,
                    size, brand, tax_rate
             FROM items WHERE id = ?1",
            params![item_id],
            |row| {
                Ok(Item {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    sku: row.get(2)?,
                    barcode: row.get(3)?,
                    category: row.get(4)?,
                    unit: row.get(5)?,
                    purchase_price: row.get(6)?,
                    sale_price: row.get(7)?,
                    stock_quantity: row.get(8)?,
                    min_stock_alert: row.get(9)?,
                    godown: row.get(10)?,
                    created_at: row.get(11)?,
                    size: row.get::<_, Option<String>>(12).unwrap_or(None),
                    brand: row.get::<_, Option<String>>(13).unwrap_or(None),
                    tax_rate: row.get::<_, Option<f64>>(14).unwrap_or(None),
                })
            },
        )
        .map_err(|e| e.to_string())?;

    Ok(updated_item)
}

#[tauri::command]
pub fn get_stock_movements(
    item_id: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<StockMovement>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut query = "SELECT id, item_id, item_name, change_quantity, quantity_after,
                            movement_type, reference_id, timestamp, notes
                     FROM stock_movements WHERE 1=1".to_string();

    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    if let Some(id) = item_id
        && !id.is_empty() {
            query.push_str(" AND item_id = ?");
            params_vec.push(Box::new(id));
        }

    query.push_str(" ORDER BY timestamp DESC LIMIT 200");

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let slice: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();

    let rows = stmt
        .query_map(&slice[..], |row| {
            Ok(StockMovement {
                id: row.get(0)?,
                item_id: row.get(1)?,
                item_name: row.get(2)?,
                change_quantity: row.get(3)?,
                quantity_after: row.get(4)?,
                movement_type: row.get(5)?,
                reference_id: row.get(6)?,
                timestamp: row.get(7)?,
                notes: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut result = Vec::new();
    for row in rows {
        result.push(row.map_err(|e| e.to_string())?);
    }
    Ok(result)
}

// ----------------------------------------------------------------------------
// PARTIES COMMANDS (Customers & Vendors)
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn list_parties(
    party_type: Option<String>,
    search: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<Party>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut query = "SELECT id, name, party_type, phone, email, address,
                            tax_number, opening_balance, current_balance, created_at
                     FROM parties WHERE 1=1".to_string();

    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(pt) = party_type
        && !pt.is_empty() && pt != "ALL" {
            query.push_str(" AND party_type = ?");
            params_vec.push(Box::new(pt));
        }

    if let Some(s) = search
        && !s.trim().is_empty() {
            query.push_str(" AND (name LIKE ? ESCAPE '\\' OR phone LIKE ? ESCAPE '\\' OR email LIKE ? ESCAPE '\\')");
            let pattern = format!("%{}%", escape_like_pattern(s.trim()));
            params_vec.push(Box::new(pattern.clone()));
            params_vec.push(Box::new(pattern.clone()));
            params_vec.push(Box::new(pattern));
        }

    query.push_str(&format!(" ORDER BY name ASC LIMIT {}", MAX_LIST_LIMIT));

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let slice: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();

    let rows = stmt
        .query_map(&slice[..], |row| {
            Ok(Party {
                id: row.get(0)?,
                name: row.get(1)?,
                party_type: row.get(2)?,
                phone: row.get(3)?,
                email: row.get(4)?,
                address: row.get(5)?,
                tax_number: row.get(6)?,
                opening_balance: row.get(7)?,
                current_balance: row.get(8)?,
                created_at: row.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut parties = Vec::new();
    for p in rows {
        parties.push(p.map_err(|e| e.to_string())?);
    }
    Ok(parties)
}

#[tauri::command]
pub fn save_party(party: Party, state: State<'_, Mutex<AppState>>) -> Result<Party, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    save_party_internal(&conn, party)
}

pub fn save_party_internal(conn: &Connection, mut party: Party) -> Result<Party, String> {

    if party.id.is_empty() {
        party.id = Uuid::new_v4().to_string();
        party.created_at = Local::now().to_rfc3339();
        if party.current_balance == 0.0 && party.opening_balance != 0.0 {
            if party.party_type == "VENDOR" && party.opening_balance > 0.0 {
                party.current_balance = -party.opening_balance.abs();
            } else {
                party.current_balance = party.opening_balance;
            }
        } else if party.party_type == "VENDOR" && party.opening_balance > 0.0 && party.current_balance > 0.0 {
            // Ensure new vendor opening payables are never accidentally stored with customer positive sign
            if (party.current_balance - party.opening_balance).abs() < 0.01 {
                party.current_balance = -party.opening_balance.abs();
            }
        }

        conn.execute(
            "INSERT INTO parties (id, name, party_type, phone, email, address,
                                 tax_number, opening_balance, current_balance, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                party.id,
                party.name,
                party.party_type,
                party.phone,
                party.email,
                party.address,
                party.tax_number,
                party.opening_balance,
                party.current_balance,
                party.created_at,
            ],
        )
        .map_err(|e| e.to_string())?;

        DatabaseManager::log_audit(
            conn,
            "CREATE",
            "PARTY",
            &party.id,
            &format!("Created {} ({})", party.name, party.party_type),
        )
        .ok();
    } else {
        let (opening, kind): (f64, String) = conn.query_row(
            "SELECT opening_balance, party_type FROM parties WHERE id = ?1",
            params![party.id], |r| Ok((r.get(0)?, r.get(1)?)),
        ).map_err(|e| e.to_string())?;
        let signed_opening = |amount: f64, kind: &str| {
            if kind == "VENDOR" && amount > 0.0 { -amount } else { amount }
        };
        let opening_delta = signed_opening(party.opening_balance, &party.party_type)
            - signed_opening(opening, &kind);
        conn.execute(
            "UPDATE parties SET
                name = ?1, party_type = ?2, phone = ?3, email = ?4,
                address = ?5, tax_number = ?6, opening_balance = ?7, current_balance = current_balance + ?8
             WHERE id = ?9",
            params![
                party.name,
                party.party_type,
                party.phone,
                party.email,
                party.address,
                party.tax_number,
                party.opening_balance,
                opening_delta,
                party.id,
            ],
        )
        .map_err(|e| e.to_string())?;
        party.current_balance = conn.query_row("SELECT current_balance FROM parties WHERE id=?1", [&party.id], |r| r.get(0))
            .map_err(|e| e.to_string())?;

        DatabaseManager::log_audit(
            conn,
            "UPDATE",
            "PARTY",
            &party.id,
            &format!("Updated party details for {}", party.name),
        )
        .ok();
    }

    Ok(party)
}

#[tauri::command]
pub fn delete_party(id: String, state: State<'_, Mutex<AppState>>) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    let has_nonzero_balance: bool = tx
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM parties
                WHERE id = ?1
                  AND (ABS(COALESCE(opening_balance, 0.0)) > 0.005
                       OR ABS(COALESCE(current_balance, 0.0)) > 0.005)
            )",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed checking party balance before delete: {}", e))?;

    if has_nonzero_balance {
        return Err(
            "Cannot delete contact with a non-zero opening or current balance. Record a settlement or write-off first."
                .to_string(),
        );
    }

    let has_history: bool = tx
        .query_row(
            "SELECT (
                EXISTS(SELECT 1 FROM invoices WHERE party_id = ?1)
                OR EXISTS(SELECT 1 FROM payments WHERE party_id = ?1)
                OR EXISTS(SELECT 1 FROM bill_settlements WHERE party_id = ?1)
                OR EXISTS(SELECT 1 FROM purchase_returns WHERE party_id = ?1)
                OR EXISTS(SELECT 1 FROM estimates WHERE party_id = ?1)
            )",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed checking party history before delete: {}", e))?;

    if has_history {
        return Err(
            "Cannot delete contact with historical invoices, payments, settlements, returns, or quotations. Keep the record to preserve ledger integrity."
                .to_string(),
        );
    }

    tx.execute("DELETE FROM gst_parties WHERE party_id = ?1", params![id])
        .map_err(|e| format!("Failed deleting GST party metadata: {}", e))?;
    let deleted = tx.execute("DELETE FROM parties WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if deleted != 1 {
        return Err("Selected contact does not exist.".to_string());
    }

    DatabaseManager::log_audit(&tx, "DELETE", "PARTY", &id, "Deleted party")
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

// ----------------------------------------------------------------------------
// INVOICES & BILLING COMMANDS
// ----------------------------------------------------------------------------

pub(crate) fn next_sequence_number(conn: &rusqlite::Connection, table: &str, col: &str, prefix: &str) -> i64 {
    let sql = match (table, col) {
        ("invoices", "invoice_number") => "SELECT invoice_number FROM invoices WHERE invoice_number LIKE ?1 || '%'",
        ("purchase_returns", "return_number") => "SELECT return_number FROM purchase_returns WHERE return_number LIKE ?1 || '%'",
        ("estimates", "estimate_number") => "SELECT estimate_number FROM estimates WHERE estimate_number LIKE ?1 || '%'",
        ("purchase_orders", "po_number") => "SELECT po_number FROM purchase_orders WHERE po_number LIKE ?1 || '%'",
        ("salary_payments", "voucher_number") => "SELECT voucher_number FROM salary_payments WHERE voucher_number LIKE ?1 || '%'",
        ("items", "sku") => "SELECT sku FROM items WHERE sku LIKE ?1 || '%'",
        ("items", "barcode") => "SELECT barcode FROM items WHERE barcode LIKE ?1 || '%'",
        ("recurring_bills", "id") => "SELECT id FROM recurring_bills WHERE id LIKE ?1 || '%'",
        ("employees", "id") => "SELECT id FROM employees WHERE id LIKE ?1 || '%'",
        _ => return 1,
    };
    let mut max_n: i64 = 0;
    if let Ok(mut stmt) = conn.prepare(sql)
        && let Ok(rows) = stmt.query_map(params![prefix], |r| r.get::<_, String>(0)) {
            for val in rows.flatten() {
                if let Some(rest) = val.strip_prefix(prefix) {
                    let trimmed = rest.trim();
                    if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit())
                        && let Ok(n) = trimmed.parse::<i64>()
                            && n > max_n {
                                max_n = n;
                            }
                }
            }
        }
    let persisted: i64 = conn.query_row(
        "SELECT last_number FROM document_sequences WHERE table_name=?1 AND column_name=?2 AND prefix=?3",
        params![table, col, prefix], |r| r.get(0),
    ).unwrap_or(0);
    max_n.max(persisted) + 1
}

pub fn reserve_sequence_number(conn: &Connection, table: &str, col: &str, prefix: &str) -> Result<i64, String> {
    let next = next_sequence_number(conn, table, col, prefix);
    conn.query_row(
        "INSERT INTO document_sequences (table_name,column_name,prefix,last_number) VALUES (?1,?2,?3,?4)
         ON CONFLICT (table_name,column_name,prefix) DO UPDATE
         SET last_number=MAX(document_sequences.last_number+1,excluded.last_number)
         RETURNING last_number",
        params![table, col, prefix, next], |r| r.get(0),
    ).map_err(|e| e.to_string())
}

pub fn create_invoice_internal(
    conn: &mut rusqlite::Connection,
    payload: InvoicePayload,
) -> Result<InvoiceDetail, String> {
    create_invoice_with_handle_internal(conn, payload, None)
}

fn create_invoice_with_handle_internal(
    conn: &mut rusqlite::Connection,
    mut payload: InvoicePayload,
    app_handle: Option<&tauri::AppHandle>,
) -> Result<InvoiceDetail, String> {
    validate_quotation_or_debit_note_items(&payload.items)?;
    if payload.items.len() > MAX_INVOICE_ITEMS {
        return Err(format!("Invoice cannot contain more than {} line items.", MAX_INVOICE_ITEMS));
    }
    payload.invoice_date = validate_iso_date(&payload.invoice_date, "Invoice date")?;
    if payload.due_date.trim().is_empty() {
        payload.due_date = payload.invoice_date.clone();
    } else {
        payload.due_date = validate_iso_date(&payload.due_date, "Due date")?;
    }
    let valid_money = [payload.subtotal, payload.discount_amount, payload.gross_discount_amount,
        payload.tax_amount, payload.total_amount]
        .iter().all(|v| v.is_finite() && *v >= 0.0);
    if !valid_money || !payload.paid_amount.is_finite() || !payload.discount_percent.is_finite()
        || !(0.0..=100.0).contains(&payload.discount_percent)
        || payload.discount_amount > payload.subtotal + 0.01 {
        return Err("Invoice totals must be finite and nonnegative".into());
    }
    payload.paid_amount = payload.paid_amount.max(0.0);
    if payload.paid_amount > payload.total_amount + 0.01 {
        return Err("Paid amount exceeds invoice total".into());
    }
    validate_explicit_payment_split(&payload.payment_method, payload.paid_amount)?;
    let tax_mode: String = conn.query_row("SELECT COALESCE(tax_mode, 'EXCLUSIVE') FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "EXCLUSIVE".into());
    let currency: String = conn.query_row("SELECT currency_code FROM settings WHERE id=1", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let scale = 10_f64.powi(crate::printer::currency_decimals(&currency) as i32);
    let round_money = |amount: f64| (amount * scale).round() / scale;
    let exclusive_subtotal: f64 = payload.items.iter().map(|it| it.line_total).sum();
    let inclusive_subtotal: f64 = payload.items.iter().map(|it| it.line_total / (1.0 + it.tax_rate / 100.0)).sum();
    let inclusive = payload.invoice_type != "PURCHASE" && if (exclusive_subtotal - inclusive_subtotal).abs() <= 0.01 {
        tax_mode.eq_ignore_ascii_case("INCLUSIVE")
    } else {
        (inclusive_subtotal - payload.subtotal).abs() < (exclusive_subtotal - payload.subtotal).abs()
    };
    for it in &payload.items {
        let expected = it.quantity * it.unit_price * (1.0 - it.discount_percent / 100.0);
        let taxed = expected * (1.0 + it.tax_rate / 100.0);
        if (it.line_total - round_money(expected)).abs() > 0.05 && (it.line_total - round_money(taxed)).abs() > 0.05 {
            return Err(format!("Invoice line total does not match quantity and price for {}", it.item_name));
        }
    }
    let base_sum: f64 = payload.items.iter().map(|it| {
        if inclusive { it.line_total / (1.0 + it.tax_rate / 100.0) } else { it.line_total }
    }).sum();
    let tolerance = 0.05 + payload.items.len() as f64 * 0.02;
    if (round_money(base_sum) - payload.subtotal).abs() > tolerance
        || (payload.subtotal - payload.discount_amount + payload.tax_amount - payload.total_amount).abs() > tolerance {
        return Err("Invoice totals do not match line items".into());
    }
    let gross_sum: f64 = payload.items.iter().map(|it| {
        if inclusive { it.line_total } else { it.line_total * (1.0 + it.tax_rate / 100.0) }
    }).sum();
    let discount_factor = if payload.gross_discount_amount > 0.0 && gross_sum > 0.0 {
        (1.0 - payload.gross_discount_amount / gross_sum).clamp(0.0, 1.0)
    } else if payload.subtotal > 0.0 { (payload.subtotal - payload.discount_amount) / payload.subtotal } else { 1.0 };
    let expected_tax: f64 = payload.items.iter().map(|it| {
        let base = if inclusive { it.line_total / (1.0 + it.tax_rate / 100.0) } else { it.line_total };
        base * it.tax_rate / 100.0 * discount_factor
    }).sum();
    let expected_tax = if inclusive {
        let payable = round_money(gross_sum * discount_factor);
        payable - round_money(payable - expected_tax)
    } else {
        round_money(gross_sum * discount_factor)
            - (round_money(base_sum) - round_money(base_sum * (1.0 - discount_factor)))
    };
    if (expected_tax - payload.tax_amount).abs() > tolerance {
        return Err("Invoice tax does not match line items".into());
    }
    if payload.gross_discount_amount > 0.0 {
        let gross_before_bill_discount = base_sum + payload.items.iter().map(|it| {
            let base = if inclusive { it.line_total / (1.0 + it.tax_rate / 100.0) } else { it.line_total };
            base * it.tax_rate / 100.0
        }).sum::<f64>();
        if (round_money(gross_before_bill_discount - payload.gross_discount_amount) - payload.total_amount).abs() > tolerance {
            return Err("Gross discount does not match invoice lines".into());
        }
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if let Some(existing_id) =
        lookup_idempotent_entity(&tx, payload.idempotency_key.as_deref(), "INVOICE")?
    {
        return get_invoice_detail_internal(&tx, &existing_id);
    }

    let invoice_id = Uuid::new_v4().to_string();
    let now = Local::now().to_rfc3339();

    // Determine invoice number sequentially based on max numeric suffix
    let prefix: String = tx
        .query_row(
            "SELECT invoice_prefix FROM settings WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or_else(|_| "INV-".into());

    let next_num = reserve_sequence_number(&tx, "invoices", "invoice_number", &prefix)?;
    let invoice_number = format!("{}{:05}", prefix, next_num);

    let status = if payload.paid_amount >= payload.total_amount - 0.001 {
        "PAID"
    } else if payload.paid_amount > 0.0 {
        "PARTIAL"
    } else if payload.payment_method.to_lowercase().contains("credit") || payload.notes.to_lowercase().contains("credit") {
        "CREDIT"
    } else {
        "UNPAID"
    };

    // Validate party_id against parties table to ensure foreign key safety (reject unknown IDs explicitly)
    let valid_party_id: Option<String> = match payload.party_id.as_deref().map(str::trim) {
        Some(pid) if !pid.is_empty() => {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM parties WHERE id = ?1)",
                    params![pid],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists {
                Some(pid.to_string())
            } else {
                return Err("Selected party does not exist".into());
            }
        }
        _ => None,
    };
    if valid_party_id.is_none() && to_paise(payload.paid_amount) < to_paise(payload.total_amount) {
        return Err("Select a party for unpaid or partial credit invoices".into());
    }

    let effective_bank_id: String = if payload.paid_amount > 0.0 {
        let (_, bank_part) = parse_payment_liquidity(&payload.payment_method, payload.paid_amount);
        if bank_part > 0.0 {
            match payload
                .bank_account_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(bid) => bid.to_string(),
                None => try_ensure_primary_bank_account(&tx)?,
            }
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

    tx.execute(
        "INSERT INTO invoices (id, invoice_number, invoice_type, party_id,
                              party_name, invoice_date, due_date, subtotal,
                              discount_amount, tax_amount, total_amount, paid_amount,
                              status, payment_method, notes, created_at, reference, bank_account_id,
                              gross_discount_amount, discount_percent, tax_mode, tax_preset)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22)",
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
            payload.tax_amount,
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

    let mut created_items = Vec::new();

    for item_payload in payload.items {
        let item_line_id = Uuid::new_v4().to_string();

        // Validate item_id against items table to guarantee foreign key integrity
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

        tx.execute(
            "INSERT INTO invoice_items (id, invoice_id, item_id, item_name,
                                        quantity, unit, unit_price, discount_percent,
                                        tax_rate, line_total, is_additional_charge, cost_price, cost_price_known, brand, size)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13, ?14)",
            params![
                item_line_id,
                invoice_id,
                valid_item_id,
                item_payload.item_name,
                item_payload.quantity,
                item_payload.unit,
                item_payload.unit_price,
                item_payload.discount_percent,
                item_payload.tax_rate,
                item_payload.line_total,
                item_payload.is_additional_charge,
                cost_price,
                brand,
                size,
            ],
        )
        .map_err(|e| e.to_string())?;

        // Update inventory & record stock movements only if item genuinely exists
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
                    "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                                  quantity_after, movement_type, reference_id,
                                                  timestamp, notes)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        Uuid::new_v4().to_string(),
                        it_id,
                        item_payload.item_name,
                        -item_payload.quantity,
                        current,
                        "SALE",
                        invoice_number,
                        now,
                        format!("Invoice #{}", invoice_number),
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
                // Allocate header-level discount proportionally into received unit cost and dilute WAC
                // whenever recv_qty > 0.0 (including zero-cost bonus stock).
                let header_disc_factor = if payload.discount_amount > 0.0 && payload.subtotal > 0.0 {
                    ((payload.subtotal - payload.discount_amount) / payload.subtotal).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let eff_unit_cost = (item_payload.unit_price
                    * (1.0 - (item_payload.discount_percent / 100.0).clamp(0.0, 1.0))
                    * header_disc_factor)
                    .max(0.0);
                let new_cost = if recv_qty > 0.0 {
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
                    "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                                  quantity_after, movement_type, reference_id,
                                                  timestamp, notes)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        Uuid::new_v4().to_string(),
                        it_id,
                        item_payload.item_name,
                        item_payload.quantity,
                        current,
                        "PURCHASE",
                        invoice_number,
                        now,
                        format!("Bill #{}", invoice_number),
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        created_items.push(InvoiceItem {
            brand,
            size,
            id: item_line_id,
            invoice_id: invoice_id.clone(),
            item_id: valid_item_id,
            item_name: item_payload.item_name,
            quantity: item_payload.quantity,
            unit: item_payload.unit,
            unit_price: item_payload.unit_price,
            discount_percent: item_payload.discount_percent,
            tax_rate: item_payload.tax_rate,
            line_total: item_payload.line_total,
            is_additional_charge: item_payload.is_additional_charge,
        });
    }

    // Update party balance & record payment only if party genuinely exists
    if let Some(ref p_id) = valid_party_id {
        let unpaid = payload.total_amount - payload.paid_amount;
        if payload.invoice_type == "SALE" {
            // Customer owes unpaid portion
            tx.execute(
                "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
                params![unpaid, p_id],
            )
            .map_err(|e| e.to_string())?;

            if payload.paid_amount > 0.0 {
                let payment_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO payments (id, invoice_id, party_id, party_name,
                                          amount, payment_type, payment_method,
                                          payment_date, reference, notes, bank_account_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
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
                        format!("Payment for Sale #{}", invoice_number),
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
            // We owe vendor unpaid portion
            tx.execute(
                "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                params![unpaid, p_id],
            )
            .map_err(|e| e.to_string())?;

            if payload.paid_amount > 0.0 {
                let payment_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO payments (id, invoice_id, party_id, party_name,
                                          amount, payment_type, payment_method,
                                          payment_date, reference, notes, bank_account_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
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
                        format!("Payment for Purchase #{}", invoice_number),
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
        }
    }

    // Update bank account balance when invoice involves bank/digital tender
    if payload.paid_amount > 0.0 {
        let (_, bank_part) = parse_payment_liquidity(&payload.payment_method, payload.paid_amount);
        if bank_part > 0.0 {
            let bank_delta = if payload.invoice_type == "SALE" {
                bank_part
            } else if payload.invoice_type == "PURCHASE" {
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

    let audit_currency: String = tx
        .query_row("SELECT currency_symbol FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "$".into());

    crate::ledger::capture(&tx, &invoice_id)?;
    DatabaseManager::log_audit(
        &tx,
        "CREATE",
        "INVOICE",
        &invoice_id,
        &format!("Created {} #{} for {}{:.2}", payload.invoice_type, invoice_number, audit_currency, payload.total_amount),
    )
    .map_err(|e| e.to_string())?;

    record_idempotent_entity(
        &tx,
        payload.idempotency_key.as_deref(),
        "INVOICE",
        &invoice_id,
        &now,
    )?;

    tx.commit().map_err(|e| e.to_string())?;

    let invoice_detail = InvoiceDetail {
        invoice: Invoice {
            id: invoice_id,
            invoice_number,
            invoice_type: payload.invoice_type.clone(),
            party_id: valid_party_id.clone(),
            party_name: payload.party_name.clone(),
            invoice_date: payload.invoice_date,
            due_date: payload.due_date,
            subtotal: payload.subtotal,
            discount_amount: payload.discount_amount,
            gross_discount_amount: payload.gross_discount_amount,
            discount_percent: payload.discount_percent,
            tax_amount: payload.tax_amount,
            total_amount: payload.total_amount,
            paid_amount: payload.paid_amount,
            status: status.to_string(),
            payment_method: payload.payment_method,
            notes: payload.notes,
            created_at: now,
            reference: payload.reference,
            tax_mode: inv_tax_mode,
            tax_preset: inv_tax_preset,
        },
        items: created_items,
    };

    // Automatically generate and store PDF bill in ~/Downloads/lynterminal/bills/<invoice_number>.pdf
    if payload.invoice_type == "SALE" {
        let settings = get_settings_internal(conn).unwrap_or_default();

        let party_address: String = if let Some(ref pid) = payload.party_id {
            conn.query_row(
                "SELECT address FROM parties WHERE id = ?1",
                params![pid],
                |r| r.get(0),
            )
            .unwrap_or_default()
        } else {
            String::new()
        };

        let _ = generate_and_save_invoice_pdf(&invoice_detail, &settings, &party_address);
    }

    // Atomic auto-backup after sale
    run_post_mutation_auto_backup(conn, app_handle, "Invoice");

    Ok(invoice_detail)
}

#[tauri::command]
pub fn create_invoice(
    payload: InvoicePayload,
    app_handle: tauri::AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<InvoiceDetail, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    if app.db.check_trial_expired()? {
        return Err("7-Day Free Trial has expired. Please acquire and activate a perpetual commercial license to issue new sales and invoices.".into());
    }
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    create_invoice_with_handle_internal(&mut conn, payload, Some(&app_handle))
}

#[tauri::command]
pub fn list_invoices(
    invoice_type: Option<String>,
    status: Option<String>,
    search: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<Invoice>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut query = "SELECT id, invoice_number, invoice_type, party_id, party_name,
                            invoice_date, due_date, subtotal, discount_amount,
                            tax_amount, total_amount, paid_amount, status,
                            payment_method, notes, created_at, reference,
                            gross_discount_amount, discount_percent,
                            COALESCE(tax_mode, ''), COALESCE(tax_preset, '')
                     FROM invoices WHERE 1=1".to_string();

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
            let pattern = format!("%{}%", escape_like_pattern(s.trim()));
            params_vec.push(Box::new(pattern.clone()));
            params_vec.push(Box::new(pattern));
        }

    query.push_str(&format!(" ORDER BY invoice_date DESC, created_at DESC LIMIT {}", MAX_LIST_LIMIT));

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let slice: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();

    let rows = stmt
        .query_map(&slice[..], |row| {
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
                reference: row.get::<_, Option<String>>(16).unwrap_or(None),
                gross_discount_amount: row.get(17)?,
                discount_percent: row.get(18)?,
                tax_mode: row.get(19)?,
                tax_preset: row.get(20)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut result = Vec::new();
    for inv in rows {
        result.push(inv.map_err(|e| e.to_string())?);
    }
    Ok(result)
}

pub fn lookup_idempotent_entity(
    conn: &rusqlite::Connection,
    key: Option<&str>,
    operation_type: &str,
) -> Result<Option<String>, String> {
    let clean = match key.map(str::trim).filter(|s| !s.is_empty()) {
        Some(k) if k.len() <= 128 => k,
        Some(_) => return Err("Invalid operation idempotency key.".into()),
        None => return Ok(None),
    };
    let existing = conn.query_row(
        "SELECT entity_id FROM operation_idempotency WHERE operation_id = ?1 AND operation_type = ?2",
        params![clean, operation_type],
        |r| r.get::<_, String>(0),
    );
    match existing {
        Ok(id) => Ok(Some(id)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("Failed checking idempotency key: {}", e)),
    }
}

pub fn record_idempotent_entity(
    tx: &rusqlite::Transaction<'_>,
    key: Option<&str>,
    operation_type: &str,
    entity_id: &str,
    now: &str,
) -> Result<(), String> {
    let clean = match key.map(str::trim).filter(|s| !s.is_empty()) {
        Some(k) if k.len() <= 128 => k,
        Some(_) => return Err("Invalid operation idempotency key.".into()),
        None => return Ok(()),
    };
    tx.execute(
        "INSERT INTO operation_idempotency (operation_id, operation_type, entity_id, created_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![clean, operation_type, entity_id, now],
    )
    .map_err(|e| format!("Failed recording operation idempotency key: {}", e))?;
    Ok(())
}

pub fn get_invoice_detail_internal(
    conn: &rusqlite::Connection,
    id: &str,
) -> Result<InvoiceDetail, String> {
    let invoice = conn
        .query_row(
            "SELECT id, invoice_number, invoice_type, party_id, party_name,
                    invoice_date, due_date, subtotal, discount_amount,
                    tax_amount, total_amount, paid_amount, status,
                    payment_method, notes, created_at, reference,
                    gross_discount_amount, discount_percent,
                    COALESCE(tax_mode, ''), COALESCE(tax_preset, '')
             FROM invoices WHERE id = ?1",
            params![id],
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
                    reference: row.get::<_, Option<String>>(16).unwrap_or(None),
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

    let item_rows = stmt
        .query_map(params![id], |row| {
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
        .map_err(|e| e.to_string())?;

    let mut items = Vec::new();
    for it in item_rows {
        items.push(it.map_err(|e| e.to_string())?);
    }

    Ok(InvoiceDetail { invoice, items })
}

#[tauri::command]
pub fn get_invoice(id: String, state: State<'_, Mutex<AppState>>) -> Result<LedgerInvoiceDetail, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    crate::ledger::get_ledger_invoice_internal(&conn, &id)
}

pub fn update_invoice_details_internal(
    conn: &mut Connection,
    id: &str,
    party_name: &str,
    due_date: &str,
    notes: &str,
) -> Result<(), String> {
    ensure_app_unlocked(conn)?;
    let name = party_name.trim();
    if name.is_empty() || name.chars().count() > 200 || notes.chars().count() > 2000 {
        return Err("Enter a billing name (up to 200 characters) and notes up to 2,000 characters.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let (number, date, old_due): (String, String, String) = tx.query_row(
        "SELECT invoice_number, invoice_date, due_date FROM invoices
         WHERE id = ?1 AND invoice_type IN ('SALE', 'PURCHASE')
           AND status NOT IN ('CANCELLED', 'RETURNED')",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => "This bill is unavailable or can no longer be edited.".to_string(),
        _ => e.to_string(),
    })?;
    if due_date != old_due {
        let due = chrono::NaiveDate::parse_from_str(due_date, "%Y-%m-%d")
            .map_err(|_| "Enter a valid due date.".to_string())?;
        if due.to_string() != due_date || due_date < date.get(..10).unwrap_or(&date) {
            return Err("Due date cannot precede the bill date.".into());
        }
    }
    // party_name is the printed snapshot. Never move a payment or a balance to another account.
    tx.execute(
        "UPDATE invoices SET party_name = ?1, due_date = ?2, notes = ?3, revision=revision+1, updated_at=CURRENT_TIMESTAMP WHERE id = ?4",
        params![name, due_date, notes.trim(), id],
    ).map_err(|e| e.to_string())?;
    DatabaseManager::log_audit(&tx, "UPDATE", "INVOICE", id, &format!("Edited billing details for {number}"))
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_invoice_details(
    id: String,
    party_name: String,
    due_date: String,
    notes: String,
    app_handle: tauri::AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    update_invoice_details_internal(&mut conn, &id, &party_name, &due_date, &notes)?;
    run_post_mutation_auto_backup(&conn, Some(&app_handle), "Bill edit");
    Ok(())
}

#[tauri::command]
pub fn delete_invoice(id: String, state: State<'_, Mutex<AppState>>) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    void_or_delete_invoice_internal(
        &mut conn,
        id,
        "CANCEL".to_string(),
        "Deleted invoice".to_string(),
    )
}

fn escape_pdf_str(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\n' | '\r' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            '₹' => out.push_str("Rs. "),
            '€' => out.push_str("EUR "),
            '£' => out.push_str("GBP "),
            '¥' => out.push_str("JPY "),
            '₱' => out.push_str("PHP "),
            '฿' => out.push_str("THB "),
            _ => out.push(' '),
        }
    }
    if !s.trim().is_empty() && out.trim().is_empty() {
        return "[Unicode Item — Use Print/Export PDF]".to_string();
    }
    out
}

fn pdf_currency_label(symbol: &str, code: &str) -> String {
    let trimmed = symbol.trim();
    if trimmed.is_empty() {
        return if code.trim().is_empty() {
            "$".into()
        } else {
            format!("{} ", code.trim())
        };
    }
    if trimmed == "₹" {
        return "Rs.".into();
    }
    if trimmed.is_ascii() {
        return trimmed.to_string();
    }
    if !code.trim().is_empty() {
        format!("{} ", code.trim())
    } else {
        "$".into()
    }
}

pub fn generate_native_invoice_pdf(
    detail: &InvoiceDetail,
    settings: &Settings,
    party_address: &str,
) -> Vec<u8> {
    render_invoice_pdf(detail, settings, party_address, None)
}

fn render_invoice_pdf(
    detail: &InvoiceDetail,
    settings: &Settings,
    party_address: &str,
    gst: Option<&crate::gst::GstInvoiceRecord>,
) -> Vec<u8> {
    let purchase = detail.invoice.invoice_type == "PURCHASE";
    let mut pages_content: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut y = 790.0;
    let dec = crate::printer::currency_decimals(&settings.currency_code);

    let store_name = if !settings.business_name.is_empty() {
        &settings.business_name
    } else {
        "LynTerminal Store"
    };
    let tagline = if !settings.tagline.is_empty() {
        &settings.tagline
    } else {
        "Commercial Retail & Management"
    };
    let currency_sym_owned = pdf_currency_label(&settings.currency_symbol, &settings.currency_code);
    let currency_sym = currency_sym_owned.as_str();
    let invoice_title = match detail.invoice.invoice_type.as_str() {
        "PURCHASE" => "PURCHASE BILL",
        "RETURN" => "CREDIT NOTE",
        _ if detail.invoice.tax_amount <= 0.001 => "BILL OF SUPPLY",
        _ => "TAX INVOICE",
    };

    // Header - Store Logo Emblem & Information
    let initial = store_name.chars().next().unwrap_or('L').to_uppercase().to_string();
    current.push_str(&format!(
        "0.1 0.1 0.1 rg\n40 {y_box:.1} 40 40 re f\n1 1 1 rg\nBT /F2 20 Tf 53 {y_text:.1} Td ({initial}) Tj ET\n",
        y_box = y - 26.0,
        y_text = y - 18.0,
        initial = escape_pdf_str(&initial)
    ));
    current.push_str(&format!(
        "0 0 0 rg\nBT /F2 15 Tf 90 {:.1} Td ({}) Tj ET\n",
        y, escape_pdf_str(store_name)
    ));
    current.push_str(&format!(
        "0 0 0 rg\nBT /F2 14 Tf 425 {:.1} Td ({}) Tj ET\n",
        y, invoice_title
    ));
    y -= 18.0;

    current.push_str(&format!(
        "0.4 0.4 0.4 rg\nBT /F1 9 Tf 90 {:.1} Td ({}) Tj ET\n",
        y, escape_pdf_str(tagline)
    ));
    current.push_str(&format!(
        "0 0.44 0.89 rg\nBT /F2 11 Tf 430 {:.1} Td ({}) Tj ET\n",
        y, escape_pdf_str(&detail.invoice.invoice_number)
    ));
    y -= 14.0;

    let contact_info = format!(
        "{} | Tel: {} | {}: {}",
        settings.address, settings.phone, settings.tax_name, settings.tax_id
    );
    current.push_str(&format!(
        "0.5 0.5 0.5 rg\nBT /F1 8 Tf 90 {:.1} Td ({}) Tj ET\n",
        y, escape_pdf_str(&contact_info)
    ));
    current.push_str(&format!(
        "0.5 0.5 0.5 rg\nBT /F1 8 Tf 430 {:.1} Td (Date: {} | Status: {}) Tj ET\n",
        y, escape_pdf_str(&bill_date(&detail.invoice.invoice_date)), escape_pdf_str(&detail.invoice.status)
    ));
    y -= 16.0;

    // Hairline divider
    current.push_str(&format!(
        "0.88 0.88 0.89 RG 0.5 w\n40 {:.1} m 555 {:.1} l S\n",
        y, y
    ));
    y -= 18.0;

    if purchase {
        let bill_no: String = detail.invoice.reference.as_deref().unwrap_or("").chars().take(34).collect();
        current.push_str(&format!("BT /F2 9 Tf 330 {y:.1} Td (Supplier Bill No. {}) Tj ET\n", escape_pdf_str(&bill_no)));
    }
    let customer_name = if !detail.invoice.party_name.is_empty() {
        &detail.invoice.party_name
    } else {
        "Walk-in Customer"
    };
    current.push_str(&format!(
        "0.5 0.5 0.5 rg\nBT /F2 8 Tf 40 {:.1} Td ({}:) Tj ET\n",
        y, if purchase { "SUPPLIER / FROM" } else { "BILLED TO" }
    ));
    current.push_str(&format!(
        "0 0 0 rg\nBT /F2 12 Tf 40 {:.1} Td ({}) Tj ET\n",
        y - 13.0, escape_pdf_str(customer_name)
    ));
    let address_line = if party_address.trim().is_empty() {
        format!("Method: {}", detail.invoice.payment_method)
    } else {
        format!("{} | Method: {}", party_address.trim(), detail.invoice.payment_method)
    };
    current.push_str(&format!(
        "0.5 0.5 0.5 rg\nBT /F1 8 Tf 40 {:.1} Td ({}) Tj ET\n",
        y - 24.0, escape_pdf_str(&address_line)
    ));
    y -= 38.0;

    let table_header = |y_pos: f64| -> String {
        let y_box = y_pos - 4.0;
        format!(
            "0.96 0.96 0.97 rg\n40 {y_box:.1} 515 18 re f\n0.88 0.88 0.89 RG 0.5 w\n40 {y_box:.1} 515 18 re S\n0.3 0.3 0.3 rg\nBT /F2 8 Tf 45 {y_pos:.1} Td (#) Tj ET\nBT /F2 8 Tf 75 {y_pos:.1} Td (ITEM DESCRIPTION) Tj ET\nBT /F2 8 Tf 310 {y_pos:.1} Td (UNIT PRICE) Tj ET\nBT /F2 8 Tf 405 {y_pos:.1} Td (QTY) Tj ET\nBT /F2 8 Tf 480 {y_pos:.1} Td (TOTAL) Tj ET\n",
            y_box = y_box,
            y_pos = y_pos
        )
    };

    current.push_str(&table_header(y));
    y -= 18.0;

    let charge_items: Vec<&InvoiceItem> = detail.items.iter().filter(|it| it.is_additional_charge).collect();
    for (idx, it) in detail.items.iter().filter(|it| !it.is_additional_charge).enumerate() {
        let description = [
            Some(it.item_name.as_str()), it.brand.as_deref(), it.size.as_deref(),
        ].into_iter().flatten().filter(|v| !v.trim().is_empty()).collect::<Vec<_>>().join(" - ");
        let names = wrap_text(&description, 38);
        let extra_height = names.len().saturating_sub(1) as f64 * 11.0;
        if y < 45.0 + extra_height {
            pages_content.push(std::mem::take(&mut current));
            y = 790.0;
            current.push_str(&format!(
                "0.5 0.5 0.5 rg\nBT /F1 8 Tf 40 {:.1} Td (Invoice {} - Continued) Tj ET\n",
                y, escape_pdf_str(&detail.invoice.invoice_number)
            ));
            y -= 16.0;
            current.push_str(&table_header(y));
            y -= 18.0;
        }

        let name_trimmed = names.first().map(String::as_str).unwrap_or("");
        for (index, line) in names.iter().enumerate().skip(1) {
            current.push_str(&format!(
                "0.3 0.3 0.3 rg\nBT /F1 8 Tf 75 {:.1} Td ({}) Tj ET\n",
                y - index as f64 * 11.0, escape_pdf_str(line)
            ));
        }
        let y_line = y - extra_height - 4.0;
        let price_str = bill_number(it.unit_price, dec);
        let tot_str = bill_number(if purchase { it.unit_price * it.quantity * (1.0 - it.discount_percent / 100.0) } else { it.line_total }, dec);
        current.push_str(&format!(
            "0.2 0.2 0.2 rg\nBT /F1 9 Tf 45 {y:.1} Td ({idx}) Tj ET\nBT /F2 9 Tf 75 {y:.1} Td ({name}) Tj ET\n0.4 0.4 0.4 rg\nBT /F1 9 Tf 310 {y:.1} Td ({curr}{price}) Tj ET\nBT /F1 9 Tf 405 {y:.1} Td ({qty} {unit}) Tj ET\n0 0 0 rg\nBT /F2 9 Tf 480 {y:.1} Td ({curr}{tot}) Tj ET\n0.92 0.92 0.93 RG 0.5 w\n40 {y_line:.1} m 555 {y_line:.1} l S\n",
            y = y,
            idx = idx + 1,
            name = escape_pdf_str(name_trimmed),
            curr = escape_pdf_str(currency_sym),
            price = price_str,
            qty = bill_quantity(it.quantity),
            unit = escape_pdf_str(&it.unit),
            tot = tot_str,
            y_line = y_line,
        ));
        y -= 18.0 + extra_height;
    }

    // Reserve the totals, balance and signature together above the bottom margin.
    if y < (if purchase { 265.0 } else { 195.0 }) + 14.0 * charge_items.len() as f64 {
        pages_content.push(std::mem::take(&mut current));
        y = 790.0;
    }

    y -= 12.0;
    current.push_str(&format!(
        "0.88 0.88 0.89 RG 0.75 w\n40 {:.1} m 555 {:.1} l S\n",
        y, y
    ));
    let show_tax_breakdown = detail.invoice.invoice_type != "SALE" || settings.show_tax_on_invoice;
    let eff_preset = if detail.invoice.tax_preset.trim().is_empty() {
        settings.tax_preset.as_str()
    } else {
        detail.invoice.tax_preset.as_str()
    };
    let eff_mode = if detail.invoice.tax_mode.trim().is_empty() {
        settings.tax_mode.as_str()
    } else {
        detail.invoice.tax_mode.as_str()
    };
    let tax_note = if detail.invoice.invoice_type == "SALE" && detail.invoice.tax_amount <= 0.001 && eff_preset == "NO_TAX" {
        "No tax charged (Unregistered / Tax-Exempt bill)."
    } else if detail.invoice.invoice_type == "SALE" && !settings.show_tax_on_invoice && eff_mode.eq_ignore_ascii_case("INCLUSIVE") && detail.invoice.tax_amount > 0.001 {
        "Applicable taxes included in item prices."
    } else { "" };
    if purchase {
        current.push_str(&format!("BT /F2 9 Tf 40 {:.1} Td (Purchase Cost before GST: {}{}) Tj ET\n",
            y - 16.0, escape_pdf_str(currency_sym), bill_number(detail.invoice.subtotal - detail.invoice.discount_amount, dec)));
    } else {
        current.push_str(&format!(
            "0.4 0.4 0.4 rg\nBT /F1 8 Tf 40 {:.1} Td (Terms: Returns accepted within 14 days with original receipt.) Tj ET\nBT /F1 8 Tf 40 {:.1} Td ({}) Tj ET\nBT /F1 8 Tf 40 {:.1} Td (*** VERIFIED LOCAL TRANSACTION - 100% SECURE & PRIVATE ***) Tj ET\n",
            y - 16.0, y - 27.0, escape_pdf_str(tax_note), y - 38.0
        ));
    }
    let mut note_y = y - 51.0;
    if !detail.invoice.due_date.is_empty() && detail.invoice.paid_amount < detail.invoice.total_amount {
        current.push_str(&format!(
            "BT /F2 8 Tf 40 {note_y:.1} Td (Due Date: {}) Tj ET\n",
            escape_pdf_str(&bill_date(&detail.invoice.due_date))
        ));
        note_y -= 12.0;
    }

    let has_gross_discount = !purchase && detail.invoice.gross_discount_amount >= 0.005;
    let has_charges = !charge_items.is_empty();
    let subtotal_shown = if !purchase && (has_gross_discount || has_charges) {
        detail.invoice.total_amount + detail.invoice.gross_discount_amount
    } else {
        detail.invoice.subtotal
    };
    let scale = 10_f64.powi(dec as i32);
    let charge_amounts: Vec<f64> = charge_items.iter().map(|it| {
        let amount = it.unit_price * it.quantity;
        let gross = if purchase || eff_mode.eq_ignore_ascii_case("INCLUSIVE") { amount } else { amount * (1.0 + it.tax_rate / 100.0) };
        (gross * scale).round() / scale
    }).collect();
    let items_total = (subtotal_shown - charge_amounts.iter().sum::<f64>()).max(0.0);
    let discount_shown = if has_gross_discount { detail.invoice.gross_discount_amount } else { detail.invoice.discount_amount };
    let discount_str = bill_number(discount_shown, dec);
    let tax_str = bill_number(detail.invoice.tax_amount, dec);
    let total_str = bill_number(detail.invoice.total_amount, dec);
    let paid_str = bill_number(detail.invoice.paid_amount, dec);

    let mut row_y = y - 14.0;
    if show_tax_breakdown {
        current.push_str(&format!(
            "0.3 0.3 0.3 rg\nBT /F1 9 Tf 360 {row_y:.1} Td ({}:) Tj ET\nBT /F1 9 Tf 455 {row_y:.1} Td ({}{}) Tj ET\n",
            if has_charges { "Items Total" } else if has_gross_discount { "Before Discount" } else { "Subtotal" },
            escape_pdf_str(currency_sym), bill_number(if has_charges { items_total } else { subtotal_shown }, dec)
        ));
        row_y -= 14.0;
    }
    for (it, amount) in charge_items.iter().zip(charge_amounts.iter()) {
        let label: String = it.item_name.chars().take(19).collect();
        current.push_str(&format!(
            "BT /F1 9 Tf 360 {row_y:.1} Td ({}:) Tj ET\nBT /F1 9 Tf 455 {row_y:.1} Td (+{}{}) Tj ET\n",
            escape_pdf_str(&label), escape_pdf_str(currency_sym), bill_number(*amount, dec)
        ));
        row_y -= 14.0;
    }
    if has_charges {
        current.push_str(&format!(
            "BT /F1 9 Tf 360 {row_y:.1} Td (Before Discount:) Tj ET\nBT /F1 9 Tf 455 {row_y:.1} Td ({}{}) Tj ET\n",
            escape_pdf_str(currency_sym), bill_number(subtotal_shown, dec)
        ));
        row_y -= 14.0;
    }
    if discount_shown >= 0.005 {
        let discount_label = if has_gross_discount { format!("Discount ({:.2}%):", detail.invoice.discount_percent) } else { "Discount:".into() };
        current.push_str(&format!(
            "BT /F1 9 Tf 360 {row_y:.1} Td ({}) Tj ET\nBT /F1 9 Tf 455 {row_y:.1} Td (-{}{}) Tj ET\n",
            discount_label, escape_pdf_str(currency_sym), discount_str
        ));
        row_y -= 14.0;
    }
    if purchase && let Some(g) = gst {
        for (label, value) in [("CGST", g.cgst_amount), ("SGST", g.sgst_amount), ("IGST", g.igst_amount),
            ("Cess", g.cess_amount), ("Round off", g.round_off)] {
            if value.abs() >= 0.005 {
                current.push_str(&format!("BT /F1 9 Tf 360 {row_y:.1} Td ({label}:) Tj ET\nBT /F1 9 Tf 455 {row_y:.1} Td ({}{}) Tj ET\n",
                    escape_pdf_str(currency_sym), bill_number(value, dec)));
                row_y -= 14.0;
            }
        }
        if g.is_reverse_charge {
            current.push_str(&format!("BT /F1 9 Tf 360 {row_y:.1} Td (Reverse charge) Tj ET\n"));
            row_y -= 14.0;
        }
    } else if show_tax_breakdown { current.push_str(&format!(
        "BT /F1 9 Tf 360 {row_y:.1} Td ({}:) Tj ET\nBT /F1 9 Tf 455 {row_y:.1} Td ({}{}) Tj ET\n",
        if purchase { "GST".into() } else if has_gross_discount || has_charges { format!("{} included", escape_pdf_str(&settings.tax_name)) } else { escape_pdf_str(&settings.tax_name) },
        escape_pdf_str(currency_sym), tax_str
    )); row_y -= 14.0; }
    current.push_str(&format!(
        "0.88 0.88 0.89 RG 0.5 w\n360 {:.1} m 555 {:.1} l S\n",
        row_y + 8.0, row_y + 8.0
    ));
    current.push_str(&format!(
        "0 0 0 rg\nBT /F2 12 Tf 360 {:.1} Td (Grand Total:) Tj ET\n0 0.44 0.89 rg\nBT /F2 11 Tf 455 {:.1} Td ({}{}) Tj ET\n",
        row_y - 6.0, row_y - 6.0, escape_pdf_str(currency_sym), total_str
    ));
    current.push_str(&format!(
        "0.4 0.4 0.4 rg\nBT /F1 9 Tf 360 {:.1} Td ({}:) Tj ET\nBT /F1 9 Tf 455 {:.1} Td ({}{}) Tj ET\n",
        row_y - 20.0, if purchase { "Paid to Supplier" } else { "Amount Paid" }, row_y - 20.0, escape_pdf_str(currency_sym), paid_str
    ));
    let due = detail.invoice.total_amount - detail.invoice.paid_amount;
    if purchase || (due > 0.0 && detail.invoice.invoice_type != "RETURN") {
        current.push_str(&format!(
            "0 0 0 rg\nBT /F2 10 Tf 360 {:.1} Td ({}:) Tj ET\nBT /F2 10 Tf 455 {:.1} Td ({}{}) Tj ET\n",
            row_y - 34.0, if purchase { "Credit Payable" } else { "Balance Due" }, row_y - 34.0, escape_pdf_str(currency_sym), bill_number(due, dec)
        ));
    }
    current.push_str(&format!(
        "0.8 0.8 0.8 RG 0.75 w\n440 {:.1} m 555 {:.1} l S\n0.4 0.4 0.4 rg\nBT /F2 8 Tf 445 {:.1} Td (AUTHORIZED SIGNATORY) Tj ET\n",
        row_y - 54.0, row_y - 54.0, row_y - 64.0
    ));

    for line in wrap_text(&detail.invoice.notes, 52) {
        if note_y < 40.0 {
            pages_content.push(std::mem::take(&mut current));
            note_y = 790.0;
        }
        current.push_str(&format!(
            "BT /F1 8 Tf 40 {note_y:.1} Td ({}) Tj ET\n", escape_pdf_str(&line)
        ));
        note_y -= 11.0;
    }
    pages_content.push(current);

    // Build PDF objects
    let num_pages = pages_content.len();
    let font1_id = 3 + num_pages;
    let font2_id = font1_id + 1;
    let first_stream_id = font2_id + 1;

    let mut objects: std::collections::BTreeMap<usize, Vec<u8>> = std::collections::BTreeMap::new();
    objects.insert(1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());

    let mut kids = String::new();
    for i in 0..num_pages {
        kids.push_str(&format!("{} 0 R ", 3 + i));
    }
    objects.insert(
        2,
        format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.trim(), num_pages).into_bytes(),
    );

    for i in 0..num_pages {
        let page_id = 3 + i;
        let stream_id = first_stream_id + i;
        objects.insert(
            page_id,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R /Resources << /Font << /F1 {} 0 R /F2 {} 0 R >> >> >>",
                stream_id, font1_id, font2_id
            ).into_bytes(),
        );
    }

    objects.insert(font1_id, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    objects.insert(font2_id, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec());

    for (i, content) in pages_content.iter().enumerate() {
        let stream_id = first_stream_id + i;
        let s_bytes = content.as_bytes();
        let mut stream_obj = format!("<< /Length {} >>\nstream\n", s_bytes.len()).into_bytes();
        stream_obj.extend_from_slice(s_bytes);
        stream_obj.extend_from_slice(b"\nendstream");
        objects.insert(stream_id, stream_obj);
    }

    let total_objs = objects.len();
    let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
    let mut offsets: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();

    for obj_idx in 1..=total_objs {
        offsets.insert(obj_idx, out.len());
        out.extend_from_slice(format!("{} 0 obj\n", obj_idx).as_bytes());
        if let Some(obj_data) = objects.get(&obj_idx) {
            out.extend_from_slice(obj_data);
        }
        out.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", total_objs + 1).as_bytes());
    for obj_idx in 1..=total_objs {
        let off = offsets.get(&obj_idx).copied().unwrap_or(0);
        out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }

    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            total_objs + 1, xref_offset
        ).as_bytes(),
    );

    out
}

pub fn get_user_home_dir() -> std::path::PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        std::path::PathBuf::from(profile)
    } else if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home)
    } else if let Ok(app_data) = std::env::var("APPDATA") {
        std::path::PathBuf::from(app_data)
    } else {
        std::env::temp_dir()
    }
}

pub fn get_bills_storage_dir() -> std::path::PathBuf {
    if let Ok(userprofile) = std::env::var("USERPROFILE") {
        std::path::PathBuf::from(userprofile).join("Downloads").join("lynterminal").join("bills")
    } else if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home).join("Downloads").join("lynterminal").join("bills")
    } else {
        std::env::temp_dir().join("lynterminal").join("bills")
    }
}

pub fn get_backups_storage_dir() -> (std::path::PathBuf, std::path::PathBuf) {
    DatabaseManager::get_app_backups_and_vault_dirs()
}

pub fn sanitize_invoice_filename(invoice_number: &str) -> Result<String, String> {
    let mut cleaned = String::with_capacity(invoice_number.len());
    for ch in invoice_number.trim().chars() {
        if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            cleaned.push('-');
        } else {
            cleaned.push(ch);
        }
    }
    while cleaned.contains("..") {
        cleaned = cleaned.replace("..", "-");
    }
    let trimmed = cleaned.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if trimmed.is_empty() || trimmed.chars().all(|c| c == '.' || c == '-' || c.is_whitespace()) {
        return Err("Invalid invoice number for PDF file name".into());
    }
    Ok(trimmed.to_string())
}

pub fn generate_and_save_invoice_pdf(
    detail: &InvoiceDetail,
    settings: &Settings,
    party_address: &str,
) -> Result<String, String> {
    save_rendered_pdf(detail, settings, party_address, None)
}

fn save_rendered_pdf(
    detail: &InvoiceDetail,
    settings: &Settings,
    party_address: &str,
    gst: Option<&crate::gst::GstInvoiceRecord>,
) -> Result<String, String> {
    let bills_dir = get_bills_storage_dir();

    std::fs::create_dir_all(&bills_dir)
        .map_err(|e| format!("Failed to create bills directory: {}", e))?;

    let safe_name = sanitize_invoice_filename(&detail.invoice.invoice_number)?;
    let dest_pdf = bills_dir.join(format!("{}.pdf", safe_name));
    let has_unicode = crate::printer::contains_unsupported_script(&settings.business_name)
        || crate::printer::contains_unsupported_script(&settings.address)
        || crate::printer::contains_unsupported_script(&settings.tagline)
        || crate::printer::contains_unsupported_script(party_address)
        || crate::printer::contains_unsupported_script(detail.invoice.reference.as_deref().unwrap_or(""))
        || crate::printer::contains_unsupported_script(&detail.invoice.notes)
        || crate::printer::contains_unsupported_script(&detail.invoice.party_name)
        || detail
            .items
            .iter()
            .any(|it| {
                crate::printer::contains_unsupported_script(&it.item_name)
                    || it.brand.as_deref().is_some_and(crate::printer::contains_unsupported_script)
                    || it.size.as_deref().is_some_and(crate::printer::contains_unsupported_script)
            });
    if has_unicode {
        return Err(
            "UNICODE_PDF_REQUIRES_BROWSER_PRINT: Invoice contains non-ASCII/Indian-script text (such as Tamil, Kannada, or Hindi) that native Helvetica PDF cannot shape accurately. Use the Print / Save PDF button in Invoice Preview to preserve original characters."
                .to_string(),
        );
    }
    let pdf_bytes = render_invoice_pdf(detail, settings, party_address, gst);

    std::fs::write(&dest_pdf, pdf_bytes)
        .map_err(|e| format!("Failed to write invoice PDF: {}", e))?;

    // Clean up any stale fallback .html file with the same invoice number
    let old_html = bills_dir.join(format!("{}.html", safe_name));
    if old_html.exists() {
        let _ = std::fs::remove_file(old_html);
    }

    Ok(dest_pdf.to_string_lossy().to_string())
}

fn decode_base64_pdf(s: &str) -> Result<Vec<u8>, String> {
    let raw = if let Some(idx) = s.find(";base64,") {
        &s[idx + 8..]
    } else {
        s.trim()
    };
    let max_b64_len = (MAX_PDF_BYTES / 3 + 1) * 4 + 1024;
    if raw.len() > max_b64_len {
        return Err("PDF file exceeds maximum allowed size of 25 MiB.".to_string());
    }
    let mut out = Vec::with_capacity((raw.len() * 3) / 4);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for &b in raw.as_bytes() {
        let val = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a' + 26) as u32,
            b'0'..=b'9' => (b - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => continue,
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            if out.len() >= MAX_PDF_BYTES {
                return Err("PDF file exceeds maximum allowed size of 25 MiB.".to_string());
            }
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    if out.is_empty() {
        return Err("Failed to decode base64 PDF: empty decoded buffer".to_string());
    }
    Ok(out)
}

#[tauri::command]
pub fn save_invoice_pdf_file(
    invoice_number: String,
    bytes: Option<Vec<u8>>,
    base64_data: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    {
        let app = state.lock().map_err(|e| e.to_string())?;
        let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
        ensure_app_unlocked(&conn)?;
    }
    let bills_dir = get_bills_storage_dir();

    std::fs::create_dir_all(&bills_dir)
        .map_err(|e| format!("Failed to create bills directory: {}", e))?;

    let safe_name = sanitize_invoice_filename(&invoice_number)?;
    let dest_pdf = bills_dir.join(format!("{}.pdf", safe_name));
    if let Some(parent) = dest_pdf.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let pdf_bytes = if let Some(b) = bytes {
        if !b.is_empty() {
            if b.len() > MAX_PDF_BYTES {
                return Err("PDF file exceeds maximum allowed size of 25 MiB.".to_string());
            }
            b
        } else if let Some(b64) = base64_data {
            decode_base64_pdf(&b64)?
        } else {
            return Err("Empty PDF data provided".to_string());
        }
    } else if let Some(b64) = base64_data {
        decode_base64_pdf(&b64)?
    } else {
        return Err("No PDF bytes or base64 provided".to_string());
    };

    if pdf_bytes.len() > MAX_PDF_BYTES {
        return Err("PDF file exceeds maximum allowed size of 25 MiB.".to_string());
    }
    if !pdf_bytes.starts_with(b"%PDF-") {
        return Err("Invalid PDF file header: expected %PDF-.".to_string());
    }

    std::fs::write(&dest_pdf, &pdf_bytes)
        .map_err(|e| format!("Failed to write PDF: {}", e))?;

    Ok(dest_pdf.to_string_lossy().to_string())
}

#[tauri::command]
pub fn export_invoice_pdf(
    invoice_id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut detail = get_invoice_detail_internal(&conn, &invoice_id)?;
    let settings = get_settings_internal(&conn).unwrap_or_default();

    let party_address: String = if let Some(ref pid) = detail.invoice.party_id {
        conn.query_row(
            "SELECT address FROM parties WHERE id = ?1",
            params![pid],
            |r| r.get(0),
        )
        .unwrap_or_default()
    } else {
        String::new()
    };

    if detail.invoice.invoice_type == "PURCHASE" {
        detail.invoice.reference = conn.query_row("SELECT coalesce(supplier_bill_no,reference) FROM invoices WHERE id=?",
            [&invoice_id], |row| row.get(0)).map_err(|e| e.to_string())?;
        let gst = crate::gst::get_gst_invoice_internal(&conn, &invoice_id)?;
        return save_rendered_pdf(&detail, &settings, &party_address, Some(&gst.gst_info));
    }
    generate_and_save_invoice_pdf(&detail, &settings, &party_address)
}

#[cfg(target_os = "windows")]
fn open_file_windows_shell(path: &std::path::Path) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut core::ffi::c_void,
            lpOperation: *const u16,
            lpFile: *const u16,
            lpParameters: *const u16,
            lpDirectory: *const u16,
            nShowCmd: i32,
        ) -> isize;
    }

    let op_w: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
    let file_w: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let rc = unsafe {
        ShellExecuteW(
            core::ptr::null_mut(),
            op_w.as_ptr(),
            file_w.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            1, // SW_SHOWNORMAL
        )
    };
    if rc <= 32 {
        Err(format!(
            "Failed to open PDF on Windows (ShellExecuteW code {}): {}",
            rc,
            path.display()
        ))
    } else {
        Ok(())
    }
}

#[tauri::command]
pub fn open_invoice_pdf(
    invoice_number: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    {
        let app = state.lock().map_err(|e| e.to_string())?;
        let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
        ensure_app_unlocked(&conn)?;
    }
    let bills_dir = get_bills_storage_dir();
    let safe_name = sanitize_invoice_filename(&invoice_number)?;
    let dest_pdf = bills_dir.join(format!("{}.pdf", safe_name));

    if !dest_pdf.exists() {
        return Err(format!("PDF not found at {}", dest_pdf.display()));
    }

    let canon_dir = std::fs::canonicalize(&bills_dir)
        .map_err(|e| format!("Failed resolving bills directory: {}", e))?;
    let canon_file = std::fs::canonicalize(&dest_pdf)
        .map_err(|e| format!("Failed resolving PDF path: {}", e))?;
    if !canon_file.starts_with(&canon_dir) {
        return Err("Blocked invalid PDF path outside bills directory".into());
    }
    let meta = std::fs::metadata(&canon_file)
        .map_err(|e| format!("Failed reading PDF metadata: {}", e))?;
    if !meta.is_file() {
        return Err("Blocked non-file PDF target".into());
    }

    #[cfg(target_os = "windows")]
    {
        open_file_windows_shell(&canon_file)?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(&canon_file)
            .spawn()
            .map_err(|e| format!("Failed to open PDF on macOS: {}", e))?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("/usr/bin/xdg-open")
            .arg(&canon_file)
            .spawn()
            .map_err(|e| format!("Failed to open PDF on Linux: {}", e))?;
    }

    Ok(true)
}

// ----------------------------------------------------------------------------
// PAYMENTS COMMANDS
// ----------------------------------------------------------------------------

pub fn record_payment_internal(
    conn: &mut rusqlite::Connection,
    payment: Payment,
) -> Result<Payment, String> {
    record_payment_with_idempotency_internal(conn, payment, None)
}

pub fn record_payment_with_idempotency_internal(
    conn: &mut rusqlite::Connection,
    mut payment: Payment,
    idempotency_key: Option<&str>,
) -> Result<Payment, String> {
    if payment.amount <= 0.0 || !payment.amount.is_finite() {
        return Err("Payment amount must be greater than zero".into());
    }
    if !matches!(payment.payment_type.as_str(), "IN" | "OUT") {
        return Err("Payment type must be IN or OUT".into());
    }
    validate_explicit_payment_split(&payment.payment_method, payment.amount)?;

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if let Some(existing_id) = lookup_idempotent_entity(&tx, idempotency_key, "PAYMENT")? {
        return tx
            .query_row(
                "SELECT id, invoice_id, party_id, party_name, amount, payment_type, payment_method, payment_date, reference, notes, COALESCE(bank_account_id, '')
                 FROM payments WHERE id = ?1",
                params![existing_id],
                |row| {
                    let bid: String = row.get::<_, Option<String>>(10)?.unwrap_or_default();
                    Ok(Payment {
                        id: row.get(0)?,
                        invoice_id: row.get(1)?,
                        party_id: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        party_name: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        amount: row.get(4)?,
                        payment_type: row.get(5)?,
                        payment_method: row.get(6)?,
                        payment_date: row.get(7)?,
                        reference: row.get(8)?,
                        notes: row.get(9)?,
                        bank_account_id: if bid.is_empty() { None } else { Some(bid) },
                    })
                },
            )
            .map_err(|e| format!("Failed loading existing payment: {}", e));
    }

    if payment.id.is_empty() {
        payment.id = Uuid::new_v4().to_string();
    }

    // Normalize empty invoice_id to None
    if let Some(ref inv_id) = payment.invoice_id
        && inv_id.trim().is_empty() {
            payment.invoice_id = None;
        }
    if let Some(ref bid) = payment.bank_account_id
        && bid.trim().is_empty() {
            payment.bank_account_id = None;
        }
    if payment.party_id.trim().is_empty() && payment.invoice_id.is_none() {
        return Err("Payment must be linked to a party or an invoice.".into());
    }
    if let Some(ref inv_id) = payment.invoice_id {
        let (invoice_party, invoice_type, invoice_status, total, paid): (Option<String>, String, String, f64, f64) = tx
            .query_row("SELECT party_id, invoice_type, status, total_amount, paid_amount FROM invoices WHERE id = ?1", params![inv_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map_err(|_| format!("Invoice {} not found", inv_id))?;
        if payment.party_id.trim().is_empty() {
            payment.party_id = invoice_party.clone().unwrap_or_default();
        }
        if invoice_party.as_deref() != Some(payment.party_id.trim()) {
            return Err("Payment party does not match invoice party".into());
        }
        if !matches!((payment.payment_type.as_str(), invoice_type.as_str()), ("IN", "SALE") | ("OUT", "PURCHASE")) {
            return Err("Payment direction does not match invoice type".into());
        }
        if matches!(invoice_status.as_str(), "CANCELLED" | "RETURNED") || payment.amount > total - paid + 0.01 {
            return Err("Invoice is closed or payment exceeds the outstanding amount".into());
        }
    }

    // Auto-resolve party_id and party_name from invoice if not provided
    if payment.party_id.is_empty()
        && let Some(ref inv_id) = payment.invoice_id
            && let Ok((p_id, p_name)) = tx.query_row(
                "SELECT party_id, party_name FROM invoices WHERE id = ?1",
                params![inv_id],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?)),
            ) {
                if let Some(pid) = p_id {
                    payment.party_id = pid;
                }
                if payment.party_name.is_empty() {
                    payment.party_name = p_name;
                }
            }

    if payment
        .bank_account_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        payment.bank_account_id = None;
    }
    let (_, bank_part) = parse_payment_liquidity(&payment.payment_method, payment.amount);
    if bank_part > 0.0 && payment.bank_account_id.is_none() {
        payment.bank_account_id = Some(try_ensure_primary_bank_account(&tx)?);
    }

    let party_id_opt: Option<&str> = if payment.party_id.trim().is_empty() {
        None
    } else {
        Some(payment.party_id.trim())
    };
    let rounded_amount = from_paise(to_paise(payment.amount));
    payment.amount = rounded_amount;

    tx.execute(
        "INSERT INTO payments (id, invoice_id, party_id, party_name, amount,
                              payment_type, payment_method, payment_date, reference, notes, bank_account_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            payment.id,
            payment.invoice_id,
            party_id_opt,
            payment.party_name,
            payment.amount,
            payment.payment_type,
            payment.payment_method,
            payment.payment_date,
            payment.reference,
            payment.notes,
            payment.bank_account_id.as_deref().unwrap_or(""),
        ],
    )
    .map_err(|e| e.to_string())?;

    // Update party balance (rounded to paise)
    if !payment.party_id.is_empty() {
        if payment.payment_type == "IN" {
            // Customer paid money, reduces what they owe us
            tx.execute(
                "UPDATE parties SET current_balance = ROUND(current_balance - ?1, 2) WHERE id = ?2",
                params![payment.amount, payment.party_id],
            )
            .map_err(|e| e.to_string())?;
        } else {
            // We paid money to vendor, reduces what we owe them
            tx.execute(
                "UPDATE parties SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
                params![payment.amount, payment.party_id],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    // Update bank account balance when tender goes through bank/digital channels
    if bank_part > 0.0 {
        let delta = if payment.payment_type == "IN" { bank_part } else { -bank_part };
        let bid = payment.bank_account_id.as_ref().ok_or("Bank account is required")?;
        let updated = tx.execute(
            "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
            params![delta, bid],
        ).map_err(|e| e.to_string())?;
        if updated != 1 { return Err(format!("Bank account {} not found", bid)); }
    }

    // If attached to an invoice, apply directly (overpayment was already rejected above); otherwise FIFO-allocate across open bills
    if let Some(ref inv_id) = payment.invoice_id {
        let (total, paid): (f64, f64) = tx
            .query_row(
                "SELECT total_amount, paid_amount FROM invoices WHERE id = ?1",
                params![inv_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| e.to_string())?;

        let due_paise = (to_paise(total) - to_paise(paid)).max(0);
        let alloc_paise = to_paise(payment.amount).min(due_paise);
        let alloc = from_paise(alloc_paise);

        if alloc_paise > 0 {
            let new_paid_cents = (to_paise(paid) + alloc_paise).min(to_paise(total));
            let new_paid = from_paise(new_paid_cents);
            let total_cents = to_paise(total);
            let new_status = if new_paid_cents >= total_cents {
                "PAID"
            } else if new_paid_cents > 0 {
                "PARTIAL"
            } else {
                "UNPAID"
            };

            tx.execute(
                "UPDATE invoices SET paid_amount = ?1, status = ?2 WHERE id = ?3",
                params![new_paid, new_status, inv_id],
            )
            .map_err(|e| e.to_string())?;

            if !payment.party_id.is_empty() {
                let settlement_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO bill_settlements (
                        id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        settlement_id,
                        payment.id,
                        inv_id,
                        payment.party_id,
                        alloc,
                        payment.payment_date,
                        payment.notes,
                    ],
                ).map_err(|e| e.to_string())?;
            }
        }
    } else if !payment.party_id.is_empty() {
        // FIFO allocation across the party's unpaid/partial bills
        let target_inv_type = if payment.payment_type == "OUT" { "PURCHASE" } else { "SALE" };
        let open_bills: Vec<(String, f64, f64)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, total_amount, paid_amount FROM invoices
                     WHERE party_id = ?1
                       AND invoice_type = ?2
                       AND status NOT IN ('PAID', 'RETURNED', 'CANCELLED')
                       AND ROUND((total_amount - paid_amount) * 100) > 0
                     ORDER BY invoice_date ASC, created_at ASC",
                )
                .map_err(|e| e.to_string())?;

            stmt
                .query_map(params![payment.party_id, target_inv_type], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?))
                })
                .map_err(|e| e.to_string())?
                .collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
        };

        let mut remaining_paise = to_paise(payment.amount);
        for (bill_id, total_amt, paid_amt) in open_bills {
            if remaining_paise <= 0 {
                break;
            }
            let due_paise = (to_paise(total_amt) - to_paise(paid_amt)).max(0);
            if due_paise <= 0 {
                continue;
            }
            let alloc_paise = remaining_paise.min(due_paise);
            let new_paid_paise = to_paise(paid_amt) + alloc_paise;
            let new_paid = from_paise(new_paid_paise);
            let new_status = if new_paid_paise >= to_paise(total_amt) {
                "PAID"
            } else {
                "PARTIAL"
            };

            let updated_rows = tx
                .execute(
                    "UPDATE invoices SET paid_amount = ?1, status = ?2 WHERE id = ?3",
                    params![new_paid, new_status, bill_id],
                )
                .map_err(|e| format!("Failed updating invoice settlement state: {}", e))?;
            if updated_rows != 1 {
                return Err(format!(
                    "Expected to update 1 invoice during payment allocation, updated {}.",
                    updated_rows
                ));
            }

            let settlement_id = Uuid::new_v4().to_string();
            let inserted_rows = tx
                .execute(
                    "INSERT INTO bill_settlements (
                        id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        settlement_id,
                        payment.id,
                        bill_id,
                        payment.party_id,
                        from_paise(alloc_paise),
                        payment.payment_date,
                        payment.notes,
                    ],
                )
                .map_err(|e| format!("Failed recording bill settlement row: {}", e))?;
            if inserted_rows != 1 {
                return Err("Failed to record bill settlement allocation.".to_string());
            }
            remaining_paise -= alloc_paise;
        }
    }

    DatabaseManager::log_audit(
        &tx,
        "CREATE",
        "PAYMENT",
        &payment.id,
        &format!("Recorded {} payment of {:.2} from/to {}", payment.payment_type, payment.amount, payment.party_name),
    )
    .map_err(|e| e.to_string())?;
    record_idempotent_entity(&tx, idempotency_key, "PAYMENT", &payment.id, &Local::now().to_rfc3339())?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(payment)
}

#[tauri::command]
pub fn record_payment(
    payment: Payment,
    idempotency_key: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Payment, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    record_payment_with_idempotency_internal(&mut conn, payment, idempotency_key.as_deref())
        .inspect(|_| crate::notifications::wake())
}

pub fn list_payments_internal(
    conn: &Connection,
    party_id: Option<&str>,
) -> Result<Vec<Payment>, String> {
    let mut query = "SELECT id, invoice_id, party_id, party_name, amount,
                            payment_type, payment_method, payment_date, reference, notes,
                            COALESCE(bank_account_id, '')
                     FROM payments WHERE 1=1".to_string();

    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    if let Some(pid) = party_id
        && !pid.trim().is_empty() {
            query.push_str(" AND party_id = ?");
            params_vec.push(Box::new(pid.trim().to_string()));
        }

    query.push_str(" ORDER BY payment_date DESC LIMIT 300");

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let slice: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();

    let rows = stmt
        .query_map(&slice[..], |row| {
            let bid: String = row.get::<_, Option<String>>(10)?.unwrap_or_default();
            Ok(Payment {
                id: row.get(0)?,
                invoice_id: row.get(1)?,
                party_id: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                party_name: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                amount: row.get(4)?,
                payment_type: row.get(5)?,
                payment_method: row.get(6)?,
                payment_date: row.get(7)?,
                reference: row.get(8)?,
                notes: row.get(9)?,
                bank_account_id: if bid.is_empty() { None } else { Some(bid) },
            })
        })
        .map_err(|e| e.to_string())?;

    let mut payments = Vec::new();
    for p in rows {
        payments.push(p.map_err(|e| e.to_string())?);
    }
    Ok(payments)
}

#[tauri::command]
pub fn list_payments(
    party_id: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<Payment>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    list_payments_internal(&conn, party_id.as_deref())
}

// ----------------------------------------------------------------------------
// EXPENSES COMMANDS
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn list_expenses(
    category: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<Expense>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut query = "SELECT id, title, category, amount, expense_date, payment_method, notes
                     FROM expenses WHERE id NOT LIKE 'EXP-SAL-%'".to_string();

    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

    if let Some(c) = category
        && !c.is_empty() && c != "All" {
            query.push_str(" AND category = ?");
            params_vec.push(Box::new(c));
        }

    query.push_str(" ORDER BY expense_date DESC");

    let mut stmt = conn.prepare(&query).map_err(|e| e.to_string())?;
    let slice: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();

    let rows = stmt
        .query_map(&slice[..], |row| {
            Ok(Expense {
                id: row.get(0)?,
                title: row.get(1)?,
                category: row.get(2)?,
                amount: row.get(3)?,
                expense_date: row.get(4)?,
                payment_method: row.get(5)?,
                notes: row.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut expenses = Vec::new();
    for exp in rows {
        expenses.push(exp.map_err(|e| e.to_string())?);
    }
    Ok(expenses)
}

#[tauri::command]
pub fn save_expense(
    expense: Expense,
    idempotency_key: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Expense, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    save_expense_with_idempotency_internal(&mut conn, expense, idempotency_key.as_deref())
}

pub fn save_expense_internal(conn: &mut Connection, expense: Expense) -> Result<Expense, String> {
    save_expense_with_idempotency_internal(conn, expense, None)
}

pub fn save_expense_with_idempotency_internal(
    conn: &mut Connection,
    mut expense: Expense,
    idempotency_key: Option<&str>,
) -> Result<Expense, String> {
    if expense.amount <= 0.0 || !expense.amount.is_finite() {
        return Err("Expense amount must be greater than zero".to_string());
    }
    validate_explicit_payment_split(&expense.payment_method, expense.amount)?;

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if expense.id.is_empty()
        && let Some(existing_id) = lookup_idempotent_entity(&tx, idempotency_key, "EXPENSE")?
    {
        return tx
            .query_row(
                "SELECT id, title, category, amount, expense_date, payment_method, notes FROM expenses WHERE id = ?1",
                params![existing_id],
                |r| {
                    Ok(Expense {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        category: r.get(2)?,
                        amount: r.get(3)?,
                        expense_date: r.get(4)?,
                        payment_method: r.get(5)?,
                        notes: r.get(6)?,
                    })
                },
            )
            .map_err(|e| format!("Failed loading existing expense: {}", e));
    }

    let now_ts = Local::now().to_rfc3339();
    if expense.id.is_empty() {
        expense.id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO expenses (id, title, category, amount, expense_date, payment_method, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                expense.id,
                expense.title,
                expense.category,
                expense.amount,
                expense.expense_date,
                expense.payment_method,
                expense.notes,
                now_ts,
            ],
        )
        .map_err(|e| e.to_string())?;

        let (_, bank_out) = parse_payment_liquidity(&expense.payment_method, expense.amount);
        if bank_out > 0.0 {
            let primary_id = try_ensure_primary_bank_account(&tx)?;
            tx.execute("UPDATE expenses SET bank_id=?1 WHERE id=?2", params![primary_id, expense.id])
                .map_err(|e| e.to_string())?;
            let updated = tx
                .execute(
                    "UPDATE bank_accounts SET current_balance = ROUND(current_balance - ?1, 2) WHERE id = ?2",
                    params![bank_out, primary_id],
                )
                .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err(format!("Bank account '{}' could not be updated for expense.", primary_id));
            }
        }

        DatabaseManager::log_audit(
            &tx,
            "CREATE",
            "EXPENSE",
            &expense.id,
            &format!("Created expense: {} ({:.2})", expense.title, expense.amount),
        )
        .ok();
        record_idempotent_entity(&tx, idempotency_key, "EXPENSE", &expense.id, &now_ts)?;
    } else {
        if expense.id.starts_with("EXP-SAL-") {
            return Err("Payroll expense vouchers must be managed from the Staff & Payroll page.".into());
        }
        let old_row: (f64, String, String) = tx
            .query_row(
                "SELECT amount, payment_method, bank_id FROM expenses WHERE id = ?1",
                params![expense.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|e| e.to_string())?;

        tx.execute(
            "UPDATE expenses SET title = ?1, category = ?2, amount = ?3,
                                expense_date = ?4, payment_method = ?5, notes = ?6
             WHERE id = ?7",
            params![
                expense.title,
                expense.category,
                expense.amount,
                expense.expense_date,
                expense.payment_method,
                expense.notes,
                expense.id,
            ],
        )
        .map_err(|e| e.to_string())?;

        let old_bank = parse_payment_liquidity(&old_row.1, old_row.0).1;
        let new_bank = parse_payment_liquidity(&expense.payment_method, expense.amount).1;
        let bank_delta = old_bank - new_bank;
        if bank_delta.abs() > 0.0001 {
            let bank_id = if old_row.2.is_empty() { try_ensure_primary_bank_account(&tx)? } else { old_row.2.clone() };
            let updated = tx
                .execute(
                    "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
                    params![bank_delta, bank_id],
                )
                .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err(format!("Bank account '{}' could not be updated for expense edit.", bank_id));
            }
        }
        if new_bank > 0.0 {
            let bank_id = if old_row.2.is_empty() { try_ensure_primary_bank_account(&tx)? } else { old_row.2 };
            tx.execute("UPDATE expenses SET bank_id=?1 WHERE id=?2", params![bank_id, expense.id]).map_err(|e| e.to_string())?;
        }

        DatabaseManager::log_audit(
            &tx,
            "UPDATE",
            "EXPENSE",
            &expense.id,
            &format!("Updated expense: {} ({:.2})", expense.title, expense.amount),
        )
        .ok();
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok(expense)
}

#[tauri::command]
pub fn delete_expense(id: String, state: State<'_, Mutex<AppState>>) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    delete_expense_internal(&mut conn, &id)
}

pub fn delete_expense_internal(conn: &mut Connection, id: &str) -> Result<bool, String> {
    if id.starts_with("EXP-SAL-") {
        return Err("Payroll expense vouchers cannot be deleted directly; manage payroll on Staff & Payroll.".into());
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    let old_row: Option<(f64, String, String)> = tx
        .query_row(
            "SELECT amount, payment_method, bank_id FROM expenses WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();

    let linked_recurring: Option<(String, String)> = tx
        .query_row(
            "SELECT bill_id, billing_period FROM recurring_bill_payments WHERE expense_id = ?1 LIMIT 1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    if let Some((ref bill_id, ref billing_period)) = linked_recurring {
        tx.execute("DELETE FROM recurring_bill_payments WHERE expense_id = ?1", params![id])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE recurring_bills
             SET status = 'DUE',
                 last_paid_date = CASE WHEN substr(COALESCE(last_paid_date, ''), 1, 7) = ?2 THEN NULL ELSE last_paid_date END,
                 last_paid_amount = CASE WHEN substr(COALESCE(last_paid_date, ''), 1, 7) = ?2 THEN 0.0 ELSE last_paid_amount END
             WHERE id = ?1",
            params![bill_id, billing_period],
        )
        .map_err(|e| e.to_string())?;
    }

    tx.execute("DELETE FROM expenses WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;

    if let Some((old_amt, old_method, old_bank)) = old_row {
        let (_, bank_part) = parse_payment_liquidity(&old_method, old_amt);
        if bank_part > 0.0 {
            let bank_id = if old_bank.is_empty() { try_ensure_primary_bank_account(&tx)? } else { old_bank };
            let updated = tx.execute(
                "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
                params![bank_part, bank_id],
            )
            .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err(format!("Bank account '{}' no longer exists; cannot reverse expense.", bank_id));
            }
        }
    }

    DatabaseManager::log_audit(&tx, "DELETE", "EXPENSE", id, "Deleted expense").ok();
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

// ----------------------------------------------------------------------------
// REPORTS & DASHBOARD
// ----------------------------------------------------------------------------

fn is_cash_tender_token(upper: &str) -> bool {
    upper.contains("CASH")
        || upper == "REFUND"
        || upper == "COUNTER"
        || upper == "DRAWER"
        || upper == "PETTY"
}

fn is_credit_tender_token(upper: &str) -> bool {
    (upper.contains("CREDIT") && !upper.contains("CREDIT CARD"))
        || upper.contains("UDHAAR")
        || upper.contains("UDHAR")
}

fn is_credit_card_token(upper: &str) -> bool {
    upper.contains("CREDIT CARD")
}

fn is_bank_tender(tender_str: &str) -> bool {
    let upper = tender_str.trim().to_uppercase();
    if upper.is_empty()
        || is_cash_tender_token(&upper)
        || is_credit_tender_token(&upper)
        || is_credit_card_token(&upper)
    {
        return false;
    }
    // Non-cash, non-credit, non-credit-card tenders (Debit Card, Card, UPI, Bank, Wise, SEPA, etc.)
    // route through bank liquidity; "Credit Card" is accepted by validators and isolated as card liability.
    true
}

pub(crate) fn validate_explicit_payment_split(method: &str, amount: f64) -> Result<(), String> {
    let upper = method.trim().to_uppercase();
    if amount > 0.005
        && !upper.starts_with("SPLIT (")
        && !upper.starts_with("PARTIAL CREDIT (")
    {
        if is_credit_tender_token(&upper) {
            return Err("Credit/Udhaar cannot be recorded as a paid cash or bank tender.".into());
        }
        if upper == "SPLIT" {
            return Err("Split payment requires an explicit Cash/Bank breakdown.".into());
        }
    }
    if !upper.starts_with("SPLIT (") && !upper.starts_with("PARTIAL CREDIT (") {
        return Ok(());
    }
    let inside = upper.split_once('(').and_then(|(_, tail)| tail.split_once(')')).map(|(s, _)| s)
        .ok_or("Invalid split payment description")?;
    let mut sum = 0.0;
    for part in inside.split('+') {
        if is_credit_tender_token(part) { continue; }
        let numeric: String = part.chars().skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
            .filter(|c| *c != ',').collect();
        let value: f64 = numeric.parse().map_err(|_| "Invalid split payment amount")?;
        if !value.is_finite() || value < 0.0 { return Err("Invalid split payment amount".into()); }
        sum += value;
    }
    if (sum - amount).abs() > 0.01 {
        return Err("Split tender parts do not match paid amount".into());
    }
    Ok(())
}

pub fn parse_payment_liquidity_with_card(method: &str, amount: f64) -> (f64, f64, f64) {
    let trimmed = method.trim();
    if trimmed.is_empty() {
        return (amount, 0.0, 0.0);
    }

    let upper = trimmed.to_uppercase();

    if upper.starts_with("SPLIT") || upper.starts_with("PARTIAL") || upper.contains('+') || upper.contains('|') {
        let mut cash_part = 0.0;
        let mut bank_part = 0.0;
        let mut card_part = 0.0;
        let mut has_credit_part = false;

        let inner = if let (Some(open), Some(close)) = (upper.find('('), upper.rfind(')')) {
            if open < close {
                &upper[open + 1..close]
            } else {
                upper.as_str()
            }
        } else {
            upper.as_str()
        };
        let parts: Vec<&str> = inner.split(['+', '|']).collect();
        for part in &parts {
            let has_cash = part.contains("CASH");
            let has_credit_card = is_credit_card_token(part);
            let has_credit = is_credit_tender_token(part);
            let has_bank = !has_cash && !has_credit && !has_credit_card && is_bank_tender(part);

            if has_credit && !has_cash {
                has_credit_part = true;
                continue;
            }

            let mut num_str = String::new();
            let mut started = false;
            let mut seen_dot = false;
            for c in part.chars() {
                if c.is_ascii_digit() {
                    started = true;
                    num_str.push(c);
                } else if started && c == '.' && !seen_dot {
                    seen_dot = true;
                    num_str.push(c);
                } else if started && c == ',' {
                    continue;
                } else if started {
                    break;
                }
            }
            if let Ok(val) = num_str.parse::<f64>() {
                if has_cash {
                    cash_part += val;
                } else if has_credit_card {
                    card_part += val;
                } else if has_bank {
                    bank_part += val;
                }
            }
        }

        if cash_part > 0.0 || bank_part > 0.0 || card_part > 0.0 {
            let total_parsed = cash_part + bank_part + card_part;
            if total_parsed > amount + 0.005 && total_parsed > 0.0 {
                let ratio = amount / total_parsed;
                cash_part = ((cash_part * ratio) * 100.0).round() / 100.0;
                bank_part = ((bank_part * ratio) * 100.0).round() / 100.0;
                card_part = ((amount - cash_part - bank_part).max(0.0) * 100.0).round() / 100.0;
            } else if !has_credit_part && card_part == 0.0 {
                if cash_part > 0.0 && bank_part == 0.0 && (amount - cash_part).abs() > 0.005 {
                    if parts.len() > 1 {
                        bank_part = (amount - cash_part).max(0.0);
                    }
                } else if bank_part > 0.0 && cash_part == 0.0 && (amount - bank_part).abs() > 0.005
                    && parts.len() > 1 {
                        cash_part = (amount - bank_part).max(0.0);
                    }
            }
            return (cash_part, bank_part, card_part);
        }

        if has_credit_part {
            return (0.0, 0.0, 0.0);
        }
    }

    if is_credit_card_token(&upper) {
        return (0.0, 0.0, amount);
    }

    // Pure Credit sales provide strictly 0 cash, bank, and card liquidity
    if is_credit_tender_token(&upper) {
        return (0.0, 0.0, 0.0);
    }

    if is_bank_tender(&upper) {
        (0.0, amount, 0.0)
    } else {
        (amount, 0.0, 0.0)
    }
}

pub fn parse_payment_liquidity(method: &str, amount: f64) -> (f64, f64) {
    let (cash, bank, _card) = parse_payment_liquidity_with_card(method, amount);
    (cash, bank)
}

/// Computes `(card_receivable, card_payable)` clearing balances for Credit Card tenders
/// so card sales/expenses/refunds keep Total Assets - Total Liabilities balanced without
/// mixing Credit Card with Cash or Bank balances.
pub fn calculate_card_balances_internal(conn: &rusqlite::Connection) -> Result<(f64, f64), String> {
    let mut card_receivable = 0.0_f64;
    let mut card_payable = 0.0_f64;

    // 1. Walk-in Invoices (exclude amounts already recorded in payments table)
    {
        let mut stmt = conn
            .prepare(
                "SELECT MAX(0.0, paid_amount - COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.invoice_id = invoices.id), 0.0)),
                        payment_method,
                        invoice_type
                 FROM invoices
                 WHERE status != 'CANCELLED'
                   AND (
                     status != 'RETURNED'
                     OR EXISTS (
                       SELECT 1 FROM payments pr
                       WHERE pr.invoice_id = invoices.id AND pr.payment_type = 'OUT'
                     )
                   )
                   AND (party_id IS NULL OR party_id = '')",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            let (amt, method, inv_type) = row;
            if amt <= 0.005 {
                continue;
            }
            let (_, _, card) = parse_payment_liquidity_with_card(&method, amt);
            if card <= 0.005 {
                continue;
            }
            if inv_type == "SALE" {
                card_receivable += card;
            } else if inv_type == "RETURN" {
                card_receivable -= card;
            } else if inv_type == "PURCHASE" {
                card_payable += card;
            }
        }
    }

    // 2. Payments table
    {
        let mut stmt = conn
            .prepare(
                "SELECT p.amount, p.payment_method, p.payment_type, COALESCE(i.invoice_type, ''), p.notes
                 FROM payments p
                 LEFT JOIN invoices i ON i.id = p.invoice_id",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, f64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        for row in rows.flatten() {
            let (amt, method, pmt_type, inv_type, notes) = row;
            let (_, _, card) = parse_payment_liquidity_with_card(&method, amt);
            if card <= 0.005 {
                continue;
            }
            let is_refund = inv_type == "RETURN" || notes.to_lowercase().contains("refund");
            if pmt_type == "IN" {
                if inv_type == "PURCHASE" && is_refund {
                    card_payable -= card;
                } else {
                    card_receivable += card;
                }
            } else if pmt_type == "OUT" {
                if is_refund {
                    card_receivable -= card;
                } else {
                    card_payable += card;
                }
            }
        }
    }

    // 3. Operating Expenses
    {
        let mut stmt = conn
            .prepare("SELECT amount, payment_method FROM expenses WHERE id NOT LIKE 'EXP-SAL-%'")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        for (amt, method) in rows.flatten() {
            let (_, _, card) = parse_payment_liquidity_with_card(&method, amt);
            card_payable += card;
        }
    }

    // 4. Staff Salary Disbursements
    {
        let mut stmt = conn
            .prepare("SELECT amount, payment_source FROM salary_payments")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        for (amt, src) in rows.flatten() {
            let (_, _, card) = parse_payment_liquidity_with_card(&src, amt);
            card_payable += card;
        }
    }

    if card_receivable < 0.0 {
        card_payable += -card_receivable;
        card_receivable = 0.0;
    }
    if card_payable < 0.0 {
        card_receivable += -card_payable;
        card_payable = 0.0;
    }

    Ok((
        (card_receivable * 100.0).round() / 100.0,
        (card_payable * 100.0).round() / 100.0,
    ))
}

/// Computes `(gst_output_liability, gst_itc_asset, gst_rcm_payable)` for balance-sheet reconciliation
/// so `Opening Equity + Net Profit == Net Worth`.
pub fn calculate_gst_balance_sheet_internal(conn: &rusqlite::Connection) -> Result<(f64, f64, f64), String> {
    let gross_output_tax: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(tax_amount), 0.0) FROM invoices i
             WHERE invoice_type = 'SALE' AND status != 'CANCELLED'
               AND (status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = i.id))",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let returned_output_tax: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(tax_amount), 0.0) FROM invoices
             WHERE invoice_type = 'RETURN' AND status NOT IN ('RETURNED', 'CANCELLED')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let gst_output_liability = ((gross_output_tax - returned_output_tax) * 100.0).round() / 100.0;

    // Input GST (ITC) from non-cancelled purchases (including deferred RCM ITC when RCM is recorded
    // so unpaid RCM liability is offset until cash tax payment shifts it out of liability).
    let gross_itc: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                COALESCE(g.cgst_amount + g.sgst_amount + g.igst_amount + g.cess_amount, i.tax_amount)
             ), 0.0)
             FROM invoices i
             LEFT JOIN gst_invoices g ON g.invoice_id = i.id
             WHERE i.invoice_type = 'PURCHASE'
               AND i.status != 'CANCELLED'
               AND (
                 i.status != 'RETURNED'
                 OR EXISTS (
                   SELECT 1 FROM purchase_returns pr
                   WHERE pr.return_of_invoice_id = i.id
                      OR pr.notes = 'Return of Purchase [' || i.invoice_number || ']'
                 )
               )",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let returned_itc: f64 = conn
        .query_row(
            "SELECT COALESCE((SELECT SUM(pri.tax_amount + COALESCE(pri.cess_amount, 0.0))
                              FROM purchase_return_items pri
                              JOIN purchase_returns pr ON pr.id = pri.return_id), 0.0)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let gst_itc_asset = ((gross_itc - returned_itc).max(0.0) * 100.0).round() / 100.0;

    let gross_rcm_unpaid: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(g.cgst_amount + g.sgst_amount + g.igst_amount + g.cess_amount), 0.0)
             FROM invoices i
             JOIN gst_invoices g ON g.invoice_id = i.id
             WHERE i.invoice_type = 'PURCHASE'
               AND i.status != 'CANCELLED'
               AND COALESCE(g.is_reverse_charge, 0) = 1
               AND COALESCE(g.rcm_tax_paid, 0) = 0",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let returned_rcm: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(pri.tax_amount + COALESCE(pri.cess_amount, 0.0)), 0.0)
             FROM purchase_return_items pri
             JOIN purchase_returns pr ON pr.id = pri.return_id
             WHERE COALESCE(pr.is_reverse_charge, 0) = 1",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let gst_rcm_payable = ((gross_rcm_unpaid - returned_rcm).max(0.0) * 100.0).round() / 100.0;

    Ok((gst_output_liability, gst_itc_asset, gst_rcm_payable))
}

pub fn calculate_liquidity_internal(conn: &rusqlite::Connection) -> Result<(f64, f64), String> {
    // Starting balances from settings
    let (opening_cash, opening_bank, capital_cash, capital_bank): (f64, f64, f64, f64) = conn
        .query_row(
            "SELECT opening_cash, opening_bank, capital_cash, capital_bank FROM settings WHERE id = 1",
            [],
            |r| Ok((
                r.get::<_, Option<f64>>(0)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
            )),
        )
        .unwrap_or((0.0, 0.0, 0.0, 0.0));

    let mut cash = opening_cash + capital_cash;
    let mut bank = opening_bank + capital_bank;

    // 1. Walk-in Invoices (exclude follow-up rows already recorded in payments table to prevent double counting)
    {
        let mut stmt = conn
            .prepare(
                "SELECT MAX(0.0, paid_amount - COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.invoice_id = invoices.id), 0.0)),
                        payment_method,
                        invoice_type
                 FROM invoices
                 WHERE status != 'CANCELLED'
                   AND (
                     status != 'RETURNED'
                     OR EXISTS (
                       SELECT 1 FROM payments pr
                       WHERE pr.invoice_id = invoices.id AND pr.payment_type = 'OUT'
                     )
                   )
                   AND (party_id IS NULL OR party_id = '')",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, f64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for row in rows.flatten() {
            let (amt, method, inv_type) = row;
            if amt <= 0.005 {
                continue;
            }
            let (c, b) = parse_payment_liquidity(&method, amt);
            if inv_type == "SALE" {
                cash += c;
                bank += b;
            } else if inv_type == "PURCHASE" || inv_type == "RETURN" {
                cash -= c;
                bank -= b;
            }
        }
    }

    // 2. Customer & Vendor Payments from payments table
    {
        let mut stmt = conn
            .prepare("SELECT amount, payment_method, payment_type FROM payments")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, f64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for row in rows.flatten() {
            let (amt, method, pmt_type) = row;
            let (c, b) = parse_payment_liquidity(&method, amt);
            if pmt_type == "IN" {
                cash += c;
                bank += b;
            } else if pmt_type == "OUT" {
                cash -= c;
                bank -= b;
            }
        }
    }

    // 3. Operating Expenses (exclude mirrored EXP-SAL-% payroll rows to prevent double-counting with salary_payments)
    {
        let mut stmt = conn
            .prepare("SELECT amount, payment_method FROM expenses WHERE id NOT LIKE 'EXP-SAL-%'")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;

        for row in rows.flatten() {
            let (amt, method) = row;
            let (c, b) = parse_payment_liquidity(&method, amt);
            cash -= c;
            bank -= b;
        }
    }

    // 4. Staff Salary Disbursements
    {
        let mut stmt = conn
            .prepare("SELECT amount, payment_source FROM salary_payments")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;

        for row in rows.flatten() {
            let (amt, src) = row;
            let (c, b) = parse_payment_liquidity(&src, amt);
            cash -= c;
            bank -= b;
        }
    }

    // 5. Cash / Bank Contra Transfers
    {
        let mut stmt = conn
            .prepare("SELECT direction, amount FROM cash_bank_transfers")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))
            .map_err(|e| e.to_string())?;

        for row in rows.flatten() {
            let (direction, amt) = row;
            if direction == "CASH_TO_BANK" {
                cash -= amt;
                bank += amt;
            } else if direction == "BANK_TO_CASH" {
                cash += amt;
                bank -= amt;
            }
        }
    }

    // 6. Business Loan Transactions
    {
        let mut stmt = conn
            .prepare("SELECT transaction_type, account_type, amount FROM loan_transactions")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for row in rows.flatten() {
            let (tx_type, acct_type, amt) = row;
            let is_cash = acct_type.to_uppercase().contains("CASH");
            if tx_type == "DRAWDOWN" {
                if is_cash { cash += amt; } else { bank += amt; }
            } else if tx_type == "REPAYMENT" {
                if is_cash { cash -= amt; } else { bank -= amt; }
            }
        }
    }

    // 7. Operational Cash/Bank Deposits (excluding CAPITAL which lives in settings.capital_cash / capital_bank)
    {
        let mut stmt = conn
            .prepare("SELECT cash_amount, bank_amount FROM deposits WHERE deposit_type != 'CAPITAL'")
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?)))
            .map_err(|e| e.to_string())?;

        for (c, b) in rows.flatten() {
            cash += c;
            bank += b;
        }
    }

    let final_cash = (cash * 100.0).round() / 100.0;
    let final_bank = (bank * 100.0).round() / 100.0;
    Ok((final_cash, final_bank))
}

#[tauri::command]
pub fn get_dashboard_summary(
    state: State<'_, Mutex<AppState>>,
) -> Result<DashboardSummary, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    get_dashboard_summary_internal(&conn)
}

pub fn get_dashboard_summary_internal(conn: &Connection) -> Result<DashboardSummary, String> {

    // 1. Total Sales (Gross Sales - Sales Returns)
    let gross_sales: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_amount), 0.0) FROM invoices i
             WHERE invoice_type = 'SALE' AND status != 'CANCELLED'
               AND (status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = i.id))",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let sales_returns: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_amount), 0.0) FROM invoices WHERE invoice_type = 'RETURN' AND status NOT IN ('RETURNED', 'CANCELLED')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let total_sales = ((gross_sales - sales_returns) * 100.0).round() / 100.0;

    let gross_tax_collected: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(tax_amount), 0.0) FROM invoices i
             WHERE invoice_type = 'SALE' AND status != 'CANCELLED'
               AND (status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = i.id))",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let returned_tax_collected: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(tax_amount), 0.0) FROM invoices WHERE invoice_type = 'RETURN' AND status NOT IN ('RETURNED', 'CANCELLED')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let total_tax_collected = ((gross_tax_collected - returned_tax_collected) * 100.0).round() / 100.0;
    let net_sales_ex_tax = ((total_sales - total_tax_collected) * 100.0).round() / 100.0;

    // 2. Total Purchases (Gross Purchases - Purchase Returns)
    // Include original purchases that have a linked purchase_returns record so they are deducted once, not twice.
    let gross_purchases: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_amount), 0.0)
             FROM invoices
             WHERE invoice_type = 'PURCHASE'
               AND status != 'CANCELLED'
               AND (
                 status != 'RETURNED'
                 OR EXISTS (
                   SELECT 1 FROM purchase_returns pr
                   WHERE pr.return_of_invoice_id = invoices.id
                      OR pr.notes = 'Return of Purchase [' || invoices.invoice_number || ']'
                 )
               )",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let gross_purchases_ex_tax: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(MAX(0.0, subtotal - discount_amount)), 0.0)
             FROM invoices
             WHERE invoice_type = 'PURCHASE'
               AND status != 'CANCELLED'
               AND (
                 status != 'RETURNED'
                 OR EXISTS (
                   SELECT 1 FROM purchase_returns pr
                   WHERE pr.return_of_invoice_id = invoices.id
                      OR pr.notes = 'Return of Purchase [' || invoices.invoice_number || ']'
                 )
               )",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let purchase_returns: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(total_amount), 0.0) FROM purchase_returns",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let purchase_returns_ex_tax: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                MAX(0.0, pr.total_amount - CASE WHEN COALESCE(pr.is_reverse_charge, 0) = 1 THEN 0.0 ELSE
                    COALESCE((SELECT SUM(pri.tax_amount + COALESCE(pri.cess_amount, 0.0)) FROM purchase_return_items pri WHERE pri.return_id = pr.id), 0.0)
                END)
             ), 0.0) FROM purchase_returns pr",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let total_purchases = ((gross_purchases - purchase_returns) * 100.0).round() / 100.0;
    let total_purchases_ex_tax = ((gross_purchases_ex_tax - purchase_returns_ex_tax) * 100.0).round() / 100.0;

    // 3. Accounts Receivable (Customer Balances > 0)
    let total_receivables: f64 = {
        let v: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(current_balance), 0.0) FROM parties WHERE party_type = 'CUSTOMER' AND current_balance > 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        (v * 100.0).round() / 100.0
    };

    // 4. Accounts Payable (Vendor Balances < 0, represented positively)
    let total_payables: f64 = {
        let v: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(ABS(current_balance)), 0.0) FROM parties WHERE party_type = 'VENDOR' AND current_balance < 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        (v * 100.0).round() / 100.0
    };

    // 5. Total Expenses (operating, staff salary, and separately tracked loan interest)
    let operating_expenses: f64 = conn
        .query_row(
            "SELECT COALESCE((SELECT SUM(amount) FROM expenses WHERE id NOT LIKE 'EXP-SAL-%'), 0.0)
                  + COALESCE((SELECT SUM(interest_amount) FROM loan_transactions), 0.0)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let salary_expenses: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount), 0.0) FROM salary_payments",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);

    let total_expenses = ((operating_expenses + salary_expenses) * 100.0).round() / 100.0;

    // 6. Total Stock Valuation (positive stock only)
    let total_stock_value: f64 = {
        let v: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(stock_quantity * purchase_price), 0.0) FROM items WHERE stock_quantity > 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        (v * 100.0).round() / 100.0
    };

    // 7. Sales Count & Low Stock Alert
    let sales_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM invoices i
             WHERE invoice_type = 'SALE' AND status != 'CANCELLED'
               AND (status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = i.id))",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let low_stock_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM items WHERE track_stock=1 AND stock_quantity <= min_stock_alert AND NOT EXISTS (SELECT 1 FROM gst_items g WHERE g.item_id=items.id AND g.is_service=1)",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    // 8. Cost of Goods Sold (COGS) & Net Operating Profit
    let item_catalog_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM items", [], |r| r.get(0))
        .unwrap_or(0);
    let sold_cogs: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                CASE
                    WHEN inv.invoice_type = 'SALE' THEN ii.quantity * CASE WHEN ii.cost_price_known = 1 OR ii.cost_price > 0 THEN ii.cost_price ELSE COALESCE(it.purchase_price, 0.0) END
                    WHEN inv.invoice_type = 'RETURN' THEN -ii.quantity * CASE WHEN ii.cost_price_known = 1 OR ii.cost_price > 0 THEN ii.cost_price ELSE COALESCE(it.purchase_price, 0.0) END
                    ELSE 0.0
                END
             ), 0.0)
             FROM invoice_items ii
             JOIN invoices inv ON ii.invoice_id = inv.id
             LEFT JOIN items it ON ii.item_id = it.id
             WHERE inv.invoice_type IN ('SALE', 'RETURN') AND inv.status != 'CANCELLED'
               AND (inv.status != 'RETURNED' OR EXISTS (SELECT 1 FROM invoices cn WHERE cn.return_of_invoice_id = inv.id))",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let cogs = if item_catalog_count == 0 {
        total_purchases_ex_tax
    } else {
        (sold_cogs * 100.0).round() / 100.0
    };
    let net_profit = ((net_sales_ex_tax - cogs - total_expenses) * 100.0).round() / 100.0;

    // 9. Fetch Opening Capital & Base Float
    let (opening_cash, opening_bank, capital_cash, capital_bank): (f64, f64, f64, f64) = conn
        .query_row(
            "SELECT opening_cash, opening_bank, capital_cash, capital_bank FROM settings WHERE id = 1",
            [],
            |r| Ok((
                r.get::<_, Option<f64>>(0)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
            )),
        )
        .unwrap_or((0.0, 0.0, 0.0, 0.0));

    // 10 & 11. Deterministic Master Liquidity Reconciliation (+ Credit Card & GST balances)
    let (cash_in_hand, cash_in_bank) = calculate_liquidity_internal(conn)?;
    let (card_receivable, card_payable) = calculate_card_balances_internal(conn)?;
    let (gst_output_liability, gst_itc_asset, gst_rcm_payable) =
        calculate_gst_balance_sheet_internal(conn)?;

    // 12. Active Loans Liability
    let active_loans: f64 = {
        let v: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(current_balance), 0.0) FROM business_loans WHERE status = 'ACTIVE'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        (v * 100.0).round() / 100.0
    };

    // 3b. Signed party advances (preserve balance-sheet equilibrium on advances)
    let customer_advances: f64 = {
        let v: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(ABS(current_balance)), 0.0) FROM parties WHERE party_type = 'CUSTOMER' AND current_balance < 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        (v * 100.0).round() / 100.0
    };
    let vendor_advances: f64 = {
        let v: f64 = conn
            .query_row(
                "SELECT COALESCE(SUM(current_balance), 0.0) FROM parties WHERE party_type = 'VENDOR' AND current_balance > 0",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0.0);
        (v * 100.0).round() / 100.0
    };

    // 13. Balance Sheet Calculations (includes card clearing + GST liability/ITC/RCM balances)
    let total_assets = ((cash_in_hand + cash_in_bank + card_receivable + total_receivables + vendor_advances + total_stock_value + gst_itc_asset) * 100.0).round() / 100.0;
    let total_liabilities = ((total_payables + customer_advances + active_loans + card_payable + gst_output_liability + gst_rcm_payable) * 100.0).round() / 100.0;
    let net_worth = ((total_assets - total_liabilities) * 100.0).round() / 100.0;
    let working_capital = (((cash_in_hand + cash_in_bank + card_receivable + total_receivables + vendor_advances + gst_itc_asset) - (total_payables + customer_advances + card_payable + gst_output_liability + gst_rcm_payable)) * 100.0).round() / 100.0;
    let opening_balance = ((opening_cash + opening_bank) * 100.0).round() / 100.0;
    let capital = ((capital_cash + capital_bank) * 100.0).round() / 100.0;

    // Recent invoices
    let mut stmt = conn
        .prepare(
            "SELECT id, invoice_number, invoice_type, party_id, party_name,
                    invoice_date, due_date, subtotal, discount_amount,
                    tax_amount, total_amount, paid_amount, status,
                    payment_method, notes, created_at, reference,
                    gross_discount_amount, discount_percent,
                    COALESCE(tax_mode, ''), COALESCE(tax_preset, '')
             FROM invoices ORDER BY created_at DESC LIMIT 6",
        )
        .map_err(|e| e.to_string())?;

    let inv_rows = stmt
        .query_map([], |row| {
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
                reference: row.get::<_, Option<String>>(16).unwrap_or(None),
                gross_discount_amount: row.get(17)?,
                discount_percent: row.get(18)?,
                tax_mode: row.get(19)?,
                tax_preset: row.get(20)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut recent_invoices = Vec::new();
    for i in inv_rows.flatten() {
        recent_invoices.push(i);
    }

    // Low stock items
    let mut stmt_items = conn
        .prepare(
            "SELECT id, name, sku, barcode, category, unit, purchase_price,
                    sale_price, stock_quantity, min_stock_alert, godown, created_at,
                    size, brand, tax_rate
             FROM items WHERE track_stock=1 AND stock_quantity <= min_stock_alert AND NOT EXISTS (SELECT 1 FROM gst_items g WHERE g.item_id=items.id AND g.is_service=1)
             ORDER BY stock_quantity ASC LIMIT 6",
        )
        .map_err(|e| e.to_string())?;

    let item_rows = stmt_items
        .query_map([], |row| {
            Ok(Item {
                id: row.get(0)?,
                name: row.get(1)?,
                sku: row.get(2)?,
                barcode: row.get(3)?,
                category: row.get(4)?,
                unit: row.get(5)?,
                purchase_price: row.get(6)?,
                sale_price: row.get(7)?,
                stock_quantity: row.get(8)?,
                min_stock_alert: row.get(9)?,
                godown: row.get(10)?,
                created_at: row.get(11)?,
                size: row.get::<_, Option<String>>(12).unwrap_or(None),
                brand: row.get::<_, Option<String>>(13).unwrap_or(None),
                tax_rate: row.get::<_, Option<f64>>(14).unwrap_or(None),
            })
        })
        .map_err(|e| e.to_string())?;

    let mut low_stock_items = Vec::new();
    for i in item_rows.flatten() {
        low_stock_items.push(i);
    }

    Ok(DashboardSummary {
        total_sales,
        net_sales_ex_tax,
        total_tax_collected,
        total_purchases,
        cogs,
        total_receivables,
        total_payables,
        total_expenses,
        net_profit,
        total_stock_value,
        sales_count,
        low_stock_count,
        recent_invoices,
        low_stock_items,
        cash_in_hand,
        cash_in_bank,
        card_receivable,
        card_payable,
        gst_output_liability,
        gst_itc_asset,
        gst_rcm_payable,
        total_assets,
        active_loans,
        total_liabilities,
        net_worth,
        working_capital,
        opening_balance,
        opening_cash,
        opening_bank,
        capital,
        capital_cash,
        capital_bank,
    })
}

fn read_daybook(conn: &Connection, date: &str) -> Result<(CashShift, Vec<DaybookEntry>), String> {
    let mut timed: Vec<(String, usize, DaybookEntry)> = Vec::new();
    let mut seq: usize = 0;

    let channel_label = |c: f64, b: f64, card: f64| -> String {
        let active = (c > 0.005) as u8 + (b > 0.005) as u8 + (card > 0.005) as u8;
        if active > 1 {
            "SPLIT".into()
        } else if card > 0.005 {
            "CARD".into()
        } else if b > 0.005 {
            "BANK".into()
        } else {
            "CASH".into()
        }
    };
    let normalize_sort_ts = |ts: &str| -> String {
        let t = ts.trim();
        if t.len() == 10 && t.as_bytes().get(4) == Some(&b'-') && t.as_bytes().get(7) == Some(&b'-') {
            format!("{}T00:00:00", t)
        } else {
            t.to_string()
        }
    };

    // Compute Cash opening balance going into `date`:
    // opening_cash + (capital_cash minus any CAPITAL deposits on or after `date`) + prior operational cash flows before `date`
    let (opening_cash, capital_cash): (f64, f64) = conn
        .query_row(
            "SELECT COALESCE(opening_cash, 0.0), COALESCE(capital_cash, 0.0) FROM settings WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0.0, 0.0));
    let capital_deposits_from_date: f64 = conn
        .query_row(
            "SELECT COALESCE(SUM(cash_amount), 0.0) FROM deposits WHERE deposit_type = 'CAPITAL' AND substr(deposit_date, 1, 10) >= ?1",
            params![date],
            |r| r.get(0),
        )
        .unwrap_or(0.0);
    let mut running_balance = opening_cash + (capital_cash - capital_deposits_from_date);

    // Prior Walk-in invoices cash flow before `date`
    {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT MAX(0.0, paid_amount - COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.invoice_id = invoices.id), 0.0)),
                    payment_method, invoice_type
             FROM invoices
             WHERE substr(invoice_date, 1, 10) < ?1
               AND (party_id IS NULL OR party_id = '')
               AND status NOT IN ('RETURNED', 'CANCELLED')",
        )
            && let Ok(rows) = stmt.query_map(params![date], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))) {
                for (amt, m, t) in rows.flatten() {
                    if amt > 0.005 {
                        let (c, _) = parse_payment_liquidity(&m, amt);
                        if t == "PURCHASE" || t == "RETURN" { running_balance -= c; } else if t == "SALE" { running_balance += c; }
                    }
                }
            }
    }
    // Prior Payments cash flow before `date`
    {
        if let Ok(mut stmt) = conn.prepare("SELECT amount, payment_method, payment_type FROM payments WHERE substr(payment_date, 1, 10) < ?1")
            && let Ok(rows) = stmt.query_map(params![date], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))) {
                for (amt, m, t) in rows.flatten() {
                    let (c, _) = parse_payment_liquidity(&m, amt);
                    if t == "IN" { running_balance += c; } else if t == "OUT" { running_balance -= c; }
                }
            }
    }
    // Prior Expenses cash flow before `date`
    {
        if let Ok(mut stmt) = conn.prepare("SELECT amount, payment_method FROM expenses WHERE substr(expense_date, 1, 10) < ?1 AND id NOT LIKE 'EXP-SAL-%'")
            && let Ok(rows) = stmt.query_map(params![date], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?))) {
                for (amt, m) in rows.flatten() {
                    let (c, _) = parse_payment_liquidity(&m, amt);
                    running_balance -= c;
                }
            }
    }
    // Prior Salary payouts cash flow before `date`
    {
        if let Ok(mut stmt) = conn.prepare("SELECT amount, payment_source FROM salary_payments WHERE substr(payment_date, 1, 10) < ?1")
            && let Ok(rows) = stmt.query_map(params![date], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?))) {
                for (amt, s) in rows.flatten() {
                    let (c, _) = parse_payment_liquidity(&s, amt);
                    running_balance -= c;
                }
            }
    }
    // Prior Transfers before `date`
    {
        if let Ok(mut stmt) = conn.prepare("SELECT direction, amount FROM cash_bank_transfers WHERE substr(timestamp, 1, 10) < ?1")
            && let Ok(rows) = stmt.query_map(params![date], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))) {
                for (dir, amt) in rows.flatten() {
                    if dir == "CASH_TO_BANK" { running_balance -= amt; } else if dir == "BANK_TO_CASH" { running_balance += amt; }
                }
            }
    }
    // Prior Loan cash transactions before `date`
    {
        if let Ok(mut stmt) = conn.prepare("SELECT transaction_type, account_type, amount FROM loan_transactions WHERE substr(timestamp, 1, 10) < ?1")
            && let Ok(rows) = stmt.query_map(params![date], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?))) {
                for (tx_t, acct, amt) in rows.flatten() {
                    if acct.to_uppercase().contains("CASH") {
                        if tx_t == "DRAWDOWN" { running_balance += amt; } else if tx_t == "REPAYMENT" { running_balance -= amt; }
                    }
                }
            }
    }
    // Prior operational deposits before `date`
    {
        if let Ok(mut stmt) = conn.prepare("SELECT cash_amount FROM deposits WHERE deposit_type != 'CAPITAL' AND substr(deposit_date, 1, 10) < ?1")
            && let Ok(rows) = stmt.query_map(params![date], |r| r.get::<_, f64>(0)) {
                for c in rows.flatten() {
                    running_balance += c;
                }
            }
    }

    // 1. Walk-in POS Sales & Purchases (exclude settled follow-up payments so they are not double-counted)
    {
        let mut inv_stmt = conn
            .prepare(
                "SELECT invoice_date, invoice_number, party_name, invoice_type,
                        MAX(0.0, paid_amount - COALESCE((SELECT SUM(p.amount) FROM payments p WHERE p.invoice_id = invoices.id), 0.0)),
                        payment_method, COALESCE(NULLIF(created_at, ''), invoice_date)
                 FROM invoices
                 WHERE substr(invoice_date, 1, 10) = ?1
                   AND (party_id IS NULL OR party_id = '')
                   AND paid_amount > 0.0
                   AND status NOT IN ('RETURNED', 'CANCELLED')
                 ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = inv_stmt
            .query_map(params![date], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, f64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for r in rows.flatten() {
            let (d, inv_num, p_name, inv_type, paid_amt, method, sort_ts) = r;
            if paid_amt <= 0.005 {
                continue;
            }
            let (c, b, card) = parse_payment_liquidity_with_card(&method, paid_amt);
            if c <= 0.005 && b <= 0.005 && card <= 0.005 {
                continue;
            }
            let (cash_in, cash_out, bank_in, bank_out, entry_type, title) = if inv_type == "PURCHASE" {
                (0.0, c, 0.0, b, "PURCHASE".to_string(), format!("Walk-in Purchase: {}", p_name))
            } else if inv_type == "RETURN" {
                (0.0, c, 0.0, b, "RETURN".to_string(), format!("Walk-in Return Refund: {}", p_name))
            } else {
                (c, 0.0, b, 0.0, "SALE".to_string(), format!("Walk-in Sale: {}", p_name))
            };
            seq += 1;
            timed.push((
                normalize_sort_ts(&sort_ts),
                seq,
                DaybookEntry {
                    date: d,
                    reference: inv_num,
                    title,
                    entry_type,
                    cash_in,
                    cash_out,
                    bank_in,
                    bank_out,
                    payment_channel: channel_label(c, b, card),
                    balance: 0.0,
                },
            ));
        }
    }

    // 2. Customer & Vendor Payments in & out (including settled Walk-in follow-ups)
    {
        let mut stmt = conn
            .prepare(
                "SELECT p.payment_date, p.reference, p.party_name, p.payment_type, p.amount, p.payment_method,
                        COALESCE(NULLIF(i.created_at, ''), p.payment_date)
                 FROM payments p
                 LEFT JOIN invoices i ON i.id = p.invoice_id AND substr(i.invoice_date, 1, 10) = substr(p.payment_date, 1, 10)
                 WHERE substr(p.payment_date, 1, 10) = ?1 ORDER BY p.rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let rows = stmt
            .query_map(params![date], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, f64>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for r in rows.flatten() {
            let (p_date, reference, party_name, p_type, amount, method, sort_ts) = r;
            let (c, b, card) = parse_payment_liquidity_with_card(&method, amount);
            if c <= 0.005 && b <= 0.005 && card <= 0.005 {
                continue;
            }
            let (cash_in, cash_out, bank_in, bank_out) = if p_type == "IN" {
                (c, 0.0, b, 0.0)
            } else {
                (0.0, c, 0.0, b)
            };

            seq += 1;
            timed.push((
                normalize_sort_ts(&sort_ts),
                seq,
                DaybookEntry {
                    date: p_date,
                    reference,
                    title: if p_type == "IN" {
                        format!("Receipt from {}", party_name)
                    } else {
                        format!("Payment to {}", party_name)
                    },
                    entry_type: if p_type == "IN" { "PAYMENT_IN".into() } else { "PAYMENT_OUT".into() },
                    cash_in,
                    cash_out,
                    bank_in,
                    bank_out,
                    payment_channel: channel_label(c, b, card),
                    balance: 0.0,
                },
            ));
        }
    }

    // 3. Operating Expenses (excluding mirrored EXP-SAL-% payroll entries)
    {
        let mut exp_stmt = conn
            .prepare(
                "SELECT expense_date, title, amount, payment_method, COALESCE(NULLIF(created_at, ''), expense_date)
                 FROM expenses
                 WHERE substr(expense_date, 1, 10) = ?1 AND id NOT LIKE 'EXP-SAL-%'
                 ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let exp_rows = exp_stmt
            .query_map(params![date], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for exp in exp_rows.flatten() {
            let (d, t, a, method, sort_ts) = exp;
            let (c, b, card) = parse_payment_liquidity_with_card(&method, a);
            seq += 1;
            timed.push((
                normalize_sort_ts(&sort_ts),
                seq,
                DaybookEntry {
                    date: d,
                    reference: "EXP".into(),
                    title: format!("Expense: {}", t),
                    entry_type: "EXPENSE".into(),
                    cash_in: 0.0,
                    cash_out: c,
                    bank_in: 0.0,
                    bank_out: b,
                    payment_channel: channel_label(c, b, card),
                    balance: 0.0,
                },
            ));
        }
    }

    // 4. Staff Salary Disbursements
    {
        let mut sal_stmt = conn
            .prepare(
                "SELECT payment_date, voucher_number, employee_name, amount, payment_source, COALESCE(NULLIF(created_at, ''), payment_date)
                 FROM salary_payments WHERE substr(payment_date, 1, 10) = ?1 ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let sal_rows = sal_stmt
            .query_map(params![date], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for sal in sal_rows.flatten() {
            let (d, v_num, emp_name, amt, src, sort_ts) = sal;
            let (c, b, card) = parse_payment_liquidity_with_card(&src, amt);
            seq += 1;
            timed.push((
                normalize_sort_ts(&sort_ts),
                seq,
                DaybookEntry {
                    date: d,
                    reference: v_num,
                    title: format!("Salary Payout: {}", emp_name),
                    entry_type: "SALARY".into(),
                    cash_in: 0.0,
                    cash_out: c,
                    bank_in: 0.0,
                    bank_out: b,
                    payment_channel: channel_label(c, b, card),
                    balance: 0.0,
                },
            ));
        }
    }

    // 5. Cash <-> Bank Contra Transfers
    {
        let mut tr_stmt = conn
            .prepare(
                "SELECT timestamp, direction, amount, notes
                 FROM cash_bank_transfers WHERE substr(timestamp, 1, 10) = ?1 ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let tr_rows = tr_stmt
            .query_map(params![date], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, String>(3)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for tr in tr_rows.flatten() {
            let (ts, direction, amt, notes) = tr;
            let (cash_in, cash_out, bank_in, bank_out, label) = if direction == "CASH_TO_BANK" {
                (0.0, amt, amt, 0.0, "Cash Deposited to Bank")
            } else {
                (amt, 0.0, 0.0, amt, "Cash Withdrawn from Bank")
            };
            seq += 1;
            timed.push((
                ts.clone(),
                seq,
                DaybookEntry {
                    date: ts.chars().take(10).collect(),
                    reference: "CONTRA".into(),
                    title: if notes.trim().is_empty() { label.into() } else { format!("{}: {}", label, notes) },
                    entry_type: "TRANSFER".into(),
                    cash_in,
                    cash_out,
                    bank_in,
                    bank_out,
                    payment_channel: "SPLIT".into(),
                    balance: 0.0,
                },
            ));
        }
    }

    // 6. Business Loan Transactions (Drawdowns & Repayments)
    {
        let mut ln_stmt = conn
            .prepare(
                "SELECT timestamp, transaction_type, account_type, amount, notes
                 FROM loan_transactions WHERE substr(timestamp, 1, 10) = ?1 ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let ln_rows = ln_stmt
            .query_map(params![date], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for ln in ln_rows.flatten() {
            let (ts, tx_type, acct_type, amt, notes) = ln;
            let is_bank = !acct_type.to_uppercase().contains("CASH");
            let (cash_in, cash_out, bank_in, bank_out, entry_type) = if tx_type == "DRAWDOWN" {
                if is_bank {
                    (0.0, 0.0, amt, 0.0, "LOAN_DRAWDOWN".to_string())
                } else {
                    (amt, 0.0, 0.0, 0.0, "LOAN_DRAWDOWN".to_string())
                }
            } else if is_bank {
                (0.0, 0.0, 0.0, amt, "LOAN_REPAYMENT".to_string())
            } else {
                (0.0, amt, 0.0, 0.0, "LOAN_REPAYMENT".to_string())
            };
            seq += 1;
            timed.push((
                ts.clone(),
                seq,
                DaybookEntry {
                    date: ts.chars().take(10).collect(),
                    reference: "LOAN".into(),
                    title: if notes.trim().is_empty() { entry_type.clone() } else { notes },
                    entry_type,
                    cash_in,
                    cash_out,
                    bank_in,
                    bank_out,
                    payment_channel: if is_bank { "BANK".into() } else { "CASH".into() },
                    balance: 0.0,
                },
            ));
        }
    }

    // 7. Deposits & Capital Injections
    {
        let mut dep_stmt = conn
            .prepare(
                "SELECT id, deposit_type, cash_amount, bank_amount, notes, deposit_date, timestamp
                 FROM deposits WHERE substr(deposit_date, 1, 10) = ?1 ORDER BY rowid ASC",
            )
            .map_err(|e| e.to_string())?;

        let dep_rows = dep_stmt
            .query_map(params![date], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        for (dep_id, dep_type, c_amt, b_amt, notes, d_date, ts) in dep_rows.flatten() {
            if c_amt <= 0.005 && b_amt <= 0.005 {
                continue;
            }
            let entry_type = if dep_type == "CAPITAL" {
                "CAPITAL_INJECTION".to_string()
            } else {
                "DEPOSIT".to_string()
            };
            let title = if dep_type == "CAPITAL" {
                if notes.trim().is_empty() { "Owner Capital Injection".into() } else { format!("Owner Capital: {}", notes) }
            } else if dep_type == "BANK" {
                if notes.trim().is_empty() { "Bank Deposit".into() } else { format!("Bank Deposit: {}", notes) }
            } else if notes.trim().is_empty() {
                "Cash Drawer Deposit".into()
            } else {
                format!("Cash Deposit: {}", notes)
            };
            seq += 1;
            timed.push((
                if ts.trim().is_empty() { d_date.clone() } else { ts },
                seq,
                DaybookEntry {
                    date: d_date.chars().take(10).collect(),
                    reference: dep_id,
                    title,
                    entry_type,
                    cash_in: c_amt,
                    cash_out: 0.0,
                    bank_in: b_amt,
                    bank_out: 0.0,
                    payment_channel: channel_label(c_amt, b_amt, 0.0),
                    balance: 0.0,
                },
            ));
        }
    }

    timed.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let opening_cash = (running_balance * 100.0).round() / 100.0;
    running_balance = opening_cash;
    let mut entries = Vec::with_capacity(timed.len());
    for (_, _, mut entry) in timed {
        running_balance = ((running_balance + entry.cash_in - entry.cash_out) * 100.0).round() / 100.0;
        entry.balance = running_balance;
        entries.push(entry);
    }

    let shift = CashShift {
        opening_cash,
        net_cash: ((running_balance - opening_cash) * 100.0).round() / 100.0,
        expected_cash: running_balance,
    };
    Ok((shift, entries))
}

pub fn get_daybook_internal(conn: &Connection, date: &str) -> Result<Vec<DaybookEntry>, String> {
    read_daybook(conn, date).map(|(_, entries)| entries)
}

pub fn get_cash_shift_internal(conn: &Connection, date: &str) -> Result<CashShift, String> {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| "Select a valid shift date".to_string())?;
    read_daybook(conn, date).map(|(shift, _)| shift)
}

#[tauri::command]
pub fn get_cash_shift(date: String, state: State<'_, Mutex<AppState>>) -> Result<CashShift, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    get_cash_shift_internal(&conn, &date)
}

#[tauri::command]
pub fn get_daybook(date: String, state: State<'_, Mutex<AppState>>) -> Result<Vec<DaybookEntry>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    get_daybook_internal(&conn, &date)
}

// ----------------------------------------------------------------------------
// AUDIT LOGS & SYSTEM
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn get_audit_logs(
    limit: Option<i64>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<AuditLog>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let row_limit = limit.unwrap_or(200).clamp(1, 1000);

    let mut stmt = conn
        .prepare(
            "SELECT id, action, entity, entity_id, details, timestamp
             FROM audit_logs ORDER BY id DESC LIMIT ?1",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![row_limit], |row| {
            Ok(AuditLog {
                id: row.get(0)?,
                action: row.get(1)?,
                entity: row.get(2)?,
                entity_id: row.get(3)?,
                details: row.get(4)?,
                timestamp: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut logs = Vec::new();
    for l in rows {
        logs.push(l.map_err(|e| e.to_string())?);
    }
    Ok(logs)
}

// ----------------------------------------------------------------------------
// SEEDING SIMULATED 30-DAY BUSINESS DATA
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn seed_demo_data(days: i32, pin: Option<String>, state: State<'_, Mutex<AppState>>) -> Result<String, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    if let Some(ref p) = pin {
        let has_pin: bool = conn
            .query_row("SELECT TRIM(COALESCE(password_hash, '')) != '' FROM app_auth WHERE id = 1", [], |r| r.get(0))
            .unwrap_or(false);
        if has_pin {
            verify_stored_pin_and_throttle(&conn, p)?;
        }
    }
    create_database_backup_internal(&conn)
        .map_err(|e| format!("Could not create verified pre-seed safety backup: {}", e))?;
    seed_demo_data_conn(&mut conn, days)
}

pub fn seed_demo_data_conn(conn: &mut Connection, days: i32) -> Result<String, String> {
    let num_days = if days <= 0 { 30 } else { days };
    let now_date = Local::now().date_naive();
    let opening_date = now_date.checked_sub_days(chrono::Days::new(num_days as u64))
        .ok_or_else(|| "Demo data date range is out of bounds".to_string())?;
    let opening_date = opening_date.format("%Y-%m-%d").to_string();
    {
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        // Clear all operational, catalog, GST, banking, payroll, and log tables cleanly in child-first FK order
        tx.execute_batch(
            "DELETE FROM gst_invoice_items;
             DELETE FROM gst_invoices;
             DELETE FROM gst_items;
             DELETE FROM gst_parties;
             DELETE FROM notification_events;
             DELETE FROM supplier_credit_schedules;
             DELETE FROM inventory_cost_events;
             DELETE FROM operation_idempotency;
             DELETE FROM bill_settlements;
             DELETE FROM deposits;
             DELETE FROM cash_bank_transfers;
             DELETE FROM loan_transactions;
             DELETE FROM invoice_items;
             DELETE FROM estimate_items;
             DELETE FROM purchase_return_items;
             DELETE FROM stock_movements;
             DELETE FROM employee_attendance;
             DELETE FROM salary_payments;
             DELETE FROM payments;
             DELETE FROM expenses;
             DELETE FROM recurring_bill_payments;
             DELETE FROM recurring_bills;
             DELETE FROM purchase_orders;
             DELETE FROM cash_closings;
             DELETE FROM estimates;
             DELETE FROM purchase_returns;
             DELETE FROM invoices;
             DELETE FROM items;
             DELETE FROM parties;
             DELETE FROM employees;
             DELETE FROM business_loans;
             DELETE FROM bank_accounts;
             DELETE FROM audit_logs;
             UPDATE settings SET
                opening_cash = 1000.0,
                opening_bank = 5000.0,
                opening_balance_mode = 'SPLIT',
                capital_cash = 0.0,
                capital_bank = 0.0,
                capital_mode = 'CASH'
             WHERE id = 1;"
        )
        .map_err(|e| e.to_string())?;

        let now_ts = Local::now().to_rfc3339();
        tx.execute(
            "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
             VALUES ('BANK-PRIMARY', 'Primary Operating Account', 'Commercial Bank', '0001', 5000.0, 1, ?1)",
            params![now_ts],
        )
        .map_err(|e| e.to_string())?;

        // 1. Seed Categories & Items (higher initial stock so demo sales leave positive stock)
        let items_data = vec![
            ("Ethiopian Single-Origin Coffee Beans (500g)", "BEV-001", "8901001", "Beverages", "pack", 12.0, 22.0, 120.0, 15.0, "Front Store"),
            ("Cold Brew Concentrate (1L)", "BEV-002", "8901002", "Beverages", "bottle", 8.5, 16.0, 80.0, 10.0, "Cold Storage"),
            ("Organic Matcha Green Tea Powder", "BEV-003", "8901003", "Beverages", "jar", 14.0, 26.5, 60.0, 8.0, "Front Store"),
            ("Almond Croissant (Artisan)", "BAKE-001", "8901004", "Bakery", "pcs", 1.8, 4.5, 150.0, 20.0, "Kitchen Shelf"),
            ("Sourdough Country Loaf", "BAKE-002", "8901005", "Bakery", "loaf", 3.0, 7.5, 80.0, 12.0, "Kitchen Shelf"),
            ("Dark Chocolate Espresso Truffles", "BAKE-003", "8901006", "Bakery", "box", 6.0, 12.0, 45.0, 10.0, "Front Store"),
            ("Stainless Steel Thermal Tumbler 16oz", "MERCH-001", "8901007", "Merchandise", "pcs", 9.0, 24.0, 70.0, 8.0, "Godown A"),
            ("Ceramic Minimalist Mug (Matte Charcoal)", "MERCH-002", "8901008", "Merchandise", "pcs", 5.5, 15.0, 90.0, 10.0, "Godown A"),
            ("Hand Drip Glass Carafe & Filter Set", "MERCH-003", "8901009", "Merchandise", "set", 18.0, 38.0, 50.0, 6.0, "Godown B"),
            ("Oat Milk Barista Blend (6x1L Box)", "SUP-001", "8901010", "Supplies", "box", 13.0, 21.0, 75.0, 10.0, "Cold Storage"),
            ("Eco-Friendly Takeout Coffee Cups (100pk)", "SUP-002", "8901011", "Supplies", "pack", 7.0, 14.0, 140.0, 25.0, "Godown B"),
            ("Unbleached Paper Coffee Filters (100pk)", "SUP-003", "8901012", "Supplies", "pack", 2.2, 5.0, 160.0, 30.0, "Front Store"),
        ];

        let mut item_ids = Vec::new();

        for it in &items_data {
            let id = Uuid::new_v4().to_string();
            item_ids.push((id.clone(), it.0, it.5, it.6, it.4)); // id, name, purchase, sale, unit

            tx.execute(
                "INSERT INTO items (id, name, sku, barcode, category, unit,
                                    purchase_price, sale_price, stock_quantity,
                                    min_stock_alert, godown, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    id, it.0, it.1, it.2, it.3, it.4, it.5, it.6, it.7, it.8, it.9,
                    opening_date,
                ],
            )
            .map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                              quantity_after, movement_type, reference_id,
                                              timestamp, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'OPENING', 'INITIAL_STOCK', ?6, 'Opening stock initialized')",
                params![
                    Uuid::new_v4().to_string(),
                    id,
                    it.0,
                    it.7,
                    it.7,
                    opening_date,
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        // 2. Seed Parties with zero opening balance so current_balance reconciles 100% with seeded open invoices
        let parties_data = vec![
            ("Alexander Wright", "CUSTOMER", "+1 555-0121", "alex.w@gmail.com", "12 Sunset Blvd", "CUST-901", 0.0, 0.0),
            ("Sophia Lin & Co", "CUSTOMER", "+1 555-0134", "sophia@linstudio.design", "88 Design District", "CUST-902", 0.0, 0.0),
            ("Marcus Vance", "CUSTOMER", "+1 555-0145", "marcus.v@acme.org", "45 Wall Street", "CUST-903", 0.0, 0.0),
            ("Bella Terra Roasters", "VENDOR", "+1 555-0188", "orders@bellaterra.coffee", "400 Harbor Pier", "VEN-401", 0.0, 0.0),
            ("Alpine Bakery Supplies", "VENDOR", "+1 555-0192", "wholesale@alpinebakery.io", "12 Mill Road", "VEN-402", 0.0, 0.0),
            ("Nordic Packaging Ltd", "VENDOR", "+1 555-0199", "sales@nordicpack.com", "76 Industrial Way", "VEN-403", 0.0, 0.0),
        ];

        let mut customer_ids = Vec::new();
        let mut vendor_ids = Vec::new();

        for p in &parties_data {
            let id = Uuid::new_v4().to_string();
            if p.1 == "CUSTOMER" {
                customer_ids.push((id.clone(), p.0.to_string()));
            } else {
                vendor_ids.push((id.clone(), p.0.to_string()));
            }

            tx.execute(
                "INSERT INTO parties (id, name, party_type, phone, email, address,
                                     tax_number, opening_balance, current_balance, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![id, p.0, p.1, p.2, p.3, p.4, p.5, p.6, p.7, opening_date],
            )
            .map_err(|e| e.to_string())?;
        }

        // 3. Generate realistic sales, purchases, and expenses
        let payment_methods = ["CASH", "CARD", "TRANSFER", "UPI"];
        let mut inv_counter = 1;

        for d in (0..num_days).rev() {
            let current_day = now_date - chrono::Duration::days(d as i64);
            let date_str = current_day.format("%Y-%m-%d").to_string();

            // Periodic vendor purchases (every 8 days)
            if d % 8 == 0 {
                let ven = &vendor_ids[(d as usize / 8) % vendor_ids.len()];
                let pur_num = format!("PUR-{:04}", (d / 8) + 1);
                let pur_id = Uuid::new_v4().to_string();

                let it1 = &item_ids[0];
                let it2 = &item_ids[9];
                let qty1 = 10.0;
                let qty2 = 15.0;
                let cost1 = it1.2;
                let cost2 = it2.2;
                let line_tot1 = qty1 * cost1;
                let line_tot2 = qty2 * cost2;
                let pur_subtotal = line_tot1 + line_tot2;
                let leave_open_vendor = d == 0;
                let pur_paid = if leave_open_vendor { 0.0 } else { pur_subtotal };
                let pur_status = if leave_open_vendor { "UNPAID" } else { "PAID" };
                let pur_method = if leave_open_vendor { "Credit" } else { "TRANSFER" };

                tx.execute(
                    "INSERT INTO invoices (id, invoice_number, invoice_type, party_id,
                                          party_name, invoice_date, due_date, subtotal,
                                          discount_amount, tax_amount, total_amount, paid_amount,
                                          status, payment_method, notes, created_at)
                     VALUES (?1, ?2, 'PURCHASE', ?3, ?4, ?5, ?5, ?6, 0.0, 0.0, ?6, ?7, ?8, ?9, 'Restocking order', ?10)",
                    params![
                        pur_id, pur_num, ven.0, ven.1, date_str, pur_subtotal, pur_paid, pur_status, pur_method,
                        format!("{}T09:00:00", date_str),
                    ],
                )
                .map_err(|e| e.to_string())?;

                for (it, qty, cost, line_tot) in [(it1, qty1, cost1, line_tot1), (it2, qty2, cost2, line_tot2)] {
                    tx.execute(
                        "INSERT INTO invoice_items (id, invoice_id, item_id, item_name, quantity, unit, unit_price, discount_percent, tax_rate, line_total)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0.0, 0.0, ?8)",
                        params![Uuid::new_v4().to_string(), pur_id, it.0, it.1, qty, it.4, cost, line_tot],
                    )
                    .map_err(|e| e.to_string())?;

                    tx.execute("UPDATE items SET stock_quantity = stock_quantity + ?1 WHERE id = ?2", params![qty, it.0]).map_err(|e| e.to_string())?;
                    let cur_s: f64 = tx.query_row("SELECT stock_quantity FROM items WHERE id = ?1", params![it.0], |r| r.get(0)).map_err(|e| e.to_string())?;
                    tx.execute(
                        "INSERT INTO stock_movements (id, item_id, item_name, change_quantity, quantity_after, movement_type, reference_id, timestamp, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'PURCHASE', ?6, ?7, 'Restocking order')",
                        params![Uuid::new_v4().to_string(), it.0, it.1, qty, cur_s, pur_num, date_str],
                    )
                    .map_err(|e| e.to_string())?;
                }

                if pur_paid > 0.0 {
                    tx.execute(
                        "INSERT INTO payments (id, invoice_id, party_id, party_name, amount, payment_type, payment_method, payment_date, reference, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'OUT', 'TRANSFER', ?6, ?7, 'Supplier bill settled')",
                        params![Uuid::new_v4().to_string(), pur_id, ven.0, ven.1, pur_paid, date_str, pur_num],
                    )
                    .map_err(|e| e.to_string())?;
                } else {
                    tx.execute(
                        "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                        params![pur_subtotal, ven.0],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }

            // 2 to 4 sales per day
            let sales_today = 2 + (d % 3);
            for s in 0..sales_today {
                let inv_id = Uuid::new_v4().to_string();
                let inv_num = format!("INV-{:05}", inv_counter);
                inv_counter += 1;

                let cust = &customer_ids[(s as usize + d as usize) % customer_ids.len()];
                let pay_method = payment_methods[(s as usize + d as usize) % payment_methods.len()];

                let mut subtotal = 0.0;
                let mut line_items = Vec::new();
                let item_count = 1 + ((s + d) % 3);

                for i in 0..item_count {
                    let it_idx = (s as usize + d as usize * 2 + i as usize) % item_ids.len();
                    let it = &item_ids[it_idx];
                    let qty = 1.0 + ((s + i) % 3) as f64;
                    let price = it.3;
                    let line_tot = qty * price;
                    subtotal += line_tot;

                    line_items.push((it.0.clone(), it.1, qty, it.4, price, line_tot));
                }

                let tax = (subtotal * 0.05 * 100.0).round() / 100.0;
                let total = ((subtotal + tax) * 100.0).round() / 100.0;
                let is_unpaid = (s == 0) && (d < 5);
                let paid = if is_unpaid { (total * 0.5 * 100.0).round() / 100.0 } else { total };
                let status = if paid >= total - 0.01 { "PAID" } else { "PARTIAL" };

                tx.execute(
                    "INSERT INTO invoices (id, invoice_number, invoice_type, party_id,
                                          party_name, invoice_date, due_date, subtotal,
                                          discount_amount, tax_amount, total_amount, paid_amount,
                                          status, payment_method, notes, created_at)
                     VALUES (?1, ?2, 'SALE', ?3, ?4, ?5, ?5, ?6, 0.0, ?7, ?8, ?9, ?10, ?11, 'Counter sale', ?12)",
                    params![
                        inv_id, inv_num, cust.0, cust.1, date_str, subtotal, tax, total, paid, status, pay_method,
                        format!("{}T14:30:00", date_str),
                    ],
                )
                .map_err(|e| e.to_string())?;

                for li in line_items {
                    tx.execute(
                        "INSERT INTO invoice_items (id, invoice_id, item_id, item_name,
                                                    quantity, unit, unit_price, discount_percent,
                                                    tax_rate, line_total)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0.0, 5.0, ?8)",
                        params![
                            Uuid::new_v4().to_string(), inv_id, li.0, li.1, li.2, li.3, li.4, li.5,
                        ],
                    )
                    .map_err(|e| e.to_string())?;

                    let current: f64 = tx.query_row(
                        "SELECT stock_quantity FROM items WHERE id = ?1",
                        [&li.0],
                        |row| row.get(0),
                    ).map_err(|e| e.to_string())?;
                    if current < li.2 {
                        let replenishment = 25.0;
                        tx.execute("UPDATE items SET stock_quantity = stock_quantity + ?1 WHERE id = ?2", params![replenishment, li.0])
                            .map_err(|e| e.to_string())?;
                        tx.execute(
                            "INSERT INTO stock_movements (id, item_id, item_name, change_quantity, quantity_after,
                                                          movement_type, reference_id, timestamp, notes)
                             VALUES (?1, ?2, ?3, ?4, ?5, 'ADJUSTMENT', ?6, ?7, 'Demo inventory replenishment')",
                            params![Uuid::new_v4().to_string(), li.0, li.1, replenishment, current + replenishment, inv_num, date_str],
                        ).map_err(|e| e.to_string())?;
                    }
                    tx.execute("UPDATE items SET stock_quantity = stock_quantity - ?1 WHERE id = ?2", params![li.2, li.0]).map_err(|e| e.to_string())?;
                    let cur_s: f64 = tx.query_row("SELECT stock_quantity FROM items WHERE id = ?1", params![li.0], |r| r.get(0)).map_err(|e| e.to_string())?;
                    tx.execute(
                        "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                                      quantity_after, movement_type, reference_id,
                                                      timestamp, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'SALE', ?6, ?7, 'Counter POS Sale')",
                        params![
                            Uuid::new_v4().to_string(), li.0, li.1, -li.2, cur_s, inv_num, date_str,
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                }

                if paid > 0.0 {
                    tx.execute(
                        "INSERT INTO payments (id, invoice_id, party_id, party_name,
                                              amount, payment_type, payment_method,
                                              payment_date, reference, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, 'IN', ?6, ?7, ?8, 'Sale settled')",
                        params![
                            Uuid::new_v4().to_string(), inv_id, cust.0, cust.1, paid, pay_method, date_str, inv_num,
                        ],
                    )
                    .map_err(|e| e.to_string())?;
                }

                let unpaid = total - paid;
                if unpaid > 0.01 {
                    tx.execute(
                        "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
                        params![unpaid, cust.0],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }

            if d % 2 == 0 {
                let exp_cats = [
                    ("Utility: Electric & Water", "Utilities & Electricity", 180.0),
                    ("High Speed Fiber Internet", "Software & Subscriptions", 65.0),
                    ("Store Cleaning & Sanitation Supplies", "Repairs & Maintenance", 42.0),
                    ("Social Media & Local Flyer Promotion", "Marketing & Advertising", 50.0),
                    ("Takeout Cups & Bio Packaging Restock", "Packaging & Supplies", 85.0),
                    ("Courier & Logistics Delivery Fee", "Inventory & Logistics", 28.0),
                    ("Staff Weekly Shift Allowance", "Salaries & Wages", 250.0),
                    ("Petty Cash: Cafe Milk & Fresh Citrus", "Miscellaneous", 22.5),
                ];
                let exp = &exp_cats[(d as usize / 2) % exp_cats.len()];
                tx.execute(
                    "INSERT INTO expenses (id, title, category, amount, expense_date, payment_method, notes)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'Cash', 'Operating store expenditure')",
                    params![Uuid::new_v4().to_string(), exp.0, exp.1, exp.2, date_str],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        DatabaseManager::log_audit(
            &tx,
            "SEED",
            "SYSTEM",
            "DEMO",
            &format!("Generated {} days of commercial business data", num_days),
        )
        .map_err(|e| e.to_string())?;

        let (_, bank_balance) = calculate_liquidity_internal(&tx)?;
        tx.execute(
            "UPDATE bank_accounts SET current_balance = ?1 WHERE is_primary = 1",
            [bank_balance],
        ).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
    }

    Ok(format!("Successfully generated {} days of business records.", num_days))
}

#[tauri::command]
pub fn clear_all_data(pin: Option<String>, state: State<'_, Mutex<AppState>>) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    if let Some(ref p) = pin {
        let has_pin: bool = conn
            .query_row("SELECT TRIM(COALESCE(password_hash, '')) != '' FROM app_auth WHERE id = 1", [], |r| r.get(0))
            .unwrap_or(false);
        if has_pin {
            verify_stored_pin_and_throttle(&conn, p)?;
        }
    }
    create_database_backup_internal(&conn)
        .map_err(|e| format!("Could not create verified pre-wipe safety backup: {}", e))?;
    let now = Local::now().to_rfc3339();

    conn.execute_batch("PRAGMA foreign_keys = OFF;")
        .map_err(|e| e.to_string())?;

    let clear_res: Result<(), String> = (|| {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute_batch(
            "DELETE FROM gst_invoice_items;
             DELETE FROM gst_invoices;
             DELETE FROM gst_items;
             DELETE FROM gst_parties;
             DELETE FROM notification_events;
             DELETE FROM supplier_credit_schedules;
             DELETE FROM inventory_cost_events;
             DELETE FROM operation_idempotency;
             DELETE FROM bill_settlements;
             DELETE FROM deposits;
             DELETE FROM cash_bank_transfers;
             DELETE FROM loan_transactions;
             DELETE FROM invoice_items;
             DELETE FROM estimate_items;
             DELETE FROM purchase_return_items;
             DELETE FROM stock_movements;
             DELETE FROM employee_attendance;
             DELETE FROM salary_payments;
             DELETE FROM payments;
             DELETE FROM expenses;
             DELETE FROM recurring_bill_payments;
             DELETE FROM recurring_bills;
             DELETE FROM purchase_orders;
             DELETE FROM cash_closings;
             DELETE FROM estimates;
             DELETE FROM purchase_returns;
             DELETE FROM invoices;
             DELETE FROM items;
             DELETE FROM parties;
             DELETE FROM employees;
             DELETE FROM business_loans;
             DELETE FROM bank_accounts;
             DELETE FROM audit_logs;
             UPDATE settings SET
                opening_cash = 0.0,
                opening_bank = 0.0,
                opening_balance_mode = 'CASH',
                capital_cash = 0.0,
                capital_bank = 0.0,
                capital_mode = 'CASH'
             WHERE id = 1;"
        )
        .map_err(|e| e.to_string())?;

        tx.execute(
            "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
             VALUES ('BANK-PRIMARY', 'Primary Operating Account', 'Commercial Bank', '0001', 0.0, 1, ?1)",
            params![now],
        )
        .map_err(|e| e.to_string())?;

        DatabaseManager::log_audit(
            &tx,
            "RESET",
            "DATABASE",
            "ALL",
            "Purged all operational, payroll, banking, and opening liquidity records",
        )
        .map_err(|e| e.to_string())?;

        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    })();

    let fk_res = conn.execute_batch("PRAGMA foreign_keys = ON;");
    clear_res?;
    fk_res.map_err(|e| e.to_string())?;

    Ok(true)
}

// ----------------------------------------------------------------------------
// SAFE BACKUP & VAULT ENGINE
// ----------------------------------------------------------------------------

pub fn rotate_backups(dir: &std::path::Path, max_keep: usize) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        let mut backups: Vec<(std::path::PathBuf, std::time::SystemTime)> = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("db")
                && let Ok(meta) = path.metadata()
                    && let Ok(modified) = meta.modified() {
                        backups.push((path, modified));
                    }
        }

        // Sort newest first
        backups.sort_by_key(|a| std::cmp::Reverse(a.1));

        // Delete older ones beyond max_keep
        if backups.len() > max_keep {
            for (p, _) in &backups[max_keep..] {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

fn get_backups_storage_dir_for_conn(conn: &Connection) -> (std::path::PathBuf, std::path::PathBuf) {
    let db_file = conn
        .query_row("PRAGMA database_list", [], |r| r.get::<_, String>(2))
        .unwrap_or_default();
    let trimmed = db_file.trim();
    if trimmed.is_empty() {
        let base = std::env::temp_dir().join("lynterminal_test_backups");
        return (base.join("backups"), base.join("vault"));
    }
    DatabaseManager::backup_dirs_for_path(std::path::Path::new(trimmed))
}

pub fn create_database_backup_internal(conn: &Connection) -> Result<String, String> {
    let (backup_dir, vault_dir) = get_backups_storage_dir_for_conn(conn);

    std::fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&vault_dir).map_err(|e| e.to_string())?;

    let rand_suffix = &uuid::Uuid::new_v4().to_string()[..8];
    let now_str = Local::now().format("%Y%m%d_%H%M%S_%3f").to_string();
    let filename = format!("lynterminal_backup_{}_{}.db", now_str, rand_suffix);
    let target_path = backup_dir.join(&filename);
    let vault_path = vault_dir.join(&filename);

    DatabaseManager::vacuum_into_verified(conn, &target_path)?;
    DatabaseManager::mirror_snapshot(&target_path, &vault_path)
        .map_err(|e| format!("Failed verifying vault backup copy: {}", e))?;

    rotate_backups(&backup_dir, 10);
    rotate_backups(&vault_dir, 10);

    Ok(target_path.to_string_lossy().to_string())
}

pub fn create_pre_update_backup_internal(conn: &Connection, version: &str) -> Result<String, String> {
    let (backup_dir, vault_dir) = get_backups_storage_dir_for_conn(conn);

    std::fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&vault_dir).map_err(|e| e.to_string())?;

    let rand_suffix = &uuid::Uuid::new_v4().to_string()[..8];
    let v_sanitized: String = version
        .trim()
        .trim_start_matches('v')
        .trim_end_matches('v')
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let v_clean = v_sanitized.replace("..", "-");
    let now_str = Local::now().format("%Y%m%d_%H%M%S_%3f").to_string();
    let filename = format!("lynterminal_preupdate_v{}_{}_{}.db", v_clean, now_str, rand_suffix);
    let target_path = backup_dir.join(&filename);
    let vault_path = vault_dir.join(&filename);

    DatabaseManager::vacuum_into_verified(conn, &target_path)?;
    DatabaseManager::mirror_snapshot(&target_path, &vault_path)
        .map_err(|e| format!("Failed verifying vault pre-update copy: {}", e))?;

    rotate_backups(&backup_dir, 10);
    rotate_backups(&vault_dir, 10);

    Ok(target_path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn create_database_backup(state: State<'_, Mutex<AppState>>) -> Result<String, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    create_database_backup_internal(&conn)
}

#[tauri::command]
pub async fn list_database_backups(state: State<'_, Mutex<AppState>>) -> Result<Vec<BackupInfo>, String> {
    {
        let app = state.lock().map_err(|e| e.to_string())?;
        let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
        ensure_app_unlocked(&conn)?;
    }
    tauri::async_runtime::spawn_blocking(|| {
        let (backup_dir, _) = get_backups_storage_dir();
        list_database_backups_from_dir(&backup_dir)
    })
    .await
    .map_err(|e| format!("Backup listing failed: {e}"))?
}

pub fn list_database_backups_from_dir(backup_dir: &std::path::Path) -> Result<Vec<BackupInfo>, String> {
    let mut result = Vec::new();
    if let Ok(entries) = std::fs::read_dir(backup_dir) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("db")
                && let Ok(meta) = path.metadata() {
                    let size_bytes = meta.len();
                    let created_at = meta.modified()
                        .map(|t| {
                            let dt: chrono::DateTime<Local> = t.into();
                            dt.format("%Y-%m-%dT%H:%M:%S").to_string()
                        })
                        .unwrap_or_else(|_| "Unknown".into());

                    let filename = path.file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();

                    result.push(BackupInfo {
                        filename,
                        filepath: path.to_string_lossy().to_string(),
                        size_bytes,
                        created_at,
                    });
                }
        }
    }

    result.sort_by(|a, b| b.filename.cmp(&a.filename));
    Ok(result)
}

#[tauri::command]
pub fn restore_database_backup(
    backup_path: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let requested = std::fs::canonicalize(&backup_path)
        .map_err(|_| "Selected backup file does not exist or cannot be accessed.".to_string())?;
    let (backup_dir, vault_dir) = get_backups_storage_dir_for_conn(&conn);
    let in_allowed_dir = [&backup_dir, &vault_dir].iter().any(|dir| {
        std::fs::canonicalize(dir)
            .map(|canon| requested.starts_with(canon))
            .unwrap_or(false)
    });
    if !in_allowed_dir {
        return Err("Backups can only be restored from the LynTerminal backups or vault folder.".into());
    }
    restore_database_backup_conn(&requested.to_string_lossy(), &mut conn)
}

struct RestoreStage(std::path::PathBuf);

impl Drop for RestoreStage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn verify_restore_foreign_keys(conn: &Connection) -> Result<(), String> {
    let mut stmt = conn.prepare("PRAGMA foreign_key_check").map_err(|e| e.to_string())?;
    let mut rows = stmt.query([]).map_err(|e| e.to_string())?;
    if let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let table: String = row.get(0).map_err(|e| e.to_string())?;
        return Err(format!("Backup foreign key check failed in table '{}'", table));
    }
    Ok(())
}

pub fn restore_database_backup_conn(
    backup_path: &str,
    conn: &mut Connection,
) -> Result<bool, String> {
    let source = std::path::Path::new(backup_path);
    let src_meta = std::fs::symlink_metadata(source)
        .map_err(|_| "Selected backup file does not exist or cannot be accessed".to_string())?;
    if src_meta.file_type().is_symlink() || !src_meta.is_file() {
        return Err("Backup path must be a regular .db file (symlinks and directories are rejected).".into());
    }
    if source.extension().and_then(|e| e.to_str()).map(|e| !e.eq_ignore_ascii_case("db")).unwrap_or(true) {
        return Err("Backup file must have a .db extension.".into());
    }

    // 1. Copy backup and any WAL/SHM sidecars into private staging first so
    // read-only media can be validated safely without modifying the original.
    let stage = RestoreStage(std::env::temp_dir().join(format!("lyn_restore_{}", Uuid::new_v4())));
    std::fs::create_dir_all(&stage.0).map_err(|e| e.to_string())?;
    let incoming_path = stage.0.join("incoming.db");
    std::fs::copy(source, &incoming_path)
        .map_err(|e| format!("Failed copying backup file to staging: {}", e))?;
    let mut has_wal_sidecar = false;
    for suffix in ["-wal", "-shm"] {
        let sidecar = std::path::PathBuf::from(format!("{}{}", source.display(), suffix));
        if sidecar.exists() {
            let side_meta = std::fs::symlink_metadata(&sidecar)
                .map_err(|e| format!("Failed inspecting backup {} sidecar: {}", suffix, e))?;
            if side_meta.file_type().is_symlink() || !side_meta.is_file() {
                return Err(format!("Backup {} sidecar must be a regular file.", suffix));
            }
            let dst_sidecar = std::path::PathBuf::from(format!("{}{}", incoming_path.display(), suffix));
            std::fs::copy(&sidecar, &dst_sidecar)
                .map_err(|e| format!("Failed copying backup {} file to staging: {}", suffix, e))?;
            if suffix == "-wal" {
                has_wal_sidecar = true;
            }
        }
    }

    // 2. Validate backup file integrity, core tables, and settings BEFORE creating safety snapshot or modifying live data
    let source_conn = if has_wal_sidecar {
        Connection::open(&incoming_path)
    } else {
        Connection::open_with_flags(&incoming_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
    }
    .map_err(|e| format!("Failed to open staged backup file: {}", e))?;
    source_conn
        .execute_batch("PRAGMA trusted_schema = OFF;")
        .map_err(|e| format!("Failed hardening staged backup connection: {}", e))?;
    DatabaseManager::verify_sqlite_quick_check(&source_conn)
        .map_err(|e| format!("Corrupted backup rejected before restore: {}", e))?;

    let tables = [
        "settings", "gst_settings", "parties", "gst_parties", "items", "gst_items",
        "invoices", "invoice_items", "gst_invoices", "gst_invoice_items", "payments",
        "bill_settlements", "deposits", "expenses", "stock_movements", "bank_accounts",
        "cash_bank_transfers", "business_loans", "loan_transactions", "recurring_bills", "recurring_bill_payments",
        "employees", "employee_attendance", "salary_payments", "estimates", "estimate_items",
        "purchase_returns", "purchase_return_items", "cash_closings", "purchase_orders",
        "schema_migrations", "audit_logs", "document_sequences",
        "supplier_credit_schedules", "inventory_cost_events", "notification_events", "operation_idempotency",
    ];
    let version: i32 = source_conn.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if version > crate::db::CURRENT_SCHEMA_VERSION {
        return Err("Backup was created by a newer version of LynTerminal".into());
    }

    let core_tables = ["settings", "invoices", "items", "parties"];
    let required_tables: &[&str] = if version == crate::db::CURRENT_SCHEMA_VERSION {
        &tables
    } else if version >= 184 {
        &tables[..tables.len() - 4]
    } else if version >= 182 {
        &tables[..tables.len() - 5]
    } else { &core_tables };
    for tbl in required_tables {
        let exists: bool = source_conn
            .query_row(
                "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                params![tbl],
                |r| r.get(0),
            )
            .map_err(|e| format!("Failed inspecting backup table '{}': {}", tbl, e))?;
        if !exists {
            return Err(format!("Invalid or corrupted backup: missing core table '{}'", tbl));
        }
    }

    let settings_rows: i64 = source_conn
        .query_row("SELECT COUNT(*) FROM settings WHERE id=1", [], |r| r.get(0))
        .map_err(|e| format!("Invalid backup settings table: {}", e))?;
    if settings_rows == 0 {
        return Err("Invalid backup: settings table is empty".into());
    }

    // Migrations may rebuild tables and rewrite data. Complete them on an isolated
    // snapshot, including WAL contents, before opening a live restore transaction.
    let stage_path = stage.0.join("staged.db");
    DatabaseManager::vacuum_into_verified(&source_conn, &stage_path)?;
    drop(source_conn);
    let restore_conn = Connection::open(&stage_path).map_err(|e| e.to_string())?;
    restore_conn
        .execute_batch("PRAGMA trusted_schema = OFF;")
        .map_err(|e| format!("Failed hardening restore staging connection: {}", e))?;
    DatabaseManager::init_schema_on_conn(&restore_conn, None)
        .map_err(|e| format!("Staged backup migration failed: {}", e))?;
    for table in tables {
        restore_conn.prepare(&format!("SELECT * FROM {} LIMIT 0", table))
            .map_err(|e| format!("Staged backup missing required table '{}': {}", table, e))?;
    }
    verify_restore_foreign_keys(&restore_conn)?;

    // Create safety backup of current live state before restore
    create_database_backup_internal(conn)
        .map_err(|e| format!("Could not create safety snapshot before restore: {}", e))?;

    conn.execute_batch("PRAGMA foreign_keys = OFF;")
        .map_err(|e| e.to_string())?;

    let restore_res: Result<(), String> = (|| {
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        tx.execute_batch(
            "DELETE FROM gst_invoice_items;
             DELETE FROM gst_invoices;
             DELETE FROM gst_items;
             DELETE FROM gst_parties;
             DELETE FROM gst_settings;
             DELETE FROM notification_events;
             DELETE FROM supplier_credit_schedules;
             DELETE FROM inventory_cost_events;
             DELETE FROM operation_idempotency;
             DELETE FROM bill_settlements;
             DELETE FROM deposits;
             DELETE FROM cash_bank_transfers;
             DELETE FROM loan_transactions;
             DELETE FROM invoice_items;
             DELETE FROM estimate_items;
             DELETE FROM purchase_return_items;
             DELETE FROM stock_movements;
             DELETE FROM employee_attendance;
             DELETE FROM salary_payments;
             DELETE FROM payments;
             DELETE FROM expenses;
             DELETE FROM recurring_bill_payments;
             DELETE FROM recurring_bills;
             DELETE FROM purchase_orders;
             DELETE FROM cash_closings;
             DELETE FROM estimates;
             DELETE FROM purchase_returns;
             DELETE FROM invoices;
             DELETE FROM items;
             DELETE FROM parties;
             DELETE FROM bank_accounts;
             DELETE FROM business_loans;
             DELETE FROM employees;
             DELETE FROM settings;
             DELETE FROM schema_migrations;
             DELETE FROM audit_logs;"
        )
        .map_err(|e| e.to_string())?;

        for table in tables {
            if table == "document_sequences" {
                let mut stmt = restore_conn.prepare("SELECT table_name,column_name,prefix,last_number FROM document_sequences").map_err(|e| e.to_string())?;
                let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))).map_err(|e| e.to_string())?;
                for row in rows {
                    let (table, column, prefix, number) = row.map_err(|e| e.to_string())?;
                    tx.execute("INSERT INTO document_sequences (table_name,column_name,prefix,last_number) VALUES (?1,?2,?3,?4)
                        ON CONFLICT(table_name,column_name,prefix) DO UPDATE SET last_number=MAX(document_sequences.last_number,excluded.last_number)",
                        params![table,column,prefix,number]).map_err(|e| e.to_string())?;
                }
                continue;
            }

            // Preserve insertion order for FIFO tie breaks, line order and cost replay.
            let sql = format!("SELECT * FROM {} ORDER BY rowid", table);
            let mut stmt = restore_conn.prepare(&sql).map_err(|e| format!("Backup read failed on {}: {}", table, e))?;
            let col_count = stmt.column_count();
            let col_names: Vec<String> = stmt.column_names().into_iter().map(|s| s.to_string()).collect();

            // Intersect columns supported by target schema and populate missing NOT NULL columns without defaults
            let mut target_cols = std::collections::HashSet::new();
            let mut col_meta: std::collections::HashMap<String, (String, bool, bool, bool)> = std::collections::HashMap::new();
            {
                let mut pragma_stmt = tx
                    .prepare(&format!("PRAGMA table_info({})", table))
                    .map_err(|e| e.to_string())?;
                if let Ok(rows) = pragma_stmt.query_map([], |r| {
                    let name: String = r.get(1)?;
                    let col_type: String = r.get::<_, String>(2).unwrap_or_default();
                    let notnull: i64 = r.get::<_, i64>(3).unwrap_or(0);
                    let has_default = r.get::<_, Option<String>>(4).unwrap_or(None).is_some();
                    let pk: i64 = r.get::<_, i64>(5).unwrap_or(0);
                    Ok((name, col_type, notnull != 0, has_default, pk != 0))
                }) {
                    for (name, col_type, notnull, has_default, is_pk) in rows.flatten() {
                        target_cols.insert(name.clone());
                        col_meta.insert(name, (col_type, notnull, has_default, is_pk));
                    }
                }
            }
            let valid_indices: Vec<(usize, String)> = col_names
                .into_iter()
                .enumerate()
                .filter(|(_, name)| target_cols.contains(name))
                .collect();
            if valid_indices.is_empty() {
                continue;
            }

            let present_names: std::collections::HashSet<&str> =
                valid_indices.iter().map(|(_, n)| n.as_str()).collect();
            let missing_required: Vec<(String, rusqlite::types::Value)> = col_meta
                .iter()
                .filter(|(name, (_, notnull, has_default, is_pk))| {
                    *notnull && !*has_default && !*is_pk && !present_names.contains(name.as_str())
                })
                .map(|(name, (col_type, _, _, _))| {
                    let upper = col_type.to_uppercase();
                    let def_val = if upper.contains("INT") {
                        rusqlite::types::Value::Integer(0)
                    } else if upper.contains("REAL") || upper.contains("FLOA") || upper.contains("DOUB") || upper.contains("NUM") {
                        rusqlite::types::Value::Real(0.0)
                    } else {
                        rusqlite::types::Value::Text(String::new())
                    };
                    (name.clone(), def_val)
                })
                .collect();

            let mut insert_cols: Vec<String> = valid_indices.iter().map(|(_, n)| n.clone()).collect();
            for (missing_name, _) in &missing_required {
                insert_cols.push(missing_name.clone());
            }
            let placeholders = vec!["?"; insert_cols.len()].join(", ");
            let insert_sql = format!(
                "INSERT INTO {} ({}) VALUES ({})",
                table,
                insert_cols.join(", "),
                placeholders
            );

            let mut insert_stmt = tx.prepare(&insert_sql).map_err(|e| format!("Target prepare failed on {}: {}", table, e))?;
            let mut rows = stmt.query([]).map_err(|e| format!("Backup query failed on {}: {}", table, e))?;
            while let Some(row) = rows.next().map_err(|e| format!("Backup row failed on {}: {}", table, e))? {
                let mut vals: Vec<rusqlite::types::Value> = Vec::with_capacity(insert_cols.len());
                for (i, col_name) in &valid_indices {
                    if *i < col_count {
                        let mut val: rusqlite::types::Value = row.get(*i).map_err(|e| e.to_string())?;
                        if matches!(val, rusqlite::types::Value::Null)
                            && let Some((col_type, true, _, false)) = col_meta.get(col_name) {
                                let upper = col_type.to_uppercase();
                                val = if upper.contains("INT") {
                                    rusqlite::types::Value::Integer(0)
                                } else if upper.contains("REAL") || upper.contains("FLOA") || upper.contains("DOUB") || upper.contains("NUM") {
                                    rusqlite::types::Value::Real(0.0)
                                } else {
                                    rusqlite::types::Value::Text(String::new())
                                };
                            }
                        vals.push(val);
                    }
                }
                for (_, def_val) in &missing_required {
                    vals.push(def_val.clone());
                }
                let params_ref: Vec<&dyn rusqlite::ToSql> = vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                insert_stmt
                    .execute(&params_ref[..])
                    .map_err(|e| format!("Failed restoring row into {}: {}", table, e))?;
            }
        }

        let sanitized_backup_name = std::path::Path::new(backup_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("backup.db");
        DatabaseManager::log_audit(
            &tx,
            "RESTORE",
            "DATABASE",
            sanitized_backup_name,
            "Restored database snapshot",
        )
        .map_err(|e| e.to_string())?;

        verify_restore_foreign_keys(&tx)?;
        tx.execute_batch(&format!("PRAGMA user_version = {};", crate::db::CURRENT_SCHEMA_VERSION)).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| format!("Failed committing database restore: {}", e))?;
        Ok(())
    })();

    let fk_res = conn.execute_batch("PRAGMA foreign_keys = ON;");
    restore_res?;
    fk_res.map_err(|e| e.to_string())?;

    Ok(true)
}

// ----------------------------------------------------------------------------
// QUICK PRODUCT CREATION IN POS
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn quick_create_product(
    payload: QuickProductPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<Item, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let id = Uuid::new_v4().to_string();
    let now = Local::now().to_rfc3339();

    let raw_prefix = payload.category.chars().filter(|c| c.is_ascii_alphanumeric()).take(3).collect::<String>().to_uppercase();
    let sku_prefix = format!("{}-", if raw_prefix.is_empty() { "GEN" } else { &raw_prefix });
    let next_sku_n = next_sequence_number(&conn, "items", "sku", &sku_prefix);
    let sku = format!("{}{:03}", sku_prefix, next_sku_n);
    let next_bc_n = next_sequence_number(&conn, "items", "barcode", "890").max(100);
    let barcode = payload
        .barcode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("890{:09}", next_bc_n));

    let purchase_price = payload.purchase_price.unwrap_or(0.0);
    let unit = if payload.unit.trim().is_empty() { "pcs".to_string() } else { payload.unit };

    conn.execute(
        "INSERT INTO items (id, name, sku, barcode, category, unit,
                            purchase_price, sale_price, stock_quantity,
                            min_stock_alert, godown, created_at,
                            size, brand, tax_rate)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            id,
            payload.name,
            sku,
            barcode,
            payload.category,
            unit,
            purchase_price,
            payload.sale_price,
            payload.stock_quantity,
            5.0,
            "Main Store",
            now,
            payload.size,
            payload.brand,
            payload.tax_rate,
        ],
    )
    .map_err(|e| e.to_string())?;

    if payload.stock_quantity > 0.0 {
        conn.execute(
            "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                          quantity_after, movement_type, reference_id,
                                          timestamp, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                Uuid::new_v4().to_string(),
                id,
                payload.name,
                payload.stock_quantity,
                payload.stock_quantity,
                "QUICK_ADD",
                sku,
                now,
                "Quick product added from POS counter",
            ],
        )
        .ok();
    }

    DatabaseManager::log_audit(
        &conn,
        "QUICK_ADD",
        "ITEM",
        &id,
        &format!("Quick product '{}' created from POS", payload.name),
    )
    .ok();

    Ok(Item {
        id,
        name: payload.name,
        sku,
        barcode,
        category: payload.category,
        unit,
        purchase_price,
        sale_price: payload.sale_price,
        stock_quantity: payload.stock_quantity,
        min_stock_alert: 5.0,
        godown: "Main Store".into(),
        created_at: now,
        size: payload.size,
        brand: payload.brand,
        tax_rate: payload.tax_rate,
    })
}

// ----------------------------------------------------------------------------
// INVOICE RETURN & VOID RESTOCK LOGIC
// ----------------------------------------------------------------------------

fn issue_sales_credit_note(
    conn: &Connection,
    source_id: &str,
    date: &str,
    timestamp: &str,
    reason: &str,
) -> Result<(String, String), String> {
    let id = Uuid::new_v4().to_string();
    let sequence = reserve_sequence_number(conn, "invoices", "invoice_number", "CN-")?;
    let number = format!("CN-{sequence:05}");
    conn.execute(
        "INSERT INTO invoices (id, invoice_number, invoice_type, party_id, party_name, invoice_date, due_date,
                               subtotal, discount_amount, tax_amount, total_amount, paid_amount,
                               status, payment_method, notes, created_at, reference, return_of_invoice_id,
                               tax_mode, tax_preset)
         SELECT ?1, ?2, 'RETURN', party_id, party_name, ?3, ?3, subtotal, discount_amount, tax_amount,
                total_amount, 0.0, 'PAID', 'Credit Note', ?4, ?5, invoice_number, id,
                tax_mode, tax_preset
         FROM invoices WHERE id = ?6",
        params![id, number, date, reason, timestamp, source_id],
    ).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO invoice_items (id, invoice_id, item_id, item_name, quantity, unit, unit_price, discount_percent, tax_rate, line_total, is_additional_charge, cost_price, cost_price_known, brand, size, source_invoice_item_id)
         SELECT ?1 || ':' || id, ?1, item_id, item_name, quantity, unit, unit_price, discount_percent, tax_rate, line_total, is_additional_charge, cost_price, cost_price_known, brand, size, id
         FROM invoice_items WHERE invoice_id = ?2 ORDER BY rowid",
        params![id, source_id],
    ).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO gst_invoices (invoice_id, place_of_supply, pos_state_code, pos_state_name, supplier_gstin, customer_gstin,
                                  is_interstate, is_reverse_charge, cgst_amount, sgst_amount, igst_amount, cess_amount, round_off, bill_reference_type)
         SELECT ?1, place_of_supply, pos_state_code, pos_state_name, supplier_gstin, customer_gstin,
                is_interstate, is_reverse_charge, cgst_amount, sgst_amount, igst_amount, cess_amount, round_off, 'Agst Ref'
         FROM gst_invoices WHERE invoice_id = ?2",
        params![id, source_id],
    ).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT INTO gst_invoice_items (id, invoice_id, item_id, hsn_code, quantity, unit, rate, discount_amount,
                                        taxable_amount, tax_rate, cgst_rate, cgst_amount, sgst_rate, sgst_amount,
                                        igst_rate, igst_amount, cess_rate, cess_amount, line_total, cost_price)
         SELECT ?1 || ':' || id, ?1, item_id, hsn_code, quantity, unit, rate, discount_amount,
                taxable_amount, tax_rate, cgst_rate, cgst_amount, sgst_rate, sgst_amount,
                igst_rate, igst_amount, cess_rate, cess_amount, line_total, cost_price
         FROM gst_invoice_items WHERE invoice_id = ?2 ORDER BY rowid",
        params![id, source_id],
    ).map_err(|e| e.to_string())?;
    Ok((id, number))
}

pub fn void_or_delete_invoice_internal(
    conn: &mut rusqlite::Connection,
    invoice_id: String,
    action: String, // "RETURN" | "CANCEL"
    reason: String,
) -> Result<bool, String> {
    if action != "RETURN" && action != "CANCEL" {
        return Err("Select a valid invoice action".into());
    }
    let now = Local::now().to_rfc3339();
    let today = Local::now().format("%Y-%m-%d").to_string();

    {
        let tx = conn.transaction().map_err(|e| e.to_string())?;

        let (invoice_number, invoice_type, party_id, party_name, total_amount, paid_amount, payment_method, inv_status, inv_bank_id): (
            String,
            String,
            Option<String>,
            String,
            f64,
            f64,
            String,
            String,
            String,
        ) = tx
            .query_row(
                "SELECT invoice_number, invoice_type, party_id, party_name, total_amount, paid_amount, payment_method, status, COALESCE(bank_account_id, '')
                 FROM invoices WHERE id = ?1",
                params![invoice_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)),
            )
            .map_err(|e| format!("Invoice not found: {}", e))?;
        let inv_bank_opt = if inv_bank_id.trim().is_empty() {
            None
        } else {
            Some(inv_bank_id.trim().to_string())
        };

        if inv_status == "RETURNED" || inv_status == "CANCELLED" {
            return Err(format!("Invoice #{} is already {}", invoice_number, inv_status));
        }
        if tx.query_row("SELECT EXISTS(SELECT 1 FROM invoices WHERE return_of_invoice_id=?1)",
            [&invoice_id], |r| r.get::<_,bool>(0)).map_err(|e| e.to_string())? {
            return Err("Invoice has credit notes. Return only the remaining quantities.".into());
        }
        if invoice_type == "RETURN" {
            return Err(format!("Credit/Return document #{} cannot be voided or returned again.", invoice_number));
        }

        let items: Vec<(Option<String>, String, f64)> = {
            let mut stmt = tx
                .prepare("SELECT item_id, item_name, quantity FROM invoice_items WHERE invoice_id = ?1")
                .map_err(|e| e.to_string())?;


            stmt.query_map(params![invoice_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .map_err(|e| e.to_string())?
                .collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
        };

        // 1. Reverse stock movements!
        let invoice_had_movements: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM stock_movements WHERE reference_id = ?1)",
                params![invoice_number],
                |r| r.get(0),
            )
            .unwrap_or(false);
        for (item_id_opt, item_name, qty) in &items {
            if let Some(it_id) = item_id_opt.as_ref() {
                if invoice_had_movements {
                    let line_moved: bool = tx
                        .query_row(
                            "SELECT EXISTS(SELECT 1 FROM stock_movements WHERE reference_id = ?1 AND item_id = ?2)",
                            params![invoice_number, it_id],
                            |r| r.get(0),
                        )
                        .unwrap_or(false);
                    if !line_moved { continue; }
                } else {
                    let is_service: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM gst_items WHERE item_id=?1 AND is_service=1) OR EXISTS(SELECT 1 FROM items WHERE id=?1 AND track_stock=0)",
                        [it_id], |r| r.get(0),
                    ).map_err(|e| e.to_string())?;
                    if is_service { continue; }
                }
                if invoice_type == "SALE" {
                    let (cur_stock, cur_cost, cur_sale): (f64, f64, f64) = tx
                        .query_row(
                            "SELECT stock_quantity, purchase_price, sale_price FROM items WHERE id = ?1",
                            params![it_id],
                            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                        )
                        .map_err(|e| e.to_string())?;
                    let (orig_cost, orig_known): (f64, i32) = tx
                        .query_row(
                            "SELECT COALESCE(cost_price, 0.0), COALESCE(cost_price_known, 0) FROM invoice_items WHERE invoice_id = ?1 AND item_id = ?2 ORDER BY rowid LIMIT 1",
                            params![invoice_id, it_id],
                            |r| Ok((r.get(0)?, r.get(1)?)),
                        )
                        .unwrap_or((cur_cost, 0));
                    let return_cost = if (orig_known == 1 || orig_cost > 0.0) && orig_cost.is_finite() && orig_cost >= 0.0 {
                        orig_cost
                    } else {
                        cur_cost
                    };
                    let new_stock = cur_stock + qty;
                    let cost_before_paise = to_paise(cur_cost);
                    let ret_val_paise = to_paise(*qty * return_cost);
                    let cost_after_paise = if cur_stock <= 0.0001 {
                        to_paise(return_cost)
                    } else {
                        ((cur_stock * cost_before_paise as f64 + ret_val_paise as f64) / new_stock).round() as i64
                    };
                    let new_cost = from_paise(cost_after_paise);

                    if action == "RETURN" {
                        tx.execute(
                            "UPDATE items SET stock_quantity = ?1, purchase_price = ?2 WHERE id = ?3",
                            params![new_stock, new_cost, it_id],
                        ).map_err(|e| e.to_string())?;
                    } else {
                        tx.execute(
                            "UPDATE items SET stock_quantity = ?1 WHERE id = ?2",
                            params![new_stock, it_id],
                        ).map_err(|e| e.to_string())?;
                    }

                    let current = new_stock;
                    let mov_type = if action == "RETURN" { "SALES_RETURN" } else { "CANCEL_RESTOCK" };
                    tx.execute(
                        "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                                      quantity_after, movement_type, reference_id,
                                                      timestamp, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            Uuid::new_v4().to_string(),
                            it_id,
                            item_name,
                            qty,
                            current,
                            mov_type,
                            invoice_number,
                            now,
                            format!("{}: Invoice #{} ({})", mov_type, invoice_number, reason),
                        ],
                    ).map_err(|e| e.to_string())?;
                    if action == "RETURN" {
                        tx.execute(
                            "INSERT INTO inventory_cost_events(id,item_id,invoice_id,revision,event_type,quantity_delta,stock_before,stock_after,
                                cost_before_paise,cost_after_paise,sale_before_paise,sale_after_paise,received_value_paise,created_at)
                             VALUES (?,?,?,1,'RETURN',?,?,?,?,?,?,?,?,?)",
                            params![
                                Uuid::new_v4().to_string(),
                                it_id,
                                invoice_id,
                                qty,
                                cur_stock,
                                new_stock,
                                cost_before_paise,
                                cost_after_paise,
                                to_paise(cur_sale),
                                to_paise(cur_sale),
                                ret_val_paise,
                                now
                            ],
                        ).map_err(|e| e.to_string())?;
                    }
                } else if invoice_type == "PURCHASE" || invoice_type == "RETURN" {
                    let current_stock: f64 = tx
                        .query_row("SELECT stock_quantity FROM items WHERE id = ?1", params![it_id], |r| r.get(0))
                        .map_err(|e| e.to_string())?;
                    if current_stock + 0.0001 < *qty {
                        return Err(format!(
                            "Insufficient stock to revert {} ({:.2} available, {:.2} required)",
                            item_name, current_stock, qty
                        ));
                    }

                    tx.execute(
                        "UPDATE items SET stock_quantity = stock_quantity - ?1 WHERE id = ?2",
                        params![qty, it_id],
                    ).map_err(|e| e.to_string())?;

                    let current: f64 = tx
                        .query_row("SELECT stock_quantity FROM items WHERE id = ?1", params![it_id], |r| r.get(0))
                        .unwrap_or(0.0);

                    let mov_type = if action == "RETURN" { "PURCHASE_RETURN" } else { "CANCEL_REVERT" };
                    tx.execute(
                        "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                                      quantity_after, movement_type, reference_id,
                                                      timestamp, notes)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            Uuid::new_v4().to_string(),
                            it_id,
                            item_name,
                            -qty,
                            current,
                            mov_type,
                            invoice_number,
                            now,
                            format!("{}: Invoice #{} ({})", mov_type, invoice_number, reason),
                        ],
                    ).map_err(|e| e.to_string())?;
                }
            }
        }

        // 2. Adjust customer/vendor ledger & payments/bank balances
        if action == "RETURN" {
            let credit_note = if invoice_type == "SALE" {
                Some(issue_sales_credit_note(&tx, &invoice_id, &today, &now, &reason)?)
            } else {
                None
            };
            let unpaid = total_amount - paid_amount;
            if let Some(p_id) = party_id.as_ref()
                && unpaid.abs() > 0.0001 {
                    if invoice_type == "SALE" {
                        tx.execute(
                            "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                            params![unpaid, p_id],
                        ).map_err(|e| e.to_string())?;
                    } else if invoice_type == "PURCHASE" {
                        tx.execute(
                            "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
                            params![unpaid, p_id],
                        ).map_err(|e| e.to_string())?;
                    }
                }

            if paid_amount > 0.0 {
                // Collect every payment chunk linked to this invoice (direct invoice payments + bill_settlements allocations)
                // so multi-tender refunds (e.g. partial Cash + partial UPI) reverse the exact channels & bank accounts.
                let mut refund_chunks: Vec<(f64, String, Option<String>, bool)> = Vec::new();
                {
                    let mut d_stmt = tx
                        .prepare(
                            "SELECT amount, payment_method, COALESCE(bank_account_id, '')
                             FROM payments WHERE invoice_id = ?1 ORDER BY rowid ASC",
                        )
                        .map_err(|e| e.to_string())?;
                    let d_rows = d_stmt
                        .query_map(params![invoice_id], |r| {
                            let amt: f64 = r.get(0)?;
                            let m: String = r.get(1)?;
                            let b: String = r.get(2)?;
                            Ok((amt, m, if b.is_empty() { None } else { Some(b) }, true))
                        })
                        .map_err(|e| e.to_string())?;
                    for row in d_rows.flatten() {
                        refund_chunks.push(row);
                    }
                }
                {
                    let mut s_stmt = tx
                        .prepare(
                            "SELECT bs.settled_amount, p.payment_method, COALESCE(p.bank_account_id, '')
                             FROM bill_settlements bs
                             JOIN payments p ON p.id = bs.payment_id
                             WHERE bs.invoice_id = ?1 AND (p.invoice_id IS NULL OR p.invoice_id != ?1)
                             ORDER BY bs.rowid ASC",
                        )
                        .map_err(|e| e.to_string())?;
                    let s_rows = s_stmt
                        .query_map(params![invoice_id], |r| {
                            let amt: f64 = r.get(0)?;
                            let m: String = r.get(1)?;
                            let b: String = r.get(2)?;
                            Ok((amt, m, if b.is_empty() { None } else { Some(b) }, true))
                        })
                        .map_err(|e| e.to_string())?;
                    for row in s_rows.flatten() {
                        refund_chunks.push(row);
                    }
                }

                let null_payment_settled: f64 = tx
                    .query_row(
                        "SELECT COALESCE(SUM(settled_amount), 0.0) FROM bill_settlements WHERE invoice_id = ?1 AND payment_id IS NULL",
                        params![invoice_id],
                        |r| r.get(0),
                    )
                    .unwrap_or(0.0);
                if null_payment_settled > 0.0001
                    && let Some(p_id) = party_id.as_ref()
                {
                    if invoice_type == "SALE" {
                        tx.execute(
                            "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                            params![null_payment_settled, p_id],
                        ).map_err(|e| e.to_string())?;
                    } else if invoice_type == "PURCHASE" || invoice_type == "RETURN" {
                        tx.execute(
                            "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
                            params![null_payment_settled, p_id],
                        ).map_err(|e| e.to_string())?;
                    }
                }

                let mut remaining_to_refund = (paid_amount - null_payment_settled).max(0.0);
                let mut actual_chunks: Vec<(f64, String, Option<String>, bool)> = Vec::new();
                for (amt, method, bid, from_payments) in refund_chunks {
                    if remaining_to_refund <= 0.005 {
                        break;
                    }
                    let take = amt.min(remaining_to_refund);
                    if take > 0.005 {
                        actual_chunks.push((take, method, bid, from_payments));
                        remaining_to_refund -= take;
                    }
                }
                if remaining_to_refund > 0.005 {
                    let upper_pm = payment_method.to_uppercase();
                    let is_pure_credit = (upper_pm.contains("CREDIT") && !upper_pm.contains("CREDIT CARD"))
                        || upper_pm.contains("UDHAAR")
                        || upper_pm.contains("UDHAR");
                    let fallback_method = if is_pure_credit { "CASH".into() } else { payment_method.clone() };
                    actual_chunks.push((remaining_to_refund, fallback_method, inv_bank_opt.clone(), false));
                }

                for (chunk_amt, refund_method, mut refund_bank_id, from_payments) in actual_chunks {
                    let (_, bank_part) = parse_payment_liquidity(&refund_method, chunk_amt);
                    if bank_part > 0.0 {
                        let bank_delta = if invoice_type == "PURCHASE" { bank_part } else { -bank_part };
                        let target_bank = if let Some(ref bid) = refund_bank_id {
                            bid.clone()
                        } else {
                            let primary_id = try_ensure_primary_bank_account(&tx)?;
                            refund_bank_id = Some(primary_id.clone());
                            primary_id
                        };
                        let updated = tx.execute(
                            "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
                            params![bank_delta, target_bank],
                        ).map_err(|e| e.to_string())?;
                        if updated != 1 {
                            return Err(format!("Bank account '{}' no longer exists; cannot reverse invoice refund.", target_bank));
                        }
                    }

                    // Persist the original walk-in tender before RETURNED removes it from the
                    // derived invoice liquidity. The refund then belongs to the return date.
                    if (credit_note.is_some() || invoice_type == "PURCHASE") && party_id.is_none() && !from_payments {
                        let orig_type = if invoice_type == "PURCHASE" { "OUT" } else { "IN" };
                        tx.execute(
                            "INSERT INTO payments (id, invoice_id, party_id, party_name, amount, payment_type,
                                                   payment_method, payment_date, reference, notes, bank_account_id)
                             SELECT ?1, id, NULL, party_name, ?2, ?3, ?4, invoice_date, invoice_number,
                                    'Original walk-in tender', ?5 FROM invoices WHERE id = ?6",
                            params![Uuid::new_v4().to_string(), chunk_amt, orig_type, refund_method,
                                    refund_bank_id.as_deref().unwrap_or(""), invoice_id],
                        ).map_err(|e| e.to_string())?;
                    }
                    if credit_note.is_some() || invoice_type == "PURCHASE" || party_id.is_some() || from_payments {
                        let refund_type = if invoice_type == "PURCHASE" { "IN" } else { "OUT" };
                        let (refund_id, refund_number) = credit_note.as_ref()
                            .map(|(id, number)| (id.as_str(), number.as_str()))
                            .unwrap_or((&invoice_id, &invoice_number));
                        tx.execute(
                            "INSERT INTO payments (id, invoice_id, party_id, party_name, amount,
                                                  payment_type, payment_method, payment_date, reference, notes, bank_account_id)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'Refund for Return', ?10)",
                            params![
                                Uuid::new_v4().to_string(),
                                refund_id,
                                party_id.as_deref(),
                                party_name,
                                chunk_amt,
                                refund_type,
                                refund_method,
                                today,
                                refund_number,
                                refund_bank_id.as_deref().unwrap_or(""),
                            ],
                        ).map_err(|e| e.to_string())?;
                    }
                }
            }

            if invoice_type == "PURCHASE" {
                let dn_id = Uuid::new_v4().to_string();
                let next_dn = reserve_sequence_number(&tx, "purchase_returns", "return_number", "DN-")?;
                let dn_number = format!("DN-{:05}", next_dn);
                let (source_gstin, source_cess, source_rcm): (String, f64, i32) = tx
                    .query_row(
                        "SELECT COALESCE(NULLIF(TRIM(customer_gstin), ''), ''), COALESCE(cess_amount, 0.0), COALESCE(is_reverse_charge, 0)
                         FROM gst_invoices WHERE invoice_id = ?1",
                        params![invoice_id],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                    )
                    .unwrap_or_else(|_| (String::new(), 0.0, 0));
                tx.execute(
                    "INSERT INTO purchase_returns (id, return_number, party_id, party_name, return_date, total_amount, reason, notes, created_at, return_of_invoice_id, source_gstin, cess_amount, is_reverse_charge)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                    params![
                        dn_id,
                        dn_number,
                        party_id.as_deref(),
                        party_name,
                        today,
                        total_amount,
                        reason,
                        format!("Return of Purchase [{}]", invoice_number),
                        now,
                        invoice_id,
                        source_gstin,
                        source_cess,
                        source_rcm,
                    ],
                ).map_err(|e| e.to_string())?;

                tx.execute(
                    "INSERT INTO purchase_return_items (id, return_id, item_id, item_name, quantity, unit, unit_price, line_total, tax_rate, tax_amount, cess_amount, tax_mode)
                     SELECT lower(hex(randomblob(16))), ?1, ii.item_id, ii.item_name, ii.quantity, ii.unit, ii.unit_price,
                            COALESCE(gii.line_total, ii.line_total),
                            ii.tax_rate,
                            COALESCE(gii.cgst_amount + gii.sgst_amount + gii.igst_amount,
                                     CASE
                                         WHEN ii.tax_rate > 0 AND UPPER(COALESCE(inv.tax_mode, 'EXCLUSIVE')) = 'INCLUSIVE'
                                             THEN ROUND(ii.line_total - (ii.line_total / (1.0 + ii.tax_rate / 100.0)), 2)
                                         WHEN ii.tax_rate > 0
                                             THEN ROUND(ii.line_total * ii.tax_rate / 100.0, 2)
                                         ELSE 0.0
                                     END),
                            COALESCE(gii.cess_amount, 0.0),
                            COALESCE(NULLIF(inv.tax_mode, ''), 'EXCLUSIVE')
                     FROM invoice_items ii
                     JOIN invoices inv ON inv.id = ii.invoice_id
                     LEFT JOIN gst_invoice_items gii ON gii.id = ii.id
                     WHERE ii.invoice_id = ?2",
                    params![dn_id, invoice_id],
                ).map_err(|e| e.to_string())?;
            }

            if credit_note.is_none() {
                tx.execute("DELETE FROM bill_settlements WHERE invoice_id = ?1", params![invoice_id])
                    .map_err(|e| e.to_string())?;
            }
            tx.execute(
                "UPDATE invoices SET status = 'RETURNED', paid_amount = 0.0, notes = notes || ?1 WHERE id = ?2",
                params![format!(" [RETURN: {}]", reason), invoice_id],
            ).map_err(|e| e.to_string())?;

            DatabaseManager::log_audit(
                &tx,
                "SALES_RETURN",
                "INVOICE",
                &invoice_id,
                &format!("Return for #{} - Restocked items. Reason: {}", invoice_number, reason),
            ).map_err(|e| e.to_string())?;
        } else {
            // CANCEL retains the fiscal record and its number after reversing balances.
            // First reverse unpaid portion on party ledger
            if let Some(p_id) = party_id.as_ref() {
                let unpaid = total_amount - paid_amount;
                if unpaid.abs() > 0.0001 {
                    if invoice_type == "SALE" {
                        tx.execute(
                            "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                            params![unpaid, p_id],
                        ).map_err(|e| e.to_string())?;
                    } else if invoice_type == "PURCHASE" || invoice_type == "RETURN" {
                        tx.execute(
                            "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
                            params![unpaid, p_id],
                        ).map_err(|e| e.to_string())?;
                    }
                }
            }

            // Preserve credit-note / debit-note settlements (payment_id IS NULL) before deleting bill_settlements
            let null_payment_settled: f64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(settled_amount), 0.0) FROM bill_settlements WHERE invoice_id = ?1 AND payment_id IS NULL",
                    params![invoice_id],
                    |r| r.get(0),
                )
                .unwrap_or(0.0);
            if null_payment_settled > 0.0001
                && let Some(p_id) = party_id.as_ref() {
                if invoice_type == "SALE" {
                    tx.execute(
                        "UPDATE parties SET current_balance = current_balance - ?1 WHERE id = ?2",
                        params![null_payment_settled, p_id],
                    ).map_err(|e| e.to_string())?;
                } else if invoice_type == "PURCHASE" || invoice_type == "RETURN" {
                    tx.execute(
                        "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
                        params![null_payment_settled, p_id],
                    ).map_err(|e| e.to_string())?;
                }
            }

            // Reverse any parent payments linked via bill_settlements (including settle_bill_by_bill)
            let settlements: Vec<(String, f64)> = {
                let mut stmt = tx
                    .prepare("SELECT payment_id, settled_amount FROM bill_settlements WHERE invoice_id = ?1 AND payment_id IS NOT NULL")
                    .map_err(|e| e.to_string())?;

                stmt
                    .query_map(params![invoice_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))
                    .map_err(|e| e.to_string())?
                    .collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
            };

            for (pay_id, settled_amt) in settlements {
                if let Ok((pay_amt, pay_inv_id, pay_type, pay_method, pay_bank_id)) = tx.query_row(
                    "SELECT amount, invoice_id, payment_type, payment_method, COALESCE(bank_account_id, '')
                     FROM payments WHERE id = ?1",
                    params![pay_id],
                    |r| Ok((
                        r.get::<_, f64>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    )),
                ) {
                    let other_allocs: i64 = tx
                        .query_row(
                            "SELECT COUNT(*) FROM bill_settlements WHERE payment_id = ?1 AND invoice_id != ?2",
                            params![pay_id, invoice_id],
                            |r| r.get(0),
                        )
                        .unwrap_or(0);
                    let is_multi_bill = other_allocs > 0 || pay_inv_id.as_deref() != Some(&invoice_id);

                    if is_multi_bill {
                        // Detach legacy direct invoice_id if this payment also backs other bills
                        if pay_inv_id.as_deref() == Some(&invoice_id) && other_allocs > 0 {
                            tx.execute(
                                "UPDATE payments SET invoice_id = NULL WHERE id = ?1",
                                params![pay_id],
                            ).map_err(|e| e.to_string())?;
                        }

                        let pay_paise = to_paise(pay_amt).max(0);
                        let settled_paise = to_paise(settled_amt).max(0);
                        let rev_paise = settled_paise.min(pay_paise);
                        let rem_paise = pay_paise - rev_paise;
                        let _rev_amt = from_paise(rev_paise);

                        let (orig_cash, orig_bank) = parse_payment_liquidity(&pay_method, pay_amt);
                        let orig_cash_p = to_paise(orig_cash).max(0);
                        let orig_bank_p = to_paise(orig_bank).max(0);
                        let (rev_cash_p, rev_bank_p) = if pay_paise > 0 && rev_paise < pay_paise {
                            let rc = ((orig_cash_p as i128 * rev_paise as i128) / pay_paise as i128) as i64;
                            let rb = (rev_paise - rc).min(orig_bank_p);
                            (rc.min(orig_cash_p), rb.max(0))
                        } else {
                            (orig_cash_p, orig_bank_p)
                        };
                        let rev_bank = from_paise(rev_bank_p);

                        if rev_bank > 0.0 {
                            let bank_delta = if pay_type == "IN" { -rev_bank } else { rev_bank };
                            let target_bank = if !pay_bank_id.is_empty() {
                                pay_bank_id.clone()
                            } else {
                                try_ensure_primary_bank_account(&tx)?
                            };
                            let updated = tx.execute(
                                "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
                                params![bank_delta, target_bank],
                            ).map_err(|e| e.to_string())?;
                            if updated != 1 {
                                return Err(format!("Bank account '{}' no longer exists; cannot reverse payment allocation.", target_bank));
                            }
                        }

                        if rem_paise <= 0 && other_allocs == 0 {
                            tx.execute("DELETE FROM payments WHERE id = ?1", params![pay_id]).map_err(|e| e.to_string())?;
                        } else {
                            let rem_cash = from_paise((orig_cash_p - rev_cash_p).max(0));
                            let rem_bank = from_paise((orig_bank_p - rev_bank_p).max(0));
                            let updated_method = if rem_cash > 0.0 && rem_bank > 0.0 {
                                format!("Split ({:.2} Cash + {:.2} Card/UPI)", rem_cash, rem_bank)
                            } else if rem_bank > 0.0 {
                                if pay_method.to_uppercase().contains("UPI") {
                                    "UPI".to_string()
                                } else {
                                    "BANK".to_string()
                                }
                            } else if rem_cash > 0.0 {
                                "CASH".to_string()
                            } else {
                                pay_method.clone()
                            };
                            tx.execute(
                                "UPDATE payments SET amount = ?1, payment_method = ?2 WHERE id = ?3",
                                params![from_paise(rem_paise), updated_method, pay_id],
                            ).map_err(|e| e.to_string())?;
                        }
                    }
                }
            }

            // Reverse bank impact for direct invoice payments (where payments.invoice_id = invoice_id)
            let direct_payments: Vec<(f64, String, String, String)> = {
                let mut stmt = tx
                    .prepare("SELECT amount, payment_type, payment_method, COALESCE(bank_account_id, '') FROM payments WHERE invoice_id = ?1")
                    .map_err(|e| e.to_string())?;

                stmt
                    .query_map(params![invoice_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                    .map_err(|e| e.to_string())?
                    .collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
            };
            let mut direct_sum = 0.0;
            for (amt, p_type, p_method, p_bank_id) in direct_payments {
                direct_sum += amt;
                let (_, bank_part) = parse_payment_liquidity(&p_method, amt);
                if bank_part > 0.0 {
                    let bank_delta = if p_type == "IN" { -bank_part } else { bank_part };
                    let target_bank = if !p_bank_id.is_empty() {
                        p_bank_id.clone()
                    } else {
                        ensure_primary_bank_account(&tx)
                    };
                    let updated = tx.execute(
                        "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
                        params![bank_delta, target_bank],
                    ).map_err(|e| e.to_string())?;
                    if updated != 1 {
                        return Err(format!("Bank account '{}' no longer exists; cannot reverse direct invoice payment.", target_bank));
                    }
                }
            }
            if party_id.is_none() {
                let walkin_front = (paid_amount - direct_sum).max(0.0);
                if walkin_front > 0.005 {
                    let (_, bank_part) = parse_payment_liquidity(&payment_method, walkin_front);
                    if bank_part > 0.0 {
                        let bank_delta = if invoice_type == "PURCHASE" { bank_part } else { -bank_part };
                        let target_bank = if let Some(ref bid) = inv_bank_opt {
                            bid.clone()
                        } else {
                            try_ensure_primary_bank_account(&tx)?
                        };
                        let updated = tx.execute(
                            "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
                            params![bank_delta, target_bank],
                        ).map_err(|e| e.to_string())?;
                        if updated != 1 {
                            return Err(format!("Bank account '{}' no longer exists; cannot reverse walk-in tender.", target_bank));
                        }
                    }
                }
            }

            let cancel_item_ids: Vec<String> = items.iter().filter_map(|(id, _, _)| id.clone()).collect();
            crate::ledger::reverse_and_replay_on_cancel(&tx, &invoice_id, &cancel_item_ids, &now)?;
            tx.execute("DELETE FROM inventory_cost_events WHERE invoice_id = ?1", params![invoice_id]).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM bill_settlements WHERE invoice_id = ?1", params![invoice_id]).map_err(|e| e.to_string())?;
            tx.execute("DELETE FROM payments WHERE invoice_id = ?1", params![invoice_id]).map_err(|e| e.to_string())?;
            tx.execute("UPDATE invoices SET status='CANCELLED', paid_amount=0, notes=notes || ?2 WHERE id=?1",
                params![invoice_id, format!(" [CANCEL: {}]", reason)])
                .map_err(|e| e.to_string())?;

            DatabaseManager::log_audit(
                &tx,
                "CANCEL",
                "INVOICE",
                &invoice_id,
                &format!("Cancelled invoice #{}. Reason: {}", invoice_number, reason),
            ).map_err(|e| e.to_string())?;
        }

        tx.commit().map_err(|e| e.to_string())?;
    }

    Ok(true)
}

#[tauri::command]
pub fn void_or_delete_invoice(
    invoice_id: String,
    action: String, // "RETURN" | "CANCEL"
    reason: String,
    app_handle: tauri::AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let res = void_or_delete_invoice_internal(&mut conn, invoice_id, action, reason)?;

    // Auto-backup triggered after vital inventory mutation
    run_post_mutation_auto_backup(&conn, Some(&app_handle), "Invoice reversal");

    Ok(res)
}

// ----------------------------------------------------------------------------
// 5 UNIQUE HIGH-IMPACT FEATURES
// ----------------------------------------------------------------------------

// Feature 1: Smart Low-Stock Purchase Order Generator
#[tauri::command]
pub fn generate_low_stock_po(
    state: State<'_, Mutex<AppState>>,
) -> Result<PurchaseOrder, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM items WHERE track_stock=1 AND stock_quantity <= min_stock_alert AND NOT EXISTS (SELECT 1 FROM gst_items g WHERE g.item_id=items.id AND g.is_service=1)",
        [],
        |r| r.get(0),
    ).unwrap_or(0);

    if count == 0 {
        return Err("All inventory items are healthy! No low stock replenishment needed.".into());
    }

    let po_id = Uuid::new_v4().to_string();
    let next_po_n = next_sequence_number(&conn, "purchase_orders", "po_number", "PO-");
    let po_num = format!("PO-{:04}", next_po_n);
    let now = Local::now().to_rfc3339();

    let total_cost: f64 = conn.query_row(
        "SELECT COALESCE(SUM(
            purchase_price * MAX(
                1.0,
                (CASE WHEN min_stock_alert * 2.0 > 10.0 THEN min_stock_alert * 2.0 ELSE 10.0 END) - stock_quantity
            )
         ), 0.0)
         FROM items WHERE track_stock=1 AND stock_quantity <= min_stock_alert AND NOT EXISTS (SELECT 1 FROM gst_items g WHERE g.item_id=items.id AND g.is_service=1)",
        [],
        |r| r.get(0),
    ).unwrap_or(0.0);

    conn.execute(
        "INSERT INTO purchase_orders (id, po_number, vendor_name, total_cost, status, items_count, created_at)
         VALUES (?1, ?2, 'Primary Supplier', ?3, 'DRAFT', ?4, ?5)",
        params![po_id, po_num, total_cost, count, now],
    ).map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        &conn,
        "CREATE",
        "PURCHASE_ORDER",
        &po_id,
        &format!("Generated replenishment PO #{} for {} low stock items (${:.2})", po_num, count, total_cost),
    ).ok();

    Ok(PurchaseOrder {
        id: po_id,
        po_number: po_num,
        vendor_name: "Primary Supplier".into(),
        total_cost,
        status: "DRAFT".into(),
        items_count: count,
        created_at: now,
    })
}

#[tauri::command]
pub fn list_purchase_orders(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<PurchaseOrder>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut stmt = conn.prepare(
        "SELECT id, po_number, vendor_name, total_cost, status, items_count, created_at
         FROM purchase_orders ORDER BY rowid DESC"
    ).map_err(|e| e.to_string())?;

    let rows = stmt.query_map([], |r| {
        Ok(PurchaseOrder {
            id: r.get(0)?,
            po_number: r.get(1)?,
            vendor_name: r.get(2)?,
            total_cost: r.get(3)?,
            status: r.get(4)?,
            items_count: r.get(5)?,
            created_at: r.get(6)?,
        })
    }).map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for row in rows.filter_map(Result::ok) {
        list.push(row);
    }
    Ok(list)
}

// Feature 4: Daily Shift Closing (Z-Report)
#[tauri::command]
pub fn record_cash_closing(
    closing: CashClosing,
    state: State<'_, Mutex<AppState>>,
) -> Result<CashClosing, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let closing = record_cash_closing_internal(&conn, closing)?;
    let _ = create_database_backup_internal(&conn);
    Ok(closing)
}

pub fn record_cash_closing_internal(conn: &Connection, mut closing: CashClosing) -> Result<CashClosing, String> {
    if !closing.actual_cash.is_finite() || closing.actual_cash < 0.0 {
        return Err("Counted cash must be zero or greater".into());
    }
    if conn.query_row("SELECT EXISTS(SELECT 1 FROM cash_closings WHERE shift_date = ?1)", params![closing.shift_date], |r| r.get::<_, bool>(0)).map_err(|e| e.to_string())? {
        return Err(format!("Shift cash closing already recorded for {}", closing.shift_date));
    }
    let shift = get_cash_shift_internal(conn, &closing.shift_date)?;
    closing.opening_cash = shift.opening_cash;
    closing.sales_cash = shift.net_cash;
    closing.expected_cash = shift.expected_cash;

    if closing.id.is_empty() {
        closing.id = Uuid::new_v4().to_string();
    }
    closing.closed_at = Local::now().to_rfc3339();
    closing.actual_cash = (closing.actual_cash * 100.0).round() / 100.0;
    closing.variance = ((closing.actual_cash - closing.expected_cash) * 100.0).round() / 100.0;

    conn.execute(
        "INSERT INTO cash_closings (id, shift_date, opening_cash, sales_cash, expected_cash, actual_cash, variance, notes, closed_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            closing.id,
            closing.shift_date,
            closing.opening_cash,
            closing.sales_cash,
            closing.expected_cash,
            closing.actual_cash,
            closing.variance,
            closing.notes,
            closing.closed_at,
        ],
    ).map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        conn,
        "CLOSE_SHIFT",
        "CASH_REGISTER",
        &closing.id,
        &format!("Z-Report shift closed. Variance: {:.2}", closing.variance),
    ).ok();

    Ok(closing)
}

#[tauri::command]
pub fn list_cash_closings(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<CashClosing>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut stmt = conn.prepare(
        "SELECT id, shift_date, opening_cash, sales_cash, expected_cash, actual_cash, variance, notes, closed_at
         FROM cash_closings ORDER BY rowid DESC LIMIT 30"
    ).map_err(|e| e.to_string())?;

    let rows = stmt.query_map([], |r| {
        Ok(CashClosing {
            id: r.get(0)?,
            shift_date: r.get(1)?,
            opening_cash: r.get(2)?,
            sales_cash: r.get(3)?,
            expected_cash: r.get(4)?,
            actual_cash: r.get(5)?,
            variance: r.get(6)?,
            notes: r.get(7)?,
            closed_at: r.get(8)?,
        })
    }).map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for row in rows.filter_map(Result::ok) {
        list.push(row);
    }
    Ok(list)
}

// Feature 5: Multi-Godown Stock Transfer
pub fn transfer_godown_stock_internal(
    conn: &mut Connection,
    payload: StockTransferPayload,
) -> Result<bool, String> {
    if payload.quantity <= 0.0 || !payload.quantity.is_finite() {
        return Err("Transfer quantity must be greater than zero.".into());
    }
    let to_godown = payload.to_godown.trim();
    if to_godown.is_empty() {
        return Err("Destination godown / warehouse is required.".into());
    }

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let now = Local::now().to_rfc3339();

    type TransferItemRow = (
        String, String, String, String, String, f64, f64, f64, f64, String, Option<String>, Option<String>, Option<f64>
    );
    let (item_name, sku, barcode, category, unit, purchase_price, sale_price, source_stock, min_stock_alert, from_godown, size, brand, tax_rate): TransferItemRow = tx.query_row(
        "SELECT name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, size, brand, tax_rate
         FROM items WHERE id = ?1",
        params![payload.item_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?)),
    ).map_err(|e| format!("Item not found: {}", e))?;

    if let Some(requested_from) = Some(payload.from_godown.trim()).filter(|s| !s.is_empty())
        && !from_godown.trim().eq_ignore_ascii_case(requested_from) {
            return Err(format!("Item is in '{}', not '{}'.", from_godown, requested_from));
        }
    if from_godown.trim().eq_ignore_ascii_case(to_godown) {
        return Err(format!("'{}' is already located in '{}'.", item_name, to_godown));
    }
    if source_stock < payload.quantity - 0.0001 {
        return Err(format!(
            "Insufficient stock in '{}': available {:.2} {}, requested {:.2} {}.",
            from_godown, source_stock, unit, payload.quantity, unit
        ));
    }

    let transfer_qty = payload.quantity.min(source_stock);

    // Check if matching product row already exists in destination godown
    let dest_match: Option<(String, f64, f64)> = tx
        .query_row(
            "SELECT id, stock_quantity, purchase_price FROM items
             WHERE LOWER(TRIM(godown)) = LOWER(TRIM(?1))
               AND id != ?2
               AND (
                   (TRIM(?3) != '' AND sku = ?3)
                   OR (TRIM(?4) != '' AND barcode = ?4)
                   OR (
                       TRIM(?3) = '' AND TRIM(?4) = ''
                       AND LOWER(TRIM(name)) = LOWER(TRIM(?5))
                       AND LOWER(TRIM(unit)) = LOWER(TRIM(?6))
                       AND COALESCE(LOWER(TRIM(size)), '') = LOWER(TRIM(?7))
                       AND COALESCE(LOWER(TRIM(brand)), '') = LOWER(TRIM(?8))
                   )
               )
             LIMIT 1",
            params![
                to_godown,
                payload.item_id,
                sku,
                barcode,
                item_name,
                unit,
                size.as_deref().unwrap_or(""),
                brand.as_deref().unwrap_or(""),
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok();

    let is_full_transfer = (source_stock - transfer_qty).abs() <= 0.0001;

    if is_full_transfer && dest_match.is_none() {
        // Moving entire SKU to destination godown when no matching destination SKU exists
        tx.execute(
            "UPDATE items SET godown = ?1 WHERE id = ?2",
            params![to_godown, payload.item_id],
        ).map_err(|e| e.to_string())?;

        tx.execute(
            "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                          quantity_after, movement_type, reference_id,
                                          timestamp, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, 'TRANSFER', 'GODOWN_TRANSFER', ?6, ?7)",
            params![
                Uuid::new_v4().to_string(),
                payload.item_id,
                item_name,
                transfer_qty,
                source_stock,
                now,
                format!("Moved all {:.2} {} from [{}] to [{}]: {}", transfer_qty, unit, from_godown, to_godown, payload.notes),
            ],
        ).ok();
    } else {
        // Partial transfer or merge into existing destination SKU
        let source_after = ((source_stock - transfer_qty).max(0.0) * 1000.0).round() / 1000.0;
        tx.execute(
            "UPDATE items SET stock_quantity = ?1 WHERE id = ?2",
            params![source_after, payload.item_id],
        ).map_err(|e| e.to_string())?;

        tx.execute(
            "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                          quantity_after, movement_type, reference_id,
                                          timestamp, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, 'TRANSFER_OUT', 'GODOWN_TRANSFER', ?6, ?7)",
            params![
                Uuid::new_v4().to_string(),
                payload.item_id,
                item_name,
                -transfer_qty,
                source_after,
                now,
                format!("Transferred {:.2} {} from [{}] to [{}]: {}", transfer_qty, unit, from_godown, to_godown, payload.notes),
            ],
        ).ok();

        if let Some((dest_id, dest_stock, dest_cost)) = dest_match {
            let dest_after = ((dest_stock + transfer_qty) * 1000.0).round() / 1000.0;
            let weighted_cost = if dest_after > 0.0001 {
                (((dest_stock.max(0.0) * dest_cost) + (transfer_qty * purchase_price)) / dest_after * 100.0).round() / 100.0
            } else {
                dest_cost
            };
            tx.execute(
                "UPDATE items SET stock_quantity = ?1, purchase_price = ?2 WHERE id = ?3",
                params![dest_after, weighted_cost, dest_id],
            ).map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                              quantity_after, movement_type, reference_id,
                                              timestamp, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'TRANSFER_IN', 'GODOWN_TRANSFER', ?6, ?7)",
                params![
                    Uuid::new_v4().to_string(),
                    dest_id,
                    item_name,
                    transfer_qty,
                    dest_after,
                    now,
                    format!("Received {:.2} {} from [{}]: {}", transfer_qty, unit, from_godown, payload.notes),
                ],
            ).ok();
        } else {
            let dest_id = Uuid::new_v4().to_string();
            let dest_date = Local::now().format("%Y-%m-%d").to_string();
            tx.execute(
                "INSERT INTO items (id, name, sku, barcode, category, unit,
                                    purchase_price, sale_price, stock_quantity,
                                    min_stock_alert, godown, created_at, size, brand, tax_rate)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    dest_id, item_name, sku, barcode, category, unit,
                    purchase_price, sale_price, transfer_qty, min_stock_alert, to_godown, dest_date, size, brand, tax_rate,
                ],
            ).map_err(|e| e.to_string())?;

            let src_gst_meta: Option<(String, String, i32, f64)> = match tx.query_row(
                "SELECT COALESCE(hsn_code, ''), COALESCE(description, ''), COALESCE(is_service, 0), COALESCE(cess_rate, 0.0)
                 FROM gst_items WHERE item_id = ?1",
                params![payload.item_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            ) {
                Ok(meta) => Some(meta),
                Err(rusqlite::Error::QueryReturnedNoRows) => None,
                Err(e) => return Err(e.to_string()),
            };
            if let Some((hsn, desc, is_service, cess)) = src_gst_meta {
                tx.execute(
                    "INSERT OR IGNORE INTO gst_items (item_id, hsn_code, description, is_service, cess_rate)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![dest_id, hsn, desc, is_service, cess],
                )
                .map_err(|e| e.to_string())?;
            }

            tx.execute(
                "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                              quantity_after, movement_type, reference_id,
                                              timestamp, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'TRANSFER_IN', 'GODOWN_TRANSFER', ?6, ?7)",
                params![
                    Uuid::new_v4().to_string(),
                    dest_id,
                    item_name,
                    transfer_qty,
                    transfer_qty,
                    now,
                    format!("Received {:.2} {} from [{}]: {}", transfer_qty, unit, from_godown, payload.notes),
                ],
            ).ok();
        }
    }

    DatabaseManager::log_audit(
        &tx,
        "TRANSFER",
        "INVENTORY",
        &payload.item_id,
        &format!("Transferred {:.2} {} of '{}' from {} to {}", transfer_qty, unit, item_name, from_godown, to_godown),
    ).ok();

    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
pub fn transfer_godown_stock(
    payload: StockTransferPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    transfer_godown_stock_internal(&mut conn, payload)
}

fn validate_quotation_or_debit_note_items(items: &[InvoiceItemPayload]) -> Result<(), String> {
    if items.is_empty() {
        return Err("Add at least one item.".into());
    }
    if items.iter().any(|item| {
        !item.quantity.is_finite()
            || item.quantity <= 0.0
            || !item.unit_price.is_finite()
            || item.unit_price < 0.0
            || !item.discount_percent.is_finite()
            || !(0.0..=100.0).contains(&item.discount_percent)
            || !item.tax_rate.is_finite()
            || item.tax_rate < 0.0
            || !item.line_total.is_finite()
            || item.line_total < 0.0
    }) {
        return Err("Enter a positive quantity, valid price and tax rate, and a discount between 0 and 100%.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn create_estimate(
    payload: EstimatePayload,
    discount_amount: Option<f64>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Estimate, String> {
    validate_quotation_or_debit_note_items(&payload.items)?;

    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;

    let estimate_id = Uuid::new_v4().to_string();
    let next_est_n = reserve_sequence_number(&tx, "estimates", "estimate_number", "EST-")?;
    let estimate_number = format!("EST-{:05}", next_est_n);
    let now = Local::now().to_rfc3339();

    let tax_mode: String = tx
        .query_row("SELECT tax_mode FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "EXCLUSIVE".into());
    let is_inclusive = tax_mode.eq_ignore_ascii_case("INCLUSIVE");

    let mut subtotal = 0.0;
    let mut tax_amount = 0.0;
    let mut computed_lines: Vec<(f64, f64, f64)> = Vec::with_capacity(payload.items.len());

    for item in &payload.items {
        let gross_before_disc = item.unit_price * item.quantity;
        let line_disc = gross_before_disc * (item.discount_percent / 100.0);
        let after_disc = gross_before_disc - line_disc;
        let (base, line_tax, line_tot) = if is_inclusive && item.tax_rate > 0.0 {
            let ex_base = after_disc / (1.0 + item.tax_rate / 100.0);
            let tax_part = after_disc - ex_base;
            (ex_base, tax_part, after_disc)
        } else {
            let tax_part = after_disc * (item.tax_rate / 100.0);
            (after_disc, tax_part, after_disc + tax_part)
        };
        subtotal += base;
        tax_amount += line_tax;
        computed_lines.push((base, line_tax, line_tot));
    }

    let gross_total = subtotal + tax_amount;
    let requested_disc = discount_amount.unwrap_or(0.0).max(0.0);
    let applied_disc = requested_disc.min(gross_total);
    if applied_disc > 0.005 && gross_total > 0.0 {
        let scale = ((gross_total - applied_disc) / gross_total).max(0.0);
        subtotal *= scale;
        tax_amount *= scale;
    }
    subtotal = (subtotal * 100.0).round() / 100.0;
    tax_amount = (tax_amount * 100.0).round() / 100.0;
    let total_amount = ((subtotal + tax_amount) * 100.0).round() / 100.0;

    // Validate party_id against parties table for foreign key integrity
    let valid_party_id: Option<String> = match payload.party_id.as_deref().map(str::trim) {
        Some(pid) if !pid.is_empty() => {
            let exists: bool = tx
                .query_row(
                    "SELECT 1 FROM parties WHERE id = ?1",
                    params![pid],
                    |_| Ok(true),
                )
                .unwrap_or(false);
            if exists {
                Some(pid.to_string())
            } else {
                None
            }
        }
        _ => None,
    };

    let estimate = Estimate {
        id: estimate_id.clone(),
        estimate_number: estimate_number.clone(),
        party_id: valid_party_id.clone(),
        party_name: payload.party_name.clone(),
        estimate_date: payload.estimate_date,
        expiry_date: payload.expiry_date,
        subtotal,
        tax_amount,
        total_amount,
        status: "DRAFT".into(),
        notes: payload.notes,
        created_at: now.clone(),
    };

    // Insert parent estimate record FIRST before child line items
    tx.execute(
        "INSERT INTO estimates (id, estimate_number, party_id, party_name, estimate_date,
                                expiry_date, subtotal, tax_amount, total_amount, status, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            estimate.id,
            estimate.estimate_number,
            estimate.party_id,
            estimate.party_name,
            estimate.estimate_date,
            estimate.expiry_date,
            estimate.subtotal,
            estimate.tax_amount,
            estimate.total_amount,
            estimate.status,
            estimate.notes,
            estimate.created_at,
        ],
    )
    .map_err(|e| e.to_string())?;

    // Now insert child line items referencing the parent estimate
    for (idx, item) in payload.items.iter().enumerate() {
        let (_, _, line_total) = computed_lines[idx];

        let valid_item_id: Option<String> = match item.item_id.as_deref().map(str::trim) {
            Some(it_id) if !it_id.is_empty() => {
                let exists: bool = tx
                    .query_row(
                        "SELECT 1 FROM items WHERE id = ?1",
                        params![it_id],
                        |_| Ok(true),
                    )
                    .unwrap_or(false);
                if exists {
                    Some(it_id.to_string())
                } else {
                    None
                }
            }
            _ => None,
        };

        let line_id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO estimate_items (id, estimate_id, item_id, item_name, quantity, unit,
                                         unit_price, discount_percent, tax_rate, line_total)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                line_id,
                estimate_id,
                valid_item_id,
                item.item_name,
                item.quantity,
                item.unit,
                item.unit_price,
                item.discount_percent,
                item.tax_rate,
                (line_total * 100.0).round() / 100.0,
            ],
        )
        .map_err(|e| e.to_string())?;
    }

    DatabaseManager::log_audit(
        &tx,
        "CREATE",
        "ESTIMATE",
        &estimate_id,
        &format!("Created quotation #{} for {}", estimate_number, payload.party_name),
    )
    .ok();

    tx.commit().map_err(|e| e.to_string())?;
    Ok(estimate)
}

#[tauri::command]
pub fn list_estimates(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<Estimate>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut stmt = conn
        .prepare(
            "SELECT id, estimate_number, party_id, party_name, estimate_date,
                    expiry_date, subtotal, tax_amount, total_amount, status, notes, created_at
             FROM estimates ORDER BY created_at DESC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok(Estimate {
                id: row.get(0)?,
                estimate_number: row.get(1)?,
                party_id: row.get(2)?,
                party_name: row.get(3)?,
                estimate_date: row.get(4)?,
                expiry_date: row.get(5)?,
                subtotal: row.get(6)?,
                tax_amount: row.get(7)?,
                total_amount: row.get(8)?,
                status: row.get(9)?,
                notes: row.get(10)?,
                created_at: row.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for r in rows.filter_map(Result::ok) {
        list.push(r);
    }
    Ok(list)
}

#[tauri::command]
pub fn get_estimate(
    estimate_id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<EstimateDetail, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let estimate = conn
        .query_row(
            "SELECT id, estimate_number, party_id, party_name, estimate_date,
                    expiry_date, subtotal, tax_amount, total_amount, status, notes, created_at
             FROM estimates WHERE id = ?1",
            params![estimate_id],
            |row| {
                Ok(Estimate {
                    id: row.get(0)?,
                    estimate_number: row.get(1)?,
                    party_id: row.get(2)?,
                    party_name: row.get(3)?,
                    estimate_date: row.get(4)?,
                    expiry_date: row.get(5)?,
                    subtotal: row.get(6)?,
                    tax_amount: row.get(7)?,
                    total_amount: row.get(8)?,
                    status: row.get(9)?,
                    notes: row.get(10)?,
                    created_at: row.get(11)?,
                })
            },
        )
        .map_err(|e| e.to_string())?;

    let mut stmt = conn
        .prepare(
            "SELECT id, estimate_id, item_id, item_name, quantity, unit,
                    unit_price, discount_percent, tax_rate, line_total
             FROM estimate_items WHERE estimate_id = ?1",
        )
        .map_err(|e| e.to_string())?;

    let items_rows = stmt
        .query_map(params![estimate_id], |row| {
            Ok(EstimateItem {
                id: row.get(0)?,
                estimate_id: row.get(1)?,
                item_id: row.get(2)?,
                item_name: row.get(3)?,
                quantity: row.get(4)?,
                unit: row.get(5)?,
                unit_price: row.get(6)?,
                discount_percent: row.get(7)?,
                tax_rate: row.get(8)?,
                line_total: row.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut items = Vec::new();
    for it in items_rows.filter_map(Result::ok) {
        items.push(it);
    }

    Ok(EstimateDetail { estimate, items })
}

pub fn convert_estimate_to_invoice_internal(
    conn: &mut rusqlite::Connection,
    estimate_id: String,
    payment_method: String,
) -> Result<Invoice, String> {
    convert_estimate_to_invoice_with_idempotency_internal(conn, estimate_id, payment_method, None)
}

pub fn convert_estimate_to_invoice_with_idempotency_internal(
    conn: &mut rusqlite::Connection,
    estimate_id: String,
    payment_method: String,
    idempotency_key: Option<&str>,
) -> Result<Invoice, String> {
    // Perform estimate read, stock checks, conversion, settlement and status transition in one atomic tx.
    let created_invoice = {
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        if let Some(existing_id) = lookup_idempotent_entity(&tx, idempotency_key, "CONVERT_ESTIMATE")? {
            return tx
                .query_row(
                    "SELECT id, invoice_number, invoice_type, party_id, party_name, invoice_date, due_date,
                            subtotal, discount_amount, tax_amount, total_amount, paid_amount, status,
                            payment_method, notes, created_at, reference, gross_discount_amount, discount_percent,
                            COALESCE(tax_mode, ''), COALESCE(tax_preset, '')
                     FROM invoices WHERE id = ?1",
                    params![existing_id],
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
                            reference: row.get::<_, Option<String>>(16).unwrap_or(None),
                            gross_discount_amount: row.get(17)?,
                            discount_percent: row.get(18)?,
                            tax_mode: row.get(19)?,
                            tax_preset: row.get(20)?,
                        })
                    },
                )
                .map_err(|e| format!("Failed loading existing converted invoice: {}", e));
        }

        let estimate: Estimate = tx
            .query_row(
                "SELECT id, estimate_number, party_id, party_name, estimate_date,
                        expiry_date, subtotal, tax_amount, total_amount, status, notes, created_at
                 FROM estimates WHERE id = ?1",
                params![estimate_id],
                |row| {
                    Ok(Estimate {
                        id: row.get(0)?,
                        estimate_number: row.get(1)?,
                        party_id: row.get(2)?,
                        party_name: row.get(3)?,
                        estimate_date: row.get(4)?,
                        expiry_date: row.get(5)?,
                        subtotal: row.get(6)?,
                        tax_amount: row.get(7)?,
                        total_amount: row.get(8)?,
                        status: row.get(9)?,
                        notes: row.get(10)?,
                        created_at: row.get(11)?,
                    })
                },
            )
            .map_err(|e| format!("Estimate not found: {}", e))?;

        let items: Vec<EstimateItem> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, estimate_id, item_id, item_name, quantity, unit,
                            unit_price, discount_percent, tax_rate, line_total
                     FROM estimate_items WHERE estimate_id = ?1",
                )
                .map_err(|e| e.to_string())?;

            let rows = stmt
                .query_map(params![estimate_id], |row| {
                    Ok(EstimateItem {
                        id: row.get(0)?,
                        estimate_id: row.get(1)?,
                        item_id: row.get(2)?,
                        item_name: row.get(3)?,
                        quantity: row.get(4)?,
                        unit: row.get(5)?,
                        unit_price: row.get(6)?,
                        discount_percent: row.get(7)?,
                        tax_rate: row.get(8)?,
                        line_total: row.get(9)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
        };

        if estimate.status.eq_ignore_ascii_case("CONVERTED") {
            return Err(format!("Quotation #{} has already been converted to an invoice.", estimate.estimate_number));
        }

        let inv_id = Uuid::new_v4().to_string();
        let prefix: String = tx
            .query_row("SELECT invoice_prefix FROM settings WHERE id = 1", [], |r| r.get(0))
            .unwrap_or_else(|_| "INV-".to_string());

        let next_num = reserve_sequence_number(&tx, "invoices", "invoice_number", &prefix)?;
        let invoice_number = format!("{}{:05}", prefix, next_num);
        let now = Local::now().to_rfc3339();
        let today = Local::now().format("%Y-%m-%d").to_string();

        let subtotal = estimate.subtotal;
        let tax_amount = estimate.tax_amount;
        let total_amount = estimate.total_amount;
        let original_lines_total: f64 = items.iter().map(|it| it.line_total).sum();
        if original_lines_total <= 0.0 || !original_lines_total.is_finite() {
            return Err("Quotation lines have no valid total".into());
        }
        let discount_scale = (total_amount / original_lines_total).clamp(0.0, 1.0);
        let mut allocated_remaining = total_amount;
        let allocated_line_totals: Vec<f64> = items.iter().enumerate().map(|(index, it)| {
            let allocated = if index + 1 == items.len() {
                allocated_remaining
            } else {
                ((it.line_total * discount_scale * 100.0).round() / 100.0).min(allocated_remaining.max(0.0))
            };
            allocated_remaining -= allocated;
            allocated
        }).collect();
        let upper_pm = payment_method.to_uppercase();
        let is_paid = !((upper_pm.contains("CREDIT") && !upper_pm.contains("CREDIT CARD"))
            || upper_pm.contains("UDHAAR")
            || upper_pm.contains("UDHAR"));
        if !is_paid && estimate.party_id.as_deref().map(str::trim).unwrap_or("").is_empty() {
            return Err("Select or link a customer before converting a quotation on credit.".into());
        }
        let paid_amount = if is_paid { total_amount } else { 0.0 };
        validate_explicit_payment_split(&payment_method, paid_amount)?;
        let status = if is_paid { "PAID" } else { "CREDIT" };

        let (inv_tax_mode, inv_tax_preset): (String, String) = tx
            .query_row(
                "SELECT COALESCE(tax_mode, 'EXCLUSIVE'), COALESCE(tax_preset, 'CUSTOM') FROM settings WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap_or_else(|_| ("EXCLUSIVE".into(), "CUSTOM".into()));

        let mut new_inv = Invoice {
            id: inv_id.clone(),
            invoice_number: invoice_number.clone(),
            invoice_type: "SALE".into(),
            party_id: estimate.party_id.clone(),
            party_name: estimate.party_name.clone(),
            invoice_date: today.clone(),
            due_date: today.clone(),
            subtotal,
            discount_amount: 0.0,
            gross_discount_amount: 0.0,
            discount_percent: 0.0,
            tax_amount,
            total_amount,
            paid_amount,
            status: status.into(),
            payment_method: payment_method.clone(),
            notes: format!("Converted from Quote #{}", estimate.estimate_number),
            created_at: now.clone(),
            reference: Some(format!("QUOTE:{}", estimate.estimate_number)),
            tax_mode: inv_tax_mode.clone(),
            tax_preset: inv_tax_preset.clone(),
        };

        let effective_bank_id: String = if is_paid && paid_amount > 0.0 {
            let (_, bank_part) = parse_payment_liquidity(&payment_method, paid_amount);
            if bank_part > 0.0 {
                try_ensure_primary_bank_account(&tx)?
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        tx.execute(
            "INSERT INTO invoices (id, invoice_number, invoice_type, party_id, party_name,
                                  invoice_date, due_date, subtotal, discount_amount,
                                  tax_amount, total_amount, paid_amount, status,
                                  payment_method, notes, created_at, reference, bank_account_id,
                                  tax_mode, tax_preset)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                new_inv.id,
                new_inv.invoice_number,
                new_inv.invoice_type,
                new_inv.party_id,
                new_inv.party_name,
                new_inv.invoice_date,
                new_inv.due_date,
                new_inv.subtotal,
                new_inv.discount_amount,
                new_inv.tax_amount,
                new_inv.total_amount,
                new_inv.paid_amount,
                new_inv.status,
                new_inv.payment_method,
                new_inv.notes,
                new_inv.created_at,
                new_inv.reference,
                effective_bank_id,
                inv_tax_mode,
                inv_tax_preset,
            ],
        )
        .map_err(|e| e.to_string())?;

        // Check if GST is active (INR currency AND gst_settings.is_enabled = 1) for GST metadata mirror
        let (currency_code, tax_mode): (String, String) = tx
            .query_row("SELECT currency_code, tax_mode FROM settings WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap_or_else(|_| ("USD".into(), "EXCLUSIVE".into()));
        let is_inclusive = tax_mode.eq_ignore_ascii_case("INCLUSIVE");

        let gst_meta: Option<(String, String, String)> = if currency_code.eq_ignore_ascii_case("INR") {
            tx.query_row(
                "SELECT gstin, state_code, state_name FROM gst_settings WHERE id = 1 AND is_enabled = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok()
        } else {
            None
        };

        let (cust_gstin, pos_code, pos_name, is_interstate) = if let Some((_, ref s_code, ref s_name)) = gst_meta {
            if let Some(ref pid) = estimate.party_id {
                tx.query_row(
                    "SELECT gstin, state_code, state_name FROM gst_parties WHERE party_id = ?1",
                    params![pid],
                    |r| {
                        let cg: String = r.get(0)?;
                        let pc: String = r.get(1)?;
                        let pn: String = r.get(2)?;
                        let inter = pc != *s_code;
                        Ok((cg, pc, pn, inter))
                    },
                )
                .unwrap_or_else(|_| ("".into(), s_code.clone(), s_name.clone(), false))
            } else {
                ("".into(), s_code.clone(), s_name.clone(), false)
            }
        } else {
            ("".into(), "27".into(), "Maharashtra".into(), false)
        };

        if let Some((ref sup_gstin, _, _)) = gst_meta {
            let (cgst_total, sgst_total, igst_total) = if is_interstate {
                (0.0, 0.0, tax_amount)
            } else {
                let half = (tax_amount / 2.0 * 100.0).round() / 100.0;
                (half, ((tax_amount - half) * 100.0).round() / 100.0, 0.0)
            };
            let pos_str = format!("{}-{}", pos_code, pos_name);
            tx.execute(
                "INSERT INTO gst_invoices (
                    invoice_id, place_of_supply, pos_state_code, pos_state_name,
                    supplier_gstin, customer_gstin, is_interstate, is_reverse_charge,
                    cgst_amount, sgst_amount, igst_amount, cess_amount, round_off, bill_reference_type
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, 0.0, 0.0, 'New Ref')",
                params![
                    inv_id,
                    pos_str,
                    pos_code,
                    pos_name,
                    sup_gstin,
                    cust_gstin,
                    if is_interstate { 1 } else { 0 },
                    cgst_total,
                    sgst_total,
                    igst_total,
                ],
            )
            .map_err(|e| e.to_string())?;
        }

        // Deduct items from stock & create invoice_items (+ gst_invoice_items if GST active)
        let mut sum_cgst = 0.0_f64;
        let mut sum_sgst = 0.0_f64;
        let mut sum_igst = 0.0_f64;
        for (line_index, item) in items.iter().enumerate() {
            let line_id = Uuid::new_v4().to_string();
            if !item.quantity.is_finite() || item.quantity <= 0.0 {
                return Err(format!("Invalid quotation quantity for {}", item.item_name));
            }
            let cost_price: f64 = if let Some(ref it_id) = item.item_id {
                let (cost, stock, is_service): (f64, f64, bool) = tx.query_row(
                    "SELECT purchase_price, stock_quantity, NOT track_stock OR EXISTS(SELECT 1 FROM gst_items WHERE item_id = items.id AND is_service = 1) FROM items WHERE id = ?1", params![it_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map_err(|_| format!("Item {} not found", it_id))?;
                if !is_service && stock + 0.0001 < item.quantity { return Err(format!("Insufficient stock for {}", item.item_name)); }
                cost
            } else { 0.0 };
            let gross_line_total = allocated_line_totals[line_index];
            let taxable = if item.tax_rate > 0.0 {
                (gross_line_total / (1.0 + item.tax_rate / 100.0) * 100.0).round() / 100.0
            } else {
                (gross_line_total * 100.0).round() / 100.0
            };
            let line_tax = ((gross_line_total - taxable) * 100.0).round() / 100.0;
            let inv_line_total = if is_inclusive { gross_line_total } else { taxable };
            let line_scale = if item.line_total > 0.0 { gross_line_total / item.line_total } else { 1.0 };
            let discount_percent = (100.0 * (1.0 - (1.0 - item.discount_percent / 100.0) * line_scale)).clamp(0.0, 100.0);
            tx.execute(
                "INSERT INTO invoice_items (id, invoice_id, item_id, item_name, quantity, unit,
                                           unit_price, discount_percent, tax_rate, line_total, cost_price, cost_price_known, brand, size)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 1,
                         (SELECT brand FROM items WHERE id = ?3), (SELECT size FROM items WHERE id = ?3))",
                params![
                    line_id,
                    inv_id,
                    item.item_id,
                    item.item_name,
                    item.quantity,
                    item.unit,
                    item.unit_price,
                    discount_percent,
                    item.tax_rate,
                    inv_line_total,
                    cost_price,
                ],
            )
            .map_err(|e| e.to_string())?;

            if gst_meta.is_some() {
                let base_before_disc = if is_inclusive && item.tax_rate > 0.0 {
                    (item.unit_price * item.quantity) / (1.0 + item.tax_rate / 100.0)
                } else {
                    item.unit_price * item.quantity
                };
                let line_disc = (base_before_disc - taxable).max(0.0);
                let hsn: String = if let Some(ref it_id) = item.item_id {
                    tx.query_row("SELECT COALESCE(hsn_code, '') FROM gst_items WHERE item_id = ?1", params![it_id], |r| r.get(0))
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                let (cg_r, sg_r, ig_r, cg_a, sg_a, ig_a) = if is_interstate {
                    (0.0, 0.0, item.tax_rate, 0.0, 0.0, line_tax)
                } else {
                    let half = (line_tax / 2.0 * 100.0).round() / 100.0;
                    (item.tax_rate / 2.0, item.tax_rate / 2.0, 0.0, half, ((line_tax - half) * 100.0).round() / 100.0, 0.0)
                };
                sum_cgst += cg_a;
                sum_sgst += sg_a;
                sum_igst += ig_a;
                tx.execute(
                    "INSERT INTO gst_invoice_items (
                        id, invoice_id, item_id, hsn_code, quantity, unit, rate,
                        discount_amount, taxable_amount, tax_rate,
                        cgst_rate, cgst_amount, sgst_rate, sgst_amount, igst_rate, igst_amount,
                        cess_rate, cess_amount, line_total, cost_price
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, 0.0, 0.0, ?17, ?18)",
                    params![
                        line_id,
                        inv_id,
                        item.item_id,
                        hsn,
                        item.quantity,
                        item.unit,
                        item.unit_price,
                        line_disc,
                        taxable,
                        item.tax_rate,
                        cg_r,
                        cg_a,
                        sg_r,
                        sg_a,
                        ig_r,
                        ig_a,
                        gross_line_total,
                        cost_price,
                    ],
                )
                .map_err(|e| e.to_string())?;
            }

            if let Some(ref it_id) = item.item_id {
                let is_service: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM gst_items WHERE item_id = ?1 AND is_service = 1) OR EXISTS(SELECT 1 FROM items WHERE id=?1 AND track_stock=0)",
                    params![it_id], |r| r.get(0)).map_err(|e| e.to_string())?;
                if is_service { continue; }
                let updated_stock = tx.execute(
                    "UPDATE items SET stock_quantity = stock_quantity - ?1 WHERE id = ?2 AND stock_quantity + 0.0001 >= ?1",
                    params![item.quantity, it_id],
                )
                .map_err(|e| e.to_string())?;
                if updated_stock != 1 {
                    return Err(format!("Insufficient stock for {}", item.item_name));
                }

                let current_stock: f64 = tx
                    .query_row("SELECT stock_quantity FROM items WHERE id = ?1", params![it_id], |r| r.get(0))
                    .map_err(|e| e.to_string())?;

                tx.execute(
                    "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                                  quantity_after, movement_type, reference_id,
                                                  timestamp, notes)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        Uuid::new_v4().to_string(),
                        it_id,
                        item.item_name,
                        -item.quantity,
                        current_stock,
                        "SALE",
                        invoice_number,
                        now,
                        format!("Converted from Quote #{}", estimate.estimate_number),
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
        }

        if gst_meta.is_some() {
            let h_cgst = (sum_cgst * 100.0).round() / 100.0;
            let h_sgst = (sum_sgst * 100.0).round() / 100.0;
            let h_igst = (sum_igst * 100.0).round() / 100.0;
            let h_tax = ((h_cgst + h_sgst + h_igst) * 100.0).round() / 100.0;
            let h_sub = ((total_amount - h_tax) * 100.0).round() / 100.0;
            tx.execute(
                "UPDATE gst_invoices SET cgst_amount = ?1, sgst_amount = ?2, igst_amount = ?3 WHERE invoice_id = ?4",
                params![h_cgst, h_sgst, h_igst, inv_id],
            )
            .map_err(|e| e.to_string())?;
            tx.execute(
                "UPDATE invoices SET subtotal = ?1, tax_amount = ?2 WHERE id = ?3",
                params![h_sub, h_tax, inv_id],
            )
            .map_err(|e| e.to_string())?;
            new_inv.subtotal = h_sub;
            new_inv.tax_amount = h_tax;
        }

        // Record payment & liquidity when paid, OR customer balance when on credit
        if is_paid && paid_amount > 0.0 {
            if let Some(ref pid) = estimate.party_id {
                let pay_id = Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO payments (id, invoice_id, party_id, party_name,
                                           amount, payment_type, payment_method,
                                           payment_date, reference, notes, bank_account_id)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'IN', ?6, ?7, ?8, ?9, ?10)",
                    params![
                        pay_id,
                        inv_id,
                        pid,
                        estimate.party_name,
                        paid_amount,
                        payment_method,
                        today,
                        invoice_number,
                        format!("Payment on Quote #{} conversion", estimate.estimate_number),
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
                        pay_id,
                        inv_id,
                        pid,
                        paid_amount,
                        today,
                        format!("Settled on Quote #{} conversion", estimate.estimate_number),
                    ],
                )
                .map_err(|e| e.to_string())?;
            }
            let (_, bank_part) = parse_payment_liquidity(&payment_method, paid_amount);
            if bank_part > 0.0 {
                let updated_bank = if !effective_bank_id.is_empty() {
                    tx.execute(
                        "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
                        params![bank_part, effective_bank_id],
                    )
                    .map_err(|e| e.to_string())?
                } else {
                    tx.execute(
                        "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE is_primary = 1",
                        params![bank_part],
                    )
                    .map_err(|e| e.to_string())?
                };
                if updated_bank != 1 {
                    return Err("Selected bank account could not be updated.".into());
                }
            }
        } else if !is_paid
            && let Some(ref pid) = estimate.party_id {
                let updated_party = tx.execute(
                    "UPDATE parties SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
                    params![total_amount, pid],
                )
                .map_err(|e| e.to_string())?;
                if updated_party != 1 {
                    return Err("Customer balance could not be updated.".into());
                }
            }

        // Capture cost events so later backdated edits/cancellations replay cleanly.
        crate::ledger::capture(&tx, &inv_id)?;

        // Mark estimate as CONVERTED atomically (prevents concurrent double-conversion).
        let updated_est = tx.execute(
            "UPDATE estimates SET status = 'CONVERTED' WHERE id = ?1 AND status != 'CONVERTED'",
            params![estimate_id],
        )
        .map_err(|e| e.to_string())?;
        if updated_est != 1 {
            return Err("Quotation has already been converted or could not be updated.".into());
        }

        DatabaseManager::log_audit(
            &tx,
            "CONVERT",
            "ESTIMATE",
            &estimate_id,
            &format!("Converted Quote #{} to Invoice #{}", estimate.estimate_number, invoice_number),
        )
        .ok();
        record_idempotent_entity(&tx, idempotency_key, "CONVERT_ESTIMATE", &inv_id, &now)?;

        tx.commit().map_err(|e| e.to_string())?;

        new_inv
    };

    Ok(created_invoice)
}

#[tauri::command]
pub fn convert_estimate_to_invoice(
    estimate_id: String,
    payment_method: String,
    idempotency_key: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Invoice, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    if app.db.check_trial_expired()? {
        return Err("7-Day Free Trial has expired. Please acquire and activate a perpetual commercial license to issue new sales and invoices.".into());
    }
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let created_invoice = convert_estimate_to_invoice_with_idempotency_internal(
        &mut conn,
        estimate_id,
        payment_method,
        idempotency_key.as_deref(),
    )?;
    let _ = create_database_backup_internal(&conn);
    Ok(created_invoice)
}

// ----------------------------------------------------------------------------
// FEATURE 4: CUSTOMER CREDIT AGING ANALYSIS
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn get_customer_aging_analysis(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<CustomerAging>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut stmt = conn
        .prepare(
            "SELECT id, name, phone, email, current_balance
             FROM parties WHERE party_type = 'CUSTOMER' AND current_balance > 0
             ORDER BY current_balance DESC",
        )
        .map_err(|e| e.to_string())?;

    let today = Local::now().date_naive();

    let customer_rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, f64>(4)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut aging_list = Vec::new();

    for cust in customer_rows.filter_map(Result::ok) {
        let (party_id, party_name, phone, email, current_balance) = cust;

        let mut inv_stmt = conn
            .prepare(
                "SELECT i.invoice_date, i.due_date, i.total_amount, i.paid_amount, COALESCE(gp.credit_period_days, 30)
                 FROM invoices i
                 LEFT JOIN gst_parties gp ON gp.party_id = i.party_id
                 WHERE i.party_id = ?1 AND i.invoice_type = 'SALE' AND i.status NOT IN ('PAID', 'RETURNED', 'CANCELLED')",
            )
            .map_err(|e| e.to_string())?;

        let unpaid_invoices = inv_stmt
            .query_map(params![party_id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, f64>(2)?,
                    row.get::<_, f64>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })
            .map_err(|e| e.to_string())?;

        let mut current_30 = 0.0;
        let mut days_60 = 0.0;
        let mut days_90 = 0.0;
        let mut over_90 = 0.0;
        let mut overdue_count = 0;

        for inv in unpaid_invoices.filter_map(Result::ok) {
            let (date_str, due_date_str, total, paid, credit_period_days) = inv;
            let due_val = total - paid;
            if due_val <= 0.0 {
                continue;
            }

            let due_slice = due_date_str.trim().get(..10).unwrap_or(due_date_str.trim());
            let date_slice = date_str.trim().get(..10).unwrap_or(date_str.trim());
            let effective_due = chrono::NaiveDate::parse_from_str(due_slice, "%Y-%m-%d")
                .ok()
                .or_else(|| {
                    chrono::NaiveDate::parse_from_str(date_slice, "%Y-%m-%d")
                        .ok()
                        .map(|d| d + chrono::Duration::days(credit_period_days.max(0)))
                });
            let days_past_due = effective_due
                .map(|due| (today - due).num_days())
                .unwrap_or(0);

            if days_past_due <= 0 {
                current_30 += due_val;
            } else if days_past_due <= 30 {
                current_30 += due_val;
                overdue_count += 1;
            } else if days_past_due <= 60 {
                days_60 += due_val;
                overdue_count += 1;
            } else if days_past_due <= 90 {
                days_90 += due_val;
                overdue_count += 1;
            } else {
                over_90 += due_val;
                overdue_count += 1;
            }
        }

        // Add any unbilled opening/account residual so bucket totals reconcile to current_balance
        let open_sum = current_30 + days_60 + days_90 + over_90;
        let residual = ((current_balance - open_sum) * 100.0).round() / 100.0;
        if residual > 0.005 {
            current_30 = ((current_30 + residual) * 100.0).round() / 100.0;
        } else if open_sum == 0.0 {
            current_30 = current_balance;
        }

        aging_list.push(CustomerAging {
            party_id,
            party_name,
            phone,
            email,
            current_30,
            days_60,
            days_90,
            over_90,
            total_due: current_balance,
            overdue_invoices_count: overdue_count,
        });
    }

    Ok(aging_list)
}

// ----------------------------------------------------------------------------
// FEATURE 14: PURCHASE RETURNS & DEBIT NOTES
// ----------------------------------------------------------------------------

pub fn create_purchase_return_internal(
    conn: &mut rusqlite::Connection,
    payload: PurchaseReturnPayload,
) -> Result<PurchaseReturn, String> {
    create_purchase_return_with_idempotency_internal(conn, payload, None)
}

pub fn create_purchase_return_with_idempotency_internal(
    conn: &mut rusqlite::Connection,
    payload: PurchaseReturnPayload,
    idempotency_key: Option<&str>,
) -> Result<PurchaseReturn, String> {
    validate_quotation_or_debit_note_items(&payload.items)?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if let Some(existing_id) = lookup_idempotent_entity(&tx, idempotency_key, "PURCHASE_RETURN")? {
        return tx
            .query_row(
                "SELECT id, return_number, party_id, party_name, return_date, total_amount, reason, notes, created_at
                 FROM purchase_returns WHERE id = ?1",
                params![existing_id],
                |row| {
                    Ok(PurchaseReturn {
                        id: row.get(0)?,
                        return_number: row.get(1)?,
                        party_id: row.get(2)?,
                        party_name: row.get(3)?,
                        return_date: row.get(4)?,
                        total_amount: row.get(5)?,
                        reason: row.get(6)?,
                        notes: row.get(7)?,
                        created_at: row.get(8)?,
                    })
                },
            )
            .map_err(|e| format!("Failed loading existing purchase return: {}", e));
    }

    let return_id = Uuid::new_v4().to_string();
    let next_dn = reserve_sequence_number(&tx, "purchase_returns", "return_number", "DN-")?;
    let return_number = format!("DN-{:05}", next_dn);
    let now = Local::now().to_rfc3339();

    // Validate party_id against parties table (reject unknown party IDs explicitly)
    let valid_party_id: Option<String> = match payload.party_id.as_deref().map(str::trim) {
        Some(pid) if !pid.is_empty() => {
            let exists: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM parties WHERE id = ?1)",
                    params![pid],
                    |r| r.get(0),
                )
                .map_err(|e| e.to_string())?;
            if exists {
                Some(pid.to_string())
            } else {
                return Err("Selected party does not exist".into());
            }
        }
        _ => None,
    };

    let source_invoice_id = payload
        .return_of_invoice_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    // Verify source invoice (when linked) is a non-cancelled PURCHASE belonging to valid_party_id,
    // and derive tax_mode from the source purchase; for unlinked manual returns fall back to settings.tax_mode.
    let mut tax_mode: String = tx
        .query_row("SELECT COALESCE(NULLIF(TRIM(tax_mode), ''), 'EXCLUSIVE') FROM settings WHERE id = 1", [], |r| r.get(0))
        .unwrap_or_else(|_| "EXCLUSIVE".to_string());
    let mut resolved_source_gstin = payload
        .source_gstin
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_default();
    let mut resolved_rcm = payload.is_reverse_charge;
    if let Some(ref src_id) = source_invoice_id {
        let (src_type, src_status, src_party, src_tax_mode): (String, String, Option<String>, String) = tx
            .query_row(
                "SELECT invoice_type, status, party_id, COALESCE(NULLIF(TRIM(tax_mode), ''), 'EXCLUSIVE')
                 FROM invoices WHERE id = ?1",
                params![src_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(|_| "Source purchase invoice does not exist.".to_string())?;
        if src_type != "PURCHASE" {
            return Err("Source invoice must be a PURCHASE bill.".into());
        }
        if src_status == "CANCELLED" {
            return Err("Cannot create a purchase return against a cancelled purchase bill.".into());
        }
        if src_party != valid_party_id {
            return Err("Source purchase invoice does not belong to the selected supplier.".into());
        }
        tax_mode = src_tax_mode;

        if let Ok((g_gstin, g_rcm)) = tx.query_row(
            "SELECT COALESCE(TRIM(customer_gstin), ''), COALESCE(is_reverse_charge, 0) FROM gst_invoices WHERE invoice_id = ?1",
            params![src_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i32>(1)? == 1)),
        ) {
            if resolved_source_gstin.is_empty() && !g_gstin.is_empty() {
                resolved_source_gstin = g_gstin;
            }
            if g_rcm {
                resolved_rcm = true;
            }
        }
    }
    let is_inclusive = tax_mode.eq_ignore_ascii_case("INCLUSIVE");

    // Aggregate duplicate item_id quantities before enforcing cumulative returnable qty on source invoice.
    if let Some(ref src_id) = source_invoice_id {
        let mut req_by_item: std::collections::BTreeMap<String, (f64, String)> =
            std::collections::BTreeMap::new();
        for it in &payload.items {
            if let Some(ref item_id) = it.item_id {
                let entry = req_by_item
                    .entry(item_id.clone())
                    .or_insert_with(|| (0.0, it.item_name.clone()));
                entry.0 += it.quantity;
            }
        }
        for (item_id, (total_req_qty, item_name)) in req_by_item {
            let purchased_qty: f64 = tx
                .query_row(
                    "SELECT COALESCE(SUM(quantity), 0.0) FROM invoice_items WHERE invoice_id = ?1 AND item_id = ?2",
                    params![src_id, item_id],
                    |r| r.get(0),
                )
                .unwrap_or(0.0);
            if purchased_qty > 0.0 {
                let already_returned: f64 = tx
                    .query_row(
                        "SELECT COALESCE(SUM(pri.quantity), 0.0)
                         FROM purchase_return_items pri
                         JOIN purchase_returns pr ON pr.id = pri.return_id
                         WHERE pr.return_of_invoice_id = ?1 AND pri.item_id = ?2",
                        params![src_id, item_id],
                        |r| r.get(0),
                    )
                    .unwrap_or(0.0);
                let remaining = (purchased_qty - already_returned).max(0.0);
                if total_req_qty > remaining + 0.0001 {
                    return Err(format!(
                        "Cannot return {:.2} of '{}': only {:.2} unit(s) remain returnable on source purchase bill.",
                        total_req_qty, item_name, remaining
                    ));
                }
            }
        }
    }

    // GST-C1: Compute pre-RCM taxable, GST tax, and cess per line BEFORE adjusting line_totals for RCM!
    let mut pre_rcm_taxable: Vec<f64> = Vec::with_capacity(payload.items.len());
    let mut line_tax_amounts: Vec<f64> = Vec::with_capacity(payload.items.len());
    let mut line_totals: Vec<f64> = Vec::with_capacity(payload.items.len());
    let mut total_taxable_sum = 0.0_f64;
    let mut total_amount = 0.0_f64;
    for it in &payload.items {
        let gross = (it.unit_price * it.quantity).max(0.0);
        let after_disc = (gross * (1.0 - it.discount_percent / 100.0)).max(0.0);
        let (taxable, tax_amt, gross_line) = if is_inclusive && it.tax_rate > 0.0 {
            let base = after_disc / (1.0 + it.tax_rate / 100.0);
            let tax = (after_disc - base).max(0.0);
            (base, tax, after_disc)
        } else {
            let tax = (after_disc * it.tax_rate / 100.0).max(0.0);
            (after_disc, tax, after_disc + tax)
        };
        let rounded_taxable = (taxable * 100.0).round() / 100.0;
        let rounded_tax = (tax_amt * 100.0).round() / 100.0;
        let rounded_gross = (gross_line * 100.0).round() / 100.0;
        pre_rcm_taxable.push(rounded_taxable);
        line_tax_amounts.push(rounded_tax);
        total_taxable_sum += rounded_taxable;
        if resolved_rcm {
            line_totals.push(rounded_taxable);
            total_amount += rounded_taxable;
        } else {
            line_totals.push(rounded_gross);
            total_amount += rounded_gross;
        }
    }
    let clean_cess = payload.cess_amount.max(0.0);
    // Allocate header cess proportionally across lines (last line takes remainder so sum matches exactly).
    let mut line_cess_amounts: Vec<f64> = vec![0.0; payload.items.len()];
    if clean_cess > 0.0 && !payload.items.is_empty() {
        let mut cess_rem_p = to_paise(clean_cess);
        for (idx, taxable) in pre_rcm_taxable.iter().enumerate() {
            let share_p = if idx + 1 == payload.items.len() {
                cess_rem_p.max(0)
            } else if total_taxable_sum > 0.0 {
                ((to_paise(clean_cess) as f64) * (*taxable / total_taxable_sum)).round() as i64
            } else {
                0
            };
            let take_p = share_p.min(cess_rem_p.max(0));
            cess_rem_p -= take_p;
            line_cess_amounts[idx] = from_paise(take_p);
        }
    }
    // Under RCM, GST and cess are owed to the government, NOT the supplier.
    if !resolved_rcm {
        total_amount += clean_cess;
    }
    total_amount = (total_amount * 100.0).round() / 100.0;

    // GST-L5: Only fall back to vendor master GSTIN when linked to a source purchase invoice.
    if source_invoice_id.is_some()
        && resolved_source_gstin.is_empty()
        && let Some(ref pid) = valid_party_id
        && let Ok(p_gstin) = tx.query_row(
            "SELECT COALESCE(NULLIF(TRIM(gp.gstin), ''), TRIM(p.tax_number), '')
             FROM parties p LEFT JOIN gst_parties gp ON gp.party_id = p.id WHERE p.id = ?1",
            params![pid],
            |r| r.get::<_, String>(0),
        )
        && !p_gstin.is_empty()
    {
        resolved_source_gstin = p_gstin;
    }

    let ret = PurchaseReturn {
        id: return_id.clone(),
        return_number: return_number.clone(),
        party_id: valid_party_id.clone(),
        party_name: payload.party_name.clone(),
        return_date: payload.return_date.clone(),
        total_amount,
        reason: payload.reason.clone(),
        notes: payload.notes.clone(),
        created_at: now.clone(),
    };

    // Insert parent purchase return record FIRST before child line items
    tx.execute(
        "INSERT INTO purchase_returns (id, return_number, party_id, party_name, return_date, total_amount, reason, notes, created_at, return_of_invoice_id, source_gstin, cess_amount, is_reverse_charge)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            ret.id,
            ret.return_number,
            ret.party_id,
            ret.party_name,
            ret.return_date,
            ret.total_amount,
            ret.reason,
            ret.notes,
            ret.created_at,
            source_invoice_id,
            resolved_source_gstin,
            clean_cess,
            if resolved_rcm { 1 } else { 0 },
        ],
    )
    .map_err(|e| e.to_string())?;

    // Now insert child line items referencing the parent purchase return
    for (idx, it) in payload.items.iter().enumerate() {
        let line_tot = line_totals[idx];
        let line_tax = line_tax_amounts[idx];
        let line_cess = line_cess_amounts[idx];

        let valid_item_id: Option<String> = match it.item_id.as_deref().map(str::trim) {
            Some(it_id) if !it_id.is_empty() => {
                let exists: bool = tx
                    .query_row(
                        "SELECT 1 FROM items WHERE id = ?1",
                        params![it_id],
                        |_| Ok(true),
                    )
                    .unwrap_or(false);
                if exists {
                    Some(it_id.to_string())
                } else {
                    None
                }
            }
            _ => None,
        };

        tx.execute(
            "INSERT INTO purchase_return_items (id, return_id, item_id, item_name, quantity, unit, unit_price, line_total,
                                                tax_rate, tax_amount, cess_amount, discount_percent, tax_mode)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                Uuid::new_v4().to_string(),
                return_id,
                valid_item_id,
                it.item_name,
                it.quantity,
                it.unit,
                it.unit_price,
                line_tot,
                it.tax_rate,
                line_tax,
                line_cess,
                it.discount_percent,
                tax_mode,
            ],
        )
        .map_err(|e| e.to_string())?;

        // Deduct from inventory only if item exists
        if let Some(ref it_id) = valid_item_id {
            let is_service: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM gst_items WHERE item_id=?1 AND is_service=1) OR EXISTS(SELECT 1 FROM items WHERE id=?1 AND track_stock=0)",
                [it_id], |r| r.get(0),
            ).map_err(|e| e.to_string())?;
            if is_service { continue; }
            let (_prev_stock, prev_cost): (f64, f64) = tx
                .query_row(
                    "SELECT stock_quantity, purchase_price FROM items WHERE id = ?1",
                    params![it_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(|e| e.to_string())?;
            let updated = tx.execute(
                "UPDATE items SET stock_quantity = stock_quantity - ?1 WHERE id = ?2 AND stock_quantity + 0.0001 >= ?1",
                params![it.quantity, it_id],
            ).map_err(|e| e.to_string())?;
            if updated != 1 { return Err(format!("Insufficient stock for purchase return: {}", it.item_name)); }

            let current_stock: f64 = tx
                .query_row("SELECT stock_quantity FROM items WHERE id = ?1", params![it_id], |r| r.get(0))
                .unwrap_or(0.0);

            crate::ledger::record_purchase_return_and_replay(
                &tx,
                payload.return_of_invoice_id.as_deref(),
                it_id,
                it.quantity,
                current_stock,
                to_paise(prev_cost),
                &payload.return_date,
                &now,
            )?;

            tx.execute(
                "INSERT INTO stock_movements (id, item_id, item_name, change_quantity,
                                              quantity_after, movement_type, reference_id,
                                              timestamp, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    Uuid::new_v4().to_string(),
                    it_id,
                    it.item_name,
                    -it.quantity,
                    current_stock,
                    "PURCHASE_RETURN",
                    return_number,
                    now,
                    format!("Debit Note to {}: {}", payload.party_name, payload.reason),
                ],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    // Debit note reduces what we owe to the vendor and FIFO-settles open PURCHASE bills
    if let Some(ref pid) = valid_party_id {
        tx.execute(
            "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
            params![total_amount, pid],
        )
        .map_err(|e| e.to_string())?;

        if total_amount > 0.0 {
            let open_bills: Vec<(String, f64, f64)> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT id, total_amount, paid_amount FROM invoices
                         WHERE party_id = ?1
                           AND invoice_type = 'PURCHASE'
                           AND status NOT IN ('PAID', 'RETURNED', 'CANCELLED')
                           AND ROUND((total_amount - paid_amount) * 100) > 0
                         ORDER BY invoice_date ASC, created_at ASC",
                    )
                    .map_err(|e| e.to_string())?;

                stmt
                    .query_map(params![pid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map_err(|e| e.to_string())?
                    .filter_map(Result::ok)
                    .collect()
            };

            let mut remaining = total_amount;
            for (bill_id, b_total, b_paid) in open_bills {
                if remaining <= 0.005 {
                    break;
                }
                let due = (b_total - b_paid).max(0.0);
                if due <= 0.005 {
                    continue;
                }
                let alloc = remaining.min(due);
                let new_paid = from_paise(to_paise(b_paid + alloc));
                let new_status = if to_paise(new_paid) >= to_paise(b_total) { "PAID" } else { "PARTIAL" };
                let updated_bill = tx.execute(
                    "UPDATE invoices SET paid_amount = ?1, status = ?2 WHERE id = ?3",
                    params![new_paid, new_status, bill_id],
                )
                .map_err(|e| e.to_string())?;
                if updated_bill != 1 {
                    return Err("Failed updating supplier bill during debit note settlement.".into());
                }

                // Debit note settlement adjustment with NULL payment_id (no synthetic payments row)
                tx.execute(
                    "INSERT INTO bill_settlements (
                        id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        Uuid::new_v4().to_string(),
                        None::<&str>,
                        bill_id,
                        pid,
                        alloc,
                        ret.return_date,
                        format!("Debit Note {} credit adjustment", return_number),
                    ],
                )
                .map_err(|e| e.to_string())?;
                remaining -= alloc;
            }
        }
    }

    DatabaseManager::log_audit(
        &tx,
        "CREATE",
        "PURCHASE_RETURN",
        &return_id,
        &format!("Issued Debit Note #{} to {} ({:.2})", return_number, payload.party_name, total_amount),
    )
    .ok();
    record_idempotent_entity(&tx, idempotency_key, "PURCHASE_RETURN", &return_id, &now)?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(ret)
}

#[tauri::command]
pub fn create_purchase_return(
    payload: PurchaseReturnPayload,
    idempotency_key: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<PurchaseReturn, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let ret = create_purchase_return_with_idempotency_internal(&mut conn, payload, idempotency_key.as_deref())?;
    let _ = create_database_backup_internal(&conn);
    Ok(ret)
}

#[tauri::command]
pub fn list_purchase_returns(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<PurchaseReturn>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut stmt = conn
        .prepare(
            "SELECT id, return_number, party_id, party_name, return_date, total_amount, reason, notes, created_at
             FROM purchase_returns ORDER BY created_at DESC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |row| {
            Ok(PurchaseReturn {
                id: row.get(0)?,
                return_number: row.get(1)?,
                party_id: row.get(2)?,
                party_name: row.get(3)?,
                return_date: row.get(4)?,
                total_amount: row.get(5)?,
                reason: row.get(6)?,
                notes: row.get(7)?,
                created_at: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for r in rows.filter_map(Result::ok) {
        list.push(r);
    }
    Ok(list)
}

// ----------------------------------------------------------------------------
// BANKING & BUSINESS LOANS (CASH IN HAND, CASH AT BANK, LIABILITIES)
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn list_bank_accounts(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<BankAccount>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut stmt = conn
        .prepare(
            "SELECT id, account_name, bank_name, account_number, COALESCE(NULLIF(account_type, ''), 'Current Account'), current_balance, is_primary, created_at
             FROM bank_accounts ORDER BY is_primary DESC, account_name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok(BankAccount {
                id: r.get(0)?,
                account_name: r.get(1)?,
                bank_name: r.get(2)?,
                account_number: r.get(3)?,
                account_type: r.get(4)?,
                current_balance: r.get(5)?,
                is_primary: r.get::<_, i32>(6)? == 1,
                created_at: r.get(7)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for r in rows.filter_map(Result::ok) {
        list.push(r);
    }
    if list.is_empty() {
        let (_, cash_in_bank) = calculate_liquidity_internal(&conn)?;
        let now = Local::now().to_rfc3339();
        let default_acc = BankAccount {
            id: "BANK-PRIMARY".to_string(),
            account_name: "Primary Operating Account".to_string(),
            bank_name: "Commercial Bank".to_string(),
            account_number: "0001".to_string(),
            account_type: "Current Account".to_string(),
            current_balance: cash_in_bank,
            is_primary: true,
            created_at: now.clone(),
        };
        let _ = conn.execute(
            "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, account_type, current_balance, is_primary, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                default_acc.id,
                default_acc.account_name,
                default_acc.bank_name,
                default_acc.account_number,
                default_acc.account_type,
                default_acc.current_balance,
                1,
                now,
            ],
        );
        list.push(default_acc);
    }
    Ok(list)
}

pub fn save_bank_account_internal(
    conn: &rusqlite::Connection,
    mut account: BankAccount,
) -> Result<BankAccount, String> {
    account.account_name = account.account_name.trim().to_string();
    if account.account_name.is_empty() {
        return Err("Account name is required.".to_string());
    }
    account.bank_name = if account.bank_name.trim().is_empty() {
        "Commercial Bank".to_string()
    } else {
        account.bank_name.trim().to_string()
    };
    account.account_type = if account.account_type.trim().is_empty() {
        "Current Account".to_string()
    } else {
        account.account_type.trim().to_string()
    };
    account.account_number = account.account_number.trim().to_string();
    if !account.current_balance.is_finite() || account.current_balance < 0.0 {
        return Err("Bank account balance must be a finite non-negative number.".to_string());
    }

    if account.id.trim().is_empty() {
        account.id = format!("BANK-{}", Uuid::new_v4().to_string()[..8].to_uppercase());
        account.created_at = Local::now().to_rfc3339();
    } else if account.created_at.trim().is_empty() {
        account.created_at = Local::now().to_rfc3339();
    }

    let sp = conn
        .unchecked_transaction()
        .map_err(|e| e.to_string())?;
    if account.is_primary {
        sp.execute(
            "UPDATE bank_accounts SET is_primary = 0 WHERE id != ?1",
            params![account.id],
        )
        .map_err(|e| e.to_string())?;
    } else {
        let other_primary_count: i64 = sp
            .query_row(
                "SELECT COUNT(*) FROM bank_accounts WHERE is_primary = 1 AND id != ?1",
                params![account.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if other_primary_count == 0 {
            account.is_primary = true;
        }
    }

    sp.execute(
        "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, account_type, current_balance, is_primary, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET
            account_name = excluded.account_name,
            bank_name = excluded.bank_name,
            account_number = excluded.account_number,
            account_type = excluded.account_type,
            is_primary = excluded.is_primary",
        params![
            account.id,
            account.account_name,
            account.bank_name,
            account.account_number,
            account.account_type,
            account.current_balance,
            if account.is_primary { 1 } else { 0 },
            account.created_at,
        ],
    )
    .map_err(|e| e.to_string())?;
    sp.commit().map_err(|e| e.to_string())?;

    let persisted_balance: f64 = conn
        .query_row(
            "SELECT current_balance FROM bank_accounts WHERE id = ?1",
            params![account.id],
            |r| r.get(0),
        )
        .unwrap_or(account.current_balance);
    account.current_balance = persisted_balance;

    DatabaseManager::log_audit(
        conn,
        "SAVE",
        "BANK_ACCOUNT",
        &account.id,
        &format!(
            "Saved bank account '{}' [{}] ({}, Balance: {:.2})",
            account.account_name, account.account_type, account.bank_name, account.current_balance
        ),
    )
    .ok();

    Ok(account)
}

#[tauri::command]
pub fn save_bank_account(
    account: BankAccount,
    state: State<'_, Mutex<AppState>>,
) -> Result<BankAccount, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    save_bank_account_internal(&conn, account)
}

pub fn delete_bank_account_internal(
    conn: &rusqlite::Connection,
    id: &str,
) -> Result<bool, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let total_count: i64 = tx
        .query_row("SELECT COUNT(*) FROM bank_accounts", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    if total_count <= 1 {
        return Err("At least one bank account must remain active.".to_string());
    }

    let (balance, is_primary, acc_name): (f64, i32, String) = tx
        .query_row(
            "SELECT current_balance, is_primary, account_name FROM bank_accounts WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| "Bank account not found.".to_string())?;

    if balance.abs() > 0.01 {
        return Err("Transfer or withdraw remaining funds before deleting this bank account.".to_string());
    }

    let history_refs: i64 = tx
        .query_row(
            "SELECT
                (SELECT COUNT(*) FROM payments WHERE bank_account_id = ?1)
              + (SELECT COUNT(*) FROM expenses WHERE bank_id = ?1)
              + (SELECT COUNT(*) FROM invoices WHERE bank_account_id = ?1)
              + (SELECT COUNT(*) FROM deposits WHERE bank_account_id = ?1)
              + (SELECT COUNT(*) FROM cash_bank_transfers WHERE bank_account_id = ?1)
              + (SELECT COUNT(*) FROM loan_transactions WHERE bank_account_id = ?1)",
            params![id],
            |r| r.get(0),
        )
        .map_err(|e| format!("Failed to verify bank account history: {}", e))?;
    if history_refs > 0 {
        return Err("Cannot delete a bank account that has posted transactions. Keep it for ledger audit integrity.".to_string());
    }

    let deleted = tx
        .execute("DELETE FROM bank_accounts WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    if deleted != 1 {
        return Err("Bank account not found.".to_string());
    }

    if is_primary == 1 {
        tx.execute(
            "UPDATE bank_accounts SET is_primary = 1 WHERE id = (SELECT id FROM bank_accounts ORDER BY created_at ASC LIMIT 1)",
            [],
        )
        .map_err(|e| format!("Failed promoting replacement primary bank account: {}", e))?;
    }

    DatabaseManager::log_audit(
        &tx,
        "DELETE",
        "BANK_ACCOUNT",
        id,
        &format!("Removed bank account '{}'", acc_name),
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())?;

    Ok(true)
}

#[tauri::command]
pub fn delete_bank_account(
    id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    delete_bank_account_internal(&conn, id.trim())
}

pub fn transfer_cash_bank_internal(
    conn: &rusqlite::Connection,
    direction: &str,
    bank_account_id: &str,
    amount: f64,
    notes: &str,
) -> Result<bool, String> {
    transfer_cash_bank_with_idempotency_internal(conn, direction, bank_account_id, amount, notes, None)
}

pub fn transfer_cash_bank_with_idempotency_internal(
    conn: &rusqlite::Connection,
    direction: &str,
    bank_account_id: &str,
    amount: f64,
    notes: &str,
    idempotency_key: Option<&str>,
) -> Result<bool, String> {
    if !matches!(direction, "CASH_TO_BANK" | "BANK_TO_CASH") {
        return Err("Direction must be CASH_TO_BANK or BANK_TO_CASH".into());
    }
    if amount <= 0.0 || !amount.is_finite() {
        return Err("Transfer amount must be greater than zero".to_string());
    }
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    if lookup_idempotent_entity(&tx, idempotency_key, "TRANSFER")?.is_some() {
        return Ok(true);
    }
    let target_acct: String = if bank_account_id.trim().is_empty() {
        tx.query_row("SELECT id FROM bank_accounts WHERE is_primary = 1 LIMIT 1", [], |r| r.get(0))
            .map_err(|_| "Primary bank account not found".to_string())?
    } else {
        bank_account_id.trim().to_string()
    };
    let delta = if direction == "CASH_TO_BANK" { amount } else { -amount };
    let updated = tx.execute(
        "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
        params![delta, target_acct],
    ).map_err(|e| e.to_string())?;
    if updated != 1 { return Err(format!("Bank account {} not found", target_acct)); }
    let transfer_id = Uuid::new_v4().to_string();
    let now_ts = Local::now().to_rfc3339();
    tx.execute(
        "INSERT INTO cash_bank_transfers (id, direction, bank_account_id, amount, notes, timestamp)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![transfer_id, direction, target_acct, amount, notes, now_ts],
    ).map_err(|e| e.to_string())?;
    let action = if direction == "CASH_TO_BANK" { "DEPOSIT" } else { "WITHDRAWAL" };
    DatabaseManager::log_audit(&tx, action, "BANK_ACCOUNT", &target_acct,
        &format!("{} {:.2} between bank and cash drawer: {}", action, amount, notes))
        .map_err(|e| e.to_string())?;
    record_idempotent_entity(&tx, idempotency_key, "TRANSFER", &transfer_id, &now_ts)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
pub fn transfer_cash_bank(
    direction: String, // "CASH_TO_BANK" | "BANK_TO_CASH"
    bank_account_id: String,
    amount: f64,
    notes: String,
    idempotency_key: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    transfer_cash_bank_with_idempotency_internal(
        &conn,
        &direction,
        &bank_account_id,
        amount,
        &notes,
        idempotency_key.as_deref(),
    )
}

pub fn record_deposit_internal(
    conn: &rusqlite::Connection,
    payload: &DepositPayload,
) -> Result<(f64, f64), String> {
    record_deposit_with_idempotency_internal(conn, payload, None)
}

pub fn record_deposit_with_idempotency_internal(
    conn: &rusqlite::Connection,
    payload: &DepositPayload,
    idempotency_key: Option<&str>,
) -> Result<(f64, f64), String> {
    if payload.amount <= 0.0 || !payload.amount.is_finite() {
        return Err("Deposit amount must be greater than zero".to_string());
    }

    let transaction = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    if lookup_idempotent_entity(&transaction, idempotency_key, "DEPOSIT")?.is_some() {
        return calculate_liquidity_internal(&transaction);
    }
    let conn = &*transaction;
    let upper_dest = payload.destination.to_uppercase();
    let now_ts = Local::now().to_rfc3339();
    let deposit_date = if payload.date.trim().is_empty() {
        Local::now().format("%Y-%m-%d").to_string()
    } else {
        payload.date.trim().to_string()
    };
    let ref_str = if payload.reference.trim().is_empty() {
        format!("DEP-{}", Uuid::new_v4().to_string()[..8].to_uppercase())
    } else {
        payload.reference.trim().to_string()
    };

    let apply_bank_deposit = |bank_amt: f64| -> Result<(), String> {
        if bank_amt <= 0.005 {
            return Ok(());
        }
        let explicit_bid = payload
            .bank_account_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if let Some(bid) = explicit_bid {
            let updated = conn
                .execute(
                    "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = ?2",
                    params![bank_amt, bid],
                )
                .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err(format!("Bank account '{}' not found.", bid));
            }
            return Ok(());
        }

        let mut updated = conn
            .execute(
                "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE is_primary = 1",
                params![bank_amt],
            )
            .unwrap_or(0);

        if updated == 0 {
            updated = conn
                .execute(
                    "UPDATE bank_accounts SET current_balance = current_balance + ?1 WHERE id = 'BANK-PRIMARY'",
                    params![bank_amt],
                )
                .unwrap_or(0);
        }

        if updated == 0 {
            let (_, bank_bal) = calculate_liquidity_internal(conn)?;
            conn.execute(
                "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
                 VALUES ('BANK-PRIMARY', 'Primary Operating Account', 'Commercial Bank', '0001', ?1, 1, ?2)",
                params![bank_bal, now_ts],
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(())
    };

    if upper_dest == "CASH" {
        // Operational cash drawer deposit / float topup (stored in deposits table so settings.capital_cash remains Owner Capital)
        conn.execute(
            "INSERT INTO deposits (id, deposit_type, account_type, bank_account_id, cash_amount, bank_amount, notes, deposit_date, timestamp)
             VALUES (?1, 'CASH', 'CASH', '', ?2, 0.0, ?3, ?4, ?5)",
            params![
                ref_str,
                payload.amount,
                if payload.notes.trim().is_empty() { payload.source.trim().to_string() } else { format!("{} - {}", payload.source.trim(), payload.notes.trim()) },
                deposit_date,
                now_ts,
            ],
        )
        .map_err(|e| e.to_string())?;

        DatabaseManager::log_audit(
            conn,
            "DEPOSIT",
            "CASH_DRAWER",
            &ref_str,
            &format!(
                "Deposited {:.2} to Cash Drawer. Source: {}. Notes: {}",
                payload.amount, payload.source, payload.notes
            ),
        )
        .ok();
    } else if upper_dest == "BANK" {
        let target_bank = payload.bank_account_id.as_deref().unwrap_or("").trim().to_string();
        conn.execute(
            "INSERT INTO deposits (id, deposit_type, account_type, bank_account_id, cash_amount, bank_amount, notes, deposit_date, timestamp)
             VALUES (?1, 'BANK', 'BANK', ?2, 0.0, ?3, ?4, ?5, ?6)",
            params![
                ref_str,
                target_bank,
                payload.amount,
                if payload.notes.trim().is_empty() { payload.source.trim().to_string() } else { format!("{} - {}", payload.source.trim(), payload.notes.trim()) },
                deposit_date,
                now_ts,
            ],
        )
        .map_err(|e| e.to_string())?;

        apply_bank_deposit(payload.amount)?;

        DatabaseManager::log_audit(
            conn,
            "DEPOSIT",
            "BANK_ACCOUNT",
            &ref_str,
            &format!(
                "Deposited {:.2} to Bank Account. Source: {}. Notes: {}",
                payload.amount, payload.source, payload.notes
            ),
        )
        .ok();
    } else {
        // Owner Capital Equity Injection ("CASH" | "BANK" | "SPLIT")
        let (cap_mode, cur_cap_cash, cur_cap_bank): (String, f64, f64) = conn
            .query_row(
                "SELECT COALESCE(capital_mode, 'CASH'), COALESCE(capital_cash, 0.0), COALESCE(capital_bank, 0.0) FROM settings WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap_or_else(|_| ("CASH".to_string(), 0.0, 0.0));

        let mode_upper = cap_mode.trim().to_uppercase();
        let (cash_inj, bank_inj) = if mode_upper == "BANK" {
            (0.0, payload.amount)
        } else if mode_upper == "SPLIT" {
            let total_cap = cur_cap_cash + cur_cap_bank;
            let cash_share = if total_cap > 0.01 {
                ((payload.amount * (cur_cap_cash / total_cap)) * 100.0).round() / 100.0
            } else {
                ((payload.amount / 2.0) * 100.0).round() / 100.0
            };
            (cash_share, ((payload.amount - cash_share) * 100.0).round() / 100.0)
        } else {
            (payload.amount, 0.0)
        };

        conn.execute(
            "UPDATE settings SET capital_cash = capital_cash + ?1, capital_bank = capital_bank + ?2 WHERE id = 1",
            params![cash_inj, bank_inj],
        )
        .map_err(|e| e.to_string())?;

        let explicit_bid = payload
            .bank_account_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if mode_upper == "CASH" && explicit_bid.is_some() {
            return Err("Cannot specify a bank account for CASH-only capital injection.".into());
        }
        if bank_inj > 0.005 {
            apply_bank_deposit(bank_inj)?;
        }

        let target_bank = if bank_inj > 0.005 {
            payload.bank_account_id.as_deref().unwrap_or("").trim().to_string()
        } else {
            String::new()
        };
        conn.execute(
            "INSERT INTO deposits (id, deposit_type, account_type, bank_account_id, cash_amount, bank_amount, notes, deposit_date, timestamp)
             VALUES (?1, 'CAPITAL', ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                ref_str,
                mode_upper,
                target_bank,
                cash_inj,
                bank_inj,
                if payload.notes.trim().is_empty() { payload.source.trim().to_string() } else { format!("{} - {}", payload.source.trim(), payload.notes.trim()) },
                deposit_date,
                now_ts,
            ],
        )
        .map_err(|e| e.to_string())?;

        DatabaseManager::log_audit(
            conn,
            "CAPITAL_INJECTION",
            "OWNER_CAPITAL",
            &ref_str,
            &format!(
                "Injected {:.2} Owner Capital (Cash: {:.2}, Bank: {:.2}). Source: {}. Notes: {}",
                payload.amount, cash_inj, bank_inj, payload.source, payload.notes
            ),
        )
        .ok();
    }

    let balances = calculate_liquidity_internal(conn)?;
    record_idempotent_entity(&transaction, idempotency_key, "DEPOSIT", &ref_str, &now_ts)?;
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(balances)
}

#[tauri::command]
pub fn record_deposit(
    payload: DepositPayload,
    idempotency_key: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<(f64, f64), String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    record_deposit_with_idempotency_internal(&conn, &payload, idempotency_key.as_deref())
}

#[tauri::command]
pub fn show_main_window(window: tauri::Window) -> Result<bool, String> {
    let _ = window.show();
    let _ = window.set_focus();
    Ok(true)
}

#[tauri::command]
pub fn list_business_loans(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<BusinessLoan>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let mut stmt = conn
        .prepare(
            "SELECT id, loan_name, lender_name, principal_amount, interest_rate,
                    current_balance, monthly_emi, disbursed_date, due_date, status, notes, created_at
             FROM business_loans ORDER BY status ASC, created_at DESC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok(BusinessLoan {
                id: r.get(0)?,
                loan_name: r.get(1)?,
                lender_name: r.get(2)?,
                principal_amount: r.get(3)?,
                interest_rate: r.get(4)?,
                current_balance: r.get(5)?,
                monthly_emi: r.get(6)?,
                disbursed_date: r.get(7)?,
                due_date: r.get(8)?,
                status: r.get(9)?,
                notes: r.get(10)?,
                created_at: r.get(11)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for r in rows.filter_map(Result::ok) {
        list.push(r);
    }
    Ok(list)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusinessLoanTransaction {
    pub id: String,
    pub loan_id: String,
    pub transaction_type: String,
    pub account_type: String,
    pub bank_account_id: Option<String>,
    pub amount: f64,
    pub principal_amount: f64,
    pub interest_amount: f64,
    pub notes: String,
    pub timestamp: String,
}

#[tauri::command]
pub fn list_business_loan_transactions(
    loan_id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<BusinessLoanTransaction>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let mut stmt = conn.prepare(
        "SELECT id, loan_id, transaction_type, account_type, bank_account_id, amount, principal_amount, interest_amount, notes, timestamp
         FROM loan_transactions WHERE loan_id = ?1 ORDER BY timestamp DESC, rowid DESC",
    ).map_err(|e| e.to_string())?;
    let rows = stmt.query_map([loan_id], |r| Ok(BusinessLoanTransaction {
        id: r.get(0)?, loan_id: r.get(1)?, transaction_type: r.get(2)?, account_type: r.get(3)?,
        bank_account_id: r.get(4)?, amount: r.get(5)?, principal_amount: r.get(6)?, interest_amount: r.get(7)?, notes: r.get(8)?, timestamp: r.get(9)?,
    })).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_business_loan(
    mut loan: BusinessLoan,
    is_existing_opening_loan: Option<bool>,
    account_type: Option<String>,
    bank_account_id: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<BusinessLoan, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    loan.loan_name = loan.loan_name.trim().to_string();
    loan.lender_name = loan.lender_name.trim().to_string();
    if loan.loan_name.is_empty() || loan.lender_name.is_empty() {
        return Err("Loan name and lender name are required".into());
    }
    if !loan.principal_amount.is_finite() || loan.principal_amount < 0.01 {
        return Err("Loan principal amount must be at least 0.01".into());
    }
    if !loan.interest_rate.is_finite() || loan.interest_rate < 0.0 {
        return Err("Interest rate cannot be negative".into());
    }
    if !loan.monthly_emi.is_finite() || loan.monthly_emi < 0.0 {
        return Err("Monthly EMI cannot be negative".into());
    }

    let is_new = loan.id.trim().is_empty();
    if is_new {
        loan.id = format!("LOAN-{}", Uuid::new_v4().to_string()[..8].to_uppercase());
        loan.created_at = Local::now().to_rfc3339();
        if loan.current_balance <= 0.0 {
            loan.current_balance = loan.principal_amount;
        }
    }

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let has_txs: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM loan_transactions WHERE loan_id = ?1)",
            params![loan.id],
            |r| r.get(0),
        )
        .unwrap_or(false);

    if has_txs {
        let (persisted_principal, persisted_balance): (f64, f64) = tx
            .query_row(
                "SELECT principal_amount, current_balance FROM business_loans WHERE id = ?1",
                params![loan.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| e.to_string())?;
        let derived_status = if (persisted_balance * 100.0).round() <= 0.0 {
            "PAID_OFF".to_string()
        } else {
            "ACTIVE".to_string()
        };
        loan.principal_amount = persisted_principal;
        loan.current_balance = persisted_balance;
        loan.status = derived_status;
        tx.execute(
            "UPDATE business_loans SET
                loan_name = ?1,
                lender_name = ?2,
                interest_rate = ?3,
                monthly_emi = ?4,
                disbursed_date = ?5,
                due_date = ?6,
                status = ?7,
                notes = ?8
             WHERE id = ?9",
            params![
                loan.loan_name,
                loan.lender_name,
                loan.interest_rate,
                loan.monthly_emi,
                loan.disbursed_date,
                loan.due_date,
                loan.status,
                loan.notes,
                loan.id,
            ],
        )
        .map_err(|e| e.to_string())?;
    } else {
        tx.execute(
            "INSERT INTO business_loans (id, loan_name, lender_name, principal_amount, interest_rate,
                                        current_balance, monthly_emi, disbursed_date, due_date, status, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(id) DO UPDATE SET
                loan_name = excluded.loan_name,
                lender_name = excluded.lender_name,
                principal_amount = excluded.principal_amount,
                interest_rate = excluded.interest_rate,
                current_balance = excluded.current_balance,
                monthly_emi = excluded.monthly_emi,
                disbursed_date = excluded.disbursed_date,
                due_date = excluded.due_date,
                status = excluded.status,
                notes = excluded.notes",
            params![
                loan.id,
                loan.loan_name,
                loan.lender_name,
                loan.principal_amount,
                loan.interest_rate,
                loan.current_balance,
                loan.monthly_emi,
                loan.disbursed_date,
                loan.due_date,
                loan.status,
                loan.notes,
                loan.created_at,
            ],
        )
        .map_err(|e| e.to_string())?;

        if is_new && !loan.status.eq_ignore_ascii_case("PAID_OFF") && !is_existing_opening_loan.unwrap_or(false) {
            let eff_acct_raw = account_type
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "Select disbursement account (BANK or CASH) or mark as an existing opening loan.".to_string())?;
            let eff_acct_upper = eff_acct_raw.to_uppercase();
            if eff_acct_upper != "BANK" && eff_acct_upper != "CASH" {
                return Err("Loan disbursement account_type must be BANK or CASH.".into());
            }
            let drawdown_date = validate_iso_date(&loan.disbursed_date, "Disbursed date")?;
            let resolved_bank_id = if eff_acct_upper == "BANK" {
                let bid = match bank_account_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    Some(b) => b.to_string(),
                    None => try_ensure_primary_bank_account(&tx)?,
                };
                let updated = tx
                    .execute(
                        "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
                        params![loan.principal_amount, bid],
                    )
                    .map_err(|e| e.to_string())?;
                if updated != 1 {
                    return Err("Selected bank account does not exist.".into());
                }
                Some(bid)
            } else {
                None
            };
            let drawdown_ts = format!("{}T00:00:00", drawdown_date);
            tx.execute(
                "INSERT INTO loan_transactions (id, loan_id, transaction_type, account_type, bank_account_id, amount, notes, timestamp, principal_amount, interest_amount)
                 VALUES (?1, ?2, 'DRAWDOWN', ?3, ?4, ?5, 'Initial loan disbursement', ?6, ?7, 0.0)",
                params![
                    Uuid::new_v4().to_string(),
                    loan.id,
                    eff_acct_upper,
                    resolved_bank_id,
                    loan.principal_amount,
                    drawdown_ts,
                    loan.principal_amount,
                ],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    DatabaseManager::log_audit(
        &tx,
        "SAVE",
        "BUSINESS_LOAN",
        &loan.id,
        &format!("Saved loan '{}' from {} ({:.2})", loan.loan_name, loan.lender_name, loan.principal_amount),
    )
    .ok();

    tx.commit().map_err(|e| e.to_string())?;
    Ok(loan)
}

pub fn create_business_loan_with_drawdown_internal(
    conn: &mut Connection,
    payload: CreateBusinessLoanPayload,
) -> Result<BusinessLoan, String> {
    let loan_name = payload.loan_name.trim().to_string();
    let lender_name = payload.lender_name.trim().to_string();
    if loan_name.is_empty() || lender_name.is_empty() {
        return Err("Loan name and lender name are required".into());
    }
    let principal_paisa = (payload.principal_amount * 100.0).round();
    if !principal_paisa.is_finite() || principal_paisa < 1.0 {
        return Err("Loan principal amount must be at least 0.01".into());
    }
    if !payload.interest_rate.is_finite() || payload.interest_rate < 0.0 {
        return Err("Interest rate cannot be negative".into());
    }
    if !payload.monthly_emi.is_finite() || payload.monthly_emi < 0.0 {
        return Err("Monthly EMI cannot be negative".into());
    }
    let principal = principal_paisa / 100.0;
    let is_cash = payload.account_type.trim().eq_ignore_ascii_case("CASH");

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let loan_id = format!("LOAN-{}", Uuid::new_v4().to_string()[..8].to_uppercase());
    let now = Local::now().to_rfc3339();

    let bank_id = if is_cash {
        None
    } else {
        let id = match payload
            .bank_account_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
        {
            Some(id) => id.to_string(),
            None => try_ensure_primary_bank_account(&tx)?,
        };
        let updated = tx
            .execute(
                "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
                params![principal, id],
            )
            .map_err(|e| e.to_string())?;
        if updated != 1 {
            return Err("Selected bank account does not exist".into());
        }
        Some(id)
    };

    tx.execute(
        "INSERT INTO business_loans (id, loan_name, lender_name, principal_amount, interest_rate,
                                    current_balance, monthly_emi, disbursed_date, due_date, status, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'ACTIVE', ?10, ?11)",
        params![
            loan_id,
            loan_name,
            lender_name,
            principal,
            payload.interest_rate,
            principal,
            payload.monthly_emi,
            payload.disbursed_date,
            payload.due_date,
            payload.notes.trim(),
            now,
        ],
    )
    .map_err(|e| e.to_string())?;

    let disbursed_date = validate_iso_date(&payload.disbursed_date, "Disbursed date")?;
    let due_date = if payload.due_date.trim().is_empty() {
        String::new()
    } else {
        validate_iso_date(&payload.due_date, "Due date")?
    };
    let drawdown_ts = format!("{}T00:00:00", disbursed_date);
    tx.execute(
        "INSERT INTO loan_transactions (id, loan_id, transaction_type, account_type, bank_account_id, amount, notes, timestamp, principal_amount, interest_amount)
         VALUES (?1, ?2, 'DRAWDOWN', ?3, ?4, ?5, 'Initial loan disbursement', ?6, ?7, 0.0)",
        params![
            Uuid::new_v4().to_string(),
            loan_id,
            if is_cash { "CASH" } else { "BANK" },
            bank_id,
            principal,
            drawdown_ts,
            principal,
        ],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        &tx,
        "CREATE",
        "BUSINESS_LOAN",
        &loan_id,
        &format!("Created loan '{}' from {} with initial disbursement {:.2}", loan_name, lender_name, principal),
    )
    .map_err(|e| e.to_string())?;

    tx.commit().map_err(|e| e.to_string())?;

    Ok(BusinessLoan {
        id: loan_id,
        loan_name,
        lender_name,
        principal_amount: principal,
        interest_rate: payload.interest_rate,
        current_balance: principal,
        monthly_emi: payload.monthly_emi,
        disbursed_date,
        due_date,
        status: "ACTIVE".into(),
        notes: payload.notes.trim().to_string(),
        created_at: now,
    })
}

#[tauri::command]
pub fn create_business_loan_with_drawdown(
    payload: CreateBusinessLoanPayload,
    app_handle: tauri::AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<BusinessLoan, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let res = create_business_loan_with_drawdown_internal(&mut conn, payload)?;
    run_post_mutation_auto_backup(&conn, Some(&app_handle), "Business Loan");
    Ok(res)
}

#[tauri::command]
pub fn record_loan_transaction(
    payload: LoanTransactionPayload,
    idempotency_key: Option<String>,
    app_handle: tauri::AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    record_loan_transaction_with_idempotency_internal(&mut conn, payload, idempotency_key.as_deref())?;
    run_post_mutation_auto_backup(&conn, Some(&app_handle), "Loan Transaction");
    Ok(true)
}

pub fn record_loan_transaction_internal(conn: &mut Connection, payload: LoanTransactionPayload) -> Result<(), String> {
    record_loan_transaction_with_idempotency_internal(conn, payload, None)
}

pub fn record_loan_transaction_with_idempotency_internal(
    conn: &mut Connection,
    payload: LoanTransactionPayload,
    idempotency_key: Option<&str>,
) -> Result<(), String> {
    let amount_paisa = (payload.amount * 100.0).round();
    if !amount_paisa.is_finite() || amount_paisa < 0.0 {
        return Err("Loan principal amount cannot be negative".into());
    }
    let interest_paisa = (payload.interest_amount * 100.0).round();
    if !interest_paisa.is_finite() || interest_paisa < 0.0 {
        return Err("Loan interest amount cannot be negative".into());
    }
    if payload.transaction_type == "DRAWDOWN" && amount_paisa < 1.0 {
        return Err("Loan drawdown amount must be at least 0.01".into());
    }
    if payload.transaction_type == "REPAYMENT" && amount_paisa + interest_paisa < 1.0 {
        return Err("Loan repayment principal or interest must be at least 0.01".into());
    }
    if payload.transaction_type != "REPAYMENT" && interest_paisa != 0.0 {
        return Err("Interest can only be recorded with a repayment".into());
    }
    let direction = match payload.transaction_type.as_str() {
        "DRAWDOWN" => 1.0,
        "REPAYMENT" => -1.0,
        _ => return Err("Select a valid loan transaction type".into()),
    };
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if lookup_idempotent_entity(&tx, idempotency_key, "LOAN_TX")?.is_some() {
        return Ok(());
    }
    let (balance, status): (f64, String) = tx.query_row(
        "SELECT current_balance, status FROM business_loans WHERE id = ?1",
        [&payload.loan_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    ).map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => "Selected loan does not exist".into(),
        _ => e.to_string(),
    })?;
    let balance_after = (balance * 100.0).round() + direction * amount_paisa;
    if balance_after < 0.0 {
        return Err("Repayment exceeds the outstanding loan balance".into());
    }
    let status = if balance_after == 0.0 {
        "PAID_OFF"
    } else if status == "PAID_OFF" {
        "ACTIVE"
    } else {
        status.as_str()
    };
    let amount = amount_paisa / 100.0;

    let cash_movement = (amount_paisa + interest_paisa) / 100.0;
    let bank_id = if payload.account_type.to_uppercase().contains("CASH") {
        None
    } else {
        let id = match payload.bank_account_id.as_deref().map(str::trim)
            .filter(|id| !id.is_empty())
        {
            Some(id) => id.to_string(),
            None => try_ensure_primary_bank_account(&tx)?,
        };
        let updated = tx.execute(
            "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = ?2",
            params![direction * cash_movement, id],
        ).map_err(|e| e.to_string())?;
        if updated != 1 {
            return Err("Selected bank account does not exist".into());
        }
        Some(id)
    };

    tx.execute(
        "UPDATE business_loans SET current_balance = ?1, status = ?2 WHERE id = ?3",
        params![balance_after / 100.0, status, payload.loan_id],
    ).map_err(|e| e.to_string())?;

    let loan_tx_id = Uuid::new_v4().to_string();
    let now_ts = Local::now().to_rfc3339();
    tx.execute(
        "INSERT INTO loan_transactions (id, loan_id, transaction_type, account_type, bank_account_id, amount, notes, timestamp, principal_amount, interest_amount)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![loan_tx_id, payload.loan_id, payload.transaction_type, payload.account_type,
                bank_id, cash_movement, payload.notes, now_ts, amount, interest_paisa / 100.0],
    ).map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        &tx, &payload.transaction_type, "BUSINESS_LOAN", &payload.loan_id,
        &format!("Principal {:.2}, interest {:.2}: {}", amount, interest_paisa / 100.0, payload.notes),
    ).map_err(|e| e.to_string())?;
    record_idempotent_entity(&tx, idempotency_key, "LOAN_TX", &loan_tx_id, &now_ts)?;
    tx.commit().map_err(|e| e.to_string())
}

pub fn pay_supplier_bill_internal(
    conn: &mut rusqlite::Connection,
    payload: SupplierPaymentPayload,
) -> Result<bool, String> {
    pay_supplier_bill_with_idempotency_internal(conn, payload, None)
}

pub fn pay_supplier_bill_with_idempotency_internal(
    conn: &mut rusqlite::Connection,
    mut payload: SupplierPaymentPayload,
    idempotency_key: Option<&str>,
) -> Result<bool, String> {
    if payload.amount <= 0.0 || !payload.amount.is_finite() {
        return Err("Supplier payment amount must be greater than zero".into());
    }
    if payload.party_id.trim().is_empty() {
        return Err("Supplier party_id is required".into());
    }
    validate_explicit_payment_split(&payload.payment_method, payload.amount)?;

    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if lookup_idempotent_entity(&tx, idempotency_key, "SUPPLIER_PAYMENT")?.is_some() {
        return Ok(true);
    }

    let party_exists: bool = tx
        .query_row(
            "SELECT 1 FROM parties WHERE id = ?1",
            params![payload.party_id],
            |_| Ok(true),
        )
        .unwrap_or(false);
    if !party_exists {
        return Err("Selected supplier party does not exist".into());
    }

    if let Some(ref inv_id) = payload.invoice_id
        && inv_id.trim().is_empty() {
            payload.invoice_id = None;
        }
    if let Some(ref bid) = payload.bank_account_id
        && bid.trim().is_empty() {
            payload.bank_account_id = None;
        }
    let (_, bank_part) = parse_payment_liquidity(&payload.payment_method, payload.amount);
    if bank_part > 0.0 && payload.bank_account_id.is_none() {
        payload.bank_account_id = Some(try_ensure_primary_bank_account(&tx)?);
    }

    let payment_id = Uuid::new_v4().to_string();
    let pay_date = payload
        .payment_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| Local::now().format("%Y-%m-%d").to_string());

    let target_bill: Option<(f64, f64)> = if let Some(ref inv_id) = payload.invoice_id {
        let (total, paid, inv_type, inv_party_id, inv_status): (f64, f64, String, Option<String>, String) = tx
            .query_row(
                "SELECT total_amount, paid_amount, invoice_type, party_id, status FROM invoices WHERE id = ?1",
                params![inv_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(|_| "Selected purchase invoice does not exist".to_string())?;

        if inv_type != "PURCHASE" {
            return Err("Selected invoice is not a purchase bill".into());
        }
        if inv_party_id.as_deref() != Some(payload.party_id.as_str()) {
            return Err("Selected purchase invoice belongs to a different supplier".into());
        }
        if matches!(inv_status.as_str(), "RETURNED" | "CANCELLED") {
            return Err("Cannot settle a returned or cancelled purchase bill".into());
        }
        Some((total, paid))
    } else {
        None
    };

    let is_multi_bill_spill = target_bill
        .map(|(t, p)| payload.amount > (t - p).max(0.0) + 0.005)
        .unwrap_or(false);
    let stored_payment_invoice_id = if is_multi_bill_spill {
        None
    } else {
        payload.invoice_id.as_deref()
    };

    tx.execute(
        "INSERT INTO payments (id, invoice_id, party_id, party_name, amount,
                              payment_type, payment_method, payment_date, reference, notes, bank_account_id)
         VALUES (?1, ?2, ?3, ?4, ?5, 'OUT', ?6, ?7, ?8, ?9, ?10)",
        params![
            payment_id,
            stored_payment_invoice_id,
            payload.party_id,
            payload.party_name,
            payload.amount,
            payload.payment_method,
            pay_date,
            payload.reference,
            payload.notes,
            payload.bank_account_id.as_deref().unwrap_or(""),
        ],
    )
    .map_err(|e| e.to_string())?;

    // Paying vendor reduces our payable (in LynTerminal, vendor payables are negative so paying adds to current_balance)
    tx.execute(
        "UPDATE parties SET current_balance = current_balance + ?1 WHERE id = ?2",
        params![payload.amount, payload.party_id],
    )
    .map_err(|e| e.to_string())?;

    // Deduct from bank account for any bank/card/UPI/transfer tender, falling back to primary bank account
    if bank_part > 0.0 {
        if let Some(ref bid) = payload.bank_account_id {
            let updated = tx
                .execute(
                    "UPDATE bank_accounts SET current_balance = current_balance - ?1 WHERE id = ?2",
                    params![bank_part, bid],
                )
                .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err("Selected bank account does not exist".into());
            }
        } else {
            let primary_id = try_ensure_primary_bank_account(&tx)?;
            tx.execute(
                "UPDATE bank_accounts SET current_balance = ROUND(current_balance - ?1, 2) WHERE id = ?2",
                params![bank_part, primary_id],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    // Update specific purchase bill (capped at due, excess spills FIFO) OR FIFO-allocate across unpaid/partial PURCHASE bills
    if let (Some(inv_id), Some((total, paid))) = (&payload.invoice_id, target_bill) {

        let due = (total - paid).max(0.0);
        let alloc = payload.amount.min(due);
        let mut excess = payload.amount - alloc;

        if alloc > 0.005 {
            let new_paid = ((paid + alloc).min(total) * 100.0).round() / 100.0;
            let new_paid_cents = (new_paid * 100.0).round() as i64;
            let total_cents = (total * 100.0).round() as i64;
            let new_status = if new_paid_cents >= total_cents {
                "PAID"
            } else if new_paid_cents > 0 {
                "PARTIAL"
            } else {
                "UNPAID"
            };

            tx.execute(
                "UPDATE invoices SET paid_amount = ?1, status = ?2 WHERE id = ?3",
                params![new_paid, new_status, inv_id],
            )
            .map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT INTO bill_settlements (
                    id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    Uuid::new_v4().to_string(),
                    payment_id,
                    inv_id,
                    payload.party_id,
                    alloc,
                    pay_date,
                    payload.notes,
                ],
            ).map_err(|e| e.to_string())?;
        }

        if excess > 0.005 {
            let open_bills: Vec<(String, f64, f64)> = {
                let mut stmt = tx
                    .prepare(
                        "SELECT id, total_amount, paid_amount FROM invoices
                         WHERE party_id = ?1
                           AND id != ?2
                           AND invoice_type = 'PURCHASE'
                           AND status NOT IN ('PAID', 'RETURNED', 'CANCELLED')
                           AND (total_amount - paid_amount) >= 0.005
                         ORDER BY invoice_date ASC, created_at ASC",
                    )
                    .map_err(|e| e.to_string())?;

                stmt
                    .query_map(params![payload.party_id, inv_id], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?))
                    })
                    .map_err(|e| e.to_string())?
                    .collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
            };
            for (bill_id, total_amt, paid_amt) in open_bills {
                if excess <= 0.005 {
                    break;
                }
                let b_due = (total_amt - paid_amt).max(0.0);
                if b_due <= 0.005 {
                    continue;
                }
                let b_alloc = excess.min(b_due);
                let b_new_paid = ((paid_amt + b_alloc) * 100.0).round() / 100.0;
                let b_new_paid_cents = (b_new_paid * 100.0).round() as i64;
                let b_total_cents = (total_amt * 100.0).round() as i64;
                let b_new_status = if b_new_paid_cents >= b_total_cents { "PAID" } else { "PARTIAL" };
                tx.execute(
                    "UPDATE invoices SET paid_amount = ?1, status = ?2 WHERE id = ?3",
                    params![b_new_paid, b_new_status, bill_id],
                )
                .map_err(|e| e.to_string())?;
                tx.execute(
                    "INSERT INTO bill_settlements (
                        id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        Uuid::new_v4().to_string(),
                        payment_id,
                        bill_id,
                        payload.party_id,
                        b_alloc,
                        pay_date,
                        payload.notes,
                    ],
                ).map_err(|e| e.to_string())?;
                excess -= b_alloc;
            }
        }
    } else {
        let open_bills: Vec<(String, f64, f64)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, total_amount, paid_amount FROM invoices
                     WHERE party_id = ?1
                       AND invoice_type = 'PURCHASE'
                       AND status NOT IN ('PAID', 'RETURNED', 'CANCELLED')
                       AND ROUND((total_amount - paid_amount) * 100) > 0
                     ORDER BY invoice_date ASC, created_at ASC",
                )
                .map_err(|e| e.to_string())?;

            stmt
                .query_map(params![payload.party_id], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?))
                })
                .map_err(|e| e.to_string())?
                .collect::<rusqlite::Result<Vec<_>>>().map_err(|e| e.to_string())?
        };

        let mut remaining = payload.amount;
        for (bill_id, total_amt, paid_amt) in open_bills {
            if remaining <= 0.005 {
                break;
            }
            let due = (total_amt - paid_amt).max(0.0);
            if due <= 0.005 {
                continue;
            }
            let alloc = remaining.min(due);
            let new_paid = from_paise(to_paise(paid_amt + alloc));
            let new_status = if to_paise(new_paid) >= to_paise(total_amt) { "PAID" } else { "PARTIAL" };

            tx.execute(
                "UPDATE invoices SET paid_amount = ?1, status = ?2 WHERE id = ?3",
                params![new_paid, new_status, bill_id],
            )
            .map_err(|e| e.to_string())?;

            tx.execute(
                "INSERT INTO bill_settlements (
                    id, payment_id, invoice_id, party_id, settled_amount, settlement_date, notes
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    Uuid::new_v4().to_string(),
                    payment_id,
                    bill_id,
                    payload.party_id,
                    alloc,
                    pay_date,
                    payload.notes,
                ],
            ).map_err(|e| e.to_string())?;
            remaining -= alloc;
        }
    }

    DatabaseManager::log_audit(
        &tx,
        "PAYMENT_OUT",
        "PARTY",
        &payload.party_id,
        &format!("Paid supplier {} {:.2} via {}", payload.party_name, payload.amount, payload.payment_method),
    )
    .map_err(|e| e.to_string())?;
    record_idempotent_entity(&tx, idempotency_key, "SUPPLIER_PAYMENT", &payment_id, &Local::now().to_rfc3339())?;

    tx.commit().map_err(|e| e.to_string())?;
    Ok(true)
}

#[tauri::command]
pub fn pay_supplier_bill(
    payload: SupplierPaymentPayload,
    idempotency_key: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let res = pay_supplier_bill_with_idempotency_internal(&mut conn, payload, idempotency_key.as_deref())?;
    crate::notifications::wake();
    let _ = create_database_backup_internal(&conn);
    Ok(res)
}

// ----------------------------------------------------------------------------
// MONTHLY RECURRING BILLS (RENT, LOAN INTEREST, ELECTRICITY, SUBSCRIPTIONS)
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn list_recurring_bills(state: State<'_, Mutex<AppState>>) -> Result<Vec<RecurringBill>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    // Automatically cycle PAID recurring bills from prior months back to DUE at month rollover
    let current_ym = chrono::Local::now().format("%Y-%m").to_string();
    let _ = conn.execute(
        "UPDATE recurring_bills
         SET status = 'DUE'
         WHERE status = 'PAID'
           AND last_paid_date IS NOT NULL
           AND TRIM(last_paid_date) != ''
           AND substr(last_paid_date, 1, 7) < ?1",
        params![current_ym],
    );

    let mut stmt = conn
        .prepare(
            "SELECT id, title, category, due_day, estimated_amount, status,
                    last_paid_date, last_paid_amount, payment_method, notes, created_at
             FROM recurring_bills ORDER BY due_day ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok(RecurringBill {
                id: r.get(0)?,
                title: r.get(1)?,
                category: r.get(2)?,
                due_day: r.get(3)?,
                estimated_amount: r.get(4)?,
                status: r.get(5)?,
                last_paid_date: r.get(6)?,
                last_paid_amount: r.get(7)?,
                payment_method: r.get(8)?,
                notes: r.get(9)?,
                created_at: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut bills = Vec::new();
    for b in rows {
        bills.push(b.map_err(|e| e.to_string())?);
    }
    Ok(bills)
}

#[tauri::command]
pub fn save_recurring_bill(
    bill: RecurringBillPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<RecurringBill, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let id = match bill.id {
        Some(ref existing_id) if !existing_id.trim().is_empty() => existing_id.clone(),
        _ => {
            let next_rec = next_sequence_number(&conn, "recurring_bills", "id", "REC-");
            format!("REC-{:03}", next_rec)
        }
    };
    let clamped_due_day = bill.due_day.clamp(1, 31);

    let now = chrono::Local::now().to_rfc3339();

    conn.execute(
        "INSERT INTO recurring_bills (id, title, category, due_day, estimated_amount, status, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'DUE', ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
            title = excluded.title,
            category = excluded.category,
            due_day = excluded.due_day,
            estimated_amount = excluded.estimated_amount,
            notes = excluded.notes",
        params![
            id,
            bill.title.trim(),
            bill.category.trim(),
            clamped_due_day,
            bill.estimated_amount,
            bill.notes.trim(),
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        &conn,
        "SAVE",
        "RECURRING_BILL",
        &id,
        &format!("Saved recurring commitment {} (Due day {})", bill.title, bill.due_day),
    )
    .ok();

    conn.query_row(
        "SELECT id, title, category, due_day, estimated_amount, status,
                last_paid_date, last_paid_amount, payment_method, notes, created_at
         FROM recurring_bills WHERE id = ?1",
        params![id],
        |r| {
            Ok(RecurringBill {
                id: r.get(0)?,
                title: r.get(1)?,
                category: r.get(2)?,
                due_day: r.get(3)?,
                estimated_amount: r.get(4)?,
                status: r.get(5)?,
                last_paid_date: r.get(6)?,
                last_paid_amount: r.get(7)?,
                payment_method: r.get(8)?,
                notes: r.get(9)?,
                created_at: r.get(10)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_recurring_bill(
    id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    conn.execute("DELETE FROM recurring_bills WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(&conn, "DELETE", "RECURRING_BILL", &id, "Removed recurring bill").ok();
    Ok(true)
}

#[tauri::command]
pub fn pay_recurring_bill(
    payload: PayRecurringBillPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<RecurringBill, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    pay_recurring_bill_internal(&mut conn, payload)
}

pub fn pay_recurring_bill_internal(conn: &mut Connection, payload: PayRecurringBillPayload) -> Result<RecurringBill, String> {
    if payload.amount <= 0.0 || !payload.amount.is_finite() {
        return Err("Bill payment amount must be greater than zero.".into());
    }
    validate_explicit_payment_split(&payload.payment_source, payload.amount)?;

    let tx = conn.transaction().map_err(|e| e.to_string())?;

    // 1. Fetch the recurring bill details & enforce single payment per billing cycle
    let (title, category, status, last_paid_date): (String, String, String, Option<String>) = tx
        .query_row(
            "SELECT title, category, status, last_paid_date FROM recurring_bills WHERE id = ?1",
            params![payload.bill_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|e| format!("Recurring bill not found: {}", e))?;

    let effective_payment_date = if payload.payment_date.trim().is_empty() {
        Local::now().format("%Y-%m-%d").to_string()
    } else {
        payload.payment_date.trim().to_string()
    };
    let pay_ym: String = effective_payment_date.chars().take(7).collect();
    if status == "PAID"
        && let Some(ref lpd) = last_paid_date {
            let lpd_ym: String = lpd.chars().take(7).collect();
            if !pay_ym.is_empty() && lpd_ym == pay_ym {
                return Err(format!("'{}' is already marked PAID for {}. Wait until next cycle to pay again.", title, pay_ym));
            }
        }
    let already_settled_period: bool = !pay_ym.is_empty() && tx
        .query_row(
            "SELECT COUNT(*) > 0 FROM recurring_bill_payments WHERE bill_id = ?1 AND billing_period = ?2",
            params![payload.bill_id, pay_ym],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if already_settled_period {
        return Err(format!("'{}' has already been paid for period {}.", title, pay_ym));
    }

    // 2. Insert into official expenses table
    let exp_id = format!("EXP-REC-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    if !pay_ym.is_empty() {
        tx.execute(
            "INSERT INTO recurring_bill_payments (bill_id, billing_period, expense_id, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![payload.bill_id, pay_ym, exp_id, chrono::Local::now().to_rfc3339()],
        )
        .map_err(|_| format!("'{}' has already been paid for period {}.", title, pay_ym))?;
    }
    let note = if payload.reference.trim().is_empty() {
        format!("{}. Paid via {}", payload.notes, payload.payment_source)
    } else {
        format!("{}. Ref: {}. Paid via {}", payload.notes, payload.reference, payload.payment_source)
    };

    tx.execute(
        "INSERT INTO expenses (id, title, category, amount, payment_method, expense_date, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            exp_id,
            title,
            category,
            payload.amount,
            payload.payment_source,
            effective_payment_date,
            note,
            chrono::Local::now().to_rfc3339()
        ],
    )
    .map_err(|e| e.to_string())?;

    // 3. If paid via non-cash channel (Bank, UPI, Card, Transfer, etc.), deduct from target or primary bank account
    let (_, bank_part) = parse_payment_liquidity(&payload.payment_source, payload.amount);
    if bank_part > 0.0 {
        if let Some(ref bid) = payload.bank_account_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            tx.execute("UPDATE expenses SET bank_id=?1 WHERE id=?2", params![bid, exp_id]).map_err(|e| e.to_string())?;
            let updated = tx.execute(
                "UPDATE bank_accounts SET current_balance = ROUND(current_balance - ?1, 2) WHERE id = ?2",
                params![bank_part, bid],
            )
            .map_err(|e| e.to_string())?;
            if updated != 1 { return Err(format!("Bank account {} not found", bid)); }
        } else {
            let primary_id = try_ensure_primary_bank_account(&tx)?;
            tx.execute("UPDATE expenses SET bank_id=?1 WHERE id=?2", params![primary_id, exp_id]).map_err(|e| e.to_string())?;
            let updated = tx.execute(
                "UPDATE bank_accounts SET current_balance = ROUND(current_balance - ?1, 2) WHERE id = ?2",
                params![bank_part, primary_id],
            )
            .map_err(|e| e.to_string())?;
            if updated != 1 { return Err(format!("Bank account {} not found", primary_id)); }
        }
    }

    // 4. Update the recurring bill status
    tx.execute(
        "UPDATE recurring_bills SET
            status = 'PAID',
            last_paid_date = ?1,
            last_paid_amount = ?2,
            payment_method = ?3
         WHERE id = ?4",
        params![effective_payment_date, payload.amount, payload.payment_source, payload.bill_id],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        &tx,
        "PAY",
        "RECURRING_BILL",
        &payload.bill_id,
        &format!("Paid recurring bill {} for ${:.2} via {}", title, payload.amount, payload.payment_source),
    )
    .ok();

    tx.commit().map_err(|e| e.to_string())?;

    conn.query_row(
        "SELECT id, title, category, due_day, estimated_amount, status,
                last_paid_date, last_paid_amount, payment_method, notes, created_at
         FROM recurring_bills WHERE id = ?1",
        params![payload.bill_id],
        |r| {
            Ok(RecurringBill {
                id: r.get(0)?,
                title: r.get(1)?,
                category: r.get(2)?,
                due_day: r.get(3)?,
                estimated_amount: r.get(4)?,
                status: r.get(5)?,
                last_paid_date: r.get(6)?,
                last_paid_amount: r.get(7)?,
                payment_method: r.get(8)?,
                notes: r.get(9)?,
                created_at: r.get(10)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

// ----------------------------------------------------------------------------
// OWNER MODE: EMPLOYEE ATTENDANCE, WORK, SALARY & STATS
// ----------------------------------------------------------------------------

#[tauri::command]
pub fn list_employees(
    include_inactive: Option<bool>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<Employee>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let show_inactive = include_inactive.unwrap_or(false);

    let sql = if show_inactive {
        "SELECT id, name, role, phone, email, monthly_salary, salary_type, status, joining_date, notes, created_at
         FROM employees ORDER BY status ASC, name ASC"
    } else {
        "SELECT id, name, role, phone, email, monthly_salary, salary_type, status, joining_date, notes, created_at
         FROM employees WHERE status = 'ACTIVE' ORDER BY name ASC"
    };

    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map([], |r| {
            Ok(Employee {
                id: r.get(0)?,
                name: r.get(1)?,
                role: r.get(2)?,
                phone: r.get(3)?,
                email: r.get(4)?,
                monthly_salary: r.get(5)?,
                salary_type: r.get(6)?,
                status: r.get(7)?,
                joining_date: r.get(8)?,
                notes: r.get(9)?,
                created_at: r.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut emps = Vec::new();
    for emp in rows {
        emps.push(emp.map_err(|e| e.to_string())?);
    }
    Ok(emps)
}

#[tauri::command]
pub fn save_employee(
    employee: EmployeePayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<Employee, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    if employee.name.trim().is_empty() {
        return Err("Employee name is required.".into());
    }

    let id = match employee.id {
        Some(ref existing_id) if !existing_id.trim().is_empty() => existing_id.clone(),
        _ => {
            let next_emp = next_sequence_number(&conn, "employees", "id", "EMP-");
            format!("EMP-{:03}", next_emp)
        }
    };

    let now = chrono::Local::now().to_rfc3339();

    conn.execute(
        "INSERT INTO employees (id, name, role, phone, email, monthly_salary, salary_type, status, joining_date, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            role = excluded.role,
            phone = excluded.phone,
            email = excluded.email,
            monthly_salary = excluded.monthly_salary,
            salary_type = excluded.salary_type,
            status = excluded.status,
            joining_date = excluded.joining_date,
            notes = excluded.notes",
        params![
            id,
            employee.name.trim(),
            employee.role.trim(),
            employee.phone.trim(),
            employee.email.trim(),
            employee.monthly_salary,
            employee.salary_type.trim(),
            employee.status.trim(),
            employee.joining_date.trim(),
            employee.notes.trim(),
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        &conn,
        "SAVE",
        "EMPLOYEE",
        &id,
        &format!("Saved employee {} ({})", employee.name, employee.role),
    )
    .ok();

    conn.query_row(
        "SELECT id, name, role, phone, email, monthly_salary, salary_type, status, joining_date, notes, created_at
         FROM employees WHERE id = ?1",
        params![id],
        |r| {
            Ok(Employee {
                id: r.get(0)?,
                name: r.get(1)?,
                role: r.get(2)?,
                phone: r.get(3)?,
                email: r.get(4)?,
                monthly_salary: r.get(5)?,
                salary_type: r.get(6)?,
                status: r.get(7)?,
                joining_date: r.get(8)?,
                notes: r.get(9)?,
                created_at: r.get(10)?,
            })
        },
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_employee(
    id: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let sal_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM salary_payments WHERE employee_id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if sal_count > 0 {
        return Err(
            "Cannot delete staff member with historical salary payroll vouchers. Edit their status to INACTIVE instead to preserve payroll and expense integrity."
                .into(),
        );
    }

    conn.execute("DELETE FROM employee_attendance WHERE employee_id = ?1", params![id]).ok();
    conn.execute("DELETE FROM employees WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(&conn, "DELETE", "EMPLOYEE", &id, "Removed employee record").ok();
    Ok(true)
}

#[tauri::command]
pub fn record_attendance(
    payload: RecordAttendancePayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<EmployeeAttendance, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let (emp_name,): (String,) = conn
        .query_row(
            "SELECT name FROM employees WHERE id = ?1",
            params![payload.employee_id],
            |r| Ok((r.get(0)?,)),
        )
        .map_err(|e| format!("Employee not found: {}", e))?;

    let att_id = format!("ATT-{}-{}", payload.employee_id, payload.attendance_date);
    let now = chrono::Local::now().to_rfc3339();

    conn.execute(
        "INSERT INTO employee_attendance (id, employee_id, attendance_date, status, check_in, check_out, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(employee_id, attendance_date) DO UPDATE SET
            status = excluded.status,
            check_in = excluded.check_in,
            check_out = excluded.check_out,
            notes = excluded.notes",
        params![
            att_id,
            payload.employee_id,
            payload.attendance_date,
            payload.status,
            payload.check_in,
            payload.check_out,
            payload.notes,
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    Ok(EmployeeAttendance {
        id: att_id,
        employee_id: payload.employee_id,
        employee_name: emp_name,
        attendance_date: payload.attendance_date,
        status: payload.status,
        check_in: payload.check_in,
        check_out: payload.check_out,
        notes: payload.notes,
        created_at: now,
    })
}

#[tauri::command]
pub fn list_attendance(
    date: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<EmployeeAttendance>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let target_date = date.unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());

    let mut stmt = conn
        .prepare(
            "SELECT a.id, a.employee_id, e.name, a.attendance_date, a.status,
                    a.check_in, a.check_out, a.notes, a.created_at
             FROM employee_attendance a
             JOIN employees e ON a.employee_id = e.id
             WHERE a.attendance_date = ?1
             ORDER BY e.name ASC",
        )
        .map_err(|e| e.to_string())?;

    let rows = stmt
        .query_map(params![target_date], |r| {
            Ok(EmployeeAttendance {
                id: r.get(0)?,
                employee_id: r.get(1)?,
                employee_name: r.get(2)?,
                attendance_date: r.get(3)?,
                status: r.get(4)?,
                check_in: r.get(5)?,
                check_out: r.get(6)?,
                notes: r.get(7)?,
                created_at: r.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();
    for row in rows {
        list.push(row.map_err(|e| e.to_string())?);
    }
    Ok(list)
}

#[tauri::command]
pub fn pay_salary(
    payload: PaySalaryPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<SalaryPayment, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    pay_salary_internal(&mut conn, payload)
}

pub fn pay_salary_internal(
    conn: &mut Connection,
    payload: PaySalaryPayload,
) -> Result<SalaryPayment, String> {
    if payload.amount <= 0.0 || !payload.amount.is_finite() {
        return Err("Salary payment amount must be greater than zero.".into());
    }
    validate_explicit_payment_split(&payload.payment_source, payload.amount)?;
    if !payload.days_present.is_finite() || payload.days_present < 0.0 {
        return Err("Days present must be zero or a valid non-negative number.".into());
    }
    let month_start = chrono::NaiveDate::parse_from_str(&format!("{}-01", payload.for_month), "%Y-%m-%d")
        .map_err(|_| "Select a valid payroll month.".to_string())?;
    let next_month = month_start.checked_add_months(chrono::Months::new(1))
        .ok_or_else(|| "Select a valid payroll month.".to_string())?;
    let max_days = (next_month - month_start).num_days();
    if payload.days_present > max_days as f64 {
        return Err(format!("Days present cannot exceed {max_days} for the selected payroll month."));
    }
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    if let Some(existing_id) =
        lookup_idempotent_entity(&tx, payload.idempotency_key.as_deref(), "SALARY")?
    {
        return tx
            .query_row(
                "SELECT id, voucher_number, employee_id, employee_name, amount, payment_date,
                        payment_source, for_month, days_present, bonus, deductions, reference, notes, created_at
                 FROM salary_payments WHERE id = ?1",
                params![existing_id],
                |r| {
                    Ok(SalaryPayment {
                        id: r.get(0)?,
                        voucher_number: r.get(1)?,
                        employee_id: r.get(2)?,
                        employee_name: r.get(3)?,
                        amount: r.get(4)?,
                        payment_date: r.get(5)?,
                        payment_source: r.get(6)?,
                        for_month: r.get(7)?,
                        days_present: r.get(8)?,
                        bonus: r.get(9)?,
                        deductions: r.get(10)?,
                        reference: r.get(11)?,
                        notes: r.get(12)?,
                        created_at: r.get(13)?,
                    })
                },
            )
            .map_err(|e| format!("Failed loading existing salary voucher: {}", e));
    }

    let (emp_name,): (String,) = tx
        .query_row(
            "SELECT name FROM employees WHERE id = ?1",
            params![payload.employee_id],
            |r| Ok((r.get(0)?,)),
        )
        .map_err(|e| format!("Employee not found: {}", e))?;

    let valid_payment_date = validate_iso_date(&payload.payment_date, "Payment date")?;
    let next_sal_n = reserve_sequence_number(&tx, "salary_payments", "voucher_number", "SAL-")?;
    let voucher_number = format!("SAL-{:04}", next_sal_n);
    let payment_id = uuid::Uuid::new_v4().to_string();
    let now = chrono::Local::now().to_rfc3339();

    // 1. Record salary payment
    tx.execute(
        "INSERT INTO salary_payments (id, voucher_number, employee_id, employee_name, amount, payment_date, payment_source, for_month, days_present, bonus, deductions, reference, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            payment_id,
            voucher_number,
            payload.employee_id,
            emp_name,
            payload.amount,
            valid_payment_date,
            payload.payment_source,
            payload.for_month,
            payload.days_present,
            payload.bonus,
            payload.deductions,
            payload.reference,
            payload.notes,
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    // 2. Also record in expenses table under category "Payroll"
    let exp_id = format!("EXP-SAL-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    let expense_note = format!(
        "Staff salary payout for {} ({}) - Voucher #{}. Paid via {}",
        emp_name, payload.for_month, voucher_number, payload.payment_source
    );

    tx.execute(
        "INSERT INTO expenses (id, title, category, amount, payment_method, expense_date, notes, created_at)
         VALUES (?1, ?2, 'Payroll', ?3, ?4, ?5, ?6, ?7)",
        params![
            exp_id,
            format!("Salary: {}", emp_name),
            payload.amount,
            payload.payment_source,
            valid_payment_date,
            expense_note,
            now
        ],
    )
    .map_err(|e| e.to_string())?;

    // 3. If paid via non-cash channel (Bank/UPI/Transfer), debit bank account
    let (_, bank_part) = parse_payment_liquidity(&payload.payment_source, payload.amount);
    if bank_part > 0.0 {
        if let Some(ref bid) = payload.bank_account_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let updated = tx
                .execute(
                    "UPDATE bank_accounts SET current_balance = current_balance - ?1 WHERE id = ?2",
                    params![bank_part, bid],
                )
                .map_err(|e| e.to_string())?;
            if updated != 1 {
                return Err("Selected bank account does not exist".into());
            }
        } else {
            let primary_id = try_ensure_primary_bank_account(&tx)?;
            tx.execute(
                "UPDATE bank_accounts SET current_balance = ROUND(current_balance - ?1, 2) WHERE id = ?2",
                params![bank_part, primary_id],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    DatabaseManager::log_audit(
        &tx,
        "PAY_SALARY",
        "EMPLOYEE",
        &payload.employee_id,
        &format!("Disbursed salary of ${:.2} to {} for {} via {}", payload.amount, emp_name, payload.for_month, payload.payment_source),
    )
    .ok();

    record_idempotent_entity(
        &tx,
        payload.idempotency_key.as_deref(),
        "SALARY",
        &payment_id,
        &now,
    )?;

    tx.commit().map_err(|e| e.to_string())?;

    Ok(SalaryPayment {
        id: payment_id,
        voucher_number,
        employee_id: payload.employee_id,
        employee_name: emp_name,
        amount: payload.amount,
        payment_date: payload.payment_date,
        payment_source: payload.payment_source,
        for_month: payload.for_month,
        days_present: payload.days_present,
        bonus: payload.bonus,
        deductions: payload.deductions,
        reference: payload.reference,
        notes: payload.notes,
        created_at: now,
    })
}

#[tauri::command]
pub fn list_salary_payments(
    employee_id: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<SalaryPayment>, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    let filtered_eid = employee_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let sql = if filtered_eid.is_some() {
        "SELECT id, voucher_number, employee_id, employee_name, amount, payment_date,
                payment_source, for_month, days_present, bonus, deductions, reference, notes, created_at
         FROM salary_payments WHERE employee_id = ?1 ORDER BY rowid DESC"
    } else {
        "SELECT id, voucher_number, employee_id, employee_name, amount, payment_date,
                payment_source, for_month, days_present, bonus, deductions, reference, notes, created_at
         FROM salary_payments ORDER BY rowid DESC"
    };

    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<SalaryPayment> {
        Ok(SalaryPayment {
            id: r.get(0)?,
            voucher_number: r.get(1)?,
            employee_id: r.get(2)?,
            employee_name: r.get(3)?,
            amount: r.get(4)?,
            payment_date: r.get(5)?,
            payment_source: r.get(6)?,
            for_month: r.get(7)?,
            days_present: r.get(8)?,
            bonus: r.get(9)?,
            deductions: r.get(10)?,
            reference: r.get(11)?,
            notes: r.get(12)?,
            created_at: r.get(13)?,
        })
    };

    let mut payments = Vec::new();
    if let Some(eid) = filtered_eid {
        let rows = stmt.query_map(params![eid], map_row).map_err(|e| e.to_string())?;
        for p in rows {
            payments.push(p.map_err(|e| e.to_string())?);
        }
    } else {
        let rows = stmt.query_map([], map_row).map_err(|e| e.to_string())?;
        for p in rows {
            payments.push(p.map_err(|e| e.to_string())?);
        }
    }
    Ok(payments)
}

pub fn get_staff_stats_internal(conn: &Connection) -> Result<StaffSummaryStats, String> {
    let total_active_employees: i32 = conn
        .query_row(
            "SELECT COUNT(*) FROM employees WHERE status = 'ACTIVE'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let present_today: i32 = conn
        .query_row(
            "SELECT COUNT(*) FROM employee_attendance WHERE attendance_date = ?1 AND status IN ('PRESENT', 'HALF_DAY')",
            params![today],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let mut gross_monthly_payroll: f64 = 0.0;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT COALESCE(monthly_salary, 0.0), COALESCE(salary_type, 'MONTHLY')
         FROM employees WHERE status = 'ACTIVE'",
    )
        && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, f64>(0)?, r.get::<_, String>(1)?))) {
            for row in rows.flatten() {
                let (rate, salary_type) = row;
                let factor = match salary_type.trim().to_uppercase().as_str() {
                    "DAILY" => 26.0,
                    "WEEKLY" => 52.0 / 12.0,
                    "HOURLY" => 208.0, // 8 hours/day * 26 working days
                    _ => 1.0,          // MONTHLY
                };
                gross_monthly_payroll += rate * factor;
            }
        }

    let current_month = chrono::Local::now().format("%Y-%m").to_string();
    let (total_payroll_paid_this_month, base_payroll_paid_this_month): (f64, f64) = conn
        .query_row(
            "SELECT COALESCE(SUM(amount), 0.0),
                    COALESCE(SUM(MAX(0.0, amount - COALESCE(bonus, 0.0))), 0.0)
             FROM salary_payments WHERE for_month = ?1",
            params![current_month],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0.0, 0.0));

    // Bonuses do not reduce unpaid base salary due.
    let total_monthly_payroll_due = ((gross_monthly_payroll - base_payroll_paid_this_month).max(0.0) * 100.0).round() / 100.0;

    Ok(StaffSummaryStats {
        total_active_employees,
        present_today,
        total_monthly_payroll_due,
        total_payroll_paid_this_month,
    })
}

#[tauri::command]
pub fn get_staff_stats(state: State<'_, Mutex<AppState>>) -> Result<StaffSummaryStats, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    get_staff_stats_internal(&conn)
}

// ----------------------------------------------------------------------------
// OPENING CAPITAL & CURRENCY RESET (ZERO DATA CORRUPTION SAFETY)
// ----------------------------------------------------------------------------

pub fn update_opening_capital_internal(
    conn: &rusqlite::Connection,
    payload: OpeningCapitalPayload,
) -> Result<Settings, String> {
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    let (old_opening_bank, old_capital_bank): (f64, f64) = tx
        .query_row(
            "SELECT COALESCE(opening_bank, 0.0), COALESCE(capital_bank, 0.0) FROM settings WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("Failed loading current opening capital settings: {}", e))?;

    tx.execute(
        "UPDATE settings SET
            opening_cash = ?1,
            opening_bank = ?2,
            opening_balance_mode = ?3,
            capital_cash = ?4,
            capital_bank = ?5,
            capital_mode = ?6
         WHERE id = 1",
        params![
            payload.opening_cash,
            payload.opening_bank,
            payload.opening_balance_mode,
            payload.capital_cash,
            payload.capital_bank,
            payload.capital_mode,
        ],
    )
    .map_err(|e| e.to_string())?;

    // Sync primary operating bank account balance without clobbering secondary bank accounts
    let (_, cash_in_bank) = calculate_liquidity_internal(&tx)?;
    let bank_count: i64 = tx
        .query_row("SELECT COUNT(*) FROM bank_accounts", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;

    if bank_count == 0 {
        let now = chrono::Local::now().to_rfc3339();
        tx.execute(
            "INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
             VALUES ('BANK-PRIMARY', 'Primary Operating Account', 'Commercial Bank', '0001', ?1, 1, ?2)",
            params![cash_in_bank, now],
        )
        .map_err(|e| e.to_string())?;
    } else if bank_count == 1 {
        tx.execute(
            "UPDATE bank_accounts SET current_balance = ROUND(?1, 2) WHERE is_primary = 1",
            params![cash_in_bank],
        )
        .map_err(|e| e.to_string())?;
    } else {
        let bank_delta = (payload.opening_bank + payload.capital_bank) - (old_opening_bank + old_capital_bank);
        if bank_delta.abs() > 0.001 {
            let updated = tx
                .execute(
                    "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE is_primary = 1",
                    params![bank_delta],
                )
                .map_err(|e| e.to_string())?;
            if updated == 0 {
                tx.execute(
                    "UPDATE bank_accounts SET current_balance = ROUND(current_balance + ?1, 2) WHERE id = (SELECT id FROM bank_accounts ORDER BY created_at ASC LIMIT 1)",
                    params![bank_delta],
                )
                .map_err(|e| e.to_string())?;
            }
        }
    }

    DatabaseManager::log_audit(
        &tx,
        "UPDATE",
        "CAPITAL",
        "1",
        &format!(
            "Configured opening balances: Cash {:.2}, Bank {:.2} (Mode: {}), Capital: Cash {:.2}, Bank {:.2} (Mode: {})",
            payload.opening_cash, payload.opening_bank, payload.opening_balance_mode,
            payload.capital_cash, payload.capital_bank, payload.capital_mode
        ),
    )
    .map_err(|e| e.to_string())?;
    let updated_settings = get_settings_internal(&tx)?;
    tx.commit().map_err(|e| e.to_string())?;
    Ok(updated_settings)
}

#[tauri::command]
pub fn update_opening_capital(
    payload: OpeningCapitalPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<Settings, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    update_opening_capital_internal(&conn, payload)
}

pub fn default_tax_profile_for_currency(currency_code: &str) -> (&'static str, &'static str, f64, &'static str) {
    match currency_code.trim().to_uppercase().as_str() {
        "INR" => ("INDIA_GST", "GST", 18.0, "INCLUSIVE"),
        "EUR" | "GBP" => ("EU_UK_VAT", "VAT", 20.0, "INCLUSIVE"),
        "JPY" => ("JAPAN_JCT", "Consumption Tax", 10.0, "INCLUSIVE"),
        "AED" => ("CUSTOM", "VAT", 5.0, "EXCLUSIVE"),
        "AUD" => ("CUSTOM", "GST", 10.0, "INCLUSIVE"),
        "SGD" => ("CUSTOM", "GST", 9.0, "EXCLUSIVE"),
        "CAD" => ("CUSTOM", "GST / HST", 13.0, "EXCLUSIVE"),
        "CHF" => ("CUSTOM", "VAT", 8.1, "INCLUSIVE"),
        "PHP" => ("CUSTOM", "VAT", 12.0, "INCLUSIVE"),
        "THB" => ("CUSTOM", "VAT", 7.0, "INCLUSIVE"),
        "USD" => ("US_SALES_TAX", "Sales Tax", 8.25, "EXCLUSIVE"),
        _ => ("CUSTOM", "Sales Tax", 5.0, "EXCLUSIVE"),
    }
}

pub fn switch_currency_and_reset_data_internal(
    conn: &mut Connection,
    payload: SwitchCurrencyPayload,
) -> Result<Settings, String> {
    #[cfg(target_os = "windows")]
    if !payload.new_currency_code.trim().eq_ignore_ascii_case("INR") {
        return Err("LynTerminal Windows Edition operates exclusively in INR (₹) with India GST billing.".into());
    }

    let tx = conn.transaction().map_err(|e| e.to_string())?;

    // Clear all financial transactions to prevent mixed-currency corruption
    tx.execute_batch(
        "DELETE FROM notification_events;
         DELETE FROM supplier_credit_schedules;
         DELETE FROM inventory_cost_events;
         DELETE FROM operation_idempotency;
         DELETE FROM recurring_bill_payments;
         DELETE FROM bill_settlements;
         DELETE FROM gst_invoice_items;
         DELETE FROM gst_invoices;
         DELETE FROM invoice_items;
         DELETE FROM invoices;
         DELETE FROM payments;
         DELETE FROM expenses;
         DELETE FROM stock_movements;
         DELETE FROM cash_closings;
         DELETE FROM purchase_orders;
         DELETE FROM estimate_items;
         DELETE FROM estimates;
         DELETE FROM purchase_return_items;
         DELETE FROM purchase_returns;
         DELETE FROM salary_payments;
         DELETE FROM employee_attendance;
         DELETE FROM cash_bank_transfers;
         DELETE FROM deposits;
         DELETE FROM loan_transactions;
         DELETE FROM business_loans;
         DELETE FROM recurring_bills;
         DELETE FROM bank_accounts;"
    ).map_err(|e| e.to_string())?;

    // Reset customer & supplier balances to 0
    tx.execute("UPDATE parties SET current_balance = 0.0, opening_balance = 0.0", []).map_err(|e| e.to_string())?;

    // If preserve_catalog is false, clear products too
    if !payload.preserve_catalog {
        tx.execute("DELETE FROM gst_items", []).map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM items", []).map_err(|e| e.to_string())?;
    }

    let (tax_preset, tax_name, default_tax_rate, tax_mode) =
        default_tax_profile_for_currency(&payload.new_currency_code);

    // Update settings with new currency, regional tax defaults, and reset opening/capital balances
    tx.execute(
        "UPDATE settings SET currency_code = ?1, currency_symbol = ?2, tax_preset = ?3, tax_name = ?4, default_tax_rate = ?5, tax_mode = ?6, opening_cash = 0.0, opening_bank = 0.0, capital_cash = 0.0, capital_bank = 0.0 WHERE id = 1",
        params![
            payload.new_currency_code.trim(),
            payload.new_currency_symbol.trim(),
            tax_preset,
            tax_name,
            default_tax_rate,
            tax_mode
        ],
    )
    .map_err(|e| e.to_string())?;

    // Sync GST module enablement with INR vs non-INR currency
    let is_inr = payload.new_currency_code.trim().eq_ignore_ascii_case("INR");
    tx.execute(
        "UPDATE gst_settings SET is_enabled = ?1 WHERE id = 1",
        params![if is_inr { 1 } else { 0 }],
    )
    .ok();

    DatabaseManager::log_audit(
        &tx,
        "RESET_SWITCH_CURRENCY",
        "SYSTEM",
        "1",
        &format!("Switched operating currency to {} ({}) with fresh data reset", payload.new_currency_code, payload.new_currency_symbol),
    )
    .ok();

    tx.commit().map_err(|e| e.to_string())?;

    get_settings_internal(conn)
}

#[tauri::command]
pub fn switch_currency_and_reset_data(
    payload: SwitchCurrencyPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<Settings, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let mut conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;

    // 1. Perform automated safety backup before clearing anything
    let _ = create_database_backup_internal(&conn);

    switch_currency_and_reset_data_internal(&mut conn, payload)
}

// ----------------------------------------------------------------------------
// AUTH, SECURITY & ONBOARDING COMMANDS
// ----------------------------------------------------------------------------

const PBKDF2_PREFIX: &str = "$pbkdf2-sha256$";
const PBKDF2_ITERATIONS: u32 = 100_000;
const MAX_AUTH_ATTEMPTS_BEFORE_LOCKOUT: i32 = 5;

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff: usize = a.len() ^ b.len();
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= (x ^ y) as usize;
    }
    diff == 0
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        key_block[..32].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut i_key_pad = [0x36u8; 64];
    let mut o_key_pad = [0x5cu8; 64];
    for i in 0..64 {
        i_key_pad[i] ^= key_block[i];
        o_key_pad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(i_key_pad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(o_key_pad);
    outer.update(inner_hash);
    let outer_hash = outer.finalize();

    let mut out = [0u8; 32];
    out.copy_from_slice(&outer_hash);
    out
}

pub fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dk_len);
    let mut block_idx: u32 = 1;
    let iters = iterations.max(1);
    while out.len() < dk_len {
        let mut salt_block = Vec::with_capacity(salt.len() + 4);
        salt_block.extend_from_slice(salt);
        salt_block.extend_from_slice(&block_idx.to_be_bytes());

        let mut u = hmac_sha256(password, &salt_block);
        let mut t = u;
        for _ in 1..iters {
            u = hmac_sha256(password, &u);
            for k in 0..32 {
                t[k] ^= u[k];
            }
        }
        out.extend_from_slice(&t);
        block_idx += 1;
    }
    out.truncate(dk_len);
    out
}

fn legacy_sha256_hash(password: &str, salt: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(password.as_bytes());
    hasher.update(salt.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn compute_password_hash(password: &str, salt: &str) -> String {
    let dk = pbkdf2_hmac_sha256(password.as_bytes(), salt.as_bytes(), PBKDF2_ITERATIONS, 32);
    format!("{}{}${}", PBKDF2_PREFIX, PBKDF2_ITERATIONS, hex::encode(dk))
}

/// Verifies entered password against stored hash (supporting PBKDF2 and legacy single-SHA256)
/// using constant-time byte comparisons. Returns `(matched, needs_pbkdf2_upgrade)`.
pub fn verify_password_hash(password: &str, salt: &str, stored_hash: &str) -> (bool, bool) {
    if stored_hash.trim().is_empty() {
        return (false, false);
    }
    if let Some(rest) = stored_hash.strip_prefix(PBKDF2_PREFIX) {
        if let Some((iter_str, expected_hex)) = rest.split_once('$')
            && let Ok(iters) = iter_str.parse::<u32>()
            && iters > 0
        {
            let dk = pbkdf2_hmac_sha256(password.as_bytes(), salt.as_bytes(), iters, 32);
            let computed_hex = hex::encode(dk);
            let matched = constant_time_eq(computed_hex.as_bytes(), expected_hex.as_bytes());
            return (matched, matched && iters < PBKDF2_ITERATIONS);
        }
        return (false, false);
    }
    let legacy = legacy_sha256_hash(password, salt);
    let matched = constant_time_eq(legacy.as_bytes(), stored_hash.as_bytes());
    (matched, matched)
}

static AUTH_LOCKOUT_INSTANTS: Mutex<[Option<std::time::Instant>; 2]> = Mutex::new([None, None]);

fn scope_index(scope: &str) -> usize {
    if scope == "REC" { 1 } else { 0 }
}

fn hash_recovery_code(raw_code: &str) -> String {
    let norm = normalize_key(raw_code);
    let salt = Uuid::new_v4().to_string();
    let dk = pbkdf2_hmac_sha256(norm.as_bytes(), salt.as_bytes(), PBKDF2_ITERATIONS, 32);
    format!("{}{}${}${}", PBKDF2_PREFIX, PBKDF2_ITERATIONS, salt, hex::encode(dk))
}

/// Verifies entered recovery code against either a salted PBKDF2 hash
/// (`$pbkdf2-sha256$<iters>$<salt>$<hex>`) or a legacy plaintext row.
/// Returns `(matched, needs_pbkdf2_upgrade)`.
fn verify_recovery_code(entered: &str, stored: &str) -> (bool, bool) {
    let norm_entered = normalize_key(entered);
    if norm_entered.is_empty() || stored.trim().is_empty() {
        return (false, false);
    }
    if let Some(rest) = stored.strip_prefix(PBKDF2_PREFIX) {
        let mut parts = rest.splitn(3, '$');
        if let (Some(iter_str), Some(salt), Some(expected_hex)) =
            (parts.next(), parts.next(), parts.next())
            && let Ok(iters) = iter_str.parse::<u32>()
            && iters > 0
            && !salt.is_empty()
        {
            let dk = pbkdf2_hmac_sha256(norm_entered.as_bytes(), salt.as_bytes(), iters, 32);
            let computed_hex = hex::encode(dk);
            let matched = constant_time_eq(computed_hex.as_bytes(), expected_hex.as_bytes());
            return (matched, matched && iters < PBKDF2_ITERATIONS);
        }
        return (false, false);
    }
    let norm_stored = normalize_key(stored);
    if norm_stored.is_empty() {
        return (false, false);
    }
    let matched = constant_time_eq(norm_entered.as_bytes(), norm_stored.as_bytes());
    (matched, matched)
}

pub fn validate_pin_rule(pin: &str) -> Result<(), String> {
    let len = pin.chars().count();
    if !(4..=32).contains(&len) {
        return Err("PIN must be 4-7 digits or a passphrase of 8-32 characters".into());
    }
    if len <= 7 && !pin.chars().all(|c| c.is_ascii_digit()) {
        return Err("PIN under 8 characters must contain only numeric digits".into());
    }
    if pin.chars().any(|c| c.is_control()) {
        return Err("Passphrase cannot contain control characters".into());
    }
    Ok(())
}

fn check_auth_throttle_for_scope(conn: &Connection, scope: &str) -> Result<i32, String> {
    let (failed_attempts, lockout_until): (i32, String) = if scope == "REC" {
        conn.query_row(
            "SELECT COALESCE(rec_failed_attempts, 0), COALESCE(rec_lockout_until, '') FROM app_auth WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("Failed reading recovery throttle state: {}", e))?
    } else {
        conn.query_row(
            "SELECT COALESCE(failed_attempts, 0), COALESCE(lockout_until, '') FROM app_auth WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|e| format!("Failed reading PIN throttle state: {}", e))?
    };

    // Monotonic guard blocks wall-clock rollback bypass within the same process session
    // when the persisted lockout row itself is active (prevents cross-DB leak in tests).
    let raw = lockout_until.trim();
    if !raw.is_empty()
        && let Ok(guard) = AUTH_LOCKOUT_INSTANTS.lock()
        && let Some(until_instant) = guard[scope_index(scope)]
    {
        let now_instant = std::time::Instant::now();
        if now_instant < until_instant {
            let remaining = (until_instant - now_instant).as_secs().max(1);
            return Err(format!(
                "Too many failed attempts. Workstation unlock throttled for {} seconds.",
                remaining
            ));
        }
    }

    if !raw.is_empty() {
        let (legacy_scope, ts_str) = if let Some((s, t)) = raw.split_once('|') {
            (Some(s), t)
        } else {
            (None, raw)
        };
        let scope_matches = legacy_scope.map(|s| s == scope).unwrap_or(true);
        if scope_matches && let Ok(until) = chrono::DateTime::parse_from_rfc3339(ts_str) {
            let now = Local::now().fixed_offset();
            if now < until {
                let remaining = (until - now).num_seconds().max(1);
                return Err(format!(
                    "Too many failed attempts. Try again in {} seconds.",
                    remaining
                ));
            }
        }
    }
    Ok(failed_attempts)
}

fn record_failed_auth_attempt(
    conn: &Connection,
    current_attempts: i32,
    scope: &str,
) -> Result<String, String> {
    let new_attempts = current_attempts.saturating_add(1);
    let is_rec = scope == "REC";
    if new_attempts >= MAX_AUTH_ATTEMPTS_BEFORE_LOCKOUT {
        let exponent = ((new_attempts - MAX_AUTH_ATTEMPTS_BEFORE_LOCKOUT) as u32).min(4);
        let cooldown_secs = (30i64 * (1i64 << exponent)).min(300);
        let until_str = format!(
            "{}|{}",
            scope,
            (Local::now() + chrono::Duration::seconds(cooldown_secs)).to_rfc3339()
        );
        if is_rec {
            conn.execute(
                "UPDATE app_auth SET rec_failed_attempts = ?1, rec_lockout_until = ?2 WHERE id = 1",
                params![new_attempts, until_str],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE app_auth SET failed_attempts = ?1, lockout_until = ?2 WHERE id = 1",
                params![new_attempts, until_str],
            )
            .map_err(|e| e.to_string())?;
        }
        if let Ok(mut guard) = AUTH_LOCKOUT_INSTANTS.lock() {
            guard[scope_index(scope)] =
                Some(std::time::Instant::now() + std::time::Duration::from_secs(cooldown_secs as u64));
        }
        Ok(format!(
            "Too many failed attempts. Workstation unlock throttled for {} seconds.",
            cooldown_secs
        ))
    } else {
        if is_rec {
            conn.execute(
                "UPDATE app_auth SET rec_failed_attempts = ?1 WHERE id = 1",
                params![new_attempts],
            )
            .map_err(|e| e.to_string())?;
        } else {
            conn.execute(
                "UPDATE app_auth SET failed_attempts = ?1 WHERE id = 1",
                params![new_attempts],
            )
            .map_err(|e| e.to_string())?;
        }
        let remaining = MAX_AUTH_ATTEMPTS_BEFORE_LOCKOUT - new_attempts;
        Ok(format!(
            "Incorrect PIN/passphrase ({} attempt{} remaining before temporary lockout).",
            remaining,
            if remaining == 1 { "" } else { "s" }
        ))
    }
}

fn clear_auth_failures(conn: &Connection) {
    if let Ok(mut guard) = AUTH_LOCKOUT_INSTANTS.lock() {
        *guard = [None, None];
    }
    let _ = conn.execute(
        "UPDATE app_auth
         SET failed_attempts = 0,
             lockout_until = '',
             rec_failed_attempts = 0,
             rec_lockout_until = ''
         WHERE id = 1",
        [],
    );
}

fn verify_stored_pin_and_throttle(conn: &Connection, entered_pin: &str) -> Result<String, String> {
    let current_fails = check_auth_throttle_for_scope(conn, "PIN")?;
    let (username, stored_hash, salt) = conn
        .query_row(
            "SELECT username, password_hash, password_salt FROM app_auth WHERE id = 1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
        )
        .map_err(|e| format!("Auth record not found: {}", e))?;

    if stored_hash.trim().is_empty() {
        return Err("No PIN is currently configured.".into());
    }

    let (matched, needs_upgrade) = verify_password_hash(entered_pin, &salt, &stored_hash);
    if !matched {
        let msg = record_failed_auth_attempt(conn, current_fails, "PIN")?;
        return Err(msg);
    }

    if needs_upgrade {
        let new_salt = Uuid::new_v4().to_string();
        let new_hash = compute_password_hash(entered_pin, &new_salt);
        conn.execute(
            "UPDATE app_auth
             SET password_hash = ?1,
                 password_salt = ?2,
                 failed_attempts = 0,
                 lockout_until = '',
                 rec_failed_attempts = 0,
                 rec_lockout_until = ''
             WHERE id = 1",
            params![new_hash, new_salt],
        )
        .map_err(|e| e.to_string())?;
    } else {
        clear_auth_failures(conn);
    }

    Ok(username)
}

fn normalize_key(code: &str) -> String {
    code.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()
}

pub fn get_auth_state_internal(conn: &Connection) -> Result<AuthState, String> {
    let row = conn.query_row(
        "SELECT username, password_hash, is_setup_completed, is_locked FROM app_auth WHERE id = 1",
        [],
        |r| {
            let username: String = r.get(0)?;
            let password_hash: String = r.get(1)?;
            let is_setup_completed: i32 = r.get(2)?;
            let is_locked: i32 = r.get(3)?;
            Ok((username, password_hash, is_setup_completed == 1, is_locked == 1))
        },
    );

    match row {
        Ok((username, hash, setup_done, locked)) => {
            let has_account = !hash.trim().is_empty();
            Ok(AuthState {
                is_setup_completed: setup_done,
                is_locked: locked,
                username: if username.is_empty() { "admin".into() } else { username },
                has_account,
            })
        }
        Err(_) => Ok(AuthState {
            is_setup_completed: false,
            is_locked: false,
            username: "admin".into(),
            has_account: false,
        }),
    }
}

#[tauri::command]
pub fn get_auth_state(state: State<'_, Mutex<AppState>>) -> Result<AuthState, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    get_auth_state_internal(&conn)
}

pub fn complete_setup_internal(conn: &Connection, payload: SetupPayload) -> Result<bool, String> {
    let already_setup: bool = conn
        .query_row(
            "SELECT COALESCE(is_setup_completed, 0) FROM app_auth WHERE id = 1",
            [],
            |r| Ok(r.get::<_, i32>(0)? == 1),
        )
        .unwrap_or(false);
    if already_setup {
        return Err("Initial setup has already been completed. Use Settings or Recovery Key to update credentials.".into());
    }

    let raw_username = payload.username.trim();
    let username = if raw_username.is_empty() { "admin" } else { raw_username };
    let pwd = payload.password.trim();
    let recovery_code = payload.recovery_code.trim();

    let (hash, salt, stored_code) = if pwd.is_empty() {
        // App lock skipped by user during onboarding
        (String::new(), String::new(), String::new())
    } else {
        validate_pin_rule(pwd)?;
        if recovery_code.is_empty() {
            return Err("Recovery code cannot be empty when app lock is configured".into());
        }
        let s = Uuid::new_v4().to_string();
        let h = compute_password_hash(pwd, &s);
        let hashed_recovery = hash_recovery_code(recovery_code);
        (h, s, hashed_recovery)
    };

    let now = Local::now().to_rfc3339();

    conn.execute(
        "UPDATE app_auth
         SET username = ?1,
             password_hash = ?2,
             password_salt = ?3,
             recovery_code = ?4,
             is_setup_completed = 1,
             is_locked = 0,
             failed_attempts = 0,
             lockout_until = '',
             rec_failed_attempts = 0,
             rec_lockout_until = '',
             created_at = ?5,
             last_login_at = ?5
         WHERE id = 1",
        params![username, hash, salt, stored_code, now],
    )
    .map_err(|e| format!("Failed to update auth table: {}", e))?;

    // Update settings with business name and platform currency rules
    let b_name = payload.business_name.trim();
    if !b_name.is_empty() {
        let tagline = payload.tagline.unwrap_or_else(|| "Retail, Wholesale & Cafe Management".into());
        #[cfg(target_os = "windows")]
        let (currency_symbol, currency_code) = ("₹".to_string(), "INR".to_string());
        #[cfg(not(target_os = "windows"))]
        let (currency_symbol, currency_code) = (
            payload.currency_symbol.unwrap_or_else(|| "$".into()),
            payload.currency_code.unwrap_or_else(|| "USD".into()),
        );
        let is_inr = currency_code.trim().eq_ignore_ascii_case("INR");
        let (tax_preset, tax_name, default_tax_rate, tax_mode) = if is_inr && !payload.gst_registered {
            ("NO_TAX", "Tax", 0.0, "INCLUSIVE")
        } else {
            default_tax_profile_for_currency(&currency_code)
        };

        conn.execute(
            "UPDATE settings
             SET business_name = ?1,
                 tagline = ?2,
                 currency_symbol = ?3,
                 currency_code = ?4,
                 tax_preset = ?5,
                 tax_name = ?6,
                 default_tax_rate = ?7,
                 tax_mode = ?8,
                 show_tax_on_invoice = ?9
             WHERE id = 1",
            params![
                b_name,
                tagline,
                currency_symbol,
                currency_code,
                tax_preset,
                tax_name,
                default_tax_rate,
                tax_mode,
                if !is_inr || payload.gst_registered { 1 } else { 0 }
            ],
        )
        .map_err(|e| format!("Failed to update settings during onboarding: {}", e))?;

        // Sync INR vs global GST suite state unambiguously during onboarding
        conn.execute(
            "UPDATE gst_settings SET is_enabled = ?1, updated_at = ?2 WHERE id = 1",
            params![if is_inr && payload.gst_registered { 1 } else { 0 }, now],
        )
        .ok();

        // Sync fresh store identity to GST profile if it only contains seeded placeholder values
        conn.execute(
            "UPDATE gst_settings
             SET legal_name = ?1,
                 trade_name = ?1,
                 gstin = '',
                 pan = '',
                 bank_name = '',
                 bank_account_no = '',
                 bank_ifsc = '',
                 bank_branch = '',
                 upi_id = '',
                 updated_at = ?2
             WHERE id = 1
               AND (TRIM(COALESCE(legal_name, '')) = ''
                    OR gstin IN ('27AABCU9603R1ZN', '27AABCU9603R1ZM')
                    OR legal_name = 'LynTerminal India Enterprises Pvt Ltd')",
            params![b_name, now],
        )
        .ok();
    }

    DatabaseManager::log_audit(
        conn,
        "SETUP_COMPLETED",
        "AUTH",
        username,
        &format!("Initial setup wizard completed for administrator '{}'", username),
    )
    .ok();

    Ok(true)
}

#[tauri::command]
pub fn complete_setup(
    payload: SetupPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    complete_setup_internal(&conn, payload)
}

pub fn verify_unlock_password_internal(conn: &Connection, password: &str) -> Result<bool, String> {
    let username = verify_stored_pin_and_throttle(conn, password)?;

    let now = Local::now().to_rfc3339();
    conn.execute(
        "UPDATE app_auth SET is_locked = 0, last_login_at = ?1 WHERE id = 1",
        params![now],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        conn,
        "APP_UNLOCKED",
        "AUTH",
        &username,
        "LynTerminal unlocked with verified 4-digit PIN",
    )
    .ok();

    Ok(true)
}

#[tauri::command]
pub fn verify_unlock_password(
    password: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    verify_unlock_password_internal(&conn, &password).inspect(|_| crate::notifications::wake())
}

pub fn set_app_locked_internal(conn: &Connection, locked: bool) -> Result<bool, String> {
    if !locked {
        let stored_hash: String = conn
            .query_row("SELECT COALESCE(password_hash, '') FROM app_auth WHERE id = 1", [], |r| r.get(0))
            .map_err(|e| format!("Could not verify workstation lock state: {e}"))?;
        if !stored_hash.trim().is_empty() {
            return Err("A 4-digit PIN is active. Unlock via verified PIN.".into());
        }
    }

    let val = if locked { 1 } else { 0 };
    conn.execute("UPDATE app_auth SET is_locked = ?1 WHERE id = 1", params![val])
        .map_err(|e| e.to_string())?;

    if locked {
        DatabaseManager::log_audit(
            conn,
            "APP_LOCKED",
            "AUTH",
            "SYSTEM",
            "LynTerminal locked by user request or shortcut",
        )
        .ok();
    }

    Ok(true)
}

#[tauri::command]
pub fn set_app_locked(
    locked: bool,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    set_app_locked_internal(&conn, locked).inspect(|_| crate::notifications::wake())
}

pub fn reset_password_with_recovery_code_internal(
    conn: &Connection,
    recovery_code: &str,
    new_password: &str,
) -> Result<bool, String> {
    let current_fails = check_auth_throttle_for_scope(conn, "REC")?;
    validate_pin_rule(new_password)?;

    let (username, stored_code) = conn
        .query_row(
            "SELECT username, recovery_code FROM app_auth WHERE id = 1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .map_err(|e| format!("Failed to read auth state: {}", e))?;

    let (matched, _needs_upgrade) = verify_recovery_code(recovery_code, &stored_code);
    if !matched {
        let msg = record_failed_auth_attempt(conn, current_fails, "REC")?;
        return Err(if msg.contains("Too many failed attempts") {
            msg
        } else {
            "Invalid recovery key. Please check the key you recorded.".into()
        });
    }

    let new_salt = Uuid::new_v4().to_string();
    let new_hash = compute_password_hash(new_password, &new_salt);
    let now = Local::now().to_rfc3339();
    // Upgrade legacy plaintext recovery codes to PBKDF2 transparently on verified use.
    let updated_recovery = if stored_code.starts_with(PBKDF2_PREFIX) {
        stored_code
    } else {
        hash_recovery_code(recovery_code)
    };
    if let Ok(mut guard) = AUTH_LOCKOUT_INSTANTS.lock() {
        *guard = [None, None];
    }

    conn.execute(
        "UPDATE app_auth
         SET password_hash = ?1,
             password_salt = ?2,
             recovery_code = ?4,
             is_locked = 0,
             failed_attempts = 0,
             lockout_until = '',
             rec_failed_attempts = 0,
             rec_lockout_until = '',
             last_login_at = ?3
         WHERE id = 1",
        params![new_hash, new_salt, now, updated_recovery],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        conn,
        "PASSWORD_RESET",
        "AUTH",
        &username,
        "Master PIN reset successfully via recovery key",
    )
    .ok();

    Ok(true)
}

#[tauri::command]
pub fn reset_password_with_recovery_code(
    recovery_code: String,
    new_password: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    reset_password_with_recovery_code_internal(&conn, &recovery_code, &new_password)
}

pub fn change_password_internal(
    conn: &Connection,
    current_password: &str,
    new_password: &str,
) -> Result<bool, String> {
    validate_pin_rule(new_password)?;

    let (username, stored_hash, stored_recovery) = conn
        .query_row(
            "SELECT username, password_hash, recovery_code FROM app_auth WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2).unwrap_or_default(),
                ))
            },
        )
        .map_err(|e| format!("Auth record not found: {}", e))?;

    if !stored_hash.trim().is_empty() {
        verify_stored_pin_and_throttle(conn, current_password)?;
    }

    let new_salt = Uuid::new_v4().to_string();
    let new_hash = compute_password_hash(new_password, &new_salt);

    // Ensure hashed recovery code exists so recovery reset always works
    let recovery_to_save = if stored_recovery.trim().is_empty() {
        let raw = Uuid::new_v4().simple().to_string().to_uppercase();
        let plain = format!("LYN-{}-{}-{}-{}", &raw[0..4], &raw[4..8], &raw[8..12], &raw[12..14]);
        hash_recovery_code(&plain)
    } else if !stored_recovery.starts_with(PBKDF2_PREFIX) {
        hash_recovery_code(&stored_recovery)
    } else {
        stored_recovery
    };

    conn.execute(
        "UPDATE app_auth
         SET password_hash = ?1,
             password_salt = ?2,
             recovery_code = ?3,
             failed_attempts = 0,
             lockout_until = '',
             rec_failed_attempts = 0,
             rec_lockout_until = ''
         WHERE id = 1",
        params![new_hash, new_salt, recovery_to_save],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        conn,
        "PASSWORD_CHANGED",
        "AUTH",
        &username,
        "4-digit lock PIN configured from Settings",
    )
    .ok();

    Ok(true)
}

#[tauri::command]
pub fn change_password(
    current_password: String,
    new_password: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    change_password_internal(&conn, &current_password, &new_password)
}

pub fn disable_password_internal(conn: &Connection, current_password: &str) -> Result<bool, String> {
    let (username, stored_hash) = conn
        .query_row(
            "SELECT username, password_hash FROM app_auth WHERE id = 1",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .map_err(|e| format!("Auth record not found: {}", e))?;

    if !stored_hash.trim().is_empty() {
        verify_stored_pin_and_throttle(conn, current_password)?;
    }

    conn.execute(
        "UPDATE app_auth
         SET password_hash = '',
             password_salt = '',
             is_locked = 0,
             failed_attempts = 0,
             lockout_until = '',
             rec_failed_attempts = 0,
             rec_lockout_until = ''
         WHERE id = 1",
        [],
    )
    .map_err(|e| e.to_string())?;

    DatabaseManager::log_audit(
        conn,
        "PASSWORD_DISABLED",
        "AUTH",
        &username,
        "4-digit lock PIN disabled; reverted to 1-click lock",
    )
    .ok();

    Ok(true)
}

#[tauri::command]
pub fn disable_password(
    current_password: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<bool, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    disable_password_internal(&conn, &current_password)
}

pub fn get_recovery_code_internal(conn: &Connection, password: Option<&str>) -> Result<String, String> {
    let (stored_hash, existing): (String, String) = conn
        .query_row(
            "SELECT COALESCE(password_hash, ''), COALESCE(recovery_code, '') FROM app_auth WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or_default();

    if !stored_hash.trim().is_empty() {
        let pin = password
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "Current PIN/passphrase is required to reveal or rotate the recovery key.".to_string())?;
        verify_stored_pin_and_throttle(conn, pin)?;
    }

    // Legacy plaintext rows are transparently upgraded to PBKDF2 while returning the code once.
    if !existing.trim().is_empty() && !existing.starts_with(PBKDF2_PREFIX) {
        let hashed = hash_recovery_code(&existing);
        conn.execute(
            "UPDATE app_auth SET recovery_code = ?1 WHERE id = 1",
            params![hashed],
        )
        .map_err(|e| format!("Could not migrate recovery code: {}", e))?;
        return Ok(existing);
    }

    // Recovery codes are stored as salted PBKDF2 hashes (non-reversible); issuing generates and persists a fresh hashed key.
    let raw = Uuid::new_v4().simple().to_string().to_uppercase();
    let generated = format!("LYN-{}-{}-{}-{}", &raw[0..4], &raw[4..8], &raw[8..12], &raw[12..14]);
    let hashed = hash_recovery_code(&generated);
    conn.execute(
        "UPDATE app_auth SET recovery_code = ?1 WHERE id = 1",
        params![hashed],
    )
    .map_err(|e| format!("Could not save recovery code: {}", e))?;

    Ok(generated)
}

#[tauri::command]
pub fn get_recovery_code(
    password: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    get_recovery_code_internal(&conn, password.as_deref())
}

#[tauri::command]
pub fn restart_app(app_handle: tauri::AppHandle) -> Result<(), String> {
    app_handle.restart();
}

#[tauri::command]
pub fn create_pre_update_backup(
    version: String,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
    ensure_app_unlocked(&conn)?;
    let path = create_pre_update_backup_internal(&conn, &version)?;
    let basename = std::path::Path::new(&path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("backup.db");
    DatabaseManager::log_audit(
        &conn,
        "BACKUP",
        "PRE_UPDATE",
        &version,
        &format!("Created pre-update safety backup before updating to {}: {}", version, basename),
    ).ok();
    Ok(path)
}

#[tauri::command]
pub fn check_app_update() -> Result<AppUpdateInfo, String> {
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    Ok(AppUpdateInfo {
        current_version: current_version.clone(),
        latest_version: current_version,
        has_update: false,
        release_notes: "".into(),
        published_at: "".into(),
        html_url: "".into(),
        download_url: "".into(),
    })
}

#[tauri::command]
pub fn download_update_binary(
    _download_url: String,
    _target_version: String,
) -> Result<String, String> {
    Err("In-app updates are permanently disabled in this release.".into())
}

#[tauri::command]
pub fn verify_update_binary(
    _target_version: String,
) -> Result<bool, String> {
    Err("In-app updates are permanently disabled in this release.".into())
}

#[tauri::command]
pub fn apply_update_and_restart(
    _target_version: String,
    _app_handle: tauri::AppHandle,
) -> Result<(), String> {
    Err("In-app updates are permanently disabled in this release.".into())
}

#[tauri::command]
pub fn apply_app_update(
    _download_url: String,
    _target_version: String,
    _app_handle: tauri::AppHandle,
    _state: State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    Err("In-app updates are permanently disabled in this release.".into())
}

#[tauri::command]
pub fn get_license_status(state: State<'_, Mutex<AppState>>) -> Result<LicenseStatus, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    app.db.get_license_status()
}

#[tauri::command]
pub fn activate_license(
    payload: LicenseActivationPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<LicenseStatus, String> {
    let app = state.lock().map_err(|e| e.to_string())?;
    app.db.activate_license(&payload.license_key, payload.customer_email, payload.activation_cert)
}



