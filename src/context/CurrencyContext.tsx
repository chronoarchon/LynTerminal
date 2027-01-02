import React, { createContext, useContext, useMemo } from "react";
import { isWindowsEdition } from "../utils/platform";

const ZERO_DECIMAL_CURRENCIES = new Set([
  "JPY", "KRW", "VND", "IDR", "CLP", "ISK", "PYG", "UGX", "RWF",
  "BIF", "DJF", "GNF", "KMF", "MGA", "VUV", "XAF", "XOF", "XPF",
]);

export function getDefaultCurrencyDecimals(code: string = "USD"): number {
  return ZERO_DECIMAL_CURRENCIES.has(code.trim().toUpperCase()) ? 0 : 2;
}

/**
 * Universal Currency & Number Formatting Utility
 * Correctly places negative sign before currency symbol: -$10.00 instead of $-10.00
 */
export function formatCurrency(
  amount: number | null | undefined,
  symbol: string = "$",
  decimals: number = 2
): string {
  if (amount === null || amount === undefined || !Number.isFinite(amount)) {
    return `${symbol}${(0).toFixed(decimals)}`;
  }

  const normalized = Math.abs(amount) < 0.5 * Math.pow(10, -decimals) ? 0 : amount;
  const isNegative = normalized < 0;
  const absAmount = Math.abs(normalized);
  const formattedNumber = formatAmount(absAmount, decimals);

  return isNegative ? `-${symbol}${formattedNumber}` : `${symbol}${formattedNumber}`;
}

const amountFormatters = new Map<number, Intl.NumberFormat>();

export function formatAmount(
  amount: number | null | undefined,
  decimals: number = 2
): string {
  if (amount === null || amount === undefined || !Number.isFinite(amount)) {
    return (0).toFixed(decimals);
  }
  const normalized = Math.abs(amount) < 0.5 * Math.pow(10, -decimals) ? 0 : amount;
  let formatter = amountFormatters.get(decimals);
  if (!formatter) {
    formatter = new Intl.NumberFormat("en-IN", {
      minimumFractionDigits: decimals,
      maximumFractionDigits: decimals,
    });
    amountFormatters.set(decimals, formatter);
  }
  return formatter.format(normalized);
}

interface CurrencyContextType {
  currencySymbol: string;
  currencyCode: string;
  formatCurrency: (amount: number | null | undefined, decimals?: number) => string;
  formatAmount: (amount: number | null | undefined, decimals?: number) => string;
}

const FALLBACK_SYMBOL = isWindowsEdition() ? "₹" : "$";
const FALLBACK_CODE = isWindowsEdition() ? "INR" : "USD";

const CurrencyContext = createContext<CurrencyContextType>({
  currencySymbol: FALLBACK_SYMBOL,
  currencyCode: FALLBACK_CODE,
  formatCurrency: (amount, decimals) => formatCurrency(amount, FALLBACK_SYMBOL, decimals),
  formatAmount: (amount, decimals) => formatAmount(amount, decimals),
});

interface CurrencyProviderProps {
  symbol?: string;
  code?: string;
  children: React.ReactNode;
}

export const CurrencyProvider: React.FC<CurrencyProviderProps> = ({
  symbol = FALLBACK_SYMBOL,
  code = FALLBACK_CODE,
  children,
}) => {
  const value = useMemo<CurrencyContextType>(() => {
    const activeSymbol = symbol || FALLBACK_SYMBOL;
    const activeCode = code || FALLBACK_CODE;
    const defaultDecimals = getDefaultCurrencyDecimals(activeCode);
    return {
      currencySymbol: activeSymbol,
      currencyCode: activeCode,
      formatCurrency: (amount, decimals = defaultDecimals) =>
        formatCurrency(amount, activeSymbol, decimals),
      formatAmount: (amount, decimals = defaultDecimals) =>
        formatAmount(amount, decimals),
    };
  }, [symbol, code]);

  return (
    <CurrencyContext.Provider value={value}>
      {children}
    </CurrencyContext.Provider>
  );
};

export const useCurrency = () => useContext(CurrencyContext);
