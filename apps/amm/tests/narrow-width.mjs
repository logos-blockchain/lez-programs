// At a phone's width every screen and dialog of the app fits it: nothing
// reaches past the right edge. The app runs in a phone-sized window, 390 x 844,
// where Basecamp keeps its sidebar and the app gets what is left, so the
// dialogs, which size themselves to the app's window, are phone sheets too.
// Widened again, the pool detail's two columns are side by side.
// Run with `nix run .#ui-tests`.
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// Basecamp's dev launcher reads its arguments from this file: add a phone's window.
if (process.env.BASECAMP_DEV_ARGS) {
  const args = readFileSync(process.env.BASECAMP_DEV_ARGS, "utf8").split("\n").filter((l) => l.length > 0);
  const file = join(mkdtempSync(join(tmpdir(), "amm-narrow-")), "args");
  writeFileSync(file, [...args, "--width", "390", "--height", "844"].join("\n") + "\n");
  process.env.BASECAMP_DEV_ARGS = file;
}

const root = process.env.LOGOS_QT_MCP || new URL("../result-mcp", import.meta.url).pathname;
const { test, run } = await import(resolve(root, "test-framework/framework.mjs"));

const HEX_A = "a".repeat(64);
const HEX_B = "b".repeat(64);

// The view's root is found by its own property, so this also runs on a view
// that has no objectName; anything else by objectName.
async function idOf(app, objectName) {
  const res = objectName === "ammApp"
    ? await app.findByProperty("selectedPool")
    : await app.findByProperty("objectName", objectName);
  const match = (res.matches ?? [])[0];
  if (!match) throw new Error(`no ${objectName}`);
  return match.id;
}

// Evaluated in the context of the object, so its own ids and properties resolve.
async function evalOn(app, objectName, expression) {
  const res = await app.inspector.send("evaluate", { objectId: await idOf(app, objectName), expression });
  if (res.error) throw new Error(res.error);
  return res.result;
}

// The outermost visible items under `from` whose right edge passes `edge`'s,
// and the texts squeezed to no width at all, which would draw over their neighbours.
const pastTheEdge = (from, edge) => `(function () {
  var out = [];
  var edge = ${edge};
  function label(it) {
    return String(it).replace(/\\(0x.*$/, "").replace(/_QMLTYPE_\\d+/, "") + (it.objectName ? " " + it.objectName : "");
  }
  function walk(it, parentRight) {
    if (!it || !it.visible) return;
    if (it.width <= 0) {
      if (typeof it.text === "string" && it.text.length > 0 && it.implicitWidth > 0 && it.height > 0)
        out.push(label(it) + " squeezed to no width");
      return;
    }
    var right = it.mapToItem(edge, 0, 0).x + it.width;
    // A Flickable's content (a page, a tab bar's list) may be wider than the
    // Flickable: what is in it is judged against the Flickable's edge.
    var content = it.parent && it.parent.contentItem === it && it.parent.contentWidth !== undefined;
    if (!content && right > edge.width + 1 && parentRight <= edge.width + 1) {
      var chain = [];
      for (var p = it.parent, k = 0; p && k < 4; p = p.parent, k++)
        chain.push(label(p));
      out.push(label(it) + " to " + Math.round(right) + " of " + Math.round(edge.width) + " in " + chain.join(" < "));
      return;
    }
    for (var i = 0; i < it.children.length; i++)
      walk(it.children[i], content ? parentRight : right);
  }
  walk(${from}, 0);
  return JSON.stringify(out);
})()`;

// Laid out again after a change, then nothing past the app's edge.
async function screenFits(app, what) {
  let past = [];
  await app.waitFor(async () => {
    past = JSON.parse(await evalOn(app, "ammApp", pastTheEdge("root", "root")));
    if (past.length) throw new Error(past.join(", "));
  }, { timeout: 5000, interval: 250, description: `${what} inside the view` });
}

// The window's top item, as wide as the window. Not `Overlay.overlay`: an
// attached property doesn't resolve in the inspector's evaluate.
const WINDOW_OF = (item) => `(function (it) { while (it.parent) it = it.parent; return it; })(${item})`;

// A dialog opened, laid out, then nothing past its window's edge; closed again.
async function dialogFits(app, objectName, openExpression) {
  await evalOn(app, objectName, openExpression);
  await app.waitFor(async () => {
    if (await evalOn(app, objectName, "opened") !== true) throw new Error("not open");
  }, { timeout: 5000, interval: 250, description: `${objectName} open` });
  let past = [];
  try {
    await app.waitFor(async () => {
      past = JSON.parse(await evalOn(app, objectName,
        pastTheEdge("contentItem.parent", WINDOW_OF("contentItem"))));
      if (past.length) throw new Error(past.join(", "));
    }, { timeout: 5000, interval: 250, description: `${objectName} inside the window` });
  } finally {
    await evalOn(app, objectName, "close()");
  }
}

test("narrow width: the app opens in a phone's window", async (app) => {
  await app.waitFor(async () => {
    if (await evalOn(app, "ammApp", "root.visible && root.width > 0") !== true) throw new Error("not yet");
  }, { timeout: 60000, interval: 500, description: "the app's view" });
  const width = await evalOn(app, "ammApp", "root.width");
  if (width >= 600) throw new Error(`the view is ${width} wide, not a phone's`);
});

test("narrow width: every screen fits", async (app) => {
  await evalOn(app, "ammApp", "navbar.select(0, 0)");
  await screenFits(app, "the trade screen");

  // Both tokens and an amount, so the summary and the slippage show.
  await evalOn(app, "swapCard", `setToken("sell", { symbol: "TKA", name: "Token A", definitionId: "${HEX_A}" });
                                  setToken("buy", { symbol: "TKB", name: "Token B", definitionId: "${HEX_B}" });
                                  sellInput = "123456789012345"`);
  await screenFits(app, "the trade screen with an amount");

  await evalOn(app, "ammApp", "navbar.select(1, 0)");
  await screenFits(app, "the pools list");

  await evalOn(app, "ammApp", `openPoolDetail({ tokenA: "TKA", tokenB: "TKB",
                                                tokenADefinitionId: "${HEX_A}", tokenBDefinitionId: "${HEX_B}" })`);
  await screenFits(app, "the pool detail");

  await evalOn(app, "ammApp", "navbar.select(2, 0)");
  await screenFits(app, "the positions");

  await evalOn(app, "ammApp", "navbar.select(2, 1)");
  await screenFits(app, "the create-pool form");
});

test("narrow width: every dialog fits", async (app) => {
  await dialogFits(app, "settingsModal", "open()");
  await dialogFits(app, "tokenSelectorModal", "open()");
  await dialogFits(app, "swapConfirmDialog", `openWithSnapshot({
      intent: { sellDefinitionId: "${HEX_A}", buyDefinitionId: "${HEX_B}",
                sellHoldingId: "${HEX_B}", buyHoldingId: "${HEX_A}" },
      sellToken: "TKA", buyToken: "TKB", sellAmount: "123456789012345", buyAmount: "98765432109876",
      boundValue: "98000000000000", swapMode: "swap-exact-input", swapModeText: "Exact input",
      feeAmount: "370370 TKA", priceImpactPercent: "0.12%", slippageTolerance: "0.5%" })`);
  await dialogFits(app, "liquidityConfirmDialog", `openWithSnapshot({
      pairText: "TKA / TKB", poolExists: false, depositAText: "123456789012345 TKA",
      depositBText: "98765432109876 TKB", expectedLpText: "110000000000000" })`);
  await dialogFits(app, "removeLiquidityDialog", `openFor({ symbolA: "TKA", symbolB: "TKB",
      tokenAId: "${HEX_A}", tokenBId: "${HEX_B}", lpBalance: "123456789012345",
      lpHoldingId: "${HEX_A}", holdingAId: "${HEX_A}", holdingBId: "${HEX_B}" })`);
  await dialogFits(app, "createWalletDialog", "open()");
  await dialogFits(app, "createAccountDialog", "open()");
  await dialogFits(app, "walletMessageDialog", `message = "${"Synchronization failed: ".repeat(4)}"; open()`);
});

test("narrow width: widened, the pool detail's columns are side by side", async (app) => {
  await evalOn(app, "ammApp", `openPoolDetail({ tokenA: "TKA", tokenB: "TKB",
                                                tokenADefinitionId: "${HEX_A}", tokenBDefinitionId: "${HEX_B}" })`);
  if (await evalOn(app, "poolDetailBody", "sideBySide") !== false)
    throw new Error("side by side at a phone's width");
  await evalOn(app, "ammApp", "root.width = 1100");
  await app.waitFor(async () => {
    if (await evalOn(app, "poolDetailBody", "sideBySide") !== true) throw new Error("still stacked");
  }, { timeout: 5000, interval: 250, description: "the pool detail's columns side by side" });
  await screenFits(app, "the widened pool detail");
});

run();
