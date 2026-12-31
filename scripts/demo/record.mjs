// Records a short silent clip of the game being played, for the museum's
// showcase/demo.mp4 and for posts. Drives the real web build in Chrome: a bot
// plays on Easy, pressing Space as the timing marker reaches the band, on
// time or a set few milliseconds off so the shots vary, while Chrome's screencast captures each
// frame. ffmpeg turns the frames into an H.264 mp4.
//
//   just serve                  # in another terminal
//   just demo [out.mp4] [seconds]
//
// Needs Google Chrome and ffmpeg. Opens a Chrome window while it records.

import { chromium } from "playwright-core";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const OUT = path.resolve(process.argv[2] ?? "target/demo.mp4");
const SECONDS = Number(process.argv[3] ?? 40);
const URL = process.env.CRICKET_URL ?? "http://127.0.0.1:8080/";
const SIZE = { width: 1280, height: 800 };
const FPS = 30;

const frames = fs.mkdtempSync(path.join(os.tmpdir(), "cricket-demo-"));
const browser = await chromium.launch({ channel: "chrome", headless: false, args: ["--hide-scrollbars"] });
try {
  const page = await browser.newPage({ viewport: SIZE });
  await page.goto(URL);
  await page.addStyleTag({ content: "#perf { display: none !important; } * { cursor: none !important; }" });
  await page.waitForSelector("#menu:not(.hidden)", { timeout: 60_000 });
  await page.selectOption("#nation", "india");
  await page.click('[data-difficulty="easy"]');
  await page.click('[data-overs="2"]');

  const cdp = await page.context().newCDPSession(page);
  const shots = [];
  cdp.on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
    const file = path.join(frames, `${String(shots.length).padStart(5, "0")}.jpg`);
    fs.writeFileSync(file, Buffer.from(data, "base64"));
    shots.push({ file, t: metadata.timestamp });
    cdp.send("Page.screencastFrameAck", { sessionId }).catch(() => {});
  });
  await cdp.send("Page.startScreencast", { format: "jpeg", quality: 92, ...{ maxWidth: SIZE.width, maxHeight: SIZE.height } });

  await page.waitForTimeout(2500); // the menu, briefly
  await page.click("#play");
  await page.evaluate(bot);
  await page.waitForTimeout(SECONDS * 1000 - 2500);
  await cdp.send("Page.stopScreencast");

  encode(shots);
  console.log(`==> ${OUT} (${shots.length} frames captured)`);
} finally {
  await browser.close();
  fs.rmSync(frames, { recursive: true, force: true });
}

// Runs in the page. The marker falls at CENTRE / LEAD_IN of the meter a
// second (0.75 / 0.8), reaching 75% at the ideal moment.
function bot() {
  const PER_SECOND = 75 / 0.8;
  const mark = document.getElementById("meter-mark");
  const meter = document.getElementById("meter");
  // How far off each ball is played, in milliseconds (- early, + late).
  const OFF_MS = [0, -60, 5, 45, -110, 0, 80, -25, 150, 0, -40, 10];
  let ball = 0;
  let armed = true;
  const target = () => 75 + (OFF_MS[ball % OFF_MS.length] / 1000) * PER_SECOND;
  const press = () =>
    window.dispatchEvent(new KeyboardEvent("keydown", { code: "Space", key: " ", bubbles: true }));
  const cards = ["openers", "next-batter"].map((id) => document.getElementById(id));
  const look = () => {
    if (cards.some((c) => !c.classList.contains("hidden"))) press();
    const shown = !meter.classList.contains("hidden");
    const at = parseFloat(mark.style.top);
    // A new ball starts the marker near the top.
    if (shown && at < 20) armed = true;
    if (shown && armed && at > 40 && at < target()) {
      const wait = ((target() - at) / PER_SECOND) * 1000;
      if (wait < 60) {
        armed = false;
        ball += 1;
        setTimeout(press, wait);
      }
    }
    requestAnimationFrame(look);
  };
  requestAnimationFrame(look);
}

// Frames at the times Chrome drew them, resampled to a steady FPS.
function encode(shots) {
  if (shots.length < 2) throw new Error("no frames captured");
  const list = shots
    .map((s, i) => {
      const next = shots[i + 1]?.t ?? s.t + 1 / FPS;
      return `file '${s.file}'\nduration ${(next - s.t).toFixed(4)}`;
    })
    .join("\n");
  const concat = path.join(frames, "frames.txt");
  fs.writeFileSync(concat, `${list}\nfile '${shots.at(-1).file}'\n`);
  fs.mkdirSync(path.dirname(OUT), { recursive: true });
  execFileSync("ffmpeg", [
    "-loglevel", "error", "-y",
    "-f", "concat", "-safe", "0", "-i", concat,
    "-vf", `fps=${FPS},format=yuv420p`,
    "-c:v", "libx264", "-preset", "slow", "-crf", "24",
    "-movflags", "+faststart", "-an",
    OUT,
  ]);
}
