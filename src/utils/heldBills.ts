export type HeldBillScope = "pos" | "gst_pos";

export interface HeldCartLine {
  item_id?: string;
  item_name: string;
  sku?: string;
  hsn_code?: string;
  quantity: number;
  unit: string;
  unit_price: number;
  discount_percent?: number;
  discount_amount?: number;
  tax_rate: number;
  cess_rate?: number;
  is_service?: boolean;
}

export interface HeldBillDraft {
  id: string;
  label: string;
  createdAt: string;
  billMode?: "SALE" | "QUOTATION" | "PURCHASE";
  isReverseCharge?: boolean;
  customerGstin?: string;
  posStateCode?: string;
  partyId: string;
  customCustomerName: string;
  notes: string;
  discountValue: number;
  discountMode: "AMOUNT" | "PERCENT";
  deliveryChargeAmount: number;
  customChargeAmount: number;
  cart: HeldCartLine[];
}

const STORAGE_KEY_PREFIX = "lynterminal_held_bills_";
const MAX_HELD_BILLS = 20;

export function getHeldBillsStorageKey(scope: HeldBillScope): string {
  return `${STORAGE_KEY_PREFIX}${scope}`;
}

export function loadHeldBills(scope: HeldBillScope): HeldBillDraft[] {
  if (typeof window === "undefined") return [];
  try {
    const raw = window.localStorage.getItem(getHeldBillsStorageKey(scope));
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (entry): entry is HeldBillDraft =>
        Boolean(entry && typeof entry.id === "string" && Array.isArray(entry.cart) && entry.cart.length > 0)
    );
  } catch {
    return [];
  }
}

export function saveHeldBill(
  scope: HeldBillScope,
  draft: Omit<HeldBillDraft, "id" | "createdAt">
): { ok: boolean; bills: HeldBillDraft[]; error?: string } {
  const existing = loadHeldBills(scope);
  if (existing.length >= MAX_HELD_BILLS) {
    return { ok: false, bills: existing, error: "You already have 20 held bills. Recall or remove a held bill before parking another." };
  }
  const nextItem: HeldBillDraft = {
    ...draft,
    id: `HOLD-${Date.now().toString(36).toUpperCase()}`,
    createdAt: new Date().toISOString(),
  };
  const updated = [nextItem, ...existing];
  try {
    if (typeof window === "undefined") throw new Error("Local storage is unavailable");
    window.localStorage.setItem(getHeldBillsStorageKey(scope), JSON.stringify(updated));
    return { ok: true, bills: updated };
  } catch (error) {
    return { ok: false, bills: existing, error: String(error) };
  }
}

export function clearAllHeldBills(): void {
  if (typeof window === "undefined") return;
  for (const scope of ["pos", "gst_pos"] as const) {
    window.localStorage.removeItem(getHeldBillsStorageKey(scope));
  }
}

export function removeHeldBill(scope: HeldBillScope, id: string): HeldBillDraft[] {
  const updated = loadHeldBills(scope).filter((entry) => entry.id !== id);
  if (typeof window !== "undefined") {
    try {
      window.localStorage.setItem(getHeldBillsStorageKey(scope), JSON.stringify(updated));
    } catch {
      // Ignore quota errors gracefully
    }
  }
  return updated;
}
