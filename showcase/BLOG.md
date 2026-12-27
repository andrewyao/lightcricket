# The bat can't hit a ball that has gone

You are standing in front of a laptop with a phone in your hand, held like the handle of a bat. On the screen a bowler runs in and lets go. In about half a second the ball will be past you. You flick your wrist, and the batter on the screen swings.

That is Light Cricket, a batting game for the browser, the iPhone and the Mac. In the browser, a phone can be the bat. This post is about the half second in the middle, and about how a swing that arrives late can still hit the ball.

![The interactive explainer: a cricket pitch from the side, with the ball's path and the moment you press](explainer.png)

There is an interactive version in [explainer.html](explainer.html). GitHub shows that file as source, so download it and open it in a browser. It runs the game's own rules, and you can face a ball there.

## A press is all you get

In cricket a bowler sends a hard ball down a 20 metre strip, called the pitch, at three wooden stumps. The batter stands in front of them. Miss a straight ball and you are out.

The player decides two things: when to swing, and roughly which way. The game does the rest. It knows [nine strokes](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/game/src/shot.rs#L254 "pub const ALL: [Stroke; 9]"), from a drive back past the bowler to a hook at head height. Each one says where the bat meets the ball, what line the bat sweeps there, and how long before contact you should press.

When you press, the game takes the strokes that go your way and keeps those the ball passes near. Then it [plays the one whose moment is closest](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/game/src/shot.rs#L579 "pub fn choose(flight") to your press. So the same ball becomes a different stroke if you are early or late.

Each level forgives some error. On Medium it is 0.2 to 0.3 seconds early, depending on the stroke. Late is forgiven less, whatever the level, and the reason is one line:

```rust
/// How late a press `window` forgives for `stroke` to `flight`: never so
/// late that the bat could not come down before the ball is too deep.
pub fn late_window(flight: &Flight, stance: &Stance, stroke: Stroke, window: f32) -> f32 {
    let deeper = reachable(flight, stance, stroke).map_or(0.0, |(cross, deepest)| deepest - cross);
    window.min(lead(stroke) - QUICKEST + deeper)
}
```

A bat needs [0.05 seconds](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/game/src/shot.rs#L521 "pub const QUICKEST: f32") to come down. Against a fast bowler that leaves about a tenth of a second for being late, on every level. No setting changes it, because the ball has gone.

## A phone is always late

A click arrives as it happens. A flick of a phone doesn't, for two reasons.

The first is that a flick takes time to become one. The phone's page sends [three angles about sixty times a second](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/bat.html#L142 "batch.push([e.timeStamp / 1000") and decides nothing. The game watches them, and it has to see the phone turn at least [half a radian](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/phone.rs#L58 "const LEAST: f32"), about 29 degrees, before it can say which way the swing is going.

The second is the network. The two pair through a QR code and a small relay on Cloudflare. On a shared network they then open a direct channel. When they can't, every reading goes [by way of the relay](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/link.rs#L4 "//! straight to each other, over the network they share").

Together these can use up the tenth of a second before anything else has gone wrong. The code has two answers.

The first is to time the swing from when it began. When the game recognises a flick, it [looks back through the readings](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/phone.rs#L288 "// Back to where it began to stir") to the moment the phone started to move. The phone stamps each reading with its own clock, and pings [keep the two clocks compared](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/phone.rs#L417 "pub fn pong(&mut self, sent").

The second is a head start. The player swings when a marker on a slider reaches a line. With a phone, that marker [runs ahead of the ball](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/session.rs#L882 "Batting::Phone => PHONE_SWING + self.word,") by 0.09 seconds plus the network delay the game has measured. The player swings early without knowing it, and the game adds the same amount back:

```rust
let mut shot = Shot {
    key,
    soft,
    how,
    pressed: t + self.ahead() - self.credit(),
};
let tolerance = self.difficulty.tolerance();
let met = shot::meets_at(&self.delivery.flight, &self.stance, shot, tolerance);
if met.is_none_or(|at| at < told) {
    shot.pressed = shot.pressed.max(told);
}
```

Here `t` is when the flick began, and `told` is when the game heard of it. `credit` allows for a player who acts late on what they see, which the game measures by asking them to tap along to a few balls. The last three lines [prevent an impossible hit](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/session.rs#L518 "// The bat can't meet a ball that had gone by when the swing"). If the ball had already gone by when the swing was heard of, the press moves later, and it usually misses.

## Which one saves the stroke

You might expect the timestamp to be the important half. If you know when the swing really began, the delay shouldn't matter.

I took each one away and measured. In the explainer, 150 simulated players start a flick exactly as the slider reaches its line, on Medium, with a steady network delay of 100 milliseconds one way.

| Design | Missed | Spread of timing |
| --- | --- | --- |
| The game, with both | 4 of 150 | 19 ms |
| Timestamp, no head start | 148 of 150 | 57 ms |
| Head start, timed from the report | 4 of 150 | 54 ms |
| Neither | 150 of 150 | 57 ms |

The head start saves the stroke. Without it the game knows exactly when each swing began, and it hears about them after the ball has gone.

The timestamp does a different job. Without it no more swings miss, but their timing smears over 54 milliseconds in place of 19, because some flicks take longer to recognise than others. Timing sets how much power the bat finds, and the certain six on Medium needs a press [within 8 milliseconds](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/game/src/difficulty.rs#L65 "perfect: 0.008,").

The history agrees about the head start. It was once a fixed amount. The [commit that made it grow](https://github.com/andrewyao/lightcricket/commit/d882c95) with the measured delay says that over the internet "every swing came too late to hit".

It has a limit. The part that follows the network [stops at 0.2 seconds](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/session.rs#L131 "const MOST_WAIT: f32"). At a delay of 300 milliseconds the game itself misses 13 of the 150. Add an uneven delay on top, averaging 40 milliseconds, and it misses 63.

## Telling it twice

There is a tension left. To hit the ball the game must act early, and to know how hard and how high the swing went it must wait for the end.

So a swing is told of twice. The first report comes as soon as the direction is plain, and the ball is played at once. The second comes when the flick ends, and the game [plays the ball again](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/client/src/session.rs#L539 "/// Plays the phone's swing again as it turned out") from the same press with the full direction and power. The new version replaces the old one only if the ball has hardly left the bat and the new version still hits.

That works because the rules are [deterministic, with no clock of their own](https://github.com/andrewyao/lightcricket/blob/cdd4f43895f1473abbe7c9e6474b0f6b3310b395/crates/game/src/lib.rs#L1 "//! The game's rules and physics"). Chance comes from a seeded generator, so the game can go back to the innings as it stood before the ball and play it again.

The same property let me check the explainer. I ran the Rust rules, the phone reader and the session on fixed inputs, 36,720 played balls among them, and compared the JavaScript port with the results. Every stroke, contact and outcome matched. The largest difference in the ball's speed off the bat was 0.00012 metres a second.

## My learnings

- **Knowing when something happened doesn't help if you hear of it too late.** A timestamp corrects the record. Only a head start leaves time to act.
- **Hide the delay in what the player watches.** The slider runs ahead by one amount that covers both the time a flick takes to recognise and the network.
- **Take one decision away at a time.** With both in place, nothing shows which one is saving the strokes.
- **Late and early are different errors.** A level can forgive as much of an early press as it likes. A late one is limited by where the ball is.
- **Act on the first report and correct on the second.** It needs rules that can be played again from the same state.
- **Measure past the ceiling.** The head start stops growing at 0.2 seconds of delay, and by 0.3 the game misses swings that were on time.
