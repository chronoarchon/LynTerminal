import React from "react";
import type { Invoice, Party } from "../../types";
import { accountBalance, allocateTender, inr } from "../../utils/ledger";

interface PreviousBalanceBarProps {
  party?: Party;
  invoices: Invoice[];
  currentTotal: number;
  includePrevious: boolean;
  onToggleInclude: (next: boolean) => void;
  applyAdvance: boolean;
  onToggleAdvance: (next: boolean) => void;
  onQuickFullPay: (totalCollectible: number) => void;
  onQuickHalfPay: (halfAmount: number) => void;
}

export const PreviousBalanceBar: React.FC<PreviousBalanceBarProps> = ({
  party,
  invoices,
  currentTotal,
  includePrevious,
  onToggleInclude,
  applyAdvance,
  onToggleAdvance,
  onQuickFullPay,
  onQuickHalfPay,
}) => {
  if (!party || party.party_type !== "CUSTOMER") return null;
  const bal = accountBalance(party, invoices);
  if (bal.previous <= 0 && bal.advance <= 0) return null;

  const prevAdded = includePrevious ? bal.previous : 0;
  const advUsed = applyAdvance ? bal.advance : 0;
  const combined = allocateTender(currentTotal, prevAdded, advUsed, currentTotal + prevAdded);

  return (
    <div className="mt-2 rounded-xl border border-amber-200 bg-amber-50/70 p-2.5 text-[11px] space-y-2">
      {bal.previous > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <span className="text-amber-900 font-semibold">Previous Ledger Balance: </span>
            <strong className="font-mono text-rose-700">{inr(bal.previous)}</strong>
          </div>
          <button
            type="button"
            onClick={() => onToggleInclude(!includePrevious)}
            className={`px-2.5 py-1 rounded-lg font-bold transition cursor-pointer ${
              includePrevious
                ? "bg-[#132340] text-white"
                : "bg-white border border-amber-300 text-amber-950 hover:bg-amber-100"
            }`}
          >
            {includePrevious ? `✓ Added Previous Balance (${inr(bal.previous)})` : `+ Add Previous Balance (${inr(bal.previous)})`}
          </button>
        </div>
      )}

      {bal.advance > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <span className="text-emerald-900 font-semibold">Available Advance Credit: </span>
            <strong className="font-mono text-emerald-700">{inr(bal.advance)}</strong>
          </div>
          <button
            type="button"
            onClick={() => onToggleAdvance(!applyAdvance)}
            className={`px-2.5 py-1 rounded-lg font-bold transition cursor-pointer ${
              applyAdvance
                ? "bg-emerald-600 text-white"
                : "bg-white border border-emerald-300 text-emerald-900 hover:bg-emerald-50"
            }`}
          >
            {applyAdvance ? `✓ Applied Advance` : `- Apply Advance (${inr(bal.advance)})`}
          </button>
        </div>
      )}

      {includePrevious && bal.previous > 0 && currentTotal > 0 && (
        <div className="pt-1.5 border-t border-amber-200/80 space-y-1.5">
          <div className="flex justify-between font-mono text-[11px] text-neutral-800">
            <span className="font-sans">Total to Collect (Bill + Previous Due):</span>
            <strong className="text-black">{inr(combined.total)}</strong>
          </div>
          <div className="flex gap-1.5">
            <button
              type="button"
              onClick={() => onQuickFullPay(combined.total)}
              className="flex-1 py-1 rounded-lg bg-emerald-600 hover:bg-emerald-700 text-white font-bold cursor-pointer"
            >
              Pay Full {inr(combined.total)}
            </button>
            <button
              type="button"
              onClick={() => onQuickHalfPay(Math.round((combined.total / 2) * 100) / 100)}
              className="flex-1 py-1 rounded-lg bg-amber-600 hover:bg-amber-700 text-white font-bold cursor-pointer"
            >
              Pay Half {inr(Math.round((combined.total / 2) * 100) / 100)}
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
