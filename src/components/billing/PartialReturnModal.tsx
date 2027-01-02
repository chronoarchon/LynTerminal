import React, { useEffect, useMemo, useState } from "react";
import type { LedgerInvoice } from "../../types/ledger";
import { api } from "../../services/api";
import { FeatureModal } from "../common/FeatureModal";
import { billItemName, formatQuantity } from "../../utils/billDisplay";
import { inr, paise } from "../../utils/ledger";
import { field, primary } from "./Fields";
import { QuantityInput } from "../common/QuantityInput";

interface PartialReturnModalProps {
  invoiceId: string;
  onClose: () => void;
  onCompleted: () => void;
}

export const PartialReturnModal: React.FC<PartialReturnModalProps> = ({
  invoiceId,
  onClose,
  onCompleted,
}) => {
  const [detail, setDetail] = useState<LedgerInvoice | null>(null);
  const [qtyMap, setQtyMap] = useState<Record<string, string>>({});
  const [reason, setReason] = useState("Customer Item Return");
  const [refundMethod, setRefundMethod] = useState<"CREDIT" | "CASH" | "UPI" | "BANK">("CREDIT");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [idemKey] = useState(() => `ret-${invoiceId}-${crypto.randomUUID()}`);

  useEffect(() => {
    let active = true;
    api.getInvoice(invoiceId)
      .then((res) => {
        if (!active) return;
        setDetail(res);
        const init: Record<string, string> = {};
        for (const it of res.items) init[it.id] = "";
        setQtyMap(init);
      })
      .catch((e) => { if (active) setError(String(e)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [invoiceId]);

  const lines = useMemo(() => {
    if (!detail) return [];
    return detail.items.filter((it) => !it.is_additional_charge && it.returnable_qty > 0);
  }, [detail]);

  const summary = useMemo(() => {
    if (!detail) return { returnValue: 0, adjustedDue: 0, excessCredit: 0, remainingDue: 0, selectedCount: 0 };
    let returnPaise = 0;
    let selectedCount = 0;
    const gstById = new Map((detail.gst_items || []).map((g) => [g.id, g]));
    const isInclusive = (detail.invoice.tax_mode || "EXCLUSIVE").toUpperCase() === "INCLUSIVE";
    const totalLineBase = detail.items.reduce((sum, it) => sum + Math.max(0, it.line_total), 0);
    const headerDiscount = Math.max(0, detail.invoice.discount_amount || 0);
    const headerRoundOff = detail.gst_info?.round_off || 0;
    const totalGstLine = (detail.gst_items || []).reduce((sum, g) => sum + Math.max(0, g.line_total), 0);
    for (const item of lines) {
      const q = Number(qtyMap[item.id] || 0);
      if (Number.isFinite(q) && q > 0) {
        selectedCount++;
        const clamped = Math.min(q, item.returnable_qty);
        const gstLine = gstById.get(item.id);
        let effectiveTotal = gstLine ? gstLine.line_total : item.line_total;
        if (!gstLine) {
          const share = totalLineBase > 0 ? item.line_total / totalLineBase : 0;
          const netBase = Math.max(0, item.line_total - headerDiscount * share);
          effectiveTotal = isInclusive ? netBase : netBase * (1 + (item.tax_rate || 0) / 100);
        }
        const roundShare = gstLine
          ? (totalGstLine > 0 ? (headerRoundOff * gstLine.line_total) / totalGstLine : 0)
          : (totalLineBase > 0 ? (headerRoundOff * item.line_total) / totalLineBase : 0);
        const perUnitPaise = item.quantity > 0 ? Math.round((paise(effectiveTotal + roundShare) * clamped) / item.quantity) : 0;
        returnPaise += perUnitPaise;
      }
    }
    const openDuePaise = paise(Math.max(0, detail.balance_due));
    const adjustedDuePaise = Math.min(returnPaise, openDuePaise);
    const excessCreditPaise = Math.max(0, returnPaise - openDuePaise);
    const remainingDuePaise = Math.max(0, openDuePaise - adjustedDuePaise);
    return {
      returnValue: returnPaise / 100,
      adjustedDue: adjustedDuePaise / 100,
      excessCredit: excessCreditPaise / 100,
      remainingDue: remainingDuePaise / 100,
      selectedCount,
    };
  }, [detail, lines, qtyMap]);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!detail || saving || summary.selectedCount === 0) return;
    const payloadItems = lines
      .map((item) => ({
        source_invoice_item_id: item.id,
        quantity: Number(qtyMap[item.id] || 0),
      }))
      .filter((x) => Number.isFinite(x.quantity) && x.quantity > 0);
    if (payloadItems.length === 0) return;
    setSaving(true);
    setError("");
    try {
      await api.createPartialSalesReturn({
        invoice_id: detail.invoice.id,
        reason: reason.trim() || "Customer Return",
        idempotency_key: idemKey,
        items: payloadItems,
        refund_method: summary.excessCredit > 0 ? refundMethod : undefined,
      });
      onCompleted();
      onClose();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <FeatureModal title={`Return Items · ${detail?.invoice.invoice_number || ""}`} onClose={() => { if (!saving) onClose(); }}>
      {loading && <p className="text-xs text-neutral-500">Loading invoice lines...</p>}
      {!loading && detail && (
        <form onSubmit={handleSubmit} className="space-y-4 text-xs">
          <div className="flex flex-wrap justify-between gap-2 rounded-xl bg-neutral-50 px-3 py-2 text-neutral-700">
            <span>Party: <strong>{detail.invoice.party_name}</strong></span>
            <span>Open Balance: <strong className="text-rose-700">{inr(detail.balance_due)}</strong></span>
          </div>

          {lines.length === 0 ? (
            <p className="text-xs text-neutral-500 py-4 text-center">No remaining returnable items on this invoice.</p>
          ) : (
            <div className="max-h-60 overflow-auto rounded-xl border border-neutral-200">
              <table className="w-full text-left border-collapse">
                <thead className="bg-neutral-50 border-b border-neutral-200 text-[10px] uppercase text-neutral-500">
                  <tr>
                    <th className="py-2 px-3">Item</th>
                    <th className="py-2 px-2 text-right">Sold</th>
                    <th className="py-2 px-2 text-right">Available</th>
                    <th className="py-2 px-3 text-right">Return Qty</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-neutral-100">
                  {lines.map((item) => {
                    const alreadyReturned = Math.max(0, item.quantity - item.returnable_qty);
                    return (
                      <tr key={item.id}>
                        <td className="py-2 px-3 font-medium">
                          {billItemName(item)}
                          {alreadyReturned > 0 && (
                            <span className="block text-[10px] text-neutral-500">Returned: {formatQuantity(alreadyReturned)}</span>
                          )}
                        </td>
                        <td className="py-2 px-2 text-right font-mono">{formatQuantity(item.quantity)}</td>
                        <td className="py-2 px-2 text-right font-mono text-blue-700">{formatQuantity(item.returnable_qty)}</td>
                        <td className="py-2 px-3 text-right w-28">
                          <div className="flex justify-end">
                            <QuantityInput
                              name={billItemName(item)}
                              quantity={Number(qtyMap[item.id] || 0)}
                              onQuantityChange={(q) => setQtyMap((prev) => ({
                                ...prev,
                                [item.id]: String(Math.min(q, item.returnable_qty)),
                              }))}
                            />
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}

          <label className="block font-semibold">
            Return Reason
            <input className={field} value={reason} onChange={(e) => setReason(e.target.value)} maxLength={240} />
          </label>

          <div className="rounded-xl bg-neutral-50 p-3 space-y-1 font-mono">
            <div className="flex justify-between"><span className="font-sans">Estimated Return Value</span><strong>{inr(summary.returnValue)}</strong></div>
            <div className="flex justify-between text-emerald-700"><span className="font-sans">Adjusted Against Due</span><span>-{inr(summary.adjustedDue)}</span></div>
            {summary.excessCredit > 0 && (
              <>
                <div className="flex justify-between text-blue-700">
                  <span className="font-sans">
                    {refundMethod === "CREDIT" ? "Store Credit Added (Advance)" : `${refundMethod} Refund (Paid Out)`}
                  </span>
                  <span>{inr(summary.excessCredit)}</span>
                </div>
                <label className="block pt-1 font-sans text-[11px] font-semibold text-neutral-700">
                  How to handle excess {inr(summary.excessCredit)}?
                  <select
                    className={field + " mt-1"}
                    value={refundMethod}
                    onChange={(e) => setRefundMethod(e.target.value as "CREDIT" | "CASH" | "UPI" | "BANK")}
                  >
                    <option value="CREDIT">Store Credit (Customer Advance)</option>
                    <option value="CASH">Cash Refund (Deduct from Drawer)</option>
                    <option value="UPI">UPI Refund (Deduct from Bank)</option>
                    <option value="BANK">Bank Transfer Refund</option>
                  </select>
                </label>
              </>
            )}
            <div className="flex justify-between border-t border-neutral-200 pt-1 text-rose-700 font-bold">
              <span className="font-sans">Remaining Balance Due</span>
              <span>{inr(summary.remainingDue)}</span>
            </div>
          </div>

          {error && <p role="alert" className="text-red-700">{error}</p>}

          <div className="flex justify-end gap-2">
            <button type="button" disabled={saving} onClick={onClose} className="rounded-xl border border-neutral-200 px-4 py-2 text-xs font-semibold cursor-pointer">
              Cancel
            </button>
            <button type="submit" disabled={saving || summary.selectedCount === 0} className={primary}>
              {saving ? "Recording Return..." : "Confirm Return"}
            </button>
          </div>
        </form>
      )}
    </FeatureModal>
  );
};
