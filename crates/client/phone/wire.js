// Pairing, for both ends: the game leaves an offer under a code, the phone
// answers it, and from then on they talk straight to each other. Only the
// pairing goes through the server.

const at = (code, part) => new URL(`../pair/${code}/${part}`, import.meta.url);

export const newCode = () =>
  Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, "0")).join("");

/// Waits until `pc` knows every way it can be reached, or long enough.
function gathered(pc) {
  if (pc.iceGatheringState === "complete") return Promise.resolve();
  return new Promise((done) => {
    const wait = setTimeout(done, 3000);
    pc.addEventListener("icegatheringstatechange", () => {
      if (pc.iceGatheringState !== "complete") return;
      clearTimeout(wait);
      done();
    });
  });
}

async function put(code, part, description) {
  const res = await fetch(at(code, part), { method: "PUT", body: JSON.stringify(description) });
  if (!res.ok) throw new Error(`pairing said ${res.status}`);
}

async function get(code, part) {
  const res = await fetch(at(code, part), { cache: "no-store" });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`pairing said ${res.status}`);
  return res.json();
}

/// The address to open on the phone: the server's own name for itself if
/// it has one, for the game may be at 127.0.0.1.
export async function phonePage(code) {
  const page = new URL("bat.html", import.meta.url);
  const host = await fetch(at("host", "")).then((r) => (r.ok ? r.json() : null), () => null);
  if (host?.origin) return `${host.origin}${page.pathname}#${code}`;
  return `${page.href}#${code}`;
}

/// The game's end: offers under `code`, then waits for the phone.
export async function offer(code, signal) {
  const pc = new RTCPeerConnection();
  signal.addEventListener("abort", () => pc.close());
  // Only the latest angle matters: never wait for a lost one.
  const channel = pc.createDataChannel("bat", { ordered: false, maxRetransmits: 0 });
  await pc.setLocalDescription(await pc.createOffer());
  await gathered(pc);
  await put(code, "offer", pc.localDescription);
  const answered = async () => {
    while (!signal.aborted) {
      const answer = await get(code, "answer");
      if (answer) return pc.setRemoteDescription(answer);
      await new Promise((next) => setTimeout(next, 600));
    }
  };
  return { pc, channel, answered: answered() };
}

/// The phone's end.
export async function answer(code) {
  const offered = await get(code, "offer");
  if (!offered) return null;
  const pc = new RTCPeerConnection();
  const channel = new Promise((open) => {
    pc.addEventListener("datachannel", (e) => open(e.channel));
  });
  await pc.setRemoteDescription(offered);
  await pc.setLocalDescription(await pc.createAnswer());
  await gathered(pc);
  await put(code, "answer", pc.localDescription);
  return { pc, channel };
}
