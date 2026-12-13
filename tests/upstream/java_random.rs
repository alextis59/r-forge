pub struct JavaRandom(u64);
impl JavaRandom {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x5deece66d)
    }
    fn next_bits(&mut self, count: u32) -> i32 {
        self.0 = self.0.wrapping_mul(0x5deece66d).wrapping_add(11) & 0xffffffffffff;
        (self.0 >> (48 - count)) as i32
    }
    pub fn signed(&mut self) -> i32 {
        self.next_bits(32)
    }
    pub fn long(&mut self) -> i64 {
        ((self.signed() as i64) << 32).wrapping_add(self.signed() as i64)
    }
    pub fn double(&mut self) -> f64 {
        (((self.next_bits(26) as u64) << 27) + self.next_bits(27) as u64) as f64
            / (1u64 << 53) as f64
    }
    pub fn next(&mut self, n: i32) -> i32 {
        if n & (n - 1) == 0 {
            return ((i64::from(n) * i64::from(self.next_bits(31))) >> 31) as i32;
        }
        loop {
            let bits = self.next_bits(31);
            let r = bits % n;
            if (bits - r).checked_add(n - 1).is_some() {
                return r;
            }
        }
    }
}
