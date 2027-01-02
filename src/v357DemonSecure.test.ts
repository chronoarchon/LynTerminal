import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import { formatCurrency, formatAmount } from "./context/CurrencyContext";
import { escapeCsvCell } from "./utils/csvExport";
import {
  generateGstr1PortalJson,
  generateGstr3bPortalJson,
  getStateByCode,
} from "./modules/india_gst/gstUtils";
import type { Gstr1ReportData, Gstr3bReportData } from "./modules/india_gst/gstTypes";

const root = path.resolve(import.meta.dir, "..");

describe("LynTerminal v3.5.7 · Demon Secure regressions", () => {
  test("never renders negative zero (-₹0.00) or Infinity in currency/amount formatters", () => {
    expect(formatCurrency(-0.001, "₹", 2)).toBe("₹0.00");
    expect(formatCurrency(-0, "₹", 2)).toBe("₹0.00");
    expect(formatCurrency(Number.POSITIVE_INFINITY, "₹", 2)).toBe("₹0.00");
    expect(formatAmount(-0, 2)).toBe("0.00");
    expect(formatAmount(Number.NaN, 2)).toBe("0.00");
  });

  test("CSV export neutralizes leading-whitespace and pipe formula triggers", () => {
    expect(escapeCsvCell(" =SUM(A1:A2)")).toBe("' =SUM(A1:A2)");
    expect(escapeCsvCell("|cmd|' /C calc'!A0")).toBe("'|cmd|' /C calc'!A0");
    expect(escapeCsvCell("-125.50")).toBe("-125.50");
  });

  test("GST state directory includes 96 Foreign Country and merged 26 UT", () => {
    expect(getStateByCode("96")?.name).toBe("Foreign Country");
    expect(getStateByCode("26")?.name).toContain("Daman");
  });

  test("GSTR-1 portal JSON rounds floats to 2dp, emits Table 8 ngsup, omits nil Table 13, and zeros NA qty", () => {
    const g1 = {
      gstin: "27AABCU9603R1ZN",
      legal_name: "Demon Secure Test",
      fp: "112026",
      start_date: "2026-11-01",
      end_date: "2026-11-30",
      fy_gt: 1000,
      fy_cur_gt: 1000,
      b2b: [],
      b2cl: [],
      b2cs: [
        {
          place_of_supply: "27-Maharashtra",
          tax_rate: 18,
          taxable_value: 100.1 + 200.2 + 300.3, // 600.5999999999999 in IEEE-754
          igst_amount: 0,
          cgst_amount: 54.054,
          sgst_amount: 54.054,
          cess_amount: 0,
        },
      ],
      exports: [],
      nil_exempt_intra: 0,
      nil_exempt_inter: 0,
      ngsup_intrab2c: 50000,
      hsn_summary: [
        {
          hsn_code: "998313",
          description: "Software Services",
          uqc: "JOB",
          tax_rate: 18,
          total_quantity: 5,
          total_value: 1180,
          taxable_value: 1000,
          igst_amount: 0,
          cgst_amount: 90,
          sgst_amount: 90,
          cess_amount: 0,
          supply_type: "B2C",
        },
      ],
      doc_summary: [
        {
          doc_num: 1,
          doc_type: "Invoices for outward supply",
          from_serial: "N/A",
          to_serial: "N/A",
          total_count: 0,
          cancelled_count: 0,
          net_count: 0,
        },
        {
          doc_num: 0,
          doc_type: "Purchase Return (Debit Note)",
          from_serial: "DN-1",
          to_serial: "DN-1",
          total_count: 1,
          cancelled_count: 0,
          net_count: 1,
        },
      ],
      total_turnover: 50600.6,
      total_taxable: 600.6,
      total_igst: 0,
      total_cgst: 54.05,
      total_sgst: 54.05,
      total_cess: 0,
    } as unknown as Gstr1ReportData;

    const parsed = JSON.parse(generateGstr1PortalJson(g1));
    expect(parsed.b2cs[0].txval).toBe(600.6);
    expect(parsed.b2cs[0].camt).toBe(54.05);
    expect(parsed.nil.inv.find((r: any) => r.sply_ty === "INTRAB2C").ngsup_amt).toBe(50000);
    expect(parsed.hsn.hsn_b2c[0].uqc).toBe("NA");
    expect(parsed.hsn.hsn_b2c[0].qty).toBe(0);
    expect(parsed.doc_issue).toBeUndefined();
  });

  test("GSTR-3B portal JSON includes Table 3.2 comp/uin, Table 4(A)(1/2/4), Table 5, and Table 6.1 tx_pmt without double-counting OTH", () => {
    const r3b: Gstr3bReportData = {
      gstin: "27AABCU9603R1ZN",
      legal_name: "Demon Secure Test",
      fp: "112026",
      start_date: "2026-11-01",
      end_date: "2026-11-30",
      table31: {
        outward_taxable_value: 10000,
        outward_igst: 1800,
        outward_cgst: 0,
        outward_sgst: 0,
        outward_cess: 0,
        zero_rated_taxable: 0,
        nil_exempt_taxable: 0,
        reverse_charge_taxable: 0,
      },
      table32: [],
      table32_comp_details: [{ place_of_supply: "29-Karnataka", taxable_value: 10000, igst_amount: 1800 }],
      table32_uin_details: [{ place_of_supply: "07-Delhi", taxable_value: 5000, igst_amount: 900 }],
      table4_itc: {
        itc_igst: 1500,
        itc_cgst: 0,
        itc_sgst: 0,
        itc_cess: 0,
        itc_ineligible: 0,
        gross_itc_igst: 1500,
        rcm_itc_igst: 500,
        impg_igst: 400,
        imps_igst: 200,
        isd_igst: 100,
      },
      table5_exempt_inward: {
        exempt_nil_comp_intra: 1000,
        exempt_nil_comp_inter: 2000,
        non_gst_intra: 300,
        non_gst_inter: 400,
      },
      table61: {
        igst_to_igst: 1500,
        igst_to_cgst: 0,
        igst_to_sgst: 0,
        cgst_to_cgst: 0,
        cgst_to_igst: 0,
        sgst_to_sgst: 0,
        sgst_to_igst: 0,
        cess_to_cess: 0,
        cash_paid_igst: 300,
        cash_paid_cgst: 0,
        cash_paid_sgst: 0,
        cash_paid_cess: 0,
        excess_reversal_igst: 0,
        excess_reversal_cgst: 0,
        excess_reversal_sgst: 0,
        excess_reversal_cess: 0,
      },
      net_igst_payable: 300,
      net_cgst_payable: 0,
      net_sgst_payable: 0,
      net_cess_payable: 0,
      itc_utilized_igst: 1500,
      itc_utilized_cgst: 0,
      itc_utilized_sgst: 0,
      itc_utilized_cess: 0,
      total_itc_utilized: 1500,
      total_tax_payable: 1800,
      total_itc_available: 1500,
      net_cash_payable: 300,
    };

    const parsed = JSON.parse(generateGstr3bPortalJson(r3b));
    expect(parsed.inter_sup.comp_details[0].pos).toBe("29");
    expect(parsed.inter_sup.uin_details[0].pos).toBe("07");
    // 1500 gross - (500 rcm + 400 impg + 200 imps + 100 isd) = 300 OTH
    expect(parsed.itc_elg.itc_avl.find((r: any) => r.ty === "OTH").iamt).toBe(300);
    expect(parsed.itc_elg.itc_inelg.some((r: any) => r.ty === "OTH")).toBe(true);
    expect(parsed.inward_sup.isup_details[0].intra).toBe(1000);
    expect(parsed.inward_sup.isup_details[1].inter).toBe(400);
    expect(parsed.tx_pmt.tx_py[0].igst.tx).toBe(1800); // cash 300 + ITC 1500
    expect(parsed.tx_pmt.pdcash[0].ipd).toBe(300);
    expect(parsed.tx_pmt.pditc.i_pdi).toBe(1500);
  });

  test("static Demon Secure hygiene: canonical license URL, no || 18 tax bug, no unsafe-inline script-src", () => {
    const gstPos = fs.readFileSync(path.join(root, "src/modules/india_gst/GSTPOSBilling.tsx"), "utf8");
    expect(gstPos).not.toContain("/pricing?checkout=");
    expect(gstPos).toContain("https://lynterminal.wintershogun.tech/products/lynterminal");
    expect(gstPos).not.toContain("parseFloat(quickProduct.tax_rate) || 18");

    const pos = fs.readFileSync(path.join(root, "src/components/POSBilling.tsx"), "utf8");
    expect(pos).toContain("grid grid-cols-3 gap-1.5");
    expect(pos).toContain("base purchase rate");
    expect(pos).toContain("GST percentage");

    const tauriConf = fs.readFileSync(path.join(root, "src-tauri/tauri.conf.json"), "utf8");
    const cspLine = JSON.parse(tauriConf).app.security.csp as string;
    expect(cspLine).toContain("script-src 'self' tauri:");
    expect(cspLine).not.toContain("script-src 'self' 'unsafe-inline'");
  });
});
