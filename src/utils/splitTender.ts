export interface SplitTenderState {
  cash: string;
  card: string;
}

export interface SplitTenderValidation {
  cashAmount: number;
  cardAmount: number;
  combinedTotal: number;
  remaining: number;
  isValid: boolean;
  error: string | null;
}

/**
 * Rounds currency figures accurately to 2 decimal places across all currencies
 * (avoids JS floating point drift like 180 - 100.00 = 79.99999999999999).
 */
export function roundCurrency(value: number, decimals: number = 2): number {
  if (!Number.isFinite(value)) return 0;
  const factor = Math.pow(10, decimals);
  return Math.round((value + Number.EPSILON) * factor) / factor;
}

/**
 * Parses a numeric tender input cleanly; returns null if empty or non-numeric.
 */
function parseTenderInput(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const num = Number(trimmed);
  return Number.isFinite(num) ? num : NaN;
}

/**
 * Initializes a balanced default split for a given bill total.
 */
export function createInitialSplit(totalAmount: number, decimals: number = 2): SplitTenderState {
  const total = Math.max(0, roundCurrency(totalAmount, decimals));
  if (total <= 0) {
    return { cash: (0).toFixed(decimals), card: (0).toFixed(decimals) };
  }
  const halfCash = roundCurrency(total / 2, decimals);
  const remainderCard = roundCurrency(total - halfCash, decimals);
  return {
    cash: halfCash.toFixed(decimals),
    card: remainderCard.toFixed(decimals),
  };
}

/**
 * Updates one tender side (cash or card) and automatically calculates and feeds
 * the exact remaining balance into the opposite tender field (when 0 <= val <= total).
 * Accepts empty string while editing so users can clear & retype smoothly.
 */
export function calculateCounterSplit(
  editedSide: "cash" | "card",
  rawValue: string,
  totalAmount: number,
  decimals: number = 2
): SplitTenderState {
  const total = Math.max(0, roundCurrency(totalAmount, decimals));
  const sanitized =
    decimals === 0 ? rawValue.replace(/[^0-9]/g, "") : rawValue.replace(/[^0-9.]/g, "");
  const dotParts = sanitized.split(".");
  const normalizedInput =
    dotParts.length > 2
      ? `${dotParts[0]}.${dotParts.slice(1).join("")}`
      : sanitized;

  if (!normalizedInput) {
    return editedSide === "cash"
      ? { cash: "", card: total.toFixed(decimals) }
      : { cash: total.toFixed(decimals), card: "" };
  }

  const parsed = parseTenderInput(normalizedInput);
  if (parsed === null || Number.isNaN(parsed)) {
    return editedSide === "cash"
      ? { cash: normalizedInput, card: total.toFixed(decimals) }
      : { cash: total.toFixed(decimals), card: normalizedInput };
  }

  if (parsed < 0) {
    return editedSide === "cash"
      ? { cash: (0).toFixed(decimals), card: total.toFixed(decimals) }
      : { cash: total.toFixed(decimals), card: (0).toFixed(decimals) };
  }

  const bounded = roundCurrency(Math.min(total, parsed), decimals);
  const counter = roundCurrency(Math.max(0, total - bounded), decimals);

  // Keep raw normalizedInput if within valid range so user can type decimals like "80." smoothly
  const preservedInput = parsed <= total ? normalizedInput : normalizedInput;

  return editedSide === "cash"
    ? { cash: preservedInput, card: counter.toFixed(decimals) }
    : { cash: counter.toFixed(decimals), card: preservedInput };
}

/**
 * Validates that Cash + Card equals Total Bill with no negative, NaN, or overflow amounts.
 */
export function validateSplitTender(
  cashStr: string,
  cardStr: string,
  totalAmount: number,
  formatCurrencyFn?: (n: number) => string,
  decimals: number = 2
): SplitTenderValidation {
  const total = Math.max(0, roundCurrency(totalAmount, decimals));
  const fmt = formatCurrencyFn || ((n: number) => n.toFixed(decimals));

  const parsedCash = parseTenderInput(cashStr);
  const parsedCard = parseTenderInput(cardStr);

  if (Number.isNaN(parsedCash) || Number.isNaN(parsedCard)) {
    return {
      cashAmount: 0,
      cardAmount: 0,
      combinedTotal: 0,
      remaining: total,
      isValid: false,
      error: "Enter valid numeric tender amounts.",
    };
  }

  if (
    decimals === 0 &&
    ((parsedCash !== null && !Number.isInteger(parsedCash)) ||
      (parsedCard !== null && !Number.isInteger(parsedCard)))
  ) {
    return {
      cashAmount: parsedCash ?? 0,
      cardAmount: parsedCard ?? 0,
      combinedTotal: roundCurrency((parsedCash ?? 0) + (parsedCard ?? 0), 2),
      remaining: total,
      isValid: false,
      error: "Whole currency units are required.",
    };
  }

  const cashVal = roundCurrency(parsedCash ?? 0, decimals);
  const cardVal = roundCurrency(parsedCard ?? 0, decimals);

  if (cashVal < 0 || cardVal < 0) {
    return {
      cashAmount: cashVal,
      cardAmount: cardVal,
      combinedTotal: roundCurrency(cashVal + cardVal, decimals),
      remaining: total,
      isValid: false,
      error: "Split amounts cannot be negative.",
    };
  }

  const overflowTol = decimals === 0 ? 0.001 : Math.min(0.009, Math.pow(10, -decimals) * 0.9);
  if (cashVal > total + overflowTol || cardVal > total + overflowTol) {
    return {
      cashAmount: cashVal,
      cardAmount: cardVal,
      combinedTotal: roundCurrency(cashVal + cardVal, decimals),
      remaining: roundCurrency(total - (cashVal + cardVal), decimals),
      isValid: false,
      error: `Single tender cannot exceed bill total (${fmt(total)}).`,
    };
  }

  const combined = roundCurrency(cashVal + cardVal, decimals);
  const diff = roundCurrency(total - combined, decimals);

  if (total <= 0) {
    return {
      cashAmount: 0,
      cardAmount: 0,
      combinedTotal: 0,
      remaining: 0,
      isValid: false,
      error: "Cart total must be greater than zero.",
    };
  }

  const diffTol = decimals === 0 ? 0.001 : Math.pow(10, -decimals) + 1e-9;
  if (Math.abs(diff) > diffTol) {
    return {
      cashAmount: cashVal,
      cardAmount: cardVal,
      combinedTotal: combined,
      remaining: diff,
      isValid: false,
      error:
        diff > 0
          ? `Remaining split due: ${fmt(diff)}`
          : `Split exceeds bill total by ${fmt(Math.abs(diff))}`,
    };
  }

  return {
    cashAmount: cashVal,
    cardAmount: cardVal,
    combinedTotal: combined,
    remaining: 0,
    isValid: true,
    error: null,
  };
}

/**
 * Formats canonical payment_method description compatible with Rust liquidity parser
 * across all currency symbols ($, ₹, €, £, ¥, etc.).
 */
export function formatSplitPaymentDescription(
  currencySymbol: string,
  cashAmount: number,
  cardAmount: number,
  secondaryLabel: string = "Card",
  decimals: number = 2
): string {
  const sym = currencySymbol || "$";
  return `Split (${sym}${roundCurrency(cashAmount, decimals).toFixed(decimals)} Cash + ${sym}${roundCurrency(cardAmount, decimals).toFixed(decimals)} ${secondaryLabel})`;
}
