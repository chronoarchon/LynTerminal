use super::*;

pub(super) fn calculate(
    c: &Connection,
    p: &mut InvoiceMutation,
    old: Option<&LedgerInvoiceDetail>,
) -> LedgerResult<MutationPreview> {
    let invoice_id = p.invoice_id.clone().unwrap_or_else(uid);
    let prior = old
        .map(|_| gst::get_gst_invoice_internal(c, &invoice_id))
        .transpose()?;
    let same = old.is_some_and(|o| o.invoice.party_id == p.party_id);
    let saved = prior.as_ref().filter(|_| same).map(|x| &x.gst_info);
    let (own,code,name,other,gstin):(String,String,String,String,String)=c.query_row(
        "SELECT s.gstin,s.state_code,coalesce(g.state_name,s.state_name),coalesce(g.state_code,s.state_code),
         coalesce(nullif(g.gstin,''),p.tax_number,'') FROM gst_settings s LEFT JOIN parties p ON p.id=?
         LEFT JOIN gst_parties g ON g.party_id=p.id WHERE s.id=1",[&p.party_id],
         |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    let pos = p
        .pos_state_code
        .clone()
        .or_else(|| saved.map(|g| g.pos_state_code.clone()))
        .unwrap_or(other);
    let state = p
        .pos_state_name
        .clone()
        .or_else(|| saved.map(|g| g.pos_state_name.clone()))
        .unwrap_or(name);
    let inter = p.is_interstate.unwrap_or_else(|| {
        saved
            .filter(|g| g.pos_state_code == pos)
            .map_or(code != pos, |g| g.is_interstate)
    });
    let no_tax = p.tax_preset == "NO_TAX" || p.tax_mode == "NO_TAX";
    let reverse = p
        .is_reverse_charge
        .unwrap_or_else(|| saved.is_some_and(|g| g.is_reverse_charge));
    let inclusive = p.tax_mode == "INCLUSIVE";
    if reverse && p.invoice_type != "PURCHASE" {
        return Err("Reverse charge requires a purchase".into());
    }
    if !(0.0..=100.).contains(&p.discount_percent)
        || !(0.0..=1e12).contains(&p.discount_amount)
        || !(-1.0..=1.).contains(&p.round_off)
    {
        return Err("Invalid discount or round off".into());
    }
    let mut ids = HashSet::new();
    let mut lines = Vec::new();
    let mut subtotal = 0_i64;
    let mut inclusive_amounts = Vec::with_capacity(p.items.len());
    for l in &mut p.items {
        if !(0.0..=1e12).contains(&l.unit_price)
            || !l.quantity.is_finite()
            || l.quantity <= 0.
            || l.quantity > 1e9
            || l.quantity * l.unit_price > 1e12
            || [l.discount_percent, l.tax_rate, l.cess_rate]
                .iter()
                .any(|v| !(0.0..=100.).contains(v))
            || l.sale_price.is_some_and(|v| {
                !(0.0..=1e12).contains(&v) || p.invoice_type != "PURCHASE" || l.item_id.is_none()
            })
            || l.is_additional_charge && l.item_id.is_some()
        {
            return Err("Invalid quantity, price, tax, charge or discount".into());
        }
        let id = l.id.clone().unwrap_or_else(uid);
        if !ids.insert(id.clone())
            || l.id.is_some() && !old.is_some_and(|o| o.items.iter().any(|x| x.line.id == id))
        {
            return Err("Invalid or repeated invoice line ID".into());
        }
        if no_tax {
            l.tax_rate = 0.;
            l.cess_rate = 0.
        }
        let hsn = if let Some(it) = &l.item_id {
            let (name,unit,hsn):(String,String,String)=c.query_row("SELECT name,unit,coalesce(hsn_code,'') FROM items LEFT JOIN gst_items ON item_id=id WHERE id=?",[it],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            if l.item_name.is_empty() {
                l.item_name = name
            }
            if l.unit.is_empty() {
                l.unit = unit
            }
            hsn
        } else {
            String::new()
        };
        if l.item_name.trim().is_empty() {
            return Err("Line name is required".into());
        }
        let gross = l.quantity * l.unit_price;
        let disc = money(paise(gross * l.discount_percent / 100.));
        let base = paise(
            (gross - disc)
                / if inclusive {
                    1. + (l.tax_rate + l.cess_rate) / 100.
                } else {
                    1.
                },
        );
        inclusive_amounts.push(paise(gross - disc));
        subtotal += base;
        if subtotal > 100_000_000_000_000 {
            return Err("Invoice too large".into());
        }
        lines.push(GstInvoiceItemRecord {
            id,
            invoice_id: invoice_id.clone(),
            item_id: l.item_id.clone(),
            hsn_code: l.hsn_code.clone().unwrap_or(hsn),
            quantity: l.quantity,
            unit: l.unit.clone(),
            rate: l.unit_price,
            discount_amount: disc,
            taxable_amount: money(base),
            tax_rate: l.tax_rate,
            cgst_rate: if inter { 0. } else { l.tax_rate / 2. },
            sgst_rate: if inter { 0. } else { l.tax_rate / 2. },
            igst_rate: if inter { l.tax_rate } else { 0. },
            cess_rate: l.cess_rate,
            cgst_amount: 0.,
            sgst_amount: 0.,
            igst_amount: 0.,
            cess_amount: 0.,
            line_total: 0.,
        });
    }
    let discount = if p.discount_percent > 0. {
        (subtotal as f64 * p.discount_percent / 100.).round() as i64
    } else {
        paise(p.discount_amount)
    };
    if discount > subtotal {
        return Err("Discount exceeds subtotal".into());
    }
    let (mut cg, mut sg, mut ig, mut cess) = (0, 0, 0, 0);
    let mut accumulated = 0;
    let mut allocated = 0;
    for (l, inclusive_amount) in lines.iter_mut().zip(inclusive_amounts) {
        let base = paise(l.taxable_amount);
        accumulated += base;
        let target = (accumulated as f64 * discount as f64 / subtotal.max(1) as f64).round() as i64;
        let net = base - (target - allocated);
        allocated = target;
        let extra = (net as f64 * l.cess_rate / 100.).round() as i64;
        // Preserve the exact entered gross for inclusive lines, including odd paise.
        let tax = if inclusive && discount == 0 {
            (inclusive_amount - net - extra).max(0)
        } else {
            (net as f64 * l.tax_rate / 100.).round() as i64
        };
        let (a, b, d) = if inter {
            (0, 0, tax)
        } else {
            (tax / 2, tax - tax / 2, 0)
        };
        l.cgst_amount = money(a);
        l.sgst_amount = money(b);
        l.igst_amount = money(d);
        l.cess_amount = money(extra);
        l.taxable_amount = money(net);
        l.line_total = money(net + tax + extra);
        cg += a;
        sg += b;
        ig += d;
        cess += extra;
    }
    if let (Some(o), Some(before)) = (old, &prior)
        && p.invoice_type == "SALE"
    {
        for x in &o.items {
            let returned = x.line.quantity - x.returnable_qty;
            if returned <= 0. {
                continue;
            }
            let l = lines
                .iter()
                .find(|l| l.id == x.line.id)
                .ok_or("Cannot remove a returned line")?;
            let prev = before
                .gst_items
                .iter()
                .find(|l| l.id == x.line.id)
                .ok_or("Missing returned tax details")?;
            if l.item_id != x.line.item_id
                || l.quantity < returned
                || l.rate != x.line.unit_price
                || l.tax_rate != prev.tax_rate
                || l.cess_rate != prev.cess_rate
                || inter != before.gst_info.is_interstate
                || (l.taxable_amount / l.quantity - prev.taxable_amount / prev.quantity).abs()
                    > 0.00001
            {
                return Err("Cannot change the terms or remove quantities already credited".into());
            }
        }
    }
    let tax = cg + sg + ig + cess;
    let amount = subtotal - discount + if reverse { 0 } else { tax } + paise(p.round_off);
    if amount < 0 {
        return Err("Negative invoice total".into());
    }
    let gst_info = GstInvoiceRecord {
        invoice_id,
        place_of_supply: p
            .place_of_supply
            .clone()
            .unwrap_or_else(|| format!("{pos}-{state}")),
        pos_state_code: pos,
        pos_state_name: state,
        supplier_gstin: saved.map(|g| g.supplier_gstin.clone()).unwrap_or(own),
        customer_gstin: p
            .customer_gstin
            .clone()
            .or_else(|| saved.map(|g| g.customer_gstin.clone()))
            .unwrap_or(gstin),
        is_interstate: inter,
        is_reverse_charge: reverse,
        cgst_amount: money(cg),
        sgst_amount: money(sg),
        igst_amount: money(ig),
        cess_amount: money(cess),
        round_off: money(paise(p.round_off)),
        eway_bill_no: p
            .eway_bill_no
            .clone()
            .or_else(|| saved.and_then(|g| g.eway_bill_no.clone())),
        vehicle_no: p
            .vehicle_no
            .clone()
            .or_else(|| saved.and_then(|g| g.vehicle_no.clone())),
        transporter_name: p
            .transporter_name
            .clone()
            .or_else(|| saved.and_then(|g| g.transporter_name.clone())),
        bill_reference_type: saved
            .map(|g| g.bill_reference_type.clone())
            .unwrap_or_else(|| "New Ref".into()),
    };
    Ok(MutationPreview {
        changes: vec![],
        subtotal: money(subtotal),
        discount_amount: money(discount),
        tax_amount: money(tax),
        total_amount: money(amount),
        gst_info,
        gst_items: lines,
        previous_due_paise: old.map_or(0, |o| o.previous_due_paise),
    })
}

pub(super) fn header(c: &Connection, g: &GstInvoiceRecord) -> LedgerResult<()> {
    c.execute("INSERT INTO gst_invoices(invoice_id,place_of_supply,pos_state_code,pos_state_name,supplier_gstin,customer_gstin,
        is_interstate,is_reverse_charge,cgst_amount,sgst_amount,igst_amount,cess_amount,round_off,eway_bill_no,vehicle_no,transporter_name,bill_reference_type)
        VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",params![g.invoice_id,g.place_of_supply,g.pos_state_code,g.pos_state_name,g.supplier_gstin,g.customer_gstin,
        g.is_interstate,g.is_reverse_charge,g.cgst_amount,g.sgst_amount,g.igst_amount,g.cess_amount,g.round_off,g.eway_bill_no,g.vehicle_no,g.transporter_name,g.bill_reference_type])?;
    Ok(())
}
pub(super) fn line(c: &Connection, l: &GstInvoiceItemRecord) -> LedgerResult<()> {
    c.execute("INSERT INTO gst_invoice_items(id,invoice_id,item_id,hsn_code,quantity,unit,rate,discount_amount,taxable_amount,tax_rate,
        cgst_rate,cgst_amount,sgst_rate,sgst_amount,igst_rate,igst_amount,cess_rate,cess_amount,line_total,cost_price)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,(SELECT cost_price FROM invoice_items WHERE id=?1))",
        params![l.id,l.invoice_id,l.item_id,l.hsn_code,l.quantity,l.unit,l.rate,l.discount_amount,l.taxable_amount,l.tax_rate,l.cgst_rate,l.cgst_amount,l.sgst_rate,l.sgst_amount,l.igst_rate,l.igst_amount,l.cess_rate,l.cess_amount,l.line_total])?;
    Ok(())
}
