import { formatAmount } from "../context/CurrencyContext";
import { displayDate } from "./dateUtils";

export function formatInvoiceShareText(params: {
  businessName: string;
  phone?: string;
  currencySymbol: string;
  invoiceNumber: string;
  invoiceDate: string;
  partyName: string;
  totalAmount: number;
  paidAmount: number;
  status: string;
  upiId?: string;
}): string {
  const cur = params.currencySymbol || "₹";
  const balance = Math.max(0, Math.round((params.totalAmount - params.paidAmount) * 100) / 100);
  const lines = [
    `*${params.businessName || "LynTerminal Store"}*`,
    `Bill: ${params.invoiceNumber} (${displayDate(params.invoiceDate)})`,
    `Customer: ${params.partyName || "Walk-in Customer"}`,
    `Total: ${cur}${formatAmount(params.totalAmount)}`,
    `Paid: ${cur}${formatAmount(params.paidAmount)}`,
  ];
  if (balance > 0.005) {
    lines.push(`Balance Due: *${cur}${formatAmount(balance)}*`);
    if (params.upiId?.trim()) {
      lines.push(`UPI ID: ${params.upiId.trim()}`);
    }
  } else {
    lines.push(`Status: ${params.status}`);
  }
  if (params.phone?.trim()) {
    lines.push(`Contact: ${params.phone.trim()}`);
  }
  return lines.join("\n");
}

export function formatUdhaarReminderText(params: {
  businessName: string;
  phone?: string;
  currencySymbol: string;
  partyName: string;
  balanceDue: number;
  pendingBillsCount?: number;
  upiId?: string;
}): string {
  const cur = params.currencySymbol || "₹";
  const amount = Math.max(0, Math.round(params.balanceDue * 100) / 100);
  const lines = [
    `Hello ${params.partyName},`,
    `Friendly payment reminder from *${params.businessName || "our store"}*:`,
    `Outstanding Balance: *${cur}${amount.toLocaleString("en-IN", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}*`,
  ];
  if (params.pendingBillsCount && params.pendingBillsCount > 0) {
    lines.push(`Pending Invoices: ${params.pendingBillsCount}`);
  }
  if (params.upiId?.trim()) {
    lines.push(`Pay easily via UPI ID: ${params.upiId.trim()}`);
  }
  if (params.phone?.trim()) {
    lines.push(`Store Phone: ${params.phone.trim()}`);
  }
  lines.push("Thank you for your business!");
  return lines.join("\n");
}

export async function copyShareText(text: string): Promise<boolean> {
  if (typeof navigator !== "undefined" && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Fall through to legacy selection copy
    }
  }
  if (typeof document === "undefined") return false;
  const textarea = document.createElement("textarea");
  textarea.value = text;
  textarea.style.position = "fixed";
  textarea.style.opacity = "0";
  document.body.appendChild(textarea);
  textarea.focus();
  textarea.select();
  let ok = false;
  try {
    ok = document.execCommand("copy");
  } catch {
    ok = false;
  }
  document.body.removeChild(textarea);
  return ok;
}
