//! Records how a phone is really swung: the player is asked for each stroke
//! in turn, then to fidget, and every reading is kept, to tune
//! `crate::phone` to (`cargo run -p client --example flicks -- FILE`).

use std::fmt::Write;

use glam::Vec3;

/// What is asked, how it is written down, and for how many seconds, in order.
const ASKED: [(&str, &str, f64); 26] = [
    ("Get ready: take your stance", "ready", 4.0),
    DRIVE,
    DRIVE,
    DRIVE,
    DRIVE,
    DRIVE,
    DRIVE,
    LOFT,
    LOFT,
    LOFT,
    LOFT,
    PULL,
    PULL,
    PULL,
    PULL,
    PULL,
    CUT,
    CUT,
    CUT,
    CUT,
    CUT,
    ("Don't swing: tap your bat", "fidget tap", 6.0),
    ("Don't swing: lift the bat and lower it", "fidget lift", 8.0),
    ("Don't swing: shuffle about", "fidget shuffle", 6.0),
    ("Don't swing: relax your grip", "fidget relax", 6.0),
    ("Don't swing: hold still", "fidget still", 3.0),
];
const DRIVE: (&str, &str, f64) = ("Drive: down through the line", "drive", 3.0);
const LOFT: (&str, &str, f64) = ("Lofted drive: finish high", "loft", 3.0);
const PULL: (&str, &str, f64) = ("Pull: flat, to the leg side", "pull", 3.0);
const CUT: (&str, &str, f64) = ("Cut: flat, to the off side", "cut", 3.0);

#[derive(Clone, Debug)]
pub struct Recording {
    began: f64,
    lines: String,
}

impl Recording {
    /// Begins at page time `now`, of a phone aimed `straight` at the screen,
    /// for a batter whose hand is `hand`.
    pub fn new(now: f64, straight: Vec3, hand: &str) -> Recording {
        let mut lines = format!(
            "hand,{hand}\nstraight,{},{},{}\n",
            straight.x, straight.y, straight.z
        );
        let mut at = 0.0;
        for (_, name, secs) in ASKED {
            let _ = writeln!(lines, "asked,{at},{name}");
            at += secs;
        }
        Recording { began: now, lines }
    }

    /// What to ask at `now`, how many things are asked with it, and out of
    /// how many: `None` once all of them have been.
    pub fn asks(&self, now: f64) -> Option<(&'static str, usize, usize)> {
        let mut left = now - self.began;
        ASKED.iter().enumerate().find_map(|(i, (words, _, secs))| {
            left -= secs;
            (left < 0.0).then_some((*words, i + 1, ASKED.len()))
        })
    }

    /// Keeps a reading made at `at` that `came` later, both page times.
    pub fn read(&mut self, at: f64, came: f64, [alpha, beta, gamma]: [f32; 3]) {
        let _ = writeln!(
            self.lines,
            "read,{:.4},{:.4},{alpha:.2},{beta:.2},{gamma:.2}",
            at - self.began,
            came - self.began
        );
    }

    /// The whole of it, to save.
    pub fn text(&self) -> &str {
        &self.lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_asks_for_twenty_swings_then_fidgets_then_ends() {
        let mut r = Recording::new(10.0, Vec3::Y, "right");
        assert_eq!(
            r.asks(10.0),
            Some(("Get ready: take your stance", 1, ASKED.len()))
        );
        assert_eq!(r.asks(14.5).unwrap().0, DRIVE.0);
        assert_eq!(r.asks(75.0).unwrap().1, 22);
        assert_eq!(r.asks(200.0), None);
        r.read(14.0, 14.01, [1.0, 2.0, 3.0]);
        let swings = r
            .text()
            .lines()
            .filter(|l| l.starts_with("asked") && !l.contains("fidget") && !l.contains("ready"));
        assert_eq!(swings.count(), 20);
        assert!(r.text().ends_with("read,4.0000,4.0100,1.00,2.00,3.00\n"));
    }
}
