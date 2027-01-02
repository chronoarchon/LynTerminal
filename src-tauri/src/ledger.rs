//! Ledger v200. Monetary calculations use paise, with conversion at the SQL/API boundaries.
use crate::{
    commands::{self, AppState},
    db::DatabaseManager,
    gst::{
        self, BillAllocationPayload, BillSettlementPayload, GstInvoiceItemRecord, GstInvoiceRecord,
    },
    models::*,
};
use chrono::{Datelike, Local, NaiveDate};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    sync::Mutex,
};
use tauri::State;
use uuid::Uuid;

mod inventory;
mod returns;
mod tax;
pub use inventory::InventoryChange;
pub use returns::create_partial_sales_return_internal;

type LedgerResult<T> = Result<T, Box<dyn std::error::Error>>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn uid() -> String {
    Uuid::new_v4().to_string()
}
fn paise(v: f64) -> i64 {
    (v * 100.).round() as i64
}
fn money(v: i64) -> f64 {
    v as f64 / 100.
}
fn date(s: &str) -> LedgerResult<NaiveDate> {
    let d = NaiveDate::parse_from_str(s, "%Y-%m-%d")?;
    if d.to_string() != s {
        return Err("Use YYYY-MM-DD dates".into());
    }
    Ok(d)
}

pub fn get_ledger_invoice_internal(
    c: &Connection,
    id: &str,
) -> Result<LedgerInvoiceDetail, String> {
    let InvoiceDetail { invoice, items } = commands::get_invoice_detail_internal(c, id)?;
    let (revision,supplier_bill_no,previous_due_paise,credit,return_of_invoice_id,party_snapshot_json,updated_at)=c.query_row(
        "SELECT revision,supplier_bill_no,previous_due_paise,
          COALESCE((SELECT sum(settled_amount) FROM bill_settlements WHERE invoice_id=i.id AND (settlement_kind='CREDIT_NOTE' OR payment_id IS NULL)),0),
          return_of_invoice_id,party_snapshot_json,updated_at FROM invoices i WHERE id=?",
        [id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get::<_,f64>(3)?,r.get(4)?,r.get(5)?,r.get(6)?))).map_err(err)?;
    let closed = matches!(invoice.status.as_str(), "CANCELLED" | "RETURNED")
        || invoice.invoice_type == "RETURN";
    let mut stmt=c.prepare("SELECT source_invoice_item_id,
        COALESCE((SELECT sum(x.quantity) FROM invoice_items x JOIN invoices n ON n.id=x.invoice_id
        WHERE x.source_invoice_item_id=l.id AND n.status!='CANCELLED'),0) FROM invoice_items l WHERE id=?").map_err(err)?;
    let mut lines = Vec::new();
    for line in items {
        let (source_invoice_item_id, returned) = stmt
            .query_row([&line.id], |r| Ok((r.get(0)?, r.get::<_, f64>(1)?)))
            .map_err(err)?;
        let returnable_qty = if closed || invoice.invoice_type != "SALE" {
            0.
        } else {
            (line.quantity - returned).max(0.)
        };
        lines.push(LedgerInvoiceItem {
            line,
            source_invoice_item_id,
            returnable_qty,
        });
    }
    let gst_detail = gst::get_gst_invoice_internal(c, id).ok();
    Ok(LedgerInvoiceDetail {
        cash_paid_amount: money((paise(invoice.paid_amount) - paise(credit)).max(0)),
        credit_adjusted_amount: money(paise(credit)),
        balance_due: if closed {
            0.
        } else {
            money((paise(invoice.total_amount) - paise(invoice.paid_amount)).max(0))
        },
        invoice,
        items: lines,
        revision,
        supplier_bill_no,
        previous_due_paise,
        return_of_invoice_id,
        party_snapshot_json,
        updated_at,
        gst_info: gst_detail.as_ref().map(|g| g.gst_info.clone()),
        gst_items: gst_detail.map(|g| g.gst_items).unwrap_or_default(),
    })
}

fn schedule_terms(s: &ScheduleInput) -> LedgerResult<(i32, u32)> {
    let days = match s.frequency.as_str() {
        "DAILY" => 1,
        "EVERY_3_DAYS" => 3,
        "WEEKLY" => 7,
        "ONCE" | "MONTHLY" => 0,
        "CUSTOM" => s
            .interval_days
            .filter(|n| (1..=36500).contains(n))
            .ok_or("Invalid custom interval")?,
        _ => return Err("Invalid schedule frequency".into()),
    };
    if s.installment_paise.is_some_and(|a| a <= 0) {
        return Err("Installments must be positive".into());
    }
    let anchor = s.anchor_day.filter(|d| (1..=31).contains(d)).unwrap_or(date(&s.first_due_date)?.day());
    Ok((days, anchor))
}
pub fn update_supplier_credit_schedule_internal(
    c: &Connection,
    id: &str,
    s: &ScheduleInput,
) -> Result<(), String> {
    let (days, anchor) = schedule_terms(s).map_err(err)?;
    let count=c.execute("INSERT INTO supplier_credit_schedules
        (id,invoice_id,party_id,frequency,interval_days,anchor_day,first_due_date,next_due_date,installment_paise,status,created_at,updated_at)
        SELECT ?1,id,party_id,?2,?3,?4,?5,?5,?6,'ACTIVE',CURRENT_TIMESTAMP,CURRENT_TIMESTAMP FROM invoices
        WHERE id=?7 AND invoice_type='PURCHASE' AND status NOT IN ('RETURNED','CANCELLED')
        AND party_id IS NOT NULL AND round(total_amount-paid_amount,2)>0 AND ?5>=substr(invoice_date,1,10)
        ON CONFLICT(invoice_id) DO UPDATE SET party_id=excluded.party_id,frequency=excluded.frequency,
        interval_days=excluded.interval_days,anchor_day=excluded.anchor_day,first_due_date=excluded.first_due_date,
        next_due_date=excluded.next_due_date,installment_paise=excluded.installment_paise,status='ACTIVE',updated_at=CURRENT_TIMESTAMP",
        params![uid(),s.frequency,days,anchor,s.first_due_date,s.installment_paise,id]).map_err(err)?;
    if count != 1 {
        return Err("Select an open supplier bill and a due date on or after the purchase".into());
    }
    Ok(())
}

pub fn list_supplier_credit_schedules_internal(
    c: &Connection,
    party: Option<&str>,
) -> Result<Vec<SupplierCreditSchedule>, String> {
    let mut stmt=c.prepare("SELECT s.id,invoice_id,s.party_id,frequency,first_due_date,interval_days,installment_paise,next_due_date,s.status,
        CASE WHEN s.status='ACTIVE' THEN round(total_amount-paid_amount,2) ELSE 0 END,s.anchor_day
        FROM supplier_credit_schedules s JOIN invoices i ON i.id=s.invoice_id
        WHERE ?1 IS NULL OR s.party_id=?1 ORDER BY next_due_date,s.id").map_err(err)?;
    stmt.query_map([party], |r| {
        Ok(SupplierCreditSchedule {
            id: r.get(0)?,
            invoice_id: r.get(1)?,
            party_id: r.get(2)?,
            terms: ScheduleInput {
                frequency: r.get(3)?,
                first_due_date: r.get(4)?,
                interval_days: r.get(5)?,
                installment_paise: r.get(6)?,
                anchor_day: r.get(10)?,
            },
            next_due_date: r.get(7)?,
            status: r.get(8)?,
            balance_due: r.get(9)?,
        })
    })
    .map_err(err)?
    .collect::<rusqlite::Result<_>>()
    .map_err(err)
}

#[derive(Serialize)]
pub struct MutationPreview {
    pub changes: Vec<InventoryChange>,
    pub subtotal: f64,
    pub discount_amount: f64,
    pub tax_amount: f64,
    pub total_amount: f64,
    pub gst_info: GstInvoiceRecord,
    pub gst_items: Vec<GstInvoiceItemRecord>,
    pub previous_due_paise: i64,
}
struct Plan {
    draft: InvoiceMutation,
    old: Option<LedgerInvoiceDetail>,
    preview: MutationPreview,
    allocations: Vec<BillAllocationPayload>,
    snapshot: Option<String>,
}

fn prepare(c: &Connection, mut p: InvoiceMutation) -> LedgerResult<Plan> {
    let purchase = p.invoice_type == "PURCHASE";
    if (!purchase && p.invoice_type != "SALE") || p.items.is_empty() {
        return Err("A purchase or sale needs at least one line".into());
    }
    date(&p.invoice_date)?;
    if p.due_date.is_empty() {
        p.due_date.clone_from(&p.invoice_date)
    }
    if date(&p.due_date)? < date(&p.invoice_date)? {
        return Err("Due date precedes bill".into());
    }
    let old = p
        .invoice_id
        .as_deref()
        .map(|id| get_ledger_invoice_internal(c, id))
        .transpose()?;
    if let Some(o) = &old {
        if p.revision != Some(o.revision)
            || o.invoice.invoice_type != p.invoice_type
            || matches!(o.invoice.status.as_str(), "CANCELLED" | "RETURNED")
        {
            return Err("Bill changed or is closed. Reload before editing.".into());
        }
        if !p.previous_invoice_ids.is_empty() {
            return Err("Cannot reallocate a payment during edit".into());
        }
        if o.invoice.party_id != p.party_id
            && (o.invoice.paid_amount > 0.
                || o.previous_due_paise > 0
                || o.items
                    .iter()
                    .any(|l| l.returnable_qty < l.line.quantity && !purchase))
        {
            return Err("Cannot move settlements or credits to another party".into());
        }
        p.paid_amount = o.invoice.paid_amount;
        p.payment_method.clone_from(&o.invoice.payment_method);
        if p.supplier_bill_no.is_none() {
            p.supplier_bill_no.clone_from(&o.supplier_bill_no)
        }
        if p.tax_mode.is_empty() {
            p.tax_mode.clone_from(&o.invoice.tax_mode)
        }
        if p.tax_preset.is_empty() {
            p.tax_preset.clone_from(&o.invoice.tax_preset)
        }
    }
    if p.tax_mode == "NO_TAX" {
        p.tax_preset = "NO_TAX".into()
    }
    if purchase {
        p.tax_mode = "EXCLUSIVE".into()
    }
    if p.tax_mode.is_empty() {
        p.tax_mode = "EXCLUSIVE".into()
    }
    if p.tax_preset.is_empty() {
        p.tax_preset = "INDIA_GST".into()
    }
    let snapshot = if let Some(id) = &p.party_id {
        let (name,json)=c.query_row("SELECT name,json_object('name',name,'address',address,'phone',phone,'tax_number',tax_number) FROM parties WHERE id=?",
            [id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?;
        if p.party_name.trim().is_empty() {
            p.party_name = name
        }
        Some(json)
    } else {
        None
    };
    if !p.paid_amount.is_finite() || !(0.0..=1e12).contains(&p.paid_amount) {
        return Err("Invalid payment".into());
    }
    if old.is_none() && p.paid_amount > 0. {
        let amount = money(paise(p.paid_amount));
        commands::validate_explicit_payment_split(&p.payment_method, amount)?;
        let (cash, bank, card) = commands::parse_payment_liquidity_with_card(&p.payment_method, amount);
        if paise(cash + bank + card) != paise(amount) {
            return Err("Tender does not cover payment".into());
        }
        if bank > 0.
            && let Some(id) = p.bank_account_id.as_deref().filter(|id| !id.is_empty())
            && !c.query_row(
                "SELECT EXISTS(SELECT 1 FROM bank_accounts WHERE id=?)",
                [id],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err("Unknown bank account".into());
        }
    }
    let mut preview = tax::calculate(c, &mut p, old.as_ref())?;
    let mut remaining = paise(p.paid_amount);
    let mut allocations = Vec::new();
    if !p.previous_invoice_ids.is_empty() {
        if purchase || p.party_id.is_none() {
            return Err("Previous dues require a customer sale".into());
        }
        let mut ids: HashSet<_> = p.previous_invoice_ids.iter().collect();
        if ids.len() != p.previous_invoice_ids.len() {
            return Err("Duplicate bill selection".into());
        }
        let mut stmt=c.prepare("SELECT id,total_amount,paid_amount FROM invoices WHERE party_id=? AND invoice_type='SALE'
            AND status NOT IN ('RETURNED','CANCELLED') AND round(total_amount-paid_amount,2)>0 ORDER BY invoice_date,created_at,rowid")?;
        let mut rows = stmt.query([&p.party_id])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            if ids.remove(&id) {
                let due = paise(row.get(1)?) - paise(row.get(2)?);
                preview.previous_due_paise = preview
                    .previous_due_paise
                    .checked_add(due)
                    .ok_or("Balance overflow")?;
                let apply = remaining.min(due);
                if apply > 0 {
                    allocations.push(BillAllocationPayload {
                        invoice_id: id,
                        amount: money(apply),
                    });
                    remaining -= apply
                }
            }
        }
        if !ids.is_empty() {
            return Err("Selected bills must be open and belong to the customer".into());
        }
    }
    // Account-only balances have no invoice ID. Revalidate against the same
    // transaction snapshot as the sale, never trust a cached POS balance.
    if p.opening_due_paise != 0 || p.advance_paise != 0 {
        if purchase || old.is_some() || p.opening_due_paise < 0 || p.advance_paise < 0 {
            return Err("Invalid account adjustment".into());
        }
        let unbilled: f64 = c.query_row(
            "SELECT current_balance - coalesce((SELECT sum(total_amount-paid_amount)
             FROM invoices WHERE party_id=parties.id AND invoice_type='SALE'
             AND status NOT IN ('RETURNED','CANCELLED') AND round(total_amount-paid_amount,2)>0),0)
             FROM parties WHERE id=? AND party_type='CUSTOMER'",
            [&p.party_id], |r| r.get(0))?;
        if p.opening_due_paise > paise(unbilled).max(0)
            || p.advance_paise > (-paise(unbilled)).max(0)
            || p.advance_paise > paise(preview.total_amount)
        {
            return Err("Account balance changed. Refresh and try again.".into());
        }
        preview.previous_due_paise += p.opening_due_paise;
        remaining = (remaining - p.opening_due_paise).max(0);
    }
    if remaining + p.advance_paise > paise(preview.total_amount) {
        return Err("Total is below the amount already settled".into());
    }
    if p.party_id.is_none() && remaining != paise(preview.total_amount) {
        return Err("Select a party for credit".into());
    }
    if let Some(s) = &p.schedule {
        schedule_terms(s)?;
        if !purchase || p.party_id.is_none() || s.first_due_date < p.invoice_date {
            return Err("Invalid supplier schedule".into());
        }
    }
    if old.is_none() && remaining > 0 {
        allocations.push(BillAllocationPayload {
            invoice_id: preview.gst_info.invoice_id.clone(),
            amount: money(remaining),
        });
    }
    preview.changes = inventory::plan(c, &p, old.as_ref(), &preview.gst_items)?;
    Ok(Plan {
        draft: p,
        old,
        preview,
        allocations,
        snapshot,
    })
}

pub fn preview_invoice_mutation_internal(
    c: &Connection,
    p: &InvoiceMutation,
) -> Result<MutationPreview, String> {
    prepare(c, p.clone()).map(|plan| plan.preview).map_err(err)
}

pub(crate) use inventory::{capture, record_purchase_return_and_replay, reverse_and_replay_on_cancel};

fn post(c: &Connection, plan: &Plan, now: &str) -> LedgerResult<()> {
    let Plan {
        draft: p,
        old,
        preview: v,
        allocations,
        snapshot,
    } = plan;
    let id = &v.gst_info.invoice_id;
    let number = if let Some(o) = old {
        o.invoice.invoice_number.clone()
    } else {
        let prefix: String =
            c.query_row("SELECT invoice_prefix FROM settings WHERE id=1", [], |r| {
                r.get(0)
            })?;
        format!(
            "{}{:05}",
            prefix,
            commands::reserve_sequence_number(c, "invoices", "invoice_number", &prefix)?
        )
    };
    let purchase = p.invoice_type == "PURCHASE";
    let direction = if purchase { -1 } else { 1 };
    let settled = if old.is_some() || p.party_id.is_none() {
        paise(p.paid_amount)
    } else {
        p.advance_paise
    };
    let due = paise(v.total_amount) - settled;
    let status = if due == 0 {
        "PAID"
    } else if settled > 0 {
        "PARTIAL"
    } else {
        "CREDIT"
    };
    if let Some(o) = old {
        c.execute(
            "UPDATE parties SET current_balance=round(current_balance-?,2) WHERE id=?",
            params![money(direction * paise(o.balance_due)), o.invoice.party_id],
        )?;
        c.execute("DELETE FROM gst_invoice_items WHERE invoice_id=?", [id])?;
        c.execute("DELETE FROM gst_invoices WHERE invoice_id=?", [id])?;
        c.execute("DELETE FROM invoice_items WHERE invoice_id=?", [id])?;
    }
    c.execute("INSERT INTO invoices(id,invoice_number,invoice_type,party_id,party_name,invoice_date,due_date,subtotal,discount_amount,
        discount_percent,tax_amount,total_amount,paid_amount,status,payment_method,notes,created_at,reference,tax_mode,tax_preset,
        supplier_bill_no,previous_due_paise,party_snapshot_json,updated_at)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?17)
        ON CONFLICT(id) DO UPDATE SET party_id=excluded.party_id,party_name=excluded.party_name,invoice_date=excluded.invoice_date,
        due_date=excluded.due_date,subtotal=excluded.subtotal,discount_amount=excluded.discount_amount,discount_percent=excluded.discount_percent,
        gross_discount_amount=0,tax_amount=excluded.tax_amount,total_amount=excluded.total_amount,status=excluded.status,notes=excluded.notes,
        reference=excluded.reference,tax_mode=excluded.tax_mode,tax_preset=excluded.tax_preset,supplier_bill_no=excluded.supplier_bill_no,
        party_snapshot_json=excluded.party_snapshot_json,updated_at=excluded.updated_at,revision=revision+1",
        params![id,number,p.invoice_type,p.party_id,p.party_name,p.invoice_date,p.due_date,v.subtotal,v.discount_amount,p.discount_percent,
        v.tax_amount,v.total_amount,money(settled),status,p.payment_method,p.notes,now,p.reference,p.tax_mode,p.tax_preset,p.supplier_bill_no,v.previous_due_paise,snapshot])?;
    tax::header(c, &v.gst_info)?;
    for (l, g) in p.items.iter().zip(&v.gst_items) {
        // Note: `invoice_items.line_total` here stores pre-tax discounted net, whereas
        // `gst_invoice_items.line_total` always stores the tax-inclusive gross line total.
        c.execute("INSERT INTO invoice_items(id,invoice_id,item_id,item_name,quantity,unit,unit_price,discount_percent,tax_rate,
            line_total,is_additional_charge,cost_price,cost_price_known,brand,size)
            SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,coalesce(purchase_price,0),1,brand,size
            FROM (SELECT 1) LEFT JOIN items ON id=?3",
            params![g.id,id,l.item_id,l.item_name,l.quantity,l.unit,l.unit_price,l.discount_percent,l.tax_rate,
            money(paise(l.quantity*l.unit_price-g.discount_amount)),l.is_additional_charge])?;
        tax::line(c, g)?;
    }
    inventory::apply(c, &v.changes, &number, now)?;
    c.execute(
        "UPDATE parties SET current_balance=round(current_balance+?,2) WHERE id=?",
        params![money(direction * due + p.advance_paise), p.party_id],
    )?;
    if p.advance_paise > 0 {
        c.execute(
            "INSERT INTO bill_settlements(id,invoice_id,party_id,settled_amount,settlement_date,notes,settlement_kind)
             VALUES (?,?,?,?,?,'Customer advance','ADVANCE')",
            params![uid(),id,p.party_id,money(p.advance_paise),p.invoice_date],
        )?;
    }

    if old.is_none() && paise(p.paid_amount) > 0 {
        let paid = money(paise(p.paid_amount));
        let (_, bank) = commands::parse_payment_liquidity(&p.payment_method, paid);
        let mut bank_id = String::new();
        if bank > 0. {
            bank_id = match p.bank_account_id.as_deref().filter(|id| !id.is_empty()) {
                Some(account) => account.to_owned(),
                None => c
                    .query_row(
                        "SELECT id FROM bank_accounts ORDER BY is_primary DESC,created_at LIMIT 1",
                        [],
                        |r| r.get(0),
                    )
                    .optional()?
                    .unwrap_or_default(),
            };
            if bank_id.is_empty() {
                c.execute("INSERT INTO bank_accounts(id,account_name,bank_name,account_number,current_balance,is_primary,created_at)
                    VALUES('BANK-PRIMARY','Primary Operating Account','Commercial Bank','0001',0,1,?)",[now])?;
                bank_id = "BANK-PRIMARY".into();
            }
            c.execute(
                "UPDATE invoices SET bank_account_id=? WHERE id=?",
                params![bank_id, id],
            )?;
        }
        if let Some(party) = &p.party_id {
            gst::settle_explicit_allocations(
                c,
                &BillSettlementPayload {
                    party_id: party.clone(),
                    party_name: p.party_name.clone(),
                    total_amount: paid,
                    payment_type: if purchase { "OUT".into() } else { "IN".into() },
                    payment_date: p.invoice_date.clone(),
                    payment_method: p.payment_method.clone(),
                    bank_account_id: Some(bank_id),
                    reference: number,
                    notes: p.notes.clone(),
                    allocations: allocations.clone(),
                },
            )?;
        } else if bank > 0.
            && c.execute(
                "UPDATE bank_accounts SET current_balance=current_balance+? WHERE id=?",
                params![direction as f64 * bank, bank_id],
            )? != 1
        {
            return Err("Unknown bank account".into());
        }
    }
    if purchase {
        let open = paise(v.total_amount) > paise(p.paid_amount);
        if open && let Some(s) = &p.schedule {
            update_supplier_credit_schedule_internal(c, id, s)?;
        } else {
            c.execute("UPDATE supplier_credit_schedules SET party_id=?,status=?,updated_at=? WHERE invoice_id=?",
                params![p.party_id,if open{"ACTIVE"}else{"PAID"},now,id])?;
        }
    }
    Ok(())
}

fn mutate(c: &mut Connection, p: InvoiceMutation, op: &str) -> LedgerResult<LedgerInvoiceDetail> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(id) = commands::lookup_idempotent_entity(&tx, p.idempotency_key.as_deref(), op)? {
        return Ok(get_ledger_invoice_internal(&tx, &id)?);
    }
    let has_prior_due = !p.previous_invoice_ids.is_empty() || p.opening_due_paise != 0;
    let has_adjustment = has_prior_due || p.advance_paise != 0;
    if p.invoice_id.is_some() != (op == "FULL_EDIT")
        || (op == "CHECKOUT" && !has_adjustment)
        || (op != "CHECKOUT" && has_prior_due)
    {
        return Err("Incorrect operation for the selected bill or previous dues".into());
    }
    let plan = prepare(&tx, p)?;
    for snap in &plan.draft.expected_inventory {
        if let Some(change) = plan.preview.changes.iter().find(|ch| ch.item_id == snap.item_id)
            && ((change.stock_before - snap.stock_before).abs() > 1e-6
                || change.cost_before_paise != snap.cost_before_paise
                || change.sale_before_paise != snap.sale_before_paise)
        {
            return Err("Stock or prices changed since preview. Please review again before saving.".into());
        }
    }
    let now = Local::now().to_rfc3339();
    post(&tx, &plan, &now)?;
    let id = &plan.preview.gst_info.invoice_id;
    let result = get_ledger_invoice_internal(&tx, id)?;
    DatabaseManager::log_audit(
        &tx,
        op,
        "INVOICE",
        id,
        &serde_json::to_string(&(&plan.old, &result, &plan.preview))?,
    )?;
    commands::record_idempotent_entity(&tx, plan.draft.idempotency_key.as_deref(), op, id, &now)?;
    tx.commit()?;
    Ok(result)
}
pub fn commit_invoice_mutation_internal(
    c: &mut Connection,
    p: InvoiceMutation,
) -> Result<LedgerInvoiceDetail, String> {
    mutate(c, p, "CREATE_BILL").map_err(err)
}
pub fn full_edit_invoice_internal(
    c: &mut Connection,
    p: InvoiceMutation,
) -> Result<LedgerInvoiceDetail, String> {
    mutate(c, p, "FULL_EDIT").map_err(err)
}
pub fn checkout_with_previous_balance_internal(
    c: &mut Connection,
    p: InvoiceMutation,
) -> Result<LedgerInvoiceDetail, String> {
    mutate(c, p, "CHECKOUT").map_err(err)
}

fn with_db<T>(
    state: State<'_, Mutex<AppState>>,
    app: Option<&tauri::AppHandle>,
    action: impl FnOnce(&mut Connection) -> Result<T, String>,
) -> Result<T, String> {
    let state = state.lock().map_err(err)?;
    if app.is_some() && state.db.check_trial_expired()? {
        return Err("Trial expired".into());
    }
    let mut c = state.db.lock_conn().map_err(err)?;
    commands::ensure_app_unlocked(&c)?;
    let result = action(&mut c)?;
    if app.is_some() {
        commands::run_post_mutation_auto_backup(&c, app, "Ledger")
    }
    Ok(result)
}
#[tauri::command]
pub fn preview_invoice_mutation(
    payload: InvoiceMutation,
    state: State<'_, Mutex<AppState>>,
) -> Result<MutationPreview, String> {
    with_db(state, None, |c| {
        preview_invoice_mutation_internal(c, &payload)
    })
}
#[tauri::command]
pub fn list_supplier_credit_schedules(
    party_id: Option<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<SupplierCreditSchedule>, String> {
    with_db(state, None, |c| {
        list_supplier_credit_schedules_internal(c, party_id.as_deref())
    })
}
#[tauri::command]
pub fn update_supplier_credit_schedule(
    invoice_id: String,
    payload: ScheduleInput,
    app: tauri::AppHandle,
    state: State<'_, Mutex<AppState>>,
) -> Result<(), String> {
    with_db(state, Some(&app), |c| {
        update_supplier_credit_schedule_internal(c, &invoice_id, &payload)
    })
}
macro_rules! bill_command {
    ($name:ident,$payload:ty,$handler:ident) => {
        #[tauri::command]
        pub fn $name(
            payload: $payload,
            app: tauri::AppHandle,
            state: State<'_, Mutex<AppState>>,
        ) -> Result<LedgerInvoiceDetail, String> {
            with_db(state, Some(&app), |c| $handler(c, payload))
        }
    };
}
bill_command!(
    commit_invoice_mutation,
    InvoiceMutation,
    commit_invoice_mutation_internal
);
bill_command!(
    full_edit_invoice,
    InvoiceMutation,
    full_edit_invoice_internal
);
bill_command!(
    checkout_with_previous_balance,
    InvoiceMutation,
    checkout_with_previous_balance_internal
);
bill_command!(
    create_partial_sales_return,
    PartialReturn,
    create_partial_sales_return_internal
);
