// The backend runs as the core module amm_ui_backend ("backend": "module"):
// it is loaded and restricted to this app, and the view is connected to it
// (no wallet is configured, so nothing reaches lez_core here). Run with `nix run .#ui-tests`.
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// The custom tokens the ui-host backend kept, in that process's AppDataLocation.
// Written before the app starts: the app inherits this environment.
const MARKER = "custom-token-kept-by-ui-host";
const dataHome = mkdtempSync(join(tmpdir(), "amm-legacy-"));
process.env.XDG_DATA_HOME = dataHome;
mkdirSync(join(dataHome, "Logos", "ui-host"), { recursive: true });
writeFileSync(join(dataHome, "Logos", "ui-host", "amm-custom-tokens.json"), JSON.stringify([MARKER]));

const root = process.env.LOGOS_QT_MCP || new URL("../result-mcp", import.meta.url).pathname;
const { test, run } = await import(resolve(root, "test-framework/framework.mjs"));

const APP = "amm_ui";
const BACKEND = `${APP}_backend`;

function sessionLog() {
  const logs = join(process.env.BASECAMP_TEST_USER_DIR, "logs");
  const file = readdirSync(logs).filter((f) => /^basecamp_.*\.log$/.test(f)).sort().pop();
  if (!file) throw new Error(`no session log in ${logs}`);
  return readFileSync(join(logs, file), "utf8");
}

// Evaluated in the context of the object, so the view's ids resolve. The view's
// root is found by its own property: it sets no objectName.
async function evalOn(app, property, expression) {
  const match = ((await app.findByProperty(property)).matches ?? [])[0];
  if (!match) throw new Error(`no object with ${property}`);
  const res = await app.inspector.send("evaluate", { objectId: match.id, expression });
  if (res.error) throw new Error(res.error);
  return res.result;
}

test("backend module: the view is connected to it", async (app) => {
  let v;
  await app.waitFor(async () => {
    v = await evalOn(app, "selectedPool", "root.backend.walletStateReady");
    if (!(v === true)) throw new Error(`root.backend.walletStateReady: ${v}`);
  }, { timeout: 60000, interval: 500, description: "the view to reach the backend" });
});

test("backend module: loaded as a core module, restricted to the app", async () => {
  const log = sessionLog();
  const restricted = log.indexOf(`Restricted ${BACKEND} to ${APP}`);
  const loaded = log.indexOf(`Module loaded: ${BACKEND}`);
  if (restricted < 0) throw new Error("no restriction line in the session log");
  if (loaded < 0) throw new Error("no load line for the backend in the session log");
  if (restricted > loaded) throw new Error("the backend was loaded before its restriction");
});

test("backend module: no ui-host deprecation for the app", async () => {
  const hit = sessionLog().split("\n").find((l) => l.includes("DEPRECATED") && l.includes(APP));
  if (hit) throw new Error(`deprecation logged: ${hit}`);
});

test("backend module: no stopped panel", async (app) => {
  const res = await app.findByProperty("objectName", "appStopped.root");
  const shown = (res.matches ?? []).filter((m) => m.visible !== false);
  if (shown.length) throw new Error("the app's stopped panel is shown");
});

test("backend module: the custom tokens are copied into the module's data folder", async () => {
  const walk = (dir) => {
    for (const e of readdirSync(dir)) {
      const p = join(dir, e);
      if (statSync(p).isDirectory()) { const hit = walk(p); if (hit) return hit; }
      else if (e === "amm-custom-tokens.json" && p.includes(BACKEND)) return p;
    }
    return null;
  };
  const copy = walk(join(process.env.BASECAMP_TEST_USER_DIR, "module_data"));
  if (!copy) throw new Error(`no amm-custom-tokens.json in ${BACKEND}'s data folder`);
  if (!readFileSync(copy, "utf8").includes(MARKER)) throw new Error(`${copy} is not the copied file`);
});

// Two clients for one dependency each mint a token, and the dependency keeps
// one per caller: the other's calls are refused.
test("backend module: no call refused for a stale token", async () => {
  const hit = sessionLog().split("\n").find((l) => /auth token not recognized|rejecting unauthorized call/.test(l));
  if (hit) throw new Error(`refused: ${hit}`);
});

run();
