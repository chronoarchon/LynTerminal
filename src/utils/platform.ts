/**
 * Cross-platform UI helpers for macOS, Linux, and Windows platform gating.
 */
export function isMacPlatform(): boolean {
  if (typeof navigator === "undefined") return false;
  const uaPlatform = (navigator as unknown as { userAgentData?: { platform?: string } }).userAgentData?.platform;
  const platformStr = uaPlatform || navigator.platform || navigator.userAgent || "";
  return /mac|iphone|ipad|ipod/i.test(platformStr);
}

/**
 * Returns true when running the Windows Edition (locked to India INR & GST).
 * Explicit backend platform values ("linux", "macos", "windows") always take precedence.
 */
export function isWindowsEdition(platform?: string | null): boolean {
  const normalized = (platform || "").trim().toLowerCase();
  if (normalized === "windows") return true;
  if (normalized === "linux" || normalized === "macos") return false;
  if (typeof navigator === "undefined") return false;
  const uaPlatform = (navigator as unknown as { userAgentData?: { platform?: string } }).userAgentData?.platform;
  const platformStr = uaPlatform || navigator.platform || navigator.userAgent || "";
  return /win/i.test(platformStr);
}

export function formatShortcut(key: string): string {
  return isMacPlatform() ? `⌘${key}` : `Ctrl+${key}`;
}
