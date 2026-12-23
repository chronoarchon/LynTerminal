import { useSyncExternalStore } from "react";
import { checkForAppUpdate, installUpdateAndRestart, supportsAppUpdates, UpdateRestartRequiredError, type AppUpdateResult } from "../utils/updater";
import { APP_VERSION } from "../version";

export const AUTO_UPDATE_CHECK_KEY = "lynterminal_auto_check_updates";
type UpdatePhase = "idle" | "checking" | "backing-up" | "downloading" | "installing";

function readAutoCheck(): boolean {
  try { return localStorage.getItem(AUTO_UPDATE_CHECK_KEY) !== "false"; }
  catch { return true; }
}

interface UpdateState extends AppUpdateResult {
  autoCheck: boolean;
  phase: UpdatePhase;
  progress: number | null;
  checked: boolean;
  preferenceError: string | null;
}

let state: UpdateState = {
  supported: supportsAppUpdates(), available: false, currentVersion: APP_VERSION,
  version: null, body: null, date: null, error: null,
  autoCheck: readAutoCheck(), phase: "idle", progress: null, checked: false, preferenceError: null,
};
const listeners = new Set<() => void>();
const subscribe = (listener: () => void) => { listeners.add(listener); return () => { listeners.delete(listener); }; };
const getSnapshot = () => state;
function publish(next: Partial<UpdateState>) {
  state = { ...state, ...next };
  listeners.forEach((listener) => listener());
}

export async function checkSoftwareUpdate(): Promise<void> {
  if (state.phase !== "idle") return;
  publish({ phase: "checking", error: null });
  const update = await checkForAppUpdate();
  publish({ ...update, phase: "idle", checked: true, progress: null });
}

export async function installSoftwareUpdate(): Promise<void> {
  if (state.phase !== "idle" || !state.available) return;
  publish({ phase: "backing-up", progress: null, error: null });
  try {
    await installUpdateAndRestart((progress) => {
      publish({ progress, phase: progress === 100 ? "installing" : "downloading" });
    });
    publish({ phase: "idle", available: false });
  } catch (error: unknown) {
    publish({
      phase: "idle", progress: null,
      available: error instanceof UpdateRestartRequiredError ? false : state.available,
      error: error instanceof Error ? error.message : typeof error === "string" ? error : "Update failed. Please try again.",
    });
  }
}

export function setAutoCheck(autoCheck: boolean): void {
  try {
    localStorage.setItem(AUTO_UPDATE_CHECK_KEY, String(autoCheck));
    publish({ autoCheck, preferenceError: null });
  } catch {
    publish({ preferenceError: "The startup preference could not be saved. Please try again." });
  }
}

let started = false;
export function startAppUpdater(): void {
  if (started) return;
  started = true;
  if (state.autoCheck && supportsAppUpdates()) void checkSoftwareUpdate();
}

export function useAppUpdater() {
  return useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
}
