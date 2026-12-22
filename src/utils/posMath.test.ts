import { describe, expect, test } from "bun:test";
import { calculateInclusivePosSummary, effectivePosTaxRate } from "./posMath";

describe("inclusive POS bill rounding", () => {
  test("JPY 118 inclusive at 10% reconciles in whole yen", () => {
    expect(calculateInclusivePosSummary([
      { unit_price: 118, quantity: 1, discount_percent: 0, tax_rate: 10 },
    ], 0, 10, 0)).toEqual({ subtotal: 107, discount: 0, tax: 11, total: 118 });
  });
  test("JPY discounted fractional lines round exactly as the submitted lines", () => {
    const result = calculateInclusivePosSummary([
      { unit_price: 118, quantity: 1, discount_percent: 5, tax_rate: 10 },
      { unit_price: 118, quantity: 1, discount_percent: 5, tax_rate: 10 },
    ], 1, 10, 0);
    expect(result).toEqual({ subtotal: 204, discount: 1, tax: 20, total: 223 });
  });
  test("NO_TAX setup ignores saved item and default tax rates", () => {
    expect(effectivePosTaxRate("NO_TAX", 18, 18)).toBe(0);
    const result = calculateInclusivePosSummary([
      { unit_price: 100, quantity: 1, discount_percent: 0, tax_rate: effectivePosTaxRate("NO_TAX", 18, 18) },
    ], 0, effectivePosTaxRate("NO_TAX", null, 18), 2);
    expect(result).toEqual({ subtotal: 100, discount: 0, tax: 0, total: 100 });
  });

  test("₹60 inclusive item with ₹10 gross discount reconciles every displayed row", () => {
    const result = calculateInclusivePosSummary([{ unit_price: 60, quantity: 1, discount_percent: 0, tax_rate: 18 }], 10, 18, 2);
    expect(result).toEqual({ subtotal: 50.85, discount: 8.48, tax: 7.63, total: 50 });
    expect(Math.round((result.subtotal - result.discount + result.tax) * 100) / 100).toBe(result.total);
  });

  test("mixed taxable and zero-rated lines reconcile after a bill discount", () => {
    const result = calculateInclusivePosSummary([
      { unit_price: 120, quantity: 1, discount_percent: 0, tax_rate: 18 },
      { unit_price: 20, quantity: 1, discount_percent: 0, tax_rate: 0 },
    ], 15, 18, 2);
    expect(Math.round((result.subtotal - result.discount + result.tax) * 100) / 100).toBe(result.total);
  });

  test("discounts greater than gross value clamp at zero", () => {
    expect(calculateInclusivePosSummary([{ unit_price: 60, quantity: 1, discount_percent: 0, tax_rate: 18 }], 100, 18, 2).total).toBe(0);
  });
});
