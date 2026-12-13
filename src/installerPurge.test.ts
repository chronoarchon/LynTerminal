import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

describe("Windows installer data purge", () => {
  test("the NSIS purge checkbox also removes the real SQLite and legacy migration folders", () => {
    const hooks = readFileSync(join(import.meta.dir, "../src-tauri/nsis/hooks.nsh"), "utf8");
    expect(hooks).toContain("$DeleteAppDataCheckboxState = 1");
    expect(hooks).toContain('$APPDATA\\lynterminal');
    expect(hooks).toContain('$APPDATA\\lyndesk');
    expect(hooks).toContain("$UpdateMode <> 1");
  });
});
