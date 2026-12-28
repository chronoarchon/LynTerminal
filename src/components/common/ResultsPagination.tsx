import { formatQuantity } from "../../utils/billDisplay";
import { useState } from "react";

const PAGE_SIZE = 48;

export function useResultsPage<T>(items: T[], filterKey: string) {
  const [selection, setSelection] = useState({ filterKey, page: 1 });
  if (selection.filterKey !== filterKey) setSelection({ filterKey, page: 1 });

  const pageCount = Math.max(1, Math.ceil(items.length / PAGE_SIZE));
  const page = selection.filterKey === filterKey ? Math.min(selection.page, pageCount) : 1;
  const start = (page - 1) * PAGE_SIZE;
  const end = Math.min(start + PAGE_SIZE, items.length);

  return {
    visibleItems: items.slice(start, end),
    pagination: {
      page,
      pageCount,
      first: start + 1,
      last: end,
      total: items.length,
      setPage: (nextPage: number) => setSelection({ filterKey, page: nextPage }),
    },
  };
}

interface ResultsPaginationProps {
  page: number;
  pageCount: number;
  first: number;
  last: number;
  total: number;
  setPage: (page: number) => void;
  itemLabel?: string;
}

export function ResultsPagination({ page, pageCount, first, last, total, setPage, itemLabel = "products" }: ResultsPaginationProps) {
  if (pageCount <= 1) return null;

  const buttonClass = "rounded-lg border border-black/10 bg-white px-2 py-1 hover:bg-neutral-100 disabled:opacity-40";
  return (
    <nav aria-label={`${itemLabel} pages`} className="flex shrink-0 flex-wrap items-center justify-between gap-2 px-3 py-1.5 text-xs text-neutral-600">
      <span aria-live="polite">{formatQuantity(first)}–{formatQuantity(last)} of {formatQuantity(total)} {itemLabel}</span>
      <div className="flex items-center gap-2">
        <button type="button" className={buttonClass} disabled={page === 1} onClick={() => setPage(page - 1)}>
          Previous
        </button>
        <button type="button" className={buttonClass} disabled={page === pageCount} onClick={() => setPage(page + 1)}>
          Next
        </button>
      </div>
    </nav>
  );
}
