// Serves the game to this Mac and the bat's page to a phone on the same
// Wi-Fi, and pairs the two. A phone shares its motion only with a secure
// page, so it gets https, with a certificate made here that it will warn
// about once.
//
//   node scripts/phone/serve.mjs <folder of the built client>

import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer as http } from "node:http";
import { createServer as https } from "node:https";
import { networkInterfaces } from "node:os";
import { extname, join, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(process.argv[2] ?? "target/phone/web");
const KEYS = fileURLToPath(new URL("../../target/phone/", import.meta.url));
const [LOCAL, SECURE] = [8138, 8443];
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".wasm": "application/wasm", ".svg": "image/svg+xml", ".css": "text/css", ".json": "application/json", ".png": "image/png", ".jpg": "image/jpeg" };

const address = Object.entries(networkInterfaces())
  .filter(([name]) => /^(en|eth|wl)/.test(name))
  .flatMap(([, all]) => all)
  .find((a) => a.family === "IPv4" && !a.internal && !a.address.startsWith("169.254."))?.address;
if (!address) {
  console.error("This Mac isn't on a network a phone could join.");
  process.exit(1);
}

const [key, cert] = ["key", "cert"].map((n) => join(KEYS, `${address}-${n}.pem`));
if (!existsSync(cert)) {
  mkdirSync(KEYS, { recursive: true });
  execFileSync("openssl", ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "90", "-keyout", key, "-out", cert, "-subj", "/CN=Light Cricket on this Mac", "-addext", `subjectAltName=IP:${address}`, "-addext", "extendedKeyUsage=serverAuth"], { stdio: "ignore" });
}

/// Offers and answers, by code and part, for ten minutes.
const left = new Map();
const KEPT = 10 * 60_000;

async function pair(req, res, name) {
  for (const [k, v] of left) if (Date.now() - v.at > KEPT) left.delete(k);
  if (req.method === "GET") {
    const found = left.get(name);
    return found ? send(res, 200, found.text, "application/json") : send(res, 404);
  }
  if (req.method !== "PUT") return send(res, 405);
  let text = "";
  for await (const piece of req) {
    text += piece;
    if (text.length > 20_000) return send(res, 413);
  }
  if (left.size > 200) return send(res, 503);
  left.set(name, { text, at: Date.now() });
  send(res, 204);
}

function send(res, status, body, type = "text/plain") {
  res.writeHead(status, { "content-type": type, "cache-control": "no-store" });
  res.end(body);
}

async function handle(req, res) {
  const path = decodeURIComponent(new URL(req.url, "http://x").pathname);
  if (path === "/pair/host/") return send(res, 200, JSON.stringify({ origin: `https://${address}:${SECURE}` }), "application/json");
  const pairing = path.match(/^\/pair\/([0-9a-f]{24}\/(?:offer|answer))$/);
  if (pairing) return pair(req, res, pairing[1]);
  if (req.method !== "GET") return send(res, 405);
  const file = resolve(join(ROOT, path.endsWith("/") ? `${path}index.html` : path));
  if (!file.startsWith(ROOT + sep)) return send(res, 404);
  const body = await readFile(file).catch(() => null);
  return body ? send(res, 200, body, TYPES[extname(file)] ?? "application/octet-stream") : send(res, 404);
}

const serve = (req, res) => handle(req, res).catch(() => send(res, 400));
http(serve).listen(LOCAL, "127.0.0.1", () => console.log(`Play at http://127.0.0.1:${LOCAL}`));
https({ key: readFileSync(key), cert: readFileSync(cert) }, serve).listen(SECURE, address, () =>
  console.log(`Phones pair at https://${address}:${SECURE}`),
);
