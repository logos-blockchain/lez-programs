// At a phone's width every screen of the app fits the view: nothing on it
// reaches past the view's right edge, on each create step, with each template,
// on the inspector's index and on an opened definition; widened again, the
// editor and its summary, and the index and the definition, are side by side.
// The app runs in a phone-sized window, 390 x 844, so the popups, which size
// themselves to the window, are phone sheets; the view is narrowed further to
// a phone's width less nothing.
// Run with `nix run .#ui-tests`.
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

// Basecamp's dev launcher reads its arguments from this file: add a phone's window.
if (process.env.BASECAMP_DEV_ARGS) {
  const args = readFileSync(process.env.BASECAMP_DEV_ARGS, "utf8").split("\n").filter((l) => l.length > 0);
  const file = join(mkdtempSync(join(tmpdir(), "token-narrow-")), "args");
  writeFileSync(file, [...args, "--width", "390", "--height", "844"].join("\n") + "\n");
  process.env.BASECAMP_DEV_ARGS = file;
}

const root = process.env.LOGOS_QT_MCP || new URL("../result-mcp", import.meta.url).pathname;
const { test, run } = await import(resolve(root, "test-framework/framework.mjs"));

// A phone's width, less nothing: the view is the app's whole area.
const PHONE = 360;

// Evaluated in the context of the object: the ids of the file it is declared
// in resolve. A page's own ids are reached through an object declared in the
// page (tokenNameField in CreatePage.qml, tokenManageStatus in ManagePage.qml),
// where `root` is the page.
async function evalOn(app, objectName, expression) {
  const match = ((await app.findByProperty("objectName", objectName)).matches ?? [])[0];
  if (!match) throw new Error(`no ${objectName}`);
  const res = await app.inspector.send("evaluate", { objectId: match.id, expression });
  if (res.error) throw new Error(res.error);
  return res.result;
}

// The outermost visible items whose right edge passes the app's. A
// Flickable's content item is a container that draws nothing; what it holds
// is measured instead.
const PAST_THE_EDGE = `(function () {
  var out = [];
  function walk(it, parentRight) {
    if (!it || !it.visible || it.width <= 0) return;
    var container = !!it.parent && it.parent.contentItem === it && it.parent.contentWidth !== undefined;
    var right = it.mapToItem(root, 0, 0).x + it.width;
    if (!container && right > root.width + 1 && parentRight <= root.width + 1) {
      out.push(String(it).replace(/\\(0x.*$/, "") + (it.objectName ? " " + it.objectName : "") + " to " + Math.round(right));
      return;
    }
    for (var i = 0; i < it.children.length; i++)
      walk(it.children[i], container ? parentRight : right);
  }
  walk(root, 0);
  return JSON.stringify(out);
})()`;

// Laid out again after a change, then nothing past the edge.
async function nothingPastTheEdge(app, what) {
  let past = [];
  await app.waitFor(async () => {
    past = JSON.parse(await evalOn(app, "tokenApp", PAST_THE_EDGE));
    if (past.length) throw new Error(past.join(", "));
  }, { timeout: 5000, interval: 250, description: `${what} inside the view` });
}

async function waitVisible(app, objectName) {
  await app.waitFor(async () => {
    if (await evalOn(app, objectName, "visible") !== true) throw new Error("not yet");
  }, { timeout: 60000, interval: 500, description: objectName });
}

test("narrow width: the app opens on Create", async (app) => {
  await waitVisible(app, "tokenApp");
  await waitVisible(app, "tokenCreatePage");
});

test("narrow width: every create step fits a phone, with each template", async (app) => {
  await evalOn(app, "tokenApp", `root.width = ${PHONE}`);
  for (const template of ["fixed", "metadata", "nft"]) {
    await evalOn(app, "tokenNameField", `root.setPattern("${template}")`);
    // Targets, so the review shows a value in each row.
    await evalOn(app, "tokenNameField", `definitionTargetField.text = "${"a".repeat(64)}"; holdingTargetField.text = "${"b".repeat(64)}"; metadataTargetField.text = "${"c".repeat(64)}"`);
    for (const step of [0, 1, 2]) {
      await evalOn(app, "tokenNameField", `root.step = ${step}`);
      await nothingPastTheEdge(app, `create step ${step}, ${template} template`);
    }
  }
  await evalOn(app, "tokenNameField", `root.setPattern("fixed")`);
});

// A popup is the window's, so it is measured where it shows, in the window: its
// top item (an attached property such as Overlay.overlay doesn't resolve in the
// inspector's evaluate).
const POPUP_INSIDE = (popup, sheet) => `(function () {
  var it = ${popup}.background || ${popup}.contentItem;
  var overlay = it;
  while (overlay.parent) overlay = overlay.parent;
  var x = it.mapToItem(overlay, 0, 0).x;
  return JSON.stringify({ open: ${popup}.opened, sheet: ${sheet}, left: Math.round(x),
                          right: Math.round(x + it.width), window: overlay.width });
})()`;

test("narrow width: the template menu and the pickers open as sheets in the window", async (app) => {
  await evalOn(app, "tokenNameField", "root.step = 0");
  const opens = [
    ["examplesMenu", "examplesMenu.sheet", "examplesButton.clicked()", "examplesMenu.close()"],
    ["authoritySelector.popup", "authoritySelector.sheet", "authoritySelector.popup.open()", "authoritySelector.popup.close()"],
  ];
  for (const [popup, sheet, open, close] of opens) {
    await evalOn(app, "tokenNameField", open);
    let last = "";
    await app.waitFor(async () => {
      const where = JSON.parse(await evalOn(app, "tokenNameField", POPUP_INSIDE(popup, sheet)));
      last = JSON.stringify(where);
      if (!where.open || !where.sheet || where.left < -1 || where.right > where.window + 1) throw new Error(last);
    }, { timeout: 5000, interval: 250, description: `${popup} a sheet inside the window` });
    await evalOn(app, "tokenNameField", close);
  }
});

test("narrow width: the inspector fits a phone, its index and each kind of definition", async (app) => {
  await evalOn(app, "tokenApp", "navbar.currentIndex = 1");
  await waitVisible(app, "tokenManagePage");
  await nothingPastTheEdge(app, "the definition index");
  const rows = (await app.findByProperty("objectName", "tokenDefinitionRow")).matches ?? [];
  const opened = new Set();
  for (const row of rows) {
    const type = (await app.inspector.send("evaluate", { objectId: row.id, expression: "modelData.type" })).result;
    if (opened.has(type)) continue;
    opened.add(type);
    await app.inspector.send("evaluate", { objectId: row.id, expression: "inspectDefinition()" });
    await nothingPastTheEdge(app, `a ${type} definition`);
  }
  if (!opened.has("fungible") || !opened.has("nonFungible"))
    throw new Error(`the index lacks a kind of definition: ${[...opened].join(", ")}`);
});

// Open in Inspect, as the Create page asks for it: the definition, with its details open.
test("narrow width: Open in Inspect opens the definition's details", async (app) => {
  const rows = (await app.findByProperty("objectName", "tokenDefinitionRow")).matches ?? [];
  if (!rows.length) throw new Error("no definition in the index");
  const row = rows[rows.length - 1].id;
  const id = (await app.inspector.send("evaluate", { objectId: row, expression: "modelData.id" })).result;
  const type = (await app.inspector.send("evaluate", { objectId: row, expression: "modelData.type" })).result;
  await evalOn(app, "tokenManageStatus", "workbench.detailOpen = false");
  await evalOn(app, "tokenApp", "navbar.currentIndex = 0");
  await waitVisible(app, "tokenCreatePage");
  await evalOn(app, "tokenNameField", `root.requestInspect(${JSON.stringify(id)}, ${JSON.stringify(type)})`);
  await waitVisible(app, "tokenManagePage");
  await app.waitFor(async () => {
    const state = JSON.parse(await evalOn(app, "tokenManageStatus",
      "JSON.stringify({ selected: root.selectedId, type: root.selectedType, open: workbench.detailOpen })"));
    if (state.selected !== id || state.type !== type || state.open !== true) throw new Error(JSON.stringify(state));
  }, { timeout: 5000, interval: 250, description: "the definition's details" });
});

test("narrow width: widened again, the cards are side by side", async (app) => {
  await evalOn(app, "tokenApp", "root.width = 1100");
  await app.waitFor(async () => {
    if (await evalOn(app, "tokenManageStatus", "workbench.twoPane") !== true) throw new Error("one pane");
  }, { timeout: 5000, interval: 250, description: "the index beside the definition" });
  await nothingPastTheEdge(app, "the inspector");
  await evalOn(app, "tokenApp", "navbar.currentIndex = 0");
  await waitVisible(app, "tokenCreatePage");
  await app.waitFor(async () => {
    if (await evalOn(app, "tokenNameField", "stage.sideBySide") !== true) throw new Error("stacked");
  }, { timeout: 5000, interval: 250, description: "the editor beside its summary" });
  await nothingPastTheEdge(app, "the create page");
});

run();
