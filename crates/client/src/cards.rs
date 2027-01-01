//! The words and tables the page lays over the ground: the figures that matter
//! most, who is batting, the scorecard, the cards between balls, and how to
//! play. All of it is HTML.

use game::batter::{Batter, Guard};
use game::delivery::ATTACK;
use game::difficulty::Difficulty;
use game::innings::{BALLS_PER_OVER, Innings, Status};
use game::scorecard::{self, Batted, Fell};
use game::stance::Hand;
use game::umpire::Dismissal;

use crate::board;
use crate::cup::{Cup, NAMES, ROUNDS, SIDES};
use crate::fixture::{Team, Who, Won};
use crate::nation::Nation;
use crate::session::{Batting, Phase, Session};
use crate::spell::{ABOUT, BOWLERS, SHOWN, Stage, does, spot_words};

/// The batter at `place` in the order goes by a letter: A, B and so on.
pub fn letter(place: usize) -> char {
    char::from(b'A' + place as u8)
}

/// Whether there is an innings under way for the page to show.
fn on(s: &Session) -> bool {
    matches!(
        s.phase,
        Phase::Openers { .. } | Phase::Ball | Phase::Replay { .. } | Phase::NextBatter { .. }
    )
}

/// The figures that matter most, at the top of the screen all the while: what
/// is needed and the balls left to get it, or while a total is set the score.
pub fn vital(s: &Session, now: f64) -> String {
    if !on(s) {
        return String::new();
    }
    let i = s.scoreboard(now);
    let score = format!("{}/{}", i.runs, i.wickets);
    let need = board::need(i);
    let Some(target) = i.target else {
        let of = match s.innings_to_play() {
            2 => "Setting the target".to_owned(),
            n => format!("Innings {} of {n}", s.done.len() + 1),
        };
        return format!("<b>{score} · {need}</b><small>{of}</small>");
    };
    // The one who bowls is told of the other side.
    let need = match (i.needed(), s.bowling()) {
        (Some(0), _) => format!("{} win", s.sides.batting.name()),
        (_, true) => need.replacen("Need", &format!("{} need", s.sides.batting.code()), 1),
        _ => need,
    };
    format!("<b>{need}</b><small>Target {target} · {score}</small>")
}

/// Who faces, what they have made, and which way round they bat.
pub fn facing(s: &Session, now: f64) -> String {
    if !matches!(s.phase, Phase::Ball | Phase::Replay { .. }) {
        return String::new();
    }
    let [(place, guard), _] = s.in_now();
    let card = s.scoreboard(now).batting_card();
    let made = card.get(place).map_or_else(String::new, Batted::score);
    format!(
        "<b>{} {made}</b><small>{}</small>",
        letter(place),
        guard.hand.name()
    )
}

/// `words` with a capital to start.
fn capital(words: &str) -> String {
    let mut c = words.chars();
    c.next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(c).collect())
}

/// How a batter was out, as a scorecard has it.
fn how_out(fell: &Fell) -> String {
    let by = fell.by.name;
    match (fell.how, fell.catcher) {
        (Dismissal::Bowled, _) => format!("b {by}"),
        (Dismissal::Lbw, _) => format!("lbw b {by}"),
        (Dismissal::RunOut { .. }, _) => "run out".to_owned(),
        (Dismissal::Caught { .. }, Some("bowler")) => format!("c &amp; b {by}"),
        (Dismissal::Caught { .. }, Some(at)) => format!("c {} b {by}", capital(at)),
        (Dismissal::Caught { .. }, None) => format!("caught b {by}"),
    }
}

/// The batting and bowling of `i`, `batting` against `fielding`.
pub fn scorecard(i: &Innings, batting: Nation, fielding: Nation) -> String {
    let in_now = i.crease();
    let batters = i.batting_card();
    let rows = batters.iter().enumerate().map(|(k, b)| {
        let how = b.out.as_ref().map_or("not out".to_owned(), how_out);
        let duck = if b.duck() { " <i>duck</i>" } else { "" };
        let faces = i.status() == Status::Batting && k == in_now.facing;
        let class = match (faces, b.out) {
            (true, _) => " class=\"faces\"",
            (_, Some(_)) => " class=\"gone\"",
            _ => "",
        };
        let hand = match i.guard(k).hand {
            Hand::Right => "RH",
            Hand::Left => "LH",
        };
        format!(
            "<tr{class}><th>{} <small>{hand}</small></th><td class=\"how\">{how}{duck}</td>\
             <td class=\"made\">{}</td><td>{}</td><td class=\"more\">{}</td><td class=\"more\">{}</td></tr>",
            letter(k),
            b.score(),
            b.balls,
            b.fours,
            b.sixes
        )
    });
    let rows: String = rows.collect();
    let bowlers = i.bowling_card();
    let figures: String = bowlers
        .iter()
        .map(|b| {
            format!(
                "<tr><th colspan=\"2\">{}</th><td>{}</td><td>{}</td><td>{}</td><td class=\"made\">{}</td></tr>",
                b.style.name,
                b.overs(),
                b.maidens,
                b.runs,
                b.wickets
            )
        })
        .collect();
    let figures = if bowlers.is_empty() {
        String::new()
    } else {
        format!(
            "<table class=\"bowling\"><tr><th colspan=\"2\">{}</th><td>O</td><td>M</td><td>R</td><td>W</td></tr>{figures}</table>",
            fielding.name()
        )
    };
    format!(
        "<div class=\"innings\"><table class=\"batting\"><tr><th colspan=\"2\">{}</th><td>R</td><td>B</td>\
         <td class=\"more\">4s</td><td class=\"more\">6s</td></tr>{rows}\
         <tr class=\"sum\"><th colspan=\"2\">Extras</th><td class=\"made\">{}</td><td></td><td class=\"more\"></td><td class=\"more\"></td></tr>\
         <tr class=\"sum\"><th colspan=\"2\">Total <small>{} ov</small></th><td class=\"made\">{}/{}</td><td></td><td class=\"more\"></td><td class=\"more\"></td></tr>\
         </table>{figures}</div>",
        batting.name(),
        i.extras(),
        scorecard::overs(i.balls),
        i.runs,
        i.wickets
    )
}

/// The card of every innings of the match so far, the one under way as the
/// scoreboard has it.
pub fn scorecards(s: &Session, now: f64) -> String {
    let mut out: Vec<String> = s
        .turns
        .iter()
        .zip(&s.done)
        .map(|(turn, i)| scorecard(i, s.side(turn.side), s.side(turn.side.other())))
        .collect();
    if s.done.len() == s.turn && on(s) {
        out.push(scorecard(
            s.scoreboard(now),
            s.sides.batting,
            s.sides.fielding,
        ));
    }
    // What has just happened comes first.
    out.reverse();
    out.concat()
}

/// A button for one of a few things, `on` if it is the one, with its `key`.
pub fn choice(what: &str, value: &str, name: &str, on: bool, key: &str) -> String {
    let on = if on { " class=\"on\"" } else { "" };
    let key = match key {
        "" => String::new(),
        key => format!(" <kbd>{key}</kbd>"),
    };
    format!("<button data-{what}=\"{value}\"{on}>{name}{key}</button>")
}

/// The buttons for how the batter at `place` stands.
fn guard(place: usize, g: Guard, keys: bool) -> String {
    let hand = |h: Hand, value: &str, key: &str| {
        let on = g.hand == h;
        let key = if keys { key } else { "" };
        choice("hand", &format!("{place}{value}"), h.name(), on, key)
    };
    format!(
        "<span class=\"choices\">{}{}</span>",
        hand(Hand::Right, "right", "R"),
        hand(Hand::Left, "left", "L"),
    )
}

/// The two who open, for the player to choose.
pub fn openers(s: &Session) -> String {
    [(0, "faces first"), (1, "at the other end")]
        .map(|(k, where_)| {
            format!(
                "<div class=\"row\"><span class=\"label\"><b>{}</b> {where_}</span>{}</div>",
                letter(k),
                guard(k, s.innings.guard(k), false)
            )
        })
        .concat()
}

/// Whoever comes in next, for the player to choose.
pub fn next_batter(s: &Session) -> String {
    let k = s.newest();
    let g = s.innings.guard(k);
    let kinds = Batter::ALL.iter().enumerate().map(|(n, b)| {
        let on = if *b == g.batter { " class=\"on\"" } else { "" };
        format!(
            "<button data-batter=\"{n}\"{on}><b>{}</b> <kbd>{}</kbd><br>{}</button>",
            b.name(),
            n + 1,
            b.about()
        )
    });
    format!(
        "<div class=\"batters\">{}</div><div class=\"row\">{}</div>",
        kinds.collect::<String>(),
        guard(k, g, true)
    )
}

/// Who is to choose the bowler, and for which over.
pub fn bowler_title(s: &Session) -> String {
    let over = s.innings.balls / BALLS_PER_OVER + 1;
    let of = s.format.overs;
    let who = match s.called(s.player()) {
        "You" => "Who bowls?".to_owned(),
        who => format!("{who}, who bowls?"),
    };
    let tie = tie(s);
    let dot = if tie.is_empty() { "" } else { " · " };
    format!("{who}{}", small(&format!("{tie}{dot}Over {over} of {of}")))
}

/// Words under a title, if there are any.
pub fn small(words: &str) -> String {
    if words.is_empty() {
        return String::new();
    }
    format!("<small>{words}</small>")
}

/// The round of the knockout and who it is against, if there is one.
pub fn tie(s: &Session) -> String {
    s.cup.map(|c| c.tie()).unwrap_or_default()
}

/// How the knockout stands for the player, over the result.
pub fn over_title(s: &Session) -> &'static str {
    match s.cup {
        None => "Stumps",
        Some(c) if c.champions() => "Champions!",
        Some(c) if c.out => "Knocked out",
        _ if s.won() == Some(Won::Tie) => "A tie",
        Some(_) => "You’re through!",
    }
}

/// What the button that plays on does.
pub fn again(s: &Session) -> String {
    match s.cup {
        Some(c) if !c.going() && c.champions() => "New tournament".to_owned(),
        Some(c) if c.going() && s.won() == Some(Won::Tie) => {
            format!("Replay the {}", c.name().to_lowercase())
        }
        Some(c) if c.going() => c.tie(),
        _ => "Play again".to_owned(),
    }
}

/// Every round of the knockout so far: who met whom, and who went on.
pub fn bracket(cup: &Cup) -> String {
    let ours = cup.sides[0];
    let over = cup.over();
    let rounds = (0..ROUNDS).map(|k| {
        let ties = if k > over {
            vec!["<p>?</p>".to_owned(); SIDES >> (k + 1)]
        } else {
            let on = (k < over).then(|| cup.left(k + 1));
            let side = |n: &Nation| {
                let gone = on.as_ref().is_some_and(|on| !on.contains(n));
                let class = match (*n == ours, gone) {
                    (true, true) => "ours gone",
                    (true, false) => "ours",
                    (false, true) => "gone",
                    (false, false) => "",
                };
                format!("<span class=\"{class}\">{}</span>", n.name())
            };
            let left = cup.left(k);
            let tie =
                |two: &[Nation; 2]| format!("<p>{}</p>", two.iter().map(side).collect::<String>());
            left.as_chunks().0.iter().map(tie).collect()
        };
        let name = NAMES[k];
        format!(
            "<div><b>{name}{}</b>{}</div>",
            if k + 1 < ROUNDS { "s" } else { "" },
            ties.concat()
        )
    });
    format!(
        "<div class=\"bracket\">{}</div>",
        rounds.collect::<String>()
    )
}

/// The bowlers, and the arm they bowl with, for the player to choose.
pub fn bowlers(s: &Session) -> String {
    let spell = &s.spell;
    let card = s.innings.bowling_card();
    let kinds = SHOWN.iter().enumerate().map(|(n, &k)| {
        let on = if k == spell.bowler {
            " class=\"on\""
        } else {
            ""
        };
        let so_far = card.iter().find(|b| b.style.name == ATTACK[k].name);
        let so_far = so_far.map_or_else(String::new, |b| {
            format!("<small>{}-{} ({})</small>", b.wickets, b.runs, b.overs())
        });
        format!(
            "<button data-bowler=\"{k}\"{on}><b>{}</b> <kbd>{}</kbd><br>{}{so_far}</button>",
            BOWLERS[k].1,
            n + 1,
            ABOUT[k]
        )
    });
    let left = spell.action.arm == Hand::Left;
    format!(
        "<div class=\"bowlers\">{}</div><div class=\"row\"><span class=\"choices\">{}{}</span></div>",
        kinds.collect::<String>(),
        choice("arm", "right", "Right arm", !left, "R"),
        choice("arm", "left", "Left arm", left, "L"),
    )
}

/// What the player who bowls may choose for this ball: how it is held, and at
/// the mark the side it comes from, and where it lands.
pub fn ball_choices(s: &Session) -> String {
    let spell = &s.spell;
    let row = |name: &str, buttons: &str| {
        format!("<div class=\"row\"><span class=\"label\">{name}</span>{buttons}</div>")
    };
    let grips = spell.style().grips.iter().enumerate();
    let grips = grips.map(|(k, g)| {
        let key = (k + 1).to_string();
        choice("grip", &k.to_string(), g.name, k == spell.held(), &key)
    });
    let grips = row("Grip", &grips.collect::<String>());
    if spell.stage != Stage::Mark {
        return grips;
    }
    let around = spell.action.around;
    let key = |on: bool| if on { "" } else { "S" };
    let sides = choice("side", "over", "Over the wicket", !around, key(!around))
        + &choice("side", "around", "Around", around, key(around));
    let does = does(spell.grip(), spell.action.arm, s.innings.hand());
    let lands = spot_words(spell.style().kind, s.innings.hand(), spell.spot);
    let back = if s.may_rebowl() {
        "<i></i><button id=\"rebowl\"><span class=\"desktop-only\">Change bowler</span>\
         <span class=\"touch-only\">‹ Bowler</span> <kbd>B</kbd></button>"
    } else {
        ""
    };
    format!(
        "<p class=\"lands\"><b>{lands}</b> <span class=\"desktop-only\">Click the pitch to move it</span>\
         <span class=\"touch-only\">Tap the pitch</span></p>{grips}<p class=\"does\">{does}</p>{}\
         <button id=\"run-in\" class=\"go desktop-only\">Run in <kbd>Space</kbd></button>",
        row("From", &(sides + back))
    )
}

/// Who is out and who comes in.
pub fn next_title(s: &Session) -> String {
    let was = s.before.crease();
    let card = s.innings.batting_card();
    let gone = [was.facing, was.other]
        .into_iter()
        .find(|&k| card.get(k).is_some_and(|b| b.out.is_some()));
    let out = gone.map(|k| {
        let b = &card[k];
        let how = b.out.as_ref().map_or_else(String::new, how_out);
        let duck = if b.duck() { ", a duck" } else { "" };
        format!(
            "<small>{} {how} {} ({}){duck}</small>",
            letter(k),
            b.runs,
            b.balls
        )
    });
    format!("{} to bat{}", letter(s.newest()), out.unwrap_or_default())
}

/// How the toss came out, and what there is to do about it.
pub fn toss(s: &Session) -> String {
    let Phase::Toss { won, .. } = s.phase else {
        return String::new();
    };
    let won = s.called(won);
    match s.computer_bats() {
        Some(bats) => {
            let chose = if bats { "bat" } else { "bowl" };
            format!("<p>{won} won the toss and chose to {chose} first.</p>")
        }
        None => format!(
            "<p>{won} won the toss.</p><div class=\"either\">\
             <button class=\"go\" data-first=\"bat\">Bat first</button>\
             <button class=\"go\" data-first=\"bowl\">Bowl first</button></div>"
        ),
    }
}

/// How the match stands between two innings.
pub fn standing(s: &Session) -> String {
    let (Phase::Break, Some(i), Some(next)) = (&s.phase, s.done.last(), s.next_turn()) else {
        return String::new();
    };
    let side = s.side(s.turn().side).name();
    let made = format!("{side} made {}/{}.", i.runs, i.wickets);
    let after = match s.to_chase() {
        Some(target) => format!(
            "{} need {target} from {} balls to win.",
            s.side(next.side).name(),
            s.format.balls()
        ),
        None if s.done.len() == 1 => format!("{} bat next.", s.side(next.side).name()),
        None => {
            let [a, b] =
                [Team::First, Team::Second].map(|t| format!("{} {}", s.side(t).name(), s.total(t)));
            format!("Totals so far: {a}, {b}.")
        }
    };
    format!("{made} {after}")
}

/// The button that starts the next innings, for whoever plays it.
pub fn carry_on(s: &Session) -> String {
    let Some(next) = s.next_turn() else {
        return String::new();
    };
    let what = if next.bat == Who::Computer {
        "bowl"
    } else {
        "bat"
    };
    match s.called(next.player()) {
        "You" => format!("Your turn to {what}"),
        who => format!("{who}, your turn to {what}"),
    }
}

/// How to play, as a line or two of short rows: to bowl, or to bat at `level`
/// the way `batting` goes. For a keyboard and mouse, then for a touch screen.
pub fn how_to(bowling: bool, level: Difficulty, batting: Batting) -> String {
    let arrows = "<kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd>";
    let pads = "◀ ▲ ▼ ▶";
    let easy = level == Difficulty::Easy;
    let rows = |class: &str, rows: &[[&str; 2]]| {
        let rows: String = rows
            .iter()
            .map(|[what, how]| format!("<span><b>{what}</b> {how}</span>"))
            .collect();
        format!("<div class=\"{class}\">{rows}</div>")
    };
    if bowling {
        let let_go = [
            "Let go",
            "On the green: on the spot. Early: fuller. Late: short",
        ];
        return rows(
            "desktop-only",
            &[
                ["Aim", &format!("Click the pitch, or {arrows}")],
                ["Grip", "<kbd>1</kbd> to <kbd>4</kbd>"],
                [
                    "Bowl",
                    "<kbd>Space</kbd> to run in, then again or click to let go",
                ],
                let_go,
            ],
        ) + &rows(
            "touch-only",
            &[
                ["Aim", "Tap the pitch, or drag the spot"],
                ["Grip", "Tap one"],
                ["Bowl", "Tap <b>Run in</b>, then <b>Let go</b>"],
                let_go,
            ],
        );
    }
    let keys = if easy {
        "<kbd>Space</kbd>"
    } else {
        "<kbd>Q</kbd> left, <kbd>W</kbd> straight, <kbd>E</kbd> right"
    };
    let (mouse, touch) = match (batting, easy) {
        (Batting::Click | Batting::Camera, true) => ("click", "Tap <b>Hit</b>, or anywhere"),
        (Batting::Click | Batting::Camera, false) => (
            "left or right click",
            "Tap <b>Hit</b>: its left, middle or right aims",
        ),
        (Batting::Pull, true) => ("pull down and let go", "Pull down, let go"),
        (Batting::Pull, false) => (
            "pull back and let go",
            "Pull down, let go. Pull left to hit right",
        ),
        (Batting::Push, _) => ("flick the mouse", "Flick the way to hit"),
        (Batting::Phone, _) => ("flick the phone gently", "Flick the phone gently"),
    };
    let time = [
        "Time it",
        "Press as the marker reaches the green of the band",
    ];
    let hit = format!("{keys}, or {mouse}");
    rows(
        "desktop-only",
        &[
            ["Move", arrows],
            ["Hit", &hit],
            time,
            [
                "Run",
                "<kbd>Space</kbd> / Click: if appropriate. Double: regardless",
            ],
        ],
    ) + &rows(
        "touch-only",
        &[
            ["Move", pads],
            ["Hit", touch],
            time,
            ["Run", "Tap: if appropriate. Double tap: regardless"],
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Play;
    use crate::session::{Input, Players};
    use game::innings::Entry;
    use game::play::Outcome;

    fn game(players: Players, play: Play, seed: u64) -> Session {
        let mut s = Session::new(seed);
        s.input(Input::Players(players), 0.0);
        s.input(Input::Nation(Nation::India), 0.0);
        s.input(Input::Play(play), 0.0);
        s.open(0.0);
        s
    }

    fn entry(s: &Session, outcome: Outcome) -> Entry {
        Entry {
            outcome,
            extra: None,
            by: s.innings.style(),
            catcher: None,
            run_out: None,
        }
    }

    #[test]
    fn what_is_needed_and_the_balls_left_are_up_from_before_the_first_ball() {
        let s = game(Players::One, Play::Bat, 4);
        let target = s.innings.target.unwrap();
        let v = vital(&s, 0.1);
        assert!(v.contains(&format!("Need {target} from 12 balls")), "{v}");
        assert!(v.contains(&format!("Target {target} · 0/0")), "{v}");
        let s = game(Players::One, Play::Bowl, 4);
        let need = format!("{} need", s.sides.batting.code());
        assert!(vital(&s, 0.1).contains(&need));
        let s = game(Players::Two, Play::Bat, 4);
        let v = vital(&s, 0.1);
        assert!(v.contains("0/0 · 12 balls left"), "{v}");
        assert!(v.contains("Setting the target"), "{v}");
    }

    #[test]
    fn the_one_facing_is_named_with_their_score_and_hand() {
        let mut s = game(Players::One, Play::Bat, 4);
        s.innings.take_guard(
            1,
            Guard {
                hand: Hand::Left,
                ..Guard::default()
            },
        );
        let single = entry(&s, Outcome::Runs(1));
        s.innings.log.push(single);
        s.before = s.innings.clone();
        let words = facing(&s, 0.0);
        assert!(words.contains("B 0*") && words.contains("Left"), "{words}");
    }

    #[test]
    fn the_card_says_how_each_was_out_and_only_calls_a_duck_when_out() {
        let mut s = game(Players::One, Play::Bat, 4);
        let runs = entry(&s, Outcome::Four);
        let bowled = entry(&s, Outcome::Out(Dismissal::Bowled));
        let caught = Entry {
            catcher: Some("cover"),
            ..entry(&s, Outcome::Out(Dismissal::Caught { by: 3 }))
        };
        s.innings.log.extend([runs, bowled, caught]);
        (s.innings.runs, s.innings.wickets, s.innings.balls) = (4, 2, 3);
        let card = scorecard(&s.innings, Nation::India, Nation::England);
        let by = s.innings.style().name;
        assert!(card.contains(&format!("b {by}")), "{card}");
        assert!(
            card.contains(&format!("c Cover b {by} <i>duck</i>")),
            "{card}"
        );
        assert_eq!(card.matches("duck").count(), 1);
        assert_eq!(card.matches("not out").count(), 2, "{card}");
        assert!(card.contains("4/2") && card.contains("0.3 ov"), "{card}");
        for name in ["India", "England"] {
            assert!(card.contains(name));
        }
    }

    #[test]
    fn how_to_bat_and_how_to_bowl_are_told_apart() {
        let bowl = how_to(true, Difficulty::Easy, Batting::Click);
        assert!(bowl.contains("Grip") && !bowl.contains("Hit"));
        for level in [Difficulty::Easy, Difficulty::Hard] {
            let bat = how_to(false, level, Batting::Click);
            assert!(bat.contains("Hit") && !bat.contains("Grip"));
            assert_eq!(
                bat.contains("<kbd>Q</kbd>"),
                level != Difficulty::Easy,
                "{bat}"
            );
        }
    }
}
