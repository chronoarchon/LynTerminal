import { expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import { CurrencyProvider } from "../context/CurrencyContext";
import { AppleDialogProvider } from "../components/common/AppleDialog";
import { InvoiceDocModal } from "../components/InvoiceDocModal";
import { GSTTaxInvoiceModal } from "../modules/india_gst/GSTTaxInvoiceModal";
import type { CompleteGstInvoice, GstSettings } from "../modules/india_gst/gstTypes";
import type { Settings } from "../types";
import { pageRanges } from "./invoicePdf";

test("A4 moves whole rows, totals and footer without losing pixels", () => {
  const blocks = [
    { top: 90, bottom: 120 },
    { top: 180, bottom: 245 },
    { top: 190, bottom: 230 },
    { top: 260, bottom: 320 },
  ];
  expect(pageRanges(320, 100, blocks)).toEqual([
    { top: 0, bottom: 90 },
    { top: 90, bottom: 180 },
    { top: 180, bottom: 260 },
    { top: 260, bottom: 320 },
  ]);
  expect(pageRanges(200, 100, [{ top: 0, bottom: 200 }, blocks[0]])).toHaveLength(3);
});

for (const paper_width of ["A4", "80mm", "58mm"] as const) {
  test(`standard and GST ${paper_width} show the balance and product variant`, () => {
    const settings = { paper_width, business_name: "Shop", currency_code: "INR" } as Settings;
    const detail = {
      invoice: { invoice_type: "SALE", invoice_date: "2026-01-09", invoice_number: "INV-00001",
        party_name: "Buyer", payment_method: "Cash", subtotal: 10387, total_amount: 10387,
        paid_amount: 10000, discount_amount: 0, tax_amount: 0, notes: "Leave at reception" },
      items: [{ id: "a", item_name: "Nut", brand: "Atlas", size: "1 3/4", unit: "pcs", quantity: 1, unit_price: 10387, line_total: 10387 }],
      gst_info: { pos_state_code: "27" },
      gst_items: [{ id: "a", quantity: 1, unit: "pcs", rate: 10387, taxable_amount: 10387, line_total: 10387, cgst_amount: 0, sgst_amount: 0, igst_amount: 0 }],
    } as CompleteGstInvoice;
    const common = { settings, onClose: () => {} };
    for (const bill of [
      <InvoiceDocModal {...common} invoiceDetail={detail} />,
      <GSTTaxInvoiceModal {...common} completeInvoice={detail} gstSettings={{ state_code: "27" } as GstSettings} />,
    ]) {
      const html = renderToStaticMarkup(
        <CurrencyProvider symbol="₹" code="INR"><AppleDialogProvider>{bill}</AppleDialogProvider></CurrencyProvider>
      );
      for (const text of ["09/01/2026", "Atlas", "1 3/4", "₹10,387.00", "₹10,000.00", "Balance Due", "₹387.00", "Leave at reception"]) {
        expect(html.includes(text), text).toBe(true);
      }
    }
  });
}
