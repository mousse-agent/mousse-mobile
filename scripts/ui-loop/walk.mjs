#!/usr/bin/env node
// Walks the app's screens on one device through mobile-mcp and saves screenshots and short
// recordings. Run it through scripts/ui-loop.sh, which boots the device and installs the build.
// Usage: node scripts/ui-loop/walk.mjs --device ID --app PACKAGE --platform android|ios --out DIR
//        [--only REGEX] [--themes light,dark] [--font 1.6] [--paired] [--simctl DEVICE_SET]
// With --simctl the walk drives an iPhone simulator in that device set through xcrun simctl instead
// of mobile-mcp: it launches, screenshots and records, but can't tap or type, so it skips screens
// that need a touch.
import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";
import { plan } from "./plan.mjs";

const args = Object.fromEntries(process.argv.slice(2).reduce((pairs, value, index, all) => {
  if (value.startsWith("--")) pairs.push([value.slice(2), all[index + 1]?.startsWith("--") || all[index + 1] === undefined ? "1" : all[index + 1]]);
  return pairs;
}, []));
for (const name of ["device", "app", "platform", "out"]) {
  if (!args[name]) throw new Error(`Missing --${name}`);
}
const simctlSet = args.simctl;
const server = process.env.MOBILE_MCP;
if (!server && !simctlSet) throw new Error("Set MOBILE_MCP to mobile-mcp's lib/index.js (scripts/ui-loop.sh does this).");
const out = resolve(args.out);
mkdirSync(out, { recursive: true });
const themes = (args.themes ?? "light,dark").split(",");
const only = args.only ? new RegExp(args.only) : null;
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// A minimal MCP client over stdio (newline-delimited JSON-RPC).
const child = simctlSet ? null : spawn(process.execPath, [server], {
  cwd: process.cwd(),
  stdio: ["pipe", "pipe", "inherit"],
  env: { ...process.env, MOBILEMCP_DISABLE_TELEMETRY: "1" },
});
const waiting = new Map();
let nextId = 1;
let buffer = "";
child?.stdout.on("data", (chunk) => {
  buffer += chunk;
  let end;
  while ((end = buffer.indexOf("\n")) >= 0) {
    const line = buffer.slice(0, end).trim();
    buffer = buffer.slice(end + 1);
    if (!line) continue;
    const message = JSON.parse(line);
    const pending = waiting.get(message.id);
    if (!pending) continue;
    waiting.delete(message.id);
    if (message.error) pending.fail(new Error(message.error.message));
    else pending.done(message.result);
  }
});
child?.on("exit", (code) => {
  for (const pending of waiting.values()) pending.fail(new Error(`mobile-mcp exited (${code})`));
});
function request(method, params) {
  const id = nextId++;
  child.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
  return new Promise((done, fail) => waiting.set(id, { done, fail }));
}
async function tool(name, input = {}) {
  const result = await request("tools/call", { name, arguments: { device: args.device, ...input } });
  const text = (result.content ?? []).map((part) => part.text ?? "").join("\n");
  if (result.isError) throw new Error(`${name}: ${text}`);
  return text;
}

const simctl = (...rest) => execFileSync("xcrun", ["simctl", "--set", simctlSet, ...rest], { stdio: ["ignore", "pipe", "pipe"] });
let recording = null;
const touchless = (what) => { throw new Error(`${what} needs mobile-mcp`); };
// What the walk needs from a device: mobile-mcp tools, or xcrun simctl for a simulator outside the default set.
const device = simctlSet ? {
  install: async (path) => simctl("install", args.device, path),
  terminate: async () => { try { simctl("terminate", args.device, args.app); } catch {} },
  launch: async (list) => simctl("launch", args.device, args.app, ...list),
  shot: async (file) => simctl("io", args.device, "screenshot", file),
  record: async (file) => {
    recording = spawn("xcrun", ["simctl", "--set", simctlSet, "io", args.device, "recordVideo", "--codec=h264", "--force", file], { stdio: "ignore" });
    await sleep(800);
  },
  stopRecording: async () => {
    const done = new Promise((ready) => recording.on("exit", ready));
    recording.kill("SIGINT");
    await done;
  },
  tap: async () => touchless("tapping"),
  type: async () => touchless("typing"),
  swipe: async () => touchless("swiping"),
  back: async () => touchless("going back"),
  ready: () => sleep(2500),
} : {
  install: (path) => tool("mobile_install_app", { path }),
  terminate: () => tool("mobile_terminate_app", { packageName: args.app }).catch(() => {}),
  launch: (list) => tool("mobile_launch_app", { packageName: args.app, ...(list.length ? { arguments: list } : {}) }),
  shot: (file) => tool("mobile_save_screenshot", { saveTo: file }),
  // The steps inside a recording also take time, so the limit only guards against a stuck walk.
  record: (file, seconds) => tool("mobile_start_screen_recording", { output: file, timeLimit: seconds + 120 }),
  stopRecording: () => tool("mobile_stop_screen_recording"),
  tap: (pattern) => tap(pattern),
  type: (text) => tool("mobile_type_keys", { text }),
  swipe: (direction) => tool("mobile_swipe_on_screen", { direction }),
  back: () => tool("mobile_press_button", { button: args.platform === "ios" ? "HOME" : "BACK" }),
  // The launch splash has no text; wait until the app shows some. The status bar always has text (the clock), so it
  // doesn't count, and while the launcher (or any other app, by its `package:id/` ids) still shows, it isn't the app.
  ready: async () => {
    for (let attempt = 0; attempt < 30; attempt++) {
      // A screen dump can fail while the app is still starting; try again.
      const all = await elements().catch(() => []);
      const shown = all.filter((item) => !item.identifier?.startsWith("com.android.systemui"));
      const other = shown.some((item) => /^[\w.]+:id\//.test(item.identifier ?? "") &&
        !item.identifier.startsWith("android:") && !item.identifier.startsWith(`${args.app}:`));
      if (!other && shown.some((item) => item.text || item.label)) return;
      await sleep(300);
    }
  },
};

if (child) {
  await request("initialize", {
    protocolVersion: "2025-06-18",
    capabilities: {},
    clientInfo: { name: "mousse-ui-loop", version: "1" },
  });
  child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
}
if (args.install) {
  await device.install(resolve(args.install));
  console.log(`Installed ${relative(process.cwd(), resolve(args.install))}`);
}

async function elements() {
  // mobile-mcp writes "Found these elements on screen: [...]".
  const text = await tool("mobile_list_elements_on_screen", { format: "json" });
  const start = text.indexOf("[");
  return start < 0 ? [] : JSON.parse(text.slice(start));
}
async function tap(pattern) {
  const match = new RegExp(pattern, "i");
  for (let attempt = 0; attempt < 10; attempt++) {
    const found = (await elements()).find((item) =>
      [item.text, item.label, item.name, item.value, item.identifier].some((field) => field && match.test(field)));
    if (found) {
      await tool("mobile_click_on_screen_at_coordinates", { ref: found.ref });
      return;
    }
    await sleep(500);
  }
  throw new Error(`Nothing on screen matches ${pattern}`);
}
async function shot(file) {
  await device.shot(join(out, file));
  console.log(`  ${file}`);
}
async function launch(extras) {
  await device.terminate();
  await device.launch(args.platform === "ios"
    ? Object.entries(extras).flatMap(([key, value]) => [`-${key}`, value])
    : Object.entries(extras).map(([key, value]) => `${key}=${value}`));
}

async function run(step, base) {
  if (step.tap) await device.tap(step.tap);
  else if (step.type) await device.type(step.type);
  else if (step.wait) await sleep(step.wait);
  else if (step.swipe) await device.swipe(step.swipe);
  else if (step.back) await device.back();
  else if (step.shot) await shot(`${base}-${step.shot}.png`);
  else if (step.record) {
    const file = join(out, `${base}-${step.record.name}.mp4`);
    await device.record(file, step.record.seconds);
    try {
      for (const inner of step.record.steps ?? []) await run(inner, base);
      await sleep(step.record.seconds * 1000);
    } finally {
      await device.stopRecording();
    }
    console.log(`  ${relative(out, file)}`);
  }
  await sleep(step.settle ?? 400);
}

const started = Date.now();
const failures = [];
const skipped = [];
const touches = (steps = []) => steps.some((step) =>
  step.tap || step.type || step.swipe || step.back || touches(step.record?.steps));
const font = args.font ? `__font${args.font}` : "";
const screens = args.paired
  ? [{ name: "paired-home", paired: true, steps: [] }]
  : plan.filter((screen) => !only || only.test(screen.name));
for (const theme of args.paired ? ["system"] : themes) {
  for (const screen of screens) {
    if (screen.themes && !screen.themes.includes(theme)) continue;
    const base = `${screen.name}__${theme}${font}`;
    console.log(base);
    if (simctlSet && touches(screen.steps)) {
      skipped.push(`${base} (needs a tap, so mobile-mcp)`);
      console.log("  skipped: needs a tap");
      continue;
    }
    try {
      const extras = screen.paired ? {} : {
        demo: "1", route: screen.route ?? "computers", theme,
        ...(screen.world ? { world: screen.world } : {}),
        ...(args.font ? { font: args.font } : {}),
      };
      await launch(extras);
      await device.ready();
      await sleep(screen.settle ?? 1000);
      for (const step of screen.steps ?? []) await run(step, base);
      await shot(`${base}.png`);
    } catch (error) {
      failures.push(`${base}: ${error.message}`);
      console.log(`  FAILED ${error.message}`);
    }
  }
}
child?.kill();

const files = readdirSync(out).filter((file) => /\.(png|mp4)$/.test(file)).sort();
const cards = files.map((file) => file.endsWith(".mp4")
  ? `<figure><video src="${file}" controls muted loop width="270"></video><figcaption>${file}</figcaption></figure>`
  : `<figure><a href="${file}"><img src="${file}" width="270" loading="lazy"></a><figcaption>${file}</figcaption></figure>`);
writeFileSync(join(out, "index.html"), `<!doctype html><meta charset="utf-8"><title>Mousse ${args.platform} UI loop</title>
<style>body{font:14px system-ui;margin:16px;background:#222;color:#eee}main{display:flex;flex-wrap:wrap;gap:12px}
figure{margin:0;width:270px}figcaption{font-size:12px;word-break:break-all}img,video{border:1px solid #555}</style>
<h1>Mousse ${args.platform}: ${files.length} files, ${new Date().toISOString()}</h1>
${failures.length ? `<pre>Failed:\n${failures.join("\n")}</pre>` : ""}${skipped.length ? `<pre>Skipped:\n${skipped.join("\n")}</pre>` : ""}<main>${cards.join("\n")}</main>\n`);
const bytes = files.reduce((sum, file) => sum + statSync(join(out, file)).size, 0);
console.log(`\n${files.length} files (${Math.round(bytes / 1e6)} MB) in ${relative(process.cwd(), out)} in ${Math.round((Date.now() - started) / 1000)} s`);
if (skipped.length) console.log(`${skipped.length} skipped:\n${skipped.join("\n")}`);
if (failures.length) {
  console.log(`${failures.length} failed:\n${failures.join("\n")}`);
  process.exit(1);
}
