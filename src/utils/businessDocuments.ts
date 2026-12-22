export interface DocumentRow {
  label: string;
  value: string;
}

export interface BusinessDocument {
  company: string;
  title: string;
  rows: DocumentRow[];
  footer?: string;
}

export function documentText(document: BusinessDocument): string {
  return [document.company, document.title, "", ...document.rows.map(({ label, value }) => `${label}: ${value}`), "", document.footer ?? ""].join("\n").trim();
}

/** Draw text directly so exports work offline without DOM capture or external fonts. */
export async function downloadDocumentPng(data: BusinessDocument, filename: string): Promise<void> {
  const canvas = document.createElement("canvas");
  const context = canvas.getContext("2d");
  if (!context) throw new Error("Image export is unavailable on this device.");
  const width = 720;
  const lines: { text: string; bold: boolean; size: number }[] = [];
  const wrap = (text: string, bold: boolean, size: number) => {
    context.font = `${bold ? 600 : 400} ${size}px system-ui, sans-serif`;
    for (const paragraph of text.split("\n")) {
      let line = "";
      for (const character of paragraph) {
        if (context.measureText(line + character).width > width - 96) {
          lines.push({ text: line, bold, size });
          line = "";
        }
        line += character;
      }
      lines.push({ text: line, bold, size });
    }
  };
  wrap(data.company, true, 28);
  wrap(data.title, false, 20);
  wrap("", false, 20);
  for (const row of data.rows) wrap(`${row.label}: ${row.value}`, false, 21);
  if (data.footer) { wrap("", false, 20); wrap(data.footer, false, 18); }
  const height = 96 + lines.reduce((sum, line) => sum + line.size + 18, 0);
  canvas.width = width * 2;
  canvas.height = height * 2;
  context.scale(2, 2);
  context.fillStyle = "#ffffff";
  context.fillRect(0, 0, width, height);
  context.fillStyle = "#1D1D1F";
  let y = 48;
  context.textBaseline = "top";
  for (const line of lines) {
    context.font = `${line.bold ? 600 : 400} ${line.size}px system-ui, sans-serif`;
    context.fillText(line.text, 48, y);
    y += line.size + 18;
  }
  const blob = await new Promise<Blob>((resolve, reject) => canvas.toBlob((result) => result ? resolve(result) : reject(new Error("Could not create image.")), "image/png"));
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `${filename.replace(/[^a-zA-Z0-9_-]/g, "_")}.png`;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
