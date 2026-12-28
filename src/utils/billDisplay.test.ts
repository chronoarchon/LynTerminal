import { parseQuantityDraft } from "../components/common/QuantityInput";
import { expect, test } from "bun:test";
import { formatAmount, formatCurrency } from "../context/CurrencyContext";
import { buildEscposPreviewLines, invoiceReceiptPayload } from "./escpos";
import type { InvoiceDetail, Settings } from "../types";

test("currency and amounts use Indian grouping with the configured precision", () => {
  expect(formatCurrency(-1234567.89, "₹")).toBe("-₹12,34,567.89");
  expect(formatAmount(10000.57)).toBe("10,000.57");
  expect(formatAmount(123456.125, 3)).toBe("1,23,456.125");
});

test("receipts show product details, calendar date and only outstanding balances", () => {
  const detail = {
    invoice: { invoice_number: "INV-1", invoice_date: "2026-01-09", party_name: "Buyer",
      payment_method: "Cash", subtotal: 10387, total_amount: 10387, paid_amount: 10000,
      discount_amount: 0, tax_amount: 0 },
    items: [{ item_name: "Nut", brand: "Atlas", size: "1 3/4", quantity: 1, unit_price: 10387, line_total: 10387 }],
  } as InvoiceDetail;
  const preview = () => buildEscposPreviewLines({business_name:"Shop", currency_symbol:"₹", currency_code:"INR"} as Settings, invoiceReceiptPayload(detail)).lines.join("\n");
  expect(preview()).toContain("09/01/2026");
  expect(preview()).toContain("Atlas");
  expect(preview()).toContain("1 3/4");
  expect(preview()).toContain("Rs.10,387.00");
  expect(preview()).toMatch(/Balance Due: +Rs\.387\.00/);
  detail.invoice.paid_amount = 10387;
  expect(preview()).not.toContain("Balance Due");
});

test("a cleared POS quantity stays editable until a positive number is entered", () => {
  for (const text of ["", ".", "0", "0."]) {
    expect(parseQuantityDraft(text)).toEqual({ text, quantity: null });
  }
  expect(parseQuantityDraft(".375")?.quantity).toBe(0.375);
  expect(parseQuantityDraft("23.4567")?.quantity).toBe(23.457);
  expect(parseQuantityDraft("-1")).toBeNull();
  expect(parseQuantityDraft("1.2.3")).toBeNull();
});
