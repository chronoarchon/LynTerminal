export type CsvCell = string | number | boolean | null | undefined;

const FORMULA_TRIGGER_RE = /^[=+\-@\t\r|]/;
const NUMERIC_LITERAL_RE = /^-\d+(\.\d+)?$/;

/**
 * Escapes a single cell for CSV output and neutralizes spreadsheet formula injection
 * (`=`, `+`, `-`, `@`, `|`, tab, CR, including after leading whitespace) unless it is a genuine negative numeric literal.
 */
export function escapeCsvCell(value: CsvCell): string {
  if (value === null || value === undefined) return "";
  if (typeof value === "number") {
    return Number.isFinite(value) ? String(value) : "";
  }
  let text = String(value);
  const trimmedStart = text.trimStart();
  if (
    (FORMULA_TRIGGER_RE.test(text) || FORMULA_TRIGGER_RE.test(trimmedStart)) &&
    !NUMERIC_LITERAL_RE.test(text.trim())
  ) {
    text = `'${text}`;
  }
  if (/[",\r\n]/.test(text)) {
    return `"${text.replace(/"/g, '""')}"`;
  }
  return text;
}

export function buildCsvContent(headers: string[], rows: CsvCell[][]): string {
  const headerLine = headers.map((h) => escapeCsvCell(h)).join(",");
  const bodyLines = rows.map((row) => row.map((cell) => escapeCsvCell(cell)).join(","));
  // UTF-8 BOM ensures Excel opens currency symbols like INR (₹) cleanly without mojibake.
  return `\uFEFF${[headerLine, ...bodyLines].join("\r\n")}`;
}

export function downloadCsv(filename: string, headers: string[], rows: CsvCell[][]): void {
  if (typeof window === "undefined" || typeof document === "undefined") return;
  const content = buildCsvContent(headers, rows);
  const blob = new Blob([content], { type: "text/csv;charset=utf-8;" });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.setAttribute("download", filename.endsWith(".csv") ? filename : `${filename}.csv`);
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
