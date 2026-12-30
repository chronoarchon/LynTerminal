#!/usr/bin/env bun
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { spawnSync } from "node:child_process";

const ROOT = path.resolve(import.meta.dir, "..");
const SEMVER_RE = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

interface VersionTarget {
  file: string;
  label: string;
  platform?: "linux" | "legacy";
  readVersion: (content: string) => string;
  updateVersion: (content: string, nextVersion: string) => string;
}

const VERSION_TARGETS: VersionTarget[] = [
  {
    file: "package.json",
    label: "package.json",
    readVersion: (c) => {
      const parsed = JSON.parse(c) as { version?: string };
      return parsed.version ?? "";
    },
    updateVersion: (c, v) =>
      c
        .replace(/"version":\s*"[^"]+"/, `"version": "${v}"`)
        .replace(/"description":\s*"LynTerminal v[^ ]+/, `"description": "LynTerminal v${v}`),
  },
  {
    file: "src-tauri/Cargo.toml",
    label: "src-tauri/Cargo.toml",
    readVersion: (c) => c.match(/^version\s*=\s*"([^"]+)"/m)?.[1] ?? "",
    updateVersion: (c, v) =>
      c
        .replace(/^version\s*=\s*"[^"]+"/m, `version = "${v}"`)
        .replace(/^description\s*=\s*"LynTerminal v[^ ]+/m, `description = "LynTerminal v${v}`),
  },
  {
    file: "src-tauri/Cargo.lock",
    label: "src-tauri/Cargo.lock (lynterminal)",
    readVersion: (c) =>
      c.match(/\[\[package\]\]\r?\nname = "lynterminal"\r?\nversion = "([^"]+)"/)?.[1] ?? "",
    updateVersion: (c, v) =>
      c.replace(
        /(\[\[package\]\]\r?\nname = "lynterminal"\r?\nversion = )"[^"]+"/,
        `$1"${v}"`
      ),
  },
  {
    file: "src-tauri/tauri.conf.json",
    label: "src-tauri/tauri.conf.json",
    readVersion: (c) => {
      const parsed = JSON.parse(c) as { version?: string };
      return parsed.version ?? "";
    },
    updateVersion: (c, v) => c.replace(/"version":\s*"[^"]+"/, `"version": "${v}"`),
  },
  {
    file: "src/version.ts",
    label: "src/version.ts",
    readVersion: (c) => c.match(/APP_VERSION\s*=\s*"([^"]+)"/)?.[1] ?? "",
    updateVersion: (c, v) => c.replace(/APP_VERSION\s*=\s*"[^"]+"/, `APP_VERSION = "${v}"`),
  },
  {
    file: "install.sh",
    label: "install.sh",
    platform: "linux",
    readVersion: (c) => c.match(/^VERSION="([^"]+)"/m)?.[1] ?? "",
    updateVersion: (c, v) => c.replace(/^VERSION="[^"]+"/m, `VERSION="${v}"`),
  },
  {
    file: "install.ps1",
    label: "install.ps1",
    readVersion: (c) => c.match(/^\$fallbackTag\s*=\s*"v([^"]+)"/m)?.[1] ?? "",
    updateVersion: (c, v) =>
      c
        .replace(/^\$fallbackTag\s*=\s*"v[^"]+"/m, `$fallbackTag = "v${v}"`)
        .replace(
          /^\$defaultAssetName\s*=\s*"lynterminal_[^_]+_x64-setup\.exe"/m,
          `$defaultAssetName = "lynterminal_${v}_x64-setup.exe"`
        ),
  },
  {
    file: "install.cmd",
    label: "install.cmd",
    readVersion: (c) => c.match(/lynterminal_(\d+\.\d+\.\d+)_x64-setup\.exe/)?.[1] ?? "",
    updateVersion: (c, v) =>
      c
        .replace(/lynterminal_\d+\.\d+\.\d+_x64-setup\.exe/g, `lynterminal_${v}_x64-setup.exe`)
        .replace(/lynterminal_\d+\.\d+\.\d+_setup\.exe/g, `lynterminal_${v}_setup.exe`)
        .replace(/releases\/download\/v\d+\.\d+\.\d+\//g, `releases/download/v${v}/`)
        .replace(/LynTerminal v\d+\.\d+\.\d+/g, `LynTerminal v${v}`),
  },
  {
    file: "update.sh",
    label: "update.sh",
    platform: "linux",
    readVersion: (c) => c.match(/LATEST_TAG="v([^"]+)"/)?.[1] ?? "dynamic",
    updateVersion: (c, v) => c.replace(/LATEST_TAG="v[^"]+"/g, `LATEST_TAG="v${v}"`),
  },
  {
    file: "uninstall.sh",
    label: "uninstall.sh",
    platform: "legacy",
    readVersion: (c) => c.match(/^VERSION="([^"]+)"/m)?.[1] ?? "",
    updateVersion: (c, v) => c.replace(/^VERSION="[^"]+"/m, `VERSION="${v}"`),
  },
  {
    file: "packaging/arch/PKGBUILD",
    label: "packaging/arch/PKGBUILD",
    platform: "linux",
    readVersion: (c) => c.match(/^pkgver=([^\r\n]+)/m)?.[1]?.trim() ?? "",
    updateVersion: (c, v) =>
      c
        .replace(/^pkgver=[^\r\n]+/m, `pkgver=${v}`)
        .replace(/LynTerminal v\d+\.\d+\.\d+/g, `LynTerminal v${v}`),
  },
  {
    file: "public/lynterminal.desktop",
    label: "public/lynterminal.desktop",
    platform: "linux",
    readVersion: (c) => c.match(/GenericName=POS & GST Accounting OS v([^\r\n]+)/)?.[1]?.trim() ?? "",
    updateVersion: (c, v) =>
      c
        .replace(/GenericName=POS & GST Accounting OS v[^\r\n]+/, `GenericName=POS & GST Accounting OS v${v}`)
        .replace(/Comment=LynTerminal v\d+\.\d+\.\d+/g, `Comment=LynTerminal v${v}`),
  },
  {
    file: "src-tauri/nsis/EULA.txt",
    label: "src-tauri/nsis/EULA.txt",
    readVersion: (c) => c.match(/Windows Edition[^\r\n]* Version (\d+\.\d+\.\d+)/)?.[1] ?? "",
    updateVersion: (c, v) =>
      c.replace(/(Windows Edition[^\r\n]* Version )\d+\.\d+\.\d+/, (_match, prefix: string) => prefix + v),
  },
];

function readRepoFile(relPath: string): string {
  const full = path.join(ROOT, relPath);
  if (!fs.existsSync(full)) {
    throw new Error(`Missing required repository file: ${relPath}`);
  }
  return fs.readFileSync(full, "utf8");
}

function writeRepoFile(relPath: string, content: string): void {
  fs.writeFileSync(path.join(ROOT, relPath), content, "utf8");
}

function runCmd(cmd: string, args: string[], cwd = ROOT): void {
  console.log(`\n> ${cmd} ${args.join(" ")}`);
  const res = spawnSync(cmd, args, { cwd, stdio: "inherit", shell: false });
  if (res.error) {
    throw res.error;
  }
  if (res.status !== 0) {
    throw new Error(`Command failed (${res.status ?? "unknown"}): ${cmd} ${args.join(" ")}`);
  }
}

function cmdVersion(): number {
  const results = VERSION_TARGETS.map((target) => {
    const content = readRepoFile(target.file);
    return { ...target, version: target.readVersion(content) };
  });
  const applicationVersion = results[0].version;
  const linuxVersion = results.find((result) => result.file === "install.sh")?.version;
  let mismatch = false;
  for (const r of results) {
    const expectedVersion = r.platform === "linux" ? linuxVersion
      : r.platform === "legacy" ? r.version : applicationVersion;
    const ok =
      (r.file === "update.sh" && r.version === "dynamic") ||
      (r.version === expectedVersion && SEMVER_RE.test(r.version));
    if (!ok) mismatch = true;
    console.log(`${ok ? "[OK]  " : "[DIFF]"} ${r.label.padEnd(36)} ${r.version || "<MISSING>"}`);
  }
  return mismatch ? 1 : 0;
}

function cmdBump(nextVersion: string, dryRun: boolean, windowsOnly: boolean): number {
  if (!SEMVER_RE.test(nextVersion)) {
    console.error(`Error: '${nextVersion}' is not a valid semver (expected X.Y.Z).`);
    return 1;
  }

  let changed = 0;
  const targets = windowsOnly ? VERSION_TARGETS.filter((target) => !target.platform) : VERSION_TARGETS;
  for (const target of targets) {
    const before = readRepoFile(target.file);
    const after = target.updateVersion(before, nextVersion);
    const detectedAfter = target.readVersion(after);
    if (detectedAfter !== nextVersion) {
      throw new Error(
        `Version update verification failed on ${target.file}: expected ${nextVersion}, got '${detectedAfter}'`
      );
    }
    if (before !== after) {
      changed++;
      console.log(`${dryRun ? "[DRY-RUN] Would update" : "[UPDATED]"} ${target.file} -> ${nextVersion}`);
      if (!dryRun) {
        writeRepoFile(target.file, after);
      }
    } else {
      console.log(`[UNCHANGED] ${target.file} (${nextVersion})`);
    }
  }
  console.log(`\nVersion sync ${dryRun ? "previewed" : "completed"}: ${changed} file(s) changed.`);
  return 0;
}

function assertGate(condition: boolean, label: string, detail?: string): void {
  if (!condition) {
    throw new Error(`QA Gate Failed [${label}]${detail ? `: ${detail}` : ""}`);
  }
  console.log(`[PASS] ${label}`);
}

function cmdCheck(opts: { skipRust: boolean; skipBuild: boolean }): number {
  console.log("=== LynTerminal Release QA Gates ===");

  // 1. Version drift across all targets
  if (cmdVersion() !== 0) {
    throw new Error("Version drift detected across workspace files. Run `bun run release bump <X.Y.Z>`.");
  }
  assertGate(true, "Application and Linux distribution versions match their respective release targets");

  // 2. Option A updater disabled & keygen stripped static verification
  const dbRs = readRepoFile("src-tauri/src/db.rs");
  const commandsRs = readRepoFile("src-tauri/src/commands.rs");
  const gstRs = readRepoFile("src-tauri/src/gst.rs");
  const printerRs = readRepoFile("src-tauri/src/printer.rs");
  const tauriConf = readRepoFile("src-tauri/tauri.conf.json");
  const releaseYml = readRepoFile(".github/workflows/release.yml");
  const trialTestRs = readRepoFile("src-tauri/tests/trial_and_license_test.rs");
  const invoicesViewTsx = readRepoFile("src/components/InvoicesView.tsx");
  const browserMockTs = readRepoFile("src/browserMock.ts");

  assertGate(
    /#\[cfg\(test\)\]\s*[\r\n]+\s*pub fn generate_offline_license_key/.test(dbRs),
    "Client release keygen gated behind #[cfg(test)] in db.rs"
  );
  assertGate(
    !/pub const LICENSE_SECRET_SALT/.test(dbRs),
    "LICENSE_SECRET_SALT is private inside db.rs"
  );
  assertGate(
    !trialTestRs.includes("generate_offline_license_key"),
    "Integration test uses verified commercial license fixtures instead of release keygen export"
  );
  assertGate(
    !dbRs.includes('let _ = conn.execute("ALTER TABLE'),
    "Checked schema column migrations (no silent ALTER TABLE error swallowing)"
  );

  // Check production modules have zero .lock().unwrap() mutex panics
  const stripTests = (src: string, marker: string) =>
    src.split(marker.replace(/\n/g, "\r\n"))[0]?.split(marker)[0] ?? src;
  const dbProdSection = stripTests(dbRs, "#[cfg(test)]\nmod db_unit_tests");
  assertGate(
    !dbProdSection.includes(".lock().unwrap()") &&
      !stripTests(commandsRs, "#[cfg(test)]").includes(".lock().unwrap()") &&
      !stripTests(gstRs, "#[cfg(test)]").includes(".lock().unwrap()") &&
      !stripTests(printerRs, "#[cfg(test)]").includes(".lock().unwrap()"),
    "Zero .lock().unwrap() mutex panics in production db/commands/gst/printer paths"
  );
  assertGate(
    dbRs.includes("PRAGMA user_version") && dbRs.includes("CURRENT_SCHEMA_VERSION"),
    "PRAGMA user_version schema versioning present"
  );

  assertGate(
    commandsRs.includes("has_update: false") && !tauriConf.includes("tauri-plugin-updater"),
    "Option A in-app self-updater cleanly disabled in backend and tauri.conf.json"
  );
  assertGate(
    browserMockTs.includes("has_update: false") &&
      browserMockTs.includes("APP_VERSION") &&
      !/["']1\.7\.[0-4]["']/.test(browserMockTs),
    "browserMock AppUpdateInfo contract aligned with Option A and APP_VERSION"
  );
  assertGate(
    !/[^a-zA-Z0-9_]alert\(/.test(invoicesViewTsx),
    "InvoicesView uses non-blocking appleAlert instead of native browser alert()"
  );
  assertGate(
    (releaseYml.includes("releaseDraft: true") || releaseYml.includes("--draft")) &&
      !/gh release upload[^\n]*\|\|\s*true/.test(releaseYml),
    "Release workflow creates draft release and never masks gh release upload failures with || true"
  );

  // Check Logo/SettingsView use APP_VERSION / APP_VERSION_TAG cleanly with no stale v1.7.0-v1.7.4 strings
  const logoTsx = readRepoFile("src/components/Logo.tsx");
  const settingsTsx = readRepoFile("src/components/SettingsView.tsx");
  assertGate(
    logoTsx.includes("APP_VERSION") &&
      settingsTsx.includes("APP_VERSION_TAG") &&
      !/v1\.7\.[0-4]/.test(logoTsx) &&
      !/v1\.7\.[0-4]/.test(settingsTsx),
    "Logo and SettingsView use single-source APP_VERSION with no stale hardcoded version strings"
  );

  // 3. Frontend tests & TypeScript / Vite build
  const bunBin = process.execPath || "bun";
  runCmd(bunBin, ["test"]);
  if (!opts.skipBuild) {
    runCmd(bunBin, ["run", "build"]);
  } else {
    console.log("[SKIP] bun run build (--skip-build)");
  }

  // 4. Backend Rust test suite
  if (!opts.skipRust) {
    runCmd("cargo", ["test", "--manifest-path", "src-tauri/Cargo.toml", "--", "--test-threads=1"]);
  } else {
    console.log("[SKIP] cargo test (--skip-rust)");
  }

  console.log("\nAll Release QA gates passed cleanly.");
  return 0;
}

const ASSET_EXTENSIONS = [
  ".exe",
  ".msi",
  ".dmg",
  ".deb",
  ".rpm",
  ".pkg.tar.zst",
  ".AppImage",
  ".app.tar.gz",
  ".gz",
];

function collectReleaseFiles(dir: string): string[] {
  const out: string[] = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      out.push(...collectReleaseFiles(full));
    } else if (entry.isFile()) {
      if (entry.name === "SHA256SUMS.txt") continue;
      if (ASSET_EXTENSIONS.some((ext) => entry.name.endsWith(ext))) {
        out.push(full);
      }
    }
  }
  return out;
}

function cmdChecksums(dirArg: string, outputArg?: string): number {
  const targetDir = path.resolve(ROOT, dirArg);
  if (!fs.existsSync(targetDir)) {
    throw new Error(`Assets directory does not exist: ${targetDir}`);
  }
  const files = collectReleaseFiles(targetDir);
  if (files.length === 0) {
    throw new Error(`No release asset files found under: ${targetDir}`);
  }

  const lines: { name: string; line: string }[] = [];
  const seenNames = new Set<string>();
  for (const f of files) {
    const stat = fs.statSync(f);
    if (stat.size <= 0) {
      throw new Error(`Release asset is empty (0 bytes): ${f}`);
    }
    const base = path.basename(f);
    if (seenNames.has(base)) {
      throw new Error(`Duplicate asset basename '${base}' in checksum directory: ${f}`);
    }
    seenNames.add(base);
    const hash = crypto.createHash("sha256");
    hash.update(fs.readFileSync(f));
    const digest = hash.digest("hex").toLowerCase();
    lines.push({ name: base, line: `${digest}  ${base}` });
  }

  lines.sort((a, b) => a.name.localeCompare(b.name));
  const outPath = outputArg ? path.resolve(ROOT, outputArg) : path.join(targetDir, "SHA256SUMS.txt");
  fs.writeFileSync(outPath, `${lines.map((l) => l.line).join("\n")}\n`, "utf8");
  console.log(`Generated ${outPath} with ${lines.length} checksum(s):`);
  for (const l of lines) {
    console.log(`  ${l.line}`);
  }
  return 0;
}

function cmdVerifyBinary(binArg: string): number {
  const binPath = path.resolve(ROOT, binArg);
  if (!fs.existsSync(binPath)) {
    throw new Error(`Binary not found: ${binPath}`);
  }
  const buf = fs.readFileSync(binPath);
  if (buf.length < 1024) {
    throw new Error(`Binary looks unexpectedly small (${buf.length} bytes): ${binPath}`);
  }
  const forbiddenStrings = ["generate_offline_license_key", "WSACT2TEST"];
  for (const forbidden of forbiddenStrings) {
    if (buf.includes(Buffer.from(forbidden, "utf8"))) {
      throw new Error(`Forbidden test/keygen symbol '${forbidden}' found in release binary: ${binPath}`);
    }
  }
  console.log(`[PASS] Release binary verified clean (no keygen/test-cert symbols present): ${binPath}`);
  return 0;
}

function printHelp(): void {
  console.log(`LynTerminal Release CLI

Usage:
  bun run release version
  bun run release bump <X.Y.Z> [--windows-only] [--dry-run]
  bun run release check [--skip-rust] [--skip-build]
  bun run release checksums <assets-dir> [--output <path>]
  bun run release verify-binary <binary-path>
  bun run release prepare <X.Y.Z> [--windows-only] [--dry-run] [--skip-rust] [--skip-build]
`);
}

function main(): number {
  const args = process.argv.slice(2);
  const sub = args[0];
  if (!sub || sub === "-h" || sub === "--help" || sub === "help") {
    printHelp();
    return 0;
  }

  const dryRun = args.includes("--dry-run");
  const windowsOnly = args.includes("--windows-only");
  const skipRust = args.includes("--skip-rust");
  const skipBuild = args.includes("--skip-build");

  switch (sub) {
    case "version":
    case "status":
      return cmdVersion();
    case "bump": {
      const ver = args[1];
      if (!ver || ver.startsWith("--")) {
        console.error("Usage: bun run release bump <X.Y.Z> [--windows-only] [--dry-run]");
        return 1;
      }
      return cmdBump(ver, dryRun, windowsOnly);
    }
    case "check":
    case "qa":
      return cmdCheck({ skipRust, skipBuild });
    case "checksums": {
      const dir = args[1];
      if (!dir || dir.startsWith("--")) {
        console.error("Usage: bun run release checksums <assets-dir> [--output <path>]");
        return 1;
      }
      const outIdx = args.indexOf("--output");
      const outPath = outIdx >= 0 ? args[outIdx + 1] : undefined;
      return cmdChecksums(dir, outPath);
    }
    case "verify-binary": {
      const bin = args[1];
      if (!bin || bin.startsWith("--")) {
        console.error("Usage: bun run release verify-binary <binary-path>");
        return 1;
      }
      return cmdVerifyBinary(bin);
    }
    case "prepare": {
      const ver = args[1];
      if (!ver || ver.startsWith("--")) {
        console.error("Usage: bun run release prepare <X.Y.Z> [--dry-run]");
        return 1;
      }
      const bumpRc = cmdBump(ver, dryRun, windowsOnly);
      if (bumpRc !== 0) return bumpRc;
      if (dryRun) {
        console.log("\n[DRY-RUN] Skipping destructive release prepare tag; running QA checks...");
      }
      return cmdCheck({ skipRust, skipBuild });
    }
    default:
      console.error(`Unknown subcommand: ${sub}`);
      printHelp();
      return 1;
  }
}

try {
  process.exitCode = main();
} catch (err) {
  console.error(`\n[ERROR] ${err instanceof Error ? err.message : String(err)}`);
  process.exitCode = 1;
}
