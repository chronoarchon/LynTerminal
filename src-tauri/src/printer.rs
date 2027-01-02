use crate::commands::{get_settings_internal, AppState};
use crate::models::{PrinterDeviceInfo, ReceiptPrintLine, ReceiptPrintPayload, Settings};
use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::time::Duration;
use tauri::State;

pub const ESC_INIT: [u8; 2] = [0x1B, 0x40];
pub const ESC_ALIGN_LEFT: [u8; 3] = [0x1B, 0x61, 0x00];
pub const ESC_ALIGN_CENTER: [u8; 3] = [0x1B, 0x61, 0x01];
pub const ESC_BOLD_ON: [u8; 3] = [0x1B, 0x45, 0x01];
pub const ESC_BOLD_OFF: [u8; 3] = [0x1B, 0x45, 0x00];
pub const ESC_SIZE_NORMAL: [u8; 3] = [0x1D, 0x21, 0x00];
pub const ESC_SIZE_DOUBLE_H: [u8; 3] = [0x1D, 0x21, 0x01];
pub const GS_CUT_PARTIAL: [u8; 4] = [0x1D, 0x56, 0x42, 0x00];
pub const ESC_DRAWER_PULSE: [u8; 5] = [0x1B, 0x70, 0x00, 0x19, 0xFA];

/// Detects non-ASCII letters/symbols that raw ESC/POS printers cannot encode accurately
/// (e.g., Tamil, Kannada, Devanagari/Hindi, Telugu, Malayalam, Bengali, Gujarati, CJK).
pub fn contains_unsupported_script(input: &str) -> bool {
    input.chars().any(|c| {
        if c.is_ascii() {
            return false;
        }
        !matches!(
            c,
            '₹' | '€' | '£' | '¥' | '₱' | '฿' | '–' | '—' | '−' | '’' | '‘' | '“' | '”' | '•' | '°' | '×'
        )
    })
}

pub fn sanitize_escpos_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '₹' => out.push_str("Rs."),
            '€' => out.push_str("EUR "),
            '£' => out.push_str("GBP "),
            '¥' => out.push_str("JPY "),
            '₱' => out.push_str("PHP "),
            '฿' => out.push_str("THB "),
            '–' | '—' | '−' => out.push('-'),
            '’' | '‘' => out.push('\''),
            '“' | '”' => out.push('"'),
            '\r' | '\n' => out.push(' '),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

pub(crate) fn bill_date(value: &str) -> String {
    match value.get(..10).and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) {
        Some(day) => format!("{}{}", day.format("%d/%m/%Y"), &value[10..]),
        None => value.to_owned(),
    }
}

pub(crate) fn bill_number(value: f64, decimals: usize) -> String {
    let raw = format!("{:.*}", decimals, value.abs());
    let whole = raw.find('.').unwrap_or(raw.len());
    let mut result = String::new();
    if value.is_sign_negative() {
        result.push('-');
    }
    for (i, digit) in raw[..whole].chars().enumerate() {
        let remaining = whole - i;
        if i > 0 && remaining >= 3 && remaining % 2 == 1 {
            result.push(',');
        }
        result.push(digit);
    }
    result.push_str(&raw[whole..]);
    result
}

pub(crate) fn bill_quantity(qty: f64) -> String {
    bill_number(qty, 3).trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub fn currency_decimals(code: &str) -> usize {
    match code.trim().to_uppercase().as_str() {
        "JPY" | "KRW" | "VND" | "IDR" | "HUF" | "CLP" | "PYG" => 0,
        _ => 2,
    }
}

pub fn escpos_currency_label(symbol: &str, code: &str) -> String {
    let trimmed = symbol.trim();
    if trimmed == "₹" {
        return "Rs.".into();
    }
    let clean = sanitize_escpos_text(trimmed);
    if clean.is_empty() || clean.chars().all(|c| c == '?') {
        let code_clean = sanitize_escpos_text(code);
        if code_clean.is_empty() { "$".into() } else { format!("{} ", code_clean) }
    } else {
        clean
    }
}

fn pad_two_col(left: &str, right: &str, width: usize) -> String {
    let l = sanitize_escpos_text(left);
    let r = sanitize_escpos_text(right);
    if l.len() + r.len() < width {
        let spaces = width - l.len() - r.len();
        format!("{}{}{}", l, " ".repeat(spaces), r)
    } else {
        let max_left = width.saturating_sub(r.len() + 1);
        let trunc: String = l.chars().take(max_left).collect();
        let spaces = width.saturating_sub(trunc.len() + r.len());
        format!("{}{}{}", trunc, " ".repeat(spaces), r)
    }
}

pub(crate) fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let clean = sanitize_escpos_text(text);
    if clean.is_empty() {
        return vec![];
    }
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in clean.split_whitespace() {
        if current.is_empty() {
            if word.len() <= width {
                current.push_str(word);
            } else {
                for chunk in word.as_bytes().chunks(width) {
                    lines.push(String::from_utf8_lossy(chunk).to_string());
                }
            }
        } else if current.len() + 1 + word.len() <= width {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = String::new();
            if word.len() <= width {
                current.push_str(word);
            } else {
                for chunk in word.as_bytes().chunks(width) {
                    let part = String::from_utf8_lossy(chunk).to_string();
                    if part.len() == width {
                        lines.push(part);
                    } else {
                        current = part;
                    }
                }
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

pub fn format_escpos_receipt(settings: &Settings, payload: &ReceiptPrintPayload) -> Vec<u8> {
    format_with_supplier(settings, payload, None)
}

fn format_with_supplier(settings: &Settings, payload: &ReceiptPrintPayload, bill_no: Option<&str>) -> Vec<u8> {
    let purchase = payload.invoice_type.eq_ignore_ascii_case("PURCHASE");
    let width_mode = payload
        .paper_width
        .as_deref()
        .unwrap_or(&settings.paper_width);
    let cols: usize = if width_mode.trim().eq_ignore_ascii_case("58mm") {
        32
    } else {
        48
    };
    let divider = "-".repeat(cols);
    let cur = escpos_currency_label(&settings.currency_symbol, &settings.currency_code);
    let dec = currency_decimals(&settings.currency_code);
    let amount_text = |value| bill_number(value, dec);
    let mut buf: Vec<u8> = Vec::with_capacity(1024);

    // Initialize printer
    buf.extend_from_slice(&ESC_INIT);

    // Header
    buf.extend_from_slice(&ESC_ALIGN_CENTER);
    buf.extend_from_slice(&ESC_BOLD_ON);
    buf.extend_from_slice(&ESC_SIZE_DOUBLE_H);
    for line in wrap_text(&settings.business_name, cols) {
        buf.extend_from_slice(line.as_bytes());
        buf.push(b'\n');
    }
    buf.extend_from_slice(&ESC_SIZE_NORMAL);
    buf.extend_from_slice(&ESC_BOLD_OFF);

    if !settings.tagline.trim().is_empty() {
        for line in wrap_text(&settings.tagline, cols) {
            buf.extend_from_slice(line.as_bytes());
            buf.push(b'\n');
        }
    }
    if !settings.address.trim().is_empty() {
        for line in wrap_text(&settings.address, cols) {
            buf.extend_from_slice(line.as_bytes());
            buf.push(b'\n');
        }
    }
    if !settings.phone.trim().is_empty() {
        let ph = format!("Ph: {}", sanitize_escpos_text(&settings.phone));
        buf.extend_from_slice(ph.as_bytes());
        buf.push(b'\n');
    }
    let eff_preset = payload
        .tax_preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&settings.tax_preset);
    let eff_mode = payload
        .tax_mode
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&settings.tax_mode);
    if eff_preset != "NO_TAX" || payload.tax_amount > 0.001 {
    if let Some(ref g) = payload.gstin {
        if !g.trim().is_empty() {
            let gst_line = format!("GSTIN: {}", sanitize_escpos_text(g));
            buf.extend_from_slice(gst_line.as_bytes());
            buf.push(b'\n');
        }
    } else if !settings.tax_id.trim().is_empty() {
        let tid = format!("Tax ID: {}", sanitize_escpos_text(&settings.tax_id));
        buf.extend_from_slice(tid.as_bytes());
        buf.push(b'\n');
    }
    }

    // Meta block
    buf.extend_from_slice(&ESC_ALIGN_LEFT);
    buf.extend_from_slice(divider.as_bytes());
    buf.push(b'\n');

    let is_credit_note = payload.invoice_type.eq_ignore_ascii_case("RETURN");
    let doc_label = if payload.invoice_type.eq_ignore_ascii_case("PURCHASE") {
        "PURCHASE BILL"
    } else if is_credit_note {
        "CREDIT NOTE / REFUND"
    } else if payload.tax_amount <= 0.001 {
        "BILL OF SUPPLY / POS RECEIPT"
    } else {
        "TAX / POS RECEIPT"
    };
    buf.extend_from_slice(&ESC_BOLD_ON);
    buf.extend_from_slice(pad_two_col(doc_label, &payload.invoice_number, cols).as_bytes());
    buf.push(b'\n');
    buf.extend_from_slice(&ESC_BOLD_OFF);
    buf.extend_from_slice(pad_two_col("Date:", &bill_date(&payload.invoice_date), cols).as_bytes());
    buf.push(b'\n');
    if purchase {
        buf.extend_from_slice(b"SUPPLIER / FROM\n");
        buf.extend_from_slice(sanitize_escpos_text(&payload.party_name).as_bytes());
        buf.push(b'\n');
        buf.extend_from_slice(pad_two_col("Supplier Bill No.", bill_no.unwrap_or("-"), cols).as_bytes());
    } else {
        buf.extend_from_slice(pad_two_col("Party:", &payload.party_name, cols).as_bytes());
    }
    buf.push(b'\n');
    buf.extend_from_slice(pad_two_col("Mode:", &payload.payment_method, cols).as_bytes());
    buf.push(b'\n');

    buf.extend_from_slice(divider.as_bytes());
    buf.push(b'\n');

    // Items Header
    buf.extend_from_slice(&ESC_BOLD_ON);
    buf.extend_from_slice(pad_two_col("Item / Qty x Rate", "Amount", cols).as_bytes());
    buf.push(b'\n');
    buf.extend_from_slice(&ESC_BOLD_OFF);
    buf.extend_from_slice(divider.as_bytes());
    buf.push(b'\n');

    // Line items
    for item in payload.items.iter().filter(|item| !item.is_additional_charge) {
        for name_line in wrap_text(&item.name, cols) {
            buf.extend_from_slice(name_line.as_bytes());
            buf.push(b'\n');
        }
        let qty_str = bill_quantity(item.quantity);
        let left_detail = format!("  {} x {}{}", qty_str, cur, bill_number(item.unit_price, dec));
        let right_amt = format!("{}{}", cur, bill_number(item.line_total, dec));
        buf.extend_from_slice(pad_two_col(&left_detail, &right_amt, cols).as_bytes());
        buf.push(b'\n');
    }

    buf.extend_from_slice(divider.as_bytes());
    buf.push(b'\n');

    // Totals
    if purchase {
        buf.extend_from_slice(b"Purchase Cost before GST\n");
        buf.extend_from_slice(pad_two_col("Net:", &format!("{}{}", cur, amount_text(payload.subtotal - payload.discount_amount)), cols).as_bytes());
        buf.push(b'\n');
    }
    let has_gross_discount = !purchase && payload.gross_discount_amount >= 0.005;
    let charge_items: Vec<&ReceiptPrintLine> = payload.items.iter().filter(|item| item.is_additional_charge).collect();
    let has_charges = !charge_items.is_empty();
    let tax_inclusive = eff_mode.eq_ignore_ascii_case("INCLUSIVE");
    let scale = 10_f64.powi(dec as i32);
    let charge_amounts: Vec<f64> = charge_items.iter().map(|item| {
        let amount = item.unit_price * item.quantity;
        let gross = if purchase || tax_inclusive { amount } else { amount * (1.0 + item.tax_rate.unwrap_or(0.0) / 100.0) };
        (gross * scale).round() / scale
    }).collect();
    let subtotal_shown = if !purchase && (has_gross_discount || has_charges) {
        payload.total_amount + payload.gross_discount_amount - payload.round_off
    } else {
        payload.subtotal
    };
    let items_total = (subtotal_shown - charge_amounts.iter().sum::<f64>()).max(0.0);
    buf.extend_from_slice(
        pad_two_col(if has_charges { "Items Total:" } else if has_gross_discount { "Before Discount:" } else { "Subtotal:" }, &format!("{}{}", cur, amount_text(if has_charges { items_total } else { subtotal_shown })), cols).as_bytes(),
    );
    buf.push(b'\n');
    for (item, amount) in charge_items.iter().zip(charge_amounts.iter()) {
        buf.extend_from_slice(pad_two_col(&format!("{}:", item.name), &format!("+{}{}", cur, amount_text(*amount)), cols).as_bytes());
        buf.push(b'\n');
    }
    if has_charges {
        buf.extend_from_slice(pad_two_col("Before Discount:", &format!("{}{}", cur, amount_text(subtotal_shown)), cols).as_bytes());
        buf.push(b'\n');
    }
    if payload.discount_amount.abs() >= 0.005 || has_gross_discount {
        let discount_shown = if has_gross_discount { payload.gross_discount_amount } else { payload.discount_amount };
        let discount_label = if has_gross_discount { format!("Discount ({:.2}%):", payload.discount_percent) } else { "Discount:".into() };
        buf.extend_from_slice(
            pad_two_col(&discount_label, &format!("-{}{}", cur, amount_text(discount_shown)), cols).as_bytes(),
        );
        buf.push(b'\n');
    }
    if (settings.show_tax_on_invoice || payload.force_show_tax || payload.invoice_type.eq_ignore_ascii_case("PURCHASE")) && payload.tax_amount.abs() > 0.001 {
        let cgst = payload.cgst_amount.unwrap_or(0.0);
        let sgst = payload.sgst_amount.unwrap_or(0.0);
        let igst = payload.igst_amount.unwrap_or(0.0);
        let cess = payload.cess_amount.unwrap_or(0.0);
        let has_gst_heads = cgst.abs() > 0.001 || sgst.abs() > 0.001 || igst.abs() > 0.001 || cess.abs() > 0.001;
        if has_gst_heads {
            if cgst.abs() > 0.001 {
                buf.extend_from_slice(
                    pad_two_col("CGST:", &format!("{}{}", cur, amount_text(cgst)), cols).as_bytes(),
                );
                buf.push(b'\n');
            }
            if sgst.abs() > 0.001 {
                buf.extend_from_slice(
                    pad_two_col("SGST:", &format!("{}{}", cur, amount_text(sgst)), cols).as_bytes(),
                );
                buf.push(b'\n');
            }
            if igst.abs() > 0.001 {
                buf.extend_from_slice(
                    pad_two_col("IGST:", &format!("{}{}", cur, amount_text(igst)), cols).as_bytes(),
                );
                buf.push(b'\n');
            }
            if cess.abs() > 0.001 {
                buf.extend_from_slice(
                    pad_two_col("Cess:", &format!("{}{}", cur, amount_text(cess)), cols).as_bytes(),
                );
                buf.push(b'\n');
            }
            if payload.is_reverse_charge {
                buf.extend_from_slice(pad_two_col("Reverse Charge:", "Yes", cols).as_bytes());
                buf.push(b'\n');
            }
        } else {
            let tax_lbl = if purchase { "GST:".into() } else if has_gross_discount || has_charges { format!("{} included:", sanitize_escpos_text(&settings.tax_name)) } else { format!("{}:", sanitize_escpos_text(&settings.tax_name)) };
            buf.extend_from_slice(
                pad_two_col(&tax_lbl, &format!("{}{}", cur, amount_text(payload.tax_amount)), cols).as_bytes(),
            );
            buf.push(b'\n');
        }
    }
    if payload.round_off.abs() >= 0.005 {
        let sign = if payload.round_off >= 0.0 { "+" } else { "-" };
        buf.extend_from_slice(
            pad_two_col("Round Off:", &format!("{}{}{}", sign, cur, amount_text(payload.round_off.abs())), cols).as_bytes(),
        );
        buf.push(b'\n');
    }

    buf.extend_from_slice(divider.as_bytes());
    buf.push(b'\n');

    buf.extend_from_slice(&ESC_BOLD_ON);
    buf.extend_from_slice(&ESC_SIZE_DOUBLE_H);
    buf.extend_from_slice(
        pad_two_col("TOTAL:", &format!("{}{}", cur, amount_text(payload.total_amount)), cols).as_bytes(),
    );
    buf.push(b'\n');
    buf.extend_from_slice(&ESC_SIZE_NORMAL);
    buf.extend_from_slice(&ESC_BOLD_OFF);

    buf.extend_from_slice(
        pad_two_col(if purchase { "Paid to Supplier:" } else { "Paid:" }, &format!("{}{}", cur, amount_text(payload.paid_amount)), cols).as_bytes(),
    );
    buf.push(b'\n');
    let due = (payload.total_amount - payload.paid_amount).max(0.0);
    if purchase || (!is_credit_note && due > 0.0) {
        buf.extend_from_slice(
            pad_two_col(if purchase { "Credit Payable:" } else { "Balance Due:" }, &format!("{}{}", cur, amount_text(due)), cols).as_bytes(),
        );
        buf.push(b'\n');
    }

    buf.extend_from_slice(divider.as_bytes());
    buf.push(b'\n');

    // Footer
    buf.extend_from_slice(&ESC_ALIGN_CENTER);
    if let Some(ref notes) = payload.notes
        && !notes.trim().is_empty() {
            for line in wrap_text(notes, cols) {
                buf.extend_from_slice(line.as_bytes());
                buf.push(b'\n');
            }
        }
    if !settings.terms_and_conditions.trim().is_empty() {
        for line in wrap_text(&settings.terms_and_conditions, cols) {
            buf.extend_from_slice(line.as_bytes());
            buf.push(b'\n');
        }
    }
    if payload.invoice_type.eq_ignore_ascii_case("SALE") && payload.tax_amount <= 0.001 && eff_preset == "NO_TAX" {
        buf.extend_from_slice(b"No tax charged (Unregistered / Tax-Exempt bill).\n");
    } else if payload.invoice_type.eq_ignore_ascii_case("SALE") && !settings.show_tax_on_invoice && eff_mode.eq_ignore_ascii_case("INCLUSIVE") && payload.tax_amount > 0.001 {
        buf.extend_from_slice(b"Applicable taxes included in item prices.\n");
    }
    if purchase {
        buf.extend_from_slice(b"Purchase record\n\n\n");
    } else {
        buf.extend_from_slice(b"Thank you! Powered by LynTerminal\n\n\n");
    }

    if settings.auto_cut {
        buf.extend_from_slice(&GS_CUT_PARTIAL);
    }

    let trigger_drawer = payload.open_drawer.unwrap_or(settings.open_cash_drawer);
    if trigger_drawer {
        buf.extend_from_slice(&ESC_DRAWER_PULSE);
    }

    buf
}

pub fn validate_windows_device_target(target: &str) -> Result<String, String> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains("..") {
        return Err("Invalid printer port/device path".into());
    }
    let upper = trimmed.to_uppercase();
    if upper.starts_with("COM")
        && !upper[3..].is_empty()
        && upper[3..].chars().all(|c| c.is_ascii_digit())
    {
        let num: u32 = upper[3..].parse().unwrap_or(0);
        if num == 0 {
            return Err("Invalid COM port number".into());
        }
        return Ok(if num >= 10 {
            format!("\\\\.\\{}", upper)
        } else {
            upper
        });
    }
    if upper.starts_with("LPT")
        && !upper[3..].is_empty()
        && upper[3..].chars().all(|c| c.is_ascii_digit())
    {
        let num: u32 = upper[3..].parse().unwrap_or(0);
        if num == 0 {
            return Err("Invalid LPT port number".into());
        }
        return Ok(upper);
    }
    if let Some(dev) = upper.strip_prefix("\\\\.\\") {
        if dev.contains('\\') || dev.contains('/') || dev.contains(':') {
            return Err(format!("Unsupported Windows device path: {}", trimmed));
        }
        if let Some(port) = dev.strip_prefix("COM")
            && !port.is_empty()
            && port.chars().all(|c| c.is_ascii_digit())
        {
            let num: u32 = port.parse().unwrap_or(0);
            if num == 0 {
                return Err("Invalid COM port number".into());
            }
            return Ok(format!("\\\\.\\{}", dev));
        }
        if let Some(port) = dev.strip_prefix("LPT")
            && !port.is_empty()
            && port.chars().all(|c| c.is_ascii_digit())
        {
            let num: u32 = port.parse().unwrap_or(0);
            if num == 0 {
                return Err("Invalid LPT port number".into());
            }
            return Ok(format!("\\\\.\\{}", dev));
        }
        if let Some(suffix) = dev.strip_prefix("USB")
            && !suffix.is_empty()
            && suffix.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Ok(trimmed.to_string());
        }
        return Err(format!("Unsupported Windows device path: {}", trimmed));
    }
    Err(format!("Unsupported Windows device path: {}", trimmed))
}

pub fn validate_cups_printer_target(target: &str) -> Result<String, String> {
    let trimmed = target.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(format!("Invalid CUPS printer queue name: {}", trimmed));
    }
    Ok(trimmed.to_string())
}

const MAX_RAW_RECEIPT_BYTES: usize = 1024 * 1024; // 1 MiB cap

pub fn validate_serial_or_usb_target(target: &str) -> Result<String, String> {
    let trimmed = target.trim();
    if trimmed.is_empty() || trimmed.contains("..") {
        return Err("Invalid printer port/device path".into());
    }

    #[cfg(target_os = "windows")]
    {
        validate_windows_device_target(trimmed)
    }

    #[cfg(not(target_os = "windows"))]
    {
        if (trimmed.starts_with("/dev/usb/")
            || trimmed.starts_with("/dev/ttyUSB")
            || trimmed.starts_with("/dev/ttyACM")
            || trimmed.starts_with("/dev/ttyS")
            || trimmed.starts_with("/dev/lp")
            || trimmed.starts_with("/dev/cu.")
            || trimmed.starts_with("/dev/tty."))
            && !trimmed.contains("..")
        {
            if let Ok(meta) = std::fs::symlink_metadata(trimmed)
                && meta.file_type().is_symlink()
            {
                return Err(format!("Refusing symlink Unix device path: {}", trimmed));
            }
            Ok(trimmed.to_string())
        } else {
            Err(format!("Unsupported Unix device path: {}", trimmed))
        }
    }
}

#[cfg(unix)]
fn open_unix_device_no_follow(path: &str, label: &str) -> Result<std::fs::File, String> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("Failed to inspect {} '{}': {}", label, path, e))?;
    if meta.file_type().is_symlink() {
        return Err(format!("Refusing to open symlink {} '{}'", label, path));
    }
    if !meta.file_type().is_char_device() {
        return Err(format!("{} '{}' is not a character device", label, path));
    }
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|e| format!("Failed to open {} '{}': {}", label, path, e))?;
    let opened_meta = file
        .metadata()
        .map_err(|e| format!("Failed to inspect opened {} '{}': {}", label, path, e))?;
    if !opened_meta.file_type().is_char_device()
        || opened_meta.dev() != meta.dev()
        || opened_meta.ino() != meta.ino()
    {
        return Err(format!("Device '{}' changed while opening; aborting write.", path));
    }
    Ok(file)
}

#[cfg(target_os = "windows")]
fn windows_powershell_path() -> std::path::PathBuf {
    let sys_root = std::env::var_os("SystemRoot")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    sys_root
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

fn is_allowed_printer_port(port: u16) -> bool {
    matches!(port, 9100..=9109 | 515 | 631)
}

fn is_blocked_printer_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_unspecified()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_multicast()
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_blocked_printer_ip(std::net::IpAddr::V4(v4));
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_unicast_link_local()
                || v6.is_multicast()
        }
    }
}

fn normalize_network_target(target: &str) -> Result<SocketAddr, String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Err("Network printer IP/host is required (e.g. 192.168.1.100:9100)".into());
    }
    let with_port = if trimmed.contains(':') {
        trimmed.to_string()
    } else {
        format!("{}:9100", trimmed)
    };
    let addrs: Vec<SocketAddr> = with_port
        .to_socket_addrs()
        .map_err(|e| format!("Invalid printer network address '{}': {}", with_port, e))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("Could not resolve printer address '{}'", with_port));
    }
    for addr in &addrs {
        if !is_allowed_printer_port(addr.port()) {
            return Err(format!(
                "Disallowed printer port {}. Allowed printer ports: 9100-9109, 515, 631.",
                addr.port()
            ));
        }
        if is_blocked_printer_ip(addr.ip()) {
            return Err(format!(
                "Blocked printer address '{}': loopback, unspecified, link-local, and metadata addresses are not allowed.",
                addr.ip()
            ));
        }
    }
    Ok(addrs[0])
}

#[cfg(target_os = "windows")]
mod win_raw_spool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    #[allow(non_snake_case)]
    struct DOC_INFO_1W {
        pDocName: *const u16,
        pOutputFile: *const u16,
        pDatatype: *const u16,
    }

    #[link(name = "winspool")]
    unsafe extern "system" {
        fn OpenPrinterW(pPrinterName: *const u16, phPrinter: *mut *mut core::ffi::c_void, pDefault: *const core::ffi::c_void) -> i32;
        fn StartDocPrinterW(hPrinter: *mut core::ffi::c_void, Level: u32, pDocInfo: *const DOC_INFO_1W) -> u32;
        fn StartPagePrinter(hPrinter: *mut core::ffi::c_void) -> i32;
        fn WritePrinter(hPrinter: *mut core::ffi::c_void, pBuf: *const u8, cbBuf: u32, pcWritten: *mut u32) -> i32;
        fn EndPagePrinter(hPrinter: *mut core::ffi::c_void) -> i32;
        fn EndDocPrinter(hPrinter: *mut core::ffi::c_void) -> i32;
        fn ClosePrinter(hPrinter: *mut core::ffi::c_void) -> i32;
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn send_raw_bytes(printer_name: &str, data: &[u8]) -> Result<(), String> {
        if data.len() > super::MAX_RAW_RECEIPT_BYTES {
            return Err(format!(
                "Raw receipt buffer exceeds maximum allowed size ({} bytes > {} bytes).",
                data.len(),
                super::MAX_RAW_RECEIPT_BYTES
            ));
        }
        let data_len = u32::try_from(data.len())
            .map_err(|_| "Raw receipt buffer size exceeds Windows WritePrinter u32 limit.".to_string())?;
        let wide_name = to_wide_null(printer_name);
        let wide_doc = to_wide_null("LynTerminal Receipt");
        let wide_raw = to_wide_null("RAW");

        unsafe {
            let mut h_printer: *mut core::ffi::c_void = core::ptr::null_mut();
            if OpenPrinterW(wide_name.as_ptr(), &mut h_printer, core::ptr::null()) == 0 || h_printer.is_null() {
                let os_err = std::io::Error::last_os_error();
                return Err(format!("Failed to open Windows printer '{}': {}", printer_name, os_err));
            }

            let doc_info = DOC_INFO_1W {
                pDocName: wide_doc.as_ptr(),
                pOutputFile: core::ptr::null(),
                pDatatype: wide_raw.as_ptr(),
            };

            let job_id = StartDocPrinterW(h_printer, 1, &doc_info);
            if job_id == 0 {
                let os_err = std::io::Error::last_os_error();
                ClosePrinter(h_printer);
                return Err(format!("StartDocPrinterW failed for '{}': {}", printer_name, os_err));
            }

            if StartPagePrinter(h_printer) == 0 {
                let os_err = std::io::Error::last_os_error();
                EndDocPrinter(h_printer);
                ClosePrinter(h_printer);
                return Err(format!("StartPagePrinter failed for '{}': {}", printer_name, os_err));
            }

            let mut written: u32 = 0;
            let write_ok = WritePrinter(h_printer, data.as_ptr(), data_len, &mut written);
            let write_err = if write_ok == 0 {
                Some(std::io::Error::last_os_error())
            } else {
                None
            };

            let end_page_ok = EndPagePrinter(h_printer);
            let end_page_err = if end_page_ok == 0 {
                Some(std::io::Error::last_os_error())
            } else {
                None
            };
            let end_doc_ok = EndDocPrinter(h_printer);
            let end_doc_err = if end_doc_ok == 0 {
                Some(std::io::Error::last_os_error())
            } else {
                None
            };
            ClosePrinter(h_printer);

            if let Some(os_err) = write_err {
                return Err(format!(
                    "WritePrinter failed for '{}' (wrote {} of {} bytes): {}",
                    printer_name,
                    written,
                    data.len(),
                    os_err
                ));
            }
            if let Some(os_err) = end_page_err {
                return Err(format!(
                    "EndPagePrinter failed for '{}': {}",
                    printer_name, os_err
                ));
            }
            if let Some(os_err) = end_doc_err {
                return Err(format!(
                    "EndDocPrinter failed for '{}': {}",
                    printer_name, os_err
                ));
            }
            if (written as usize) < data.len() {
                return Err(format!(
                    "WritePrinter wrote {} of {} bytes to '{}'",
                    written,
                    data.len(),
                    printer_name
                ));
            }
        }
        Ok(())
    }
}

pub fn send_raw_bytes(printer_type: &str, printer_target: &str, data: &[u8]) -> Result<String, String> {
    if data.len() > MAX_RAW_RECEIPT_BYTES {
        return Err(format!(
            "Raw receipt buffer exceeds maximum allowed size ({} bytes > {} bytes).",
            data.len(),
            MAX_RAW_RECEIPT_BYTES
        ));
    }
    let mode = printer_type.trim().to_uppercase();
    match mode.as_str() {
        "BROWSER_DIALOG" | "" => Err("Printer is configured for Browser / PDF Print Dialog".into()),
        "NETWORK_9100" => {
            let addr = normalize_network_target(printer_target)?;
            let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
                .map_err(|e| format!("Failed to connect to network printer {}: {}", addr, e))?;
            stream
                .set_write_timeout(Some(Duration::from_secs(3)))
                .ok();
            stream
                .write_all(data)
                .map_err(|e| format!("Network write failed: {}", e))?;
            stream.flush().ok();
            Ok(format!("Sent {} bytes to TCP printer {}", data.len(), addr))
        }
        "SERIAL" => {
            let port_path = validate_serial_or_usb_target(printer_target)?;
            #[cfg(unix)]
            let mut file = open_unix_device_no_follow(&port_path, "serial port")?;
            #[cfg(not(unix))]
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .open(&port_path)
                .map_err(|e| format!("Failed to open serial port '{}': {}", port_path, e))?;
            file.write_all(data)
                .map_err(|e| format!("Serial write failed on '{}': {}", port_path, e))?;
            file.flush().ok();
            Ok(format!("Sent {} bytes to serial port {}", data.len(), port_path))
        }
        "USB_RAW" => {
            #[cfg(not(target_os = "windows"))]
            {
                let dev_path = validate_serial_or_usb_target(printer_target)?;
                let mut file = open_unix_device_no_follow(&dev_path, "USB raw device")?;
                file.write_all(data)
                    .map_err(|e| format!("USB raw write failed on '{}': {}", dev_path, e))?;
                file.flush().ok();
                Ok(format!("Sent {} bytes to USB device {}", data.len(), dev_path))
            }
            #[cfg(target_os = "windows")]
            {
                if printer_target.trim().starts_with("\\\\.\\") {
                    let dev_path = validate_serial_or_usb_target(printer_target)?;
                    let mut file = std::fs::OpenOptions::new()
                        .write(true)
                        .open(&dev_path)
                        .map_err(|e| format!("Failed to open USB raw device '{}': {}", dev_path, e))?;
                    file.write_all(data)
                        .map_err(|e| format!("USB raw write failed on '{}': {}", dev_path, e))?;
                    file.flush().ok();
                    Ok(format!("Sent {} bytes to USB device {}", data.len(), dev_path))
                } else {
                    // On Windows, standard USB thermal printers use the Windows Print Spooler RAW queue
                    if printer_target.trim().is_empty() {
                        return Err("Printer name or device path is required".into());
                    }
                    win_raw_spool::send_raw_bytes(printer_target.trim(), data)?;
                    Ok(format!("Sent {} raw bytes via Windows Spooler to '{}'", data.len(), printer_target.trim()))
                }
            }
        }
        "OS_SPOOLER" => {
            let target = printer_target.trim();
            if target.is_empty() {
                return Err("OS printer name is required".into());
            }
            #[cfg(target_os = "windows")]
            {
                win_raw_spool::send_raw_bytes(target, data)?;
                Ok(format!("Sent {} raw bytes to Windows printer '{}'", data.len(), target))
            }
            #[cfg(not(target_os = "windows"))]
            {
                use std::io::Read;
                use std::process::{Command, Stdio};
                let safe_target = validate_cups_printer_target(target)?;
                let mut child = Command::new("/usr/bin/lp")
                    .args(["-d", &safe_target, "-o", "raw", "--"])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("Failed to invoke CUPS '/usr/bin/lp' command: {}", e))?;
                if let Some(mut stdin) = child.stdin.take() {
                    stdin
                        .write_all(data)
                        .map_err(|e| format!("Failed writing ESC/POS bytes to lp stdin: {}", e))?;
                }
                let stderr_handle = child.stderr.take().map(|mut err| {
                    std::thread::spawn(move || {
                        let mut buf = Vec::new();
                        let _ = err.read_to_end(&mut buf);
                        buf
                    })
                });
                let stdout_handle = child.stdout.take().map(|mut out| {
                    std::thread::spawn(move || {
                        let mut buf = Vec::new();
                        let _ = out.read_to_end(&mut buf);
                        buf
                    })
                });
                let timeout = Duration::from_secs(15);
                let start = std::time::Instant::now();
                let status = loop {
                    match child.try_wait().map_err(|e| e.to_string())? {
                        Some(status) => break status,
                        None => {
                            if start.elapsed() >= timeout {
                                let _ = child.kill();
                                let _ = child.wait();
                                return Err("CUPS lp timed out after 15 seconds".to_string());
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                };
                let stderr_bytes = stderr_handle.and_then(|h| h.join().ok()).unwrap_or_default();
                let _ = stdout_handle.and_then(|h| h.join().ok());
                if !status.success() {
                    let err_msg = String::from_utf8_lossy(&stderr_bytes);
                    return Err(format!("CUPS lp failed: {}", err_msg.trim()));
                }
                Ok(format!("Sent {} raw bytes to CUPS printer '{}'", data.len(), target))
            }
        }
        other => Err(format!("Unsupported printer_type '{}'", other)),
    }
}

pub fn list_printers_internal() -> Result<Vec<PrinterDeviceInfo>, String> {
    let mut devices = Vec::new();
    let platform = std::env::consts::OS.to_string();

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let ps_exe = windows_powershell_path();
        if let Ok(output) = Command::new(&ps_exe)
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; Get-Printer | Select-Object Name, Default | ConvertTo-Json -Compress",
            ])
            .output()
            && output.status.success() {
                let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !raw.is_empty()
                    && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        let items = match val {
                            serde_json::Value::Array(arr) => arr,
                            obj @ serde_json::Value::Object(_) => vec![obj],
                            _ => vec![],
                        };
                        for item in items {
                            if let Some(name) = item.get("Name").and_then(|v| v.as_str()) {
                                let is_def = item.get("Default").and_then(|v| v.as_bool()).unwrap_or(false);
                                devices.push(PrinterDeviceInfo {
                                    name: name.to_string(),
                                    printer_type: "OS_SPOOLER".into(),
                                    target: name.to_string(),
                                    is_default: is_def,
                                    platform: platform.clone(),
                                });
                            }
                        }
                    }
            }

        if let Ok(output) = Command::new(&ps_exe)
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $ports = @(); try { $ports += [System.IO.Ports.SerialPort]::GetPortNames() } catch {}; try { $reg = Get-ItemProperty 'HKLM:\\HARDWARE\\DEVICEMAP\\SERIALCOMM' -ErrorAction SilentlyContinue; if ($reg) { $ports += ($reg.PSObject.Properties | Where-Object { $_.Name -notlike 'PS*' } | ForEach-Object { [string]$_.Value }) } } catch {}; $ports | Where-Object { $_ } | Sort-Object -Unique",
            ])
            .output()
            && output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    let port = line.trim();
                    if !port.is_empty() {
                        devices.push(PrinterDeviceInfo {
                            name: format!("Serial Port ({})", port),
                            printer_type: "SERIAL".into(),
                            target: port.to_string(),
                            is_default: false,
                            platform: platform.clone(),
                        });
                    }
                }
            }
    }

    #[cfg(not(target_os = "windows"))]
    {
        use std::process::Command;

        let default_name = Command::new("/usr/bin/lpstat")
            .arg("-d")
            .output()
            .ok()
            .and_then(|o| {
                let s = String::from_utf8_lossy(&o.stdout).to_string();
                s.split(':').nth(1).map(|n| n.trim().to_string())
            })
            .unwrap_or_default();

        if let Ok(output) = Command::new("/usr/bin/lpstat").arg("-e").output() {
            if output.status.success() {
                let s = String::from_utf8_lossy(&output.stdout);
                for line in s.lines() {
                    let name = line.trim();
                    if !name.is_empty() {
                        devices.push(PrinterDeviceInfo {
                            name: name.to_string(),
                            printer_type: "OS_SPOOLER".into(),
                            target: name.to_string(),
                            is_default: !default_name.is_empty() && name == default_name,
                            platform: platform.clone(),
                        });
                    }
                }
            }
        }

        // Direct Unix USB & Serial thermal printer devices
        for dir in ["/dev/usb", "/dev"] {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.filter_map(Result::ok) {
                    let path_str = entry.path().to_string_lossy().to_string();
                    let fname = entry.file_name().to_string_lossy().to_string();
                    let is_linux_dev = (dir == "/dev/usb" && fname.starts_with("lp"))
                        || fname.starts_with("ttyUSB")
                        || fname.starts_with("ttyACM");
                    let is_macos_serial = dir == "/dev"
                        && (fname.starts_with("cu.usbserial")
                            || fname.starts_with("cu.usbmodem")
                            || fname.starts_with("cu.wchusbserial")
                            || fname.starts_with("cu.SLAB_USBtoUART"));
                    if is_linux_dev || is_macos_serial {
                        let ptype = if dir == "/dev/usb" { "USB_RAW" } else { "SERIAL" };
                        devices.push(PrinterDeviceInfo {
                            name: format!("Direct Device ({})", path_str),
                            printer_type: ptype.into(),
                            target: path_str,
                            is_default: false,
                            platform: platform.clone(),
                        });
                    }
                }
            }
        }
    }

    Ok(devices)
}

#[tauri::command]
pub async fn list_printers(state: State<'_, Mutex<AppState>>) -> Result<Vec<PrinterDeviceInfo>, String> {
    {
        let app = state.lock().map_err(|e| e.to_string())?;
        let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::ensure_app_unlocked(&conn)?;
    }
    // Windows printer discovery waits on PowerShell and the spooler.
    tauri::async_runtime::spawn_blocking(list_printers_internal)
        .await
        .map_err(|e| format!("Printer discovery failed: {e}"))?
}

#[tauri::command]
pub fn print_raw_escpos(
    payload: ReceiptPrintPayload,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let (settings, bill_no) = {
        let app = state.lock().map_err(|e| e.to_string())?;
        let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::ensure_app_unlocked(&conn)?;
        let bill_no: Option<String> = conn.query_row(
            "SELECT (SELECT coalesce(supplier_bill_no,reference) FROM invoices WHERE invoice_number=? AND invoice_type='PURCHASE')",
            [&payload.invoice_number], |r| r.get(0)).map_err(|e| e.to_string())?;
        (get_settings_internal(&conn)?, bill_no)
    };
    let has_unicode = contains_unsupported_script(&settings.business_name)
        || contains_unsupported_script(&payload.party_name)
        || payload
            .items
            .iter()
            .any(|it| contains_unsupported_script(&it.name));
    if has_unicode {
        return Err(
            "UNICODE_RECEIPT_REQUIRES_GRAPHIC_PRINT: Receipt contains non-ASCII/Indian-script text (such as Tamil, Kannada, or Hindi) that raw ESC/POS printers cannot print accurately. Use Graphic/PDF Print to preserve original item names."
                .to_string(),
        );
    }
    let bytes = format_with_supplier(&settings, &payload, bill_no.as_deref());
    send_raw_bytes(&settings.printer_type, &settings.printer_target, &bytes)
}

#[tauri::command]
pub fn test_print_receipt(
    printer_type: Option<String>,
    printer_target: Option<String>,
    paper_width: Option<String>,
    auto_cut: Option<bool>,
    open_cash_drawer_flag: Option<bool>,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let mut settings = {
        let app = state.lock().map_err(|e| e.to_string())?;
        let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::ensure_app_unlocked(&conn)?;
        get_settings_internal(&conn)?
    };

    if let Some(pt) = printer_type {
        settings.printer_type = pt;
    }
    if let Some(tgt) = printer_target {
        settings.printer_target = tgt;
    }
    if let Some(pw) = paper_width {
        settings.paper_width = pw;
    }
    if let Some(ac) = auto_cut {
        settings.auto_cut = ac;
    }
    if let Some(od) = open_cash_drawer_flag {
        settings.open_cash_drawer = od;
    }

    let sample = ReceiptPrintPayload {
        invoice_number: "TEST-0001".into(),
        invoice_date: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        invoice_type: "SALE".into(),
        party_name: "Hardware Diagnostics".into(),
        payment_method: "Cash".into(),
        subtotal: 100.0,
        discount_amount: 0.0,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        tax_amount: 18.0,
        round_off: 0.0,
        total_amount: 118.0,
        paid_amount: 118.0,
        items: vec![ReceiptPrintLine {
            name: "Thermal Printer Alignment Test Item".into(),
            quantity: 1.0,
            unit_price: 100.0,
            line_total: 100.0,
            is_additional_charge: false,
            tax_rate: Some(18.0),
        }],
        gstin: None,
        notes: Some("ESC/POS hardware check successful".into()),
        paper_width: Some(settings.paper_width.clone()),
        open_drawer: Some(settings.open_cash_drawer),
        force_show_tax: false,
        tax_mode: None,
        tax_preset: None,
        cgst_amount: None,
        sgst_amount: None,
        igst_amount: None,
        cess_amount: None,
        is_reverse_charge: false,
    };

    let bytes = format_escpos_receipt(&settings, &sample);
    send_raw_bytes(&settings.printer_type, &settings.printer_target, &bytes)
}

#[tauri::command]
pub fn open_cash_drawer(
    printer_type: Option<String>,
    printer_target: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let settings = {
        let app = state.lock().map_err(|e| e.to_string())?;
        let conn = app.db.conn.lock().map_err(|e| e.to_string())?;
        crate::commands::ensure_app_unlocked(&conn)?;
        get_settings_internal(&conn)?
    };
    let p_type = printer_type.unwrap_or(settings.printer_type);
    let p_target = printer_target.unwrap_or(settings.printer_target);
    let mut bytes = Vec::with_capacity(7);
    bytes.extend_from_slice(&ESC_INIT);
    bytes.extend_from_slice(&ESC_DRAWER_PULSE);
    send_raw_bytes(&p_type, &p_target, &bytes)
}
