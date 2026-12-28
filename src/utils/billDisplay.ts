import type { InvoiceItem } from "../types";

export function billItemName(item: Pick<InvoiceItem, "item_name" | "brand" | "size">): string {
  return [item.item_name, item.brand?.trim(), item.size?.trim()].filter(Boolean).join(" - ");
}

const quantityFormat = new Intl.NumberFormat("en-IN", { maximumFractionDigits: 3 });
export const formatQuantity = (quantity: number) => quantityFormat.format(quantity);
