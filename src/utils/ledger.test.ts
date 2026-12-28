import { expect, test } from "bun:test";
import { accountBalance, alertTab, alertText, allocateTender, calculateLines, unreadAlerts } from "./ledger";
import type { Invoice, Party } from "../types";
import type { BusinessAlert } from "../types/ledger";

const makeParty = (balance: number): Party => ({
  id: "cust-ramesh",
  party_type: "CUSTOMER",
  name: "Ramesh",
  phone: "9876543210",
  email: "",
  address: "",
  tax_number: "",
  opening_balance: 0,
  current_balance: balance,
  created_at: "2026-12-01",
});

const makeSale = (id: string, total: number, paid: number): Invoice => ({
  id,
  invoice_number: `INV-${id}`,
  invoice_type: "SALE",
  party_id: "cust-ramesh",
  party_name: "Ramesh",
  invoice_date: "2026-12-20",
  due_date: "2026-12-28",
  subtotal: total,
  discount_amount: 0,
  tax_amount: 0,
  total_amount: total,
  paid_amount: paid,
  status: paid >= total ? "PAID" : "PARTIAL",
  payment_method: "CASH",
  notes: "",
  reference: null,
  created_at: "2026-12-20T10:00:00",
});

test("Ramesh scenario: 10000 sale, 5000 paid, 3000 return -> 2000 due carried to 7000 bill", () => {
  // After ₹5,000 cash + ₹3,000 credit-note return, inv-1 has paid_amountCache = ₹8,000, remaining ₹2,000.
  const ramesh = makeParty(2000);
  const inv1 = makeSale("1", 10000, 8000);
  const bal = accountBalance(ramesh, [inv1]);
  expect(bal.previous).toBe(2000);
  expect(bal.ids).toEqual(["1"]);

  // Full payment ₹9,000 settles old ₹2,000 + new ₹7,000 -> ₹0 due.
  const full = allocateTender(7000, bal.previous, bal.advance, 9000);
  expect(full.total).toBe(9000);
  expect(full.oldPaid).toBe(2000);
  expect(full.newPaid).toBe(7000);
  expect(full.due).toBe(0);

  // Half payment ₹4,500 settles old ₹2,000 first, leaves ₹4,500 remaining credit.
  const half = allocateTender(7000, bal.previous, bal.advance, 4500);
  expect(half.oldPaid).toBe(2000);
  expect(half.newPaid).toBe(2500);
  expect(half.due).toBe(4500);
});

test("Purchase inward calculates pre-GST base rate + per-item GST accurately", () => {
  const lines = calculateLines(
    [
      { item_name: "Pipe", unit: "pcs", quantity: 10, unit_price: 100, discount_percent: 0, tax_rate: 18 },
      { item_name: "Tape", unit: "pcs", quantity: 5, unit_price: 50, discount_percent: 0, tax_rate: 5 },
    ],
    0,
    false,
    false
  );
  expect(lines[0]).toEqual({ taxable: 1000, tax: 180, total: 1180 });
  expect(lines[1]).toEqual({ taxable: 250, tax: 12.5, total: 262.5 });
});

test("Business alerts route correctly and format Indian currency & DD/MM/YYYY dates", () => {
  const alerts: BusinessAlert[] = [
    {
      event_key: "SUPPLIER_DUE:inv9:2026-12-30",
      event_type: "SUPPLIER_DUE",
      entity_id: "inv9",
      occurrence_date: "2026-12-30",
      title: "Supplier payment due",
      body: "RJ Enterprises · INV-00009 · 10000.00 payable",
      windows_tag: "tag1",
      read_at: null,
      delivery_status: "SENT",
    },
  ];
  expect(alertTab(alerts[0].event_type)).toBe("gst_credit");
  expect(unreadAlerts(alerts).length).toBe(1);
  expect(alertText(alerts[0])).toContain("₹10,000.00 payable");
  expect(alertText(alerts[0])).toContain("30/12/2026");
});
