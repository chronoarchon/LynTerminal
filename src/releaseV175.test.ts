import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { APP_VERSION, APP_VERSION_TAG } from "./version";
import { initBrowserMock } from "./browserMock";
import { printPdfDocument } from "./utils/printPdf";
import { printAlignmentTestSlip } from "./utils/printSection";

describe("v1.7.5 Release Hygiene, Option A Contract & Print Pipeline", () => {
  test("APP_VERSION stays aligned with package.json", () => {
    const pkg = JSON.parse(
      fs.readFileSync(path.resolve(import.meta.dir, "..", "package.json"), "utf8")
    ) as { version: string };
    expect(APP_VERSION).toBe(pkg.version);
    expect(APP_VERSION_TAG).toBe(`v${pkg.version}`);
  });

  test("browserMock check_app_update returns Option A disabled AppUpdateInfo schema", async () => {
    const g = globalThis as Record<string, unknown>;
    const origWindow = g.window;
    g.window = { location: { search: "" } };

    try {
      initBrowserMock();
      const internals = (g.window as { __TAURI_INTERNALS__?: { invoke: (c: string) => Promise<unknown> } })
        .__TAURI_INTERNALS__;
      expect(internals).toBeDefined();

      const info = (await internals!.invoke("check_app_update")) as {
        current_version: string;
        latest_version: string;
        has_update: boolean;
        release_notes: string;
        download_url: string;
      };

      expect(info.has_update).toBe(false);
      expect(info.current_version).toBe(APP_VERSION);
      expect(info.latest_version).toBe(APP_VERSION);
      expect(info.download_url).toBe("");
      expect("update_available" in info).toBe(false);
    } finally {
      g.window = origWindow;
    }
  });

  test("printPdfDocument cleans up blobUrl & iframe and returns false cleanly in Tauri WebView fallback", async () => {
    const g = globalThis as Record<string, unknown>;
    const origWindow = g.window;
    const origDocument = g.document;
    const origUrl = g.URL;

    let removedCount = 0;
    let revokedCount = 0;
    let popupAttempted = false;

    const fakeIframe: Record<string, unknown> = {
      style: {},
      src: "",
      onload: null,
      onerror: null,
      contentWindow: null,
      setAttribute: () => {},
      parentNode: {
        removeChild: () => {
          removedCount++;
        },
      },
    };

    g.URL = {
      createObjectURL: () => "blob:mock-pdf-1",
      revokeObjectURL: () => {
        revokedCount++;
      },
    };
    g.window = {
      __TAURI_INTERNALS__: {},
      open: () => {
        popupAttempted = true;
        return null;
      },
    };
    g.document = {
      createElement: () => fakeIframe,
      body: {
        appendChild: () => {
          setTimeout(() => {
            if (typeof fakeIframe.onload === "function") {
              (fakeIframe.onload as () => void)();
            }
          }, 10);
        },
      },
    };

    try {
      const fakePdf = {
        autoPrint: () => {},
        output: () => new Blob(["%PDF-1.4"], { type: "application/pdf" }),
      };

      const printed = await printPdfDocument(fakePdf as unknown as import("jspdf").jsPDF);
      expect(printed).toBe(false);
      expect(popupAttempted).toBe(false);
      expect(removedCount).toBe(1);
      expect(revokedCount).toBe(1);
    } finally {
      g.window = origWindow;
      g.document = origDocument;
      g.URL = origUrl;
    }
  });

  test("release-cli generates SHA256SUMS.txt and rejects exposed keygen symbol in binary check", () => {
    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "lyn_cli_test_"));
    try {
      const assetExe = path.join(tmpDir, "lynterminal_1.7.5_x64-setup.exe");
      const assetGz = path.join(tmpDir, "lynterminal.gz");
      const taintedBin = path.join(tmpDir, "tainted_bin");
      fs.writeFileSync(assetExe, Buffer.from("MZ-MOCK-WINDOWS-INSTALLER-PAYLOAD"));
      fs.writeFileSync(assetGz, Buffer.from("GZIP-MOCK-LINUX-PAYLOAD"));
      fs.writeFileSync(taintedBin, Buffer.alloc(2048).fill(0x41));

      const sumsRes = spawnSync(process.execPath, ["scripts/release-cli.ts", "checksums", tmpDir], {
        cwd: path.resolve(import.meta.dir, ".."),
        encoding: "utf8",
      });
      expect(sumsRes.status).toBe(0);
      const sumsTxt = fs.readFileSync(path.join(tmpDir, "SHA256SUMS.txt"), "utf8");
      expect(sumsTxt).toContain("  lynterminal.gz");
      expect(sumsTxt).toContain("  lynterminal_1.7.5_x64-setup.exe");

      const cleanVerify = spawnSync(
        process.execPath,
        ["scripts/release-cli.ts", "verify-binary", taintedBin],
        {
          cwd: path.resolve(import.meta.dir, ".."),
          encoding: "utf8",
        }
      );
      expect(cleanVerify.status).toBe(0);

      fs.writeFileSync(taintedBin, Buffer.concat([Buffer.alloc(2048), Buffer.from("generate_offline_license_key")]));
      const badVerify2 = spawnSync(
        process.execPath,
        ["scripts/release-cli.ts", "verify-binary", taintedBin],
        {
          cwd: path.resolve(import.meta.dir, ".."),
          encoding: "utf8",
        }
      );
      expect(badVerify2.status).toBe(1);

      const testCertBin = path.join(tmpDir, "test_cert_bin");
      fs.writeFileSync(testCertBin, Buffer.concat([Buffer.alloc(2048), Buffer.from("WSACT2TEST")]));
      const badTestCertVerify = spawnSync(
        process.execPath,
        ["scripts/release-cli.ts", "verify-binary", testCertBin],
        {
          cwd: path.resolve(import.meta.dir, ".."),
          encoding: "utf8",
        }
      );
      expect(badTestCertVerify.status).toBe(1);
    } finally {
      fs.rmSync(tmpDir, { recursive: true, force: true });
    }
  });

  test("Windows-only version bumps skip Linux distribution files", () => {
    const result = spawnSync(
      process.execPath,
      ["scripts/release-cli.ts", "bump", "99.0.0", "--windows-only", "--dry-run"],
      { cwd: path.resolve(import.meta.dir, ".."), encoding: "utf8" }
    );
    expect(result.status).toBe(0);
    expect(result.stdout).toContain("install.ps1");
    expect(result.stdout).toContain("nsis/EULA.txt");
    for (const file of ["install.sh", "update.sh", "uninstall.sh", "PKGBUILD", "lynterminal.desktop"]) {
      expect(result.stdout).not.toContain(file);
    }
  });

  test("printAlignmentTestSlip isolates slip under printing-doc and cleans up on afterprint", () => {
    const g = globalThis as Record<string, unknown>;
    const origWindow = g.window;
    const origDocument = g.document;

    const listeners: Record<string, Array<() => void>> = {};
    const bodyClasses = new Set<string>();
    const bodyChildren: Array<{
      id: string;
      attrs: Record<string, string>;
      className: string;
      style: Record<string, string>;
      children: Array<{ textContent: string }>;
      append: (...nodes: Array<{ textContent: string }>) => void;
      remove: () => void;
      setAttribute: (k: string, v: string) => void;
    }> = [];
    let printCalls = 0;

    g.window = {
      print: () => {
        printCalls++;
      },
      addEventListener: (ev: string, fn: () => void) => {
        listeners[ev] = listeners[ev] || [];
        listeners[ev].push(fn);
      },
      removeEventListener: (ev: string, fn: () => void) => {
        listeners[ev] = (listeners[ev] || []).filter((f) => f !== fn);
      },
    };
    g.document = {
      getElementById: (id: string) => bodyChildren.find((c) => c.id === id) ?? null,
      createElement: () => {
        const node = {
          id: "",
          attrs: {} as Record<string, string>,
          className: "",
          style: {} as Record<string, string>,
          textContent: "",
          children: [] as Array<{ textContent: string }>,
          append(...nodes: Array<{ textContent: string }>) {
            this.children.push(...nodes);
          },
          remove() {
            const idx = bodyChildren.indexOf(this);
            if (idx >= 0) bodyChildren.splice(idx, 1);
          },
          setAttribute(k: string, v: string) {
            this.attrs[k] = v;
          },
        };
        return node;
      },
      body: {
        classList: {
          add: (c: string) => bodyClasses.add(c),
          remove: (c: string) => bodyClasses.delete(c),
        },
        appendChild: (node: (typeof bodyChildren)[number]) => {
          bodyChildren.push(node);
        },
      },
    };

    try {
      const ok = printAlignmentTestSlip({
        businessName: "<Store & Co>",
        paperWidth: "58mm",
        versionTag: APP_VERSION_TAG,
      });
      expect(ok).toBe(true);
      expect(printCalls).toBe(1);
      expect(bodyClasses.has("printing-doc")).toBe(true);
      expect(bodyChildren.length).toBe(1);
      expect(bodyChildren[0].attrs["data-printable"]).toBe("true");
      expect(bodyChildren[0].className).toBe("thermal-receipt-58");
      expect(bodyChildren[0].children.some((c) => c.textContent === "<Store & Co>")).toBe(true);

      // Fire afterprint and confirm full cleanup
      for (const fn of [...(listeners.afterprint || [])]) {
        fn();
      }
      expect(bodyClasses.has("printing-doc")).toBe(false);
      expect(bodyChildren.length).toBe(0);

      // Unavailable window.print returns false cleanly
      (g.window as { print?: unknown }).print = undefined;
      expect(
        printAlignmentTestSlip({
          businessName: "Test",
          paperWidth: "80mm",
          versionTag: APP_VERSION_TAG,
        })
      ).toBe(false);
    } finally {
      g.window = origWindow;
      g.document = origDocument;
    }
  });
});
