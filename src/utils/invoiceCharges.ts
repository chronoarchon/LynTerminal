import { calculateChargeAmounts } from "./chargeMath";

export function splitInvoiceCharges<T extends { is_additional_charge?: boolean }>(items: T[]): { products: T[]; charges: T[] } {
  return {
    products: items.filter((item) => !item.is_additional_charge),
    charges: items.filter((item) => item.is_additional_charge),
  };
}

export function chargeGrossBeforeDiscount(
  unitPrice: number,
  quantity: number,
  taxRate: number,
  taxInclusive: boolean,
): number {
  return calculateChargeAmounts(unitPrice * quantity, taxRate, taxInclusive).gross;
}
