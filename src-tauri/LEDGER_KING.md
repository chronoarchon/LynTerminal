# Ledger King backend commands

The existing invoice creation commands still accept their original payloads.
Use the new commands below for price confirmation, linked credits and previous
dues. All amounts are in rupees unless the field name ends in `_paise`.
Use ISO dates in `YYYY-MM-DD` form.

## Purchase preview and confirmation

Pass the same `payload` object to `preview_invoice_mutation` and, after
confirmation, `commit_invoice_mutation`. For example, this purchase receives
five units at ₹200 before GST, sets the catalogue selling price to ₹290, and
pays ₹180 immediately. Replace the party and item IDs with local IDs.

```json
{
  "invoice_type": "PURCHASE",
  "party_id": "vendor-id",
  "supplier_bill_no": "S-204",
  "invoice_date": "2026-12-28",
  "due_date": "2027-01-04",
  "payment_method": "CASH",
  "paid_amount": 180,
  "tax_preset": "INDIA_GST",
  "is_interstate": false,
  "items": [
    {
      "item_id": "item-id",
      "quantity": 5,
      "unit_price": 200,
      "tax_rate": 18,
      "sale_price": 290
    }
  ],
  "schedule": {
    "frequency": "WEEKLY",
    "first_due_date": "2027-01-04",
    "installment_paise": 25000
  },
  "idempotency_key": "unique-key-for-this-purchase"
}
```

The preview returns recomputed totals, `gst_info`, `gst_items` and one entry
in `changes` per tracked item. Display `stock_before`, `stock_after`,
`cost_before_paise`, `cost_after_paise`, `sale_before_paise` and
`sale_after_paise`. Omit `sale_price` to keep the selling price. A preview
does not reserve inventory. Commit recalculates against current stock inside
an immediate transaction. Use a fresh idempotency key for each operation and
reuse it for retries of that operation.

Use `tax_preset: "NO_TAX"` for a tax-free bill. For an additional charge,
omit `item_id` and supply `item_name`, `quantity`, `unit_price`,
`tax_rate` and `is_additional_charge: true`. Sales can specify
`tax_mode: "INCLUSIVE"`. Purchase rates are always before GST.

## Editing and settlement

* `get_invoice` keeps the original `invoice` and `items` keys. It also returns
  `revision`, `supplier_bill_no`, `previous_due_paise`, `cash_paid_amount`,
  `credit_adjusted_amount`, `balance_due` and the party snapshot. Cash paid
  includes bank and digital tenders. The legacy `invoice.paid_amount` includes
  applied credit. Each item carries `source_invoice_item_id` and `returnable_qty`.
* For `full_edit_invoice`, supply the complete replacement draft with
  `invoice_id`, the latest `revision` and existing line IDs in `items[].id`.
  Omit the ID for a new line. Use the same draft for preview. Existing payments
  and credits stay attached. An edit cannot move settled bills to another party,
  reduce the total below the amount settled or remove credited quantities.
  Historical edits can fail if pre-v200 records lack a reliable opening cost.
* For `create_partial_sales_return`, send `invoice_id`, optional `reason`,
  a fresh `idempotency_key` and `items` containing `source_invoice_item_id`
  and `quantity`. The command returns the credit note. Reload the source bill
  for its current revision and balance. Excess credit stays on the customer's
  account as an advance. A walk-in sale without an account cannot hold an advance.
* For `checkout_with_previous_balance`, use a `SALE` draft and a nonempty
  `previous_invoice_ids` array. Put the entire tender in `paid_amount`.
  The server applies it to selected open bills in date order, then to the new
  bill. Only new merchandise and charges contribute to the new invoice total.
  The previous balance snapshot is the sum of the selected dues before payment.

## Schedules and alerts

`list_supplier_credit_schedules` accepts an optional `partyId`.
`update_supplier_credit_schedule` accepts `invoiceId` and a `payload` with
the same fields as `schedule`. Supported frequencies are `DAILY`,
`EVERY_3_DAYS`, `WEEKLY`, `MONTHLY`, `CUSTOM` with positive `interval_days`,
and `ONCE` for a specific date. Each subsequent partial payment advances a
recurring schedule one interval. Monthly schedules retain the original day
across short months. A one-time date stays fixed until the bill is paid.

`list_business_alerts` returns current alerts. Pass an `eventKey` to
`mark_alert_read`. On Windows, startup, unlock, mutation and minute scans
use the same delivery guard as `dispatch_windows_notifications`. The native
WinRT sender uses the LynTerminal application ID. A successful send records
Windows accepting the request. Desktop settings control whether a banner appears.

## Account-only balances

For a new customer sale, subtract all open SALE dues from current_balance.
If positive, checkout can include that residual as opening_due_paise (also
accepted without previous_invoice_ids). Tender pays selected invoices, then
the opening balance, then the new sale. If negative, its absolute value is
available as advance_paise against the new sale in either commit or checkout.
Send only actual tender in paid_amount. Both adjustments are revalidated
in the posting transaction. Applied advances appear in credit_adjusted_amount.
