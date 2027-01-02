import React, { useEffect, useMemo, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import type { Item, Party, Settings } from "../../types";
import type { InvoiceMutation, LedgerInvoice, MutationLine, MutationPreview } from "../../types/ledger";
import { gstApi } from "../../modules/india_gst/gstApi";
import { api } from "../../services/api";
import { FeatureModal } from "../common/FeatureModal";
import { DateField, RateField, field, primary } from "./Fields";
import { QuantityInput } from "../common/QuantityInput";
import { PriceChangeDialog } from "./PriceChangeDialog";
import { calculateLines, inr } from "../../utils/ledger";

interface FullEditBillModalProps {
  invoiceId: string;
  itemsCatalog: Item[];
  parties: Party[];
  settings: Settings;
  onClose: () => void;
  onSaved: () => void;
}

interface EditableRow extends MutationLine {
  localKey: string;
}

export const FullEditBillModal: React.FC<FullEditBillModalProps> = ({
  invoiceId,
  itemsCatalog,
  parties,
  settings,
  onClose,
  onSaved,
}) => {
  const [detail, setDetail] = useState<LedgerInvoice | null>(null);
  const [rows, setRows] = useState<EditableRow[]>([]);
  const [partyId, setPartyId] = useState<string>("");
  const [partyName, setPartyName] = useState<string>("");
  const [supplierBillNo, setSupplierBillNo] = useState<string>("");
  const [dueDate, setDueDate] = useState<string>("");
  const [notes, setNotes] = useState<string>("");
  const [discountAmount, setDiscountAmount] = useState<number>(0);
  const [discountPercent, setDiscountPercent] = useState<number>(0);
  const [roundOff, setRoundOff] = useState<number>(0);
  const [customerGstin, setCustomerGstin] = useState<string>("");
  const [posStateCode, setPosStateCode] = useState<string | undefined>(undefined);
  const [posStateName, setPosStateName] = useState<string | undefined>(undefined);
  const [isInterstate, setIsInterstate] = useState<boolean>(false);
  const [addItemId, setAddItemId] = useState<string>("");
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [preview, setPreview] = useState<MutationPreview | null>(null);
  const [pendingPayload, setPendingPayload] = useState<InvoiceMutation | null>(null);
  const [idemKey, setIdemKey] = useState(() => `edit-${invoiceId}-${crypto.randomUUID()}`);

  useEffect(() => {
    let active = true;
    api.getInvoice(invoiceId)
      .then((res) => {
        if (!active) return;
        setDetail(res);
        setPartyId(res.invoice.party_id || "");
        setPartyName(res.invoice.party_name || "");
        setSupplierBillNo(res.supplier_bill_no || "");
        setDueDate((res.invoice.due_date || res.invoice.invoice_date).slice(0, 10));
        setNotes(res.invoice.notes || "");
        setDiscountAmount(res.invoice.discount_amount || 0);
        setDiscountPercent(res.invoice.discount_percent || 0);
        setRoundOff(res.gst_info?.round_off || 0);
        setCustomerGstin(res.gst_info?.customer_gstin || "");
        setPosStateCode(res.gst_info?.pos_state_code || undefined);
        setPosStateName(res.gst_info?.pos_state_name || undefined);
        setIsInterstate(Boolean(res.gst_info?.is_interstate));
        const gstById = new Map((res.gst_items || []).map((g) => [g.id, g]));
        setRows(
          res.items.map((it, i) => {
            const g = gstById.get(it.id) || res.gst_items?.[i];
            return {
              localKey: it.id || `row-${i}`,
              id: it.id,
              item_id: it.item_id,
              item_name: it.item_name,
              unit: it.unit,
              quantity: it.quantity,
              unit_price: it.unit_price,
              discount_percent: it.discount_percent || 0,
              tax_rate: it.tax_rate || 0,
              cess_rate: g?.cess_rate || 0,
              hsn_code: g?.hsn_code || "",
              is_additional_charge: it.is_additional_charge,
            };
          })
        );
      })
      .catch((e) => { if (active) setError(String(e)); })
      .finally(() => { if (active) setLoading(false); });
    return () => { active = false; };
  }, [invoiceId]);

  const hasSettlements = Boolean(detail && (detail.cash_paid_amount > 0 || detail.credit_adjusted_amount > 0));
  const isPurchase = detail?.invoice.invoice_type === "PURCHASE";
  const isInclusive = !isPurchase && (detail?.invoice.tax_mode || settings.tax_mode) === "INCLUSIVE";

  const computed = useMemo(() => {
    const subtotal = rows.reduce((s, r) => {
      const gross = r.unit_price * r.quantity * (1 - (r.discount_percent || 0) / 100);
      const totalRate = (r.tax_rate || 0) + (r.cess_rate || 0);
      return s + (isInclusive ? gross / (1 + totalRate / 100) : gross);
    }, 0);
    const clampedDiscount = Math.min(Math.max(0, discountAmount), Math.max(0, subtotal));
    const perLine = calculateLines(rows, clampedDiscount, isInclusive, Boolean(detail?.gst_info?.is_reverse_charge));
    const total = Math.max(0, perLine.reduce((s, r) => s + r.total, 0) + roundOff);
    const belowPaid = Boolean(detail && total + 0.005 < (detail.cash_paid_amount || 0));
    return { perLine, total, subtotal, clampedDiscount, belowPaid };
  }, [rows, discountAmount, isInclusive, detail, roundOff]);

  const buildPayload = (): InvoiceMutation | null => {
    if (!detail || rows.length === 0) return null;
    const clampedPaid = Math.min(Math.max(0, detail.invoice.paid_amount || 0), computed.total);
    return {
      invoice_type: isPurchase ? "PURCHASE" : "SALE",
      invoice_id: detail.invoice.id,
      revision: detail.revision,
      party_id: partyId || null,
      party_name: partyName.trim() || (isPurchase ? "Supplier" : "Walk-in Customer"),
      invoice_date: detail.invoice.invoice_date.slice(0, 10),
      due_date: dueDate || detail.invoice.invoice_date.slice(0, 10),
      items: rows.map(({ localKey: _local, ...rest }) => rest),
      discount_amount: computed.clampedDiscount,
      discount_percent: computed.clampedDiscount > 0 ? 0 : discountPercent,
      round_off: roundOff,
      tax_mode: isPurchase ? "EXCLUSIVE" : (detail.invoice.tax_mode || settings.tax_mode),
      tax_preset: detail.invoice.tax_preset || settings.tax_preset,
      is_interstate: isInterstate,
      customer_gstin: customerGstin,
      pos_state_code: posStateCode,
      pos_state_name: posStateName,
      notes,
      supplier_bill_no: isPurchase ? (supplierBillNo.trim() || null) : undefined,
      paid_amount: clampedPaid,
      payment_method: detail.invoice.payment_method,
      idempotency_key: idemKey,
    };
  };

  const executeCommit = async (payload: InvoiceMutation) => {
    setSaving(true);
    setError("");
    try {
      await api.fullEditInvoice(payload);
      setPreview(null);
      setPendingPayload(null);
      setIdemKey(`edit-${invoiceId}-${crypto.randomUUID()}`);
      onSaved();
      onClose();
    } catch (err) {
      setError(String(err));
      // Keep the same idempotency key so retries after transient failures cannot double-apply the edit.
    } finally {
      setSaving(false);
    }
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (saving || !partyName.trim() || rows.length === 0) return;
    const payload = buildPayload();
    if (!payload) return;
    setSaving(true);
    setError("");
    try {
      const p = await api.previewInvoiceMutation(payload);
      const hasRateChange = p.changes.some(
        (c) => c.cost_before_paise !== c.cost_after_paise || c.sale_before_paise !== c.sale_after_paise
      );
      if (isPurchase && hasRateChange) {
        setPendingPayload(payload);
        setPreview(p);
        setSaving(false);
        return;
      }
      await executeCommit({
        ...payload,
        expected_inventory: p.changes.map((c) => ({
          item_id: c.item_id,
          stock_before: c.stock_before,
          cost_before_paise: c.cost_before_paise,
          sale_before_paise: c.sale_before_paise,
        })),
      });
    } catch (err) {
      setError(String(err));
      setSaving(false);
    }
  };

  const handleAddItem = () => {
    const item = itemsCatalog.find((x) => x.id === addItemId);
    if (!item) return;
    const localKey = `new-${crypto.randomUUID()}`;
    setRows((prev) => [
      ...prev,
      {
        localKey,
        item_id: item.id,
        item_name: item.name,
        unit: item.unit || "pcs",
        quantity: 1,
        unit_price: isPurchase ? item.purchase_price : item.sale_price,
        discount_percent: 0,
        tax_rate: item.tax_rate ?? settings.default_tax_rate ?? 0,
        hsn_code: "",
      },
    ]);
    gstApi.getItemGstProfile(item.id)
      .then((profile) => {
        if (profile?.hsn_code) {
          setRows((prev) => prev.map((r) => (r.localKey === localKey && !r.hsn_code ? { ...r, hsn_code: profile.hsn_code } : r)));
        }
      })
      .catch(() => undefined);
    setAddItemId("");
  };

  const relevantParties = parties.filter((p) => (isPurchase ? p.party_type === "VENDOR" : p.party_type === "CUSTOMER"));

  return (
    <>
      <FeatureModal title={`Edit Bill · ${detail?.invoice.invoice_number || ""}`} onClose={() => { if (!saving) onClose(); }}>
        {loading && <p className="text-xs text-neutral-500">Loading invoice details...</p>}
        {!loading && detail && (
          <form onSubmit={handleSave} className="space-y-3 text-xs">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="block font-semibold">
                {isPurchase ? "Supplier" : "Customer"}
                <select
                  className={field}
                  disabled={hasSettlements}
                  value={partyId}
                  onChange={(e) => {
                    const id = e.target.value;
                    setPartyId(id);
                    const found = parties.find((p) => p.id === id);
                    if (found) {
                      setPartyName(found.name);
                      const gstin = (found.tax_number || "").trim().toUpperCase();
                      setCustomerGstin(gstin);
                      const nextState = /^\d{2}/.test(gstin) ? gstin.slice(0, 2) : undefined;
                      const shopState = (detail.gst_info?.supplier_gstin || settings.tax_id || "").trim().slice(0, 2);
                      setPosStateCode(nextState);
                      setPosStateName(undefined);
                      if (nextState && shopState) setIsInterstate(nextState !== shopState);
                    } else {
                      setCustomerGstin("");
                      setPosStateCode(undefined);
                      setPosStateName(undefined);
                      setIsInterstate(false);
                    }
                  }}
                >
                  <option value="">Walk-in / Manual</option>
                  {relevantParties.map((p) => (
                    <option key={p.id} value={p.id}>{p.name}</option>
                  ))}
                </select>
                {hasSettlements && <span className="text-[10px] font-normal text-neutral-500">Party locked while settlements exist.</span>}
              </label>

              <label className="block font-semibold">
                Printed {isPurchase ? "Supplier" : "Customer"} Name
                <input className={field} required value={partyName} onChange={(e) => setPartyName(e.target.value)} maxLength={200} />
              </label>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <DateField label="Due Date" value={dueDate} onChange={setDueDate} />
              {isPurchase && (
                <label className="block font-semibold">
                  Supplier Bill No.
                  <input className={field} value={supplierBillNo} onChange={(e) => setSupplierBillNo(e.target.value)} />
                </label>
              )}
              <label className="block font-semibold">
                Bill Discount (₹)
                <input
                  type="number"
                  min="0"
                  max={computed.subtotal}
                  step="0.01"
                  className={field}
                  value={discountAmount}
                  onChange={(e) => {
                    setDiscountPercent(0);
                    setDiscountAmount(Math.min(Math.max(0, Number(e.target.value) || 0), computed.subtotal));
                  }}
                />
              </label>
            </div>

            <div className="flex gap-2 items-end border-t border-neutral-100 pt-3">
              <label className="flex-1 font-semibold">
                Add Item
                <select className={field} value={addItemId} onChange={(e) => setAddItemId(e.target.value)}>
                  <option value="">Select product to add...</option>
                  {itemsCatalog.map((i) => (
                    <option key={i.id} value={i.id}>
                      {i.name} ({inr(isPurchase ? i.purchase_price : i.sale_price)})
                    </option>
                  ))}
                </select>
              </label>
              <button type="button" onClick={handleAddItem} disabled={!addItemId} className="h-9 px-3 rounded-lg bg-blue-50 text-blue-700 font-semibold inline-flex items-center gap-1 disabled:opacity-40 cursor-pointer">
                <Plus className="w-3.5 h-3.5" /> Add
              </button>
            </div>

            <div className="max-h-56 overflow-auto rounded-xl border border-neutral-200 divide-y divide-neutral-100">
              {rows.map((row, idx) => (
                <div key={row.localKey} className="p-2.5 grid grid-cols-12 gap-2 items-end">
                  <div className="col-span-12 sm:col-span-4 font-semibold truncate">{row.item_name}</div>
                  <label className="col-span-4 sm:col-span-2 block">
                    <span className="block">Qty</span>
                    <QuantityInput
                      name={row.item_name}
                      quantity={row.quantity}
                      onQuantityChange={(q) => setRows((prev) => prev.map((r, i) => (i === idx ? { ...r, quantity: q } : r)))}
                    />
                  </label>
                  <label className="col-span-4 sm:col-span-2">
                    {isPurchase ? "Base Cost" : "Rate"}
                    <input
                      type="number"
                      min="0"
                      step="0.01"
                      className={field}
                      value={row.unit_price}
                      onChange={(e) => {
                        const p = Math.max(0, Number(e.target.value) || 0);
                        setRows((prev) => prev.map((r, i) => (i === idx ? { ...r, unit_price: p } : r)));
                      }}
                    />
                  </label>
                  <div className="col-span-3 sm:col-span-2">
                    <RateField
                      value={row.tax_rate}
                      onChange={(tax) => setRows((prev) => prev.map((r, i) => (i === idx ? { ...r, tax_rate: tax } : r)))}
                    />
                  </div>
                  <div className="col-span-1 sm:col-span-2 flex items-center justify-end gap-1 pb-1">
                    <span className="font-mono font-bold text-[11px]">{inr(computed.perLine[idx]?.total ?? 0)}</span>
                    <button
                      type="button"
                      disabled={rows.length <= 1}
                      onClick={() => setRows((prev) => prev.filter((_, i) => i !== idx))}
                      className="p-1 text-red-600 hover:bg-red-50 rounded disabled:opacity-30 cursor-pointer"
                      aria-label="Remove item"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>
              ))}
            </div>

            <label className="block font-semibold">
              Notes
              <textarea className={field} rows={2} value={notes} onChange={(e) => setNotes(e.target.value)} maxLength={2000} />
            </label>

            <div className="rounded-xl bg-neutral-50 px-3 py-2 flex justify-between items-center font-mono">
              <span className="font-sans">Updated Total</span>
              <strong className="text-sm text-black">{inr(computed.total)}</strong>
            </div>

            {error && <p role="alert" className="text-red-700">{error}</p>}

            <div className="flex justify-end gap-2 pt-1">
              <button type="button" disabled={saving} onClick={onClose} className="rounded-xl border border-neutral-200 px-4 py-2 text-xs font-semibold cursor-pointer">
                Cancel
              </button>
              <button type="submit" disabled={saving || rows.length === 0 || !partyName.trim()} className={primary}>
                {saving ? "Saving..." : "Save Full Edit"}
              </button>
            </div>
          </form>
        )}
      </FeatureModal>

      {preview && pendingPayload && (
        <PriceChangeDialog
          preview={preview}
          items={itemsCatalog}
          busy={saving}
          onCancel={() => {
            setPreview(null);
            setPendingPayload(null);
          }}
          onConfirm={() => {
            void executeCommit({
              ...pendingPayload,
              expected_inventory: preview.changes.map((c) => ({
                item_id: c.item_id,
                stock_before: c.stock_before,
                cost_before_paise: c.cost_before_paise,
                sale_before_paise: c.sale_before_paise,
              })),
            });
          }}
        />
      )}
    </>
  );
};
