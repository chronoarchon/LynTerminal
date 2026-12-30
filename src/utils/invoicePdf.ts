import { jsPDF } from "jspdf";
import { safeHtml2Canvas } from "./safeHtml2Canvas";

type Block = { top: number; bottom: number };

// Canvas capture ignores CSS pagination. Move a cut above every intersecting
// block that fits on a fresh page, including adjacent cells in the GST grid.
export function pageRanges(height: number, capacity: number, blocks: Block[]): Block[] {
  if (!Number.isFinite(height) || !Number.isFinite(capacity) || height <= 0 || capacity <= 0) {
    return [];
  }
  const pages: Block[] = [];
  const ordered = [...blocks].sort((a, b) => b.top - a.top);
  for (let top = 0; top < height;) {
    const fallbackBottom = Math.min(top + capacity, height);
    let bottom = fallbackBottom;
    for (const block of ordered) {
      if (block.top <= top) break;
      if (block.top < bottom && block.bottom > bottom && block.bottom - block.top <= capacity) {
        bottom = block.top;
      }
    }
    if (bottom <= top) {
      bottom = fallbackBottom;
    }
    pages.push({ top, bottom });
    top = bottom;
  }
  return pages;
}

const options = { scale: 2, useCORS: true, logging: false, backgroundColor: "#fff", scrollX: 0, scrollY: 0 };

export async function invoicePdf(element: HTMLElement, format: "A4" | "58mm" | "80mm") {
  await document.fonts.ready;
  if (format !== "A4") {
    const canvas = await safeHtml2Canvas(element, options);
    const width = format === "58mm" ? 58 : 80;
    const height = canvas.height * width / canvas.width;
    const pdf = new jsPDF({ unit: "mm", format: [width, Math.max(80, height + 4)] });
    pdf.addImage(canvas, "PNG", 0, 2, width, height);
    return pdf;
  }

  const pdf = new jsPDF({ unit: "mm", format: "a4" });
  const margin = 10;
  const width = pdf.internal.pageSize.getWidth() - 2 * margin;
  const height = pdf.internal.pageSize.getHeight() - 2 * margin;
  // Use the paper width even when the preview is in a narrow or scrolled modal.
  const sheet = element.cloneNode(true) as HTMLElement;
  sheet.classList.add("invoice-capture");
  sheet.setAttribute("aria-hidden", "true");
  document.body.appendChild(sheet);
  try {
    await Promise.all(Array.from(sheet.querySelectorAll("img"), img => img.decode().catch(() => {})));
    await document.fonts.ready;
    const bounds = sheet.getBoundingClientRect();
    if (bounds.width <= 0 || bounds.height <= 0) {
      throw new Error("Invoice layout has zero dimensions; cannot render PDF.");
    }
    const mmPerPx = width / bounds.width;
    const capacity = Math.floor(height / mmPerPx);
    if (capacity <= 0) {
      throw new Error("Invoice PDF page capacity is invalid.");
    }
    const blocks = Array.from(sheet.querySelectorAll(".print-avoid-break, tr, thead"), node => {
      const rect = node.getBoundingClientRect();
      const firstRow = node.matches("thead") ? node.parentElement?.querySelector("tbody tr") : null;
      return {
        top: Math.round(rect.top - bounds.top),
        bottom: Math.round((firstRow?.getBoundingClientRect().bottom ?? rect.bottom) - bounds.top),
      };
    });
    const pages = pageRanges(Math.ceil(bounds.height), capacity, blocks);
    for (const { top, bottom } of pages) {
      const canvas = await safeHtml2Canvas(sheet, { ...options, y: top, height: bottom - top });
      if (top > 0) pdf.addPage();
      pdf.addImage(canvas, "PNG", margin, margin, width, (bottom - top) * mmPerPx);
    }
    return pdf;
  } finally {
    sheet.remove();
  }
}
