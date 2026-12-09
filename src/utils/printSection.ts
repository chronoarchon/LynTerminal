export function printSection(): void {
  document.body.classList.add("printing-section");
  const cleanup = () => {
    document.body.classList.remove("printing-section");
    window.removeEventListener("afterprint", cleanup);
  };
  window.addEventListener("afterprint", cleanup);
  window.print();
  setTimeout(cleanup, 1000);
}

export function printAlignmentTestSlip(opts: {
  businessName: string;
  paperWidth: string;
  versionTag: string;
}): boolean {
  if (
    typeof document === "undefined" ||
    typeof window === "undefined" ||
    typeof window.print !== "function"
  ) {
    return false;
  }

  const existing = document.getElementById("lynterminal-test-print-slip");
  if (existing) {
    existing.remove();
  }

  const slip = document.createElement("div");
  slip.id = "lynterminal-test-print-slip";
  slip.setAttribute("data-printable", "true");
  const is58 = opts.paperWidth === "58mm";
  const is80 = opts.paperWidth === "80mm";
  slip.className = is58
    ? "thermal-receipt-58"
    : is80
      ? "thermal-receipt"
      : "max-w-[190mm] mx-auto p-6 bg-white text-black";
  slip.style.background = "#ffffff";
  slip.style.color = "#000000";
  slip.style.fontFamily = is58 || is80 ? "monospace" : "system-ui, sans-serif";
  slip.style.textAlign = "center";

  const scopedStyle = document.createElement("style");
  scopedStyle.textContent =
    "#lynterminal-test-print-slip { display: none; } @media print { #lynterminal-test-print-slip { display: block !important; position: static !important; } }";

  const title = document.createElement("div");
  title.style.fontWeight = "700";
  title.style.fontSize = is58 ? "13px" : is80 ? "15px" : "18px";
  title.style.marginBottom = "6px";
  title.textContent = opts.businessName || "LynTerminal Store";

  const line1 = document.createElement("div");
  line1.style.fontSize = is58 ? "10px" : is80 ? "12px" : "13px";
  line1.textContent = `Printer Alignment Test (${opts.paperWidth})`;

  const line2 = document.createElement("div");
  line2.style.fontSize = is58 ? "10px" : is80 ? "12px" : "13px";
  line2.style.marginTop = "4px";
  line2.textContent = "Test Item x 1  |  Total: 118.00";

  const line3 = document.createElement("div");
  line3.style.fontSize = is58 ? "9px" : is80 ? "11px" : "12px";
  line3.style.marginTop = "8px";
  line3.style.borderTop = "1px dashed #999";
  line3.style.paddingTop = "6px";
  line3.textContent = `Powered by LynTerminal ${opts.versionTag}`;

  slip.append(scopedStyle, title, line1, line2, line3);
  document.body.appendChild(slip);
  document.body.classList.add("printing-doc");

  let cleaned = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const cleanup = () => {
    if (cleaned) return;
    cleaned = true;
    if (timer !== undefined) clearTimeout(timer);
    document.body.classList.remove("printing-doc");
    slip.remove();
    window.removeEventListener("afterprint", cleanup);
  };

  window.addEventListener("afterprint", cleanup);
  timer = setTimeout(cleanup, 1500);
  try {
    window.print();
    return true;
  } catch {
    cleanup();
    return false;
  }
}
