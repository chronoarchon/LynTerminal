export interface PosTaxLine {
  unit_price: number;
  quantity: number;
  discount_percent: number;
  tax_rate?: number | null;
}

export interface InclusivePosSummary {
  subtotal: number;
  discount: number;
  tax: number;
  total: number;
}

export function effectivePosTaxRate(
  taxPreset: string,
  itemRate?: number | null,
  defaultRate?: number | null,
): number {
  return taxPreset === "NO_TAX" ? 0 : (itemRate ?? defaultRate ?? 0);
}

const roundTo = (value: number, decimals: number) => {
  const scale = 10 ** decimals;
  return Math.round((value + Number.EPSILON) * scale) / scale;
};

/** Keeps the inclusive-tax subtotal, taxable discount, tax and payable total in the same currency rounding. */
export function calculateInclusivePosSummary(
  cart: PosTaxLine[],
  billDiscount: number,
  defaultTaxRate: number,
  decimals: number
): InclusivePosSummary {
  const gross = cart.reduce(
    (sum, item) => sum + roundTo(item.unit_price * item.quantity * (1 - item.discount_percent / 100), decimals),
    0
  );
  const discount = Math.min(Math.max(0, billDiscount), gross);
  const factor = gross > 0 ? (gross - discount) / gross : 1;
  const total = roundTo(Math.max(0, gross - discount), decimals);
  const rawTax = cart.reduce((sum, item) => {
    const line = roundTo(item.unit_price * item.quantity * (1 - item.discount_percent / 100), decimals) * factor;
    const rate = item.tax_rate ?? defaultTaxRate;
    return sum + (rate > 0 ? (line * rate) / (100 + rate) : 0);
  }, 0);
  const taxBaseAfterDiscount = roundTo(total - rawTax, decimals);
  const rawSubtotal = cart.reduce((sum, item) => {
    const line = roundTo(item.unit_price * item.quantity * (1 - item.discount_percent / 100), decimals);
    const rate = item.tax_rate ?? defaultTaxRate;
    return sum + (rate > 0 ? line / (1 + rate / 100) : line);
  }, 0);
  const subtotal = roundTo(rawSubtotal, decimals);
  const taxableDiscount = roundTo(Math.max(0, subtotal - taxBaseAfterDiscount), decimals);
  const tax = roundTo(total - taxBaseAfterDiscount, decimals);
  return { subtotal, discount: taxableDiscount, tax, total };
}
