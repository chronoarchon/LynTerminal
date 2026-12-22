import type { Invoice, Party } from "../types";

export function creditBuyers(parties: Party[]): Party[] {
  return parties.filter((party) => party.party_type === "CUSTOMER" || party.current_balance > 0);
}

export function buyerCreditInvoices(invoices: Invoice[], partyId: string): Invoice[] {
  // Include settled sales too: older partial cash/bank bills have no credit flag
  // once paid, and must remain available for inspection in the buyer's ledger.
  return invoices.filter((invoice) => invoice.party_id === partyId && invoice.invoice_type === "SALE");
}

export function validateCollection(amount: number, balance: number): string | null {
  if (!Number.isFinite(amount) || amount <= 0 || Math.round(amount * 100) === 0) return "Enter an amount greater than zero.";
  if (Math.abs(amount * 100 - Math.round(amount * 100)) > 0.000001) return "Use at most two decimal places.";
  if (!Number.isFinite(balance) || balance <= 0 || Math.round(amount * 100) > Math.round(balance * 100)) return "Amount cannot exceed the buyer’s outstanding balance.";
  return null;
}
