/**
 * Format a Date object as YYYY-MM-DD in the user's LOCAL timezone.
 * Avoids UTC midnight shift caused by `date.toISOString().split("T")[0]`.
 */
export function formatLocalDate(date: Date = new Date()): string {
  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, "0");
  const d = String(date.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export function getLocalDateDaysAgo(days: number): string {
  const d = new Date();
  d.setDate(d.getDate() - days);
  return formatLocalDate(d);
}

/** Display a stored calendar date without parsing it as a UTC instant. */
export function displayDate(value: string | Date | null | undefined): string {
  const date = value instanceof Date ? formatLocalDate(value) : value;
  return date?.replace(/^(\d{4})-(\d{2})-(\d{2}).*$/, "$3/$2/$1") || "—";
}

export function displayDateTime(value: string | Date): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return String(value);
  return `${displayDate(date)} ${date.toLocaleTimeString("en-IN", { hour: "2-digit", minute: "2-digit" })}`;
}
