export type BillDiscountMode = "AMOUNT" | "PERCENT";

export interface ResolvedBillDiscount {
  amount: number;
  percent: number;
}

export function resolveBillDiscount(
  grossTotal: number,
  input: number,
  mode: BillDiscountMode,
  decimals = 2,
): ResolvedBillDiscount {
  const scale = 10 ** Math.max(0, Math.min(4, decimals));
  const gross = Number.isFinite(grossTotal) ? Math.max(0, grossTotal) : 0;
  const entered = Number.isFinite(input) ? Math.max(0, input) : 0;
  const percent = mode === "PERCENT" ? Math.min(100, entered) : 0;
  const amount = mode === "PERCENT" ? gross * percent / 100 : Math.min(gross, entered);
  const roundedAmount = Math.round((amount + Number.EPSILON) * scale) / scale;
  return {
    amount: roundedAmount,
    percent: gross > 0 ? Math.round((roundedAmount / gross) * 10000) / 100 : 0,
  };
}
