// Drives the real app in a private X display and fails on the first command the app rejects.
//
//   cargo build -p plannerslayer --features driver
//   node tools/ui/drive.mjs tools/ui/scenarios/<name>.txt [--size 1440x900] [--at "2026-03-10 09:50:00"] [--out dir]
//
// A scenario has one driver command per line (click, type, key, find, screenshot, wait, ...; see gpui-kit's driver).
// Extra commands handled here; the ones at the top of a file run before the app starts:
//   screenshot <name.png>         the window as the X server has it, into --out
//   size <WxH> / at <time>        same as the options
//   plan <date> <case>            writes a golden case as that day's plan
//   tasks <date> <count>         seeds numbered complete tasks for long-plan scenarios
//   fixture <file> <name>         copies fixtures/<file> into the plans folder as <name>
//   repo <dir>                    connects a copy of a review repository
//   provider <name> / firstrun    changes or removes the settings
//   fakeclaude                    puts fixtures/claude first on PATH (no other assistant is ever reachable)
//   notifications                 gives the app a private desktop notification service
//   write <name> <text>           writes a file in the plans folder
//   remove <name> / mode <octal>  deletes a plans file / changes the plans folder's permissions
//   file <name> <regex>           the file in the plans folder must match
//   json <name> <expression>      the expression over the parsed file, `d`, must be true
//   nofile <name>                 the file must not exist
//   clip <mime> <regex>           the clipboard must hold a match for that type
//   expect <regex> => <selector>  the element's reported state must match
//   gone <selector>               no element matches
//   title <regex>                 the window's title must match
//   notified <regex>              a desktop notification matched
//   click-notification            the last notification is clicked
//   restart                       quits the app and starts it again on the same files
//   close-window / exited         asks the window to close as Alt+F4 does / the process must have ended
// Never touches real plans or the desktop: PLANS_DIR, HOME and the display are private and temporary.
// Needs Xvfb, xclip, xdotool, (for --at) libfaketime and (for notifications) dbus-daemon with python3-dbus.
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.join(here, "../..");
const args = process.argv.slice(2);
const option = (name, fallback) => {
  const i = args.indexOf(`--${name}`);
  return i < 0 ? fallback : args.splice(i, 2)[1];
};
let size = option("size", "1440x900");
let at = option("at");
const out = path.resolve(option("out", path.join(tmpdir(), "plannerslayer-ui")));
const app = path.resolve(option("app", path.join(root, "target/debug/plannerslayer")));
const lines = readFileSync(args[0], "utf8").split("\n").map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));

const home = mkdtempSync(path.join(tmpdir(), "plannerslayer-home-"));
const plans = path.join(home, "plans");
const bin = path.join(home, "bin");
mkdirSync(plans);
mkdirSync(bin);
mkdirSync(out, { recursive: true });
// Stubs ahead of anything installed, so a scenario can never reach a real assistant.
for (const cli of ["claude", "codex", "copilot"]) writeFileSync(path.join(bin, cli), "#!/bin/sh\nexit 1\n", { mode: 0o755 });
const settingsFile = path.join(plans, ".plannerslayer.json");
const settings = { user: "Ana Teste", repo: "", provider: "none" };
const saveSettings = (patch) => writeFileSync(settingsFile, JSON.stringify(Object.assign(settings, patch)));
saveSettings({});
const golden = JSON.parse(readFileSync(path.join(root, "crates/core/tests/golden/cases.json"), "utf8"));
const inPlans = (name) => path.join(plans, name);
const read = (name) => readFileSync(inPlans(name), "utf8");

let env;
let child;
let replies;
let exited;
let bus;
let notifier;
const notifications = [];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

function match(text, re) {
  if (!new RegExp(re, "s").test(text)) throw new Error(`no match for /${re}/ in:\n${text}`);
}
/** Retries an assertion for a few seconds: saves and reloads happen on their own clock. */
async function eventually(check) {
  for (const deadline = Date.now() + 4000; ; await sleep(100)) {
    try {
      return await check();
    } catch (error) {
      if (Date.now() > deadline) throw error;
    }
  }
}

async function send(command) {
  child.stdin.write(command + "\n");
  for (;;) {
    let timer;
    const timeout = new Promise((_, reject) => (timer = setTimeout(() => reject(new Error("no reply in 20 s")), 20000)));
    const r = await Promise.race([replies.next(), timeout]).finally(() => clearTimeout(timer));
    if (r.done) throw new Error("the app exited");
    if (r.value.startsWith("{")) return JSON.parse(r.value);
    console.log(r.value);
  }
}

const before = {
  size: (value) => (size = value),
  notifications: async () => {
    bus = spawn("dbus-daemon", ["--session", "--nofork", "--print-address=1"], { stdio: ["ignore", "pipe", "ignore"] });
    const address = String(await new Promise((r) => bus.stdout.once("data", r))).trim();
    notifier = spawn("/usr/bin/python3", ["-I", path.join(here, "notify-server.py")], {
      env: { ...process.env, DBUS_SESSION_BUS_ADDRESS: address },
      stdio: ["pipe", "pipe", "inherit"],
    });
    const output = createInterface({ input: notifier.stdout });
    await new Promise((ready) => output.on("line", (line) => (line === "ready" ? ready() : notifications.push(line))));
    env.DBUS_SESSION_BUS_ADDRESS = address;
  },
};

const local = {
  at: (...value) => (at = value.join(" ")),
  plan: (date, name) => writeFileSync(inPlans(`${date}.json`), golden[name].saved.replace(/"date": "[^"]+"/, `"date": "${date}"`)),
  tasks: (date, count) => {
    const plan = JSON.parse(golden.strong.saved);
    plan.date = date;
    plan.items = Array.from({ length: Number(count) }, (_, i) => ({ ...plan.items[0], title: `Report ${i + 1}` }));
    plan.review.items = [];
    writeFileSync(inPlans(`${date}.json`), JSON.stringify(plan));
  },
  fixture: (file, name) => copyFileSync(path.join(here, "fixtures", file), inPlans(name)),
  repo: (dir) => {
    cpSync(path.resolve(root, dir), path.join(home, "reviews"), { recursive: true });
    saveSettings({ repo: path.join(home, "reviews") });
  },
  provider: (name) => saveSettings({ provider: name }),
  firstrun: () => rmSync(settingsFile),
  fakeclaude: () => {
    copyFileSync(path.join(here, "fixtures/claude"), path.join(bin, "claude"));
    chmodSync(path.join(bin, "claude"), 0o755);
  },
  write: (name, ...text) => writeFileSync(inPlans(name), text.join(" ")),
  remove: (name) => rmSync(inPlans(name)),
  mode: (octal) => chmodSync(plans, parseInt(octal, 8)),
  file: (name, ...re) => eventually(() => match(read(name), re.join(" "))),
  json: (name, ...expression) =>
    eventually(() => {
      const d = JSON.parse(read(name));
      if (!new Function("d", `return (${expression.join(" ")})`)(d)) throw new Error(`false for:\n${JSON.stringify(d, null, 1)}`);
    }),
  nofile: (name) => {
    if (existsSync(inPlans(name))) throw new Error(`${name} exists`);
  },
  clip: (mime, ...re) =>
    eventually(() => match(spawnSync("xclip", ["-selection", "clipboard", "-o", "-t", mime], { env, encoding: "utf8", timeout: 3000 }).stdout ?? "", re.join(" "))),
  expect: (...words) => {
    const [re, selector] = words.join(" ").split(" => ");
    return eventually(async () => {
      const reply = await send(`find ${selector}`);
      if (!reply.ok) throw new Error(JSON.stringify(reply));
      match(JSON.stringify(reply), re);
      console.log(`expect ${re} => ${selector}: ok`);
    });
  },
  gone: (...selector) =>
    eventually(async () => {
      const reply = await send(`find ${selector.join(" ")}`);
      if (!reply.ok || reply.count !== 0) throw new Error(`still there: ${JSON.stringify(reply)}`);
    }),
  title: (...re) =>
    eventually(() => {
      const names = spawnSync("xdotool", ["search", "--name", "PLANNERSLAYER", "getwindowname", "%@"], { env, encoding: "utf8" }).stdout;
      match(names, re.join(" "));
      console.log(`title: ${names.trim()}`);
    }),
  notified: (...re) =>
    eventually(() => {
      match(notifications.join("\n"), re.join(" "));
      console.log(`notified: ${notifications.at(-1)}`);
    }),
  "click-notification": async () => {
    notifier.stdin.write("click\n");
    await sleep(500);
  },
  // The driver's own screenshot needs a renderer Linux does not have, so the picture is taken from the X server.
  screenshot: (name) =>
    eventually(() => {
      const file = path.resolve(out, name);
      const found = spawnSync("xdotool", ["search", "--name", "PLANNERSLAYER", "getwindowgeometry", "--shell"], { env, encoding: "utf8" }).stdout;
      const value = (key) => found.match(new RegExp(`^${key}=(-?\\d+)`, "m"))?.[1];
      const grabbed = spawnSync("/usr/bin/python3", ["-I", path.join(here, "grab.py"), file, value("X"), value("Y"), value("WIDTH"), value("HEIGHT")], { env, encoding: "utf8" });
      if (grabbed.status) throw new Error(`screenshot: ${grabbed.stderr}\n${found}`);
      console.log(`screenshot ${file}`);
    }),
  "close-window": async () => {
    const ids = spawnSync("xdotool", ["search", "--name", "PLANNERSLAYER"], { env, encoding: "utf8" }).stdout.trim().split("\n");
    const sent = spawnSync("/usr/bin/python3", ["-I", path.join(here, "close.py"), ids[0]], { env, encoding: "utf8" });
    if (sent.status) throw new Error(`close-window: ${sent.stderr}`);
    await sleep(500);
  },
  exited: async () => {
    const result = await Promise.race([exited, sleep(5000)]);
    if (!result || result.code || result.signal) throw new Error(`the app did not exit cleanly: ${JSON.stringify(result)}`);
  },
  restart: async () => {
    await quit();
    await launch();
  },
};

async function launch() {
  const appEnv = at ? { ...env, LD_PRELOAD: process.env.FAKETIME_LIB ?? "libfaketime.so.1", FAKETIME: `@${at}`, FAKETIME_DONT_FAKE_MONOTONIC: "1" } : env;
  child = spawn(app, [], { env: { ...appEnv, GPUI_KIT_DRIVER_SIZE: size }, stdio: ["pipe", "pipe", "inherit"] });
  exited = new Promise((r) => child.once("exit", (code, signal) => r({ code, signal })));
  replies = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  await send("wait 700");
}

async function quit() {
  child.stdin.write("quit\n");
  const { code, signal } = await exited;
  if (code || signal) throw new Error(`exit code ${code} ${signal ?? ""}`);
}

const x = spawn("Xvfb", ["-displayfd", "3", "-screen", "0", "2560x1600x24", "-nolisten", "tcp"], { stdio: ["ignore", "ignore", "ignore", "pipe"] });
const display = await new Promise((resolve, reject) => {
  x.once("error", reject);
  x.stdio[3].once("data", (d) => resolve(`:${String(d).trim()}`));
});
env = { ...process.env, HOME: home, PLANS_DIR: plans, DISPLAY: display, PATH: `${bin}:${process.env.PATH}`, TZ: "America/Sao_Paulo", GPUI_KIT_DRIVER: "stdin", RUST_BACKTRACE: "1" };
for (const k of ["WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "ANTHROPIC_API_KEY", "PLAN_REVIEWS_REPO", "PLANNER_USER"]) delete env[k];

let i = 0;
const commandOf = (l) => l.split(" ")[0];
const run = (table, l) => {
  const [name, ...rest] = l.split(" ");
  return table[name](...rest);
};
let failed = "";
try {
  // The state the app starts with. Assertions that need the app end this block.
  const setup = ["size", "at", "notifications", "plan", "tasks", "fixture", "repo", "provider", "firstrun", "fakeclaude", "write", "mode"];
  for (; i < lines.length && setup.includes(commandOf(lines[i])); i++) await run({ ...local, ...before }, lines[i]);
  await launch();
  for (; i < lines.length; i++) {
    if (Object.hasOwn(local, commandOf(lines[i]))) {
      await run(local, lines[i]);
      continue;
    }
    const command = lines[i];
    if (command === "quit") {
      await quit();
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
  notifier?.kill();
  bus?.kill();
  x.kill();
  chmodSync(plans, 0o700);
  rmSync(home, { recursive: true, force: true });
}
console.log(failed ? `FAIL ${path.basename(args[0])}: ${failed}` : `ok ${path.basename(args[0])}`);
process.exit(failed ? 1 : 0);
