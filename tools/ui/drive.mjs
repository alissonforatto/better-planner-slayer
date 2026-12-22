// Drives the real app in a private X display and fails on the first command the app rejects.
//
//   cargo build -p plannerslayer --features driver
//   node tools/ui/drive.mjs tools/ui/<scenario>.txt [--size 1440x900] [--at "2026-03-10 09:50:00"] [--out dir]
//
// A scenario has one driver command per line (click, input, key, find, screenshot, wait, ...; see gpui-kit's driver).
// Extra commands handled here:
//   plan <date> <case>     writes a golden case as that day's plan before launch or while the app runs
//   file <name> <regex>    the file in the plans folder must match
//   nofile <name>          the file must not exist
//   write <name> <text>    writes a file in the plans folder
//   clip <mime> <regex>    the clipboard must hold a match for that type
// Never touches real plans: PLANS_DIR and HOME are temporary. Needs Xvfb, xclip and (for --at) libfaketime.
import { spawn, spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), "../..");
const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i < 0 ? fallback : args.splice(i, 2)[1];
};
const size = option("size", "1440x900");
const at = option("at");
const out = path.resolve(option("out", path.join(tmpdir(), "plannerslayer-ui")));
const app = path.resolve(option("app", path.join(root, "target/debug/plannerslayer")));
const lines = readFileSync(args[0], "utf8").split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));

const home = mkdtempSync(path.join(tmpdir(), "plannerslayer-home-"));
const plans = path.join(home, "plans");
mkdirSync(plans);
mkdirSync(out, { recursive: true });
writeFileSync(path.join(plans, ".plannerslayer.json"), JSON.stringify({ user: "Ana Teste", repo: "", provider: "none" }));
const golden = JSON.parse(readFileSync(path.join(root, "crates/core/tests/golden/cases.json"), "utf8"));

const local = {
  plan: (date, name) => writeFileSync(path.join(plans, `${date}.json`), golden[name].saved.replace(/"date": "[^"]+"/, `"date": "${date}"`)),
  repo: (dir) => {
    cpSync(path.resolve(dir), path.join(home, "reviews"), { recursive: true });
    writeFileSync(path.join(plans, ".plannerslayer.json"), JSON.stringify({ user: "Ana Teste", repo: path.join(home, "reviews"), provider: "none" }));
  },
  provider: (name) => {
    const file = path.join(plans, ".plannerslayer.json");
    writeFileSync(file, JSON.stringify({ ...JSON.parse(readFileSync(file, "utf8")), provider: name }));
  },
  firstrun: () => rmSync(path.join(plans, ".plannerslayer.json")),
  write: (name, ...text) => writeFileSync(path.join(plans, name), text.join(" ")),
  file: (name, ...re) => match(readFileSync(path.join(plans, name), "utf8"), re.join(" ")),
  nofile: (name) => { if (existsSync(path.join(plans, name))) throw new Error(`${name} exists`); },
  clip: (mime, ...re) => match(spawnSync("xclip", ["-selection", "clipboard", "-o", "-t", mime], { env, encoding: "utf8", timeout: 3000 }).stdout ?? "", re.join(" ")),
};
function match(text, re) {
  if (!new RegExp(re, "s").test(text)) throw new Error(`no match for /${re}/ in:\n${text}`);
}

const x = spawn("Xvfb", ["-displayfd", "3", "-screen", "0", "2560x1600x24", "-nolisten", "tcp"], { stdio: ["ignore", "ignore", "ignore", "pipe"] });
const display = await new Promise((resolve, reject) => {
  x.once("error", reject);
  x.stdio[3].once("data", (d) => resolve(`:${String(d).trim()}`));
});
const env = { ...process.env, HOME: home, PLANS_DIR: plans, DISPLAY: display, GPUI_KIT_DRIVER: "stdin", GPUI_KIT_DRIVER_SIZE: size, RUST_BACKTRACE: "1" };
for (const k of ["WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "ANTHROPIC_API_KEY", "PLAN_REVIEWS_REPO", "PLANNER_USER"]) delete env[k];

let i = 0;
const isLocal = (l) => Object.hasOwn(local, l.split(" ")[0]);
const runLocal = (l) => { const [name, ...rest] = l.split(" "); local[name](...rest); };
let child;
let failed = "";
try {
  for (; i < lines.length && isLocal(lines[i]); i++) runLocal(lines[i]); // the state the app starts with
  const appEnv = at ? { ...env, LD_PRELOAD: process.env.FAKETIME_LIB ?? "libfaketime.so.1", FAKETIME: `@${at}`, FAKETIME_DONT_FAKE_MONOTONIC: "1", TZ: "America/Sao_Paulo" } : env;
  child = spawn(app, [], { env: appEnv, stdio: ["pipe", "pipe", "inherit"] });
  const exited = new Promise((r) => child.once("exit", (code, signal) => r({ code, signal })));
  const replies = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const send = async (command) => {
    child.stdin.write(command + "\n");
    for (;;) {
      const r = await Promise.race([replies.next(), new Promise((_, reject) => setTimeout(() => reject(new Error("no reply in 20 s")), 20000).unref())]);
      if (r.done) throw new Error("the app exited");
      if (r.value.startsWith("{")) return JSON.parse(r.value);
      console.log(r.value);
    }
  };
  await send("wait 600");
  for (; i < lines.length; i++) {
    if (isLocal(lines[i])) { runLocal(lines[i]); continue; }
    const command = lines[i].replace(/^screenshot (?!\/)/, `screenshot ${out}/`);
    if (command === "quit") {
      child.stdin.write("quit\n");
      const { code, signal } = await exited;
      if (code) throw new Error(`exit code ${code} ${signal ?? ""}`);
      continue;
    }
    const reply = await send(command);
    if (process.env.VERBOSE || command.startsWith("find")) console.log(command, "->", JSON.stringify(reply));
    if (!reply.ok) throw new Error(JSON.stringify(reply));
  }
} catch (e) {
  failed = `line "${lines[i]}": ${e.message}`;
} finally {
  child?.kill();
  x.kill();
  rmSync(home, { recursive: true, force: true });
}
console.log(failed ? `FAIL ${path.basename(args[0])}: ${failed}` : `ok ${path.basename(args[0])}`);
process.exit(failed ? 1 : 0);
