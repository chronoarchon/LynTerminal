import { afterEach, expect, test } from "bun:test";
import { getHeldBillsStorageKey, loadHeldBills, saveHeldBill, type HeldBillDraft } from "./heldBills";

const originalWindow = globalThis.window;
afterEach(() => { globalThis.window = originalWindow; });

test("parking a 21st bill preserves all drafts and reports the limit", () => {
  const values = new Map<string, string>();
  globalThis.window = { localStorage: {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => { values.set(key, value); },
  } } as unknown as Window & typeof globalThis;
  const draft: Omit<HeldBillDraft, "id" | "createdAt"> = {
    label: "Customer", partyId: "", customCustomerName: "", notes: "",
    discountValue: 0, discountMode: "AMOUNT", deliveryChargeAmount: 0, customChargeAmount: 0,
    cart: [{ item_name: "Item", quantity: 1, unit: "pcs", unit_price: 118, tax_rate: 10 }],
  };
  for (let i = 0; i < 20; i++) expect(saveHeldBill("pos", { ...draft, label: `Customer ${i}` }).ok).toBe(true);
  const before = values.get(getHeldBillsStorageKey("pos"));
  const result = saveHeldBill("pos", draft);
  expect(result.ok).toBe(false);
  expect(result.error).toContain("20 held bills");
  expect(values.get(getHeldBillsStorageKey("pos"))).toBe(before);
  expect(loadHeldBills("pos").some(b => b.label === "Customer 0")).toBe(true);
});
