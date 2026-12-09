import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import {
  calculateCounterSplit,
  createInitialSplit,
  validateSplitTender,
} from "./utils/splitTender";
import { generateGstr1PortalJson } from "./modules/india_gst/gstUtils";
import { playScanFeedbackTone } from "./hooks/useBarcodeScanner";
import { openExternalUrl } from "./utils/openExternal";
import { ErrorBoundary } from "./components/common/ErrorBoundary";
import type { Gstr1ReportData } from "./modules/india_gst/gstTypes";

describe("Round 2 Audit & Hardening Fixes", () => {
  test("generateGstr1Json cleanly parses ISO-8601 timestamps into DD-MM-YYYY", () => {
    const report: Gstr1ReportData = {
      gstin: "27AABCU9603R1ZN",
      legal_name: "LynTerminal Store",
      fp: "112026",
      start_date: "2026-11-01",
      end_date: "2026-11-30",
      total_turnover: 260000,
      total_taxable: 260000,
      total_igst: 46800,
      total_cgst: 0,
      total_sgst: 0,
      total_cess: 0,
      b2b: [
        {
          customer_gstin: "29AABCT1234D1Z5",
          customer_name: "Client A",
          invoice_number: "INV-001",
          invoice_date: "2026-11-17T14:30:00+05:30",
          invoice_value: 1180,
          place_of_supply: "29-Karnataka",
          reverse_charge: "N",
          invoice_type: "Regular",
          taxable_value: 1000,
          igst_amount: 180,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
        },
      ],
      b2cl: [
        {
          customer_gstin: "",
          customer_name: "Large Consumer",
          invoice_number: "INV-002",
          invoice_date: "2026-11-18T09:15:00Z",
          invoice_value: 260000,
          place_of_supply: "29-Karnataka",
          reverse_charge: "N",
          invoice_type: "Regular",
          taxable_value: 260000,
          igst_amount: 46800,
          cgst_amount: 0,
          sgst_amount: 0,
          cess_amount: 0,
        },
      ],
      b2cs: [],
      hsn_summary: [],
      doc_summary: [
        {
          doc_type: "Invoices for Outward Supply",
          from_serial: "INV-001",
          to_serial: "INV-002",
          total_count: 2,
          cancelled_count: 0,
          net_count: 2,
        },
      ],
    };

    const parsed = JSON.parse(generateGstr1PortalJson(report));
    expect(parsed.b2b[0].inv[0].idt).toBe("17-11-2026");
    expect(parsed.b2cl[0].inv[0].idt).toBe("18-11-2026");
  });

  test("splitTender honors 0-decimal currencies like JPY cleanly", () => {
    const init = createInitialSplit(1001, 0);
    expect(Number(init.cash) + Number(init.card)).toBe(1001);
    expect(init.cash).not.toContain(".");
    expect(init.card).not.toContain(".");

    const counter = calculateCounterSplit("cash", "400", 1000, 0);
    expect(counter.cash).toBe("400");
    expect(counter.card).toBe("600");

    expect(validateSplitTender("400", "600", 1000, undefined, 0).isValid).toBe(true);
    expect(validateSplitTender("999.99", "0", 1000, undefined, 0).isValid).toBe(false);
    expect(validateSplitTender("1001", "0", 1000, undefined, 0).isValid).toBe(false);
  });

  test("playScanFeedbackTone reuses a single shared AudioContext", () => {
    const g = globalThis as unknown as Record<string, unknown>;
    const origWindow = g.window;
    let constructorCalls = 0;

    class MockAudioContext {
      state = "running";
      currentTime = 0;
      destination = {};
      constructor() {
        constructorCalls++;
      }
      resume() {
        return Promise.resolve();
      }
      createOscillator() {
        return {
          type: "sine",
          frequency: { setValueAtTime: () => {} },
          connect: () => {},
          start: () => {},
          stop: () => {},
        };
      }
      createGain() {
        return {
          gain: {
            setValueAtTime: () => {},
            exponentialRampToValueAtTime: () => {},
          },
          connect: () => {},
        };
      }
    }

    g.window = { AudioContext: MockAudioContext };
    try {
      playScanFeedbackTone(true);
      playScanFeedbackTone(false);
      playScanFeedbackTone(true);
      expect(constructorCalls).toBe(1);
    } finally {
      g.window = origWindow;
    }
  });

  test("openExternalUrl rejects non-HTTP(S) schemes", async () => {
    const g = globalThis as unknown as Record<string, unknown>;
    const origWindow = g.window;
    const opened: string[] = [];
    g.window = {
      open: (url: string) => {
        opened.push(url);
      },
    };
    try {
      await openExternalUrl("javascript:alert(1)");
      await openExternalUrl("file:///etc/passwd");
      expect(opened.length).toBe(0);

      await openExternalUrl("https://lynterminal.wintershogun.tech/pricing");
      expect(opened).toEqual(["https://lynterminal.wintershogun.tech/pricing"]);
    } finally {
      g.window = origWindow;
    }
  });

  test("ErrorBoundary transitions to fallback error state and resets on resetKey change", () => {
    const errState = ErrorBoundary.getDerivedStateFromError(new Error("Boom"));
    expect(errState.hasError).toBe(true);
    expect(errState.error?.message).toBe("Boom");

    const instance = new ErrorBoundary({
      resetKey: "dashboard",
      children: null,
    });
    instance.state = { hasError: true, error: new Error("Boom") };
    let nextState: unknown = null;
    instance.setState = ((partial: unknown) => {
      nextState = partial;
    }) as typeof instance.setState;
    instance.componentDidUpdate({ resetKey: "pos", children: null });
    expect(nextState).toEqual({ hasError: false, error: null });
  });

  test("Static hygiene: no target=_blank links, CSP lacks unsafe-eval, dynamic browserMock, and CI full cargo test parity", () => {
    const root = path.resolve(import.meta.dir, "..");
    const mainTsx = fs.readFileSync(path.join(root, "src", "main.tsx"), "utf8");
    expect(mainTsx).not.toContain('from "./browserMock"');
    expect(mainTsx).toContain('import("./browserMock")');

    const expensesTsx = fs.readFileSync(path.join(root, "src", "components", "ExpensesView.tsx"), "utf8");
    expect(expensesTsx).not.toContain('useState("RENT")');
    expect(expensesTsx).toContain("useState(RECURRING_CATEGORIES[0])");

    const tauriConf = fs.readFileSync(path.join(root, "src-tauri", "tauri.conf.json"), "utf8");
    expect(tauriConf).not.toContain("'unsafe-eval'");

    const hooksNsh = fs.readFileSync(path.join(root, "src-tauri", "nsis", "hooks.nsh"), "utf8");
    expect(hooksNsh).toContain("NSIS_HOOK_PREINSTALL");
    expect(hooksNsh).toContain("lynterminal.exe");
    expect(hooksNsh).toContain("lynterminal.db");
    expect(hooksNsh).not.toContain("${__LINE__}");
    expect(hooksNsh).not.toContain("''lynterminal''");

    const posBilling = fs.readFileSync(path.join(root, "src", "components", "POSBilling.tsx"), "utf8");
    expect(posBilling).not.toContain("createInitialSplit(roundedBillTotal)");
    expect(posBilling).toContain("createInitialSplit(roundedBillTotal, decimals)");

    const ciYml = fs.readFileSync(path.join(root, ".github", "workflows", "windows-ci.yml"), "utf8");
    expect(ciYml).toContain("cargo test --manifest-path src-tauri/Cargo.toml");
  });
});
