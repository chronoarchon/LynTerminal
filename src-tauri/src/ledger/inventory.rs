use super::*;

#[derive(Debug, Serialize)]
pub struct InventoryChange {
    pub item_id: String,
    pub stock_before: f64,
    pub stock_after: f64,
    pub cost_before_paise: i64,
    pub cost_after_paise: i64,
    pub sale_before_paise: i64,
    pub sale_after_paise: i64,
    #[serde(skip)]
    events: Vec<Event>,
}
#[derive(Debug)]
struct Event {
    id: String,
    invoice: String,
    revision: i64,
    kind: String,
    qty: f64,
    stock: f64,
    cost: i64,
    sale: i64,
    after_cost: i64,
    after_sale: i64,
    value: i64,
}
#[derive(Default)]
struct Quantities {
    old: f64,
    new: f64,
    value: i64,
    sale: Option<i64>,
}

fn weighted(stock: f64, cost: i64, qty: f64, value: i64) -> i64 {
    if qty <= 0. {
        return cost;
    }
    ((stock.max(0.) * cost as f64 + value as f64) / (stock.max(0.) + qty)).round() as i64
}
pub(super) fn plan(
    c: &Connection,
    p: &InvoiceMutation,
    old: Option<&LedgerInvoiceDetail>,
    lines: &[GstInvoiceItemRecord],
) -> LedgerResult<Vec<InventoryChange>> {
    let purchase = p.invoice_type == "PURCHASE";
    let sign = if purchase { 1. } else { -1. };
    let mut items = BTreeMap::<String, Quantities>::new();
    if let Some(o) = old {
        for l in &o.items {
            if let Some(id) = &l.line.item_id {
                items.entry(id.clone()).or_default().old += sign * l.line.quantity;
            }
        }
    }
    for (l, g) in p.items.iter().zip(lines) {
        if let Some(id) = &l.item_id {
            let q = items.entry(id.clone()).or_default();
            q.new += sign * l.quantity;
            if purchase {
                q.value += paise(g.taxable_amount)
            }
            if let Some(v) = l.sale_price
                && q.sale
                    .replace(paise(v))
                    .is_some_and(|prev| prev != paise(v))
            {
                return Err("Conflicting selling prices for the same item".into());
            }
        }
    }
    let mut changes = vec![];
    for (item_id, q) in items {
        let (stock,cost,sale,tracked):(f64,f64,f64,bool)=c.query_row("SELECT stock_quantity,purchase_price,sale_price,
            track_stock AND NOT EXISTS(SELECT 1 FROM gst_items WHERE item_id=items.id AND is_service=1) FROM items WHERE id=?",
            [&item_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
        if !tracked {
            continue;
        }
        let delta = q.new - q.old;
        if stock + delta < -1e-8 {
            return Err(format!("Insufficient stock for {item_id}").into());
        }
        let mut events = vec![];
        if let Some(o) = old {
            let mut stmt=c.prepare("SELECT e.id,e.invoice_id,e.revision,e.event_type,e.quantity_delta,e.stock_before,e.cost_before_paise,
                e.sale_before_paise,e.cost_after_paise,e.sale_after_paise,e.received_value_paise
                FROM inventory_cost_events e JOIN invoices i ON i.id=e.invoice_id
                WHERE e.item_id=?1 AND (substr(i.invoice_date,1,10),i.created_at,i.rowid) >= (SELECT substr(invoice_date,1,10),created_at,rowid FROM invoices WHERE id=?2)
                ORDER BY substr(i.invoice_date,1,10),i.created_at,i.rowid")?;
            events = stmt
                .query_map(params![item_id, o.invoice.id], |r| {
                    Ok(Event {
                        id: r.get(0)?,
                        invoice: r.get(1)?,
                        revision: r.get(2)?,
                        kind: r.get(3)?,
                        qty: r.get(4)?,
                        stock: r.get(5)?,
                        cost: r.get(6)?,
                        sale: r.get(7)?,
                        after_cost: r.get(8)?,
                        after_sale: r.get(9)?,
                        value: r.get(10)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
        } else {
            // Replay any later SALE/PURCHASE cost events chronologically when a newly entered bill is backdated.
            // Normalize invoice_date to YYYY-MM-DD and compare (date, created_at, rowid) so same-day backdated
            // timestamped events are never skipped while normal same-day entries stay in order.
            // Skip RETURN events so independent future returns on earlier invoices never create phantom negative stock.
            let now_ts = Local::now().to_rfc3339();
            let mut stmt = c.prepare("SELECT e.id,e.invoice_id,e.revision,e.event_type,e.quantity_delta,e.stock_before,e.cost_before_paise,
                e.sale_before_paise,e.cost_after_paise,e.sale_after_paise,e.received_value_paise
                FROM inventory_cost_events e JOIN invoices i ON i.id=e.invoice_id
                WHERE e.item_id=?1 AND (substr(i.invoice_date,1,10) > substr(?2,1,10) OR (substr(i.invoice_date,1,10) = substr(?2,1,10) AND i.created_at > ?3))
                AND e.event_type IN ('PURCHASE','SALE')
                ORDER BY substr(i.invoice_date,1,10),i.created_at,i.rowid")?;
            events = stmt
                .query_map(params![item_id, p.invoice_date, now_ts], |r| {
                    Ok(Event {
                        id: r.get(0)?,
                        invoice: r.get(1)?,
                        revision: r.get(2)?,
                        kind: r.get(3)?,
                        qty: r.get(4)?,
                        stock: r.get(5)?,
                        cost: r.get(6)?,
                        sale: r.get(7)?,
                        after_cost: r.get(8)?,
                        after_sale: r.get(9)?,
                        value: r.get(10)?,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?;
        }
        let revision = old.map_or(1, |o| o.revision + 1);
        if events
            .first()
            .is_none_or(|e| e.invoice != lines[0].invoice_id)
        {
            let mut opening_cost = events.first().map_or(paise(cost), |e| e.cost);
            let opening_sale = events.first().map_or(paise(sale), |e| e.sale);
            let opening_stock = events.first().map_or(stock, |e| e.stock);
            if q.old != 0. && !events.is_empty() {
                return Err(
                    "Cannot reconstruct pre-migration inventory history for this item".into(),
                );
            }
            if purchase && q.old > 0. {
                // Pre-v200 receipts only have a reliable baseline if no later movements intervened.
                opening_cost=paise(c.query_row("SELECT cost_price FROM invoice_items l JOIN invoices i ON i.id=l.invoice_id
                    WHERE l.invoice_id=?1 AND l.item_id=?2 AND cost_price_known=1 AND NOT EXISTS
                    (SELECT 1 FROM stock_movements m WHERE m.item_id=?2 AND m.timestamp>i.created_at)
                    ORDER BY l.rowid LIMIT 1",params![p.invoice_id,item_id],|r|r.get(0)).optional()?
                    .ok_or("Missing original purchase cost history for this edit")?);
            }
            events.insert(
                0,
                Event {
                    id: uid(),
                    invoice: lines[0].invoice_id.clone(),
                    revision,
                    kind: p.invoice_type.clone(),
                    qty: q.old,
                    stock: opening_stock - q.old,
                    cost: opening_cost,
                    sale: opening_sale,
                    after_cost: if events.is_empty() {
                        paise(cost)
                    } else {
                        opening_cost
                    },
                    after_sale: opening_sale,
                    value: 0,
                },
            );
        }
        let mut running = events[0].cost;
        let mut selling = events[0].sale;
        let mut last_cost = running;
        let mut last_sale = selling;
        // Preserve unrelated adjustments between events, including explicit catalogue repricing.
        for (i, e) in events.iter_mut().enumerate() {
            let original_sale = e.after_sale;
            if i == 0 {
                if (e.qty - q.old).abs() > 1e-7 {
                    return Err("Inventory history does not match the bill".into());
                }
                e.qty = q.new;
                e.revision = revision;
                e.value = q.value;
                e.after_sale = q
                    .sale
                    .unwrap_or(if q.new == 0. { e.sale } else { e.after_sale });
            } else {
                e.stock += delta;
                if e.cost != last_cost {
                    running = e.cost
                }
                if e.sale != last_sale {
                    selling = e.sale
                }
            }
            if e.stock < -1e-8 || e.stock + e.qty < -1e-8 {
                return Err("Edit would cause negative historical stock".into());
            }
            last_cost = e.after_cost;
            last_sale = original_sale;
            let override_sale = e.sale != e.after_sale;
            e.sale = selling;
            if override_sale {
                selling = e.after_sale
            }
            e.cost = running;
            if e.kind == "PURCHASE" {
                running = weighted(e.stock, running, e.qty, e.value)
            }
            e.after_cost = running;
            e.after_sale = selling;
        }
        if last_cost != paise(cost) {
            running = paise(cost)
        }
        if last_sale != paise(sale) && (events.len() > 1 || q.sale.is_none()) {
            selling = paise(sale)
        }
        changes.push(InventoryChange {
            item_id,
            stock_before: stock,
            stock_after: (stock + delta).max(0.),
            cost_before_paise: paise(cost),
            cost_after_paise: running,
            sale_before_paise: paise(sale),
            sale_after_paise: selling,
            events,
        });
    }
    Ok(changes)
}

fn save(c: &Connection, item: &str, e: &Event, now: &str) -> LedgerResult<()> {
    c.execute("INSERT INTO inventory_cost_events(id,item_id,invoice_id,revision,event_type,quantity_delta,stock_before,stock_after,
        cost_before_paise,cost_after_paise,sale_before_paise,sale_after_paise,received_value_paise,created_at)
        VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET revision=excluded.revision,quantity_delta=excluded.quantity_delta,
        stock_before=excluded.stock_before,stock_after=excluded.stock_after,cost_before_paise=excluded.cost_before_paise,
        cost_after_paise=excluded.cost_after_paise,sale_before_paise=excluded.sale_before_paise,sale_after_paise=excluded.sale_after_paise,
        received_value_paise=excluded.received_value_paise",
        params![e.id,item,e.invoice,e.revision,e.kind,e.qty,e.stock,e.stock+e.qty,e.cost,e.after_cost,e.sale,e.after_sale,e.value,now])?;
    Ok(())
}

pub(super) fn apply(
    c: &Connection,
    changes: &[InventoryChange],
    number: &str,
    now: &str,
) -> LedgerResult<()> {
    for x in changes {
        for e in &x.events {
            save(c, &x.item_id, e, now)?;
            if e.kind == "SALE" {
                for table in ["invoice_items", "gst_invoice_items"] {
                    c.execute(&format!("UPDATE {table} SET cost_price=?1 WHERE item_id=?2 AND
                       (invoice_id=?3 OR invoice_id IN (SELECT id FROM invoices WHERE return_of_invoice_id=?3))"),
                        params![money(e.cost),x.item_id,e.invoice])?;
                }
            } else if e.kind == "PURCHASE" {
                // Keep edited PURCHASE lines recording pre-purchase carrying cost cleanly.
                c.execute(
                    "UPDATE invoice_items SET cost_price=?1, cost_price_known=1 WHERE invoice_id=?2 AND item_id=?3",
                    params![money(e.cost), e.invoice, x.item_id],
                )?;
            }
        }
        c.execute(
            "UPDATE items SET stock_quantity=?,purchase_price=?,sale_price=? WHERE id=?",
            params![
                x.stock_after,
                money(x.cost_after_paise),
                money(x.sale_after_paise),
                x.item_id
            ],
        )?;
        if x.stock_after != x.stock_before {
            let e = &x.events[0];
            c.execute("INSERT INTO stock_movements(id,item_id,item_name,change_quantity,quantity_after,movement_type,reference_id,timestamp,notes)
                SELECT ?,id,name,?,stock_quantity,?,?,?,? FROM items WHERE id=?",
                params![uid(),x.stock_after-x.stock_before,if e.revision==1{&e.kind}else{"EDIT"},number,now,format!("Bill revision {}",e.revision),x.item_id])?;
        }
    }
    Ok(())
}

// Capture existing POS and GST entry points so they participate in later replays.
// Note: `invoice_items.line_total` may be pre-tax discounted net (ledger/exclusive) or tax-inclusive
// gross (POS inclusive mode), while `gst_invoice_items.line_total` is always tax-inclusive gross.
// For PURCHASE events, `received_value_paise` allocates any header-level discount proportionally.
pub(crate) fn capture(c: &Connection, id: &str) -> Result<(), String> {
    c.execute("INSERT INTO inventory_cost_events(id,item_id,invoice_id,revision,event_type,quantity_delta,stock_before,stock_after,
        cost_before_paise,cost_after_paise,sale_before_paise,sale_after_paise,received_value_paise,created_at)
        SELECT i.id||':'||a.id,a.id,i.id,i.revision,i.invoice_type,sum(m.change_quantity),a.stock_quantity-sum(m.change_quantity),
        a.stock_quantity,CAST(round(100*(SELECT cost_price FROM invoice_items WHERE invoice_id=i.id AND item_id=a.id ORDER BY rowid LIMIT 1)) AS INTEGER),
        CAST(round(100*a.purchase_price) AS INTEGER),CAST(round(100*a.sale_price) AS INTEGER),CAST(round(100*a.sale_price) AS INTEGER),
        CASE WHEN i.invoice_type='PURCHASE' THEN CAST(round(100*(SELECT sum(coalesce(g.taxable_amount,l.unit_price*l.quantity*(1-l.discount_percent/100)))
           * CASE WHEN i.discount_amount > 0 AND i.subtotal > 0
                  AND coalesce((SELECT sum(g2.taxable_amount) FROM gst_invoice_items g2 WHERE g2.invoice_id=i.id), -1) < 0
                  THEN max(0.0, (i.subtotal - i.discount_amount) / i.subtotal) ELSE 1.0 END
           FROM invoice_items l LEFT JOIN gst_invoice_items g ON g.id=l.id WHERE l.invoice_id=i.id AND l.item_id=a.id)) AS INTEGER) ELSE 0 END,i.created_at
        FROM invoices i JOIN stock_movements m ON m.reference_id=i.invoice_number AND m.movement_type=i.invoice_type
        JOIN items a ON a.id=m.item_id WHERE i.id=? AND i.invoice_type IN ('SALE','PURCHASE') GROUP BY a.id",[id]).map_err(err)?;
    Ok(())
}

/// Remove a cancelled invoice's inventory cost event(s) and replay downstream WAC chronologically
/// so subsequent SALE/PURCHASE cost events and `items.purchase_price` reflect the cancellation.
pub(crate) fn reverse_and_replay_on_cancel(
    c: &Connection,
    invoice_id: &str,
    item_ids: &[String],
    now: &str,
) -> Result<(), String> {
    let inv_meta: Option<(String, String, i64)> = c
        .query_row(
            "SELECT substr(invoice_date,1,10), created_at, rowid FROM invoices WHERE id=?1",
            [invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(err)?;
    let Some((inv_date, inv_created, inv_rowid)) = inv_meta else {
        return Ok(());
    };
    let unique_items: HashSet<&str> = item_ids.iter().map(String::as_str).collect();
    for item_id in unique_items {
        let target_ev: Option<(String, i64)> = c
            .query_row(
                "SELECT id, cost_before_paise FROM inventory_cost_events WHERE invoice_id=?1 AND item_id=?2 ORDER BY rowid LIMIT 1",
                params![invoice_id, item_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?;
        let Some((target_id, opening_cost)) = target_ev else {
            continue;
        };
        let (cur_cost, cur_sale): (f64, f64) = c
            .query_row(
                "SELECT purchase_price, sale_price FROM items WHERE id=?1",
                [item_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(err)?;
        let mut stmt = c
            .prepare(
                "SELECT e.id,e.invoice_id,e.revision,e.event_type,e.quantity_delta,e.stock_before,e.cost_before_paise,
                        e.sale_before_paise,e.cost_after_paise,e.sale_after_paise,e.received_value_paise
                 FROM inventory_cost_events e JOIN invoices i ON i.id=e.invoice_id
                 WHERE e.item_id=?1 AND e.id!=?2
                   AND (substr(i.invoice_date,1,10),i.created_at,i.rowid) >= (?3,?4,?5)
                   AND e.event_type IN ('PURCHASE','SALE','RETURN','PURCHASE_RETURN')
                 ORDER BY substr(i.invoice_date,1,10),i.created_at,i.rowid",
            )
            .map_err(err)?;
        let mut events: Vec<Event> = stmt
            .query_map(params![item_id, target_id, inv_date, inv_created, inv_rowid], |r| {
                Ok(Event {
                    id: r.get(0)?,
                    invoice: r.get(1)?,
                    revision: r.get(2)?,
                    kind: r.get(3)?,
                    qty: r.get(4)?,
                    stock: r.get(5)?,
                    cost: r.get(6)?,
                    sale: r.get(7)?,
                    after_cost: r.get(8)?,
                    after_sale: r.get(9)?,
                    value: r.get(10)?,
                })
            })
            .map_err(err)?
            .collect::<rusqlite::Result<_>>()
            .map_err(err)?;
        let delta: f64 = c
            .query_row(
                "SELECT quantity_delta FROM inventory_cost_events WHERE id=?1",
                [&target_id],
                |r| r.get(0),
            )
            .map_err(err)?;
        let mut running = opening_cost;
        let mut last_cost = c
            .query_row(
                "SELECT cost_after_paise FROM inventory_cost_events WHERE id=?1",
                [&target_id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(err)?;
        for e in &mut events {
            e.stock -= delta;
            if e.cost != last_cost {
                running = e.cost;
            }
            last_cost = e.after_cost;
            e.cost = running;
            if e.kind == "PURCHASE" {
                running = weighted(e.stock, running, e.qty, e.value);
            } else if e.kind == "RETURN" && e.qty > 0. && e.value > 0 {
                running = weighted(e.stock, running, e.qty, e.value);
            }
            e.after_cost = running;
            save(c, item_id, e, now).map_err(err)?;
            if e.kind == "SALE" {
                for table in ["invoice_items", "gst_invoice_items"] {
                    c.execute(
                        &format!(
                            "UPDATE {table} SET cost_price=?1 WHERE item_id=?2 AND
                             (invoice_id=?3 OR invoice_id IN (SELECT id FROM invoices WHERE return_of_invoice_id=?3))"
                        ),
                        params![money(e.cost), item_id, e.invoice],
                    )
                    .map_err(err)?;
                }
            }
        }
        let next_cost = if last_cost != paise(cur_cost) && !events.is_empty() {
            paise(cur_cost)
        } else {
            running
        };
        let _ = cur_sale;
        c.execute(
            "UPDATE items SET purchase_price=?1 WHERE id=?2",
            params![money(next_cost), item_id],
        )
        .map_err(err)?;
        c.execute("DELETE FROM inventory_cost_events WHERE id=?1", [&target_id])
            .map_err(err)?;
    }
    Ok(())
}

/// Record a PURCHASE_RETURN cost event (when linked to an invoice row) and replay any later events chronologically.
pub(crate) fn record_purchase_return_and_replay(
    c: &Connection,
    source_invoice_id: Option<&str>,
    item_id: &str,
    qty: f64,
    stock_after: f64,
    prev_cost_paise: i64,
    return_date: &str,
    now: &str,
) -> Result<(), String> {
    if let Some(inv_id) = source_invoice_id.filter(|s| !s.trim().is_empty()) {
        let inv_exists: i64 = c
            .query_row("SELECT COUNT(*) FROM invoices WHERE id=?1", [inv_id], |r| r.get(0))
            .unwrap_or(0);
        if inv_exists > 0 {
            let sale_paise: i64 = c
                .query_row("SELECT CAST(round(100*sale_price) AS INTEGER) FROM items WHERE id=?1", [item_id], |r| r.get(0))
                .map_err(err)?;
            let stock_before = stock_after + qty;
            let ev_id = uid();
            c.execute(
                "INSERT INTO inventory_cost_events(id,item_id,invoice_id,revision,event_type,quantity_delta,stock_before,stock_after,
                    cost_before_paise,cost_after_paise,sale_before_paise,sale_after_paise,received_value_paise,created_at)
                 VALUES (?,?,?,1,'PURCHASE_RETURN',?,?,?,?,?,?,?,0,?)",
                params![
                    ev_id,
                    item_id,
                    inv_id,
                    -qty,
                    stock_before,
                    stock_after,
                    prev_cost_paise,
                    prev_cost_paise,
                    sale_paise,
                    sale_paise,
                    now
                ],
            )
            .map_err(err)?;
        }
    }

    let mut stmt = c
        .prepare(
            "SELECT e.id,e.invoice_id,e.revision,e.event_type,e.quantity_delta,e.stock_before,e.cost_before_paise,
                    e.sale_before_paise,e.cost_after_paise,e.sale_after_paise,e.received_value_paise
             FROM inventory_cost_events e JOIN invoices i ON i.id=e.invoice_id
             WHERE e.item_id=?1 AND substr(i.invoice_date,1,10) > substr(?2,1,10)
               AND e.event_type IN ('PURCHASE','SALE')
             ORDER BY substr(i.invoice_date,1,10),i.created_at,i.rowid",
        )
        .map_err(err)?;
    let mut events: Vec<Event> = stmt
        .query_map(params![item_id, return_date], |r| {
            Ok(Event {
                id: r.get(0)?,
                invoice: r.get(1)?,
                revision: r.get(2)?,
                kind: r.get(3)?,
                qty: r.get(4)?,
                stock: r.get(5)?,
                cost: r.get(6)?,
                sale: r.get(7)?,
                after_cost: r.get(8)?,
                after_sale: r.get(9)?,
                value: r.get(10)?,
            })
        })
        .map_err(err)?
        .collect::<rusqlite::Result<_>>()
        .map_err(err)?;
    if events.is_empty() {
        return Ok(());
    }
    let mut running = prev_cost_paise;
    let mut last_cost = prev_cost_paise;
    for e in &mut events {
        e.stock -= qty;
        if e.cost != last_cost {
            running = e.cost;
        }
        last_cost = e.after_cost;
        e.cost = running;
        if e.kind == "PURCHASE" {
            running = weighted(e.stock, running, e.qty, e.value);
        }
        e.after_cost = running;
        save(c, item_id, e, now).map_err(err)?;
        if e.kind == "SALE" {
            for table in ["invoice_items", "gst_invoice_items"] {
                c.execute(
                    &format!(
                        "UPDATE {table} SET cost_price=?1 WHERE item_id=?2 AND
                         (invoice_id=?3 OR invoice_id IN (SELECT id FROM invoices WHERE return_of_invoice_id=?3))"
                    ),
                    params![money(e.cost), item_id, e.invoice],
                )
                .map_err(err)?;
            }
        }
    }
    c.execute(
        "UPDATE items SET purchase_price=?1 WHERE id=?2",
        params![money(running), item_id],
    )
    .map_err(err)?;
    Ok(())
}
