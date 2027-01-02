import { formatAmount } from "../../context/CurrencyContext";
import React, { useState, useEffect, useRef } from "react";
import {
  Printer,
  Calendar,
  RefreshCw,
  FileSpreadsheet,
  FileText,
  TrendingDown,
  TrendingUp,
  Scale,
} from "lucide-react";
import type { Gstr3bReportData, RcmPurchaseRow } from "./gstTypes";
import { gstApi } from "./gstApi";
import { generateGstr3bCsv, generateGstr3bPortalJson } from "./gstUtils";
import { buildGstr3bPdf } from "./gstPdfReports";
import { printPdfDocument } from "../../utils/printPdf";
import { formatLocalDate } from "../../utils/dateUtils";
import { useAppleDialog } from "../../components/common/AppleDialog";

export const GSTR3BReportView: React.FC<{ isActive?: boolean }> = ({ isActive = true }) => {
  const today = new Date();
  const firstDayOfMonth = formatLocalDate(new Date(today.getFullYear(), today.getMonth(), 1));
  const lastDayOfMonth = formatLocalDate(new Date(today.getFullYear(), today.getMonth() + 1, 0));

  const [startDate, setStartDate] = useState(firstDayOfMonth);
  const [endDate, setEndDate] = useState(lastDayOfMonth);
  const [reportData, setReportData] = useState<Gstr3bReportData | null>(null);
  const [rcmRows, setRcmRows] = useState<RcmPurchaseRow[]>([]);
  const [loading, setLoading] = useState(false);
  const reqIdRef = useRef(0);

  const { alert, toast } = useAppleDialog();

  const loadReport = async () => {
    const reqId = ++reqIdRef.current;
    setReportData(null);
    try {
      setLoading(true);
      const [data, rcmResult] = await Promise.all([
        gstApi.getGstr3bReport(startDate, endDate),
        gstApi.listRcmPurchases(startDate, endDate).then(
          (rows) => ({ rows, error: null as string | null }),
          (err) => ({ rows: [] as RcmPurchaseRow[], error: String(err) })
        ),
      ]);
      if (reqId === reqIdRef.current) {
        setReportData(data);
        setRcmRows(rcmResult.rows);
        if (rcmResult.error) {
          toast({ message: `Could not load RCM purchases: ${rcmResult.error}`, type: "error" });
        }
      }
    } catch (err) {
      if (reqId === reqIdRef.current) alert({
        title: "Report Error",
        message: String(err),
        type: "error",
      });
    } finally {
      if (reqId === reqIdRef.current) setLoading(false);
    }
  };

  const handleToggleRcmPaid = async (row: RcmPurchaseRow) => {
    try {
      await gstApi.markRcmTaxPaid(row.invoice_id, !row.rcm_tax_paid);
      toast({
        message: !row.rcm_tax_paid
          ? `Marked RCM tax paid in cash for ${row.invoice_number}. ITC now eligible in Table 4(A)(3).`
          : `Reverted RCM paid status for ${row.invoice_number}.`,
        type: "success",
      });
      await loadReport();
    } catch (err) {
      alert({ title: "RCM Update Failed", message: String(err), type: "error" });
    }
  };

  const handleDownloadJson = () => {
    if (!reportData) return;
    const s = startDate.slice(0, 10);
    const e = endDate.slice(0, 10);
    if (reportData.start_date.slice(0, 10) !== s || reportData.end_date.slice(0, 10) !== e) {
      alert({
        title: "Refresh Report First",
        message: "The date range changed. Click Load / Generate before exporting GSTR-3B JSON.",
        type: "warning",
      });
      return;
    }
    const [sy, sm, sd] = s.split("-").map(Number);
    const [ey, em, ed] = e.split("-").map(Number);
    const lastDay = sy && sm ? new Date(sy, sm, 0).getDate() : 0;
    if (sy !== ey || sm !== em || sd !== 1 || ed !== lastDay) {
      alert({
        title: "Select a Full Single Month",
        message: "GSTN portal JSON for GSTR-3B requires exactly one full calendar month (e.g., 1st to last day of the month).",
        type: "warning",
      });
      return;
    }
    try {
      const jsonStr = generateGstr3bPortalJson(reportData);
      const blob = new Blob([jsonStr], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `GSTR3B_${reportData.gstin}_${reportData.fp}.json`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      toast({ message: "GSTR-3B JSON exported for review.", type: "success" });
    } catch (err) {
      alert({ title: "Export Error", message: String(err), type: "error" });
    }
  };

  useEffect(() => {
    if (isActive) void loadReport();
    else { ++reqIdRef.current; setReportData(null); setLoading(false); }
    return () => { ++reqIdRef.current; };
  }, [startDate, endDate, isActive]);

  const handleDownloadCsv = () => {
    if (!reportData) return;
    try {
      const csvStr = generateGstr3bCsv(reportData);
      const blob = new Blob([csvStr], { type: "text/csv;charset=utf-8;" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `GSTR3B_Return_${reportData.gstin}_${startDate}_to_${endDate}.csv`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);

      toast({
        message: "GSTR-3B Return CSV downloaded",
        type: "success",
      });
    } catch (e) {
      alert({
        title: "Export Error",
        message: "Failed to generate CSV: " + String(e),
        type: "error",
      });
    }
  };

  const handleSavePdf = () => {
    if (!reportData) return;
    try {
      const pdf = buildGstr3bPdf(reportData);
      pdf.save(`GSTR3B_Return_${reportData.gstin || "REPORT"}_${startDate}_to_${endDate}.pdf`);
      toast({
        message: "GSTR-3B Statutory Return PDF saved",
        type: "success",
      });
    } catch (e) {
      alert({
        title: "PDF Export Error",
        message: "Failed to generate PDF: " + String(e),
        type: "error",
      });
    }
  };

  const handlePrintReturn = async () => {
    if (!reportData) return;
    try {
      const pdf = buildGstr3bPdf(reportData);
      const ok = await printPdfDocument(pdf);
      if (!ok) {
        alert({
          title: "Print Error",
          message: "Unable to open PDF print spooler. Please use Save PDF instead.",
          type: "error",
        });
      }
    } catch (e) {
      alert({
        title: "Print Error",
        message: "Failed to prepare GSTR-3B print return: " + String(e),
        type: "error",
      });
    }
  };

  return (
    <div className="space-y-6">
      {/* Top Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-2xl font-bold tracking-tight text-[#1D1D1F]">
              GSTR-3B Monthly Self-Declaration Return
            </h1>
            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-black/5 text-black uppercase tracking-wide">
              Rule 61(5) CGST Act
            </span>
          </div>
          <p className="text-xs text-[#86868B] mt-0.5">
            Summary Return of Outward Supplies, Input Tax Credit (ITC) & Net Cash Tax Payable
          </p>
        </div>

        {/* Date Selector & Actions */}
        <div className="flex items-center gap-2 flex-wrap">
          <div className="flex items-center gap-1.5 bg-white border border-black/[0.08] rounded-xl px-2.5 py-1 text-xs">
            <Calendar className="w-3.5 h-3.5 text-neutral-400" />
            <input
              type="date"
              value={startDate}
              onChange={(e) => setStartDate(e.target.value)}
              className="font-mono text-neutral-700 focus:outline-hidden"
            />
            <span className="text-neutral-400">to</span>
            <input
              type="date"
              value={endDate}
              onChange={(e) => setEndDate(e.target.value)}
              className="font-mono text-neutral-700 focus:outline-hidden"
            />
          </div>

          <button
            onClick={loadReport}
            disabled={loading}
            className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-xs transition cursor-pointer disabled:opacity-50"
            title="Refresh Return Data"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>

          <button
            onClick={handleDownloadJson}
            disabled={!reportData || loading}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-semibold shadow-xs transition apple-press cursor-pointer disabled:opacity-50"
          >
            <FileText className="w-3.5 h-3.5" />
            <span>Export JSON</span>
          </button>

          <button
            onClick={handleDownloadCsv}
            disabled={!reportData || loading}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-xs transition apple-press cursor-pointer disabled:opacity-50"
          >
            <FileSpreadsheet className="w-3.5 h-3.5 text-[#34C759]" />
            <span>Export CSV</span>
          </button>

          <button
            onClick={handleSavePdf}
            disabled={!reportData || loading}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-xs transition apple-press cursor-pointer disabled:opacity-50"
          >
            <FileText className="w-3.5 h-3.5 text-[#FF3B30]" />
            <span>Save PDF</span>
          </button>

          <button
            onClick={handlePrintReturn}
            disabled={!reportData || loading}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-xs transition apple-press cursor-pointer disabled:opacity-50"
          >
            <Printer className="w-3.5 h-3.5" />
            <span>Print Return</span>
          </button>
        </div>
      </div>

      {/* Tax Settlement Summary Cards */}
      {reportData && (
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-4">
          <div className="p-4 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="flex items-center justify-between text-neutral-500 mb-1">
              <span className="text-xs font-medium">1. Gross Outward Tax Liability</span>
              <TrendingUp className="w-4 h-4 text-[#FF3B30]" />
            </div>
            <div className="text-2xl font-bold font-mono text-[#FF3B30]">
              ₹{formatAmount(reportData.total_tax_payable)}
            </div>
            <div className="text-[10px] text-neutral-400 mt-1 font-mono">
              Outward: ₹{formatAmount(reportData.table31.outward_igst + reportData.table31.outward_cgst + reportData.table31.outward_sgst + reportData.table31.outward_cess + (reportData.table31.zero_rated_igst || 0) + (reportData.table31.zero_rated_cess || 0))} · RCM: ₹{formatAmount((reportData.table31.reverse_charge_igst || 0) + (reportData.table31.reverse_charge_cgst || 0) + (reportData.table31.reverse_charge_sgst || 0) + (reportData.table31.reverse_charge_cess || 0))}
            </div>
          </div>

          <div className="p-4 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="flex items-center justify-between text-neutral-500 mb-1">
              <span className="text-xs font-medium">2. Eligible Input Tax Credit (ITC)</span>
              <TrendingDown className="w-4 h-4 text-[#34C759]" />
            </div>
            <div className="text-2xl font-bold font-mono text-[#34C759]">
              ₹{formatAmount(reportData.total_itc_available)}
            </div>
            <div className="text-[10px] text-neutral-400 mt-1 font-mono">
              From inward purchase vouchers eligible for set-off
            </div>
          </div>

          <div className="p-4 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="flex items-center justify-between text-neutral-500 mb-1">
              <span className="text-xs font-medium">3. Net Tax Payable in Cash</span>
              <Scale className="w-4 h-4 text-black" />
            </div>
            <div className="text-2xl font-bold font-mono text-black">
              ₹{formatAmount(reportData.net_cash_payable)}
            </div>
            <div className="text-[10px] text-neutral-400 mt-1">
              Amount to deposit in Electronic Cash Ledger via Challan
            </div>
          </div>
        </div>
      )}

      {/* Main Return Tables */}
      <div className="space-y-6">
        {/* Table 3.1: Outward Supplies */}
        <div className="bg-white rounded-2xl border border-black/[0.06] shadow-xs overflow-hidden">
          <div className="px-5 py-3.5 bg-neutral-50 border-b border-black/[0.06] flex items-center justify-between">
            <div className="font-bold text-xs text-black uppercase tracking-wide">
              3.1 Details of Outward Supplies & Inward Liable to Reverse Charge
            </div>
            <span className="text-[10px] font-mono text-neutral-400">Values in ₹ INR</span>
          </div>

          <div className="overflow-x-auto">
            <table className="w-full text-xs">
              <thead className="bg-[#FAFAFA] border-b border-black/[0.06] text-neutral-600 font-semibold text-[10px]">
                <tr>
                  <th className="py-2.5 px-4 text-left">Nature of Supplies</th>
                  <th className="py-2.5 px-3 text-right">Total Taxable Value</th>
                  <th className="py-2.5 px-3 text-right">Integrated Tax (IGST)</th>
                  <th className="py-2.5 px-3 text-right">Central Tax (CGST)</th>
                  <th className="py-2.5 px-3 text-right">State/UT Tax (SGST)</th>
                  <th className="py-2.5 px-4 text-right">Cess</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-black/[0.04] font-mono">
                {reportData && (
                  <>
                    <tr className="hover:bg-neutral-50">
                      <td className="py-3 px-4 font-sans font-medium text-black">
                        (a) Outward taxable supplies (other than zero rated, nil rated & exempted)
                      </td>
                      <td className="py-3 px-3 text-right font-bold text-black">
                        ₹{formatAmount(reportData.table31.outward_taxable_value)}
                      </td>
                      <td className="py-3 px-3 text-right text-[#FF9500]">
                        ₹{formatAmount(reportData.table31.outward_igst)}
                      </td>
                      <td className="py-3 px-3 text-right text-[#34C759]">
                        ₹{formatAmount(reportData.table31.outward_cgst)}
                      </td>
                      <td className="py-3 px-3 text-right text-[#34C759]">
                        ₹{formatAmount(reportData.table31.outward_sgst)}
                      </td>
                      <td className="py-3 px-4 text-right">
                        ₹{formatAmount(reportData.table31.outward_cess)}
                      </td>
                    </tr>
                    <tr className="hover:bg-neutral-50 text-neutral-600">
                      <td className="py-2 px-4 font-sans">(b) Outward taxable supplies (zero rated exports / SEZ)</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.zero_rated_taxable)}</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.zero_rated_igst || 0)}</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-4 text-right">₹{formatAmount(reportData.table31.zero_rated_cess || 0)}</td>
                    </tr>
                    <tr className="hover:bg-neutral-50 text-neutral-600">
                      <td className="py-2 px-4 font-sans">(c) Other outward supplies (nil rated, exempted)</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.nil_exempt_taxable)}</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-4 text-right">-</td>
                    </tr>
                    <tr className="hover:bg-neutral-50 text-neutral-600">
                      <td className="py-2 px-4 font-sans">(d) Inward supplies liable to reverse charge (RCM)</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.reverse_charge_taxable)}</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.reverse_charge_igst || 0)}</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.reverse_charge_cgst || 0)}</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.reverse_charge_sgst || 0)}</td>
                      <td className="py-2 px-4 text-right">₹{formatAmount(reportData.table31.reverse_charge_cess || 0)}</td>
                    </tr>
                    <tr className="hover:bg-neutral-50 text-neutral-600">
                      <td className="py-2 px-4 font-sans">(e) Non-GST outward supplies</td>
                      <td className="py-2 px-3 text-right">₹{formatAmount(reportData.table31.non_gst_taxable || 0)}</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-3 text-right">-</td>
                      <td className="py-2 px-4 text-right">-</td>
                    </tr>
                  </>
                )}
              </tbody>
            </table>
          </div>
        </div>

        {/* Table 4: Eligible ITC */}
        <div className="bg-white rounded-2xl border border-black/[0.06] shadow-xs overflow-hidden">
          <div className="px-5 py-3.5 bg-neutral-50 border-b border-black/[0.06] flex items-center justify-between">
            <div className="font-bold text-xs text-black uppercase tracking-wide">
              4. Eligible Input Tax Credit (ITC Available)
            </div>
            <span className="text-[10px] font-mono text-neutral-400">Values in ₹ INR</span>
          </div>

          <div className="overflow-x-auto">
            <table className="w-full text-xs">
              <thead className="bg-[#FAFAFA] border-b border-black/[0.06] text-neutral-600 font-semibold text-[10px]">
                <tr>
                  <th className="py-2.5 px-4 text-left">Details of Inward Supplies / ITC</th>
                  <th className="py-2.5 px-3 text-right">Integrated Tax (IGST)</th>
                  <th className="py-2.5 px-3 text-right">Central Tax (CGST)</th>
                  <th className="py-2.5 px-3 text-right">State/UT Tax (SGST)</th>
                  <th className="py-2.5 px-4 text-right">Cess</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-black/[0.04] font-mono">
                {reportData && (
                  <>
                    <tr className="hover:bg-neutral-50">
                      <td className="py-3 px-4 font-sans font-medium text-black">
                        (A)(3) Inward Supplies Liable to Reverse Charge (RCM)
                      </td>
                      <td className="py-3 px-3 text-right font-bold text-[#FF9500]">
                        ₹{formatAmount(reportData.table4_itc.rcm_itc_igst || 0)}
                      </td>
                      <td className="py-3 px-3 text-right font-bold text-[#34C759]">
                        ₹{formatAmount(reportData.table4_itc.rcm_itc_cgst || 0)}
                      </td>
                      <td className="py-3 px-3 text-right font-bold text-[#34C759]">
                        ₹{formatAmount(reportData.table4_itc.rcm_itc_sgst || 0)}
                      </td>
                      <td className="py-3 px-4 text-right">
                        ₹{formatAmount(reportData.table4_itc.rcm_itc_cess || 0)}
                      </td>
                    </tr>
                    <tr className="hover:bg-neutral-50">
                      <td className="py-3 px-4 font-sans font-medium text-black">
                        (A)(5) All other ITC (Gross Inward B2B Purchase Bills)
                      </td>
                      <td className="py-3 px-3 text-right font-bold text-[#FF9500]">
                        ₹{formatAmount(Math.max(0, (reportData.table4_itc.gross_itc_igst ?? reportData.table4_itc.itc_igst) - (reportData.table4_itc.rcm_itc_igst || 0)))}
                      </td>
                      <td className="py-3 px-3 text-right font-bold text-[#34C759]">
                        ₹{formatAmount(Math.max(0, (reportData.table4_itc.gross_itc_cgst ?? reportData.table4_itc.itc_cgst) - (reportData.table4_itc.rcm_itc_cgst || 0)))}
                      </td>
                      <td className="py-3 px-3 text-right font-bold text-[#34C759]">
                        ₹{formatAmount(Math.max(0, (reportData.table4_itc.gross_itc_sgst ?? reportData.table4_itc.itc_sgst) - (reportData.table4_itc.rcm_itc_sgst || 0)))}
                      </td>
                      <td className="py-3 px-4 text-right">
                        ₹{formatAmount(Math.max(0, (reportData.table4_itc.gross_itc_cess ?? reportData.table4_itc.itc_cess) - (reportData.table4_itc.rcm_itc_cess || 0)))}
                      </td>
                    </tr>
                    <tr className="hover:bg-neutral-50 text-neutral-600">
                      <td className="py-2.5 px-4 font-sans">
                        (B) ITC Reversed (Purchase Returns / Debit Notes)
                      </td>
                      <td className="py-2.5 px-3 text-right font-semibold text-amber-600">
                        ₹{formatAmount(reportData.table4_itc.dn_reversal_igst ?? reportData.table4_itc.itc_reversal_igst ?? 0)}
                      </td>
                      <td className="py-2.5 px-3 text-right font-semibold text-amber-600">
                        ₹{formatAmount(reportData.table4_itc.dn_reversal_cgst ?? reportData.table4_itc.itc_reversal_cgst ?? 0)}
                      </td>
                      <td className="py-2.5 px-3 text-right font-semibold text-amber-600">
                        ₹{formatAmount(reportData.table4_itc.dn_reversal_sgst ?? reportData.table4_itc.itc_reversal_sgst ?? 0)}
                      </td>
                      <td className="py-2.5 px-4 text-right font-semibold text-amber-600">
                        ₹{formatAmount(reportData.table4_itc.dn_reversal_cess ?? reportData.table4_itc.itc_reversal_cess ?? 0)}
                      </td>
                    </tr>
                    <tr className="hover:bg-neutral-50 bg-emerald-50/40 font-bold text-black">
                      <td className="py-2.5 px-4 font-sans">
                        (C) Net ITC Available [4(A) − 4(B)]
                      </td>
                      <td className="py-2.5 px-3 text-right">₹{formatAmount(reportData.table4_itc.itc_igst)}</td>
                      <td className="py-2.5 px-3 text-right">₹{formatAmount(reportData.table4_itc.itc_cgst)}</td>
                      <td className="py-2.5 px-3 text-right">₹{formatAmount(reportData.table4_itc.itc_sgst)}</td>
                      <td className="py-2.5 px-4 text-right">₹{formatAmount(reportData.table4_itc.itc_cess)}</td>
                    </tr>
                    <tr className="hover:bg-neutral-50 text-neutral-600">
                      <td className="py-2.5 px-4 font-sans">
                        (D) Ineligible ITC (Unregistered / Composition Vendors / Blocked Credits)
                      </td>
                      <td className="py-2.5 px-3 text-right font-semibold text-rose-600">
                        ₹{formatAmount(reportData.table4_itc.ineligible_igst ?? reportData.table4_itc.itc_ineligible)}
                      </td>
                      <td className="py-2.5 px-3 text-right font-semibold text-rose-600">
                        ₹{formatAmount(reportData.table4_itc.ineligible_cgst ?? 0)}
                      </td>
                      <td className="py-2.5 px-3 text-right font-semibold text-rose-600">
                        ₹{formatAmount(reportData.table4_itc.ineligible_sgst ?? 0)}
                      </td>
                      <td className="py-2.5 px-4 text-right font-semibold text-rose-600">
                        ₹{formatAmount(reportData.table4_itc.ineligible_cess ?? 0)}
                      </td>
                    </tr>
                  </>
                )}
              </tbody>
            </table>
          </div>
        </div>

        {/* Table 3.2: Inter-state Unregistered Supplies */}
        {reportData && (reportData.table32?.length || 0) > 0 && (
          <div className="bg-white rounded-2xl border border-black/[0.06] shadow-xs overflow-hidden">
            <div className="px-5 py-3.5 bg-neutral-50 border-b border-black/[0.06] flex items-center justify-between">
              <div className="font-bold text-xs text-black uppercase tracking-wide">
                3.2 Inter-State Supplies Made to Unregistered Persons
              </div>
              <span className="text-[10px] font-mono text-neutral-400">By Place of Supply</span>
            </div>
            <table className="w-full text-xs">
              <thead className="bg-[#FAFAFA] border-b border-black/[0.06] text-neutral-600 font-semibold text-[10px]">
                <tr>
                  <th className="py-2.5 px-4 text-left">Place of Supply</th>
                  <th className="py-2.5 px-3 text-right">Total Taxable Value</th>
                  <th className="py-2.5 px-4 text-right">Amount of Integrated Tax (IGST)</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-black/[0.04] font-mono">
                {(reportData.table32 || []).map((row, idx) => (
                  <tr key={idx} className="hover:bg-neutral-50">
                    <td className="py-2.5 px-4 font-sans font-medium text-black">{row.place_of_supply}</td>
                    <td className="py-2.5 px-3 text-right">₹{formatAmount(row.taxable_value)}</td>
                    <td className="py-2.5 px-4 text-right text-[#FF9500]">₹{formatAmount(row.igst_amount)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {/* RCM Cash-Challan Paid Manager */}
        {rcmRows.length > 0 && (
          <div className="bg-white rounded-2xl border border-black/[0.06] shadow-xs overflow-hidden">
            <div className="px-5 py-3.5 bg-neutral-50 border-b border-black/[0.06] flex items-center justify-between">
              <div className="font-bold text-xs text-black uppercase tracking-wide">
                RCM Cash Payment Tracker (Unlocks Table 4(A)(3) ITC)
              </div>
              <span className="text-[10px] font-mono text-neutral-400">{rcmRows.length} RCM Bill(s)</span>
            </div>
            <table className="w-full text-xs">
              <thead className="bg-[#FAFAFA] border-b border-black/[0.06] text-neutral-600 font-semibold text-[10px]">
                <tr>
                  <th className="py-2 px-4 text-left">Bill #</th>
                  <th className="py-2 px-3 text-left">Supplier</th>
                  <th className="py-2 px-3 text-right">Taxable</th>
                  <th className="py-2 px-3 text-right">RCM Tax</th>
                  <th className="py-2 px-4 text-right">Cash Challan</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-black/[0.04] font-mono">
                {rcmRows.map((row) => (
                  <tr key={row.invoice_id} className="hover:bg-neutral-50">
                    <td className="py-2.5 px-4 font-bold text-black">{row.invoice_number}</td>
                    <td className="py-2.5 px-3 font-sans text-black">{row.party_name}</td>
                    <td className="py-2.5 px-3 text-right">₹{formatAmount(row.taxable_value)}</td>
                    <td className="py-2.5 px-3 text-right">₹{formatAmount(row.tax_amount)}</td>
                    <td className="py-2.5 px-4 text-right">
                      <button
                        type="button"
                        onClick={() => void handleToggleRcmPaid(row)}
                        className={`px-2.5 py-1 rounded-full text-[10px] font-sans font-bold cursor-pointer border transition ${
                          row.rcm_tax_paid
                            ? "bg-emerald-50 text-emerald-700 border-emerald-200 hover:bg-emerald-100"
                            : "bg-amber-50 text-amber-800 border-amber-200 hover:bg-amber-100"
                        }`}
                      >
                        {row.rcm_tax_paid ? "✓ Paid (ITC Unlocked)" : "Mark Paid in Cash"}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        {/* Table 6.1: Payment of Tax */}
        <div className="bg-white rounded-2xl border border-black/[0.06] shadow-xs overflow-hidden">
          <div className="px-5 py-3.5 bg-neutral-50 border-b border-black/[0.06] flex items-center justify-between">
            <div className="font-bold text-xs text-black uppercase tracking-wide">
              6.1 Payment of Tax (Net Liability Computation)
            </div>
            <span className="text-[10px] font-mono text-neutral-400">Values in ₹ INR</span>
          </div>

          <div className="overflow-x-auto">
            <table className="w-full text-xs">
              <thead className="bg-[#FAFAFA] border-b border-black/[0.06] text-neutral-600 font-semibold text-[10px]">
                <tr>
                  <th className="py-2.5 px-4 text-left">Description</th>
                  <th className="py-2.5 px-3 text-right">Total Tax Payable (3.1)</th>
                  <th className="py-2.5 px-3 text-right">ITC Utilized (4)</th>
                  <th className="py-2.5 px-4 text-right font-bold text-black">Tax Payable in Cash</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-black/[0.04] font-mono">
                {reportData && (
                  <>
                    <tr className="hover:bg-neutral-50">
                      <td className="py-2.5 px-4 font-sans font-medium text-black">Integrated Tax (IGST)</td>
                      <td className="py-2.5 px-3 text-right">₹{formatAmount(reportData.table31.outward_igst + (reportData.table31.zero_rated_igst || 0) + Math.max(0, reportData.table31.reverse_charge_igst || 0) + (reportData.table4_itc.itc_reversal_igst || 0))}</td>
                      <td className="py-2.5 px-3 text-right text-[#34C759]">₹{formatAmount(reportData.itc_utilized_igst)}</td>
                      <td className="py-2.5 px-4 text-right font-bold text-black">₹{formatAmount(reportData.net_igst_payable)}</td>
                    </tr>
                    <tr className="hover:bg-neutral-50">
                      <td className="py-2.5 px-4 font-sans font-medium text-black">Central Tax (CGST)</td>
                      <td className="py-2.5 px-3 text-right">₹{formatAmount(reportData.table31.outward_cgst + Math.max(0, reportData.table31.reverse_charge_cgst || 0) + (reportData.table4_itc.itc_reversal_cgst || 0))}</td>
                      <td className="py-2.5 px-3 text-right text-[#34C759]">₹{formatAmount(reportData.itc_utilized_cgst)}</td>
                      <td className="py-2.5 px-4 text-right font-bold text-black">₹{formatAmount(reportData.net_cgst_payable)}</td>
                    </tr>
                    <tr className="hover:bg-neutral-50">
                      <td className="py-2.5 px-4 font-sans font-medium text-black">State/UT Tax (SGST)</td>
                      <td className="py-2.5 px-3 text-right">₹{formatAmount(reportData.table31.outward_sgst + Math.max(0, reportData.table31.reverse_charge_sgst || 0) + (reportData.table4_itc.itc_reversal_sgst || 0))}</td>
                      <td className="py-2.5 px-3 text-right text-[#34C759]">₹{formatAmount(reportData.itc_utilized_sgst)}</td>
                      <td className="py-2.5 px-4 text-right font-bold text-black">₹{formatAmount(reportData.net_sgst_payable)}</td>
                    </tr>
                    <tr className="hover:bg-neutral-50">
                      <td className="py-2.5 px-4 font-sans font-medium text-black">Cess</td>
                      <td className="py-2.5 px-3 text-right">₹{formatAmount(reportData.table31.outward_cess + (reportData.table31.zero_rated_cess || 0) + Math.max(0, reportData.table31.reverse_charge_cess || 0) + (reportData.table4_itc.itc_reversal_cess || 0))}</td>
                      <td className="py-2.5 px-3 text-right text-[#34C759]">₹{formatAmount(reportData.itc_utilized_cess)}</td>
                      <td className="py-2.5 px-4 text-right font-bold text-black">₹{formatAmount(reportData.net_cess_payable)}</td>
                    </tr>
                    <tr className="bg-neutral-50 font-bold border-t-2 border-black">
                      <td className="py-3 px-4 font-sans text-black">TOTAL NET PAYABLE IN CASH</td>
                      <td className="py-3 px-3 text-right">₹{formatAmount(reportData.total_tax_payable)}</td>
                      <td className="py-3 px-3 text-right text-[#34C759]">₹{formatAmount(reportData.total_itc_utilized)}</td>
                      <td className="py-3 px-4 text-right text-base text-black">₹{formatAmount(reportData.net_cash_payable)}</td>
                    </tr>
                  </>
                )}
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </div>
  );
};
