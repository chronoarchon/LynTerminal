import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import type { DownloadEvent } from "@tauri-apps/plugin-updater";
import { checkForAppUpdate, installUpdateAndRestart } from "./utils/updater";
import { APP_VERSION } from "./version";

const globals = globalThis as unknown as Record<string, unknown>;
let originalWindow: unknown;
let commands: string[];
let checkResponse: unknown;
let checkError: Error | null;
let backupError: Error | null;
let downloadError: Error | null;
let restartError: Error | null;
let events: DownloadEvent[];
let beforeDownload: (() => Promise<void>) | null;

const metadata = () => ({ rid: 7, currentVersion: APP_VERSION, version: "99.0.0", body: "Safer updates", date: "2026-12-23T00:00:00Z", rawJson: {} });

beforeEach(async () => {
  originalWindow = globals.window;
  commands = [];
  checkResponse = null;
  checkError = null;
  backupError = null;
  downloadError = null;
  restartError = null;
  events = [];
  beforeDownload = null;
  globals.window = {
    __TAURI_INTERNALS__: {
      transformCallback: () => 1,
      invoke: async (command: string, args?: Record<string, unknown>): Promise<unknown> => {
        commands.push(command);
        if (command === "plugin:updater|check") {
          if (checkError) throw checkError;
          return checkResponse;
        }
        if (command === "create_pre_update_backup") {
          expect(args?.version).toBe("99.0.0");
          if (backupError) throw backupError;
          return "/backups/preupdate.db";
        }
        if (command === "plugin:updater|download_and_install") {
          await beforeDownload?.();
          if (downloadError) throw downloadError;
          const channel = args?.onEvent as { onmessage: (event: DownloadEvent) => void };
          events.forEach((event) => channel.onmessage(event));
        }
        if (command === "plugin:process|restart" && restartError) throw restartError;
        return null;
      },
    },
  };
  await checkForAppUpdate();
  commands = [];
});

afterEach(() => { globals.window = originalWindow; });

describe("signed desktop updater", () => {
  test("handles SSR, malformed internals and browser preview without invoking native plugins", async () => {
    for (const windowValue of [undefined, {}, { __TAURI_INTERNALS__: null }, { __TAURI_INTERNALS__: {} }, { __TAURI_INTERNALS__: { invoke: () => { throw new Error("Browser shim must not run"); } } }]) {
      globals.window = windowValue;
      expect(await checkForAppUpdate()).toEqual({ supported: false, available: false, currentVersion: APP_VERSION, version: null, body: null, date: null, error: null });
    }
    await expect(installUpdateAndRestart(() => {})).rejects.toThrow("desktop app");
    expect(commands).toEqual([]);
  });

  test("an offline check returns a clean result without an unhandled rejection", async () => {
    checkError = new Error("network unavailable");
    const update = await checkForAppUpdate();
    expect(update.supported).toBe(true);
    expect(update.available).toBe(false);
    expect(update.error).toContain("offline");
  });

  test("coalesces concurrent checks and releases replaced native update resources", async () => {
    checkResponse = metadata();
    const [first, second] = await Promise.all([checkForAppUpdate(), checkForAppUpdate()]);
    expect(first).toEqual(second);
    expect(first).toMatchObject({ supported: true, available: true, version: "99.0.0", body: "Safer updates", error: null });
    expect(commands.filter((command) => command === "plugin:updater|check")).toHaveLength(1);
    checkResponse = null;
    expect((await checkForAppUpdate()).available).toBe(false);
    expect(commands).toContain("plugin:resources|close");
  });

  test("a failed safety backup blocks both download and restart", async () => {
    checkResponse = metadata();
    await checkForAppUpdate();
    commands = [];
    backupError = new Error("Snapshot integrity verification failed");
    await expect(installUpdateAndRestart(() => {})).rejects.toThrow("Snapshot integrity");
    expect(commands).toEqual(["create_pre_update_backup"]);
  });

  test("backs up before downloading, bounds progress and restarts only after installation", async () => {
    checkResponse = metadata();
    await checkForAppUpdate();
    commands = [];
    events = [{ event: "Started", data: { contentLength: 100 } }, { event: "Progress", data: { chunkLength: 25 } }, { event: "Progress", data: { chunkLength: 100 } }, { event: "Finished" }];
    const percentages: Array<number | null> = [];
    await installUpdateAndRestart((percentage) => percentages.push(percentage));
    expect(commands).toEqual(["create_pre_update_backup", "plugin:updater|download_and_install", "plugin:resources|close", "plugin:process|restart"]);
    expect(percentages).toEqual([null, 0, 25, 99, 100]);
  });

  test("unknown content length stays indeterminate until the download finishes", async () => {
    checkResponse = metadata();
    await checkForAppUpdate();
    events = [{ event: "Started", data: {} }, { event: "Progress", data: { chunkLength: 512 } }, { event: "Finished" }];
    const percentages: Array<number | null> = [];
    await installUpdateAndRestart((percentage) => percentages.push(percentage));
    expect(percentages).toEqual([null, null, null, 100]);
  });

  test("a download or signature failure never restarts the app", async () => {
    checkResponse = metadata();
    await checkForAppUpdate();
    downloadError = new Error("Signature verification failed");
    await expect(installUpdateAndRestart(() => {})).rejects.toThrow("Signature verification");
    expect(commands).not.toContain("plugin:process|restart");
  });

  test("blocks duplicate installations and checks while the update is being installed", async () => {
    checkResponse = metadata();
    await checkForAppUpdate();
    commands = [];
    beforeDownload = async () => {
      await expect(installUpdateAndRestart(() => {})).rejects.toThrow("in progress");
      expect((await checkForAppUpdate()).available).toBe(true);
    };
    await installUpdateAndRestart(() => {});
    expect(commands.filter((command) => command === "create_pre_update_backup")).toHaveLength(1);
    expect(commands).not.toContain("plugin:updater|check");
  });

  test("a restart failure tells the user to reopen and prevents reinstalling the consumed update", async () => {
    checkResponse = metadata();
    await checkForAppUpdate();
    restartError = new Error("Process restart failed");
    await expect(installUpdateAndRestart(() => {})).rejects.toThrow("Quit and reopen");
    commands = [];
    await expect(installUpdateAndRestart(() => {})).rejects.toThrow("Check for an available update");
    expect(commands).toEqual([]);
  });
});
