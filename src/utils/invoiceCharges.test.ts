import { describe, expect, test } from "bun:test";
import { chargeGrossBeforeDiscount, splitInvoiceCharges } from "./invoiceCharges";

describe("invoice charge presentation", () => {
  test("keeps charge lines outside the product table", () => {
    const items = [
      { item_name: "Bulb", is_additional_charge: false },
      { item_name: "Delivery", is_additional_charge: true },
      { item_name: "Service", is_additional_charge: true },
    ];
    const { products, charges } = splitInvoiceCharges(items);
    expect(products.map((item) => item.item_name)).toEqual(["Bulb"]);
    expect(charges.map((item) => item.item_name)).toEqual(["Delivery", "Service"]);
  });

  test("shows the charge before the bill discount in inclusive and exclusive modes", () => {
    expect(chargeGrossBeforeDiscount(20, 1, 18, true)).toBe(20);
    expect(chargeGrossBeforeDiscount(20, 1, 18, false)).toBe(23.6);
  });
});
