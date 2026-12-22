import { useState } from "react";
import { Copy, Download, Printer, Share2 } from "lucide-react";
import { type BusinessDocument, documentText, downloadDocumentPng } from "../../utils/businessDocuments";
import { copyShareText } from "../../utils/shareSummary";
import { openExternalUrl } from "../../utils/openExternal";
import { printSection } from "../../utils/printSection";

interface DocumentPreviewProps {
  document: BusinessDocument;
  filename: string;
  share?: boolean;
}

const actionClass = "px-3 py-2 rounded-lg border border-black/10 flex items-center gap-2 hover:bg-neutral-50 disabled:opacity-50";

export function DocumentPreview({ document: data, filename, share = false }: DocumentPreviewProps) {
  const [status, setStatus] = useState("");
  const [exporting, setExporting] = useState(false);
  const text = documentText(data);
  const handleCopy = async () => {
    const copied = await copyShareText(text);
    setStatus(copied ? "Copied to clipboard." : "Could not copy. Select the document text to copy it.");
  };
  const handleDownload = async () => {
    setExporting(true);
    try {
      await downloadDocumentPng(data, filename);
      setStatus("PNG downloaded.");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setExporting(false);
    }
  };
  const handleWhatsApp = () => openExternalUrl(`https://wa.me/?text=${encodeURIComponent(text)}`);
  const handleShare = async () => {
    try {
      if (navigator.share) await navigator.share({ title: data.title, text });
      else await handleWhatsApp();
    } catch (error) {
      if (!(error instanceof DOMException && error.name === "AbortError")) setStatus("Sharing failed. Use WhatsApp or copy the text.");
    }
  };
  return (
    <>
      <div data-printable="true" className="rounded-xl border border-black/[0.08] bg-white p-5 space-y-4 select-text">
        <div className="border-b border-black/[0.08] pb-4">
          <h3 className="font-semibold text-lg break-words">{data.company}</h3>
          <p className="text-sm text-neutral-500">{data.title}</p>
        </div>
        <dl className="space-y-3 text-sm">
          {data.rows.map(({ label, value }) => (
            <div key={label} className="flex justify-between gap-5">
              <dt className="text-neutral-500">{label}</dt>
              <dd className="font-medium text-right whitespace-pre-wrap break-words min-w-0">{value}</dd>
            </div>
          ))}
        </dl>
        {data.footer && <p className="text-xs text-neutral-500 border-t border-black/[0.08] pt-4">{data.footer}</p>}
      </div>
      <div className="flex flex-wrap gap-2 no-print text-xs font-semibold">
        <button type="button" className={actionClass} onClick={handleCopy}>
          <Copy size={14} />{share ? "Copy Formatted Text" : "Copy Text"}
        </button>
        <button type="button" disabled={exporting} className={actionClass} onClick={handleDownload}>
          <Download size={14} />{exporting ? "Exporting…" : "Download PNG"}
        </button>
        <button type="button" className={actionClass} onClick={printSection}>
          <Printer size={14} />Print
        </button>
        {share && (
          <>
            <button type="button" className="px-3 py-2 rounded-lg bg-[#0071E3] text-white flex items-center gap-2" onClick={handleShare}>
              <Share2 size={14} />Share
            </button>
            <button type="button" className={actionClass} onClick={handleWhatsApp}>WhatsApp</button>
          </>
        )}
      </div>
      <p role="status" className="text-xs text-neutral-500 no-print">{status}</p>
    </>
  );
}
