// Pictures of every screen of the real web build, on a computer and on a phone
// held each way: the menu, the toss, the openers, play with and without how to
// play, the cards between balls, and the end. Then it plays every kind of match
// to its end, and checks that whoever faces is who the card says.
//
//   just tour [out]
//
// The page's clock is driven from here. Needs Google Chrome, which it runs
// hidden.

import { chromium } from "playwright-core";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";

const DIST = path.resolve(process.argv[2]);
const OUT = path.resolve(process.argv[3]);
const ONLY = new RegExp(process.argv[4] ?? ".");
const PAGES = Number(process.env.PAGES ?? 6);
const NOTCH = process.env.NOTCH === "1";

const phone = { deviceScaleFactor: 2, hasTouch: true, isMobile: true };
const SCREENS = {
  computer: { viewport: { width: 1440, height: 900 } },
  upright: { viewport: { width: 390, height: 844 }, ...phone },
  small: { viewport: { width: 320, height: 568 }, ...phone },
  sideways: { viewport: { width: 844, height: 390 }, ...phone },
};
const INSETS = {
  upright: "--top: 59px !important; --home: 34px !important;",
  sideways: "--home: 21px !important;",
};
const PLAYS = ["bat", "bowl", "both"].flatMap((play) => [1, 2].map((players) => ({ play, players })));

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
  const $ = (id) => document.getElementById(id);
  const up = (id) => !$(id).classList.contains("hidden");
  const press = (code) => window.dispatchEvent(new KeyboardEvent("keydown", { code, bubbles: true }));
  let armed = true;
  window.tour = {
    up,
    press,
    wrong: [],
    // Where the marker is as it presses: later is worse.
    presses: 71,
    step(dt) {
      now += dt * 1000;
      const due = frames;
      frames = [];
      for (const f of due) f(now);
    },
    wait(seconds) {
      for (let t = 0; t < seconds; t += 0.05) this.step(0.05);
    },
    // Plays on, well enough, until one of `ids` is up.
    on(ids, most = 4000) {
      for (let t = 0; t < most; t += 0.04) {
        this.step(0.04);
        const there = ids.find(up);
        if (there) return there;
        if (up("replay-tag")) press("Space");
        // The one who faces has their score starred, and is lit on the card.
        if (up("facing") && !/^[A-L] \d+\*?/.test($("facing").textContent)) this.wrong.push($("facing").textContent);
        if (up("choose") && /Run in/.test($("pad-word").textContent)) press("Space");
        const at = up("meter") ? parseFloat($("meter-mark").style.top) : 0;
        if (at < 20) armed = true;
        if (armed && at > this.presses && at < this.presses + 13) {
          armed = false;
          press("Space");
        }
      }
      return null;
    },
  };
}

async function open(screen, saved, seed) {
  const context = await browser.newContext({ ...SCREENS[screen], reducedMotion: "reduce" });
  const page = await context.newPage();
  page.errors = [];
  page.on("pageerror", (e) => page.errors.push(e.message));
  await page.addInitScript(puppet, { seed, saved: `nation=india level=Easy overs=2 ${saved}` });
  await page.goto(URL_);
  await page.waitForFunction(() => (window.tour.step(1 / 60), window.tour.up("menu")), null, { polling: 100, timeout: 60_000 });
  if (NOTCH && INSETS[screen]) await page.addStyleTag({ content: `:root { ${INSETS[screen]} }` });
  return page;
}

const done = async (page, name) => {
  const wrong = await page.evaluate(() => window.tour.wrong);
  await page.context().close();
  if (page.errors.length) throw new Error(`${name}: ${page.errors[0]}`);
  if (wrong.length) throw new Error(`${name}: facing "${wrong[0]}"`);
};

const jobs = [];
for (const screen of Object.keys(SCREENS)) {
  const snap = async (page, name) => page.screenshot({ path: path.join(OUT, `${screen}-${name}.png`) });
  const click = (page, sel, wait = 0.7) =>
    page.evaluate(([sel, wait]) => (document.querySelector(sel).click(), window.tour.wait(wait)), [sel, wait]);
  const on = (page, ids) => page.evaluate((ids) => window.tour.on(ids), ids);
  jobs.push([`${screen}-bat`, async () => {
    const page = await open(screen, "players=1 play=bat view=third", 5);
    await snap(page, "01-menu");
    await click(page, "#play");
    await snap(page, "02-openers");
    await click(page, "#open", 1.5);
    await snap(page, "03-bat");
    await click(page, "#help", 0.2);
    await snap(page, "04-bat-help");
    await click(page, "#help", 0.2);
    await page.evaluate(() => (window.tour.presses = 85));
    if ((await on(page, ["next-batter", "over"])) === "next-batter") {
      await page.evaluate(() => window.tour.wait(0.7));
      await snap(page, "05-next-batter");
      await click(page, "#guard", 1.5);
      await snap(page, "06-new-batter");
      await click(page, "#pause", 0.1);
      await snap(page, "07-paused");
      await click(page, "#resume", 0.1);
    }
    while ((await on(page, ["over", "next-batter"])) !== "over") await click(page, "#guard");
    await snap(page, "08-over");
    await done(page, screen);
  }]);
  jobs.push([`${screen}-bowl`, async () => {
    const page = await open(screen, "players=1 play=bowl view=third", 5);
    await click(page, "#play", 1);
    await snap(page, "11-bowl");
    await click(page, "#help", 0.2);
    await snap(page, "12-bowl-help");
    await click(page, "#help", 0.2);
    await on(page, ["over"]);
    await snap(page, "13-over");
    await done(page, screen);
  }]);
  jobs.push([`${screen}-both`, async () => {
    const page = await open(screen, "players=2 play=both view=first", 5);
    await snap(page, "21-menu");
    await click(page, "#play");
    await snap(page, "22-toss");
    await click(page, "[data-first=bat]");
    await snap(page, "23-openers");
    await click(page, "#open", 1.5);
    await snap(page, "24-first-person");
    while ((await on(page, ["break", "next-batter"])) !== "break") await click(page, "#guard");
    await snap(page, "25-break");
    await done(page, screen);
  }]);
}
for (const { play, players } of PLAYS)
  jobs.push([`match-${players}-${play}`, async () => {
    const page = await open("computer", `players=${players} play=${play} view=third`, 11);
    const said = await page.evaluate(() => {
      const { tour } = window;
      const said = [];
      const press = (id) => (tour.wait(0.7), document.getElementById(id).click(), tour.step(0.05));
      document.getElementById("play").click();
      tour.step(0.05);
      for (;;) {
        const at = tour.on(["toss", "openers", "next-batter", "break", "over"]);
        if (at === "toss") {
          said.push(document.getElementById("toss-words").textContent);
          tour.wait(0.7);
          const first = document.querySelector("[data-first=bowl]");
          (first ?? document.getElementById("tossed")).click();
        } else if (at === "openers") press("open");
        else if (at === "next-batter") press("guard");
        else if (at === "break") said.push(document.getElementById("break-result").textContent), press("next");
        else return [...said, at && document.getElementById("result").textContent];
      }
    });
    console.log(`${players} player ${play}:\n  ${said.join("\n  ")}`);
    if (!said.at(-1)) throw new Error("never ended");
    await page.screenshot({ path: path.join(OUT, `match-${players}-${play}.png`) });
    await done(page, `match-${players}-${play}`);
  }]);

fs.mkdirSync(OUT, { recursive: true });
const left = jobs.filter(([name]) => ONLY.test(name));
let failed = 0;
const next = async () => {
  for (let job; (job = left.shift()); )
    try {
      await job[1]();
    } catch (e) {
      failed += 1;
      console.error(`${job[0]}: ${e.message ?? e}`);
    }
};
await Promise.all(Array.from({ length: PAGES }, next));
await browser.close();
server.close();
process.exitCode = failed ? 1 : 0;
