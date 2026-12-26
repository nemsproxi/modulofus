//! Données au hasard, toujours les mêmes d'un essai à l'autre : rien de ce que donnent le jeu, l'écran, un texte collé ou un
//! fichier abîmé ne doit arrêter ModuloFus. Pour chercher plus longtemps, avec d'autres données : `HASARD=20 cargo test --test hasard`.

mod ecran;
mod fichiers;
mod reseau;

fn more() -> Option<usize> {
    std::env::var("HASARD").ok()?.parse().ok()
}
pub fn times(count: usize) -> usize {
    count * more().unwrap_or(1)
}

/// Suite de nombres fixée par sa graine (xorshift64*).
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self((seed + 1000 * more().unwrap_or(0) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn roll(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, limit: usize) -> usize {
        (self.roll() % limit.max(1) as u64) as usize
    }
    pub fn one_in(&mut self, chances: usize) -> bool {
        self.below(chances) == 0
    }
    pub fn pick<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.below(list.len())]
    }
    /// Un nombre ordinaire, ou l'un de ceux qui débordent.
    pub fn number(&mut self) -> u64 {
        const EDGES: [u64; 16] = [0, 1, 2, 10, 100, 1000, 1001, 65_535, u32::MAX as u64, 1 << 32, 100_000_000_000, 100_000_000_001, i64::MAX as u64, 1 << 63, u64::MAX - 1, u64::MAX];
        match self.below(3) {
            0 => *self.pick(&EDGES),
            1 => self.roll() % 100_000,
            _ => self.roll() >> self.below(64),
        }
    }
}
