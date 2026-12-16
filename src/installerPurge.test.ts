import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

describe("Windows installer data purge", () => {
  test("the app stores persistent state under Tauri's bundle-id purge root", () => {
    const db = readFileSync(join(import.meta.dir, "../src-tauri/src/db.rs"), "utf8");
    expect(db).toContain('appdata.join("com.lynterminal.app")');
    expect(db).toMatch(/\.join\("com\.lynterminal\.app"\)\s*\.join\("lynterminal\.db"\)/);
    expect(db).toContain('let previous_lynterminal_dir = app_data.join("lynterminal")');
  });

  test("the NSIS purge hook requires /DELETEAPPDATA when silent and cleans legacy data when opted in", () => {
    const hooks = readFileSync(join(import.meta.dir, "../src-tauri/nsis/hooks.nsh"), "utf8");
    expect(hooks).toContain("FileFunc.nsh");
    expect(hooks).toContain("${GetParameters}");
    expect(hooks).toContain('${GetOptions} $R1 "/DELETEAPPDATA"');
    expect(hooks).toContain("$DeleteAppDataCheckboxState = 1");
    expect(hooks).toContain('"%APPDATA%\\lynterminal"');
    expect(hooks).toContain('"%APPDATA%\\lyndesk"');
    expect(hooks).toContain("$UpdateMode <> 1");
    expect(hooks).toContain('"%APPDATA%\\com.lynterminal.app"');
    expect(hooks).toContain('"%LOCALAPPDATA%\\com.lynterminal.app"');
    expect(hooks).toContain('${If} ${Silent}');
  });
});
