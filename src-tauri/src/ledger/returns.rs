use super::*;

pub fn create_partial_sales_return_internal(
    c: &mut Connection,
    p: PartialReturn,
) -> Result<LedgerInvoiceDetail, String> {
    issue(c, p).map_err(err)
}

fn issue(c: &mut Connection, p: PartialReturn) -> LedgerResult<LedgerInvoiceDetail> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let key = p.idempotency_key.as_deref();
    if let Some(id) = commands::lookup_idempotent_entity(&tx, key, "PARTIAL_RETURN")? {
        return Ok(get_ledger_invoice_internal(&tx, &id)?);
    }
    let original = get_ledger_invoice_internal(&tx, &p.invoice_id)?;
    let inv = &original.invoice;
    if inv.invoice_type != "SALE"
        || matches!(inv.status.as_str(), "CANCELLED" | "RETURNED")
        || p.items.is_empty()
    {
        return Err("Select returnable sale items".into());
    }
    let gst = gst::get_gst_invoice_internal(&tx, &inv.id)?;
    let mut info = gst.gst_info;
    let mut selection = BTreeMap::new();
    for l in p.items {
        if !l.quantity.is_finite()
            || l.quantity <= 0.
            || selection
                .insert(l.source_invoice_item_id, l.quantity)
                .is_some()
        {
            return Err("Return quantities must be positive and lines distinct".into());
        }
    }
    let id = uid();
    let number = format!(
        "CN-{:05}",
        commands::reserve_sequence_number(&tx, "invoices", "invoice_number", "CN-")?
    );
    let now = Local::now();
    let today = now.date_naive().to_string();
    let stamp = now.to_rfc3339();
    let mut credit_lines = vec![];
    let (mut cg, mut sg, mut ig, mut cess, mut base, mut rounding) = (0, 0, 0, 0, 0, 0);
    let mut complete = true;
    // Allocate header round-off and tax residuals once, then use cumulative differences
    // for fractional quantities so the final credit exhausts the original paise.
    let mut running = 0_i64;
    let mut prior = [0_i64; 6];
    let mut raw = [0_i64; 5];
    let target = [
        paise(inv.subtotal) - paise(inv.discount_amount),
        paise(info.cgst_amount),
        paise(info.sgst_amount),
        paise(info.igst_amount),
        paise(info.cess_amount),
    ];
    let raw_total = target.iter().sum::<i64>();
    for (index, x) in original.items.iter().enumerate() {
        let l = &x.line;
        let mut g = gst
            .gst_items
            .iter()
            .find(|g| g.id == l.id)
            .ok_or("Missing source GST line")?
            .clone();
        let mut amounts = [0_i64; 6];
        for (i, v) in [
            g.taxable_amount,
            g.cgst_amount,
            g.sgst_amount,
            g.igst_amount,
            g.cess_amount,
        ]
        .iter()
        .enumerate()
        {
            raw[i] += paise(*v);
            let next = if index + 1 == original.items.len() {
                target[i]
            } else {
                raw[i].min(target[i])
            };
            amounts[i] = next - prior[i];
            prior[i] = next;
        }
        running += amounts[..5].iter().sum::<i64>();
        let round = ((paise(inv.total_amount) - raw_total) as f64 * running as f64
            / raw_total.max(1) as f64)
            .round() as i64;
        amounts[5] = round - prior[5];
        prior[5] = round;
        let Some(qty) = selection.remove(&l.id) else {
            if x.returnable_qty > 1e-8 {
                complete = false
            }
            continue;
        };
        if x.returnable_qty <= 0. || qty > x.returnable_qty + 1e-8 {
            return Err("Quantity exceeds remaining returnable quantity".into());
        }
        let qty = qty.min(x.returnable_qty);
        if x.returnable_qty - qty > 1e-8 {
            complete = false
        }
        let used = l.quantity - x.returnable_qty;
        let part = |n: i64| {
            ((used + qty) * n as f64 / l.quantity).round() as i64
                - (used * n as f64 / l.quantity).round() as i64
        };
        let [b, a, s, i, e, r] = amounts.map(part);
        base += b;
        cg += a;
        sg += s;
        ig += i;
        cess += e;
        rounding += r;
        g.id = uid();
        g.invoice_id = id.clone();
        g.quantity = qty;
        g.taxable_amount = money(b);
        g.cgst_amount = money(a);
        g.sgst_amount = money(s);
        g.igst_amount = money(i);
        g.cess_amount = money(e);
        g.discount_amount = money(part(paise(g.discount_amount)));
        g.line_total = money(b + a + s + i + e);
        credit_lines.push((l, g, money(part(paise(l.line_total)))));
    }
    if !selection.is_empty() {
        return Err("Return line does not belong to this invoice".into());
    }
    let tax = cg + sg + ig + cess;
    let total = base + tax + rounding;
    if total < 0 {
        return Err("Invalid return amount".into());
    }
    let applied = total.min(paise(original.balance_due));
    let excess = total - applied;
    let refund_channel = p
        .refund_method
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .filter(|s| s != "CREDIT" && s != "STORE_CREDIT");
    if excess > 0 && inv.party_id.is_none() && refund_channel.is_none() {
        return Err("A customer account is required to hold excess credit".into());
    }
    tx.execute("INSERT INTO invoices(id,invoice_number,invoice_type,party_id,party_name,invoice_date,due_date,subtotal,
        discount_amount,tax_amount,total_amount,paid_amount,status,payment_method,notes,created_at,reference,return_of_invoice_id,
        tax_mode,tax_preset,party_snapshot_json)
        SELECT ?1,?2,'RETURN',party_id,party_name,?3,?3,?4,0,?5,?6,0,'PAID','Credit Note',?7,?8,invoice_number,id,
        tax_mode,tax_preset,party_snapshot_json FROM invoices WHERE id=?9",
        params![id,number,today,money(base),money(tax),money(total),p.reason.unwrap_or_default(),stamp,inv.id])?;
    info.invoice_id = id.clone();
    info.cgst_amount = money(cg);
    info.sgst_amount = money(sg);
    info.igst_amount = money(ig);
    info.cess_amount = money(cess);
    info.round_off = money(rounding);
    info.bill_reference_type = "Agst Ref".into();
    tax::header(&tx, &info)?;
    for (l, g, line_total) in credit_lines {
        tx.execute("INSERT INTO invoice_items(id,invoice_id,item_id,item_name,quantity,unit,unit_price,discount_percent,tax_rate,
            line_total,is_additional_charge,cost_price,cost_price_known,brand,size,source_invoice_item_id)
            SELECT ?,?,item_id,item_name,?,unit,unit_price,discount_percent,tax_rate,?,is_additional_charge,cost_price,cost_price_known,brand,size,id
            FROM invoice_items WHERE id=?",params![g.id,id,g.quantity,line_total,l.id])?;
        tax::line(&tx, &g)?;
        if !l.is_additional_charge
            && let Some(ref item_id) = l.item_id
        {
            let (cur_stock, cur_cost, cur_sale, tracked): (f64, f64, f64, bool) = tx.query_row(
                "SELECT stock_quantity, purchase_price, sale_price,
                        track_stock = 1 AND NOT EXISTS(SELECT 1 FROM gst_items WHERE item_id=items.id AND is_service=1)
                 FROM items WHERE id=?1",
                params![item_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
            if tracked {
                let (orig_cost, orig_known): (f64, i32) = tx
                    .query_row(
                        "SELECT COALESCE(cost_price, 0.0), COALESCE(cost_price_known, 0) FROM invoice_items WHERE id=?1",
                        params![l.id],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .unwrap_or((cur_cost, 0));
                let return_cost = if (orig_known == 1 || orig_cost > 0.0) && orig_cost.is_finite() && orig_cost >= 0.0 {
                    orig_cost
                } else {
                    cur_cost
                };
                let new_stock = cur_stock + g.quantity;
                let cost_before_paise = paise(cur_cost);
                let return_value_paise = paise(g.quantity * return_cost);
                let cost_after_paise = if cur_stock <= 0.0001 {
                    paise(return_cost)
                } else {
                    ((cur_stock * cost_before_paise as f64 + return_value_paise as f64) / new_stock)
                        .round() as i64
                };
                let new_cost = money(cost_after_paise);
                tx.execute(
                    "UPDATE items SET stock_quantity=?1, purchase_price=?2 WHERE id=?3",
                    params![new_stock, new_cost, item_id],
                )?;
                tx.execute(
                    "INSERT INTO stock_movements(id,item_id,item_name,change_quantity,quantity_after,movement_type,reference_id,timestamp,notes)
                     SELECT ?,id,name,?,stock_quantity,'RETURN',?,?,? FROM items WHERE id=?",
                    params![uid(), g.quantity, number, stamp, inv.invoice_number, item_id],
                )?;
                tx.execute(
                    "INSERT INTO inventory_cost_events(id,item_id,invoice_id,revision,event_type,quantity_delta,stock_before,stock_after,
                        cost_before_paise,cost_after_paise,sale_before_paise,sale_after_paise,received_value_paise,created_at)
                     VALUES (?,?,?,1,'RETURN',?,?,?,?,?,?,?,?,?)",
                    params![
                        uid(),
                        item_id,
                        id,
                        g.quantity,
                        cur_stock,
                        new_stock,
                        cost_before_paise,
                        cost_after_paise,
                        paise(cur_sale),
                        paise(cur_sale),
                        return_value_paise,
                        stamp
                    ],
                )?;
            }
        }
    }
    let balance_reduction = if refund_channel.is_some() { applied } else { total };
    if let Some(party) = &inv.party_id {
        if applied > 0 {
            tx.execute("INSERT INTO bill_settlements(id,invoice_id,party_id,settled_amount,settlement_date,notes,settlement_kind,source_credit_note_id)
                VALUES (?,?,?,?,?,?,'CREDIT_NOTE',?)",params![uid(),inv.id,party,money(applied),today,number,id])?;
        }
        if balance_reduction > 0 {
            tx.execute(
                "UPDATE parties SET current_balance=round(current_balance-?,2) WHERE id=?",
                params![money(balance_reduction), party],
            )?;
        }
    }
    if excess > 0
        && let Some(ref method) = refund_channel
    {
        commands::validate_explicit_payment_split(method, money(excess))?;
        let (_, bank_part) = commands::parse_payment_liquidity(method, money(excess));
        let bank_id = if bank_part > 0.0 {
            let orig_bank_id: Option<String> = tx
                .query_row(
                    "SELECT COALESCE(NULLIF(TRIM(p.bank_account_id), ''), NULLIF(TRIM(i.bank_account_id), ''))
                     FROM invoices i
                     LEFT JOIN payments p ON p.invoice_id = i.id AND p.payment_type = 'IN' AND TRIM(COALESCE(p.bank_account_id, '')) != ''
                     WHERE i.id = ?1
                     ORDER BY p.rowid DESC LIMIT 1",
                    params![inv.id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            let bid = match orig_bank_id {
                Some(b) if !b.trim().is_empty() => b,
                _ => commands::try_ensure_primary_bank_account(&tx)?,
            };
            let updated_bank = tx.execute(
                "UPDATE bank_accounts SET current_balance=ROUND(current_balance-?1,2) WHERE id=?2",
                params![bank_part, bid],
            )?;
            if updated_bank != 1 {
                return Err("Original or primary bank account could not be updated for refund.".into());
            }
            bid
        } else {
            String::new()
        };
        tx.execute(
            "INSERT INTO payments(id,invoice_id,party_id,party_name,amount,payment_type,payment_method,payment_date,reference,notes,bank_account_id)
             VALUES (?1,?2,?3,?4,?5,'OUT',?6,?7,?8,'Refund for Partial Return',?9)",
            params![uid(), id, inv.party_id, inv.party_name, money(excess), method, today, number, bank_id],
        )?;
    }
    // ACCT-C1: Before marking a walk-in sale RETURNED, persist its original tender as a payments row
    // so dashboard/daybook liquidity stays consistent once RETURNED hides the raw invoice row.
    if complete && inv.party_id.is_none() && inv.paid_amount > 0.005 {
        let already_recorded: f64 = tx
            .query_row(
                "SELECT COALESCE(SUM(amount), 0.0) FROM payments WHERE invoice_id = ?1 AND payment_type = 'IN'",
                params![inv.id],
                |r| r.get(0),
            )?;
        let unpersisted = (inv.paid_amount - already_recorded).max(0.0);
        if unpersisted > 0.005 {
            let orig_bank_id: String = tx
                .query_row(
                    "SELECT COALESCE(bank_account_id, '') FROM invoices WHERE id = ?1",
                    params![inv.id],
                    |r| r.get(0),
                )
                .unwrap_or_default();
            tx.execute(
                "INSERT INTO payments(id,invoice_id,party_id,party_name,amount,payment_type,payment_method,payment_date,reference,notes,bank_account_id)
                 VALUES (?1,?2,NULL,?3,?4,'IN',?5,?6,?7,'Original walk-in tender',?8)",
                params![uid(), inv.id, inv.party_name, money(paise(unpersisted)), inv.payment_method, inv.invoice_date, inv.invoice_number, orig_bank_id],
            )?;
        }
    }
    let paid = paise(inv.paid_amount) + applied;
    let status = if complete {
        "RETURNED"
    } else if paid >= paise(inv.total_amount) {
        "PAID"
    } else if paid > 0 {
        "PARTIAL"
    } else {
        &inv.status
    };
    tx.execute(
        "UPDATE invoices SET paid_amount=?,status=?,revision=revision+1,updated_at=? WHERE id=?",
        params![money(paid), status, stamp, inv.id],
    )?;
    let result = get_ledger_invoice_internal(&tx, &id)?;
    DatabaseManager::log_audit(
        &tx,
        "PARTIAL_RETURN",
        "INVOICE",
        &inv.id,
        &serde_json::to_string(
            &serde_json::json!({"credit_note":result,"applied_paise":applied,"advance_paise":excess}),
        )?,
    )?;
    commands::record_idempotent_entity(&tx, key, "PARTIAL_RETURN", &id, &stamp)?;
    tx.commit()?;
    Ok(result)
}
