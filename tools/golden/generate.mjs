// Records what the TypeScript planner produces, so the Rust core can be compared with it byte for byte.
// Usage: node tools/golden/generate.mjs <planner-slayer checkout> <playwright-core dir>
// `plain` is the text/plain a real Chromium puts on the clipboard for the rendered message.
import { createRequire } from "node:module";
import { mkdtempSync, readFileSync, writeFileSync, symlinkSync, rmSync } from "node:fs";
import http from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { cases } from "./cases.mjs";

const [old, playwrightDir] = process.argv.slice(2).map((p) => path.resolve(p));
const core = path.join(path.dirname(fileURLToPath(import.meta.url)), "../../crates/core");
const require = createRequire(path.join(old, "package.json"));
const ts = require("typescript");

const tmp = mkdtempSync(path.join(tmpdir(), "golden-"));
symlinkSync(path.join(old, "node_modules"), path.join(tmp, "node_modules"));
const compile = (from, to, edit = (s) => s) =>
  writeFileSync(path.join(tmp, to), ts.transpileModule(edit(readFileSync(path.join(old, from), "utf8")), { compilerOptions: { module: "ESNext", target: "ES2022" } }).outputText);
const messages = readFileSync(path.join(old, "slack-messages.json"), "utf8");
compile("src/lib/plan.ts", "plan.mjs", (s) => s.replace(/import messageDefaults .*/, `const messageDefaults = ${messages};`));
const p = await import(pathToFileURL(path.join(tmp, "plan.mjs")));
const { z } = await import(pathToFileURL(require.resolve("zod")));

// The AI schemas live in a server-only module: evaluate just their definitions.
const ai = readFileSync(path.join(old, "src/lib/server/ai.ts"), "utf8");
const grab = (name) => ai.match(new RegExp(`export const ${name} = (z\\.object\\([\\s\\S]*?\\n\\}\\));`))[1];
const schema = (name) => new Function("z", "ItemSchema", "MeetingSchema", `return ${grab(name)}`)(z, p.ItemSchema, p.MeetingSchema);
for (const [name, file] of [["DraftSchema", "draft.json"], ["GradeSchema", "grade.json"]])
  writeFileSync(path.join(core, "schemas", file), JSON.stringify(z.toJSONSchema(schema(name), { target: "draft-7" }), null, 2) + "\n");

const { chromium } = createRequire(path.join(playwrightDir, "package.json"))(playwrightDir);
const server = http.createServer((_, res) => res.setHeader("content-type", "text/html").end("<!doctype html><body>")).listen(0, "127.0.0.1");
await new Promise((r) => server.once("listening", r));
const browser = await chromium.launch();
const context = await browser.newContext({ permissions: ["clipboard-read", "clipboard-write"] });
const page = await context.newPage();
await page.goto(`http://127.0.0.1:${server.address().port}/`);

const css = readFileSync(path.join(old, "src/app/globals.css"), "utf8").match(/\.slack-preview p[\s\S]*?(?=\n@media)/)[0];
await page.addStyleTag({ content: css });
const copied = (html) =>
  page.evaluate(async (html) => {
    const node = document.createElement("div");
    node.className = "slack-preview";
    node.style.cssText = "position:fixed;top:0;left:-10000px";
    node.innerHTML = html;
    document.body.append(node);
    const range = document.createRange();
    range.selectNodeContents(node);
    getSelection().removeAllRanges();
    getSelection().addRange(range);
    document.execCommand("copy");
    node.remove();
    const [entry] = await navigator.clipboard.read();
    return (await entry.getType("text/plain")).text();
  }, html);

const message = async (m) => (m && m.html ? { html: m.html, mrkdwn: m.mrkdwn, plain: await copied(m.html) } : null);
const out = {};
for (const [name, raw] of Object.entries(cases)) {
  const plan = p.PlanSchema.parse(raw);
  const synced = p.syncReview(plan);
  out[name] = {
    saved: JSON.stringify(synced, null, 2),
    plan: await message(p.renderPlan(synced)),
    review: await message(p.renderReview(synced)),
    progress: await message(p.renderProgress(synced)),
    pending: p.planPending(synced),
    checkReview: p.checkReview(synced),
    todo: p.todoProgress(synced),
  };
}
writeFileSync(path.join(core, "tests/golden/cases.json"), JSON.stringify(out, null, 1) + "\n");
await browser.close();
server.close();
rmSync(tmp, { recursive: true });
console.log(`${Object.keys(out).length} cases`);
