import { describe, expect, test } from "bun:test";
import type { Employee, Invoice, Party, SalaryPayment } from "../types";
import { buyerCreditInvoices, creditBuyers, validateCollection } from "./creditLedger";
import { monthlyBasePay, payrollSummary } from "./payroll";
import { parseReadAlerts, parseReminders, reminderDueAt, reminderStatus, type Reminder } from "./reminders";
import { documentText } from "./businessDocuments";

const party = (id: string, party_type: Party["party_type"], current_balance: number): Party => ({ id, party_type, current_balance, name: id, phone: "", email: "", address: "", tax_number: "", opening_balance: 0, created_at: "" });
const employee: Employee = { id: "staff-1", name: "Alex", role: "Sales", phone: "", email: "", monthly_salary: 10000, salary_type: "MONTHLY", status: "ACTIVE", joining_date: "2026-01-01", notes: "", created_at: "" };
const voucher: SalaryPayment = { id: "pay-1", voucher_number: "SAL-1", employee_id: employee.id, employee_name: employee.name, amount: 2500, payment_date: "2026-12-22", payment_source: "CASH", for_month: "2026-12", days_present: 26, bonus: 500, deductions: 1000, reference: "", notes: "", created_at: "" };
const invoice: Invoice = { id: "bill-1", invoice_number: "INV-1", invoice_type: "SALE", party_id: "buyer-1", party_name: "Buyer", invoice_date: "2026-12-22", due_date: "2026-12-23", subtotal: 10000, discount_amount: 0, tax_amount: 0, total_amount: 10000, paid_amount: 0, status: "CREDIT", payment_method: "CREDIT", notes: "", created_at: "" };
const reminder: Reminder = { id: "reminder-1", title: "Collect payment", date: "2026-12-22", time: "14:30", note: "Call buyer", completed: false, notified: false };

describe("Credit ledger collections", () => {
  test("includes every customer and positive vendor balance", () => {
    expect(creditBuyers([party("zero", "CUSTOMER", 0), party("credit", "CUSTOMER", -50), party("vendor", "VENDOR", 10), party("payable", "VENDOR", -10)]).map((entry) => entry.id)).toEqual(["zero", "credit", "vendor"]);
  });
  test("keeps settled and cancelled buyer sales inspectable and isolates other parties", () => {
    const bills = [invoice, { ...invoice, id: "settled", paid_amount: 10000, status: "PAID" as const, payment_method: "CASH" }, { ...invoice, id: "cancelled", status: "CANCELLED" as const }, { ...invoice, id: "other", party_id: "buyer-2" }, { ...invoice, id: "purchase", invoice_type: "PURCHASE" as const }];
    expect(buyerCreditInvoices(bills, "buyer-1").map((bill) => bill.id)).toEqual(["bill-1", "settled", "cancelled"]);
  });
  test("accepts partial and full collections", () => {
    expect(validateCollection(2000, 10000)).toBeNull();
    expect(validateCollection(10000, 10000)).toBeNull();
    expect(validateCollection(0.1 + 0.2, 0.3)).toBeNull();
  });
  test("rejects invalid amounts and overcollection", () => {
    for (const amount of [0, -1, NaN, Infinity, 10000.01, 0.001]) expect(validateCollection(amount, 10000)).not.toBeNull();
    expect(validateCollection(1, 0)).not.toBeNull();
    expect(validateCollection(1, -10)).not.toBeNull();
    expect(validateCollection(1, NaN)).not.toBeNull();
  });
});

describe("Payroll summary", () => {
  test("matches backend monthly salary equivalents", () => {
    expect(monthlyBasePay({ monthly_salary: 100, salary_type: " DAILY " })).toBe(2600);
    expect(monthlyBasePay({ monthly_salary: 120, salary_type: "WEEKLY" })).toBe(520);
    expect(monthlyBasePay({ monthly_salary: 10, salary_type: "HOURLY" })).toBe(2080);
    expect(monthlyBasePay(employee)).toBe(10000);
  });
  test("uses selected payroll month and active staff with paid amounts subtracted once", () => {
    const summary = payrollSummary([employee, { ...employee, id: "inactive", status: "INACTIVE" }], [voucher, { ...voucher, id: "old", for_month: "2026-11" }, { ...voucher, id: "inactive", employee_id: "inactive" }], "2026-12");
    expect(summary).toEqual({ active: 1, base: 10000, deductions: 1000, bonus: 500, paid: 2500, netPayable: 7000 });
  });
  test("paid salary leaves no outstanding net payable", () => {
    expect(payrollSummary([employee], [{ ...voucher, amount: 9500 }], "2026-12").netPayable).toBe(0);
    expect(payrollSummary([], [], "2026-12").netPayable).toBe(0);
  });
});

describe("Persistent local reminders", () => {
  test("validates untrusted stored data and recovers valid rows", () => {
    expect(parseReminders(JSON.stringify([reminder, null, { ...reminder, completed: "false" }, { ...reminder, time: "bad" }, { ...reminder, date: "2026-02-30" }]))).toEqual([reminder]);
    for (const raw of [null, "broken json", "{}", "null"]) expect(parseReminders(raw)).toEqual([]);
    expect(parseReadAlerts('["stock:1", null, 3]')).toEqual(["stock:1"]);
    expect(parseReadAlerts("oops")).toEqual([]);
  });
  test("interprets reminder date and time locally", () => {
    const date = new Date(reminderDueAt(reminder));
    expect(date.getFullYear()).toBe(2026);
    expect(date.getMonth()).toBe(11);
    expect(date.getDate()).toBe(22);
    expect(date.getHours()).toBe(14);
    expect(date.getMinutes()).toBe(30);
  });
  test("advances through upcoming, due, overdue, and completed", () => {
    const due = reminderDueAt(reminder);
    expect(reminderStatus(reminder, due - 1)).toBe("Upcoming");
    expect(reminderStatus(reminder, due)).toBe("Due");
    expect(reminderStatus(reminder, due + 60_001)).toBe("Overdue");
    expect(reminderStatus({ ...reminder, completed: true }, due + 60_001)).toBe("Completed");
  });
});

test("formatted receipt text preserves the payment snapshot and arithmetic", () => {
  const text = documentText({ company: "Acme", title: "Payment Receipt", rows: [{ label: "Receipt #", value: "RCP-123" }, { label: "Previous Balance", value: "10000.00" }, { label: "Amount Paid", value: "2000.00" }, { label: "Remaining Balance", value: "8000.00" }] });
  expect(text).toContain("Acme\nPayment Receipt");
  expect(text).toContain("Receipt #: RCP-123");
  expect(text).toContain("Remaining Balance: 8000.00");
});
