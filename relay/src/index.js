// The pairing relay between a game and the phone batting in it. Each QR
// code names one room; the game joins as `game`, the phone as `bat`, and
// whatever one says reaches the other. Nothing is kept.
//
//   GET …/pair/<room>?role=game|bat   (a WebSocket upgrade)
//
// It answers under any path ending so, so it can sit beside the game at
// andrewyao.app/cricket/pair/ as well as on its own workers.dev name.

const ROLES = ["game", "bat"];
// Room names are 32 hex digits: 16 random bytes the game made up.
const PAIR = /\/pair\/([0-9a-f]{32})$/;
// The most one message may carry, in bytes.
const LARGEST = 4096;
// A room with nothing said for this long is closed, in milliseconds.
const IDLE = 30 * 60 * 1000;
// How often talk puts that off, in milliseconds: each time is billed as a
// row written, and a phone says thirty things a second.
const PUT_OFF_EVERY = 60 * 1000;

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const room = PAIR.exec(url.pathname)?.[1];
    if (!room) {
      return new Response("Not found", { status: 404 });
    }
    if (!ROLES.includes(url.searchParams.get("role"))) {
      return new Response("Say role=game or role=bat", { status: 400 });
    }
    if (request.headers.get("Upgrade") !== "websocket") {
      return new Response("Expected a WebSocket", { status: 426 });
    }
    const stub = env.ROOMS.get(env.ROOMS.idFromName(room));
    return stub.fetch(request);
  },
};

export class Room {
  constructor(state) {
    this.state = state;
    // When closing was last put off. Forgotten if the room is unloaded,
    // which only means putting it off again.
    this.putOffAt = -Infinity;
  }

  async fetch(request) {
    const role = new URL(request.url).searchParams.get("role");
    // A new socket for a role takes over from the old: a phone that lost
    // its connection comes back.
    for (const old of this.state.getWebSockets(role)) {
      old.close(4000, "replaced");
    }
    const [client, server] = Object.values(new WebSocketPair());
    this.state.acceptWebSocket(server, [role]);
    this.tell(other(role), { peer: "joined" });
    if (this.open(other(role)).length > 0) {
      server.send(JSON.stringify({ peer: "joined" }));
    }
    await this.putOff();
    return new Response(null, { status: 101, webSocket: client });
  }

  async webSocketMessage(ws, message) {
    const size = typeof message === "string" ? message.length : message.byteLength;
    if (size > LARGEST) {
      return;
    }
    const [role] = this.state.getTags(ws);
    for (const to of this.open(other(role))) {
      to.send(message);
    }
    await this.putOff();
  }

  async webSocketClose(ws, code) {
    this.left(ws);
    // Answered, or the other end waits. 1005 and 1006 can't be sent.
    ws.close(code === 1005 || code === 1006 ? 1000 : code);
  }

  async webSocketError(ws) {
    this.left(ws);
  }

  left(ws) {
    const [role] = this.state.getTags(ws);
    // A socket replaced by a newer one has not left.
    if (!this.open(role).some((s) => s !== ws)) {
      this.tell(other(role), { peer: "left" });
    }
  }

  async putOff() {
    const now = Date.now();
    if (now - this.putOffAt < PUT_OFF_EVERY) {
      return;
    }
    this.putOffAt = now;
    await this.state.storage.setAlarm(now + IDLE);
  }

  async alarm() {
    for (const ws of this.state.getWebSockets()) {
      ws.close(4001, "idle");
    }
  }

  // The sockets that can be sent to: one replaced stays listed until its
  // phone answers the close, and a phone off its network never does.
  open(role) {
    return this.state
      .getWebSockets(role)
      .filter((ws) => ws.readyState === WebSocket.OPEN);
  }

  tell(role, message) {
    for (const ws of this.open(role)) {
      ws.send(JSON.stringify(message));
    }
  }
}

function other(role) {
  return role === "game" ? "bat" : "game";
}
