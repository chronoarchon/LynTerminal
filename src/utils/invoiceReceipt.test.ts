import { expect, test } from "bun:test";
import type { InvoiceDetail } from "../types";
import { invoiceReceiptPayload } from "./escpos";
import { splitInvoiceCharges } from "./invoiceCharges";

test("auto-print receipt preserves gross discount and separates additional charges", () => {
  const detail = {
    invoice: {
      invoice_number: "INV-1", invoice_date: "2026-12-01", invoice_type: "SALE",
      party_name: "Walk-in", payment_method: "Cash", subtotal: 118.64,
      discount_amount: 8.47, gross_discount_amount: 10, discount_percent: 7.14,
      tax_amount: 19.83, total_amount: 130, paid_amount: 130,
      tax_mode: "INCLUSIVE", tax_preset: "INDIA_GST", notes: "",
    },
    items: [
      { item_name: "Product", quantity: 1, unit_price: 118, line_total: 118, tax_rate: 18, is_additional_charge: false },
      { item_name: "Delivery", quantity: 1, unit_price: 22, line_total: 22, tax_rate: 18, is_additional_charge: true },
    ],
  } as InvoiceDetail;
  const payload = invoiceReceiptPayload(detail);
  expect(payload.gross_discount_amount).toBe(10);
  expect(payload.discount_percent).toBe(7.14);
  const { products, charges } = splitInvoiceCharges(payload.items);
  expect(products.map(line => line.name)).toEqual(["Product"]);
  expect(charges.map(line => line.name)).toEqual(["Delivery"]);
  expect(payload.items.reduce((sum, line) => sum + line.line_total, 0) - payload.gross_discount_amount!).toBe(payload.total_amount);
});
