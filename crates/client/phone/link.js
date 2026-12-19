// The game's end of the phone bat: the card that pairs with a phone and
// shows the bat it is holding.

import { face } from "./motion.js";
import { newCode, offer, phonePage } from "./wire.js";

const $ = (id) => document.getElementById(id);
const card = $("phone");
let trying = null;
let channel = null;
let trips = [];

const part = (name) => {
  card.dataset.part = name;
};

function drawCode(text) {
  const code = globalThis.qrcode(0, "M");
  code.addData(text);
  code.make();
  $("phone-code").innerHTML = code.createSvgTag({ cellSize: 4, margin: 16, scalable: true });
  $("phone-link").textContent = text;
}

/// The bat as the phone has it. The page's y runs down, the game's up.
function draw(bat) {
  const m = bat.map((v, i) => (i % 2 ? -v : v).toFixed(4));
  $("phone-bat").style.transform =
    `matrix3d(${m[0]},${m[3]},${m[6]},0,${m[1]},${m[4]},${m[7]},0,${m[2]},${m[5]},${m[8]},0,0,0,0,1)`;
  const { right, up } = face(bat);
  $("phone-way").style.transform = `rotate(${right}deg)`;
  const [round, high] = [Math.round(right), Math.round(up)];
  $("phone-face").textContent =
    `${Math.abs(round)}° ${round < 0 ? "left" : "right"}, ${Math.abs(high)}° ${high < 0 ? "down" : "up"}`;
}

function heard(e) {
  const message = JSON.parse(e.data);
  if ("pong" in message) {
    trips = [...trips.slice(-8), performance.now() - message.pong];
    const middle = [...trips].sort((a, b) => a - b)[trips.length >> 1];
    $("phone-delay").textContent = `${Math.max(1, Math.round(middle / 2))} ms`;
    return;
  }
  if (!message.bat) return part("guard");
  if (card.dataset.part !== "bat") part("bat");
  draw(message.bat);
}

async function pair() {
  trying?.abort();
  const mine = (trying = new AbortController());
  const over = () => mine.signal.aborted;
  part("code");
  $("phone-code").textContent = "";
  $("phone-link").textContent = "";
  trips = [];
  try {
    const code = newCode();
    const [link, page] = await Promise.all([offer(code, mine.signal), phonePage(code)]);
    if (over()) return;
    drawCode(page);
    const lost = () => over() || pair();
    link.pc.addEventListener("connectionstatechange", () => {
      if (["failed", "disconnected"].includes(link.pc.connectionState)) lost();
    });
    link.channel.addEventListener("close", lost);
    link.channel.addEventListener("message", (e) => over() || heard(e));
    link.channel.addEventListener("open", () => {
      channel = link.channel;
      part("guard");
      const ping = setInterval(() => {
        if (over() || link.channel.readyState !== "open") return clearInterval(ping);
        link.channel.send(JSON.stringify({ ping: performance.now() }));
      }, 400);
    });
    await link.answered;
  } catch (e) {
    if (over()) return;
    console.error(e);
    part("none");
  }
}

function open() {
  // Its button keeps the focus, and Space would press it again.
  $("phone-open").blur();
  if (!card.classList.contains("hidden")) return;
  card.classList.remove("hidden");
  pair();
}

function close() {
  trying?.abort();
  trying = channel = null;
  card.classList.add("hidden");
}

$("phone-open").addEventListener("click", open);
$("phone-close").addEventListener("click", close);
$("phone-again").addEventListener("click", () => channel?.send(JSON.stringify({ reset: true })));
// The menu's keys wait while the card is up.
addEventListener(
  "keydown",
  (e) => {
    if (card.classList.contains("hidden")) return;
    e.stopImmediatePropagation();
    if (e.code === "Escape") close();
  },
  true,
);
