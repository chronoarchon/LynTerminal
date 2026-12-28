import React from "react";
import { AlertTriangle } from "lucide-react";
import type { Item } from "../../types";
import type { MutationPreview } from "../../types/ledger";
import { FeatureModal } from "../common/FeatureModal";
import { formatQuantity } from "../../utils/billDisplay";
import { inr } from "../../utils/ledger";

interface PriceChangeDialogProps {
  preview: MutationPreview;
  items: Item[];
  title?: string;
  busy?: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}

export const PriceChangeDialog: React.FC<PriceChangeDialogProps> = ({
  preview,
  items,
  title = "Confirm Inventory Stock & Rate Updates",
  busy = false,
  onCancel,
  onConfirm,
}) => {
  const itemName = (id: string) => items.find((i) => i.id === id)?.name || "Catalog Item";
  return (
    <FeatureModal title={title} onClose={() => { if (!busy) onCancel(); }}>
      <div className="space-y-4 text-xs">
        <div className="flex items-start gap-2.5 rounded-xl border border-amber-200 bg-amber-50 p-3 text-amber-950">
          <AlertTriangle className="w-4 h-4 text-amber-600 shrink-0 mt-0.5" />
          <p className="leading-relaxed">
            <strong>Are you sure you want to update prices and stock?</strong> Saving this bill will update inventory stock quantities and item purchase/selling rates below.
          </p>
        </div>

        <div className="max-h-64 overflow-auto rounded-xl border border-neutral-200">
          <table className="w-full text-left border-collapse">
            <thead className="bg-neutral-50 border-b border-neutral-200 text-[10px] uppercase text-neutral-500">
              <tr>
                <th className="py-2 px-3">Product</th>
                <th className="py-2 px-3 text-right">Stock</th>
                <th className="py-2 px-3 text-right">Avg Cost</th>
                <th className="py-2 px-3 text-right">Sale Price</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-neutral-100 font-mono">
              {preview.changes.map((c) => {
                const costChanged = c.cost_before_paise !== c.cost_after_paise;
                const saleChanged = c.sale_before_paise !== c.sale_after_paise;
                return (
                  <tr key={c.item_id}>
                    <td className="py-2 px-3 font-sans font-semibold text-neutral-900">{itemName(c.item_id)}</td>
                    <td className="py-2 px-3 text-right">
                      {formatQuantity(c.stock_before)} &rarr; <strong className="text-blue-700">{formatQuantity(c.stock_after)}</strong>
                    </td>
                    <td className="py-2 px-3 text-right">
                      {costChanged ? (
                        <span>
                          {inr(c.cost_before_paise / 100)} &rarr; <strong className="text-amber-700">{inr(c.cost_after_paise / 100)}</strong>
                        </span>
                      ) : (
                        <span className="text-neutral-500">{inr(c.cost_after_paise / 100)}</span>
                      )}
                    </td>
                    <td className="py-2 px-3 text-right">
                      {saleChanged ? (
                        <span>
                          {inr(c.sale_before_paise / 100)} &rarr; <strong className="text-emerald-700">{inr(c.sale_after_paise / 100)}</strong>
                        </span>
                      ) : (
                        <span className="text-neutral-500">Unchanged</span>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>

        <div className="flex justify-between items-center rounded-xl bg-neutral-50 px-3.5 py-2.5 font-mono text-xs">
          <span className="font-sans font-semibold text-neutral-700">New Total Bill Amount</span>
          <strong className="text-sm text-black">{inr(preview.total_amount)}</strong>
        </div>

        <div className="flex justify-end gap-2.5 pt-2">
          <button
            type="button"
            disabled={busy}
            onClick={onCancel}
            className="rounded-xl border border-neutral-200 px-4 py-2 text-xs font-semibold text-neutral-700 hover:bg-neutral-50 cursor-pointer disabled:opacity-50"
          >
            Cancel
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={onConfirm}
            className="rounded-xl bg-[#0071E3] hover:bg-blue-700 px-5 py-2 text-xs font-semibold text-white cursor-pointer disabled:opacity-50"
          >
            {busy ? "Updating..." : "Yes, Continue & Save"}
          </button>
        </div>
      </div>
    </FeatureModal>
  );
};
