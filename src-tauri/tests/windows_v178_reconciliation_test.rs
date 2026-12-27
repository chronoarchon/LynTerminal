use chrono::{Days, Local};
use lynterminal_lib::commands::{
    calculate_liquidity_internal, create_invoice_internal, get_cash_shift_internal, get_daybook_internal, pay_salary_internal,
    record_cash_closing_internal, record_deposit_internal, record_loan_transaction_internal,
    seed_demo_data_conn, transfer_cash_bank_internal, void_or_delete_invoice_internal,
};
use lynterminal_lib::db::DatabaseManager;
use lynterminal_lib::gst::{
    get_gstr1_report_internal, get_gstr3b_report_internal, get_party_pending_bills_internal,
    get_sundry_creditors_aging_internal, get_sundry_debtors_aging_internal,
    settle_bill_by_bill_internal, BillAllocationPayload, BillSettlementPayload,
};
use lynterminal_lib::models::{
    CashClosing, DepositPayload, InvoiceItemPayload, InvoicePayload, LoanTransactionPayload, PaySalaryPayload,
};
use rusqlite::{params, Connection};

fn paisa(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
}

fn count(conn: &Connection, query: &str) -> i64 {
    conn.query_row(query, [], |row| row.get(0)).unwrap()
}

#[test]
fn ninety_seeded_days_match_sql_invoices_stock_liquidity_and_gst() {
    let db = DatabaseManager::in_memory().unwrap();
    let mut conn = db.conn.lock().unwrap();
    seed_demo_data_conn(&mut conn, 90).unwrap();
    assert_eq!(count(&conn, "SELECT count(DISTINCT invoice_date) FROM invoices WHERE invoice_type = 'SALE'"), 90);
    assert_eq!(count(&conn, "SELECT count(*) FROM invoices WHERE invoice_type = 'SALE'"), 270);
    assert_eq!(count(&conn, "SELECT count(*) FROM invoices WHERE invoice_type = 'PURCHASE'"), 12);
    assert_eq!(count(&conn, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
    assert_eq!(count(&conn, "
        SELECT count(*) FROM invoices
        WHERE ROUND(total_amount * 100) != ROUND(subtotal * 100) + ROUND(tax_amount * 100) - ROUND(discount_amount * 100)
    "), 0);
    assert_eq!(count(&conn, "
        SELECT count(*) FROM items i
        WHERE stock_quantity < 0 OR stock_quantity !=
            (SELECT SUM(change_quantity) FROM stock_movements WHERE item_id = i.id)
    "), 0);
    assert_eq!(count(&conn, "
        SELECT count(*) FROM (
            SELECT quantity_after, SUM(change_quantity) OVER
                (PARTITION BY item_id ORDER BY timestamp, rowid) AS movement_balance
            FROM stock_movements
        ) WHERE quantity_after != movement_balance
    "), 0);

    let today = Local::now().date_naive();
    let start = today.checked_sub_days(Days::new(89)).unwrap();
    let today_text = today.to_string();
    let start_text = start.to_string();
    conn.execute_batch("
        INSERT INTO bank_accounts (id, account_name, bank_name, account_number, current_balance, is_primary, created_at)
            VALUES ('SECONDARY', 'Reserve', 'Test Bank', '002', 0, 0, '2026-01-01');
        INSERT INTO employees (id, name, role, phone, email, monthly_salary, joining_date, created_at)
            VALUES ('STAFF', 'Case Auditor', 'Clerk', '', '', 1600, '2026-01-01', '2026-01-01');
        INSERT INTO business_loans (id, loan_name, lender_name, principal_amount, interest_rate, current_balance,
                                   monthly_emi, disbursed_date, due_date, status, notes, created_at)
            VALUES ('LOAN', 'Test Loan', 'Test Bank', 2000, 0, 0, 100, '2026-01-01', '2027-12-31', 'ACTIVE', '', '2026-01-01');
        UPDATE settings SET capital_mode = 'SPLIT' WHERE id = 1;
    ").unwrap();

    for (kind, amount, reference) in [("CASH", 21.31, "DEP-CASH"), ("BANK", 300.43, "DEP-BANK"), ("CAPITAL", 67.13, "DEP-CAPITAL")] {
        record_deposit_internal(&conn, &DepositPayload {
            destination: kind.into(), amount, source: "Audit fixture".into(), reference: reference.into(),
            date: today_text.clone(), bank_account_id: Some("SECONDARY".into()), notes: String::new(),
        }).unwrap();
    }
    transfer_cash_bank_internal(&conn, "CASH_TO_BANK", "SECONDARY", 11.49, "Fixture contra").unwrap();
    transfer_cash_bank_internal(&conn, "BANK_TO_CASH", "SECONDARY", 1.01, "Fixture contra").unwrap();
    for (kind, amount, account) in [
        ("DRAWDOWN", 500.19, "BANK"), ("REPAYMENT", 111.07, "BANK"),
        ("DRAWDOWN", 57.03, "CASH"), ("REPAYMENT", 17.99, "CASH"),
    ] {
        record_loan_transaction_internal(&mut conn, LoanTransactionPayload {
            loan_id: "LOAN".into(), transaction_type: kind.into(), amount, interest_amount: 0.0, account_type: account.into(),
            bank_account_id: Some("SECONDARY".into()), notes: String::new(),
        }).unwrap();
    }
    let bank_before_interest: f64 = conn.query_row("SELECT current_balance FROM bank_accounts WHERE id = 'SECONDARY'", [], |r| r.get(0)).unwrap();
    let loan_before_interest: f64 = conn.query_row("SELECT current_balance FROM business_loans WHERE id = 'LOAN'", [], |r| r.get(0)).unwrap();
    record_loan_transaction_internal(&mut conn, LoanTransactionPayload {
        loan_id: "LOAN".into(), transaction_type: "REPAYMENT".into(), amount: 10.0,
        interest_amount: 2.0, account_type: "BANK".into(), bank_account_id: Some("SECONDARY".into()),
        notes: "Principal plus interest audit".into(),
    }).unwrap();
    let bank_after_interest: f64 = conn.query_row("SELECT current_balance FROM bank_accounts WHERE id = 'SECONDARY'", [], |r| r.get(0)).unwrap();
    let loan_after_interest: f64 = conn.query_row("SELECT current_balance FROM business_loans WHERE id = 'LOAN'", [], |r| r.get(0)).unwrap();
    assert_eq!(paisa(bank_before_interest - bank_after_interest), 1200);
    assert_eq!(paisa(loan_before_interest - loan_after_interest), 1000);
    assert_eq!(count(&conn, "SELECT count(*) FROM loan_transactions WHERE principal_amount = 10 AND interest_amount = 2 AND amount = 12"), 1);
    for (source, amount) in [("CASH", 12.37), ("BANK", 25.79)] {
        pay_salary_internal(&mut conn, PaySalaryPayload {
            employee_id: "STAFF".into(), amount, payment_source: source.into(),
            bank_account_id: Some("SECONDARY".into()), payment_date: today_text.clone(),
            for_month: today.format("%Y-%m").to_string(), days_present: 0.5,
            bonus: 0.0, deductions: 0.0, reference: source.into(), notes: String::new(),
            idempotency_key: None,
        }).unwrap();
    }

    conn.execute_batch("
        CREATE TEMP VIEW audit_daily_flows AS
        WITH flow(day, cash_paisa, bank_paisa) AS (
            SELECT payment_date,
                CASE WHEN upper(payment_method) = 'CASH' THEN
                    CASE payment_type WHEN 'IN' THEN ROUND(amount * 100) ELSE -ROUND(amount * 100) END
                ELSE 0 END,
                CASE WHEN upper(payment_method) IN ('CARD', 'TRANSFER', 'UPI') THEN
                    CASE payment_type WHEN 'IN' THEN ROUND(amount * 100) ELSE -ROUND(amount * 100) END
                ELSE 0 END
            FROM payments
            UNION ALL
            SELECT expense_date, -ROUND(amount * 100), 0 FROM expenses WHERE id NOT LIKE 'EXP-SAL-%'
            UNION ALL
            SELECT payment_date,
                CASE payment_source WHEN 'CASH' THEN -ROUND(amount * 100) ELSE 0 END,
                CASE payment_source WHEN 'BANK' THEN -ROUND(amount * 100) ELSE 0 END
            FROM salary_payments
            UNION ALL
            SELECT deposit_date, ROUND(cash_amount * 100), ROUND(bank_amount * 100) FROM deposits
            UNION ALL
            SELECT substr(timestamp, 1, 10),
                CASE direction WHEN 'CASH_TO_BANK' THEN -ROUND(amount * 100) ELSE ROUND(amount * 100) END,
                CASE direction WHEN 'CASH_TO_BANK' THEN ROUND(amount * 100) ELSE -ROUND(amount * 100) END
            FROM cash_bank_transfers
            UNION ALL
            SELECT substr(timestamp, 1, 10),
                CASE WHEN account_type = 'CASH' THEN
                    CASE transaction_type WHEN 'DRAWDOWN' THEN ROUND(amount * 100) ELSE -ROUND(amount * 100) END
                ELSE 0 END,
                CASE WHEN account_type = 'BANK' THEN
                    CASE transaction_type WHEN 'DRAWDOWN' THEN ROUND(amount * 100) ELSE -ROUND(amount * 100) END
                ELSE 0 END
            FROM loan_transactions
        )
        SELECT day, CAST(SUM(cash_paisa) AS INTEGER) AS cash_paisa, CAST(SUM(bank_paisa) AS INTEGER) AS bank_paisa
        FROM flow GROUP BY day;
    ").unwrap();
    let mut expected_cash = 100_000;
    let mut expected_bank = 500_000;
    for offset in 0..90 {
        let date = start.checked_add_days(Days::new(offset)).unwrap().to_string();
        let (sql_cash, sql_bank): (i64, i64) = conn.query_row(
            "SELECT cash_paisa, bank_paisa FROM audit_daily_flows WHERE day = ?1",
            [&date],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        let entries = get_daybook_internal(&conn, &date).unwrap();
        assert_eq!(entries.iter().map(|r| paisa(r.cash_in) - paisa(r.cash_out)).sum::<i64>(), sql_cash, "{date}");
        assert_eq!(entries.iter().map(|r| paisa(r.bank_in) - paisa(r.bank_out)).sum::<i64>(), sql_bank, "{date}");
        let shift = get_cash_shift_internal(&conn, &date).unwrap();
        assert_eq!(paisa(shift.opening_cash), expected_cash, "{date}");
        expected_cash += sql_cash;
        expected_bank += sql_bank;
        assert_eq!(paisa(shift.net_cash), sql_cash, "{date}");
        assert_eq!(paisa(shift.expected_cash), expected_cash, "{date}");
        assert_eq!(paisa(entries.last().unwrap().balance), expected_cash, "{date}");
    }
    let (cash, bank) = calculate_liquidity_internal(&conn).unwrap();
    assert_eq!((paisa(cash), paisa(bank)), (expected_cash, expected_bank));
    assert_eq!(count(&conn, "SELECT CAST(SUM(ROUND(current_balance * 100)) AS INTEGER) FROM bank_accounts"), expected_bank);
    let next_day = today.checked_add_days(Days::new(1)).unwrap().to_string();
    let empty_shift = get_cash_shift_internal(&conn, &next_day).unwrap();
    assert_eq!((paisa(empty_shift.opening_cash), paisa(empty_shift.expected_cash)), (expected_cash, expected_cash));
    let closing = record_cash_closing_internal(&conn, CashClosing {
        id: String::new(), shift_date: today_text.clone(), opening_cash: 0.0, sales_cash: 0.0,
        expected_cash: 0.0, actual_cash: cash + 0.01, variance: 0.0, notes: String::new(), closed_at: String::new(),
    }).unwrap();
    assert_eq!((paisa(closing.expected_cash), paisa(closing.variance)), (expected_cash, 1));

    for aging in get_sundry_debtors_aging_internal(&conn).unwrap().into_iter()
        .chain(get_sundry_creditors_aging_internal(&conn).unwrap())
    {
        let invoice_type = if aging.party_type == "CUSTOMER" { "SALE" } else { "PURCHASE" };
        let (sql_unpaid, sql_balance): (i64, i64) = conn.query_row(
            "SELECT
                (SELECT CAST(COALESCE(SUM(ROUND((total_amount - paid_amount) * 100)), 0) AS INTEGER)
                   FROM invoices WHERE party_id = ?1 AND invoice_type = ?2 AND status NOT IN ('CANCELLED', 'RETURNED')),
                CAST(ROUND(ABS(current_balance) * 100) AS INTEGER)
             FROM parties WHERE id = ?1",
            params![aging.party_id, invoice_type],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(sql_unpaid, sql_balance, "{}", aging.party_name);
        assert_eq!(paisa(aging.total_outstanding), sql_balance);
        assert_eq!(paisa(aging.current_30 + aging.days_60 + aging.days_90 + aging.over_90), sql_unpaid);
    }

    let (sql_taxable, sql_cgst, sql_sgst): (i64, i64, i64) = conn.query_row(
        "SELECT CAST(SUM(ROUND((subtotal - discount_amount) * 100)) AS INTEGER),
                CAST(SUM((CAST(ROUND(tax_amount * 100) AS INTEGER) + 1) / 2) AS INTEGER),
                CAST(SUM(CAST(ROUND(tax_amount * 100) AS INTEGER) / 2) AS INTEGER)
         FROM invoices WHERE invoice_type = 'SALE'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap();
    let gstr1 = get_gstr1_report_internal(&conn, &start_text, &today_text).unwrap();
    let gstr3b = get_gstr3b_report_internal(&conn, &start_text, &today_text).unwrap();
    assert_eq!((paisa(gstr1.total_taxable), paisa(gstr1.total_cgst), paisa(gstr1.total_sgst)),
               (sql_taxable, sql_cgst, sql_sgst));
    for (taxable, cgst, sgst) in [
        (gstr1.b2cs.iter().map(|x| x.taxable_value).sum(),
         gstr1.b2cs.iter().map(|x| x.cgst_amount).sum(), gstr1.b2cs.iter().map(|x| x.sgst_amount).sum()),
        (gstr1.hsn_summary.iter().map(|x| x.taxable_value).sum(),
         gstr1.hsn_summary.iter().map(|x| x.cgst_amount).sum(), gstr1.hsn_summary.iter().map(|x| x.sgst_amount).sum()),
        (gstr3b.table31.outward_taxable_value, gstr3b.table31.outward_cgst, gstr3b.table31.outward_sgst),
    ] {
        assert_eq!((paisa(taxable), paisa(cgst), paisa(sgst)), (sql_taxable, sql_cgst, sql_sgst));
    }
    println!("282 invoices across 90 sale dates. Cash={expected_cash} paisa, bank={expected_bank} paisa, taxable={sql_taxable} paisa, CGST={sql_cgst} paisa, SGST={sql_sgst} paisa.");
}

#[test]
fn one_paisa_bill_remains_pending_and_settles_to_the_ledger() {
    let db = DatabaseManager::in_memory().unwrap();
    let mut conn = db.conn.lock().unwrap();
    conn.execute_batch("
        INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
        VALUES ('PARTY', 'Buyer', 'CUSTOMER', '', '', '', '', 0, 0.01, '2026-11-01');
        INSERT INTO invoices (id, invoice_number, invoice_type, party_id, party_name, invoice_date, due_date, subtotal,
            discount_amount, tax_amount, total_amount, paid_amount, status, payment_method, notes, created_at)
        VALUES ('BILL', 'INV-00001', 'SALE', 'PARTY', 'Buyer', '2026-11-30', '2026-11-30', 13.77, 0, 0, 13.77,
                13.76, 'PAID', 'Cash', '', '2026-11-30T11:00:00');
    ").unwrap();
    let pending = get_party_pending_bills_internal(&conn, "PARTY").unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(paisa(pending[0].balance_due), 1);
    let aging = get_sundry_debtors_aging_internal(&conn).unwrap();
    assert_eq!(paisa(aging[0].total_outstanding), 1);
    assert_eq!(paisa(aging[0].current_30 + aging[0].days_60 + aging[0].days_90 + aging[0].over_90), 1);
    let mut settlement = BillSettlementPayload {
        party_id: "PARTY".into(), party_name: "Buyer".into(), total_amount: 0.01, payment_type: "IN".into(),
        payment_method: "UPI".into(), payment_date: "2026-12-01".into(), reference: "REC-01".into(),
        notes: String::new(), bank_account_id: Some("MISSING".into()),
        allocations: vec![BillAllocationPayload { invoice_id: "BILL".into(), amount: 0.01 }],
    };
    assert!(settle_bill_by_bill_internal(&mut conn, settlement.clone()).is_err());
    assert_eq!(count(&conn, "SELECT count(*) FROM payments"), 0);
    assert_eq!(count(&conn, "SELECT count(*) FROM bill_settlements"), 0);
    settlement.bank_account_id = None;
    settle_bill_by_bill_internal(&mut conn, settlement).unwrap();
    assert!(get_party_pending_bills_internal(&conn, "PARTY").unwrap().is_empty());
    assert_eq!(count(&conn, "SELECT CAST(ROUND(settled_amount * 100) AS INTEGER) FROM bill_settlements"), 1);
    assert_eq!(count(&conn, "SELECT CAST(ROUND(current_balance * 100) AS INTEGER) FROM parties WHERE id = 'PARTY'"), 0);
}

#[test]
fn b2cl_rules_and_pos_place_of_supply_reconcile_across_closed_date_boundary() {
    let db = DatabaseManager::in_memory().unwrap();
    let conn = db.conn.lock().unwrap();
    conn.execute_batch("
        UPDATE gst_settings SET state_code = '29', state_name = 'Karnataka' WHERE id = 1;
        UPDATE settings SET tax_mode = 'EXCLUSIVE' WHERE id = 1;
        INSERT INTO parties (id, name, party_type, phone, email, address, tax_number, opening_balance, current_balance, created_at)
        VALUES ('REG', 'Registered', 'CUSTOMER', '', '', '', '27AABCV2222V1Z6', 0, 0, '2024-01-01'),
               ('B2C', 'Consumer', 'CUSTOMER', '', '', '', '', 0, 0, '2024-01-01');
        INSERT INTO gst_parties (party_id, gstin, state_code, state_name, pan, gst_type, credit_limit, credit_period_days, tally_ledger_group)
        VALUES ('B2C', '', '27', 'Maharashtra', '', 'UNREGISTERED', 0, 30, 'Sundry Debtors');
    ").unwrap();
    for (number, date, party, base, tax) in [
        ("OLD", "2024-07-31T18:00:00", "B2C", 100_000.0, 5_000.0),
        ("NEW", "2024-08-01T18:00:00", "B2C", 100_000.0, 5_000.0),
        ("EXACT", "2024-08-01T20:00:00", "B2C", 95_238.10, 4_761.90),
        ("REGISTERED", "2024-08-01T21:00:00", "REG", 27.13, 1.36),
        ("EXCLUDED", "2024-08-02T00:00:00", "B2C", 100_000.0, 5_000.0),
    ] {
        conn.execute(
            "INSERT INTO invoices (id, invoice_number, invoice_type, party_id, party_name, invoice_date, due_date, subtotal,
             discount_amount, tax_amount, total_amount, paid_amount, status, payment_method, notes, created_at)
             VALUES (?1, ?1, 'SALE', ?2, ?2, ?3, ?3, ?4, 0, ?5, ?6, ?6, 'PAID', 'Cash', '', ?3)",
            params![number, party, date, base, tax, base + tax],
        ).unwrap();
        conn.execute(
            "INSERT INTO invoice_items (id, invoice_id, item_name, quantity, unit, unit_price, discount_percent, tax_rate, line_total)
             VALUES (?1, ?1, 'Product', 1, 'PCS', ?2, 0, 5, ?2)",
            params![number, base],
        ).unwrap();
    }
    let gstr1 = get_gstr1_report_internal(&conn, "2024-07-31", "2024-08-01").unwrap();
    let gstr3b = get_gstr3b_report_internal(&conn, "2024-07-31", "2024-08-01").unwrap();
    let expected_igst = 1_476_326;
    assert_eq!(gstr1.b2cl.iter().map(|r| r.invoice_number.as_str()).collect::<Vec<_>>(), ["NEW"]);
    assert_eq!(gstr1.b2b.iter().map(|r| r.invoice_number.as_str()).collect::<Vec<_>>(), ["REGISTERED"]);
    assert_eq!(paisa(gstr1.b2cs.iter().map(|r| r.igst_amount).sum()), 976_190);
    assert_eq!(paisa(gstr1.hsn_summary.iter().map(|r| r.igst_amount).sum()), expected_igst);
    assert_eq!(paisa(gstr1.total_igst), expected_igst);
    assert_eq!(paisa(gstr3b.table31.outward_igst), expected_igst);
    assert_eq!(paisa(gstr3b.table31.outward_cgst + gstr3b.table31.outward_sgst), 0);
}

#[test]
fn sales_return_preserves_original_tax_period_and_issues_one_credit_note() {
    let db = DatabaseManager::in_memory().unwrap();
    let mut conn = db.conn.lock().unwrap();
    let sale_date = "2025-02-28";
    let return_date = Local::now().date_naive().to_string();
    let invoice = create_invoice_internal(&mut conn, InvoicePayload {
        invoice_type: "SALE".into(), party_id: None, party_name: "Walk-in".into(),
        invoice_date: sale_date.into(), due_date: sale_date.into(), subtotal: 100.05,
        discount_amount: 0.0, tax_amount: 18.01, total_amount: 118.06, paid_amount: 118.06,
        gross_discount_amount: 0.0,
        discount_percent: 0.0,
        payment_method: "Cash".into(), notes: String::new(), reference: None, bank_account_id: None,
        items: vec![InvoiceItemPayload {
            item_id: None, item_name: "Paper".into(), quantity: 1.0, unit: "PCS".into(),
            unit_price: 100.05, discount_percent: 0.0, tax_rate: 18.0, line_total: 100.05,
            is_additional_charge: false,
        }],
        idempotency_key: None,
    }).unwrap();
    let source_id = invoice.invoice.id;
    void_or_delete_invoice_internal(&mut conn, source_id.clone(), "RETURN".into(), "Full refund".into()).unwrap();
    assert!(void_or_delete_invoice_internal(&mut conn, source_id.clone(), "RETURN".into(), "Duplicate".into()).is_err());

    let (number, date, status, reference): (String, String, String, String) = conn.query_row(
        "SELECT invoice_number, invoice_date, status, reference FROM invoices WHERE return_of_invoice_id = ?1",
        [&source_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    ).unwrap();
    assert_eq!(number, "CN-00001");
    assert_eq!(date, return_date);
    assert_eq!(status, "PAID");
    assert_eq!(reference, invoice.invoice.invoice_number);
    assert_eq!(count(&conn, "SELECT count(*) FROM invoices WHERE invoice_type = 'RETURN'"), 1);
    assert_eq!(count(&conn, "SELECT count(*) FROM payments"), 2);
    assert_eq!(paisa(get_daybook_internal(&conn, sale_date).unwrap().iter().map(|row| row.cash_in).sum()), 11_806);
    assert_eq!(paisa(get_daybook_internal(&conn, &return_date).unwrap().iter().map(|row| row.cash_out).sum()), 11_806);
    assert_eq!(paisa(calculate_liquidity_internal(&conn).unwrap().0), 0);

    for (start, end, subtotal, cgst, sgst) in [
        (sale_date, sale_date, 10_005, 901, 900),
        (return_date.as_str(), return_date.as_str(), -10_005, -901, -900),
        (sale_date, return_date.as_str(), 0, 0, 0),
    ] {
        let gstr1 = get_gstr1_report_internal(&conn, start, end).unwrap();
        let gstr3b = get_gstr3b_report_internal(&conn, start, end).unwrap();
        assert_eq!((paisa(gstr1.total_taxable), paisa(gstr1.total_cgst), paisa(gstr1.total_sgst)),
                   (subtotal, cgst, sgst));
        assert_eq!((paisa(gstr3b.table31.outward_taxable_value), paisa(gstr3b.table31.outward_cgst), paisa(gstr3b.table31.outward_sgst)),
                   (subtotal, cgst, sgst));
    }
}
