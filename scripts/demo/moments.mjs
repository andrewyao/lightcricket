// Pictures of the real web build at fixed moments of a ball, not at clock
// times, with one contact sheet for each stroke: to compare how the game looks
// before and after a change. It opens no window.
//
//   just moments [out]
//   node scripts/demo/moments.mjs <built page> <out> [only]
//
// `only` picks runs whose name matches it, such as "upright-.*-pull". With
// STRIP=1 each run is a strip of frames from the press on, a tenth of a second
// apart, to see how the camera moves; LENGTH is its seconds. NOTCH=1 stands in for a phone's notch
// and home bar. Needs Google Chrome.
//
// The page's clock, its frames and its dice are driven from here, so a ball
// goes the same way every time and each frame falls where it is asked to.

import { chromium } from "playwright-core";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const DIST = path.resolve(process.argv[2]);
const OUT = path.resolve(process.argv[3]);
const ONLY = new RegExp(process.argv[4] ?? ".");
const STRIP = process.env.STRIP === "1";
// Seconds of it.
const LENGTH = Number(process.env.LENGTH ?? 1.4);
const NOTCH = process.env.NOTCH === "1";
// How many balls are played at once.
const PAGES = Number(process.env.PAGES ?? 6);
const MOTION = process.env.STILL === "1" ? "reduce" : "no-preference";

const SCREENS = {
  computer: { viewport: { width: 1440, height: 900 } },
  upright: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true },
  sideways: { viewport: { width: 844, height: 390 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true },
};
// What a notch and a home bar cover on such a phone.
const INSETS = {
  upright: { top: 59, right: 0, bottom: 34, left: 0 },
  sideways: { top: 0, right: 59, bottom: 21, left: 59 },
};

// Each shot: the first ball, on Easy, of the game that `seed` starts, pressed
// `off` seconds from the best moment, and what the game says of it. Either
// hand plays it the same way. `calls` runs are called, each as soon as it can
// be, besides those the batters take by themselves.
const SHOTS = {
  drive: { seed: 157, off: 0.05, says: "Square drive, middled", ends: "FOUR!" },
  pull: { seed: 62, off: 0, says: "Pull, middled", ends: "SIX!" },
  cut: { seed: 20, off: 0.05, says: "Square cut, middled", ends: "FOUR!" },
  six: { seed: 32, off: 0, says: "Straight drive, middled", ends: "SIX!" },
  defend: { seed: 32, off: 0, soft: true, says: "soft Straight drive, middled", ends: "Dot ball" },
  miss: { seed: 95, off: -0.42, says: "Off drive, beaten", ends: "Dot ball" },
  runs: { seed: 83, off: 0.1, says: "Square drive", ends: "3 runs" },
  caught: { seed: 17, off: 0.05, says: "Pull", ends: /^OUT! Caught/ },
  lbw: { seed: 8, off: 0.16, says: /, beaten/, ends: /^OUT! (LBW|Bowled)/i },
  runout: { seed: 39, off: 0.05, calls: 1, says: "Square drive", ends: "OUT! Run out" },
};

const FRAME = 1 / 60;
// Where the timing slider's marker is at the best moment to press, and how
// far it runs a second (`CENTRE` and `LEAD_IN` in session.rs).
const CENTRE = 75;
const RUNS = 75 / 0.8;
// From the best press to the ball reaching the bat, near enough, for a miss.
const REACHES = 0.135;
// From the start to the first ball: `PAUSE` in session.rs and a quick bowler's
// run-up in people.rs.
const RUN_UP = 4.2;

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".mjs": "text/javascript", ".wasm": "application/wasm", ".png": "image/png" };
const server = http.createServer((req, res) => {
  const name = new URL(req.url, "http://x").pathname;
  const file = path.join(DIST, name === "/" ? "index.html" : path.normalize(name));
  if (!file.startsWith(DIST) || !fs.existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream" });
  fs.createReadStream(file).pipe(res);
});
await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
const URL_ = `http://127.0.0.1:${server.address().port}/`;

const browser = await chromium.launch({
  channel: "chrome",
  headless: true,
  args: ["--hide-scrollbars", "--mute-audio", "--enable-unsafe-webgpu"],
});

// Runs in the page before the game: its clock stands still until `step`.
function puppet({ seed, saved }) {
  let now = 1000;
  let frames = [];
  performance.now = () => now;
  Object.defineProperty(Event.prototype, "timeStamp", { get: () => now });
  Math.random = () => (seed + 0.5) / 1e15;
  window.requestAnimationFrame = (f) => frames.push(f);
  localStorage.setItem("lightcricket.saved", saved);
  const told = [];
  window.puppet = {
    seconds: () => now / 1000,
    // The game tells its app when the bat meets the ball. Only once it has
    // started, or it would take the page for the app.
    listen: () => (window.webkit = { messageHandlers: { cricket: { postMessage: (m) => told.push(m) } } }),
    calls: 0,
    step(dt) {
      now += dt * 1000;
      const run = document.getElementById("run");
      const call = this.text("call");
      if (this.calls && !run.classList.contains("hidden") && ["Wait", "No!"].includes(call)) {
        this.calls -= 1;
        this.key("Space");
        // Twice, to go on a No.
        if (call === "No!") this.key("Space");
      }
      const due = frames;
      frames = [];
      for (const f of due) f(now);
    },
    // Steps until `until` says so, or for `most` seconds.
    run(dt, until, most) {
      const from = now;
      const there = new Function("p", `return ${until}`);
      while (now - from < most * 1000 - 1e-6) {
        this.step(Math.min(dt, most - (now - from) / 1000));
        if (there(this)) return true;
      }
      return false;
    },
    hidden: (id) => document.getElementById(id).classList.contains("hidden"),
    text: (id) => (window.puppet.hidden(id) ? "" : document.getElementById(id).textContent),
    marker: () => parseFloat(document.getElementById("meter-mark").style.top),
    met: () => told.some((m) => m.startsWith("bat ")),
    key: (code, shiftKey = false) =>
      window.dispatchEvent(new KeyboardEvent("keydown", { code, key: code === "Space" ? " " : code, shiftKey, bubbles: true })),
  };
}

async function shoot(run) {
  const { screen, hand, view, shot, name } = run;
  const { seed, off, soft = false, calls = 0, says, ends } = SHOTS[shot];
  const context = await browser.newContext({ ...SCREENS[screen], reducedMotion: MOTION });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.addInitScript(puppet, {
    seed,
    saved: `players=1 nation=australia hand=${hand} level=Easy overs=2 view=${view}`,
  });
  await page.goto(URL_);
  // The game starts on a frame, once its art has come.
  await page.waitForFunction(() => (window.puppet.step(1 / 60), !window.puppet.hidden("menu")), null, { polling: 100, timeout: 60_000 });
  if (NOTCH && INSETS[screen]) {
    const vars = Object.entries(INSETS[screen]).map(([side, px]) => `--${side}: ${px}px !important;`);
    await page.addStyleTag({ content: `:root { ${vars.join(" ")} }` });
  }
  const go = (dt, until, most) => page.evaluate(([dt, until, most]) => window.puppet.run(dt, until, most), [dt, until, most]);
  const wait = (seconds) => go(FRAME, "false", seconds);
  const pictures = [];
  const facts = {};
  const snap = async (moment) => {
    const file = path.join(OUT, `${name}-${moment}.png`);
    await page.screenshot({ path: file });
    pictures.push({ moment, file });
    const said = await page.evaluate(() => document.getElementById("perf").textContent);
    facts[moment] = said.split(" · ")[1];
  };
  const seconds = () => page.evaluate(() => window.puppet.seconds());

  await page.evaluate(() => (window.puppet.listen(), document.getElementById("play").click()));
  // The openers go out as saved, once the card has been up long enough.
  await wait(0.6);
  await page.evaluate(() => document.getElementById("open").click());
  await wait(1.2);
  if (!STRIP) await snap("1-stance");
  // In small steps from just before the ball is let go, to know when it was.
  await wait(RUN_UP - 1.3);
  if (!(await go(0.002, `p.text("caption").includes("km/h")`, 0.3))) throw new Error(`${name}: never bowled`);
  const released = await seconds();
  await go(FRAME, `p.marker() >= ${CENTRE + (off - FRAME) * RUNS}`, 3);
  await go(0.002, `p.marker() >= ${CENTRE + off * RUNS}`, 0.1);
  if (!STRIP) await snap("2-backswing");
  await page.evaluate(([soft, calls]) => ((window.puppet.calls = calls), window.puppet.key("Space", soft)), [soft, calls]);
  if (/beaten/.test(String(says))) await wait(REACHES - off);
  else if (!(await go(0.002, "p.met()", 0.4))) throw new Error(`${name}: never met`);
  const met = (await seconds()) - released;
  if (STRIP) {
    for (let i = 0; i <= LENGTH * 10; i++) {
      await snap(`${(i / 10).toFixed(1)}s`);
      await wait(0.1);
    }
  } else {
    await snap("3-contact");
    await wait(0.25);
    await snap("4-after-0.25s");
    const caption = await page.evaluate(() => window.puppet.text("caption"));
    if (typeof says === "string" ? !caption.startsWith(says) : !says.test(caption)) throw new Error(`${name}: "${caption}", not "${says}"`);
    await wait(0.75);
    await snap("5-after-1s");
    await go(FRAME, `p.text("banner")`, 15);
    await snap("6-end");
    const banner = await page.evaluate(() => window.puppet.text("banner"));
    if (typeof ends === "string" ? banner !== ends : !ends.test(banner)) throw new Error(`${name}: "${banner}", not "${ends}"`);
    // The replay runs up to the ball at 0.45 of its speed (`cuts` in camera.rs).
    if (/SIX|OUT/.test(banner)) {
      await wait(1);
      await snap("6-umpire");
    }
    if (await go(FRAME, `!p.hidden("replay-tag")`, 2.6)) {
      await wait((0.5 + met) / 0.45);
      await snap("7-replay-contact");
      await wait(0.35 / 0.45 + 0.65);
      await snap("8-replay-after-1s");
    }
  }
  await context.close();
  if (errors.length) throw new Error(`${name}: ${errors[0]}`);
  return { pictures, facts };
}

async function sheet(name, screen, pictures) {
  const { width, height } = SCREENS[screen].viewport;
  const across = STRIP ? 5 : 4;
  const wide = Math.round(width > height ? 1800 / across : 1200 / across);
  const cells = pictures.map(({ moment, file }) => {
    const data = fs.readFileSync(file).toString("base64");
    return `<figure><img src="data:image/png;base64,${data}"><figcaption>${moment}</figcaption></figure>`;
  });
  const page = await browser.newPage({ viewport: { width: wide * across, height: 100 } });
  await page.setContent(`<style>
    body { margin: 0; display: grid; grid-template-columns: repeat(${across}, 1fr); background: #111; color: #fff; font: 14px system-ui; }
    figure { margin: 2px; } img { width: 100%; display: block; } figcaption { padding: 2px 4px; }
  </style>${cells.join("")}`);
  await page.screenshot({ path: path.join(OUT, `sheet-${name}.png`), fullPage: true });
  await page.close();
}

fs.mkdirSync(OUT, { recursive: true });
const runs = [];
for (const screen of Object.keys(SCREENS))
  for (const view of ["third", "first"])
    for (const hand of ["right", "left"])
      for (const shot of Object.keys(SHOTS)) {
        const name = `${screen}-${view}-${hand}-${shot}`;
        if (ONLY.test(name)) runs.push({ screen, view, hand, shot, name });
      }
// Added to what an earlier run left there.
const FACTS = path.join(OUT, "triangles.json");
const facts = fs.existsSync(FACTS) ? JSON.parse(fs.readFileSync(FACTS)) : {};
let failed = 0;
const next = async () => {
  for (let run; (run = runs.shift()); ) {
    try {
      const shown = await shoot(run);
      facts[run.name] = shown.facts;
      await sheet(run.name, run.screen, shown.pictures);
      console.log(run.name);
    } catch (e) {
      failed += 1;
      console.error(String(e.message ?? e));
    }
  }
};
await Promise.all(Array.from({ length: PAGES }, next));
const sorted = Object.fromEntries(Object.entries(facts).sort(([a], [b]) => a.localeCompare(b)));
fs.writeFileSync(FACTS, `${JSON.stringify(sorted, null, 1)}\n`);
await browser.close();
server.close();
process.exitCode = failed ? 1 : 0;
