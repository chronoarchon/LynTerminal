import type { IndianState, Gstr1ReportData, Gstr3bReportData } from "./gstTypes";

// ============================================================================
// 1. OFFICIAL INDIAN STATES & UNION TERRITORIES DIRECTORY (2-DIGIT GST CODES)
// ============================================================================
export const INDIAN_STATES: IndianState[] = [
  { code: "01", name: "Jammu and Kashmir", isUnionTerritory: true },
  { code: "02", name: "Himachal Pradesh", isUnionTerritory: false },
  { code: "03", name: "Punjab", isUnionTerritory: false },
  { code: "04", name: "Chandigarh", isUnionTerritory: true },
  { code: "05", name: "Uttarakhand", isUnionTerritory: false },
  { code: "06", name: "Haryana", isUnionTerritory: false },
  { code: "07", name: "Delhi", isUnionTerritory: true },
  { code: "08", name: "Rajasthan", isUnionTerritory: false },
  { code: "09", name: "Uttar Pradesh", isUnionTerritory: false },
  { code: "10", name: "Bihar", isUnionTerritory: false },
  { code: "11", name: "Sikkim", isUnionTerritory: false },
  { code: "12", name: "Arunachal Pradesh", isUnionTerritory: false },
  { code: "13", name: "Nagaland", isUnionTerritory: false },
  { code: "14", name: "Manipur", isUnionTerritory: false },
  { code: "15", name: "Mizoram", isUnionTerritory: false },
  { code: "16", name: "Tripura", isUnionTerritory: false },
  { code: "17", name: "Meghalaya", isUnionTerritory: false },
  { code: "18", name: "Assam", isUnionTerritory: false },
  { code: "19", name: "West Bengal", isUnionTerritory: false },
  { code: "20", name: "Jharkhand", isUnionTerritory: false },
  { code: "21", name: "Odisha", isUnionTerritory: false },
  { code: "22", name: "Chhattisgarh", isUnionTerritory: false },
  { code: "23", name: "Madhya Pradesh", isUnionTerritory: false },
  { code: "24", name: "Gujarat", isUnionTerritory: false },
  { code: "26", name: "Dadra & Nagar Haveli and Daman & Diu", isUnionTerritory: true },
  { code: "27", name: "Maharashtra", isUnionTerritory: false },
  { code: "28", name: "Andhra Pradesh (Old)", isUnionTerritory: false },
  { code: "29", name: "Karnataka", isUnionTerritory: false },
  { code: "30", name: "Goa", isUnionTerritory: false },
  { code: "31", name: "Lakshadweep", isUnionTerritory: true },
  { code: "32", name: "Kerala", isUnionTerritory: false },
  { code: "33", name: "Tamil Nadu", isUnionTerritory: false },
  { code: "34", name: "Puducherry", isUnionTerritory: true },
  { code: "35", name: "Andaman and Nicobar Islands", isUnionTerritory: true },
  { code: "36", name: "Telangana", isUnionTerritory: false },
  { code: "37", name: "Andhra Pradesh", isUnionTerritory: false },
  { code: "38", name: "Ladakh", isUnionTerritory: true },
  { code: "96", name: "Foreign Country", isUnionTerritory: false },
  { code: "97", name: "Other Territory", isUnionTerritory: true },
];

export function getStateByCode(code: string): IndianState | undefined {
  const normalized = code.trim().padStart(2, "0");
  return INDIAN_STATES.find((s) => s.code === normalized);
}

// ============================================================================
// 2. GSTIN VALIDATION & PAN EXTRACTION (OFFICIAL LUHN MOD-36 ALGORITHM)
// ============================================================================
// Format: 2-digit state code + 10-char PAN + 1-char entity no + 1-char Z + 1-char check code
const GSTIN_REGEX = /^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z]{1}[1-9A-Z]{1}Z[0-9A-Z]{1}$/;
const GSTIN_CODES = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

export function computeGstinChecksum(gstin14: string): string {
  let total = 0;
  for (let i = 0; i < 14; i++) {
    const ch = gstin14[i];
    const charIndex = GSTIN_CODES.indexOf(ch);
    if (charIndex === -1) return "";
    const multiplier = i % 2 === 0 ? 1 : 2;
    const product = charIndex * multiplier;
    total += Math.floor(product / 36) + (product % 36);
  }
  const remainder = total % 36;
  const checkIndex = (36 - remainder) % 36;
  return GSTIN_CODES[checkIndex];
}

export interface GstinValidationResult {
  isValid: boolean;
  stateCode?: string;
  stateName?: string;
  pan?: string;
  error?: string;
}

export function validateGSTIN(gstin: string): GstinValidationResult {
  const clean = gstin.trim().toUpperCase();
  if (!clean) {
    return { isValid: false, error: "GSTIN cannot be empty" };
  }
  if (clean.length !== 15) {
    return {
      isValid: false,
      error: `GSTIN must be exactly 15 characters (current: ${clean.length})`,
    };
  }
  if (!GSTIN_REGEX.test(clean)) {
    return {
      isValid: false,
      error: "Invalid GSTIN structure. Expected format: 22AAAAA0000A1Z5",
    };
  }

  const stateCode = clean.substring(0, 2);
  const state = getStateByCode(stateCode);
  if (!state) {
    return {
      isValid: false,
      error: `State code "${stateCode}" is not a recognized Indian State / UT code`,
    };
  }

  // Statutory Mod-36 Luhn check
  const expectedCheck = computeGstinChecksum(clean.substring(0, 14));
  if (clean[14] !== expectedCheck) {
    return {
      isValid: false,
      error: `Invalid GSTIN checksum character '${clean[14]}'. Expected '${expectedCheck}' based on Mod-36 verification.`,
    };
  }

  const pan = clean.substring(2, 12);

  return {
    isValid: true,
    stateCode,
    stateName: state.name,
    pan,
  };
}

// ============================================================================
// 3. INDIAN NUMBERING SYSTEM TO WORDS (LEGAL RULE 46 REQUIREMENT)
// Converts numbers into "Lakhs and Crores" rather than Western Millions
// e.g. 12,34,567.50 -> "Rupees Twelve Lakh Thirty-Four Thousand Five Hundred Sixty-Seven and Fifty Paise Only"
// ============================================================================
const ONES = [
  "",
  "One",
  "Two",
  "Three",
  "Four",
  "Five",
  "Six",
  "Seven",
  "Eight",
  "Nine",
  "Ten",
  "Eleven",
  "Twelve",
  "Thirteen",
  "Fourteen",
  "Fifteen",
  "Sixteen",
  "Seventeen",
  "Eighteen",
  "Nineteen",
];

const TENS = [
  "",
  "",
  "Twenty",
  "Thirty",
  "Forty",
  "Fifty",
  "Sixty",
  "Seventy",
  "Eighty",
  "Ninety",
];

function twoDigitToWords(n: number): string {
  if (n === 0) return "";
  if (n < 20) return ONES[n];
  const tensPart = TENS[Math.floor(n / 10)];
  const onesPart = ONES[n % 10];
  return onesPart ? `${tensPart} ${onesPart}` : tensPart;
}

function threeDigitToWords(n: number): string {
  const hundreds = Math.floor(n / 100);
  const remainder = n % 100;
  let res = "";
  if (hundreds > 0) {
    res += `${ONES[hundreds]} Hundred`;
    if (remainder > 0) res += " ";
  }
  if (remainder > 0) {
    res += twoDigitToWords(remainder);
  }
  return res;
}

function convertNumberToWords(num: number): string {
  if (num === 0) return "";
  const parts: string[] = [];

  const crores = Math.floor(num / 10000000);
  num %= 10000000;

  const lakhs = Math.floor(num / 100000);
  num %= 100000;

  const thousands = Math.floor(num / 1000);
  num %= 1000;

  const hundredsPart = num;

  if (crores > 0) {
    parts.push(`${convertNumberToWords(crores)} Crore`);
  }
  if (lakhs > 0) {
    parts.push(`${twoDigitToWords(lakhs)} Lakh`);
  }
  if (thousands > 0) {
    parts.push(`${twoDigitToWords(thousands)} Thousand`);
  }
  if (hundredsPart > 0) {
    parts.push(threeDigitToWords(hundredsPart));
  }

  return parts.filter(Boolean).join(" ");
}

export function amountToIndianWords(amount: number): string {
  if (isNaN(amount) || amount === 0) {
    return "Rupees Zero Only";
  }

  const isNegative = amount < 0;
  const absAmount = Math.abs(amount);

  const totalPaise = Math.round(absAmount * 100);
  const integerPart = Math.floor(totalPaise / 100);
  const paisePart = totalPaise % 100;

  if (integerPart === 0 && paisePart === 0) {
    return "Rupees Zero Only";
  }

  let words = "";

  if (integerPart > 0) {
    words = `Rupees ${convertNumberToWords(integerPart)}`;
    if (paisePart > 0) {
      words += ` and ${twoDigitToWords(paisePart)} Paise`;
    }
  } else if (paisePart > 0) {
    words = `${twoDigitToWords(paisePart)} Paise`;
  }

  words += " Only";

  return isNegative ? `Minus ${words}` : words;
}

// ============================================================================
// 4. PLACE OF SUPPLY (POS) & TAX SPLIT ENGINE
// ============================================================================
export interface GstTaxBreakdown {
  isInterstate: boolean;
  taxableAmount: number;
  taxRate: number;
  cgstRate: number;
  cgstAmount: number;
  sgstRate: number;
  sgstAmount: number;
  igstRate: number;
  igstAmount: number;
  totalTax: number;
  lineTotal: number;
}

export function calculateGstBreakdown(
  taxableAmount: number,
  taxRate: number,
  supplierStateCode: string,
  posStateCode: string
): GstTaxBreakdown {
  const suppCode = supplierStateCode.trim().padStart(2, "0");
  const posCode = posStateCode.trim().padStart(2, "0");
  const isInterstate = suppCode !== posCode;

  if (isInterstate) {
    // Inter-State: 100% IGST
    const igstRate = taxRate;
    const igstAmount = Math.round(taxableAmount * (igstRate / 100) * 100) / 100;
    const totalTax = igstAmount;
    const lineTotal = Math.round((taxableAmount + totalTax) * 100) / 100;

    return {
      isInterstate: true,
      taxableAmount,
      taxRate,
      cgstRate: 0,
      cgstAmount: 0,
      sgstRate: 0,
      sgstAmount: 0,
      igstRate,
      igstAmount,
      totalTax,
      lineTotal,
    };
  } else {
    // Intra-State: 50% CGST + 50% SGST
    const cgstRate = taxRate / 2;
    const sgstRate = taxRate / 2;
    const totalTax = Math.round(taxableAmount * (taxRate / 100) * 100) / 100;
    const cgstAmount = Math.round((totalTax / 2) * 100) / 100;
    const sgstAmount = Math.round((totalTax - cgstAmount) * 100) / 100;
    const lineTotal = Math.round((taxableAmount + totalTax) * 100) / 100;

    return {
      isInterstate: false,
      taxableAmount,
      taxRate,
      cgstRate,
      cgstAmount,
      sgstRate,
      sgstAmount,
      igstRate: 0,
      igstAmount: 0,
      totalTax,
      lineTotal,
    };
  }
}

export function calculateGstPosLine(input: {
  grossAmount: number;
  itemDiscount: number;
  billDiscountFactor: number;
  taxRate: number;
  cessRate: number;
  taxInclusive: boolean;
  supplierStateCode: string;
  placeOfSupplyStateCode: string;
}) {
  const netLine = Math.max(0, input.grossAmount - input.itemDiscount) * input.billDiscountFactor;
  const combinedRate = input.taxRate + input.cessRate;
  const taxableAmount = input.taxInclusive && combinedRate > 0
    ? Math.round((netLine / (1 + combinedRate / 100)) * 100) / 100
    : Math.round(netLine * 100) / 100;
  const { taxableAmount: _breakdownTaxableAmount, ...tax } = calculateGstBreakdown(taxableAmount, input.taxRate, input.supplierStateCode, input.placeOfSupplyStateCode);
  if (input.taxInclusive && combinedRate > 0) {
    const roundedGross = Math.round(netLine * 100) / 100;
    const inclusiveTax = Math.max(0, Math.round((roundedGross - taxableAmount) * 100) / 100);
    const gstTax = Math.round(inclusiveTax * input.taxRate / combinedRate * 100) / 100;
    const cessAmount = Math.round((inclusiveTax - gstTax) * 100) / 100;
    const cgstAmount = tax.isInterstate ? 0 : Math.round(gstTax / 2 * 100) / 100;
    const sgstAmount = tax.isInterstate ? 0 : Math.round((gstTax - cgstAmount) * 100) / 100;
    return {
      taxableAmount,
      cessAmount,
      ...tax,
      cgstAmount,
      sgstAmount,
      igstAmount: tax.isInterstate ? gstTax : 0,
      totalTax: gstTax,
      lineTotal: roundedGross,
    };
  }
  const cessAmount = Math.round((taxableAmount * (input.cessRate / 100)) * 100) / 100;
  const lineTotal = Math.round((taxableAmount + tax.totalTax + cessAmount) * 100) / 100;
  return { taxableAmount, cessAmount, ...tax, lineTotal };
}

// ============================================================================
// 5. COMMON HSN & SAC DIRECTORY (POPULAR INDIAN TAX SLABS)
// ============================================================================
export interface HsnSuggestion {
  code: string;
  category: string;
  description: string;
  defaultRate: number; // 0, 5, 12, 18, 28
  isService: boolean;
}

export const POPULAR_HSN_CODES: HsnSuggestion[] = [
  // IT & Electronics
  { code: "8471", category: "IT Hardware", description: "Computers, Laptops, POS Hardware & Terminals", defaultRate: 18, isService: false },
  { code: "847130", category: "IT Hardware", description: "Portable automatic data processing machines", defaultRate: 18, isService: false },
  { code: "8443", category: "Printers", description: "Thermal receipt printers, laser printers", defaultRate: 18, isService: false },
  { code: "8517", category: "Telecom", description: "Smartphones, Barcode scanners, cellular modems", defaultRate: 18, isService: false },
  // Grocery & Food
  { code: "1006", category: "Groceries", description: "Rice (packaged / branded)", defaultRate: 5, isService: false },
  { code: "0401", category: "Dairy", description: "Fresh milk and dairy products (unflavoured)", defaultRate: 0, isService: false },
  { code: "0402", category: "Dairy", description: "Packaged butter, paneer, condensed milk", defaultRate: 5, isService: false },
  { code: "0902", category: "Beverages", description: "Tea leaves, green tea, black tea", defaultRate: 5, isService: false },
  { code: "0901", category: "Beverages", description: "Coffee beans, roasted coffee powder", defaultRate: 5, isService: false },
  { code: "1905", category: "Bakery", description: "Bread, pastries, cakes, biscuits", defaultRate: 18, isService: false },
  // Apparels & Textiles
  { code: "6109", category: "Textiles", description: "T-shirts, singlets and other vests, knitted", defaultRate: 5, isService: false },
  { code: "6203", category: "Textiles", description: "Men's suits, jackets, blazers, trousers", defaultRate: 12, isService: false },
  { code: "6204", category: "Textiles", description: "Women's dresses, skirts, trousers", defaultRate: 12, isService: false },
  { code: "6403", category: "Footwear", description: "Leather footwear, sports shoes", defaultRate: 18, isService: false },
  // FMCG & Household
  { code: "3401", category: "Personal Care", description: "Soap, organic surface-active products", defaultRate: 18, isService: false },
  { code: "3306", category: "Oral Care", description: "Toothpaste, dental hygiene preparations", defaultRate: 18, isService: false },
  { code: "3004", category: "Pharma", description: "Medicaments consisting of mixed or unmixed products", defaultRate: 12, isService: false },
  // Services (SAC)
  { code: "998311", category: "IT Services", description: "Management consulting and IT support", defaultRate: 18, isService: true },
  { code: "998313", category: "Software", description: "IT infrastructure, software development", defaultRate: 18, isService: true },
  { code: "996331", category: "Restaurant", description: "Restaurant & food outlet service", defaultRate: 5, isService: true },
  { code: "997212", category: "Real Estate", description: "Commercial lease / premises rent service", defaultRate: 18, isService: true },
];

// ============================================================================
// 6. OFFICIAL GSTN PORTAL JSON EXPORTERS (GOVERNMENT SCHEMA COMPLIANT)
// ============================================================================
function csvCell(val: unknown): string {
  const s = String(val ?? "");
  const neutralized = /^[=+\-@\t\r]/.test(s) ? `'${s}` : s;
  return `"${neutralized.replace(/"/g, '""')}"`;
}

export function generateGstr1PortalJson(report: Gstr1ReportData): string {
  // Official GSTN portal JSON structure for GSTR-1 offline tool

  const r2 = (n: number) => {
    const val = Number.isFinite(n) ? n : 0;
    const rounded = Math.round(val * 100) / 100;
    return Math.abs(rounded) < 0.005 ? 0 : rounded;
  };
  const rQty = (n: number) => (Number.isFinite(n) ? Math.round(n * 1000) / 1000 : 0);
  const GST_SLABS = [0, 0.1, 0.25, 1, 1.5, 3, 5, 6, 7.5, 12, 18, 28, 40];
  const snapGstRate = (raw: number) => {
    if (!Number.isFinite(raw) || raw <= 0) return 0;
    let best = raw;
    let bestDiff = Infinity;
    for (const slab of GST_SLABS) {
      const diff = Math.abs(raw - slab);
      if (diff < bestDiff) {
        bestDiff = diff;
        best = slab;
      }
    }
    return bestDiff <= 0.25 ? best : r2(raw);
  };

  // Table 4: B2B Invoices grouped by CTIN, and Table 9B: CDNR (Registered Credit Notes)
  const b2bMap = new Map<string, any[]>();
  const cdnrMap = new Map<string, any[]>();

  for (const inv of report.b2b) {
    const isCreditNote =
      inv.invoice_type === "C" ||
      inv.invoice_type === "Credit Note" ||
      inv.invoice_value < 0 ||
      inv.taxable_value < 0;
    const datePart = (inv.invoice_date || "").split("T")[0].slice(0, 10);
    const idt = datePart.split("-").reverse().join("-"); // DD-MM-YYYY
    const pos = inv.place_of_supply.split("-")[0].padStart(2, "0");
    const absTaxable = Math.abs(inv.taxable_value);
    const absIgst = Math.abs(inv.igst_amount);
    const absCgst = Math.abs(inv.cgst_amount);
    const absSgst = Math.abs(inv.sgst_amount);
    const absCess = Math.abs(inv.cess_amount);
    const taxRate = absTaxable > 0
      ? snapGstRate(((absIgst + absCgst + absSgst) / absTaxable) * 100)
      : 0;

    const itms = inv.rate_items?.length
      ? inv.rate_items.map((sl, idx) => ({
          num: idx + 1,
          itm_det: {
            txval: r2(Math.abs(sl.taxable_value)),
            rt: r2(sl.tax_rate),
            iamt: r2(Math.abs(sl.igst_amount)),
            camt: r2(Math.abs(sl.cgst_amount)),
            samt: r2(Math.abs(sl.sgst_amount)),
            csamt: r2(Math.abs(sl.cess_amount)),
          },
        }))
      : [
          {
            num: 1,
            itm_det: {
              txval: r2(absTaxable),
              rt: taxRate,
              iamt: r2(absIgst),
              camt: r2(absCgst),
              samt: r2(absSgst),
              csamt: r2(absCess),
            },
          },
        ];

    const upperType = (inv.invoice_type || "").toUpperCase();
    const portalInvType = upperType.includes("SEWP")
      ? "SEWP"
      : upperType.includes("SEWOP")
        ? "SEWOP"
        : "R";

    if (isCreditNote) {
      const ntList = cdnrMap.get(inv.customer_gstin) || [];
      ntList.push({
        ntty: "C",
        nt_num: inv.invoice_number,
        nt_dt: idt,
        val: r2(Math.abs(inv.invoice_value)),
        pos,
        rchrg: inv.reverse_charge,
        inv_typ: portalInvType,
        p_gst: "N",
        itms,
      });
      cdnrMap.set(inv.customer_gstin, ntList);
    } else {
      const list = b2bMap.get(inv.customer_gstin) || [];
      list.push({
        inum: inv.invoice_number,
        idt,
        val: r2(inv.invoice_value),
        pos,
        rchrg: inv.reverse_charge,
        inv_typ: portalInvType,
        itms,
      });
      b2bMap.set(inv.customer_gstin, list);
    }
  }

  const b2bFormatted = Array.from(b2bMap.entries()).map(([ctin, invList]) => ({
    ctin,
    inv: invList,
  }));
  const cdnrFormatted = Array.from(cdnrMap.entries()).map(([ctin, ntList]) => ({
    ctin,
    nt: ntList,
  }));

  // Table 5: B2CL Large Invoices grouped by POS, and Table 9B: CDNUR
  const b2clMap = new Map<string, any[]>();
  const cdnurFormatted: any[] = [];
  for (const inv of report.b2cl) {
    const posCode = inv.place_of_supply.split("-")[0].padStart(2, "0");
    const isCreditNote = inv.invoice_value < 0 || inv.taxable_value < 0;
    const datePart = (inv.invoice_date || "").split("T")[0].slice(0, 10);
    const idt = datePart.split("-").reverse().join("-");
    const absTaxable = Math.abs(inv.taxable_value);
    const absIgst = Math.abs(inv.igst_amount);
    const absCgst = Math.abs(inv.cgst_amount);
    const absSgst = Math.abs(inv.sgst_amount);
    const absCess = Math.abs(inv.cess_amount);
    const taxRate = absTaxable > 0
      ? snapGstRate(((absIgst + absCgst + absSgst) / absTaxable) * 100)
      : 0;

    const itms = inv.rate_items?.length
      ? inv.rate_items.map((sl, idx) => ({
        num: idx + 1,
        itm_det: {
          txval: r2(Math.abs(sl.taxable_value)),
          rt: r2(sl.tax_rate),
          iamt: r2(Math.abs(sl.igst_amount)),
          csamt: r2(Math.abs(sl.cess_amount)),
        },
      }))
      : [{ num: 1, itm_det: { txval: r2(absTaxable), rt: taxRate, iamt: r2(absIgst), csamt: r2(absCess) } }];

    if (isCreditNote) {
      cdnurFormatted.push({
        typ: "B2CL",
        ntty: "C",
        nt_num: inv.invoice_number,
        nt_dt: idt,
        val: r2(Math.abs(inv.invoice_value)),
        pos: posCode,
        p_gst: "N",
        itms,
      });
    } else {
      const list = b2clMap.get(posCode) || [];
      list.push({
        inum: inv.invoice_number,
        idt,
        val: r2(inv.invoice_value),
        itms,
      });
      b2clMap.set(posCode, list);
    }
  }

  const b2clFormatted = Array.from(b2clMap.entries()).map(([pos, invList]) => ({
    pos,
    inv: invList,
  }));

  // Table 7: B2CS Small Supplies with accurate INTRA vs INTER supply type
  const supplierStateCode = (report.gstin || "").trim().length >= 2 ? report.gstin.trim().substring(0, 2) : "";
  const b2csFormatted = report.b2cs.map((item) => {
    const posCode = item.place_of_supply.split("-")[0].padStart(2, "0");
    const isInter = supplierStateCode ? posCode !== supplierStateCode : item.igst_amount > 0;
    return {
      sply_ty: isInter ? "INTER" : "INTRA",
      pos: posCode,
      typ: "OE",
      rt: r2(item.tax_rate),
      txval: r2(item.taxable_value),
      iamt: r2(item.igst_amount),
      camt: r2(item.cgst_amount),
      samt: r2(item.sgst_amount),
      csamt: r2(item.cess_amount),
    };
  });

  const normalizeUqc = (raw?: string | null, isService?: boolean): string => {
    const u = (raw || "").trim().toUpperCase();
    if (isService || u === "JOB" || u === "SRV" || u === "SERVICE") return "NA";
    switch (u) {
      case "KG": case "KILO": case "KILOS": case "KILOGRAM": return "KGS";
      case "G": case "GM": case "GRAM": return "GMS";
      case "L": case "LT": case "LTR": case "LITRE": case "LITER": return "LTR";
      case "ML": case "MILLILITRE": return "MLT";
      case "M": case "MTR": case "METER": return "MTR";
      case "PC": case "PIECE": case "PIECES": case "EA": case "EACH": return "PCS";
      case "PK": case "PKT": case "PACK": case "PACKET": return "PAC";
      case "BX": case "BOXES": return "BOX";
      case "DZ": case "DOZEN": return "DOZ";
      case "NO": case "NOS": case "NUM": case "NUMBER": return "NOS";
      case "PR": case "PAIR": case "PAIRS": return "PRS";
      case "ST": case "SETS": return "SET";
      case "BT": case "BTL": case "BOTTLE": return "BTL";
      case "BAG": case "BAGS": return "BAG";
      case "ROL": case "ROLL": case "ROLLS": return "ROL";
      case "NA": case "N/A": return "NA";
      default: return u || "OTH";
    }
  };
  const mapHsnRow = (h: Gstr1ReportData["hsn_summary"][number], idx: number) => {
    const uqc = normalizeUqc(h.uqc, (h.hsn_code || "").trim().startsWith("99"));
    return {
      num: idx + 1,
      hsn_sc: h.hsn_code,
      desc: h.description,
      uqc,
      rt: r2(h.tax_rate ?? 0),
      qty: uqc === "NA" ? 0 : rQty(h.total_quantity),
      val: r2(h.total_value),
      txval: r2(h.taxable_value),
      iamt: r2(h.igst_amount),
      camt: r2(h.cgst_amount),
      samt: r2(h.sgst_amount),
      csamt: r2(h.cess_amount),
    };
  };
  const hsnB2b = report.hsn_summary.filter((h) => h.supply_type === "B2B").map(mapHsnRow);
  const hsnB2c = report.hsn_summary.filter((h) => h.supply_type !== "B2B").map(mapHsnRow);
  const fpMonth = parseInt((report.fp || "").slice(0, 2), 10);
  const fpYear = parseInt((report.fp || "").slice(2, 6), 10);
  const isSplitHsnPeriod =
    Number.isFinite(fpYear) &&
    Number.isFinite(fpMonth) &&
    (fpYear > 2025 || (fpYear === 2025 && fpMonth >= 5));

  const legacyHsnMap = new Map<string, Gstr1ReportData["hsn_summary"][number]>();
  if (!isSplitHsnPeriod) {
    for (const h of report.hsn_summary) {
      const key = `${h.hsn_code}|${h.uqc || "PCS"}|${Math.round((h.tax_rate ?? 0) * 100)}`;
      const existing = legacyHsnMap.get(key);
      if (existing) {
        existing.total_quantity += h.total_quantity;
        existing.total_value += h.total_value;
        existing.taxable_value += h.taxable_value;
        existing.igst_amount += h.igst_amount;
        existing.cgst_amount += h.cgst_amount;
        existing.sgst_amount += h.sgst_amount;
        existing.cess_amount += h.cess_amount;
      } else {
        legacyHsnMap.set(key, { ...h });
      }
    }
  }

  const hsnFormatted = isSplitHsnPeriod
    ? {
        ...(hsnB2b.length > 0 ? { hsn_b2b: hsnB2b } : {}),
        ...(hsnB2c.length > 0 ? { hsn_b2c: hsnB2c } : {}),
      }
    : {
        data: Array.from(legacyHsnMap.values()).map(mapHsnRow),
      };

  const nilIntraB2b = r2((report as any).nil_exempt_intrab2b ?? 0);
  const nilInterB2b = r2((report as any).nil_exempt_interb2b ?? 0);
  const nilIntra = r2((report as any).nil_exempt_intrab2c ?? report.nil_exempt_intra ?? 0);
  const nilInter = r2((report as any).nil_exempt_interb2c ?? report.nil_exempt_inter ?? 0);
  const ngsupIntraB2b = r2((report as any).ngsup_intrab2b ?? 0);
  const ngsupInterB2b = r2((report as any).ngsup_interb2b ?? 0);
  const ngsupIntra = r2((report as any).ngsup_intrab2c ?? 0);
  const ngsupInter = r2((report as any).ngsup_interb2c ?? 0);
  const nilRows = [
    ...(nilIntraB2b > 0 || ngsupIntraB2b > 0
      ? [{ sply_ty: "INTRAB2B", nil_amt: nilIntraB2b, expt_amt: 0, ngsup_amt: ngsupIntraB2b }]
      : []),
    ...(nilInterB2b > 0 || ngsupInterB2b > 0
      ? [{ sply_ty: "INTERB2B", nil_amt: nilInterB2b, expt_amt: 0, ngsup_amt: ngsupInterB2b }]
      : []),
    ...(nilIntra > 0 || ngsupIntra > 0
      ? [{ sply_ty: "INTRAB2C", nil_amt: nilIntra, expt_amt: 0, ngsup_amt: ngsupIntra }]
      : []),
    ...(nilInter > 0 || ngsupInter > 0
      ? [{ sply_ty: "INTERB2C", nil_amt: nilInter, expt_amt: 0, ngsup_amt: ngsupInter }]
      : []),
  ];
  const nilFormatted = nilRows.length > 0 ? { inv: nilRows } : undefined;

  const docGroups = new Map<number, { doc_num: number; doc_typ: string; docs: any[] }>();
  for (const d of report.doc_summary) {
    if (!d || d.total_count <= 0 || d.from_serial === "N/A") continue;
    const explicitDocNum = Number((d as any).doc_num);
    if ((d as any).doc_num !== undefined && explicitDocNum === 0) continue; // skip inward purchase returns from Table 13 outward doc_issue
    const lowerType = (d.doc_type || "").toLowerCase();
    if (lowerType.includes("purchase return")) continue;
    const isCredit = explicitDocNum === 5 || lowerType.includes("credit");
    const isDebit = explicitDocNum === 4 || lowerType.includes("debit");
    const docNum = isCredit ? 5 : isDebit ? 4 : 1;
    const docTyp = isCredit
      ? "Credit Note"
      : isDebit
        ? "Debit Note"
        : "Invoices for outward supply";
    const group = docGroups.get(docNum) || { doc_num: docNum, doc_typ: docTyp, docs: [] };
    group.docs.push({
      num: group.docs.length + 1,
      from: d.from_serial,
      to: d.to_serial,
      totnum: d.total_count,
      cancel: d.cancelled_count,
      net_issue: d.net_count,
    });
    docGroups.set(docNum, group);
  }

  const expGroups = new Map<string, any[]>();
  for (const inv of report.exports ?? []) {
    const isCreditNote = inv.invoice_value < 0 || inv.taxable_value < 0;
    const isWpay = Math.abs(inv.igst_amount) > 0.001;
    const expTyp = isWpay ? "WPAY" : "WOPAY";
    const datePart = (inv.invoice_date || "").split("T")[0].slice(0, 10);
    const idt = datePart.split("-").reverse().join("-");
    const itms = inv.rate_items?.length
      ? inv.rate_items.map((sl, idx) => ({
          ...(isCreditNote
            ? { num: idx + 1, itm_det: { txval: r2(Math.abs(sl.taxable_value)), rt: r2(sl.tax_rate), iamt: r2(Math.abs(sl.igst_amount)), camt: 0, samt: 0, csamt: r2(Math.abs(sl.cess_amount)) } }
            : { txval: r2(Math.abs(sl.taxable_value)), rt: r2(sl.tax_rate), iamt: r2(Math.abs(sl.igst_amount)), csamt: r2(Math.abs(sl.cess_amount)) }),
        }))
      : [
          isCreditNote
            ? {
                num: 1,
                itm_det: {
                  txval: r2(Math.abs(inv.taxable_value)),
                  rt: Math.abs(inv.taxable_value) > 0 ? snapGstRate((Math.abs(inv.igst_amount) / Math.abs(inv.taxable_value)) * 100) : 0,
                  iamt: r2(Math.abs(inv.igst_amount)),
                  camt: 0,
                  samt: 0,
                  csamt: r2(Math.abs(inv.cess_amount)),
                },
              }
            : {
                txval: r2(Math.abs(inv.taxable_value)),
                rt: inv.taxable_value > 0 ? snapGstRate((Math.abs(inv.igst_amount) / Math.abs(inv.taxable_value)) * 100) : 0,
                iamt: r2(Math.abs(inv.igst_amount)),
                csamt: r2(Math.abs(inv.cess_amount)),
              },
        ];
    if (isCreditNote) {
      cdnurFormatted.push({
        typ: isWpay ? "EXPWP" : "EXPWOP",
        ntty: "C",
        nt_num: inv.invoice_number,
        nt_dt: idt,
        val: r2(Math.abs(inv.invoice_value)),
        p_gst: "N",
        itms,
      });
    } else {
      const list = expGroups.get(expTyp) || [];
      list.push({
        inum: inv.invoice_number,
        idt,
        val: r2(Math.abs(inv.invoice_value)),
        itms,
      });
      expGroups.set(expTyp, list);
    }
  }
  const expFormatted = Array.from(expGroups.entries()).map(([exp_typ, inv]) => ({
    exp_typ,
    inv,
  }));

  const portalPayload: Record<string, any> = {
    gstin: report.gstin,
    fp: report.fp,
    version: "GST3.2.1",
    hash: "hash",
    gt: Math.round((report.prev_fy_turnover ?? report.total_turnover) * 100) / 100,
    cur_gt: Math.round((report.cur_fy_turnover ?? report.total_turnover) * 100) / 100,
    b2b: b2bFormatted,
    b2cl: b2clFormatted,
    b2cs: b2csFormatted,
    ...(expFormatted.length > 0 ? { exp: expFormatted } : {}),
    ...(nilFormatted ? { nil: nilFormatted } : {}),
    ...(cdnrFormatted.length > 0 ? { cdnr: cdnrFormatted } : {}),
    ...(cdnurFormatted.length > 0 ? { cdnur: cdnurFormatted } : {}),
    hsn: hsnFormatted,
    ...(docGroups.size > 0
      ? {
          doc_issue: {
            doc_det: Array.from(docGroups.values()).sort((a, b) => a.doc_num - b.doc_num),
          },
        }
      : {}),
  };

  return JSON.stringify(portalPayload, null, 2);
}

export function generateGstr1Csv(report: Gstr1ReportData): string {
  const lines: string[] = [];
  lines.push([csvCell("GSTR-1 AUDIT REPORT"), csvCell(`GSTIN: ${report.gstin}`), csvCell(`Legal Name: ${report.legal_name}`), csvCell(`Period: ${report.fp}`)].join(","));
  lines.push([csvCell(`Period Start: ${report.start_date}`), csvCell(`Period End: ${report.end_date}`), csvCell(`Turnover: ₹${report.total_turnover.toFixed(2)}`), csvCell(`Taxable: ₹${report.total_taxable.toFixed(2)}`)].join(","));
  lines.push("");

  // Table 4: B2B
  lines.push("--- TABLE 4: B2B TAX INVOICES (REGISTERED RECIPIENTS) ---");
  lines.push("GSTIN of Recipient,Receiver Name,Invoice Number,Invoice Date,Invoice Value,Place Of Supply,Reverse Charge,Invoice Type,Taxable Value,IGST Amount,CGST Amount,SGST Amount,Cess Amount");
  for (const b of report.b2b) {
    lines.push(
      [
        csvCell(b.customer_gstin),
        csvCell(b.customer_name),
        csvCell(b.invoice_number),
        csvCell(b.invoice_date),
        b.invoice_value.toFixed(2),
        csvCell(b.place_of_supply),
        csvCell(b.reverse_charge),
        csvCell(b.invoice_type),
        b.taxable_value.toFixed(2),
        b.igst_amount.toFixed(2),
        b.cgst_amount.toFixed(2),
        b.sgst_amount.toFixed(2),
        b.cess_amount.toFixed(2),
      ].join(",")
    );
  }
  lines.push("");

  // Table 5: B2CL
  lines.push("--- TABLE 5: B2CL LARGE INVOICES (UNREGISTERED INTER-STATE) ---");
  lines.push("Invoice Number,Invoice Date,Invoice Value,Place Of Supply,Taxable Value,IGST Amount,Cess Amount");
  for (const l of report.b2cl) {
    lines.push(
      [
        csvCell(l.invoice_number),
        csvCell(l.invoice_date),
        l.invoice_value.toFixed(2),
        csvCell(l.place_of_supply),
        l.taxable_value.toFixed(2),
        l.igst_amount.toFixed(2),
        l.cess_amount.toFixed(2),
      ].join(",")
    );
  }
  lines.push("");

  // Table 7: B2CS
  lines.push("--- TABLE 7: B2CS CONSUMER SMALL SUPPLIES ---");
  lines.push("Place of Supply,Rate (%),Taxable Value,IGST Amount,CGST Amount,SGST Amount,Cess Amount");
  for (const c of report.b2cs) {
    lines.push(
      [
        csvCell(c.place_of_supply),
        `${c.tax_rate}%`,
        c.taxable_value.toFixed(2),
        c.igst_amount.toFixed(2),
        c.cgst_amount.toFixed(2),
        c.sgst_amount.toFixed(2),
        c.cess_amount.toFixed(2),
      ].join(",")
    );
  }
  lines.push("");

  // Table 12: HSN
  lines.push("--- TABLE 12: HSN SUMMARY OF OUTWARD SUPPLIES ---");
  lines.push("HSN Code,Description,UQC,Total Quantity,Total Value,Taxable Value,IGST Amount,CGST Amount,SGST Amount,Cess Amount");
  for (const h of report.hsn_summary) {
    lines.push(
      [
        csvCell(h.hsn_code),
        csvCell(h.description),
        csvCell(h.uqc),
        h.total_quantity,
        h.total_value.toFixed(2),
        h.taxable_value.toFixed(2),
        h.igst_amount.toFixed(2),
        h.cgst_amount.toFixed(2),
        h.sgst_amount.toFixed(2),
        h.cess_amount.toFixed(2),
      ].join(",")
    );
  }

  return lines.join("\n");
}

export function generateGstr3bCsv(report: Gstr3bReportData): string {
  const lines: string[] = [];
  lines.push([csvCell("GSTR-3B MONTHLY SUMMARY RETURN"), csvCell(`GSTIN: ${report.gstin}`), csvCell(`Legal Name: ${report.legal_name}`), csvCell(`Period: ${report.fp}`)].join(","));
  lines.push([csvCell(`Period Start: ${report.start_date}`), csvCell(`Period End: ${report.end_date}`)].join(","));
  lines.push("");
  lines.push("--- 3.1 DETAILS OF OUTWARD SUPPLIES & INWARD LIABLE TO REVERSE CHARGE ---");
  lines.push("Nature of Supplies,Total Taxable Value,Integrated Tax,Central Tax,State/UT Tax,Cess");
  lines.push(
    `"(a) Outward Taxable Supplies",${report.table31.outward_taxable_value.toFixed(2)},${report.table31.outward_igst.toFixed(2)},${report.table31.outward_cgst.toFixed(2)},${report.table31.outward_sgst.toFixed(2)},${report.table31.outward_cess.toFixed(2)}`
  );
  lines.push(
    `"(b) Zero Rated Supplies",${report.table31.zero_rated_taxable.toFixed(2)},${(report.table31.zero_rated_igst || 0).toFixed(2)},0.00,0.00,${(report.table31.zero_rated_cess || 0).toFixed(2)}`
  );
  lines.push(
    `"(c) Nil Rated / Exempted Supplies",${report.table31.nil_exempt_taxable.toFixed(2)},0.00,0.00,0.00,0.00`
  );
  lines.push(
    `"(d) Inward Supplies Liable to Reverse Charge (RCM)",${report.table31.reverse_charge_taxable.toFixed(2)},${(report.table31.reverse_charge_igst || 0).toFixed(2)},${(report.table31.reverse_charge_cgst || 0).toFixed(2)},${(report.table31.reverse_charge_sgst || 0).toFixed(2)},${(report.table31.reverse_charge_cess || 0).toFixed(2)}`
  );
  lines.push("");
  lines.push("--- 4. ELIGIBLE INPUT TAX CREDIT (ITC) ---");
  lines.push("Details,Integrated Tax,Central Tax,State/UT Tax,Cess");
  const rcmIgst = report.table4_itc.rcm_itc_igst || 0;
  const rcmCgst = report.table4_itc.rcm_itc_cgst || 0;
  const rcmSgst = report.table4_itc.rcm_itc_sgst || 0;
  const rcmCess = report.table4_itc.rcm_itc_cess || 0;
  const grossIgst = report.table4_itc.gross_itc_igst ?? report.table4_itc.itc_igst;
  const grossCgst = report.table4_itc.gross_itc_cgst ?? report.table4_itc.itc_cgst;
  const grossSgst = report.table4_itc.gross_itc_sgst ?? report.table4_itc.itc_sgst;
  const grossCess = report.table4_itc.gross_itc_cess ?? report.table4_itc.itc_cess;
  const otherIgst = Math.max(0, grossIgst - rcmIgst);
  const otherCgst = Math.max(0, grossCgst - rcmCgst);
  const otherSgst = Math.max(0, grossSgst - rcmSgst);
  const otherCess = Math.max(0, grossCess - rcmCess);
  lines.push(
    `"(A)(3) Inward Supplies Liable to Reverse Charge (RCM)",${rcmIgst.toFixed(2)},${rcmCgst.toFixed(2)},${rcmSgst.toFixed(2)},${rcmCess.toFixed(2)}`
  );
  lines.push(
    `"(A)(5) All Other ITC",${otherIgst.toFixed(2)},${otherCgst.toFixed(2)},${otherSgst.toFixed(2)},${otherCess.toFixed(2)}`
  );
  const ineligIgst = report.table4_itc.ineligible_igst ?? report.table4_itc.itc_ineligible;
  const ineligCgst = report.table4_itc.ineligible_cgst ?? 0;
  const ineligSgst = report.table4_itc.ineligible_sgst ?? 0;
  const ineligCess = report.table4_itc.ineligible_cess ?? 0;
  const revIgst = report.table4_itc.dn_reversal_igst ?? report.table4_itc.itc_reversal_igst ?? 0;
  const revCgst = report.table4_itc.dn_reversal_cgst ?? report.table4_itc.itc_reversal_cgst ?? 0;
  const revSgst = report.table4_itc.dn_reversal_sgst ?? report.table4_itc.itc_reversal_sgst ?? 0;
  const revCess = report.table4_itc.dn_reversal_cess ?? report.table4_itc.itc_reversal_cess ?? 0;
  lines.push(
    `"(B) ITC Reversed (Debit Notes / Returns)",${revIgst.toFixed(2)},${revCgst.toFixed(2)},${revSgst.toFixed(2)},${revCess.toFixed(2)}`
  );
  lines.push(
    `"(C) Net ITC Available (A - B)",${report.table4_itc.itc_igst.toFixed(2)},${report.table4_itc.itc_cgst.toFixed(2)},${report.table4_itc.itc_sgst.toFixed(2)},${report.table4_itc.itc_cess.toFixed(2)}`
  );
  lines.push(
    `"(D) Ineligible ITC",${ineligIgst.toFixed(2)},${ineligCgst.toFixed(2)},${ineligSgst.toFixed(2)},${ineligCess.toFixed(2)}`
  );
  lines.push("");
  lines.push("--- 6.1 PAYMENT OF TAX SUMMARY ---");
  lines.push("Description,Integrated Tax,Central Tax,State/UT Tax,Cess,Total");
  const liabIgst = report.table31.outward_igst + (report.table31.zero_rated_igst || 0) + Math.max(0, report.table31.reverse_charge_igst || 0) + revIgst;
  const liabCgst = report.table31.outward_cgst + Math.max(0, report.table31.reverse_charge_cgst || 0) + revCgst;
  const liabSgst = report.table31.outward_sgst + Math.max(0, report.table31.reverse_charge_sgst || 0) + revSgst;
  const liabCess = report.table31.outward_cess + (report.table31.zero_rated_cess || 0) + Math.max(0, report.table31.reverse_charge_cess || 0) + revCess;
  lines.push(`"Total Tax Liability (Outward + RCM + 4B)",${liabIgst.toFixed(2)},${liabCgst.toFixed(2)},${liabSgst.toFixed(2)},${liabCess.toFixed(2)},${report.total_tax_payable.toFixed(2)}`);
  lines.push(`"Total Input Tax Credit (ITC)",${report.table4_itc.itc_igst.toFixed(2)},${report.table4_itc.itc_cgst.toFixed(2)},${report.table4_itc.itc_sgst.toFixed(2)},${report.table4_itc.itc_cess.toFixed(2)},${report.total_itc_available.toFixed(2)}`);
  lines.push(`"Net Cash Tax Payable",${report.net_igst_payable.toFixed(2)},${report.net_cgst_payable.toFixed(2)},${report.net_sgst_payable.toFixed(2)},${report.net_cess_payable.toFixed(2)},${report.net_cash_payable.toFixed(2)}`);

  return lines.join("\n");
}

/** Generate GSTR-3B JSON summary compatible with GST Portal review. */
export function generateGstr3bPortalJson(report: Gstr3bReportData): string {
  const t31 = report.table31;
  const t4 = report.table4_itc;
  const rcmI = t4.rcm_itc_igst ?? 0;
  const rcmC = t4.rcm_itc_cgst ?? 0;
  const rcmS = t4.rcm_itc_sgst ?? 0;
  const rcmCs = t4.rcm_itc_cess ?? 0;
  const grossI = t4.gross_itc_igst ?? t4.itc_igst;
  const grossC = t4.gross_itc_cgst ?? t4.itc_cgst;
  const grossS = t4.gross_itc_sgst ?? t4.itc_sgst;
  const grossCs = t4.gross_itc_cess ?? t4.itc_cess;
  const revI = t4.dn_reversal_igst ?? t4.itc_reversal_igst ?? 0;
  const revC = t4.dn_reversal_cgst ?? t4.itc_reversal_cgst ?? 0;
  const revS = t4.dn_reversal_sgst ?? t4.itc_reversal_sgst ?? 0;
  const revCs = t4.dn_reversal_cess ?? t4.itc_reversal_cess ?? 0;
  const r2 = (n: number) => Math.round(n * 100) / 100;

  return JSON.stringify(
    {
      gstin: report.gstin,
      ret_period: report.fp,
      sup_details: {
        osup_det: {
          txval: r2(t31.outward_taxable_value),
          iamt: r2(t31.outward_igst),
          camt: r2(t31.outward_cgst),
          samt: r2(t31.outward_sgst),
          csamt: r2(t31.outward_cess),
        },
        osup_zero: {
          txval: r2(t31.zero_rated_taxable),
          iamt: r2(t31.zero_rated_igst ?? 0),
          csamt: r2(t31.zero_rated_cess ?? 0),
        },
        osup_nil_exmp: { txval: r2(t31.nil_exempt_taxable) },
        isup_rev: {
          txval: r2(t31.reverse_charge_taxable),
          iamt: r2(t31.reverse_charge_igst ?? 0),
          camt: r2(t31.reverse_charge_cgst ?? 0),
          samt: r2(t31.reverse_charge_sgst ?? 0),
          csamt: r2(t31.reverse_charge_cess ?? 0),
        },
        osup_nongst: { txval: r2(t31.non_gst_taxable ?? 0) },
      },
      inter_sup: {
        unreg_details: ((report as any).table32_unreg_details ?? report.table32 ?? []).map((r: any) => ({
          pos: String(r.place_of_supply || "").slice(0, 2),
          txval: r2(r.taxable_value || 0),
          iamt: r2(r.igst_amount || 0),
        })),
        comp_details: ((report as any).table32_comp_details ?? []).map((r: any) => ({
          pos: String(r.place_of_supply || "").slice(0, 2),
          txval: r2(r.taxable_value || 0),
          iamt: r2(r.igst_amount || 0),
        })),
        uin_details: ((report as any).table32_uin_details ?? []).map((r: any) => ({
          pos: String(r.place_of_supply || "").slice(0, 2),
          txval: r2(r.taxable_value || 0),
          iamt: r2(r.igst_amount || 0),
        })),
      },
      itc_elg: {
        itc_avl: [
          { ty: "IMPG", iamt: r2(t4.impg_igst ?? 0), camt: 0, samt: 0, csamt: r2(t4.impg_cess ?? 0) },
          { ty: "IMPS", iamt: r2(t4.imps_igst ?? 0), camt: 0, samt: 0, csamt: r2(t4.imps_cess ?? 0) },
          { ty: "ISRC", iamt: r2(rcmI), camt: r2(rcmC), samt: r2(rcmS), csamt: r2(rcmCs) },
          { ty: "ISD", iamt: r2(t4.isd_igst ?? 0), camt: r2(t4.isd_cgst ?? 0), samt: r2(t4.isd_sgst ?? 0), csamt: r2(t4.isd_cess ?? 0) },
          {
            ty: "OTH",
            iamt: r2(Math.max(0, grossI - rcmI - (t4.impg_igst ?? 0) - (t4.imps_igst ?? 0) - (t4.isd_igst ?? 0))),
            camt: r2(Math.max(0, grossC - rcmC - (t4.isd_cgst ?? 0))),
            samt: r2(Math.max(0, grossS - rcmS - (t4.isd_sgst ?? 0))),
            csamt: r2(Math.max(0, grossCs - rcmCs - (t4.impg_cess ?? 0) - (t4.imps_cess ?? 0) - (t4.isd_cess ?? 0))),
          },
        ],
        itc_rev: [
          { ty: "RUL", iamt: r2(t4.rule_reversal_igst ?? 0), camt: r2(t4.rule_reversal_cgst ?? 0), samt: r2(t4.rule_reversal_sgst ?? 0), csamt: r2(t4.rule_reversal_cess ?? 0) },
          { ty: "OTH", iamt: r2(revI), camt: r2(revC), samt: r2(revS), csamt: r2(revCs) },
        ],
        itc_inelg: [
          {
            ty: "RUL",
            iamt: r2(t4.itc_inelg_igst ?? t4.ineligible_igst ?? t4.itc_ineligible ?? 0),
            camt: r2(t4.itc_inelg_cgst ?? t4.ineligible_cgst ?? 0),
            samt: r2(t4.itc_inelg_sgst ?? t4.ineligible_sgst ?? 0),
            csamt: r2(t4.itc_inelg_cess ?? t4.ineligible_cess ?? 0),
          },
          { ty: "OTH", iamt: 0, camt: 0, samt: 0, csamt: 0 },
        ],
        itc_net: {
          iamt: r2(t4.itc_igst),
          camt: r2(t4.itc_cgst),
          samt: r2(t4.itc_sgst),
          csamt: r2(t4.itc_cess),
        },
      },
      inward_sup: {
        isup_details: [
          {
            ty: "GST",
            inter: r2(report.table5_exempt_inward?.exempt_nil_comp_inter ?? 0),
            intra: r2(report.table5_exempt_inward?.exempt_nil_comp_intra ?? 0),
          },
          {
            ty: "NONGST",
            inter: r2(report.table5_exempt_inward?.non_gst_inter ?? 0),
            intra: r2(report.table5_exempt_inward?.non_gst_intra ?? 0),
          },
        ],
      },
      tx_pmt: (() => {
        const t61 = report.table61;
        const cashI = r2(t61?.cash_paid_igst ?? report.net_igst_payable);
        const cashC = r2(t61?.cash_paid_cgst ?? report.net_cgst_payable);
        const cashS = r2(t61?.cash_paid_sgst ?? report.net_sgst_payable);
        const cashCs = r2(t61?.cash_paid_cess ?? report.net_cess_payable);
        const iPdi = r2(t61?.igst_to_igst ?? 0);
        const iPdc = r2(t61?.igst_to_cgst ?? 0);
        const iPds = r2(t61?.igst_to_sgst ?? 0);
        const cPdi = r2(t61?.cgst_to_igst ?? 0);
        const cPdc = r2(t61?.cgst_to_cgst ?? 0);
        const sPdi = r2(t61?.sgst_to_igst ?? 0);
        const sPds = r2(t61?.sgst_to_sgst ?? 0);
        const csPdcs = r2(t61?.cess_to_cess ?? 0);
        return {
          tx_py: [
            {
              trans_typ: 30002,
              liab_ldg_id: 0,
              igst: { tx: r2(cashI + iPdi + cPdi + sPdi), intr: 0, fee: 0 },
              cgst: { tx: r2(cashC + iPdc + cPdc), intr: 0, fee: 0 },
              sgst: { tx: r2(cashS + iPds + sPds), intr: 0, fee: 0 },
              cess: { tx: r2(cashCs + csPdcs), intr: 0, fee: 0 },
            },
          ],
          pdcash: [
            {
              liab_ldg_id: 0,
              trans_typ: 30002,
              ipd: cashI,
              cpd: cashC,
              spd: cashS,
              cspd: cashCs,
              i_intrpd: 0,
              c_intrpd: 0,
              s_intrpd: 0,
              cs_intrpd: 0,
              c_lfeepd: 0,
              s_lfeepd: 0,
            },
          ],
          pditc: {
            liab_ldg_id: 0,
            trans_typ: 30002,
            i_pdi: iPdi,
            i_pdc: iPdc,
            i_pds: iPds,
            c_pdi: cPdi,
            c_pdc: cPdc,
            s_pdi: sPdi,
            s_pds: sPds,
            cs_pdcs: csPdcs,
          },
        };
      })(),
    },
    null,
    2
  );
}
