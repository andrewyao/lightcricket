// The phone's page: asks for the motion sensors, pairs with the game, and
// sends it the bat.

import { attitude, Bat } from "./motion.js";
import { answer } from "./wire.js";

const $ = (id) => document.getElementById(id);
const bat = new Bat();
let rate = 0;
let channel = null;
let audio = null;
let seen = false;
/// How long the game has to pick up, in milliseconds.
const PATIENCE = 12_000;

function say(title, text, ready = false) {
  $("title").textContent = title;
  $("say").textContent = text;
  document.body.classList.toggle("ready", ready);
}

const takeGuard = () =>
  say("Take guard", "Hold the bottom end, with the top end down and the screen facing the Mac. Keep still for the beep.");

function beep() {
  const [tone, level] = [audio.createOscillator(), audio.createGain()];
  tone.frequency.value = 880;
  level.gain.setValueAtTime(0.4, audio.currentTime);
  level.gain.exponentialRampToValueAtTime(0.001, audio.currentTime + 0.25);
  tone.connect(level).connect(audio.destination);
  tone.start();
  tone.stop(audio.currentTime + 0.25);
}

function send(message) {
  if (channel?.readyState === "open") channel.send(JSON.stringify(message));
}

function turned(e) {
  if (e.alpha === null) return;
  if (!seen) {
    seen = true;
    if (channel) takeGuard();
  }
  if (channel?.readyState !== "open") return;
  const now = performance.now();
  const { guard, bat: at } = bat.moved(attitude(e.alpha, e.beta, e.gamma), rate, now);
  if (guard) {
    beep();
    say("Ready", "Swing away. Stand still at guard to set it again.", true);
  }
  send({ bat: at, guard, rate });
}

function heard(e) {
  const message = JSON.parse(e.data);
  if ("ping" in message) send({ pong: message.ping });
  if (message.reset) {
    bat.reset();
    takeGuard();
  }
}

const lost = () => {
  channel = null;
  say("Connection lost", "Scan the new code on the Mac.");
};

async function start() {
  $("start").hidden = true;
  // All from the one tap, which is what lets a page ask for them.
  audio = new AudioContext();
  audio.resume();
  for (const kind of [window.DeviceOrientationEvent, window.DeviceMotionEvent]) {
    if (kind?.requestPermission && (await kind.requestPermission()) !== "granted") {
      return say("No motion", "The game needs the motion sensors. Close this tab, scan again, and tap Allow.");
    }
  }
  addEventListener("devicemotion", (e) => {
    const r = e.rotationRate;
    if (r) rate = Math.hypot(r.alpha ?? 0, r.beta ?? 0, r.gamma ?? 0);
  });
  addEventListener("deviceorientation", turned);
  navigator.wakeLock?.request("screen").catch(() => {});

  say("Connecting", "Keep the phone and the Mac on the same Wi-Fi.");
  const link = await answer(location.hash.slice(1));
  const stale = () => say("This code has run out", "Scan the new one on the Mac.");
  if (!link) return stale();
  link.pc.addEventListener("connectionstatechange", () => {
    if (["failed", "closed", "disconnected"].includes(link.pc.connectionState)) lost();
  });
  const patience = new Promise((done) => setTimeout(done, PATIENCE));
  const opened = await Promise.race([link.channel, patience]);
  if (!opened) {
    link.pc.close();
    return stale();
  }
  channel = opened;
  channel.addEventListener("message", heard);
  channel.addEventListener("close", lost);
  takeGuard();
  setTimeout(() => seen || say("No motion sensors", "This device or browser doesn't share its motion."), 1500);
}

$("start").addEventListener("click", () =>
  start().catch((e) => say("That didn't work", `${e.message}. Scan the code again.`)),
);
// A hand on the screen is holding a bat, not pressing anything.
document.addEventListener("touchmove", (e) => e.preventDefault(), { passive: false });
document.addEventListener("contextmenu", (e) => e.preventDefault());
