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
        if (up("who-bowls")) press("Space");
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
    await snap(page, "11-who-bowls");
    await click(page, "[data-bowler='4']", 0.1);
    await click(page, "#bowler", 1);
    await snap(page, "12-aim-spin");
    await click(page, "#rebowl", 0.1);
    await click(page, "[data-bowler='1']", 0.1);
    await click(page, "#bowler", 1);
    // The spot goes to where the pitch is pressed, with a mouse or a finger.
    const lands = () => page.evaluate(() => document.querySelector("#choose .lands b").textContent);
    for (const [name, want] of [["Yorker", /^Yorker, .*leg/], ["Short", /^Short, .*leg/]]) {
      const at = await page.evaluate((name) => {
        const named = [...document.querySelectorAll("#lengths .length")].find((e) => e.textContent === name).getBoundingClientRect();
        const [off, leg] = [...document.querySelectorAll("#lengths .line")].map((e) => e.getBoundingClientRect()).map((r) => r.left + r.width / 2);
        // To leg of the middle: how far depends on how the pitch slants.
        return [(off + leg) / 2 + (leg - off) / 8, named.top + named.height / 2];
      }, name);
      await (screen === "computer" ? page.mouse.click(...at) : page.touchscreen.tap(...at));
      await page.evaluate(() => window.tour.wait(0.5));
      if (!want.test(await lands())) throw new Error(`${screen}: pressed ${name}, aimed at ${await lands()}`);
      await snap(page, `13-aim-${name.toLowerCase()}`);
    }
    await click(page, "#help", 0.2);
    await snap(page, "14-bowl-help");
    await click(page, "#help", 0.2);
    await page.evaluate(() => (window.tour.press("Space"), window.tour.wait(0.3)));
    await snap(page, "15-sets-off");
    await page.evaluate(() => window.tour.wait(1.2));
    await snap(page, "16-runs-in");
    await on(page, ["over"]);
    await snap(page, "17-over");
    await done(page, screen);
  }]);
  // A knockout played out: on at one press after a win, and from the start
  // after a loss.
  jobs.push([`${screen}-cup`, async () => {
    const page = await open(screen, "players=1 play=bat view=third", 7);
    const words = (id) => page.evaluate((id) => window.tour.up(id) ? document.getElementById(id).textContent.replace(/ Space$/, "") : "", id);
    await click(page, "#play");
    // Nothing is said of it until a match is over.
    if (/final/i.test(await page.evaluate(() => document.getElementById("openers").textContent))) throw new Error("cup: told of too soon");
    await snap(page, "40-openers");
    await click(page, "#open");
    const TITLES = ["You\u2019re through!", "You\u2019re through!", "Champions!"];
    const NEXT = [/^Semi-final v /, /^Final v /, /^New tournament$/];
    const met = new Set();
    let [round, lost, games] = [0, false, 0];
    while (round < 3 && games < 10) {
      games += 1;
      // The first of all is lost on purpose.
      await page.evaluate((presses) => {
        window.tour.presses = presses;
        while (window.tour.on(["next-batter", "over"]) === "next-batter") window.tour.wait(0.7), document.getElementById("guard").click();
        window.tour.step(0.05);
      }, lost ? 71 : 90);
      const [best, result] = [await words("best"), await words("result")];
      const won = / win! /.test(result);
      if (!/^You made \d+/.test(best)) throw new Error(`cup: no best: ${best}`);
      if ((await words("over-title")) !== "Stumps") throw new Error("cup: the result is not first");
      const first = await words("again");
      const shows = won || round > 0;
      if (first !== (shows ? "Continue to tournament" : "Play again")) throw new Error(`cup: ${won} ${round}: ${first}`);
      // By a real mouse: at once it does nothing.
      const press = async () => page.mouse.click(...(await page.evaluate(() => {
        const r = document.getElementById("again").getBoundingClientRect();
        return [r.x + r.width / 2, r.y + r.height / 2];
      })));
      await page.evaluate(() => window.tour.wait(0.1));
      if (won || !lost) await snap(page, won ? `4${2 + round}-round-${round + 1}` : "41-out");
      await press();
      if (!(await page.evaluate(() => (window.tour.step(0.05), window.tour.up("over") && window.tour.up("result"))))) throw new Error("cup: a tap for the last ball left the result");
      await page.evaluate(() => window.tour.wait(1.6));
      if (shows) {
        await press();
        await page.evaluate(() => window.tour.wait(0.7));
        const [title, go] = [await words("over-title"), await words("again")];
        if (won ? title !== TITLES[round] || !NEXT[round].test(go) : title !== "Knocked out" || go !== "Play again") throw new Error(`cup: ${won} ${round}: ${title} ${go}`);
        if (won) await snap(page, `4${2 + round}-round-${round + 1}-cup`);
        met.add(go);
      }
      lost ||= !won;
      round = won ? round + 1 : 0;
      if (round === 3) break;
      await press();
      // The button it was on must not keep the next game's Space.
      await page.evaluate(() => {
        window.addEventListener("keydown", (e) => (window.tour.took = e.defaultPrevented), { once: true });
        window.tour.wait(0.2);
      });
      await page.keyboard.press("Space");
      if (!(await page.evaluate(() => window.tour.took))) throw new Error("cup: Space did not reach the game");
      const target = (await words("vital")).match(/Target (\d+)/)?.[1];
      if (target !== "18") throw new Error(`cup: chasing ${target}`);
    }
    if (round < 3) throw new Error(`cup: never champions in ${games}`);
    console.log(`${screen} cup: champions in ${games} games: ${[...met].join(", ")}`);
    await done(page, `${screen}-cup`);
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
// Everyone is a woman, on both sides, when that is what the menu says.
jobs.push(["women", async () => {
  for (const [play, starts] of [["bowl", null], ["bat", "#open"]]) {
    const page = await open("computer", `players=1 play=${play} view=third side=female`, 5);
    if (!starts) await page.screenshot({ path: path.join(OUT, "women-1-menu.png") });
    const press = (sel) => page.evaluate((sel) => (document.querySelector(sel).click(), window.tour.wait(1.5)), sel);
    await press("#play");
    if (starts) await press(starts);
    if (await page.evaluate(() => window.tour.up("menu"))) throw new Error("women: it did not start");
    await page.screenshot({ path: path.join(OUT, `women-2-${play}.png`) });
    await done(page, "women");
  }
}]);
// Batters who have called a run turn back when the ball goes for a boundary.
for (const view of ["first", "third"])
  jobs.push([`four-${view}`, async () => {
    const page = await open("computer", `players=1 play=bat view=${view}`, 7);
    await page.evaluate(() => (document.getElementById("play").click(), window.tour.wait(1), document.getElementById("open").click()));
    const four = await page.evaluate(() => {
      const { tour } = window;
      let armed = true;
      for (let n = 0; n < 60_000; n += 1) {
        tour.step(0.04);
        if (tour.up("banner") && /four|six/i.test(document.getElementById("banner").textContent)) return true;
        for (const [card, button] of [["next-batter", "guard"], ["over", "finish"], ["menu", "play"], ["openers", "open"]])
          if (tour.up(card)) tour.wait(0.7), document.getElementById(button).click(), tour.step(0.04);
        if (tour.up("replay-tag")) tour.press("Space");
        // Called again and again, whatever the judge says.
        if (tour.up("run") && n % 3 === 0) tour.press("Space");
        const at = tour.up("meter") ? parseFloat(document.getElementById("meter-mark").style.top) : 0;
        if (at < 20) armed = true;
        if (armed && at > 71 && at < 84) (armed = false), tour.press("Space");
      }
      return false;
    });
    if (!four) throw new Error("four: none hit");
    for (const k of [1, 2, 3, 4]) {
      await page.screenshot({ path: path.join(OUT, `four-${view}-${k}.png`) });
      await page.evaluate(() => window.tour.wait(0.5));
    }
    await done(page, "four");
  }]);
// The field jogs across for a new grip, and then stands.
jobs.push(["field", async () => {
  const page = await open("computer", "players=1 play=bowl view=third", 5);
  const snap = (name) => page.screenshot({ path: path.join(OUT, `field-${name}.png`) });
  const map = (code, wait) =>
    page.evaluate(([code, wait]) => {
      if (code) window.tour.press(code);
      window.tour.wait(wait);
      return [...document.querySelectorAll("#map .fielder")].map((f) => f.outerHTML).join("");
    }, [code, wait]);
  await page.evaluate(() => (document.getElementById("play").click(), window.tour.wait(1)));
  await map("Space", 0.5);
  const fast = await map(null, 0.5);
  await snap("1-fast");
  const going = await map("Digit3", 1);
  await snap("2-going");
  const slower = await map(null, 14);
  await snap("3-slower");
  if (await map(null, 2) !== slower) throw new Error("field: still moving");
  if (fast === going || going === slower) throw new Error("field: no one jogs");
  await done(page, "field");
}]);
// A match quit part way, and the page closed, goes on from its score.
for (const screen of Object.keys(SCREENS))
  jobs.push([`${screen}-resume`, async () => {
    const page = await open(screen, "players=1 play=bowl view=third", 5);
    const snap = (name) => page.screenshot({ path: path.join(OUT, `${screen}-${name}.png`) });
    const click = (sel) => page.evaluate((sel) => (document.querySelector(sel).click(), window.tour.wait(1)), sel);
    const score = () => page.evaluate(() => document.getElementById("vital").textContent);
    const loaded = () => page.waitForFunction(() => (window.tour.step(1 / 60), window.tour.up("menu")), null, { polling: 100, timeout: 60_000 });
    await click("#play");
    await page.evaluate(() => window.tour.on(["over"], 45));
    // On to the next ball, not yet let go.
    await page.evaluate(() => {
      for (let n = 0; n < 2000 && !(window.tour.up("who-bowls") || window.tour.up("choose") && /Run in/.test(document.getElementById("pad-word").textContent)); n += 1) {
        if (window.tour.up("replay-tag")) window.tour.press("Space");
        window.tour.step(0.05);
      }
    });
    const was = await score();
    await click("#pause");
    await click("#quit");
    await snap("31-kept");
    // What to play is there to choose only for a new game, and the old one to go back to.
    const shows = (sel) => page.evaluate((sel) => document.querySelector(sel).offsetParent !== null, sel);
    if (await shows("[data-play]")) throw new Error("resume: choices with a match kept");
    await click("#play");
    await snap("33-new-game");
    if (!(await shows("[data-play]")) || await shows("#go-on")) throw new Error("resume: no choices for a new game");
    await click("#go-back");
    if (!(await shows("#go-on"))) throw new Error("resume: no way back");
    await page.reload();
    await loaded();
    const kept = await page.evaluate(() => window.tour.up("go-on") && document.getElementById("kept").textContent);
    if (!kept) throw new Error("resume: nothing kept");
    await page.evaluate(() => (window.tour.press("Space"), window.tour.wait(1)));
    if ((await score()) !== was) throw new Error(`resume: ${await score()}, not ${was}`);
    await snap("32-resumed");
    // Played out, there is nothing to go back to.
    await page.evaluate(() => (window.tour.on(["over"]), document.getElementById("finish").click(), window.tour.wait(1)));
    if (await page.evaluate(() => window.tour.up("go-on"))) throw new Error("resume: a finished match is kept");
    console.log(`${screen} resume: ${kept}`);
    await done(page, `${screen}-resume`);
  }]);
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
