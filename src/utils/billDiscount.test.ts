import { describe, expect, test } from "bun:test";
import { resolveBillDiscount } from "./billDiscount";

describe("bill-level discounts apply to the payable gross total", () => {
  test("fixed amount subtracts exactly from a tax-included total", () => {
    expect(resolveBillDiscount(120, 20, "AMOUNT")).toEqual({ amount: 20, percent: 16.67 });
    expect(120 - resolveBillDiscount(120, 20, "AMOUNT").amount).toBe(100);
  });

  test("percentage returns the exact currency amount and equivalent rate", () => {
    expect(resolveBillDiscount(120, 20, "PERCENT")).toEqual({ amount: 24, percent: 20 });
  });

  test("discount cannot exceed the bill or 100 percent", () => {
    expect(resolveBillDiscount(100, 200, "AMOUNT")).toEqual({ amount: 100, percent: 100 });
    expect(resolveBillDiscount(100, 140, "PERCENT")).toEqual({ amount: 100, percent: 100 });
  });

  test("zero bill and invalid input stay zero", () => {
    expect(resolveBillDiscount(0, 20, "PERCENT")).toEqual({ amount: 0, percent: 0 });
    expect(resolveBillDiscount(120, Number.NaN, "AMOUNT")).toEqual({ amount: 0, percent: 0 });
  });
});
