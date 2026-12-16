import { describe, expect, test } from "bun:test";
import { buildCsvContent, escapeCsvCell } from "./utils/csvExport";
import { formatInvoiceShareText, formatUdhaarReminderText } from "./utils/shareSummary";
import { loadHeldBills, removeHeldBill, saveHeldBill } from "./utils/heldBills";

describe("v1.7.21 utilities", () => {
  test("escapeCsvCell neutralizes spreadsheet formula injection while keeping negative numbers intact", () => {
    expect(escapeCsvCell("=CMD|' /C calc'!A0")).toBe("'=CMD|' /C calc'!A0");
    expect(escapeCsvCell("+SUM(A1:A2)")).toBe("'+SUM(A1:A2)");
    expect(escapeCsvCell("-1+1")).toBe("'-1+1");
    expect(escapeCsvCell("@HYPERLINK")).toBe("'@HYPERLINK");
    expect(escapeCsvCell("-42.5")).toBe("-42.5");
    expect(escapeCsvCell(-125.75)).toBe("-125.75");
    expect(escapeCsvCell('Alpha, "Beta"')).toBe('"Alpha, ""Beta"""');
  });

  test("buildCsvContent emits UTF-8 BOM for clean Excel INR support", () => {
    const csv = buildCsvContent(["Item", "Price"], [["Chai", 20]]);
    expect(csv.startsWith("\uFEFFItem,Price\r\nChai,20")).toBe(true);
  });

  test("shareSummary formats invoice receipt and Udhaar reminders cleanly", () => {
    const invText = formatInvoiceShareText({
      businessName: "Kaveri Mart",
      phone: "9876543210",
      currencySymbol: "₹",
      invoiceNumber: "INV-00042",
      invoiceDate: "2026-12-14",
      partyName: "Rohan",
      totalAmount: 1200,
      paidAmount: 700,
      status: "PARTIAL",
      upiId: "kaveri@okaxis",
    });
    expect(invText).toContain("*Kaveri Mart*");
    expect(invText).toContain("Balance Due: *₹500.00*");
    expect(invText).toContain("UPI ID: kaveri@okaxis");

    const reminder = formatUdhaarReminderText({
      businessName: "Kaveri Mart",
      currencySymbol: "₹",
      partyName: "Rohan",
      balanceDue: 1500,
      pendingBillsCount: 2,
      upiId: "kaveri@okaxis",
    });
    expect(reminder).toContain("Hello Rohan,");
    expect(reminder).toContain("Pending Invoices: 2");
    expect(reminder).toContain("kaveri@okaxis");
  });

  test("heldBills preserves billMode cleanly across save and recall", () => {
    const store = new Map<string, string>();
    (globalThis as any).window = {
      localStorage: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => {
          store.set(k, v);
        },
      },
    };
    const saved = saveHeldBill("pos", {
      label: "Distributor X",
      billMode: "PURCHASE",
      partyId: "p-1",
      customCustomerName: "",
      notes: "",
      discountValue: 0,
      discountMode: "AMOUNT",
      deliveryChargeAmount: 0,
      customChargeAmount: 0,
      cart: [{ item_name: "Beans", quantity: 2, unit: "kg", unit_price: 450, tax_rate: 5 }],
    });
    expect(saved.ok).toBe(true);
    expect(saved.bills[0].billMode).toBe("PURCHASE");
    expect(loadHeldBills("pos").length).toBe(1);
    expect(removeHeldBill("pos", saved.bills[0].id).length).toBe(0);
    delete (globalThis as any).window;
  });
});
