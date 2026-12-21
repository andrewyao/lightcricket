# Plan: Phone as Bat for Light Cricket

**Date**: 2026-12-20 23:42 UTC
**Scope**: Web client only. Adds a "Phone bat" batting option that pairs a phone by QR code and turns real swings into pull, cut, drive and loft shots. The iPhone and Mac apps are not included.

## Problem
Today Light Cricket is batted by click, the Hit pad, or keys. We want a batting option where the phone becomes the bat:
- When the game starts, it shows a QR code.
- Scanning the code connects the phone to the game.
- The phone's motion sensors turn a real swing into a pull, cut, drive or loft.

The site is static, with no server and no networking, so the phone and the game need a relay between them.

## Approach
- **A Cloudflare relay.** A Worker with a Durable Object gives each QR code one WebSocket room.
- **A thin phone page.** `bat.html` and `bat.js` stream timestamped motion samples to the game.
- **All classifying in Rust.** A new module, `bat.rs`, turns a swing into the shot input the game already uses: `Input::Shot { key: Key::Toward { left, long }, soft }`. Scoring and balance don't change.
- **Reuse what is already there:**
  - `Batting` enum and its hidden menu row: `crates/client/src/session.rs:78`, `crates/client/index.html:261`
  - `push::Swing { key, at }`, timed from the gesture's start: `crates/client/src/push.rs:27`
  - `App::swing` and `App::input_at`: `web.rs:233`, `web.rs:136`
  - `Session::pull` for the on-screen bat lift: `session.rs:351`
  - The miss cutoff `unplayed_by()`: `session.rs:395`

```
Phone (bat.html/bat.js) ──ws──► Cloudflare DO room ──ws──► link.rs ─► bat.rs ─► App::swing
     ◄── clock pings, "hit" haptic, status ───────────────────┘
```

## Steps
1. **Relay (`relay/wrangler.toml`, `relay/src/index.js`)**
   - `GET /pair/<room>?role=game|bat` upgrades to a WebSocket owned by the Durable Object `Room`, which uses the hibernation API.
   - Each room holds at most one socket per role. A newer socket for a role replaces the old one, so a phone can reconnect.
   - Messages are forwarded as they are, capped at 4 KB.
   - The relay sends `{"peer":"joined"|"left"}` presence messages.
   - It stores nothing and closes after 30 minutes idle.
   - Room IDs are 16 random bytes in hex, so they can't be guessed.
   - Add `just relay` (deploy) and `just relay-dev` (local).
2. **Phone page (`crates/client/bat.html` + `bat.js`)**
   - Plain JS, copied into the build by trunk's `copy-file`.
   - The QR code holds `…/cricket/bat.html#<room>`.
   - **Tap to start.** The tap calls `DeviceMotionEvent.requestPermission()`, which iOS needs, and takes a wake lock.
   - **Connect** with `role=bat`, and reconnect with backoff if the link drops.
   - **Calibrate.** "Hold like the bat handle, in your stance, tap Ready" captures the neutral orientation as a quaternion.
   - **Stream** about 60 Hz of `{t, spin[3], q[4]}`, 2 samples per message.
   - **Answer clock pings:** `{ping:t0}` → `{pong:t0, at}`.
   - **Vibrate on `hit`** (Android only), and show status text.
3. **Swing classifier (`crates/client/src/bat.rs`, pure, native-tested)**
   - It follows the layout of `push.rs`: a queue of recent samples plus the state of the swing being made.
   - `Bat::moved(sample) -> Option<push::Swing>`.
   - **Onset.** A swing starts when the angular speed goes above about 6 rad/s. Its `at` is taken back to when the speed first passed about 2 rad/s.
   - **Direction.** The horizontal sweep over the first ~80 ms gives `left`:
     - drive: a small `left`
     - cut: `left` ≤ about −60
     - pull: `left` ≥ about 40, swung hard, with `long`
   - **Loft.** `long` is true when the phone finishes high or the arc is wide.
   - **Soft.** `soft` is true when the peak speed is below `GENTLE`, which plays a defensive push.
   - **Backlift.** `Bat::lift() -> Option<f32>` turns the phone's pitch into 0..1, which feeds `Session::pull`.
4. **Link (`crates/client/src/link.rs`, wasm-only)**
   - It opens the WebSocket, makes the room ID, and renders the QR code as SVG with the `qrcodegen` crate.
   - **Clock sync.** It pings every second and keeps the offset from the lowest-RTT sample of the last 8.
   - It maps phone times into the game `Clock`, accepting samples up to `MOST_LATE` = 0.35 s old.
   - It tracks the link's state: `Unpaired | Waiting | Connected | Calibrated | Lost`.
   - A `?relay=` URL override points it at a local relay for development.
   - Add the web-sys features `WebSocket`, `MessageEvent`, `CloseEvent`, `BinaryType` and `Crypto` in `crates/client/Cargo.toml`.
5. **Session (`session.rs`)**
   - Add `Batting::Phone`.
   - In Phone mode, `unplayed_by()` waits about 0.25 s longer, so a late-arriving, backdated swing still counts.
   - Add `Coach::Swing`, with the tip "Swing the phone".
6. **UI (`web.rs`, `index.html`)**
   - Show the Batting row as "Tap" and "Phone bat". Pull and Push stay hidden, and the row is hidden when `native::present()`.
   - Add a new `#pair` card holding the QR code, the URL and a status line. Play stays disabled until the phone is `Calibrated`.
   - In `animate` (`web.rs:824`), drain samples into `Bat`, call `App::swing`, and feed `lift()` to `session.pull`.
   - Send `hit` / `out` to the phone next to `native::tell` (`web.rs:869`).
   - If the phone is `Lost`, auto-pause and reuse `#paused` with the line "Phone disconnected — reconnecting…".
   - Update `hud()`, the click handler, and `controls`, `keys_hint` and `tip`.
7. **Loft in the sim (`crates/game/src/shot.rs`)**
   - Add `Swing::Lofted(yaw)` for a `long` drive, which adds `OVER_LOFT`.
   - Change `Key::guided` (`shot.rs:69`) so it only sets `long` past `FLAT` to leg. The Hit pad then plays exactly as it does now.
8. **Tests**
   - `bat.rs`: synthetic motion recordings of a pull, cut, drive, loft and soft push each give the expected key, and `at` is the swing's onset. A wobble or a slow turn plays nothing. A left-hander mirrors.
   - `shot.rs`: `a_long_drive_goes_over_the_top`, with the existing guided tests unchanged.
   - `session.rs`: a backdated late shot within the grace still plays.
   - `link`: the clock-offset maths.
   - `just check` passes.
9. **Manual check**
   1. Start `just relay-dev` and `just serve`.
   2. Expose the game over HTTPS with `cloudflared tunnel --url http://localhost:8080`.
   3. Scan the code with an iPhone and with an Android phone.
   4. Check calibration and that the on-screen bat follows the phone's lift.
   5. Swing each of the four shots.
   6. Kill the phone tab and check that the game pauses and recovers.
   7. Run a quick desktop smoke test with Chrome DevTools → Sensors.
10. **Deploy**
    - Run `just relay`, then `scripts/deploy-web.sh`, then check `andrewyao.app/cricket`.

## Risks
- **Latency.** The relay adds roughly 30–100 ms. Backdating swings to their onset, plus the 0.25 s grace, covers that. Very slow networks may still miss swings.
- **Classifier tuning.** The thresholds (6 rad/s, the angles, `LOFT`) are guesses. They need playtesting on real phones, and people hold phones differently, which is why calibration is needed.
- **iOS sensors.** Motion data requires HTTPS and a permission prompt on each page load. It also needs the screen awake, and `wakeLock` is iOS 16.4+.
- **Haptics.** `navigator.vibrate` doesn't exist on iOS Safari, so iPhone players get no hit feedback.
- **Loft change.** It touches the shared sim. The guided Hit-pad change has to keep current Click-mode play exactly the same.

## Dependencies
- A Cloudflare account and wrangler for the relay Worker and its Durable Object. The relay URL is still to be chosen: `*.workers.dev`, or a route on andrewyao.app.
- The `qrcodegen` crate, a new dependency.
- An iPhone and an Android phone for testing, plus `cloudflared` (or similar) for HTTPS during local testing.

## Status (2026-12-21)
Done on branch `phone-bat`: steps 1–8. `just check` passes (fmt, 121 tests, clippy native and wasm, trunk build).

Verified in Chrome against a local stand-in that runs the real relay `Room` class: the QR link, relay join, clock sync, Aim, and "Phone ready" unlocking Play.

Still to do:
- Deploy the relay with `just relay`. This machine's npm login (Artifactory) failed, so it needs wrangler from Homebrew (`brew install cloudflare-wrangler`) or a working npm login. The `andrewyao.app/cricket/pair/*` route needs that zone on the Cloudflare account. Otherwise drop `routes` and pass `?relay=wss://…/pair/`.
- Swing a ball in play. Automated Chrome on this Mac closes the game page a few seconds into play, on `main` too, so a swing during play, and the auto-pause when the phone is lost, are untested.
- Real phones, iOS and Android, over HTTPS (for example a `cloudflared` tunnel). Tune the thresholds at the top of `crates/client/src/phone.rs`: STIR, QUICK, GENTLE, HARD, RISE, FLAT, DECIDE.
