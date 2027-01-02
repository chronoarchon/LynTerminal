import React, { useEffect, useState, useCallback, useRef } from "react";
import {
  ArrowLeft,
  ArrowRight,
  ArrowDown,
  ArrowUp,
  Check,
  CheckCircle2,
  Compass,
  Play,
  X,
} from "lucide-react";

export interface TourStep {
  id: string;
  tab?: string;
  selector?: string;
  fallbackSelector?: string;
  kicker: string;
  title: string;
  bullets: string[];
  actionLabel?: string;
  shortcut?: string;
}

const TOUR_STEPS: TourStep[] = [
  {
    id: "welcome",
    tab: "dashboard",
    kicker: "Quick Setup",
    title: "Master Your Shop in 2 Minutes.",
    bullets: [
      "100% Offline — zero internet needed",
      "Simple billing + optional Advanced GST",
      "Tracks stock, cash, bank & udhaar",
    ],
    actionLabel: "Start Tour",
  },
  {
    id: "business-details",
    tab: "settings",
    selector: '[data-tour="settings-profile"]',
    fallbackSelector: '[data-tour="nav-settings"]',
    kicker: "Shop Setup",
    title: "Add Shop Name & Logo.",
    bullets: [
      "Fill Shop Name, Phone & Address",
      "Upload or paste your Logo",
      "Prints on every bill automatically",
    ],
    shortcut: "0",
  },
  {
    id: "gst-toggle",
    tab: "settings",
    selector: '[data-tour="settings-gst-toggle"]',
    fallbackSelector: '[data-tour="nav-settings"]',
    kicker: "GST Switch",
    title: "Turn GST ON or OFF Here.",
    bullets: [
      "No GST? Keep Disabled → use F2",
      "GST Shop? Enable → unlocks F8 & GSTR",
      "Toggle anytime — zero data loss",
    ],
    shortcut: "0",
  },
  {
    id: "treasury",
    tab: "dashboard",
    selector: '[data-tour="treasury-btn"]',
    kicker: "Money Setup",
    title: "Set Cash & Bank Balance.",
    bullets: [
      "Add opening Cash drawer float",
      "Add your Bank account(s)",
      "Transfer Cash ↔ Bank in 1 tap",
    ],
  },
  {
    id: "add-product",
    tab: "inventory",
    selector: '[data-tour="inventory-add-btn"]',
    fallbackSelector: '[data-tour="nav-inventory"]',
    kicker: "Stock",
    title: "Add Your First Product.",
    bullets: [
      "Click New Product",
      "Set Name, Cost, Price & Qty",
      "Barcode / HSN is optional",
    ],
    shortcut: "3",
  },
  {
    id: "first-bill",
    tab: "pos",
    selector: '[data-tour="pos-charge-btn"]',
    fallbackSelector: '[data-tour="nav-pos"]',
    kicker: "Billing",
    title: "Make Your First Bill.",
    bullets: [
      "Tap product or scan barcode",
      "Pick Cash · Card · UPI · Bank",
      "Hit CHARGE — done!",
    ],
    shortcut: "F2",
  },
  {
    id: "sales-return",
    tab: "invoices",
    selector: '[data-tour="nav-invoices"]',
    kicker: "Sales Return",
    title: "Return a Sale Easily.",
    bullets: [
      "Open any bill in Sales & Invoices",
      "Click Return / Void",
      "Stock & cash reverse automatically",
    ],
    shortcut: "5",
  },
  {
    id: "purchase-return",
    tab: "pos",
    selector: '[data-tour="pos-inward-tab"]',
    fallbackSelector: '[data-tour="nav-pos"]',
    kicker: "Purchase & Return",
    title: "Buy Stock & Return Stock.",
    bullets: [
      "Click Inward tab to buy stock",
      "Stock & cost update live",
      "Invoices → Purchase → Return (Debit Note)",
    ],
    shortcut: "F2",
  },
  {
    id: "parties-khata",
    tab: "parties",
    selector: '[data-tour="nav-parties"]',
    kicker: "Khata",
    title: "Track Customer Udhaar.",
    bullets: [
      "Add Customers & Suppliers",
      "Collect or pay pending balance",
      "Print clean ledger statements",
    ],
    shortcut: "4",
  },
  {
    id: "expenses",
    tab: "expenses",
    selector: '[data-tour="nav-expenses"]',
    kicker: "Expenses",
    title: "Log Daily Shop Expenses.",
    bullets: [
      "Rent, electricity, tea, transport",
      "Auto-deducts from Cash or Bank",
      "Lowers profit accurately",
    ],
    shortcut: "6",
  },
  {
    id: "loans",
    tab: "loans",
    selector: '[data-tour="nav-loans"]',
    kicker: "Loans",
    title: "Track Business Loans & EMI.",
    bullets: [
      "Record loan received to Bank/Cash",
      "Log Principal & Interest repayments",
      "See exact debt in Balance Sheet",
    ],
    shortcut: "L",
  },
  {
    id: "staff-payroll",
    tab: "staff",
    selector: '[data-tour="nav-staff"]',
    kicker: "Staff",
    title: "Attendance & Salary.",
    bullets: [
      "Add employees & monthly pay",
      "Mark All Present in 1 click",
      "Pay salary & track advances",
    ],
    shortcut: "7",
  },
  {
    id: "reports",
    tab: "reports",
    selector: '[data-tour="nav-reports"]',
    kicker: "Reports",
    title: "Daybook & Profit Reports.",
    bullets: [
      "Check daily cash Z-Report",
      "Compare sales, profit & expenses",
      "Export CSV / PDF anytime",
    ],
    shortcut: "8",
  },
  {
    id: "audit-backup",
    tab: "audit",
    selector: '[data-tour="nav-audit"]',
    kicker: "Safety",
    title: "Audit Logs & Auto Backups.",
    bullets: [
      "Every edit & return is logged",
      "Keep regular backups in Settings",
      "Data stays 100% on this PC",
    ],
    shortcut: "9",
  },
  {
    id: "lock-security",
    tab: "dashboard",
    selector: '[data-tour="lock-btn"]',
    kicker: "Security",
    title: "Lock Counter When Away.",
    bullets: [
      "Click Lock or press Ctrl+L",
      "Protects cash & reports from staff",
      "Instant unlock with your password",
    ],
    shortcut: "Ctrl+L",
  },
  {
    id: "replay-tour",
    tab: "dashboard",
    selector: '[data-tour="tour-btn"]',
    kicker: "All Done!",
    title: "Replay This Tour Anytime.",
    bullets: [
      "Click Tour in the top bar anytime",
      "Use keys 1–9, 0 & F2 for speed",
      "You're ready to start billing!",
    ],
    actionLabel: "Start Billing",
  },
];

interface GuidedTourProps {
  isOpen: boolean;
  onClose: (completed: boolean) => void;
  onNavigate: (tab: string) => void;
}

interface SpotRect {
  top: number;
  left: number;
  width: number;
  height: number;
}

function overlapArea(
  a: { left: number; top: number; right: number; bottom: number },
  b: { left: number; top: number; right: number; bottom: number }
): number {
  const x = Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left));
  const y = Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top));
  return x * y;
}

export const GuidedTour: React.FC<GuidedTourProps> = ({
  isOpen,
  onClose,
  onNavigate,
}) => {
  const [stepIdx, setStepIdx] = useState(0);
  const [spot, setSpot] = useState<SpotRect | null>(null);
  const [doneSteps, setDoneSteps] = useState<Set<number>>(() => new Set());
  const cardRef = useRef<HTMLDivElement>(null);
  const [cardSize, setCardSize] = useState({ w: 320, h: 310 });

  const step = TOUR_STEPS[stepIdx];
  const isFirst = stepIdx === 0;
  const isLast = stepIdx === TOUR_STEPS.length - 1;
  const progressPct = Math.round(((stepIdx + 1) / TOUR_STEPS.length) * 100);

  const measureTarget = useCallback((shouldScroll: boolean) => {
    const findEl = (sel?: string): HTMLElement | null => {
      if (!sel) return null;
      const el = document.querySelector(sel) as HTMLElement | null;
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return r.width > 0 && r.height > 0 ? el : null;
    };
    const el = findEl(step?.selector) ?? findEl(step?.fallbackSelector);
    if (!el) {
      setSpot(null);
      return;
    }
    if (shouldScroll) {
      const container = el.closest(".main-scroll-container") as HTMLElement | null;
      if (container) {
        const er = el.getBoundingClientRect();
        const cr = container.getBoundingClientRect();
        const targetTop = container.scrollTop + (er.top - cr.top) - (cr.height / 2 - er.height / 2);
        container.scrollTo({ top: Math.max(0, targetTop), behavior: "auto" });
      }
    }
    const r = el.getBoundingClientRect();
    const pad = 6;
    setSpot({
      top: Math.max(4, r.top - pad),
      left: Math.max(4, r.left - pad),
      width: Math.min(r.width + pad * 2, window.innerWidth - 8),
      height: Math.min(r.height + pad * 2, window.innerHeight - 8),
    });
  }, [step]);

  useEffect(() => {
    if (!isOpen) return;
    setStepIdx(0);
    setDoneSteps(new Set());
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) return;
    if (step.tab) {
      onNavigate(step.tab);
    }
    const t1 = window.setTimeout(() => measureTarget(true), 120);
    const t2 = window.setTimeout(() => measureTarget(false), 380);
    let rafId: number | null = null;
    const onResize = () => {
      if (rafId !== null) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = null;
        measureTarget(false);
      });
    };
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onResize, true);
    return () => {
      window.clearTimeout(t1);
      window.clearTimeout(t2);
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onResize, true);
    };
  }, [isOpen, step, onNavigate, measureTarget]);

  useEffect(() => {
    if (!isOpen || !cardRef.current) return;
    const r = cardRef.current.getBoundingClientRect();
    if (r.width > 0 && r.height > 0) {
      setCardSize({ w: r.width, h: r.height });
    }
  }, [isOpen, stepIdx, spot]);

  const handleNext = useCallback(() => {
    setDoneSteps((prev) => new Set(prev).add(stepIdx));
    if (isLast) {
      onClose(true);
    } else {
      setStepIdx((i) => Math.min(TOUR_STEPS.length - 1, i + 1));
    }
  }, [isLast, onClose, stepIdx]);

  const handleBack = useCallback(() => {
    setStepIdx((i) => Math.max(0, i - 1));
  }, []);

  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose(false);
        return;
      }
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName?.toUpperCase();
      if (
        e.metaKey ||
        e.ctrlKey ||
        e.altKey ||
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        target?.isContentEditable
      ) {
        return;
      }
      if (e.key === "ArrowRight" || e.key === "Enter") {
        e.preventDefault();
        handleNext();
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        handleBack();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen, onClose, handleNext, handleBack]);

  if (!isOpen) return null;

  // Collision-free placement engine: tests right, left, below, above, and 4 corners;
  // picks the first position with ZERO overlap against `spot` (or minimum overlap).
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const cw = Math.min(cardSize.w || 320, vw - 24);
  const ch = cardSize.h || 310;
  const margin = 14;
  const gap = 22;

  const clampX = (x: number) => Math.min(Math.max(margin, x), Math.max(margin, vw - cw - margin));
  const clampY = (y: number) => Math.min(Math.max(margin, y), Math.max(margin, vh - ch - margin));

  let cardStyle: React.CSSProperties;
  let arrowSide: "top" | "bottom" | null = null;

  if (!spot) {
    cardStyle = { top: "50%", left: "50%", transform: "translate(-50%, -50%)" };
  } else {
    const sRect = {
      left: spot.left - 8,
      top: spot.top - 8,
      right: spot.left + spot.width + 8,
      bottom: spot.top + spot.height + 8,
    };

    const candidates: Array<{ left: number; top: number; arrow: "top" | "bottom" | null }> = [
      // Right of spotlight (ideal for sidebar & left-aligned cards)
      { left: clampX(spot.left + spot.width + gap), top: clampY(spot.top + spot.height / 2 - ch / 2), arrow: null },
      // Left of spotlight (ideal for right-aligned switches & buttons)
      { left: clampX(spot.left - cw - gap), top: clampY(spot.top + spot.height / 2 - ch / 2), arrow: null },
      // Below spotlight
      { left: clampX(spot.left + spot.width / 2 - cw / 2), top: clampY(spot.top + spot.height + gap), arrow: "top" },
      // Above spotlight
      { left: clampX(spot.left + spot.width / 2 - cw / 2), top: clampY(spot.top - ch - gap), arrow: "bottom" },
      // Fallback corners farthest from huge cards
      { left: vw - cw - margin, top: vh - ch - margin, arrow: null },
      { left: vw - cw - margin, top: margin + 56, arrow: null },
      { left: margin, top: vh - ch - margin, arrow: null },
    ];

    let best = candidates[0];
    let bestOverlap = Infinity;
    for (const c of candidates) {
      const cRect = { left: c.left, top: c.top, right: c.left + cw, bottom: c.top + ch };
      const ov = overlapArea(cRect, sRect);
      if (ov < bestOverlap) {
        bestOverlap = ov;
        best = c;
        if (ov === 0) break;
      }
    }
    cardStyle = { top: `${best.top}px`, left: `${best.left}px` };
    arrowSide = bestOverlap === 0 ? best.arrow : null;
  }

  return (
    <div
      className="fixed inset-0 z-[100] pointer-events-none select-none"
      role="dialog"
      aria-modal="true"
      aria-label="LynTerminal Interactive Walkthrough"
    >
      {/* Light crisp scrim for welcome step only — zero blur */}
      {!spot && (
        <div
          className="fixed inset-0 bg-[#0A0F1C]/35 pointer-events-auto"
          onClick={() => onClose(false)}
        />
      )}

      {/* Golden Glow Spotlight Arc — real UI stays 100% sharp & clickable */}
      {spot && (
        <>
          <div
            className="fixed rounded-2xl pointer-events-none transition-all duration-300 ease-out"
            style={{
              top: spot.top,
              left: spot.left,
              width: spot.width,
              height: spot.height,
              border: "3px solid #FFB547",
              boxShadow:
                "0 0 0 9999px rgba(10, 15, 28, 0.28), 0 0 22px 4px rgba(255, 181, 71, 0.65), inset 0 0 12px rgba(255, 181, 71, 0.16)",
            }}
          />
          {arrowSide === "top" && (
            <div
              className="fixed pointer-events-none text-[#FFB547] drop-shadow-[0_2px_6px_rgba(0,0,0,0.6)] animate-bounce"
              style={{
                top: spot.top + spot.height + 2,
                left: Math.min(Math.max(16, spot.left + spot.width / 2 - 10), vw - 36),
              }}
            >
              <ArrowUp className="w-5 h-5 stroke-[3.2]" />
            </div>
          )}
          {arrowSide === "bottom" && (
            <div
              className="fixed pointer-events-none text-[#FFB547] drop-shadow-[0_2px_6px_rgba(0,0,0,0.6)] animate-bounce"
              style={{
                top: Math.max(4, spot.top - 22),
                left: Math.min(Math.max(16, spot.left + spot.width / 2 - 10), vw - 36),
              }}
            >
              <ArrowDown className="w-5 h-5 stroke-[3.2]" />
            </div>
          )}
        </>
      )}

      {/* Compact Collision-Free Interactive Card */}
      <div
        ref={cardRef}
        style={cardStyle}
        className="fixed pointer-events-auto w-[320px] max-w-[calc(100vw-24px)] rounded-3xl bg-white border-2 border-[#FFB547]/55 shadow-[0_20px_50px_rgba(0,0,0,0.28)] overflow-hidden text-[#1D1D1F] transition-all duration-200"
      >
        <div className="h-1.5 w-full bg-neutral-100">
          <div
            className="h-full bg-[#FFB547] transition-all duration-300"
            style={{ width: `${progressPct}%` }}
          />
        </div>

        <div className="p-4">
          <div className="flex items-center justify-between gap-2 mb-2">
            <div className="flex items-center gap-2 min-w-0">
              <div className="w-6 h-6 rounded-lg bg-[#132340] text-[#FFB547] flex items-center justify-center shrink-0">
                {isLast ? <CheckCircle2 className="w-3.5 h-3.5" /> : <Compass className="w-3.5 h-3.5" />}
              </div>
              <span className="text-[10.5px] font-extrabold uppercase tracking-wider text-[#132340] truncate">
                {stepIdx + 1}/{TOUR_STEPS.length} · {step.kicker}
              </span>
              {step.shortcut && (
                <kbd className="px-1.5 py-0.5 rounded bg-[#FFB547]/15 border border-[#FFB547]/40 text-[9.5px] font-mono font-bold text-[#132340] shrink-0">
                  {step.shortcut}
                </kbd>
              )}
            </div>

            <button
              type="button"
              onClick={() => onClose(false)}
              className="p-1 rounded-full bg-black/5 hover:bg-black/10 text-neutral-500 hover:text-black transition cursor-pointer shrink-0"
              title="Skip (Esc)"
              aria-label="Skip tour"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>

          <h3 className="text-base font-black text-neutral-950 tracking-tight leading-snug">
            {step.title}
          </h3>

          <ul className="mt-2.5 space-y-1.5">
            {step.bullets.map((line, i) => (
              <li
                key={i}
                className="flex items-center gap-2 text-[11.5px] font-bold text-neutral-800 bg-[#F5F5F7] rounded-xl px-2.5 py-1.5 border border-black/[0.04]"
              >
                <span className="w-4 h-4 rounded-full bg-[#132340] text-[#FFB547] flex items-center justify-center shrink-0">
                  <Check className="w-2.5 h-2.5 stroke-[3]" />
                </span>
                <span>{line}</span>
              </li>
            ))}
          </ul>

          {/* Compact 16-Step Jump Dots */}
          <div className="flex flex-wrap items-center justify-center gap-1 mt-3">
            {TOUR_STEPS.map((s, i) => {
              const active = i === stepIdx;
              const done = doneSteps.has(i);
              return (
                <button
                  key={s.id}
                  type="button"
                  onClick={() => setStepIdx(i)}
                  title={`${i + 1}. ${s.kicker}`}
                  className={`h-1.5 rounded-full transition-all cursor-pointer ${
                    active
                      ? "w-4 bg-[#FFB547]"
                      : done
                      ? "w-1.5 bg-emerald-500"
                      : "w-1.5 bg-neutral-200 hover:bg-neutral-300"
                  }`}
                />
              );
            })}
          </div>

          <div className="flex items-center justify-between gap-2 mt-3 pt-2.5 border-t border-black/[0.06]">
            <button
              type="button"
              onClick={() => onClose(false)}
              className="text-[11px] font-bold text-neutral-400 hover:text-neutral-900 px-1.5 py-1 cursor-pointer transition"
            >
              Skip
            </button>

            <div className="flex items-center gap-1.5">
              {!isFirst && (
                <button
                  type="button"
                  onClick={handleBack}
                  className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-full border border-black/[0.12] bg-white hover:bg-neutral-50 text-xs font-bold text-neutral-800 cursor-pointer transition active:scale-95"
                >
                  <ArrowLeft className="w-3.5 h-3.5" />
                  <span>Back</span>
                </button>
              )}

              <button
                type="button"
                onClick={handleNext}
                className="inline-flex items-center gap-1 px-4 py-1.5 rounded-full bg-[#132340] hover:bg-[#1B3159] text-white text-xs font-extrabold uppercase tracking-wide shadow-sm cursor-pointer transition active:scale-95"
              >
                {isFirst && <Play className="w-3 h-3 fill-[#FFB547] text-[#FFB547]" />}
                <span>{step.actionLabel || (isLast ? "Done" : "Next")}</span>
                {!isLast && !isFirst && <ArrowRight className="w-3.5 h-3.5" />}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
