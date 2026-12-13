import { describe, expect, test } from "bun:test";
import { calculateChargeAmounts } from "./chargeMath";

describe("optional POS charges", () => {
  test("inclusive charge keeps entered amount as the final amount", () => {
    expect(calculateChargeAmounts(118, 18, true)).toEqual({ base: 100, tax: 18, gross: 118 });
  });

  test("exclusive charge adds its configured tax", () => {
    expect(calculateChargeAmounts(100, 18, false)).toEqual({ base: 100, tax: 18, gross: 118 });
  });

  test("zero-rated and invalid charges remain safe", () => {
    expect(calculateChargeAmounts(50, 0, true)).toEqual({ base: 50, tax: 0, gross: 50 });
    expect(calculateChargeAmounts(Number.NaN, 18, false)).toEqual({ base: 0, tax: 0, gross: 0 });
  });
});
