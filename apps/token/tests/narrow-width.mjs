// At a phone's width every screen of the app fits the view: nothing on it
// reaches past the view's right edge, on each create step, with each template,
// on the inspector's index and on an opened definition; widened again, the
// editor and its summary, and the index and the definition, are side by side.
// Every test file shares one window size, so this narrows the view itself.
// Run with `nix run .#ui-tests`.
import { resolve } from "node:path";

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

// A popup is the window's, so it is measured where it shows, from the view.
const POPUP_INSIDE = (popup) => `(function () {
  var it = ${popup}.background || ${popup}.contentItem;
  var x = it.mapToItem(tokenApp, 0, 0).x;
  return JSON.stringify({ open: ${popup}.opened, left: Math.round(x), right: Math.round(x + it.width), view: tokenApp.width });
})()`;

test("narrow width: the template menu and the pickers open inside the view", async (app) => {
  await evalOn(app, "tokenNameField", "root.step = 0");
  // In the page's file `root` is the page; the view is found up its parents.
  const opens = [
    ["examplesMenu", "examplesButton.clicked()", "examplesMenu.close()"],
    ["authoritySelector.popup", "authoritySelector.popup.open()", "authoritySelector.popup.close()"],
  ];
  for (const [popup, open, close] of opens) {
    await evalOn(app, "tokenNameField", open);
    let last = "";
    await app.waitFor(async () => {
      const where = JSON.parse(await evalOn(app, "tokenNameField",
        `(function () { var tokenApp = root; while (tokenApp.parent && tokenApp.objectName !== "tokenApp") tokenApp = tokenApp.parent; return ${POPUP_INSIDE(popup)} })()`));
      last = JSON.stringify(where);
      if (!where.open || where.left < -1 || where.right > where.view + 1) throw new Error(last);
    }, { timeout: 5000, interval: 250, description: `${popup} inside the view` });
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
