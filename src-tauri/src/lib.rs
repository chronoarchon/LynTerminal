pub mod ledger;
pub mod notifications;
pub mod db;
pub mod models;
pub mod commands;
pub mod gst;
pub mod printer;

use db::DatabaseManager;
use commands::AppState;
use std::sync::Mutex;
use tauri::Manager;

#[cfg(target_os = "macos")]
fn build_macos_menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{AboutMetadata, MenuBuilder, PredefinedMenuItem, SubmenuBuilder};

    let about_meta = AboutMetadata {
        name: Some("LynTerminal".into()),
        version: Some(app.package_info().version.to_string()),
        copyright: Some("© 2026 Wintershogun Tech Studio".into()),
        ..Default::default()
    };

    let app_menu = SubmenuBuilder::new(app, "LynTerminal")
        .item(&PredefinedMenuItem::about(app, Some("About LynTerminal"), Some(about_meta))?)
        .separator()
        .item(&PredefinedMenuItem::services(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::hide(app, None)?)
        .item(&PredefinedMenuItem::hide_others(app, None)?)
        .item(&PredefinedMenuItem::show_all(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::quit(app, None)?)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .item(&PredefinedMenuItem::undo(app, None)?)
        .item(&PredefinedMenuItem::redo(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, None)?)
        .item(&PredefinedMenuItem::copy(app, None)?)
        .item(&PredefinedMenuItem::paste(app, None)?)
        .item(&PredefinedMenuItem::select_all(app, None)?)
        .build()?;

    let window_menu = SubmenuBuilder::new(app, "Window")
        .item(&PredefinedMenuItem::minimize(app, None)?)
        .item(&PredefinedMenuItem::maximize(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::close_window(app, None)?)
        .build()?;

    MenuBuilder::new(app)
        .item(&app_menu)
        .item(&edit_menu)
        .item(&window_menu)
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let db = match DatabaseManager::new() {
        Ok(db) => db,
        Err(err) => {
            crate::db::handle_fatal_startup_db_error(&err);
            std::process::exit(1);
        }
    };
    let state = Mutex::new(AppState { db });

    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            notifications::start(app.handle().clone());
            // Instantly reveal and focus the window upon launch without artificial delay
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.unminimize();
                let _ = main_win.show();
                let _ = main_win.set_focus();
            }
            Ok(())
        });

    #[cfg(desktop)]
    {
        builder = builder
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_process::init());
    }

    #[cfg(target_os = "macos")]
    {
        builder = builder.menu(build_macos_menu);
    }

    let app = builder
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            notifications::list_business_alerts,
            notifications::dispatch_windows_notifications,
            notifications::mark_alert_read,
            ledger::preview_invoice_mutation,
            ledger::commit_invoice_mutation,
            ledger::checkout_with_previous_balance,
            ledger::full_edit_invoice,
            ledger::create_partial_sales_return,
            ledger::list_supplier_credit_schedules,
            ledger::update_supplier_credit_schedule,
            commands::show_main_window,
            commands::record_deposit,
            commands::get_settings,
            commands::save_settings,
            commands::list_items,
            commands::save_item,
            commands::delete_item,
            commands::adjust_stock,
            commands::get_stock_movements,
            commands::list_parties,
            commands::save_party,
            commands::delete_party,
            commands::create_invoice,
            commands::list_invoices,
            commands::get_invoice,
            commands::update_invoice_details,
            commands::delete_invoice,
            commands::void_or_delete_invoice,
            commands::export_invoice_pdf,
            commands::save_invoice_pdf_file,
            commands::open_invoice_pdf,
            commands::quick_create_product,
            commands::create_database_backup,
            commands::list_database_backups,
            commands::restore_database_backup,
            commands::generate_low_stock_po,
            commands::list_purchase_orders,
            commands::record_cash_closing,
            commands::list_cash_closings,
            commands::transfer_godown_stock,
            commands::create_estimate,
            commands::list_estimates,
            commands::get_estimate,
            commands::convert_estimate_to_invoice,
            commands::get_customer_aging_analysis,
            commands::create_purchase_return,
            commands::list_purchase_returns,
            commands::list_bank_accounts,
            commands::save_bank_account,
            commands::delete_bank_account,
            commands::transfer_cash_bank,
            commands::list_business_loans,
            commands::list_business_loan_transactions,
            commands::save_business_loan,
            commands::create_business_loan_with_drawdown,
            commands::record_loan_transaction,
            commands::pay_supplier_bill,
            commands::record_payment,
            commands::list_payments,
            commands::list_expenses,
            commands::save_expense,
            commands::delete_expense,
            commands::get_dashboard_summary,
            commands::get_daybook,
            commands::get_cash_shift,
            commands::get_audit_logs,
            commands::seed_demo_data,
            commands::list_recurring_bills,
            commands::save_recurring_bill,
            commands::delete_recurring_bill,
            commands::pay_recurring_bill,
            commands::list_employees,
            commands::save_employee,
            commands::delete_employee,
            commands::record_attendance,
            commands::list_attendance,
            commands::pay_salary,
            commands::list_salary_payments,
            commands::get_staff_stats,
            commands::update_opening_capital,
            commands::switch_currency_and_reset_data,
            commands::clear_all_data,
            commands::get_auth_state,
            commands::complete_setup,
            commands::verify_unlock_password,
            commands::set_app_locked,
            commands::reset_password_with_recovery_code,
            commands::change_password,
            commands::disable_password,
            commands::get_recovery_code,
            commands::restart_app,
            commands::create_pre_update_backup,
            commands::download_update_binary,
            commands::verify_update_binary,
            commands::apply_update_and_restart,
            commands::check_app_update,
            commands::apply_app_update,
            commands::get_license_status,
            commands::activate_license,
            // Indian GST & Statutory Accounting commands
            gst::get_gst_settings,
            gst::save_gst_settings,
            gst::get_party_gst_profile,
            gst::save_party_gst_profile,
            gst::get_item_gst_profile,
            gst::save_item_gst_profile,
            gst::create_gst_invoice,
            gst::get_gst_invoice,
            gst::list_gst_invoices,
            gst::get_sundry_debtors_aging,
            gst::get_sundry_creditors_aging,
            gst::get_party_pending_bills,
            gst::settle_bill_by_bill,
            gst::get_gstr1_report,
            gst::get_gstr3b_report,
            gst::list_rcm_purchases,
            gst::mark_rcm_tax_paid,
            // Hardware Thermal Printer & Cash Drawer Engine
            printer::list_printers,
            printer::print_raw_escpos,
            printer::test_print_receipt,
            printer::open_cash_drawer,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LynTerminal application");

    app.run(|app_handle, event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen {
            has_visible_windows,
            ..
        } = event
        {
            if !has_visible_windows {
                if let Some(main_win) = app_handle.get_webview_window("main") {
                    let _ = main_win.unminimize();
                    let _ = main_win.show();
                    let _ = main_win.set_focus();
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        let _ = (app_handle, event);
    });
}

#[cfg(test)]
mod v170_unit_tests {
    use super::db::DatabaseManager;
    use super::{commands, gst, models};
    use rusqlite::{params, Connection};

    fn insert_party(
        conn: &Connection,
        id: &str,
        name: &str,
        party_type: &str,
        tax_number: &str,
        opening_balance: f64,
        current_balance: f64,
    ) {
        conn.execute(
            "INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
             VALUES (?1, ?2, ?3, '9999999999', '', '', ?4, ?5, ?6, '2026-11-01T00:00:00Z')",
            params![id, name, party_type, tax_number, opening_balance, current_balance],
        )
        .unwrap();
    }

    fn insert_item(
        conn: &Connection,
        id: &str,
        name: &str,
        purchase_price: f64,
        sale_price: f64,
        tax_rate: f64,
    ) {
        conn.execute(
            "INSERT INTO items (id, name, sku, barcode, category, unit, purchase_price, sale_price, stock_quantity, min_stock_alert, godown, tax_rate, created_at)
             VALUES (?1, ?2, ?1, ?1, 'General', 'kg', ?3, ?4, 20.0, 5.0, 'Main Store', ?5, '2026-11-01T00:00:00Z')",
            params![id, name, purchase_price, sale_price, tax_rate],
        )
        .unwrap();
    }

    fn gst_test_item(taxable: f64, cgst: f64, sgst: f64) -> gst::CreateGstItemPayload {
        let rate = (cgst + sgst) * 100.0 / taxable;
        gst::CreateGstItemPayload {
            item_id: None, item_name: "Test line".into(), hsn_code: "8471".into(),
            quantity: 1.0, unit: "pcs".into(), rate: taxable, discount_amount: 0.0,
            taxable_amount: taxable, tax_rate: rate, cgst_rate: rate / 2.0,
            cgst_amount: cgst, sgst_rate: rate / 2.0, sgst_amount: sgst,
            igst_rate: 0.0, igst_amount: 0.0, cess_rate: 0.0, cess_amount: 0.0,
            line_total: taxable + cgst + sgst, is_additional_charge: false,
        }
    }

    fn configure_test_gst(conn: &Connection) {
        conn.execute("UPDATE gst_settings SET is_enabled = 1, gstin = '27AABCU9603R1ZN', legal_name = 'Test Store', state_code = '27', state_name = 'Maharashtra' WHERE id = 1", []).unwrap();
        conn.execute("UPDATE settings SET currency_code = 'INR', tax_mode = 'EXCLUSIVE' WHERE id = 1", []).unwrap();
    }

    #[test]
    fn no_gst_settings_survive_general_save() {
        let db = DatabaseManager::in_memory().unwrap();
        let conn = db.conn.lock().unwrap();
        let settings = commands::get_settings_internal(&conn).unwrap();
        commands::save_settings_internal(&conn, settings).unwrap();
        assert!(!gst::get_gst_settings_internal(&conn).unwrap().is_enabled);
    }

    #[test]
    fn invoice_rejects_bad_lines_and_snapshots_cost() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        insert_item(&conn, "stock-one", "Stock item", 40.0, 100.0, 0.0);
        conn.execute("UPDATE items SET stock_quantity = 3 WHERE id = 'stock-one'", []).unwrap();
        let mut invoice = models::InvoicePayload {
            invoice_type: "SALE".into(), party_id: None, party_name: "Walk-in".into(),
            invoice_date: "2026-12-01".into(), due_date: "2026-12-01".into(),
            subtotal: 200.0, discount_amount: 0.0, gross_discount_amount: 0.0,
            discount_percent: 0.0, tax_amount: 0.0, total_amount: 200.0,
            paid_amount: -5.0, payment_method: "Cash".into(), notes: "".into(),
            items: vec![models::InvoiceItemPayload {
                item_id: Some("stock-one".into()), item_name: "Stock item".into(),
                quantity: 2.0, unit: "kg".into(), unit_price: 100.0,
                discount_percent: 0.0, tax_rate: 0.0, line_total: 200.0,
                is_additional_charge: false,
            }], reference: None, bank_account_id: None,
            idempotency_key: None,
        };
        invoice.items[0].quantity = -2.0;
        assert!(commands::create_invoice_internal(&mut conn, invoice.clone()).is_err());
            invoice.items[0].quantity = 4.0;
            invoice.items[0].line_total = 400.0;
            invoice.subtotal = 400.0;
            invoice.total_amount = 400.0;
            invoice.paid_amount = 400.0;
            assert!(commands::create_invoice_internal(&mut conn, invoice.clone()).unwrap_err().contains("stock"));
            invoice.items[0].quantity = 2.0;
            invoice.items[0].line_total = 200.0;
            invoice.subtotal = 200.0;
            invoice.total_amount = 201.0;
            invoice.paid_amount = 201.0;
            assert!(commands::create_invoice_internal(&mut conn, invoice.clone()).unwrap_err().contains("totals"));
            invoice.total_amount = 200.0;
            invoice.paid_amount = 200.0;
            invoice.payment_method = "Split (1 Cash + 1 Card)".into();
            assert!(commands::create_invoice_internal(&mut conn, invoice.clone()).unwrap_err().contains("Split tender"));
            invoice.payment_method = "Cash".into();
            invoice.paid_amount = 200.0;
            let created = commands::create_invoice_internal(&mut conn, invoice).unwrap();
        assert_eq!(created.invoice.paid_amount, 200.0);
        conn.execute("UPDATE items SET purchase_price = 80 WHERE id = 'stock-one'", []).unwrap();
        let cost: f64 = conn.query_row("SELECT cost_price FROM invoice_items WHERE invoice_id = ?1", params![created.invoice.id], |r| r.get(0)).unwrap();
        assert_eq!(cost, 40.0);
    }

    #[test]
    fn gst_invoice_requires_enabled_supplier_profile() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        let err = gst::create_gst_invoice_internal(&mut conn, gst::CreateGstInvoicePayload {
            invoice_type: "SALE".into(), party_id: None, party_name: "Walk-in".into(),
            invoice_date: "2026-12-01".into(), due_date: "2026-12-01".into(),
            subtotal: 100.0, discount_amount: 0.0, gross_discount_amount: 0.0,
            discount_percent: 0.0, total_tax: 0.0, cgst_amount: 0.0, sgst_amount: 0.0,
            igst_amount: 0.0, cess_amount: 0.0, round_off: 0.0, total_amount: 100.0,
            paid_amount: 0.0, payment_method: "Cash".into(), notes: "".into(),
            reference: None, place_of_supply: "".into(), pos_state_code: "".into(),
            pos_state_name: "".into(), customer_gstin: "".into(), is_interstate: false,
            is_reverse_charge: false, eway_bill_no: None, vehicle_no: None,
            transporter_name: None, bill_reference_type: "New Ref".into(),
            items: vec![gst_test_item(100.0, 0.0, 0.0)], bank_account_id: None,
            idempotency_key: None,
        }).unwrap_err();
        assert!(err.contains("GST invoicing requires enabled"));
    }

    #[test]
    fn estimate_discount_is_allocated_to_converted_lines() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        conn.execute("INSERT INTO estimates (id, estimate_number, party_name, estimate_date, expiry_date, subtotal, tax_amount, total_amount, status, notes, created_at)
            VALUES ('e1', 'EST-00001', 'Walk-in', '2026-12-01', '2026-12-31', 270, 0, 270, 'DRAFT', '', '')", []).unwrap();
        conn.execute("INSERT INTO estimate_items (id, estimate_id, item_name, quantity, unit, unit_price, discount_percent, tax_rate, line_total)
            VALUES ('ei1', 'e1', 'A', 1, 'pcs', 100, 0, 0, 100), ('ei2', 'e1', 'B', 1, 'pcs', 200, 0, 0, 200)", []).unwrap();
        let invoice = commands::convert_estimate_to_invoice_internal(&mut conn, "e1".into(), "Cash".into()).unwrap();
        let (sum, discounts): (f64, f64) = conn.query_row(
            "SELECT SUM(line_total), SUM(discount_percent) FROM invoice_items WHERE invoice_id = ?1",
            params![invoice.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert!((sum - 270.0).abs() < 0.01);
        assert!((discounts - 20.0).abs() < 0.01);
    }

    #[test]
    fn estimate_conversion_allocates_discount_across_gst_rates() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        configure_test_gst(&conn);
        conn.execute("INSERT INTO estimates (id, estimate_number, party_name, estimate_date, expiry_date, subtotal, tax_amount, total_amount, status, notes, created_at)
            VALUES ('e-gst', 'EST-00001', 'Walk-in', '2026-12-01', '2026-12-31', 270, 36.9, 306.9, 'DRAFT', '', '')", []).unwrap();
        conn.execute("INSERT INTO estimate_items (id, estimate_id, item_name, quantity, unit, unit_price, discount_percent, tax_rate, line_total)
            VALUES ('eg1', 'e-gst', 'A', 1, 'pcs', 100, 0, 5, 105), ('eg2', 'e-gst', 'B', 1, 'pcs', 200, 0, 18, 236)", []).unwrap();
        let invoice = commands::convert_estimate_to_invoice_internal(&mut conn, "e-gst".into(), "Cash".into()).unwrap();
        let (taxable, tax, total): (f64, f64, f64) = conn.query_row(
            "SELECT SUM(taxable_amount), SUM(cgst_amount + sgst_amount + igst_amount), SUM(line_total) FROM gst_invoice_items WHERE invoice_id = ?1",
            params![invoice.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
        assert!((taxable - invoice.subtotal).abs() < 0.01);
        assert!((tax - invoice.tax_amount).abs() < 0.01);
        assert!((total - invoice.total_amount).abs() < 0.01);
    }

    #[test]
    fn inclusive_purchase_return_does_not_add_tax_and_checks_stock() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        conn.execute("UPDATE settings SET tax_mode = 'INCLUSIVE' WHERE id = 1", []).unwrap();
        insert_item(&conn, "ret-item", "Return item", 80.0, 118.0, 18.0);
        let payload = models::PurchaseReturnPayload {
            party_id: None, party_name: "Supplier".into(), return_date: "2026-12-01".into(),
            reason: "Damaged".into(), notes: "".into(),
            return_of_invoice_id: None, source_gstin: None, cess_amount: 0.0, is_reverse_charge: false,
            items: vec![models::InvoiceItemPayload {
                item_id: Some("ret-item".into()), item_name: "Return item".into(),
                quantity: 1.0, unit: "kg".into(), unit_price: 118.0,
                discount_percent: 0.0, tax_rate: 18.0, line_total: 118.0,
                is_additional_charge: false,
            }],
        };
        let created = commands::create_purchase_return_internal(&mut conn, payload.clone()).unwrap();
        assert!((created.total_amount - 118.0).abs() < 0.01);
        let mut overstock = payload;
        overstock.items[0].quantity = 20.0;
        assert!(commands::create_purchase_return_internal(&mut conn, overstock).is_err());
    }

    #[test]
    fn unknown_transfer_direction_is_rejected_without_mutation() {
        let db = DatabaseManager::in_memory().unwrap();
        let conn = db.conn.lock().unwrap();
        assert!(commands::transfer_cash_bank_internal(&conn, "UNKNOWN", "", 10.0, "").is_err());
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM cash_bank_transfers", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn duplicate_shift_closing_is_rejected() {
        let db = DatabaseManager::in_memory().unwrap();
        let conn = db.conn.lock().unwrap();
        let closing = models::CashClosing {
            id: "".into(), shift_date: "2026-12-01".into(), opening_cash: 0.0,
            sales_cash: 0.0, expected_cash: 0.0, actual_cash: 0.0, variance: 0.0,
            notes: "".into(), closed_at: "".into(),
        };
        commands::record_cash_closing_internal(&conn, closing.clone()).unwrap();
        assert!(commands::record_cash_closing_internal(&conn, closing).unwrap_err().contains("already recorded"));
    }

    #[test]
    fn payment_rejects_invoice_from_another_party() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        insert_party(&conn, "pay-a", "A", "CUSTOMER", "", 0.0, 100.0);
        insert_party(&conn, "pay-b", "B", "CUSTOMER", "", 0.0, 0.0);
        conn.execute("INSERT INTO invoices (id, invoice_number, invoice_type, party_id, party_name,
            invoice_date, due_date, subtotal, discount_amount, tax_amount, total_amount,
            paid_amount, status, payment_method, notes, created_at)
            VALUES ('inv-pay', 'INV-PAY', 'SALE', 'pay-a', 'A', '2026-12-01', '2026-12-01',
            100, 0, 0, 100, 0, 'UNPAID', 'Credit', '', '')", []).unwrap();
        let payment = models::Payment {
            id: "".into(), invoice_id: Some("inv-pay".into()), party_id: "pay-b".into(),
            party_name: "B".into(), amount: 50.0, payment_type: "IN".into(),
            payment_method: "Cash".into(), payment_date: "2026-12-01".into(),
            reference: "".into(), notes: "".into(), bank_account_id: None,
        };
        assert!(commands::record_payment_internal(&mut conn, payment).unwrap_err().contains("party"));
    }

    #[test]
    fn godown_transfer_does_not_merge_different_skus_by_name() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        insert_item(&conn, "sku-a", "Shared name", 10.0, 20.0, 0.0);
        insert_item(&conn, "sku-b", "Shared name", 10.0, 20.0, 0.0);
        conn.execute("UPDATE items SET godown = 'Second' WHERE id = 'sku-b'", []).unwrap();
        commands::transfer_godown_stock_internal(&mut conn, models::StockTransferPayload {
            item_id: "sku-a".into(), from_godown: "Main Store".into(),
            to_godown: "Second".into(), quantity: 5.0, notes: "".into(),
        }).unwrap();
        let other_stock: f64 = conn.query_row("SELECT stock_quantity FROM items WHERE id = 'sku-b'", [], |r| r.get(0)).unwrap();
        let new_stock: f64 = conn.query_row("SELECT stock_quantity FROM items WHERE sku = 'sku-a' AND godown = 'Second'", [], |r| r.get(0)).unwrap();
        assert_eq!(other_stock, 20.0);
        assert_eq!(new_stock, 5.0);
        assert!(commands::transfer_godown_stock_internal(&mut conn, models::StockTransferPayload {
            item_id: "sku-a".into(), from_godown: "Wrong".into(),
            to_godown: "Second".into(), quantity: 1.0, notes: "".into(),
        }).is_err());
    }

    #[test]
    fn gstr1_b2b_preserves_mixed_tax_rate_buckets() {
        let db = DatabaseManager::in_memory().unwrap();
        let mut conn = db.conn.lock().unwrap();
        configure_test_gst(&conn);
        insert_party(&conn, "mixed-buyer", "Mixed Buyer", "CUSTOMER", "27AABCU9603R1ZN", 0.0, 0.0);
        gst::create_gst_invoice_internal(&mut conn, gst::CreateGstInvoicePayload {
            invoice_type: "SALE".into(), party_id: Some("mixed-buyer".into()),
            party_name: "Mixed Buyer".into(), invoice_date: "2026-12-01".into(),
            due_date: "2026-12-01".into(), subtotal: 200.0, discount_amount: 0.0,
            gross_discount_amount: 0.0, discount_percent: 0.0, total_tax: 23.0,
            cgst_amount: 11.5, sgst_amount: 11.5, igst_amount: 0.0,
            cess_amount: 0.0, round_off: 0.0, total_amount: 223.0,
            paid_amount: 0.0, payment_method: "Cash".into(), notes: "".into(),
            reference: None, place_of_supply: "27-Maharashtra".into(),
            pos_state_code: "27".into(), pos_state_name: "Maharashtra".into(),
            customer_gstin: "27AABCU9603R1ZN".into(), is_interstate: false,
            is_reverse_charge: false, eway_bill_no: None, vehicle_no: None,
            transporter_name: None, bill_reference_type: "New Ref".into(),
            items: vec![gst_test_item(100.0, 2.5, 2.5), gst_test_item(100.0, 9.0, 9.0)],
            bank_account_id: None,
            idempotency_key: None,
        }).unwrap();
        let report = gst::get_gstr1_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
        assert_eq!(report.b2b.len(), 1);
        let buckets = &report.b2b[0].rate_items;
        assert_eq!(buckets.len(), 2);
        assert!((buckets[0].tax_rate - 5.0).abs() < 0.01);
        assert!((buckets[1].tax_rate - 18.0).abs() < 0.01);
        assert!((buckets.iter().map(|b| b.taxable_value).sum::<f64>() - 200.0).abs() < 0.01);
    }

    #[test]
    fn test_gst_invoice_synthesis_exclusive_and_interstate_fallback() {
        let db = DatabaseManager::in_memory().expect("in_memory db");
        let mut conn = db.conn.lock().unwrap();

        // Set supplier state 27 (Maharashtra) and EXCLUSIVE tax mode
        conn.execute(
            "UPDATE settings SET tax_mode = 'EXCLUSIVE', default_tax_rate = 18.0 WHERE id = 1",
            [],
        )
        .unwrap();
        gst::save_gst_settings_internal(
            &conn,
            gst::GstSettings {
                is_enabled: true,
                gstin: "27AABCU9603R1ZN".into(),
                legal_name: "Test Store".into(),
                trade_name: "Test Store".into(),
                state_code: "27".into(),
                state_name: "Maharashtra".into(),
                pan: "AABCU9603R".into(),
                gst_composition: false,
                einvoice_enabled: false,
                eway_bill_threshold: 50000.0,
                lut_number: "".into(),
                bank_name: "".into(),
                bank_account_no: "".into(),
                bank_ifsc: "".into(),
                bank_branch: "".into(),
                upi_id: "".into(),
            },
        )
        .unwrap();

        // Create interstate customer (state 29 - Karnataka)
        let party_id = "party-ka-1".to_string();
        insert_party(&conn, &party_id, "Karnataka Buyer", "CUSTOMER", "29AABCU9603R1ZJ", 0.0, 0.0);
        gst::save_party_gst_profile_internal(
            &conn,
            gst::GstPartyProfile {
                party_id: party_id.clone(),
                gstin: "29AABCU9603R1ZJ".into(),
                state_code: "29".into(),
                state_name: "Karnataka".into(),
                pan: "AABCU9603R".into(),
                gst_type: "REGULAR".into(),
                credit_limit: 0.0,
                credit_period_days: 30,
                tally_ledger_group: "Sundry Debtors".into(),
            },
        )
        .unwrap();

        // Create standard POS invoice with 10% line discount in EXCLUSIVE mode
        let inv = commands::create_invoice_internal(
            &mut conn,
            models::InvoicePayload {
                invoice_type: "SALE".into(),
                party_id: Some(party_id.clone()),
                party_name: "Karnataka Buyer".into(),
                invoice_date: "2026-11-27".into(),
                due_date: "2026-11-27".into(),
                subtotal: 900.0,
                discount_amount: 0.0,
                gross_discount_amount: 0.0,
                discount_percent: 0.0,
                tax_amount: 162.0,
                total_amount: 1062.0,
                paid_amount: 1062.0,
                payment_method: "Cash".into(),
                notes: "POS Sale".into(),
                reference: None,
                bank_account_id: None,
                items: vec![models::InvoiceItemPayload {
                    item_id: None,
                    item_name: "Router".into(),
                    quantity: 1.0,
                    unit: "pcs".into(),
                    unit_price: 1000.0,
                    discount_percent: 10.0,
                    tax_rate: 18.0,
                    line_total: 900.0,
                    is_additional_charge: false,
                }],
                idempotency_key: None,
            },
        )
        .unwrap();

        let full = gst::get_gst_invoice_internal(&conn, &inv.invoice.id).unwrap();
        assert!(full.gst_info.is_interstate, "Should detect interstate from gst_parties.state_code");
        assert!((full.gst_info.igst_amount - 162.0).abs() < 0.01);
        assert!((full.gst_info.cgst_amount - 0.0).abs() < 0.01);
        assert_eq!(full.gst_items.len(), 1);
        assert!((full.gst_items[0].taxable_amount - 900.0).abs() < 0.01);
        assert!((full.gst_items[0].discount_amount - 100.0).abs() < 0.01);
        assert!((full.gst_items[0].igst_amount - 162.0).abs() < 0.01);
    }

    #[test]
    fn test_gstr3b_rcm_composition_and_debit_note_itc() {
        let db = DatabaseManager::in_memory().expect("in_memory db");
        let mut conn = db.conn.lock().unwrap();
        conn.execute("UPDATE settings SET currency_code = 'INR', tax_mode = 'EXCLUSIVE' WHERE id = 1", []).unwrap();

        gst::save_gst_settings_internal(
            &conn,
            gst::GstSettings {
                is_enabled: true,
                gstin: "27AABCU9603R1ZN".into(),
                legal_name: "Test Store".into(),
                trade_name: "Test Store".into(),
                state_code: "27".into(),
                state_name: "Maharashtra".into(),
                pan: "AABCU9603R".into(),
                gst_composition: false,
                einvoice_enabled: false,
                eway_bill_threshold: 50000.0,
                lut_number: "".into(),
                bank_name: "".into(),
                bank_account_no: "".into(),
                bank_ifsc: "".into(),
                bank_branch: "".into(),
                upi_id: "".into(),
            },
        )
        .unwrap();

        let item_id = "item-coffee-1".to_string();
        insert_item(&conn, &item_id, "Coffee Beans", 500.0, 800.0, 18.0);

        // Registered regular vendor
        let reg_vendor_id = "vendor-reg-1".to_string();
        insert_party(&conn, &reg_vendor_id, "Reg Vendor", "VENDOR", "27AABCV1234A1ZY", 0.0, 0.0);
        gst::save_party_gst_profile_internal(
            &conn,
            gst::GstPartyProfile {
                party_id: reg_vendor_id.clone(),
                gstin: "27AABCV1234A1ZY".into(),
                state_code: "27".into(),
                state_name: "Maharashtra".into(),
                pan: "AABCV1234A".into(),
                gst_type: "REGULAR".into(),
                credit_limit: 0.0,
                credit_period_days: 30,
                tally_ledger_group: "Sundry Creditors".into(),
            },
        )
        .unwrap();

        // Composition vendor
        let comp_vendor_id = "vendor-comp-1".to_string();
        insert_party(&conn, &comp_vendor_id, "Comp Vendor", "VENDOR", "27AABCC1234A1Z5", 0.0, 0.0);
        gst::save_party_gst_profile_internal(
            &conn,
            gst::GstPartyProfile {
                party_id: comp_vendor_id.clone(),
                gstin: "27AABCC1234A1ZH".into(),
                state_code: "27".into(),
                state_name: "Maharashtra".into(),
                pan: "AABCC1234A".into(),
                gst_type: "COMPOSITION".into(),
                credit_limit: 0.0,
                credit_period_days: 30,
                tally_ledger_group: "Sundry Creditors".into(),
            },
        )
        .unwrap();

        // 1) Regular Purchase: 1000 taxable, 90 CGST + 90 SGST
        gst::create_gst_invoice_internal(
            &mut conn,
            gst::CreateGstInvoicePayload {
                invoice_type: "PURCHASE".into(),
                party_id: Some(reg_vendor_id.clone()),
                party_name: "Reg Vendor".into(),
                invoice_date: "2026-11-10".into(),
                due_date: "2026-11-10".into(),
                subtotal: 1000.0,
                discount_amount: 0.0,
                gross_discount_amount: 0.0,
                discount_percent: 0.0,
                total_tax: 180.0,
                cgst_amount: 90.0,
                sgst_amount: 90.0,
                igst_amount: 0.0,
                cess_amount: 0.0,
                round_off: 0.0,
                total_amount: 1180.0,
                paid_amount: 1180.0,
                payment_method: "Cash".into(),
                notes: "Reg Purchase".into(),
                reference: None,
                place_of_supply: "27-Maharashtra".into(),
                pos_state_code: "27".into(),
                pos_state_name: "Maharashtra".into(),
                customer_gstin: "27AABCV1234A1ZY".into(),
                is_interstate: false,
                is_reverse_charge: false,
                eway_bill_no: None,
                vehicle_no: None,
                transporter_name: None,
                bill_reference_type: "New Ref".into(),
                bank_account_id: None,
                items: vec![gst_test_item(1000.0, 90.0, 90.0)],
                idempotency_key: None,
            },
        )
        .unwrap();

        // 2) RCM Purchase from unregistered vendor: 500 taxable, 45 CGST + 45 SGST
        gst::create_gst_invoice_internal(
            &mut conn,
            gst::CreateGstInvoicePayload {
                invoice_type: "PURCHASE".into(),
                party_id: None,
                party_name: "Unregistered GTA".into(),
                invoice_date: "2026-11-12".into(),
                due_date: "2026-11-12".into(),
                subtotal: 500.0,
                discount_amount: 0.0,
                gross_discount_amount: 0.0,
                discount_percent: 0.0,
                total_tax: 90.0,
                cgst_amount: 45.0,
                sgst_amount: 45.0,
                igst_amount: 0.0,
                cess_amount: 0.0,
                round_off: 0.0,
                total_amount: 500.0,
                paid_amount: 500.0,
                payment_method: "Cash".into(),
                notes: "RCM Freight".into(),
                reference: None,
                place_of_supply: "27-Maharashtra".into(),
                pos_state_code: "27".into(),
                pos_state_name: "Maharashtra".into(),
                customer_gstin: "".into(),
                is_interstate: false,
                is_reverse_charge: true,
                eway_bill_no: None,
                vehicle_no: None,
                transporter_name: None,
                bill_reference_type: "New Ref".into(),
                bank_account_id: None,
                items: vec![gst_test_item(500.0, 45.0, 45.0)],
                idempotency_key: None,
            },
        )
        .unwrap();

        // 3) Composition Vendor Purchase: 200 taxable, 18+18 (must be INELIGIBLE ITC)
        gst::create_gst_invoice_internal(
            &mut conn,
            gst::CreateGstInvoicePayload {
                invoice_type: "PURCHASE".into(),
                party_id: Some(comp_vendor_id.clone()),
                party_name: "Comp Vendor".into(),
                invoice_date: "2026-11-15".into(),
                due_date: "2026-11-15".into(),
                subtotal: 200.0,
                discount_amount: 0.0,
                gross_discount_amount: 0.0,
                discount_percent: 0.0,
                total_tax: 36.0,
                cgst_amount: 18.0,
                sgst_amount: 18.0,
                igst_amount: 0.0,
                cess_amount: 0.0,
                round_off: 0.0,
                total_amount: 236.0,
                paid_amount: 236.0,
                payment_method: "Cash".into(),
                notes: "Comp Purchase".into(),
                reference: None,
                place_of_supply: "27-Maharashtra".into(),
                pos_state_code: "27".into(),
                pos_state_name: "Maharashtra".into(),
                customer_gstin: "27AABCC1234A1ZH".into(),
                is_interstate: false,
                is_reverse_charge: false,
                eway_bill_no: None,
                vehicle_no: None,
                transporter_name: None,
                bill_reference_type: "New Ref".into(),
                bank_account_id: None,
                items: vec![gst_test_item(200.0, 18.0, 18.0)],
                idempotency_key: None,
            },
        )
        .unwrap();

        // 4) Purchase Return Debit Note against Reg Vendor: 500 + 18% GST = 590 (90 tax reversal)
        commands::create_purchase_return_internal(
            &mut conn,
            models::PurchaseReturnPayload {
                party_id: Some(reg_vendor_id.clone()),
                party_name: "Reg Vendor".into(),
                return_date: "2026-11-18".into(),
                reason: "Damaged".into(),
                notes: "DN".into(),
                return_of_invoice_id: None,
                source_gstin: None,
                cess_amount: 0.0,
                is_reverse_charge: false,
                items: vec![models::InvoiceItemPayload {
                    item_id: Some(item_id.clone()),
                    item_name: "Coffee Beans".into(),
                    quantity: 1.0,
                    unit: "kg".into(),
                    unit_price: 500.0,
                    discount_percent: 0.0,
                    tax_rate: 18.0,
                    line_total: 590.0,
                    is_additional_charge: false,
                }],
            },
        )
        .unwrap();

        // Mark RCM tax paid in cash (Section 9(3)/9(4) requires cash payment before claiming Table 4 ITC)
        conn.execute("UPDATE gst_invoices SET rcm_tax_paid = 1 WHERE is_reverse_charge = 1", []).unwrap();
        let r3b = gst::get_gstr3b_report_internal(&conn, "2026-11-01", "2026-11-30").unwrap();
        // RCM 3.1(d): 500 taxable, 45 CGST, 45 SGST
        assert!((r3b.table31.reverse_charge_taxable - 500.0).abs() < 0.01);
        assert!((r3b.table31.reverse_charge_cgst - 45.0).abs() < 0.01);
        assert!((r3b.table31.reverse_charge_sgst - 45.0).abs() < 0.01);
        // RCM must be paid in cash
        assert!((r3b.net_cash_payable - 90.0).abs() < 0.01);
        // Eligible ITC: Reg (90+90) + RCM (45+45) - DN (45+45) = 90 CGST + 90 SGST = 180 total
        assert!((r3b.table4_itc.itc_cgst - 90.0).abs() < 0.01, "itc_cgst = {}", r3b.table4_itc.itc_cgst);
        assert!((r3b.table4_itc.itc_sgst - 90.0).abs() < 0.01);
        assert!((r3b.table4_itc.itc_ineligible - 36.0).abs() < 0.01);
    }

    #[test]
    fn test_gstr1_doc_summary_credit_notes_and_aging_opening_balance() {
        let db = DatabaseManager::in_memory().expect("in_memory db");
        let mut conn = db.conn.lock().unwrap();
        configure_test_gst(&conn);

        let cust_id = "cust-aging-1".to_string();
        insert_party(&conn, &cust_id, "Aging Customer", "CUSTOMER", "", 500.0, 500.0);

        // Create 1 unpaid credit invoice in the past (overdue)
        gst::create_gst_invoice_internal(
            &mut conn,
            gst::CreateGstInvoicePayload {
                invoice_type: "SALE".into(),
                party_id: Some(cust_id.clone()),
                party_name: "Aging Customer".into(),
                invoice_date: "2026-10-01".into(),
                due_date: "2026-10-15".into(),
                subtotal: 1000.0,
                discount_amount: 0.0,
                gross_discount_amount: 0.0,
                discount_percent: 0.0,
                total_tax: 0.0,
                cgst_amount: 0.0,
                sgst_amount: 0.0,
                igst_amount: 0.0,
                cess_amount: 0.0,
                round_off: 0.0,
                total_amount: 1000.0,
                paid_amount: 0.0,
                payment_method: "Cash".into(),
                notes: "".into(),
                reference: None,
                place_of_supply: "27-Maharashtra".into(),
                pos_state_code: "27".into(),
                pos_state_name: "Maharashtra".into(),
                customer_gstin: "".into(),
                is_interstate: false,
                is_reverse_charge: false,
                eway_bill_no: None,
                vehicle_no: None,
                transporter_name: None,
                bill_reference_type: "New Ref".into(),
                bank_account_id: None,
                items: vec![gst_test_item(1000.0, 0.0, 0.0)],
                idempotency_key: None,
            },
        )
        .unwrap();

        // Create 1 RETURN credit note in Nov
        gst::create_gst_invoice_internal(
            &mut conn,
            gst::CreateGstInvoicePayload {
                invoice_type: "RETURN".into(),
                party_id: Some(cust_id.clone()),
                party_name: "Aging Customer".into(),
                invoice_date: "2026-11-20".into(),
                due_date: "2026-11-20".into(),
                subtotal: 200.0,
                discount_amount: 0.0,
                gross_discount_amount: 0.0,
                discount_percent: 0.0,
                total_tax: 0.0,
                cgst_amount: 0.0,
                sgst_amount: 0.0,
                igst_amount: 0.0,
                cess_amount: 0.0,
                round_off: 0.0,
                total_amount: 200.0,
                paid_amount: 200.0,
                payment_method: "Cash".into(),
                notes: "".into(),
                reference: None,
                place_of_supply: "27-Maharashtra".into(),
                pos_state_code: "27".into(),
                pos_state_name: "Maharashtra".into(),
                customer_gstin: "".into(),
                is_interstate: false,
                is_reverse_charge: false,
                eway_bill_no: None,
                vehicle_no: None,
                transporter_name: None,
                bill_reference_type: "New Ref".into(),
                bank_account_id: None,
                items: vec![gst_test_item(200.0, 0.0, 0.0)],
                idempotency_key: None,
            },
        )
        .unwrap();

        // Reset party balance to 1500 (500 opening + 1000 bill) to verify unbilled opening balance inclusion
        conn.execute(
            "UPDATE parties SET current_balance = 1500.0 WHERE id = ?1",
            params![cust_id],
        )
        .unwrap();

        let aging = gst::get_sundry_debtors_aging_internal(&conn).unwrap();
        let c_aging = aging.iter().find(|a| a.party_id == cust_id).unwrap();
        assert_eq!(c_aging.pending_bills_count, 1);
        assert_eq!(c_aging.overdue_count, 1);
        let bucket_sum = c_aging.current_30 + c_aging.days_60 + c_aging.days_90 + c_aging.over_90;
        assert!((bucket_sum - 1500.0).abs() < 0.01, "Bucket sum {bucket_sum} must include unbilled opening balance");

        let gstr1 = gst::get_gstr1_report_internal(&conn, "2026-11-01", "2026-11-30").unwrap();
        assert!(
            gstr1.doc_summary.iter().any(|d| d.doc_type == "Credit Note" && d.total_count == 1),
            "GSTR-1 doc_summary must include Credit Note"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn test_windows_edition_enforces_inr_and_india_gst_only() {
        let db = DatabaseManager::in_memory().expect("in_memory db");
        let mut conn = db.conn.lock().unwrap();

        // 1. Fresh DB seed on Windows defaults strictly to INR / INDIA_GST
        let initial = commands::get_settings_internal(&conn).unwrap();
        assert_eq!(initial.currency_code, "INR");
        assert_eq!(initial.currency_symbol, "₹");
        assert_eq!(initial.tax_preset, "INDIA_GST");

        // 2. Onboarding setup rejects foreign currency payload and forces INR
        commands::complete_setup_internal(
            &conn,
            models::SetupPayload {
                username: "admin".into(),
                password: "".into(),
                recovery_code: "".into(),
                business_name: "Bharat Traders".into(),
                tagline: Some("Retail Store".into()),
                currency_symbol: Some("$".into()),
                currency_code: Some("USD".into()),
                gst_registered: true,
            },
        )
        .unwrap();

        let after_setup = commands::get_settings_internal(&conn).unwrap();
        assert_eq!(after_setup.currency_code, "INR");
        assert_eq!(after_setup.currency_symbol, "₹");
        assert_eq!(after_setup.tax_preset, "INDIA_GST");
        let gst_cfg = gst::get_gst_settings_internal(&conn).unwrap();
        assert!(gst_cfg.is_enabled, "India GST must remain enabled on Windows");

        // 3. save_settings prevents saving foreign currency or US/EU tax presets on Windows
        let mut spoofed = after_setup.clone();
        spoofed.currency_code = "EUR".into();
        spoofed.currency_symbol = "€".into();
        spoofed.tax_preset = "EU_UK_VAT".into();
        spoofed.tax_name = "VAT".into();
        let saved = commands::save_settings_internal(&conn, spoofed).unwrap();
        assert_eq!(saved.currency_code, "INR");
        assert_eq!(saved.currency_symbol, "₹");
        assert_eq!(saved.tax_preset, "INDIA_GST");
        assert_eq!(saved.tax_name, "GST");

        // 4. An unregistered fresh setup selects a genuine no-GST profile and keeps
        // the optional statutory GST screens disabled across startup.
        let unreg_db = DatabaseManager::in_memory().expect("in_memory unreg db");
        let unreg_conn = unreg_db.conn.lock().unwrap();
        commands::complete_setup_internal(
            &unreg_conn,
            models::SetupPayload {
                username: "admin".into(), password: "".into(), recovery_code: "".into(),
                business_name: "Local Shop".into(), tagline: None,
                currency_symbol: Some("₹".into()), currency_code: Some("INR".into()),
                gst_registered: false,
            },
        ).unwrap();
        let unregistered = commands::get_settings_internal(&unreg_conn).unwrap();
        assert_eq!(unregistered.tax_preset, "NO_TAX");
        assert_eq!(unregistered.default_tax_rate, 0.0);
        assert!(!unregistered.show_tax_on_invoice);
        assert!(!gst::get_gst_settings_internal(&unreg_conn).unwrap().is_enabled);
        let saved_unregistered = commands::save_settings_internal(&unreg_conn, unregistered).unwrap();
        assert_eq!(saved_unregistered.tax_preset, "NO_TAX");
        assert!(!gst::get_gst_settings_internal(&unreg_conn).unwrap().is_enabled);
        drop(unreg_conn);

        // 5. switch_currency_and_reset_data rejects non-INR currency on Windows
        let switch_res = commands::switch_currency_and_reset_data_internal(
            &mut conn,
            models::SwitchCurrencyPayload {
                new_currency_code: "USD".into(),
                new_currency_symbol: "$".into(),
                preserve_catalog: true,
            },
        );
        assert!(switch_res.is_err());
    }
}
