export interface ChargeAmounts {
  base: number;
  tax: number;
  gross: number;
}

export function calculateChargeAmounts(
  enteredAmount: number,
  taxRate: number,
  taxInclusive: boolean,
  decimals = 2,
): ChargeAmounts {
  const scale = 10 ** Math.max(0, Math.min(4, decimals));
  const round = (n: number) => Math.round((n + Number.EPSILON) * scale) / scale;
  const amount = round(Number.isFinite(enteredAmount) ? Math.max(0, enteredAmount) : 0);
  const rate = Number.isFinite(taxRate) ? Math.max(0, taxRate) : 0;
  if (taxInclusive) {
    const base = round(rate > 0 ? amount / (1 + rate / 100) : amount);
    return { base, tax: round(amount - base), gross: amount };
  }
  const base = amount;
  const tax = round(base * rate / 100);
  return { base, tax, gross: round(base + tax) };
}
