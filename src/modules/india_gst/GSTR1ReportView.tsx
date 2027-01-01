import { formatQuantity } from "../../utils/billDisplay";
import { formatAmount } from "../../context/CurrencyContext";
import React, { useState, useEffect, useRef } from "react";
import {
  FileText,
  Download,
  Printer,
  Calendar,
  RefreshCw,
  FileSpreadsheet,
  Building,
  Users,
  Boxes,
} from "lucide-react";
import type { Gstr1ReportData } from "./gstTypes";
import { gstApi } from "./gstApi";
import { generateGstr1PortalJson, generateGstr1Csv } from "./gstUtils";
import { buildGstr1AuditPdf } from "./gstPdfReports";
import { printPdfDocument } from "../../utils/printPdf";
import { displayDate, formatLocalDate } from "../../utils/dateUtils";
import { useAppleDialog } from "../../components/common/AppleDialog";

export const GSTR1ReportView: React.FC<{ isActive?: boolean }> = ({ isActive = true }) => {
  const today = new Date();
  const firstDayOfMonth = formatLocalDate(new Date(today.getFullYear(), today.getMonth(), 1));
  const lastDayOfMonth = formatLocalDate(new Date(today.getFullYear(), today.getMonth() + 1, 0));

  const [startDate, setStartDate] = useState(firstDayOfMonth);
  const [endDate, setEndDate] = useState(lastDayOfMonth);
  const [reportData, setReportData] = useState<Gstr1ReportData | null>(null);
  const [loading, setLoading] = useState(false);
  const reqIdRef = useRef(0);
  const [activeSubTab, setActiveSubTab] = useState<"b2b" | "b2cs" | "b2cl" | "cdnr" | "exp" | "nil" | "hsn" | "docs">("b2b");

  const isCreditNoteRow = (inv: { invoice_type?: string; invoice_value: number; taxable_value: number }) =>
    (inv.invoice_type || "").toLowerCase().includes("credit note") ||
    inv.invoice_value < 0 ||
    inv.taxable_value < 0;

  const creditNoteRows = reportData
    ? [
        ...reportData.b2b.filter(isCreditNoteRow).map((inv) => ({ ...inv, section: "CDNR (B2B)" })),
        ...reportData.b2cl.filter(isCreditNoteRow).map((inv) => ({ ...inv, section: "CDNUR (B2CL)" })),
        ...(reportData.exports || []).filter(isCreditNoteRow).map((inv) => ({ ...inv, section: "CDNUR (Export)" })),
      ]
    : [];

  const { alert, toast } = useAppleDialog();

  const loadReport = async () => {
    const reqId = ++reqIdRef.current;
    setReportData(null);
    try {
      setLoading(true);
      const data = await gstApi.getGstr1Report(startDate, endDate);
      if (reqId === reqIdRef.current) setReportData(data);
    } catch (err) {
      if (reqId === reqIdRef.current) alert({
        title: "Report Load Failed",
        message: String(err),
        type: "error",
      });
    } finally {
      if (reqId === reqIdRef.current) setLoading(false);
    }
  };

  useEffect(() => {
    if (isActive) void loadReport();
    else { ++reqIdRef.current; setReportData(null); setLoading(false); }
    return () => { ++reqIdRef.current; };
  }, [startDate, endDate, isActive]);

  const handleDownloadJson = () => {
    if (!reportData) return;
    if (startDate.slice(0, 7) !== endDate.slice(0, 7)) {
      alert({ title: "Single Month Required", message: "GST portal JSON needs one filing month. Select dates within the same month.", type: "warning" });
      return;
    }
    const [yr, mo] = startDate.slice(0, 7).split("-").map(Number);
    const lastDay = String(new Date(yr, mo, 0).getDate()).padStart(2, "0");
    const isFullMonth = startDate === `${startDate.slice(0, 7)}-01` && endDate === `${startDate.slice(0, 7)}-${lastDay}`;
    if (!isFullMonth) {
      alert({
        title: "Full Filing Month Required",
        message: `GST Portal GSTR-1 JSON requires the complete month (${startDate.slice(0, 7)}-01 to ${startDate.slice(0, 7)}-${lastDay}). Click "This Month" or "Last Month" before exporting.`,
        type: "warning",
      });
      return;
    }
    try {
      const jsonStr = generateGstr1PortalJson(reportData);
      const blob = new Blob([jsonStr], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `GSTR1_${reportData.gstin}_${reportData.fp}.json`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);

      toast({
        message: "Full-month GSTR-1 JSON downloaded. Ready for GST Portal review.",
        type: "success",
      });
    } catch (e) {
      alert({
        title: "Export Error",
        message: "Failed to generate JSON: " + String(e),
        type: "error",
      });
    }
  };

  const handleDownloadCsv = () => {
    if (!reportData) return;
    try {
      const csvStr = generateGstr1Csv(reportData);
      const blob = new Blob([csvStr], { type: "text/csv;charset=utf-8;" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `GSTR1_Audit_${reportData.gstin}_${reportData.fp}.csv`;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);

      toast({
        message: "GSTR-1 CA Audit CSV downloaded",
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
      const pdf = buildGstr1AuditPdf(reportData);
      pdf.save(`GSTR1_Audit_${reportData.gstin || "REPORT"}_${reportData.fp}.pdf`);
      toast({
        message: "GSTR-1 CA Audit PDF saved cleanly",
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

  const handlePrintReport = async () => {
    if (!reportData) return;
    try {
      const pdf = buildGstr1AuditPdf(reportData);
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
        message: "Failed to prepare GSTR-1 print report: " + String(e),
        type: "error",
      });
    }
  };

  return (
    <div className="space-y-6">
      {/* Top Header & Period Control */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-2xl font-bold tracking-tight text-[#1D1D1F]">
              GSTR-1 Audit & Filing Return
            </h1>
            <span className="text-[10px] font-bold px-2 py-0.5 rounded-full bg-[#34C759]/10 text-[#34C759] uppercase tracking-wide">
              Official GST Portal Schema
            </span>
          </div>
          <p className="text-xs text-[#86868B] mt-0.5">
            Return for Outward Supplies of Goods & Services under Section 37 of the CGST Act
          </p>
        </div>

        {/* Date Selector & Export Actions */}
        <div className="flex items-center gap-2 flex-wrap">
          <button
            type="button"
            onClick={() => {
              const now = new Date();
              const y = now.getFullYear();
              const m = now.getMonth() + 1;
              const last = new Date(y, m, 0).getDate();
              const mm = String(m).padStart(2, "0");
              setStartDate(`${y}-${mm}-01`);
              setEndDate(`${y}-${mm}-${String(last).padStart(2, "0")}`);
            }}
            className="px-2.5 py-1.5 rounded-xl bg-white border border-black/[0.08] hover:bg-neutral-50 text-xs font-semibold cursor-pointer"
          >
            This Month
          </button>
          <button
            type="button"
            onClick={() => {
              const d = new Date();
              d.setDate(1);
              d.setMonth(d.getMonth() - 1);
              const y = d.getFullYear();
              const m = d.getMonth() + 1;
              const last = new Date(y, m, 0).getDate();
              const mm = String(m).padStart(2, "0");
              setStartDate(`${y}-${mm}-01`);
              setEndDate(`${y}-${mm}-${String(last).padStart(2, "0")}`);
            }}
            className="px-2.5 py-1.5 rounded-xl bg-white border border-black/[0.08] hover:bg-neutral-50 text-xs font-semibold cursor-pointer"
          >
            Last Month
          </button>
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
            onClick={handleDownloadJson}
            disabled={!reportData || loading}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-semibold shadow-xs transition apple-press cursor-pointer disabled:opacity-50"
          >
            <Download className="w-3.5 h-3.5" />
            <span>GSTN JSON</span>
          </button>

          <button
            onClick={handleDownloadCsv}
            disabled={!reportData || loading}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-xs transition apple-press cursor-pointer disabled:opacity-50"
          >
            <FileSpreadsheet className="w-3.5 h-3.5 text-[#34C759]" />
            <span>Audit CSV</span>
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
            onClick={handlePrintReport}
            disabled={!reportData || loading}
            className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-black/[0.08] bg-white hover:bg-[#F5F5F7] text-[#1D1D1F] text-xs font-semibold shadow-xs transition apple-press cursor-pointer disabled:opacity-50"
          >
            <Printer className="w-3.5 h-3.5" />
            <span>Print</span>
          </button>
        </div>
      </div>

      {/* KPI Cards */}
      {reportData && (
        <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-3">
          <div className="p-3.5 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="text-[11px] font-medium text-neutral-500">Gross Turnover</div>
            <div className="text-base font-bold font-mono text-black mt-0.5">
              ₹{formatAmount(reportData.total_turnover)}
            </div>
          </div>

          <div className="p-3.5 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="text-[11px] font-medium text-neutral-500">Taxable Value</div>
            <div className="text-base font-bold font-mono text-black mt-0.5">
              ₹{formatAmount(reportData.total_taxable)}
            </div>
          </div>

          <div className="p-3.5 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="text-[11px] font-medium text-neutral-500">Integrated (IGST)</div>
            <div className="text-base font-bold font-mono text-[#FF9500] mt-0.5">
              ₹{formatAmount(reportData.total_igst)}
            </div>
          </div>

          <div className="p-3.5 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="text-[11px] font-medium text-neutral-500">Central (CGST)</div>
            <div className="text-base font-bold font-mono text-[#34C759] mt-0.5">
              ₹{formatAmount(reportData.total_cgst)}
            </div>
          </div>

          <div className="p-3.5 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="text-[11px] font-medium text-neutral-500">State (SGST)</div>
            <div className="text-base font-bold font-mono text-[#34C759] mt-0.5">
              ₹{formatAmount(reportData.total_sgst)}
            </div>
          </div>

          <div className="p-3.5 rounded-2xl bg-white border border-black/[0.06] shadow-xs">
            <div className="text-[11px] font-medium text-neutral-500">Total Tax Liability</div>
            <div className="text-base font-bold font-mono text-[#FF3B30] mt-0.5">
              ₹{formatAmount(reportData.total_igst + reportData.total_cgst + reportData.total_sgst + reportData.total_cess)}
            </div>
          </div>
        </div>
      )}

      {/* Segmented Table Selector */}
      <div className="flex flex-wrap items-center gap-1 p-1 bg-white border border-black/[0.06] rounded-2xl shadow-xs text-xs">
        <button
          onClick={() => setActiveSubTab("b2b")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "b2b"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <Building className="w-3.5 h-3.5" />
          <span>Table 4: B2B Invoices ({reportData?.b2b.length || 0})</span>
        </button>

        <button
          onClick={() => setActiveSubTab("b2cs")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "b2cs"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <Users className="w-3.5 h-3.5" />
          <span>Table 7: B2CS Consumer Small ({reportData?.b2cs.length || 0})</span>
        </button>

        <button
          onClick={() => setActiveSubTab("b2cl")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "b2cl"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <Building className="w-3.5 h-3.5" />
          <span>Table 5: B2CL Large ({reportData?.b2cl.length || 0})</span>
        </button>

        <button
          onClick={() => setActiveSubTab("cdnr")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "cdnr"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <span>Table 9B: CDNR / CDNUR ({creditNoteRows.length})</span>
        </button>

        <button
          onClick={() => setActiveSubTab("exp")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "exp"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <span>Table 6: Exports ({reportData?.exports?.length || 0})</span>
        </button>

        <button
          onClick={() => setActiveSubTab("nil")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "nil"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <span>Table 8: Nil / Exempt</span>
        </button>

        <button
          onClick={() => setActiveSubTab("hsn")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "hsn"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <Boxes className="w-3.5 h-3.5" />
          <span>Table 12: HSN Summary ({reportData?.hsn_summary.length || 0})</span>
        </button>

        <button
          onClick={() => setActiveSubTab("docs")}
          className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl font-semibold transition cursor-pointer whitespace-nowrap ${
            activeSubTab === "docs"
              ? "bg-[#132340] text-white shadow-xs"
              : "text-neutral-500 hover:text-black hover:bg-neutral-100"
          }`}
        >
          <FileText className="w-3.5 h-3.5" />
          <span>Table 13: Documents Issued</span>
        </button>
      </div>

      {/* Table Content */}
      <div className="bg-white rounded-2xl border border-black/[0.06] shadow-xs overflow-hidden">
        {loading ? (
          <div className="py-16 text-center text-xs text-neutral-400">
            <RefreshCw className="w-5 h-5 animate-spin mx-auto mb-2 text-black" />
            Compiling GSTR-1 audit registers...
          </div>
        ) : !reportData ? (
          <div className="py-16 text-center text-xs text-neutral-400">
            No data loaded.
          </div>
        ) : (
          <div className="overflow-x-auto">
            {/* SUBTAB 1: TABLE 4 B2B */}
            {activeSubTab === "b2b" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-3 text-left">Recipient GSTIN</th>
                    <th className="py-2.5 px-3 text-left">Receiver Name</th>
                    <th className="py-2.5 px-2 text-left font-mono">Invoice #</th>
                    <th className="py-2.5 px-2 text-left">Date</th>
                    <th className="py-2.5 px-2 text-right">Invoice Value</th>
                    <th className="py-2.5 px-2 text-left">POS</th>
                    <th className="py-2.5 px-2 text-right">Taxable</th>
                    <th className="py-2.5 px-2 text-right">IGST</th>
                    <th className="py-2.5 px-2 text-right">CGST</th>
                    <th className="py-2.5 px-3 text-right">SGST</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04]">
                  {reportData.b2b.length === 0 ? (
                    <tr>
                      <td colSpan={10} className="py-10 text-center text-neutral-400">
                        No registered B2B outward supplies in this period.
                      </td>
                    </tr>
                  ) : (
                    reportData.b2b.map((inv, idx) => (
                      <tr key={idx} className="hover:bg-neutral-50/60 font-mono">
                        <td className="py-2 px-3 font-bold text-black">{inv.customer_gstin}</td>
                        <td className="py-2 px-3 font-sans font-medium text-black">{inv.customer_name}</td>
                        <td className="py-2 px-2 font-bold">{inv.invoice_number}</td>
                        <td className="py-2 px-2 text-neutral-600 font-sans">{displayDate(inv.invoice_date)}</td>
                        <td className="py-2 px-2 text-right font-bold text-black">₹{formatAmount(inv.invoice_value)}</td>
                        <td className="py-2 px-2 font-sans text-neutral-600">{inv.place_of_supply}</td>
                        <td className="py-2 px-2 text-right font-semibold">₹{formatAmount(inv.taxable_value)}</td>
                        <td className="py-2 px-2 text-right text-[#FF9500]">₹{formatAmount(inv.igst_amount)}</td>
                        <td className="py-2 px-2 text-right text-[#34C759]">₹{formatAmount(inv.cgst_amount)}</td>
                        <td className="py-2 px-3 text-right text-[#34C759]">₹{formatAmount(inv.sgst_amount)}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            )}

            {/* SUBTAB 2: TABLE 7 B2CS */}
            {activeSubTab === "b2cs" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-4 text-left">Place of Supply (POS)</th>
                    <th className="py-2.5 px-3 text-center">Tax Rate (%)</th>
                    <th className="py-2.5 px-3 text-right">Taxable Value</th>
                    <th className="py-2.5 px-3 text-right">Integrated Tax (IGST)</th>
                    <th className="py-2.5 px-3 text-right">Central Tax (CGST)</th>
                    <th className="py-2.5 px-4 text-right">State Tax (SGST)</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04]">
                  {reportData.b2cs.length === 0 ? (
                    <tr>
                      <td colSpan={6} className="py-10 text-center text-neutral-400">
                        No consumer small (B2CS) supplies recorded.
                      </td>
                    </tr>
                  ) : (
                    reportData.b2cs.map((item, idx) => (
                      <tr key={idx} className="hover:bg-neutral-50/60 font-mono">
                        <td className="py-2.5 px-4 font-sans font-semibold text-black">{item.place_of_supply}</td>
                        <td className="py-2.5 px-3 text-center font-bold text-black">{item.tax_rate}%</td>
                        <td className="py-2.5 px-3 text-right font-bold">₹{formatAmount(item.taxable_value)}</td>
                        <td className="py-2.5 px-3 text-right text-[#FF9500]">₹{formatAmount(item.igst_amount)}</td>
                        <td className="py-2.5 px-3 text-right text-[#34C759]">₹{formatAmount(item.cgst_amount)}</td>
                        <td className="py-2.5 px-4 text-right text-[#34C759]">₹{formatAmount(item.sgst_amount)}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            )}

            {/* SUBTAB 3: TABLE 5 B2CL */}
            {activeSubTab === "b2cl" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-4 text-left">Receiver Name</th>
                    <th className="py-2.5 px-3 text-left font-mono">Invoice #</th>
                    <th className="py-2.5 px-3 text-left">Date</th>
                    <th className="py-2.5 px-3 text-right">Invoice Value (&gt; ₹1L)</th>
                    <th className="py-2.5 px-3 text-left">POS</th>
                    <th className="py-2.5 px-3 text-right">Taxable</th>
                    <th className="py-2.5 px-4 text-right">IGST</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04]">
                  {reportData.b2cl.length === 0 ? (
                    <tr>
                      <td colSpan={7} className="py-10 text-center text-neutral-400">
                        No interstate consumer invoices above the applicable threshold.
                      </td>
                    </tr>
                  ) : (
                    reportData.b2cl.map((inv, idx) => (
                      <tr key={idx} className="hover:bg-neutral-50/60 font-mono">
                        <td className="py-2 px-4 font-sans font-medium text-black">{inv.customer_name}</td>
                        <td className="py-2 px-3 font-bold">{inv.invoice_number}</td>
                        <td className="py-2 px-3 font-sans text-neutral-600">{displayDate(inv.invoice_date)}</td>
                        <td className="py-2 px-3 text-right font-bold text-black">₹{formatAmount(inv.invoice_value)}</td>
                        <td className="py-2 px-3 font-sans text-neutral-600">{inv.place_of_supply}</td>
                        <td className="py-2 px-3 text-right font-semibold">₹{formatAmount(inv.taxable_value)}</td>
                        <td className="py-2 px-4 text-right text-[#FF9500]">₹{formatAmount(inv.igst_amount)}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            )}

            {/* SUBTAB: TABLE 9B CDNR / CDNUR CREDIT NOTES */}
            {activeSubTab === "cdnr" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-3 text-left">Section</th>
                    <th className="py-2.5 px-3 text-left">Recipient GSTIN</th>
                    <th className="py-2.5 px-3 text-left">Receiver Name</th>
                    <th className="py-2.5 px-2 text-left font-mono">Note #</th>
                    <th className="py-2.5 px-2 text-left">Date</th>
                    <th className="py-2.5 px-2 text-right">Note Value</th>
                    <th className="py-2.5 px-2 text-right">Taxable</th>
                    <th className="py-2.5 px-2 text-right">IGST</th>
                    <th className="py-2.5 px-2 text-right">CGST</th>
                    <th className="py-2.5 px-3 text-right">SGST</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04]">
                  {creditNoteRows.length === 0 ? (
                    <tr>
                      <td colSpan={10} className="py-10 text-center text-neutral-400">
                        No credit notes (CDNR / CDNUR) in this period.
                      </td>
                    </tr>
                  ) : (
                    creditNoteRows.map((inv, idx) => (
                      <tr key={idx} className="hover:bg-neutral-50/60 font-mono">
                        <td className="py-2 px-3 font-sans font-semibold text-[#132340]">{inv.section}</td>
                        <td className="py-2 px-3 font-bold text-black">{inv.customer_gstin || "UNREGISTERED"}</td>
                        <td className="py-2 px-3 font-sans font-medium text-black">{inv.customer_name}</td>
                        <td className="py-2 px-2 font-bold">{inv.invoice_number}</td>
                        <td className="py-2 px-2 text-neutral-600 font-sans">{displayDate(inv.invoice_date)}</td>
                        <td className="py-2 px-2 text-right font-bold text-rose-600">₹{formatAmount(Math.abs(inv.invoice_value))}</td>
                        <td className="py-2 px-2 text-right font-semibold">₹{formatAmount(Math.abs(inv.taxable_value))}</td>
                        <td className="py-2 px-2 text-right text-[#FF9500]">₹{formatAmount(Math.abs(inv.igst_amount))}</td>
                        <td className="py-2 px-2 text-right text-[#34C759]">₹{formatAmount(Math.abs(inv.cgst_amount))}</td>
                        <td className="py-2 px-3 text-right text-[#34C759]">₹{formatAmount(Math.abs(inv.sgst_amount))}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            )}

            {/* SUBTAB: TABLE 6 EXPORTS */}
            {activeSubTab === "exp" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-4 text-left">Receiver / Buyer</th>
                    <th className="py-2.5 px-3 text-left font-mono">Invoice #</th>
                    <th className="py-2.5 px-3 text-left">Date</th>
                    <th className="py-2.5 px-3 text-left">Type</th>
                    <th className="py-2.5 px-3 text-right">Taxable</th>
                    <th className="py-2.5 px-4 text-right">IGST</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04]">
                  {(reportData.exports || []).length === 0 ? (
                    <tr><td colSpan={6} className="py-10 text-center text-neutral-400">No export / zero-rated invoices in this period.</td></tr>
                  ) : (
                    (reportData.exports || []).map((inv, idx) => (
                      <tr key={idx} className="hover:bg-neutral-50/60 font-mono">
                        <td className="py-2.5 px-4 font-sans font-medium text-black">{inv.customer_name}</td>
                        <td className="py-2.5 px-3 font-bold">{inv.invoice_number}</td>
                        <td className="py-2.5 px-3 text-neutral-500">{displayDate(inv.invoice_date)}</td>
                        <td className="py-2.5 px-3">{inv.invoice_type}</td>
                        <td className="py-2.5 px-3 text-right">₹{formatAmount(inv.taxable_value)}</td>
                        <td className="py-2.5 px-4 text-right text-[#FF9500]">₹{formatAmount(inv.igst_amount)}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            )}

            {/* SUBTAB: TABLE 8 NIL / EXEMPT */}
            {activeSubTab === "nil" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-4 text-left">Description</th>
                    <th className="py-2.5 px-4 text-right">Nil / Exempt Value</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04] font-mono">
                  <tr className="hover:bg-neutral-50/60">
                    <td className="py-3 px-4 font-sans font-medium text-black">Intra-State supplies to unregistered persons</td>
                    <td className="py-3 px-4 text-right font-bold">₹{formatAmount(reportData.nil_exempt_intra || 0)}</td>
                  </tr>
                  <tr className="hover:bg-neutral-50/60">
                    <td className="py-3 px-4 font-sans font-medium text-black">Inter-State supplies to unregistered persons</td>
                    <td className="py-3 px-4 text-right font-bold">₹{formatAmount(reportData.nil_exempt_inter || 0)}</td>
                  </tr>
                </tbody>
              </table>
            )}

            {/* SUBTAB 4: TABLE 12 HSN SUMMARY */}
            {activeSubTab === "hsn" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-3 text-left font-mono">HSN Code</th>
                    <th className="py-2.5 px-3 text-left">Description</th>
                    <th className="py-2.5 px-2 text-center">UQC</th>
                    <th className="py-2.5 px-2 text-right">Rate</th>
                    <th className="py-2.5 px-2 text-right">Total Qty</th>
                    <th className="py-2.5 px-3 text-right">Total Value</th>
                    <th className="py-2.5 px-3 text-right">Taxable Value</th>
                    <th className="py-2.5 px-2 text-right">IGST</th>
                    <th className="py-2.5 px-2 text-right">CGST</th>
                    <th className="py-2.5 px-3 text-right">SGST</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04]">
                  {reportData.hsn_summary.length === 0 ? (
                    <tr>
                      <td colSpan={10} className="py-10 text-center text-neutral-400">
                        No HSN summary data available for this date range.
                      </td>
                    </tr>
                  ) : (
                    reportData.hsn_summary.map((hsn, idx) => (
                      <tr key={idx} className="hover:bg-neutral-50/60 font-mono">
                        <td className="py-2.5 px-3 font-bold text-black">{hsn.hsn_code}</td>
                        <td className="py-2.5 px-3 font-sans font-medium text-black">{hsn.description}</td>
                        <td className="py-2.5 px-2 text-center text-neutral-500 font-bold">{hsn.uqc}</td>
                        <td className="py-2.5 px-2 text-right text-neutral-600">{hsn.tax_rate ?? 0}%</td>
                        <td className="py-2.5 px-2 text-right">{formatQuantity(hsn.total_quantity)}</td>
                        <td className="py-2.5 px-3 text-right font-bold text-black">₹{formatAmount(hsn.total_value)}</td>
                        <td className="py-2.5 px-3 text-right font-semibold">₹{formatAmount(hsn.taxable_value)}</td>
                        <td className="py-2.5 px-2 text-right text-[#FF9500]">₹{formatAmount(hsn.igst_amount)}</td>
                        <td className="py-2.5 px-2 text-right text-[#34C759]">₹{formatAmount(hsn.cgst_amount)}</td>
                        <td className="py-2.5 px-3 text-right text-[#34C759]">₹{formatAmount(hsn.sgst_amount)}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            )}

            {/* SUBTAB 5: TABLE 13 DOCS ISSUED */}
            {activeSubTab === "docs" && (
              <table className="w-full text-xs border-collapse">
                <thead>
                  <tr className="bg-neutral-50 border-b border-black/[0.08] text-neutral-600 font-semibold text-[11px]">
                    <th className="py-2.5 px-4 text-left">Document Nature</th>
                    <th className="py-2.5 px-3 text-left font-mono">From Serial #</th>
                    <th className="py-2.5 px-3 text-left font-mono">To Serial #</th>
                    <th className="py-2.5 px-3 text-center">Total Issued</th>
                    <th className="py-2.5 px-3 text-center">Cancelled</th>
                    <th className="py-2.5 px-4 text-center font-bold">Net Valid</th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-black/[0.04]">
                  {reportData.doc_summary.map((doc, idx) => (
                    <tr key={idx} className="hover:bg-neutral-50/60 font-mono">
                      <td className="py-3 px-4 font-sans font-medium text-black">{doc.doc_type}</td>
                      <td className="py-3 px-3 font-bold">{doc.from_serial}</td>
                      <td className="py-3 px-3 font-bold">{doc.to_serial}</td>
                      <td className="py-3 px-3 text-center">{formatQuantity(doc.total_count)}</td>
                      <td className="py-3 px-3 text-center text-neutral-400">{formatQuantity(doc.cancelled_count)}</td>
                      <td className="py-3 px-4 text-center font-bold text-[#34C759]">{formatQuantity(doc.net_count)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
