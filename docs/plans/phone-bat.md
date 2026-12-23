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
Steps 1–8 are done, on branch `phone-bat-2`. Every `just check` gate passes.

Checked by a script, not kept in the repo, with the real relay (`wrangler dev`) and two headless Chromes, the phone's page fed made-up `deviceorientation` events:
- Pairing, Aim, and Play unlocking.
- Swings of all four shapes hit the ball in play, and the phone is told to buzz. Which stroke each shape asks for is checked only by the tests in `phone.rs`.
- A phone that comes back on another network, its old socket never closed, is heard and hears.
- Play pauses when the phone's page goes quiet or is closed, and resumes when it is back. A page opened again must aim again, and can while the game is paused.

The game page lasts through play in headless Chrome driven by Playwright with `--use-angle=metal --enable-unsafe-webgpu --ignore-gpu-blocklist`.

Decided along the way:
- A phone is quiet when it leaves three pings unanswered, about 3 s, not when its readings stop: Chrome on Android is believed to send none while the phone is still (not checked). The page answers no pings while hidden.
- An upright rise is the bat being lifted, never a stroke. So a scoop straight up from a low bat plays nothing: a loft must come down first.

Added after the first deploy (2026-12-21):
- How the phone is swung counts, by level (`Tolerance::manner`): nothing on Easy, half on Medium, in full on Hard. `shot::Manner` holds the bat's speed, the turn of its face (a wrist roll past 20 degrees), and how flat it was swung against the ball's height. A click or a key plays as before.
- A flick of the wrist is full power. Swinging harder never helps and costs control, and the phone says "Gently!": nobody should swing a phone hard enough to drop it. Keep it so when tuning.
- A game batted with a phone starts with 20 seconds of practice (`Phase::Practice`): the batter fills the screen, seen from 3 m behind the stumps and 3 m up, plays what the phone swings, and the swing is named. Space or a click starts the game sooner.
- A swing is told of twice: as soon as it has turned enough and is plainly a drive, pull or cut, or as it looks after 0.09 s, when the bat starts down, and again once it is through, which settles its way, loft and power. It can change the shot until the ball has hardly left the bat. The bat starts down `PHONE_SWING`, plus what the phone's word takes to come, after the swing does, and the slider runs that much ahead. A swing told of once the ball has gone by misses it.
- Once paired over the relay, the game offers the phone a WebRTC data channel, with no other server asked, so it opens only on a network they share. Readings and pings go that way while it lasts; everything else, and readings when it doesn't open, go by the relay.
- The first game batted with a phone begins with five balls to tap the phone to, as each leaves the hand (`Phase::Calibrate`). The average, less the earliest and latest, is the player's lag: their screen's, and their own. A swing is judged that much sooner, up to `CREDIT_MOST`, past which it would be told of when the ball had gone; the slider runs ahead by the rest. It is saved, and the menu can ask for it again. The phone times the taps, so the network is no part of it.
- The bat sets off when a swing is told of (`Session::told`), and still meets the ball when the press is judged to.
- "Record my swings", on the menu once a phone is ready, asks for 20 strokes and some fidgeting and saves every reading (`record.rs`). `cargo run -p client --example flicks -- FILE` plays it back, to tune the thresholds to.
- Every way of batting can be watched in first person or in third (`Person`), from behind the stumps, chosen on the menu or while paused. In third person the camera turns after the ball once it is hit.

Still to do:
- Real phones, iOS and Android, over HTTPS. An HTTPS page can't open a `ws://` relay, so the relay needs its own `wss://` address, passed as `?relay=`. Tune the thresholds at the top of `crates/client/src/phone.rs`: STIR, QUICK, GENTLE, HARD, POWER, TOO_HARD, ROLLS, RISE, FLAT, DECIDE. The tests' backlifts are smooth, unlike a hand's. Look at RISE first: a bat swung down past the feet always comes up a little in front, which may loft too many drives.
- Look at a ball left that bowls the batter: `PHONE_GRACE` may break the stumps visibly late.
