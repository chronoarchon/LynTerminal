use lynterminal_lib::{commands::*, db::DatabaseManager, gst::*, models::*};

fn fixture() -> DatabaseManager {
    let db = DatabaseManager::in_memory().unwrap();
    db.conn.lock().unwrap().execute_batch(
        "INSERT INTO items (id,name,sku,category,unit,purchase_price,sale_price,stock_quantity,min_stock_alert,godown,created_at)
         VALUES ('item','Item','','General','pcs',0,118,20,0,'Main','2026-12-01');
         INSERT INTO parties (id,name,party_type,phone,email,address,tax_number,opening_balance,current_balance,created_at)
         VALUES ('party','Party','CUSTOMER','','','','',0,0,'2026-12-01');
         UPDATE gst_settings SET state_code='27', state_name='Maharashtra' WHERE id=1;"
    ).unwrap();
    db
}

fn sale() -> InvoicePayload {
    serde_json::from_value(serde_json::json!({
        "invoice_type":"SALE", "party_id":"party", "party_name":"Party",
        "invoice_date":"2026-12-01", "due_date":"2026-12-01",
        "subtotal":100, "discount_amount":0, "tax_amount":18, "total_amount":118,
        "paid_amount":0, "payment_method":"CREDIT", "notes":"",
        "items":[{"item_id":"item","item_name":"Item","quantity":1,"unit":"pcs",
            "unit_price":100,"discount_percent":0,"tax_rate":18,"line_total":100}]
    }))
    .unwrap()
}

#[test]
fn unicode_customer_tax_text_never_panics() {
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    let invoice = create_invoice_internal(&mut conn, sale()).unwrap();
    for text in [
        "अ१२३४५६७८९",
        "€123456789012",
        "é1234567890123",
        "1अ12345678901",
    ] {
        conn.execute("UPDATE parties SET tax_number=?1", [text])
            .unwrap();
        let result = get_gst_invoice_internal(&conn, &invoice.invoice.id).unwrap();
        assert_eq!(result.gst_info.pos_state_code, "27");
        conn.execute("INSERT OR REPLACE INTO purchase_returns (id,return_number,party_id,party_name,return_date,total_amount,reason,notes,created_at) VALUES ('r','DN-1','party','Party','2026-12-01',118,'','','')", []).unwrap();
        conn.execute("INSERT OR REPLACE INTO purchase_return_items (id,return_id,item_id,item_name,quantity,unit,unit_price,line_total) VALUES ('ri','r','item','Item',1,'pcs',100,118)", []).unwrap();
        get_gstr3b_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
    }
}

#[test]
fn cancellation_retains_invoice_and_never_reuses_number() {
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    let first = create_invoice_internal(&mut conn, sale()).unwrap();
    void_or_delete_invoice_internal(
        &mut conn,
        first.invoice.id.clone(),
        "CANCEL".into(),
        "Duplicate".into(),
    )
    .unwrap();
    let status: String = conn
        .query_row(
            "SELECT status FROM invoices WHERE id=?1",
            [&first.invoice.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(status, "CANCELLED");
    let second = create_invoice_internal(&mut conn, sale()).unwrap();
    assert_ne!(first.invoice.invoice_number, second.invoice.invoice_number);
    assert!(
        void_or_delete_invoice_internal(
            &mut conn,
            first.invoice.id,
            "CANCEL".into(),
            "Again".into()
        )
        .is_err()
    );
}

#[test]
fn jpy_inclusive_checkout_uses_whole_yen_components() {
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    conn.execute(
        "UPDATE settings SET currency_code='JPY',tax_mode='INCLUSIVE'",
        [],
    )
    .unwrap();
    let mut payload = sale();
    payload.subtotal = 107.0;
    payload.tax_amount = 11.0;
    payload.items[0].unit_price = 118.0;
    payload.items[0].line_total = 118.0;
    payload.items[0].tax_rate = 10.0;
    create_invoice_internal(&mut conn, payload).unwrap();
}

#[test]
fn service_sale_return_and_cancel_do_not_restock() {
    for action in ["RETURN", "CANCEL"] {
        let db = fixture();
        let mut conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO gst_items (item_id,is_service) VALUES ('item',1)",
            [],
        )
        .unwrap();
        let invoice = create_invoice_internal(&mut conn, sale()).unwrap();
        void_or_delete_invoice_internal(
            &mut conn,
            invoice.invoice.id,
            action.into(),
            "test".into(),
        )
        .unwrap();
        let stock: f64 = conn
            .query_row("SELECT stock_quantity FROM items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stock, 20.0);
        let movements: i64 = conn
            .query_row("SELECT COUNT(*) FROM stock_movements", [], |r| r.get(0))
            .unwrap();
        assert_eq!(movements, 0);
    }
}

#[test]
fn zero_cost_snapshot_survives_catalog_price_changes() {
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    create_invoice_internal(&mut conn, sale()).unwrap();
    conn.execute("UPDATE items SET purchase_price=70", [])
        .unwrap();
    let summary = get_dashboard_summary_internal(&conn).unwrap();
    assert_eq!(summary.net_profit, 100.0);
}

#[test]
fn synthesized_gst_uses_invoice_mode_and_bill_discount() {
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    conn.execute("UPDATE settings SET tax_mode='INCLUSIVE'", [])
        .unwrap();
    let mut payload = sale();
    payload.items[0].unit_price = 118.0;
    payload.items[0].line_total = 118.0;
    payload.discount_amount = 10.0;
    payload.gross_discount_amount = 11.8;
    payload.tax_amount = 16.2;
    payload.total_amount = 106.2;
    let invoice = create_invoice_internal(&mut conn, payload).unwrap();
    conn.execute("UPDATE settings SET tax_mode='EXCLUSIVE'", [])
        .unwrap();
    let detail = get_gst_invoice_internal(&conn, &invoice.invoice.id).unwrap();
    assert!((detail.gst_items[0].taxable_amount - 90.0).abs() < 0.001);
    assert!((detail.gst_items[0].line_total - 106.2).abs() < 0.001);
}

#[test]
fn restore_rejects_foreign_key_orphans_before_changing_live_data() {
    let path = std::env::temp_dir().join(format!(
        "lyn_restore_regression_{}.db",
        uuid::Uuid::new_v4()
    ));
    let backup = DatabaseManager::open_path(path.clone()).unwrap();
    {
        let c = backup.conn.lock().unwrap();
        c.execute_batch("PRAGMA foreign_keys=OFF;").unwrap();
        c.execute("INSERT INTO invoice_items (id,invoice_id,item_name,quantity,unit,unit_price,discount_percent,tax_rate,line_total) VALUES ('orphan','missing','Item',1,'pcs',1,0,0,1)", []).unwrap();
        c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    }
    drop(backup);
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    let result = restore_database_backup_conn(path.to_str().unwrap(), &mut conn);
    let _ = std::fs::remove_file(path);
    assert!(result.is_err());
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM items WHERE id='item'", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(count, 1);
    let enabled: bool = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert!(enabled);
}

#[test]
fn catalog_and_party_edits_preserve_authoritative_quantities_and_balances() {
    let db = fixture();
    let conn = db.conn.lock().unwrap();
    let item: Item = serde_json::from_value(serde_json::json!({
        "id":"item","name":"Renamed","sku":"","barcode":"","category":"General","unit":"pcs",
        "purchase_price":0,"sale_price":118,"stock_quantity":25,"min_stock_alert":0,"godown":"Main","created_at":""
    })).unwrap();
    // Frontend loaded 25 units before a sale reduced the database to 20.
    let saved = save_item_internal(&conn, item).unwrap();
    assert_eq!(saved.stock_quantity, 20.0);
    let mut party: Party = serde_json::from_value(serde_json::json!({
        "id":"party","name":"Renamed","party_type":"CUSTOMER","phone":"","email":"","address":"",
        "tax_number":"","opening_balance":0,"current_balance":0,"created_at":""
    }))
    .unwrap();
    conn.execute("UPDATE parties SET current_balance=118", [])
        .unwrap();
    assert_eq!(
        save_party_internal(&conn, party.clone())
            .unwrap()
            .current_balance,
        118.0
    );
    // Changing the opening balance applies a delta to the current ledger.
    party.opening_balance = 50.0;
    assert_eq!(
        save_party_internal(&conn, party).unwrap().current_balance,
        168.0
    );
    let stock: f64 = conn
        .query_row("SELECT stock_quantity FROM items", [], |r| r.get(0))
        .unwrap();
    assert_eq!(stock, 20.0);
}

#[test]
fn recurring_expense_edit_and_delete_reverse_the_originating_bank() {
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    let primary = ensure_primary_bank_account(&conn);
    conn.execute("INSERT INTO bank_accounts (id,account_name,bank_name,account_number,current_balance,is_primary,created_at)
        VALUES ('second','Second','','',1000,0,'')", []).unwrap();
    let bill_id: String = conn
        .query_row("SELECT id FROM recurring_bills LIMIT 1", [], |r| r.get(0))
        .unwrap();
    pay_recurring_bill_internal(
        &mut conn,
        PayRecurringBillPayload {
            bill_id,
            amount: 100.0,
            payment_source: "BANK".into(),
            bank_account_id: Some("second".into()),
            payment_date: "2026-12-01".into(),
            reference: "".into(),
            notes: "".into(),
        },
    )
    .unwrap();
    let expense: Expense = conn.query_row("SELECT id,title,category,amount,expense_date,payment_method,notes FROM expenses WHERE id LIKE 'EXP-REC-%'", [], |r| Ok(Expense {
        id:r.get(0)?, title:r.get(1)?, category:r.get(2)?, amount:r.get(3)?, expense_date:r.get(4)?, payment_method:r.get(5)?, notes:r.get(6)?,
    })).unwrap();
    let bank_id: String = conn
        .query_row(
            "SELECT bank_id FROM expenses WHERE id=?1",
            [&expense.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(bank_id, "second");
    let expense = save_expense_internal(
        &mut conn,
        Expense {
            amount: 150.0,
            ..expense
        },
    )
    .unwrap();
    let balance: f64 = conn
        .query_row(
            "SELECT current_balance FROM bank_accounts WHERE id='second'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(balance, 850.0);
    delete_expense_internal(&mut conn, &expense.id).unwrap();
    let balance: f64 = conn
        .query_row(
            "SELECT current_balance FROM bank_accounts WHERE id='second'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(balance, 1000.0);
    let balance: f64 = conn
        .query_row(
            "SELECT current_balance FROM bank_accounts WHERE id=?1",
            [primary],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(balance, 0.0);
}

#[test]
fn purchase_return_tax_snapshot_survives_catalog_and_settings_edits() {
    let db = fixture();
    let mut conn = db.conn.lock().unwrap();
    conn.execute_batch(
        "UPDATE settings SET tax_mode='EXCLUSIVE';
        UPDATE parties SET tax_number='27ABCDE1234F1Z0',party_type='VENDOR';
        UPDATE items SET tax_rate=18;",
    )
    .unwrap();
    let mut purchase = sale();
    purchase.invoice_type = "PURCHASE".into();
    purchase.items[0].quantity = 10.0;
    purchase.items[0].line_total = 1000.0;
    purchase.subtotal = 1000.0;
    purchase.total_amount = 1180.0;
    purchase.tax_amount = 180.0;
    create_invoice_internal(&mut conn, purchase).unwrap();
    let mut line = sale().items.remove(0);
    line.discount_percent = 10.0;
    create_purchase_return_internal(
        &mut conn,
        PurchaseReturnPayload {
            party_id: Some("party".into()),
            party_name: "Party".into(),
            return_date: "2026-12-02".into(),
            reason: "Damaged".into(),
            notes: "".into(),
            return_of_invoice_id: None,
            source_gstin: None,
            cess_amount: 0.0,
            is_reverse_charge: false,
            items: vec![line],
        },
    )
    .unwrap();
    let before = get_gstr3b_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
    assert!((before.total_itc_available - 163.8).abs() < 0.01);
    conn.execute_batch("UPDATE items SET tax_rate=5; UPDATE settings SET tax_mode='INCLUSIVE';")
        .unwrap();
    let after = get_gstr3b_report_internal(&conn, "2026-12-01", "2026-12-31").unwrap();
    assert_eq!(before.total_itc_available, after.total_itc_available);
}

#[test]
fn persistent_invoice_sequence_survives_reopening_and_document_removal() {
    let path = std::env::temp_dir().join(format!("lyn_sequence_{}.db", uuid::Uuid::new_v4()));
    {
        let db = DatabaseManager::open_path(path.clone()).unwrap();
        let conn = db.conn.lock().unwrap();
        assert_eq!(
            reserve_sequence_number(&conn, "invoices", "invoice_number", "INV-").unwrap(),
            1
        );
    }
    {
        let db = DatabaseManager::open_path(path.clone()).unwrap();
        let conn = db.conn.lock().unwrap();
        assert_eq!(
            reserve_sequence_number(&conn, "invoices", "invoice_number", "INV-").unwrap(),
            2
        );
    }
    let _ = std::fs::remove_file(path);
}

#[test]
fn lock_guard_allows_fresh_install_and_enforces_active_lock() {
    let db = fixture();
    let conn = db.conn.lock().unwrap();
    ensure_app_unlocked(&conn).unwrap();
    conn.execute("UPDATE app_auth SET is_locked=1", []).unwrap();
    ensure_app_unlocked(&conn).unwrap();
    conn.execute("UPDATE app_auth SET is_setup_completed=1", [])
        .unwrap();
    assert!(ensure_app_unlocked(&conn).is_err());
    conn.execute("UPDATE app_auth SET is_locked=0", []).unwrap();
    ensure_app_unlocked(&conn).unwrap();
    conn.execute(
        "UPDATE app_auth SET is_setup_completed=0,password_hash='configured',is_locked=1",
        [],
    )
    .unwrap();
    assert!(ensure_app_unlocked(&conn).is_err());
}
