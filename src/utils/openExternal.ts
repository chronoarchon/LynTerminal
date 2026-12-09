/**
 * Opens an external HTTP/HTTPS URL through Tauri's opener plugin when running inside
 * the native desktop container, falling back cleanly to window.open in browser mode.
 */
export async function openExternalUrl(url: string): Promise<void> {
  const safe = url.trim();
  if (!safe || (!safe.startsWith("https://") && !safe.startsWith("http://"))) {
    return;
  }
  try {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(safe);
  } catch {
    if (typeof window !== "undefined") {
      window.open(safe, "_blank", "noopener,noreferrer");
    }
  }
}
