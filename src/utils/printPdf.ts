import type { jsPDF } from "jspdf";

/**
 * Directly prints a generated jsPDF instance as a pure PDF document.
 * This triggers the browser or system's PDF print pipeline directly,
 * eliminating the surrounding web page, headers, and navigation UI.
 *
 * Returns `true` only when a print/preview mechanism actually executed;
 * returns `false` cleanly so callers can fall back to DOM `window.print()`.
 */
export async function printPdfDocument(pdf: jsPDF): Promise<boolean> {
  if (typeof document === "undefined" || typeof window === "undefined") {
    return false;
  }

  let blobUrl: string | null = null;
  let iframe: HTMLIFrameElement | null = null;
  let fallbackTimer: ReturnType<typeof setTimeout> | null = null;
  let revokeTimer: ReturnType<typeof setTimeout> | null = null;
  let settled = false;

  const cleanupNow = () => {
    if (fallbackTimer !== null) {
      clearTimeout(fallbackTimer);
      fallbackTimer = null;
    }
    if (revokeTimer !== null) {
      clearTimeout(revokeTimer);
      revokeTimer = null;
    }
    try {
      if (iframe && iframe.parentNode) {
        iframe.onload = null;
        iframe.onerror = null;
        iframe.parentNode.removeChild(iframe);
      }
      iframe = null;
    } catch {
      // Ignore DOM cleanup failure
    }
    if (blobUrl) {
      try {
        URL.revokeObjectURL(blobUrl);
      } catch {
        // Ignore URL revoke failure
      }
      blobUrl = null;
    }
  };

  const scheduleCleanup = (delayMs: number) => {
    if (delayMs <= 0) {
      cleanupNow();
      return;
    }
    revokeTimer = setTimeout(cleanupNow, delayMs);
  };

  const tryOpenFallback = (url: string): boolean => {
    // Inside Tauri WebView (especially Windows WebView2), window.open(blobUrl) opens blocked/empty tabs.
    // Returning false lets callers invoke isolated DOM window.print() cleanly.
    const isTauriEnv = Boolean((window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__);
    if (isTauriEnv || typeof window.open !== "function") {
      return false;
    }
    try {
      const win = window.open(url, "_blank");
      if (win) {
        win.focus();
        return true;
      }
    } catch {
      // Popup blocked
    }
    return false;
  };

  try {
    pdf.autoPrint({ variant: "non-conform" });
    const blob = pdf.output("blob");
    blobUrl = URL.createObjectURL(blob);

    iframe = document.createElement("iframe");
    iframe.style.position = "fixed";
    iframe.style.top = "-9999px";
    iframe.style.left = "-9999px";
    iframe.style.width = "1px";
    iframe.style.height = "1px";
    iframe.style.border = "none";
    iframe.setAttribute("aria-hidden", "true");
    iframe.src = blobUrl;

    return await new Promise<boolean>((resolve) => {
      const finish = (ok: boolean, cleanupDelayMs: number) => {
        if (settled) return;
        settled = true;
        if (fallbackTimer !== null) {
          clearTimeout(fallbackTimer);
          fallbackTimer = null;
        }
        scheduleCleanup(cleanupDelayMs);
        resolve(ok);
      };

      if (!iframe || !blobUrl) {
        cleanupNow();
        resolve(false);
        return;
      }

      const activeUrl = blobUrl;

      iframe.onload = () => {
        if (settled || !iframe) return;
        try {
          const cw = iframe.contentWindow;
          if (cw && typeof cw.print === "function") {
            cw.focus();
            cw.print();
            finish(true, 60000);
            return;
          }
        } catch (e) {
          console.warn("Iframe direct PDF print error, attempting safe fallback:", e);
        }

        const opened = tryOpenFallback(activeUrl);
        finish(opened, opened ? 60000 : 0);
      };

      iframe.onerror = () => {
        const opened = tryOpenFallback(activeUrl);
        finish(opened, opened ? 60000 : 0);
      };

      // Fallback timeout in case onload never fires for application/pdf in WebView2/WebKitGTK
      fallbackTimer = setTimeout(() => {
        if (!settled) {
          const opened = tryOpenFallback(activeUrl);
          finish(opened, opened ? 60000 : 0);
        }
      }, 1500);

      document.body.appendChild(iframe);
    });
  } catch (err) {
    console.error("Failed to print pure PDF:", err);
    cleanupNow();
    return false;
  }
}
