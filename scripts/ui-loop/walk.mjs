#!/usr/bin/env node
// Walks the app's screens on one device through mobile-mcp and saves screenshots and short
// recordings. Run it through scripts/ui-loop.sh, which boots the device and installs the build.
// Usage: node scripts/ui-loop/walk.mjs --device ID --app PACKAGE --platform android|ios --out DIR
//        [--only REGEX] [--themes light,dark] [--font 1.6] [--paired]
import { spawn } from "node:child_process";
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
const server = process.env.MOBILE_MCP;
if (!server) throw new Error("Set MOBILE_MCP to mobile-mcp's mcp-server-mobile (scripts/ui-loop.sh does this).");
const out = resolve(args.out);
mkdirSync(out, { recursive: true });
const themes = (args.themes ?? "light,dark").split(",");
const only = args.only ? new RegExp(args.only) : null;
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

// A minimal MCP client over stdio (newline-delimited JSON-RPC).
const child = spawn(process.execPath, [server], {
  cwd: process.cwd(),
  stdio: ["pipe", "pipe", "inherit"],
  env: { ...process.env, MOBILEMCP_DISABLE_TELEMETRY: "1" },
});
const waiting = new Map();
let nextId = 1;
let buffer = "";
child.stdout.on("data", (chunk) => {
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
child.on("exit", (code) => {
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

await request("initialize", {
  protocolVersion: "2025-06-18",
  capabilities: {},
  clientInfo: { name: "mousse-ui-loop", version: "1" },
});
child.stdin.write(JSON.stringify({ jsonrpc: "2.0", method: "notifications/initialized" }) + "\n");
if (args.install) {
  await tool("mobile_install_app", { path: resolve(args.install) });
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
  await tool("mobile_save_screenshot", { saveTo: join(out, file) });
  console.log(`  ${file}`);
}
async function launch(extras) {
  await tool("mobile_terminate_app", { packageName: args.app }).catch(() => {});
  const launchArguments = args.platform === "ios"
    ? Object.entries(extras).flatMap(([key, value]) => [`-${key}`, value])
    : Object.entries(extras).map(([key, value]) => `${key}=${value}`);
  await tool("mobile_launch_app", { packageName: args.app, ...(launchArguments.length ? { arguments: launchArguments } : {}) });
}

async function run(step, base) {
  if (step.tap) await tap(step.tap);
  else if (step.type) await tool("mobile_type_keys", { text: step.type });
  else if (step.wait) await sleep(step.wait);
  else if (step.swipe) await tool("mobile_swipe_on_screen", { direction: step.swipe });
  else if (step.back) await tool("mobile_press_button", { button: args.platform === "ios" ? "HOME" : "BACK" });
  else if (step.shot) await shot(`${base}-${step.shot}.png`);
  else if (step.record) {
    const file = join(out, `${base}-${step.record.name}.mp4`);
    await tool("mobile_start_screen_recording", { output: file, timeLimit: step.record.seconds + 5 });
    for (const inner of step.record.steps ?? []) await run(inner, base);
    await sleep(step.record.seconds * 1000);
    await tool("mobile_stop_screen_recording");
    console.log(`  ${relative(out, file)}`);
  }
  await sleep(step.settle ?? 400);
}

const started = Date.now();
const failures = [];
const font = args.font ? `__font${args.font}` : "";
const screens = args.paired
  ? [{ name: "paired-home", paired: true, steps: [] }]
  : plan.filter((screen) => !only || only.test(screen.name));
for (const theme of args.paired ? ["system"] : themes) {
  for (const screen of screens) {
    if (screen.themes && !screen.themes.includes(theme)) continue;
    const base = `${screen.name}__${theme}${font}`;
    console.log(base);
    try {
      const extras = screen.paired ? {} : {
        demo: "1", route: screen.route ?? "computers", theme,
        ...(screen.world ? { world: screen.world } : {}),
        ...(args.font ? { font: args.font } : {}),
      };
      await launch(extras);
      await sleep(screen.settle ?? 2000);
      for (const step of screen.steps ?? []) await run(step, base);
      await shot(`${base}.png`);
    } catch (error) {
      failures.push(`${base}: ${error.message}`);
      console.log(`  FAILED ${error.message}`);
    }
  }
}
child.kill();

const files = readdirSync(out).filter((file) => /\.(png|mp4)$/.test(file)).sort();
const cards = files.map((file) => file.endsWith(".mp4")
  ? `<figure><video src="${file}" controls muted loop width="270"></video><figcaption>${file}</figcaption></figure>`
  : `<figure><a href="${file}"><img src="${file}" width="270" loading="lazy"></a><figcaption>${file}</figcaption></figure>`);
writeFileSync(join(out, "index.html"), `<!doctype html><meta charset="utf-8"><title>Mousse ${args.platform} UI loop</title>
<style>body{font:14px system-ui;margin:16px;background:#222;color:#eee}main{display:flex;flex-wrap:wrap;gap:12px}
figure{margin:0;width:270px}figcaption{font-size:12px;word-break:break-all}img,video{border:1px solid #555}</style>
<h1>Mousse ${args.platform}: ${files.length} files, ${new Date().toISOString()}</h1>
${failures.length ? `<pre>${failures.join("\n")}</pre>` : ""}<main>${cards.join("\n")}</main>\n`);
const bytes = files.reduce((sum, file) => sum + statSync(join(out, file)).size, 0);
console.log(`\n${files.length} files (${Math.round(bytes / 1e6)} MB) in ${relative(process.cwd(), out)} in ${Math.round((Date.now() - started) / 1000)} s`);
if (failures.length) {
  console.log(`${failures.length} failed:\n${failures.join("\n")}`);
  process.exit(1);
}
