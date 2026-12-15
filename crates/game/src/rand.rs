//! Chance, from the seeded generator the games share.

pub use lightmath::rng::Rng;

/// A standard normal draw (Box–Muller).
pub fn normal(rng: &mut Rng) -> f32 {
    let u1 = rng.unit().max(1e-7);
    let u2 = rng.unit();
    (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
}

/// One of `items`, each as likely as its weight.
pub fn pick<T: Copy>(rng: &mut Rng, items: &[(T, f32)]) -> T {
    let total: f32 = items.iter().map(|&(_, w)| w).sum();
    let mut at = rng.unit() * total;
    for &(item, w) in items {
        if at < w {
            return item;
        }
        at -= w;
    }
    items[items.len() - 1].0
}
