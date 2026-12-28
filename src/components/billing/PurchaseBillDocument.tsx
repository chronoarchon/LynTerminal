import React from "react";
import type { Invoice, InvoiceItem, Settings } from "../../types";
import type { GstInvoiceRecord, GstInvoiceItemRecord } from "../../modules/india_gst/gstTypes";
import type { SupplierSchedule } from "../../types/ledger";
import { displayDate } from "../../utils/dateUtils";
import { billItemName, formatQuantity } from "../../utils/billDisplay";
import { formatAmount } from "../../context/CurrencyContext";

interface PurchaseBillDocumentProps {
  invoice: Invoice & { supplier_bill_no?: string | null; party_snapshot_json?: string | null };
  items: InvoiceItem[];
  settings: Settings;
  gstInfo?: GstInvoiceRecord;
  gstItems?: GstInvoiceItemRecord[];
  schedule?: SupplierSchedule | null;
  docFormat?: "A4" | "80mm" | "58mm";
  copyLabel?: string;
}

function parseSnapshot(snapshotJson?: string | null): { phone?: string; address?: string; tax_number?: string } {
  if (!snapshotJson) return {};
  try {
    return JSON.parse(snapshotJson) || {};
  } catch {
    return {};
  }
}

export const PurchaseBillDocument: React.FC<PurchaseBillDocumentProps> = ({
  invoice,
  items,
  settings,
  gstInfo,
  gstItems,
  schedule,
  docFormat = "A4",
  copyLabel = "INTERNAL PURCHASE VOUCHER",
}) => {
  const supplierBillNo = invoice.supplier_bill_no || invoice.reference || "";
  const paidAmount = invoice.paid_amount || 0;
  const creditPayable = Math.max(0, invoice.total_amount - paidAmount);
  const snap = parseSnapshot(invoice.party_snapshot_json);
  const totalTax = gstInfo ? gstInfo.cgst_amount + gstInfo.sgst_amount + gstInfo.igst_amount + (gstInfo.cess_amount || 0) : (invoice.tax_amount || 0);
  const netCostBeforeGst = Math.max(0, invoice.subtotal - (invoice.discount_amount || 0));
  const gstMap = new Map((gstItems || []).map((g) => [g.id, g]));

  if (docFormat === "58mm" || docFormat === "80mm") {
    return (
      <div
        className={`mx-auto max-w-full bg-white rounded-2xl shadow-lg border border-black/[0.1] text-black font-mono space-y-2.5 select-text my-2 ${
          docFormat === "58mm" ? "w-[260px] p-4 text-[11px] thermal-receipt-58" : "w-[360px] p-6 text-xs thermal-receipt"
        }`}
      >
        <div className="text-center space-y-1 pb-2 border-b border-black/20">
          <div className="font-bold text-sm uppercase">{settings.business_name || "LynTerminal Store"}</div>
          <div className="text-xs font-bold pt-1 border-t border-black/15">*** PURCHASE BILL / INWARD ***</div>
          <div className="text-[10px] text-neutral-600">{copyLabel}</div>
        </div>
        <div className="space-y-1 text-[11px] pb-2 border-b border-black/15">
          <div className="flex justify-between"><span>VOUCHER #:</span><span className="font-bold">{invoice.invoice_number}</span></div>
          {supplierBillNo && <div className="flex justify-between"><span>SUPP BILL #:</span><span className="font-bold">{supplierBillNo}</span></div>}
          <div className="flex justify-between"><span>DATE:</span><span>{displayDate(invoice.invoice_date)}</span></div>
          <div className="flex justify-between"><span>SUPPLIER:</span><span className="font-bold truncate max-w-[160px]">{invoice.party_name}</span></div>
        </div>
        <div className="space-y-1.5 border-b border-black/15 pb-2">
          {items.map((item, idx) => {
            const g = gstMap.get(item.id) || (gstItems ? gstItems[idx] : undefined);
            const displayLineTotal = g ? g.line_total : item.line_total;
            return (
            <div key={item.id || idx} className="text-[11px]">
              <div className="font-bold">{billItemName(item)}</div>
              <div className="flex justify-between text-neutral-700">
                <span>{formatQuantity(item.quantity)} {item.unit} × ₹{formatAmount(item.unit_price)} (GST {item.tax_rate}%)</span>
                <span className="font-bold">₹{formatAmount(displayLineTotal)}</span>
              </div>
            </div>
            );
          })}
        </div>
        <div className="space-y-1 text-[11px]">
          <div className="flex justify-between"><span>Cost Before GST:</span><span>₹{formatAmount(netCostBeforeGst)}</span></div>
          {(invoice.discount_amount || 0) > 0.005 && (
            <div className="flex justify-between"><span>Discount:</span><span>-₹{formatAmount(invoice.discount_amount)}</span></div>
          )}
          {gstInfo && gstInfo.cgst_amount > 0 && <div className="flex justify-between"><span>CGST:</span><span>₹{formatAmount(gstInfo.cgst_amount)}</span></div>}
          {gstInfo && gstInfo.sgst_amount > 0 && <div className="flex justify-between"><span>SGST:</span><span>₹{formatAmount(gstInfo.sgst_amount)}</span></div>}
          {gstInfo && gstInfo.igst_amount > 0 && <div className="flex justify-between"><span>IGST:</span><span>₹{formatAmount(gstInfo.igst_amount)}</span></div>}
          {gstInfo && (gstInfo.cess_amount || 0) > 0 && <div className="flex justify-between"><span>Cess:</span><span>₹{formatAmount(gstInfo.cess_amount)}</span></div>}
          {!gstInfo && totalTax > 0 && <div className="flex justify-between"><span>Input GST:</span><span>₹{formatAmount(totalTax)}</span></div>}
          {gstInfo && Math.abs(gstInfo.round_off || 0) >= 0.005 && (
            <div className="flex justify-between"><span>Round Off:</span><span>₹{formatAmount(gstInfo.round_off)}</span></div>
          )}
          {gstInfo?.is_reverse_charge && <div className="flex justify-between font-bold"><span>Reverse Charge:</span><span>Yes</span></div>}
          <div className="flex justify-between font-bold text-sm border-t border-black/20 pt-1">
            <span>TOTAL BILL:</span><span>₹{formatAmount(invoice.total_amount)}</span>
          </div>
          <div className="flex justify-between"><span>Paid to Supplier:</span><span>₹{formatAmount(paidAmount)}</span></div>
          {creditPayable > 0.005 && (
            <div className="flex justify-between font-bold text-rose-700">
              <span>Credit Payable:</span><span>₹{formatAmount(creditPayable)}</span>
            </div>
          )}
          {schedule?.next_due_date && creditPayable > 0.005 && (
            <div className="flex justify-between text-[10px]">
              <span>Next Due:</span><span>{displayDate(schedule.next_due_date)}</span>
            </div>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="w-full max-w-[760px] mx-auto bg-white rounded-2xl shadow-lg border border-black/[0.06] text-[#1D1D1F] p-6 sm:p-8 space-y-5 font-sans">
      <div className="flex justify-between items-start gap-4 border-b border-black/10 pb-5 print-avoid-break">
        <div>
          <span className="inline-block text-[10px] font-mono font-bold px-2.5 py-0.5 rounded bg-amber-50 text-amber-900 border border-amber-200 uppercase mb-2">
            {copyLabel}
          </span>
          <h1 className="text-xl sm:text-2xl font-bold tracking-tight">PURCHASE BILL / INWARD VOUCHER</h1>
          <div className="text-xs text-neutral-600 mt-1 space-y-0.5">
            <div><span className="font-semibold text-black">Internal Voucher #:</span> <span className="font-mono">{invoice.invoice_number}</span></div>
            {supplierBillNo && <div><span className="font-semibold text-black">Supplier Bill No:</span> <span className="font-mono">{supplierBillNo}</span></div>}
            <div><span className="font-semibold text-black">Purchase Date:</span> {displayDate(invoice.invoice_date)}</div>
          </div>
        </div>
        <div className="text-right text-xs">
          <div className="text-[10px] font-semibold uppercase tracking-wider text-neutral-500">Status</div>
          <div className={`mt-1 inline-block px-2.5 py-0.5 rounded-full text-xs font-bold ${creditPayable > 0.005 ? "bg-rose-50 text-rose-700" : "bg-emerald-50 text-emerald-700"}`}>
            {invoice.status}
          </div>
          {schedule?.next_due_date && creditPayable > 0.005 && (
            <div className="text-neutral-600 mt-1.5">Next Due: <strong className="text-black">{displayDate(schedule.next_due_date)}</strong></div>
          )}
        </div>
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-2 gap-4 border-b border-black/10 pb-4 text-xs print-avoid-break">
        <div className="rounded-xl bg-neutral-50 border border-black/[0.06] p-3.5">
          <div className="text-[10px] font-bold uppercase tracking-wider text-neutral-500">Supplier / From</div>
          <div className="text-sm font-bold text-black mt-1">{invoice.party_name}</div>
          {snap.address && <div className="text-neutral-600 mt-0.5">{snap.address}</div>}
          {snap.phone && <div className="text-neutral-600">Tel: {snap.phone}</div>}
          {(gstInfo?.customer_gstin || snap.tax_number) && (
            <div className="text-neutral-700 font-mono mt-0.5">GSTIN: {gstInfo?.customer_gstin || snap.tax_number}</div>
          )}
        </div>
        <div className="rounded-xl bg-neutral-50 border border-black/[0.06] p-3.5">
          <div className="text-[10px] font-bold uppercase tracking-wider text-neutral-500">Received By</div>
          <div className="text-sm font-bold text-black mt-1">{settings.business_name || "LynTerminal Store"}</div>
          {settings.address && <div className="text-neutral-600 mt-0.5">{settings.address}</div>}
          {settings.phone && <div className="text-neutral-600">Tel: {settings.phone}</div>}
          {settings.tax_id && <div className="text-neutral-700 font-mono mt-0.5">{settings.tax_name || "GST"}: {settings.tax_id}</div>}
        </div>
      </div>

      <table className="w-full text-xs border-collapse">
        <thead>
          <tr className="border-b border-black/15 text-[11px] uppercase text-neutral-500 font-semibold">
            <th className="py-2 text-left">Item</th>
            <th className="py-2 text-right">Qty</th>
            <th className="py-2 text-right">Base Rate (ex-GST)</th>
            <th className="py-2 text-right">GST %</th>
            <th className="py-2 text-right">Tax</th>
            <th className="py-2 text-right">Line Total</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-black/[0.06]">
          {items.map((item, idx) => {
            const g = gstMap.get(item.id) || (gstItems ? gstItems[idx] : undefined);
            const taxable = g ? g.taxable_amount : item.quantity * item.unit_price * (1 - (item.discount_percent || 0) / 100);
            const lineTax = g ? (g.cgst_amount + g.sgst_amount + g.igst_amount + (g.cess_amount || 0)) : Math.max(0, item.line_total - taxable);
            const displayLineTotal = g ? g.line_total : item.line_total;
            return (
              <tr key={item.id || idx} className="print-avoid-break">
                <td className="py-2.5 pr-2 font-medium">
                  {billItemName(item)}
                  {g?.hsn_code && <span className="block text-[10px] text-neutral-500 font-mono">HSN: {g.hsn_code}</span>}
                </td>
                <td className="py-2.5 text-right font-mono">{formatQuantity(item.quantity)} {item.unit}</td>
                <td className="py-2.5 text-right font-mono">₹{formatAmount(item.unit_price)}</td>
                <td className="py-2.5 text-right font-mono">{item.tax_rate}%</td>
                <td className="py-2.5 text-right font-mono">₹{formatAmount(lineTax)}</td>
                <td className="py-2.5 text-right font-mono font-bold">₹{formatAmount(displayLineTotal)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>

      <div className="flex flex-col sm:flex-row justify-between gap-4 border-t border-black/10 pt-4 print-avoid-break text-xs">
        <div className="text-neutral-600 max-w-xs space-y-1">
          <div className="font-semibold text-black">Purchase Notes</div>
          <div>{invoice.notes || "Inward stock & purchase rate recorded."}</div>
          <div>Payment Method: <strong className="text-black">{invoice.payment_method}</strong></div>
        </div>
        <div className="w-full sm:w-72 space-y-1.5 font-mono">
          <div className="flex justify-between text-neutral-600">
            <span className="font-sans">Purchase Cost Before GST</span>
            <span>₹{formatAmount(netCostBeforeGst)}</span>
          </div>
          {(invoice.discount_amount || 0) > 0.005 && (
            <div className="flex justify-between text-neutral-600">
              <span className="font-sans">Discount</span>
              <span>-₹{formatAmount(invoice.discount_amount)}</span>
            </div>
          )}
          {gstInfo && gstInfo.cgst_amount > 0 && (
            <>
              <div className="flex justify-between text-neutral-600"><span className="font-sans">CGST</span><span>₹{formatAmount(gstInfo.cgst_amount)}</span></div>
              <div className="flex justify-between text-neutral-600"><span className="font-sans">SGST</span><span>₹{formatAmount(gstInfo.sgst_amount)}</span></div>
            </>
          )}
          {gstInfo && gstInfo.igst_amount > 0 && (
            <div className="flex justify-between text-neutral-600"><span className="font-sans">IGST</span><span>₹{formatAmount(gstInfo.igst_amount)}</span></div>
          )}
          {gstInfo && (gstInfo.cess_amount || 0) > 0 && (
            <div className="flex justify-between text-neutral-600"><span className="font-sans">Cess</span><span>₹{formatAmount(gstInfo.cess_amount)}</span></div>
          )}
          {!gstInfo && totalTax > 0 && (
            <div className="flex justify-between text-neutral-600"><span className="font-sans">Input Tax</span><span>₹{formatAmount(totalTax)}</span></div>
          )}
          {gstInfo && Math.abs(gstInfo.round_off || 0) >= 0.005 && (
            <div className="flex justify-between text-neutral-600"><span className="font-sans">Round Off</span><span>₹{formatAmount(gstInfo.round_off)}</span></div>
          )}
          {gstInfo?.is_reverse_charge && (
            <div className="flex justify-between text-amber-800 font-semibold"><span className="font-sans">Reverse Charge (RCM)</span><span>Yes</span></div>
          )}
          <div className="flex justify-between py-2 text-base font-black text-black border-y border-black">
            <span className="font-sans">Total Purchase Bill</span>
            <span>₹{formatAmount(invoice.total_amount)}</span>
          </div>
          <div className="flex justify-between text-emerald-700 font-semibold">
            <span className="font-sans">Paid to Supplier</span>
            <span>₹{formatAmount(paidAmount)}</span>
          </div>
          {creditPayable > 0.005 && (
            <div className="flex justify-between text-rose-700 font-bold">
              <span className="font-sans">Credit Payable to Supplier</span>
              <span>₹{formatAmount(creditPayable)}</span>
            </div>
          )}
        </div>
      </div>

      <div className="pt-4 border-t border-black/10 flex justify-between items-end text-[11px] text-neutral-500 print-avoid-break">
        <span>Inward Voucher · Verified Local Ledger</span>
        <span className="border-t border-neutral-400 pt-1 px-4 text-black font-semibold">Authorized Receiver</span>
      </div>
    </div>
  );
};
