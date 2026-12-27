import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { api } from "../services/api";
import { APP_VERSION } from "../version";

export interface AppUpdateResult {
  supported: boolean;
  available: boolean;
  currentVersion: string;
  version: string | null;
  body: string | null;
  date: string | null;
  error: string | null;
}

export class UpdateRestartRequiredError extends Error {}

export function supportsAppUpdates(): boolean {
  if (typeof window === "undefined") return false;
  const internals: unknown = (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  // The browser preview supplies an invoke shim, but has no native IPC channels.
  return typeof internals === "object" && internals !== null
    && "invoke" in internals && typeof internals.invoke === "function"
    && "transformCallback" in internals && typeof internals.transformCallback === "function";
}

let pendingUpdate: Update | null = null;
let checking: Promise<AppUpdateResult> | null = null;
let installing = false;

function result(error: string | null = null): AppUpdateResult {
  return {
    supported: supportsAppUpdates(),
    available: pendingUpdate !== null,
    currentVersion: pendingUpdate?.currentVersion ?? APP_VERSION,
    version: pendingUpdate?.version ?? null,
    body: pendingUpdate?.body ?? null,
    date: pendingUpdate?.date ?? null,
    error,
  };
}

export async function checkForAppUpdate(): Promise<AppUpdateResult> {
  if (!supportsAppUpdates()) return { ...result(), available: false };
  if (installing) return result();
  if (checking) return checking;
  checking = (async () => {
    try {
      const update = await check({ timeout: 45_000 });
      const previous = pendingUpdate;
      pendingUpdate = update;
      // Repeated checks must release the previous native resource.
      await previous?.close().catch(() => {});
      return result();
    } catch {
      return result("Unable to check for updates. You may be offline or the update server timed out. Please try again later.");
    } finally {
      checking = null;
    }
  })();
  return checking;
}

/** A null percentage means that the server did not provide a download size. */
export async function installUpdateAndRestart(onProgress: (percentage: number | null) => void): Promise<void> {
  if (!supportsAppUpdates()) throw new Error("Software updates are available in the desktop app.");
  if (installing || checking) throw new Error("Another update operation is in progress.");
  const update = pendingUpdate;
  if (!update) throw new Error("Check for an available update before installing.");
  installing = true;
  try {
    // Fail closed: SQLite checkpoint, verified snapshot and vault copy must succeed first.
    await api.createPreUpdateBackup(update.version);
    let downloaded = 0;
    let total: number | undefined;
    onProgress(null);
    await update.downloadAndInstall((event) => {
      if (event.event === "Started") {
        downloaded = 0;
        total = event.data.contentLength;
        onProgress(total && total > 0 ? 0 : null);
      } else if (event.event === "Progress") {
        downloaded += event.data.chunkLength;
        onProgress(total && total > 0 ? Math.min(99, Math.max(0, Math.round(downloaded / total * 100))) : null);
      } else {
        onProgress(100);
      }
    });
    pendingUpdate = null;
    await update.close().catch(() => {});
    try {
      // Windows exits during installation; other desktop platforms reach this call.
      await relaunch();
    } catch {
      throw new UpdateRestartRequiredError("The update was installed. Quit and reopen LynTerminal to finish restarting.");
    }
  } finally {
    installing = false;
  }
}
