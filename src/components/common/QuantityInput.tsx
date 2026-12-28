import { useState } from "react";

interface QuantityInputProps {
  name: string;
  quantity: number;
  onQuantityChange: (quantity: number) => void;
}

export function parseQuantityDraft(text: string) {
  if (!/^\d*\.?\d*$/.test(text)) return null;
  const value = Math.round(Number(text) * 1000) / 1000;
  return { text, quantity: Number.isFinite(value) && value > 0 ? value : null };
}

/** Keep incomplete input such as "" or "0." local to the field. */
export function QuantityInput({ name, quantity, onQuantityChange }: QuantityInputProps) {
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <input
      type="text"
      inputMode="decimal"
      data-manual-quantity="true"
      aria-label={`Quantity for ${name}`}
      value={draft ?? String(quantity)}
      onChange={(event) => {
        const next = parseQuantityDraft(event.target.value);
        if (!next) return;
        setDraft(next.text);
        if (next.quantity !== null) onQuantityChange(next.quantity);
      }}
      onBlur={() => setDraft(null)}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          event.currentTarget.blur();
        }
      }}
      className="w-16 text-center text-xs font-bold font-mono text-[#1D1D1F] bg-white border border-black/10 rounded-md py-0.5 focus:outline-hidden focus:border-[#0071E3]"
    />
  );
}
