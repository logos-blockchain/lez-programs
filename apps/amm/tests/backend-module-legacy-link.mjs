// The old custom-token and registry-cache files are symlinks to a file outside
// the old backend's folder: the backend neither copies nor follows them.
import { lstatSync, mkdtempSync, readdirSync, readFileSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// The old folder is AMM_UI_HOST_DATA_DIR, and no CUSTOM_TOKEN_CONFIG may turn the
// copy off: see backend-module.mjs.
const MARKER = "outside-the-old-folder";
const uiHostDir = mkdtempSync(join(tmpdir(), "amm-link-"));
process.env.AMM_UI_HOST_DATA_DIR = uiHostDir;
delete process.env.CUSTOM_TOKEN_CONFIG;
const outside = join(mkdtempSync(join(tmpdir(), "amm-outside-")), "tokens.json");
writeFileSync(outside, JSON.stringify([MARKER]));
symlinkSync(outside, join(uiHostDir, "amm-custom-tokens.json"));
symlinkSync(outside, join(uiHostDir, "amm-registry-cache.json"));

const root = process.env.LOGOS_QT_MCP || new URL("../result-mcp", import.meta.url).pathname;
const { test, run } = await import(resolve(root, "test-framework/framework.mjs"));

test("backend module: nothing from the link reaches the data folder", async (app) => {
  // The view being up means the backend's context, and so the migration, ran.
  await app.waitFor(async () => {
    if (!((await app.findByProperty("selectedPool")).matches ?? []).length) throw new Error("no view");
  }, { timeout: 60000, interval: 500, description: "the view to load" });
  const walk = (dir) => {
    for (const e of readdirSync(dir)) {
      const p = join(dir, e);
      if (lstatSync(p).isDirectory()) walk(p);
      else if (readFileSync(p, "utf8").includes(MARKER)) throw new Error(`${p} holds the linked file`);
    }
  };
  walk(join(process.env.BASECAMP_TEST_USER_DIR, "module_data"));
});

run();
