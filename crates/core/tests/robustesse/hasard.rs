/// Générateur minuscule (splitmix64) : la même graine donne toujours la même suite.
pub struct Hasard(u64);

impl Hasard {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn tout(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// De zéro à `n` exclu.
    pub fn sous(&mut self, n: u64) -> u64 {
        self.tout() % n.max(1)
    }
    pub fn place(&mut self, n: usize) -> usize {
        self.sous(n as u64) as usize
    }
    pub fn entre(&mut self, low: u64, high: u64) -> u64 {
        low + self.sous(high - low + 1)
    }
    /// Une fois sur `n`.
    pub fn une_fois_sur(&mut self, n: u64) -> bool {
        self.sous(n) == 0
    }
    pub fn parmi<'a, T>(&mut self, list: &'a [T]) -> &'a T {
        &list[self.place(list.len())]
    }
    /// Petit, moyen ou énorme : les bords font plus de dégâts que le milieu.
    pub fn nombre(&mut self) -> u64 {
        match self.sous(6) {
            0 => self.sous(4),
            1 => self.sous(2000),
            2 => 1 << self.sous(64),
            3 => u64::MAX - self.sous(3),
            4 => (1u64 << self.sous(64)).wrapping_sub(1),
            _ => self.tout() >> self.sous(64),
        }
    }
    pub fn melange<T>(&mut self, list: &mut [T]) {
        for i in (1..list.len()).rev() {
            list.swap(i, self.place(i + 1));
        }
    }
}
