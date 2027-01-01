// Opens the scenes page in Chrome without a window, and compares every scene with its
// approved picture. Uses WebGL on the CPU, so it needs no GPU. No packages either:
//
//     scripts/web.sh scenes && node scripts/web-test.mjs
//
// CHROME names the browser, RUST3D the command line tool. Pictures go to out/web-test.
import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";

const page = "out/web/scenes";
const out = "out/web-test";
const rust3d = process.env.RUST3D ?? path.join(process.env.CARGO_TARGET_DIR ?? "target", "debug/rust3d");
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
mkdirSync(out, { recursive: true });

const types = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const server = http.createServer((request, response) => {
  const name = path.basename(new URL(request.url, "http://x").pathname) || "index.html";
  if (!readdirSync(page).includes(name)) return response.writeHead(404).end();
  response.writeHead(200, { "content-type": types[path.extname(name)] });
  response.end(readFileSync(path.join(page, name)));
});
await new Promise((done) => server.listen(0, "127.0.0.1", done));

const profile = mkdtempSync(path.join(os.tmpdir(), "rust3d-web-test-"));
const flags = ["--headless=new", "--remote-debugging-port=0", "--no-first-run", `--user-data-dir=${profile}`];
flags.push("--use-angle=swiftshader", "--enable-unsafe-swiftshader");
// On a Mac, it may wait for the passwords of the system otherwise.
flags.push("--use-mock-keychain");
const chrome = spawn(process.env.CHROME ?? "google-chrome", [...flags, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const address = await new Promise((done, fail) => {
  let text = "";
  chrome.on("error", fail);
  chrome.on("exit", () => fail(new Error("Chrome stopped: " + text)));
  chrome.stderr.on("data", (data) => {
    text += data;
    const found = text.match(/ws:\/\/\S+/);
    if (found) done(found[0]);
  });
});

// The Chrome DevTools protocol.
const socket = new WebSocket(address);
await new Promise((done, fail) => Object.assign(socket, { onopen: done, onerror: fail }));
const waiting = new Map();
let session;
let calls = 0;
const call = (method, params = {}) =>
  new Promise((done, fail) => {
    waiting.set(++calls, { done, fail });
    socket.send(JSON.stringify({ id: calls, method, params, sessionId: session }));
  });
socket.onmessage = ({ data }) => {
  const { id, result, error, method, params } = JSON.parse(data);
  if (id) error ? waiting.get(id).fail(new Error(error.message)) : waiting.get(id).done(result);
  else if (method === "Runtime.exceptionThrown") console.log(params.exceptionDetails.exception?.description);
};
const { targetId } = await call("Target.createTarget", { url: "about:blank" });
({ sessionId: session } = await call("Target.attachToTarget", { targetId, flatten: true }));
await call("Runtime.enable");
await call("Page.enable");
// Whether WebGPU works without a GPU differs between versions of Chrome.
await call("Page.addScriptToEvaluateOnNewDocument", {
  source: 'Object.defineProperty(Navigator.prototype, "gpu", { value: undefined })',
});
const evaluate = async (expression) =>
  (await call("Runtime.evaluate", { expression, returnByValue: true })).result.value;
const size = (width, height) =>
  call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });

/** Waits until the page has its links, which decide how high the header is. */
async function loaded() {
  for (let i = 0; i < 300; i++) {
    if (await evaluate('document.querySelectorAll("nav a").length > 0')) return;
    await sleep(100);
  }
  throw new Error("the page did not load");
}

/** Waits until the canvas shows something, and the same thing twice. */
async function picture(file) {
  const box = await evaluate(`(({ x, y, width, height }) => ({ x, y, width, height }))(document.querySelector("canvas").getBoundingClientRect())`);
  let last;
  for (let i = 0; i < 60; i++) {
    const { data } = await call("Page.captureScreenshot", { clip: { ...box, scale: 1 } });
    const error = await evaluate('document.querySelector("canvas").dataset.error');
    if (error) throw new Error(error);
    // An empty canvas makes a tiny file.
    if (data === last && data.length > 20000) {
      writeFileSync(file, Buffer.from(data, "base64"));
      return data;
    }
    last = data;
    await sleep(500);
  }
  throw new Error("nothing was drawn");
}

let failed = 0;
const check = (name, ok, details = "") => {
  console.log(ok ? "ok    " : "FAILED", name, details);
  if (!ok) failed++;
};
try {
  const scenes = readdirSync("examples/expected").filter((name) => name.endsWith(".png"));
  for (const scene of scenes) {
    const expected = path.join("examples/expected", scene);
    const png = readFileSync(expected);
    const [width, height] = [png.readUInt32BE(16), png.readUInt32BE(20)];
    // Enough width for the links to fit on one line.
    await size(width, height);
    await call("Page.navigate", { url: "about:blank" });
    await call("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/#${path.parse(scene).name}&time=0` });
    await loaded();
    const shown = await evaluate('document.querySelector("nav a[aria-current]")?.textContent');
    if (shown !== path.parse(scene).name) throw new Error(`${scene}: the page shows ${shown}. Add it to examples/web/scenes.html`);
    await size(width, height + (await evaluate('document.querySelector("header").offsetHeight')));
    const actual = path.join(out, scene);
    const before = await picture(actual);
    // Edges come out differently than in Vulkan: up to 0.2% of pixels in most scenes. Relief
    // has edges everywhere.
    const tolerance = ["--threshold", "8", "--max-fraction", scene === "streetlamp.png" ? "0.006" : "0.003"];
    const diff = spawnSync(rust3d, ["diff", ...tolerance, expected, actual], { encoding: "utf8" });
    check(scene, diff.status === 0, diff.stdout.replace(/\s+/g, " ") + diff.stderr);

    if (scene === scenes[0]) {
      const touch = (type, ...points) =>
        call("Input.dispatchTouchEvent", { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) });
      await call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 2 });
      await touch("touchStart", [300, 200]);
      await touch("touchMove", [340, 200]);
      await touch("touchEnd");
      const turned = await picture(path.join(out, "one-finger.png"));
      check("one finger turns the scene", turned !== before);
      await touch("touchStart", [300, 200], [340, 200]);
      await touch("touchMove", [290, 200], [350, 200]);
      await touch("touchEnd");
      check("two fingers zoom", (await picture(path.join(out, "two-fingers.png"))) !== turned);
      await touch("touchStart", [width / 2, height / 2]);
      await touch("touchEnd");
      const tapped = await picture(path.join(out, "tap.png"));
      const name = await evaluate('document.getElementById("selected").textContent');
      check("a tap selects an object", name && tapped !== turned, name);
      await call("Emulation.setTouchEmulationEnabled", { enabled: false });
    }
  }

  // Soft shadows and occlusion, which the approved pictures do not have. Not `streetlamp`: its
  // cobbles need anisotropic filtering, which CI's software driver (lavapipe) does not do.
  for (const scene of ["table", "lens", "fog"]) {
    const [expected, actual] = ["expected", "actual"].map((kind) => path.join(out, `${scene}-high-${kind}.png`));
    const size_of = ["--width", "640", "--height", "360"];
    const file = `examples/scenes/${scene}.json`;
    const render = spawnSync(rust3d, ["render", file, "-o", expected, "--quality", "high", ...size_of], { encoding: "utf8" });
    if (render.status !== 0) throw new Error(render.stderr);
    await size(640, 360);
    await call("Page.navigate", { url: "about:blank" });
    await call("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/#${scene}&time=0&quality=high` });
    await loaded();
    await size(640, 360 + (await evaluate('document.querySelector("header").offsetHeight')));
    await picture(actual);
    const diff = spawnSync(rust3d, ["diff", "--threshold", "8", "--max-fraction", "0.01", expected, actual], { encoding: "utf8" });
    check(`${scene} at high quality`, diff.status === 0, diff.stdout.replace(/\s+/g, " ") + diff.stderr);
  }

  // One moves many objects at once, one moves some of them, and one bends figures.
  for (const scene of ["asteroids", "fair", "park"]) {
    await call("Page.navigate", { url: "about:blank" });
    await call("Page.navigate", { url: `http://127.0.0.1:${server.address().port}/#${scene}` });
    const frames = new Set();
    for (let i = 0; i < 60 && frames.size < 4; i++) {
      await sleep(250);
      const { data } = await call("Page.captureScreenshot");
      if (data.length > 20000) frames.add(data);
      if (frames.size === 4) writeFileSync(path.join(out, `${scene}-moving.png`), Buffer.from(data, "base64"));
    }
    check(`${scene} moves`, frames.size === 4, `${frames.size} different pictures`);
  }
} catch (error) {
  check("the page works", false, error.message);
} finally {
  chrome.removeAllListeners("exit");
  const stopped = new Promise((done) => chrome.on("exit", done));
  session = undefined;
  call("Browser.close").catch(() => {});
  await Promise.race([stopped, sleep(5000)]);
  chrome.kill();
  try {
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
  } catch (error) {
    // Its helpers may still be writing. That says nothing about the pictures.
    console.log("left behind:", error.message);
  }
  server.close();
}
process.exit(failed ? 1 : 0);
