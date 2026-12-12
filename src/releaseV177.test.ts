import { describe, expect, test } from "bun:test";
import fs from "node:fs";
import path from "node:path";
import { APP_VERSION, APP_VERSION_TAG } from "./version";
import { isWindowsEdition } from "./utils/platform";

const ROOT = path.resolve(import.meta.dir, "..");

describe("v1.7.7 Windows India-Only Lock, Linux Freedom & Hardened Legal Compliance", () => {
  test("Windows application version matches the package, Cargo manifest, and Tauri config", () => {
    const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, "package.json"), "utf8")) as { version: string };
    const tauriConf = JSON.parse(
      fs.readFileSync(path.join(ROOT, "src-tauri", "tauri.conf.json"), "utf8")
    ) as { version: string; bundle: { licenseFile?: string } };
    const cargoToml = fs.readFileSync(path.join(ROOT, "src-tauri", "Cargo.toml"), "utf8");

    expect(APP_VERSION_TAG).toBe("v" + APP_VERSION);
    expect(pkg.version).toBe(APP_VERSION);
    expect(tauriConf.version).toBe(APP_VERSION);
    expect(cargoToml.match(/^version = "([^"]+)"/m)?.[1]).toBe(APP_VERSION);
    expect(tauriConf.bundle.licenseFile).toBe("nsis/EULA.txt");
  });

  test("NSIS EULA.txt exists and enforces strict AS-IS & user responsibility terms", () => {
    const eulaPath = path.join(ROOT, "src-tauri", "nsis", "EULA.txt");
    expect(fs.existsSync(eulaPath)).toBe(true);
    const eula = fs.readFileSync(eulaPath, "utf8");

    expect(eula).toContain("WinterShogun Tech");
    expect(eula).toContain('"AS IS" AND "AS AVAILABLE"');
    expect(eula).toContain("100% sole responsibility");
    expect(eula).toContain("SQLite");
    expect(eula).toContain("GST");
  });

  test("isWindowsEdition gates Windows exclusively while keeping Linux unrestricted", () => {
    expect(isWindowsEdition("windows")).toBe(true);
    expect(isWindowsEdition("WINDOWS")).toBe(true);
    expect(isWindowsEdition("linux")).toBe(false);
    expect(isWindowsEdition("LINUX")).toBe(false);
    expect(isWindowsEdition("macos")).toBe(false);
  });
});
