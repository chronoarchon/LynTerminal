import { describe, expect, test } from "bun:test";
import {
  amountToIndianWords,
  calculateGstBreakdown,
  calculateGstPosLine,
  generateGstr1PortalJson,
  generateGstr3bPortalJson,
  validateGSTIN,
} from "./gstUtils";
import type { Gstr1ReportData, Gstr3bReportData } from "./gstTypes";
import { formatAmount, formatCurrency, getDefaultCurrencyDecimals } from "../../context/CurrencyContext";
import { formatLocalDate } from "../../utils/dateUtils";

describe("Indian GST Frontend Math & Portal JSON", () => {
  test("amountToIndianWords handles rounding carry without undefined", () => {
    expect(amountToIndianWords(100.999)).toBe("Rupees One Hundred One Only");
    expect(amountToIndianWords(0.999)).toBe("Rupees One Only");
    expect(amountToIndianWords(100.5)).toBe("Rupees One Hundred and Fifty Paise Only");
    expect(amountToIndianWords(0)).toBe("Rupees Zero Only");
    expect(amountToIndianWords(123456.78)).toBe(
      "Rupees One Lakh Twenty Three Thousand Four Hundred Fifty Six and Seventy Eight Paise Only"
    );
  });

  test("calculateGstBreakdown splits intra-state 50/50 and inter-state 100% IGST", () => {
    const intra = calculateGstBreakdown(1000, 18, "27", "27");
    expect(intra.isInterstate).toBe(false);
    expect(intra.cgstAmount).toBe(90);
    expect(intra.sgstAmount).toBe(90);
    expect(intra.igstAmount).toBe(0);
    expect(intra.lineTotal).toBe(1180);

    const inter = calculateGstBreakdown(1000, 18, "27", "29");
    expect(inter.isInterstate).toBe(true);
    expect(inter.igstAmount).toBe(180);
    expect(inter.cgstAmount).toBe(0);
    expect(inter.sgstAmount).toBe(0);
    expect(inter.lineTotal).toBe(1180);

    // Fractional 0.25% and 2.5% slabs
    const frac = calculateGstBreakdown(10000, 0.25, "27", "29");
    expect(frac.igstAmount).toBe(25);
    expect(frac.lineTotal).toBe(10025);
  });

  test("GST POS applies inclusive ₹10 discount before splitting GST, for both supply types", () => {
    const intra = calculateGstPosLine({ grossAmount: 60, itemDiscount: 0, billDiscountFactor: 50 / 60, taxRate: 18, cessRate: 0, taxInclusive: true, supplierStateCode: "29", placeOfSupplyStateCode: "29" });
    expect(intra.taxableAmount).toBe(42.37);
    expect(intra.cgstAmount).toBe(3.82);
    expect(intra.sgstAmount).toBe(3.81);
    expect(intra.cgstAmount + intra.sgstAmount).toBe(intra.totalTax);
    expect(intra.totalTax).toBe(7.63);
    expect(intra.lineTotal).toBe(50);
    const inter = calculateGstPosLine({ grossAmount: 60, itemDiscount: 0, billDiscountFactor: 50 / 60, taxRate: 18, cessRate: 0, taxInclusive: true, supplierStateCode: "29", placeOfSupplyStateCode: "27" });
    expect(inter.igstAmount).toBe(7.63);
    expect(inter.lineTotal).toBe(50);
  });

    test("₹120 inclusive GST bill less ₹20 has exact ₹100 taxable-plus-tax total", () => {
      for (const placeOfSupplyStateCode of ["29", "27"]) {
        const line = calculateGstPosLine({ grossAmount: 120, itemDiscount: 0, billDiscountFactor: 100 / 120, taxRate: 18, cessRate: 0, taxInclusive: true, supplierStateCode: "29", placeOfSupplyStateCode });
        expect(line.taxableAmount).toBe(84.75);
        expect(line.totalTax).toBe(15.25);
        expect(line.cgstAmount + line.sgstAmount + line.igstAmount).toBe(15.25);
        expect(line.lineTotal).toBe(100);
      }
    });

  test("generateGstr1PortalJson preserves fractional tax rates and 0% slabs", () => {
    const report: Gstr1ReportData = {
      gstin: "27AABCU9603R1ZN",
      legal_name: "LynTerminal India",
      fp: "112026",
      start_date: "2026-11-01",
      end_date: "2026-11-30",
      total_turnover: 12025,
      total_taxable: 12000,
      total_igst: 25,
      total_cgst: 0,
      total_sgst: 0,
      total_cess: 0,
      b2b: [
        {
          customer_gstin: "29ABCDE1234F1ZW",
          customer_name: "Buyer",
          invoice_number: "INV-00001",
          invoice_date: "2026-11-10",
          invoice_value: 10025,
          place_of_supply: "29-Karnataka",
          reverse_charge: "N",
          invoice_type: "Regular",
          taxable_value: 10000,
          igst_amount: 25,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
        },
        {
          customer_gstin: "27ABCDE1234F1ZW",
          customer_name: "Zero Buyer",
          invoice_number: "INV-00002",
          invoice_date: "2026-11-11",
          invoice_value: 2000,
          place_of_supply: "27-Maharashtra",
          reverse_charge: "N",
          invoice_type: "Regular",
          taxable_value: 2000,
          igst_amount: 0,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
        },
      ],
      b2cl: [],
      b2cs: [
        {
          place_of_supply: "27-Maharashtra",
          tax_rate: 2.5,
          taxable_value: 1000,
          igst_amount: 0,
          cgst_amount: 12.5,
          sgst_amount: 12.5,
          cess_amount: 0,
        },
      ],
      hsn_summary: [
        {
          hsn_code: "7102",
          description: "Rough Diamonds",
          uqc: "PCS",
          tax_rate: 0.25,
          total_quantity: 1,
          total_value: 10025,
          taxable_value: 10000,
          igst_amount: 25,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
        },
      ],
      doc_summary: [
        {
          doc_type: "Invoices for Outward Supply",
          from_serial: "INV-00001",
          to_serial: "INV-00002",
          total_count: 2,
          cancelled_count: 0,
          net_count: 2,
        },
      ],
    };

    const parsed = JSON.parse(generateGstr1PortalJson(report));
    const b2b1 = parsed.b2b.find((x: any) => x.ctin === "29ABCDE1234F1ZW");
    const b2b2 = parsed.b2b.find((x: any) => x.ctin === "27ABCDE1234F1ZW");
    expect(b2b1.inv[0].itms[0].itm_det.rt).toBe(0.25);
    expect(b2b2.inv[0].itms[0].itm_det.rt).toBe(0);
    expect(parsed.b2cs[0].rt).toBe(2.5);
    const hsnRows = parsed.hsn.hsn_b2b ?? parsed.hsn.hsn_b2c ?? parsed.hsn.data;
    expect(hsnRows[0].rt).toBe(0.25);

    const legacyParsed = JSON.parse(generateGstr1PortalJson({ ...report, fp: "042025" }));
    expect(legacyParsed.hsn.data[0].rt).toBe(0.25);
    expect(legacyParsed.hsn.hsn_b2b).toBeUndefined();
    expect(legacyParsed.hsn.hsn_b2c).toBeUndefined();
  });

  test("validateGSTIN checks 15-char checksum format", () => {
    expect(validateGSTIN("27AABCU9603R1ZN").isValid).toBe(true);
    expect(validateGSTIN("INVALID").isValid).toBe(false);
  });

  test("v3.2.0 GSTR-1 JSON enforces version, FY turnover, UQC normalization, and clean B2CL items", () => {
    const report: Gstr1ReportData = {
      gstin: "27AABCU9603R1ZN",
      legal_name: "Leo Shop",
      fp: "112026",
      start_date: "2026-11-01",
      end_date: "2026-11-30",
      total_turnover: 150000,
      prev_fy_turnover: 1200000,
      cur_fy_turnover: 450000,
      total_taxable: 127118.64,
      total_igst: 22881.36,
      total_cgst: 0,
      total_sgst: 0,
      total_cess: 0,
      b2b: [],
      b2cl: [
        {
          customer_gstin: "",
          customer_name: "Outstate Buyer",
          invoice_number: "GST-001",
          invoice_date: "2026-11-10",
          invoice_value: 150000,
          place_of_supply: "29-Karnataka",
          reverse_charge: "N",
          invoice_type: "Regular",
          taxable_value: 127118.64,
          igst_amount: 22881.36,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
        },
      ],
      b2cs: [],
      hsn_summary: [
        {
          hsn_code: "1006",
          description: "Rice",
          uqc: "kg",
          tax_rate: 5,
          total_quantity: 100,
          total_value: 5250,
          taxable_value: 5000,
          igst_amount: 250,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
          supply_type: "B2C",
        },
        {
          hsn_code: "9968",
          description: "Delivery Charge",
          uqc: "Job",
          tax_rate: 18,
          total_quantity: 1,
          total_value: 118,
          taxable_value: 100,
          igst_amount: 18,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
          supply_type: "B2C",
        },
      ],
      doc_summary: [],
    };
    const parsed = JSON.parse(generateGstr1PortalJson(report));
    expect(parsed.version).toBe("GST3.2.1");
    expect(parsed.hash).toBe("hash");
    expect(parsed.gt).toBe(1200000);
    expect(parsed.cur_gt).toBe(450000);
    expect(parsed.b2cl[0].inv[0].itms[0].itm_det.camt).toBeUndefined();
    expect(parsed.b2cl[0].inv[0].itms[0].itm_det.samt).toBeUndefined();
    const hsn = parsed.hsn.hsn_b2c;
    expect(hsn[0].uqc).toBe("KGS");
    expect(hsn[1].uqc).toBe("NA");
  });

  test("v3.2.0 GSTR-3B JSON emits Table 3.1(e), Table 3.2, gross 4(A), actual 4(B), and net 4(C)", () => {
    const r3b: Gstr3bReportData = {
      gstin: "27AABCU9603R1ZN",
      legal_name: "Leo Shop",
      fp: "112026",
      start_date: "2026-11-01",
      end_date: "2026-11-30",
      table31: {
        outward_taxable_value: 1000,
        outward_igst: 180,
        outward_cgst: 0,
        outward_sgst: 0,
        outward_cess: 0,
        zero_rated_taxable: 0,
        nil_exempt_taxable: 0,
        reverse_charge_taxable: 0,
        non_gst_taxable: 500,
      },
      table4_itc: {
        itc_igst: 90,
        itc_cgst: 0,
        itc_sgst: 0,
        itc_cess: 0,
        itc_ineligible: 0,
        gross_itc_igst: 180,
        dn_reversal_igst: 90,
      },
      table32: [{ place_of_supply: "29-Karnataka", taxable_value: 1000, igst_amount: 180 }],
      net_igst_payable: 90,
      net_cgst_payable: 0,
      net_sgst_payable: 0,
      net_cess_payable: 0,
      itc_utilized_igst: 90,
      itc_utilized_cgst: 0,
      itc_utilized_sgst: 0,
      itc_utilized_cess: 0,
      total_itc_utilized: 90,
      total_tax_payable: 180,
      total_itc_available: 90,
      net_cash_payable: 90,
    };
    const parsed = JSON.parse(generateGstr3bPortalJson(r3b));
    expect(parsed.sup_details.osup_nongst.txval).toBe(500);
    expect(parsed.inter_sup.unreg_details[0].pos).toBe("29");
    expect(parsed.itc_elg.itc_avl.find((r: any) => r.ty === "OTH").iamt).toBe(180);
    expect(parsed.itc_elg.itc_rev.find((r: any) => r.ty === "OTH").iamt).toBe(90);
    expect(parsed.itc_elg.itc_net.iamt).toBe(90);
  });
});

describe("Multi-Currency & Local Date Utilities", () => {
  test("zero-decimal currencies default to 0 decimals", () => {
    expect(getDefaultCurrencyDecimals("JPY")).toBe(0);
    expect(getDefaultCurrencyDecimals("KRW")).toBe(0);
    expect(getDefaultCurrencyDecimals("VND")).toBe(0);
    expect(getDefaultCurrencyDecimals("INR")).toBe(2);
    expect(getDefaultCurrencyDecimals("USD")).toBe(2);
    expect(formatCurrency(1500, "¥", getDefaultCurrencyDecimals("JPY"))).toBe("¥1,500");
    expect(formatCurrency(-250.5, "₹", getDefaultCurrencyDecimals("INR"))).toBe("-₹250.50");
    expect(formatAmount(null, 0)).toBe("0");
    expect(formatAmount(undefined, 2)).toBe("0.00");
  });

  test("formatLocalDate formats local calendar date without UTC shift", () => {
    const d = new Date(2026, 10, 26, 0, 15, 0); // 2026-11-26 00:15 local
    expect(formatLocalDate(d)).toBe("2026-11-26");
  });
});
