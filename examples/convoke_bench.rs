use forge_native::mana::{Color::*, ManaCost};
use std::{hint::black_box, time::Instant};

fn workload(n: u32) -> u64 {
    let mut state = 42u32;
    let mut sum = 0u64;
    for _ in 0..n {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let text = ["1 W W", "1 W G", "2 R B", "3 U G"][((state >> 24) & 3) as usize];
        let mut cost = text.parse::<ManaCost>().unwrap();
        for shift in [0, 4, 8, 12] {
            let color =
                [White, Blue, Black, Red, Green, Colorless][((state >> shift) % 6) as usize];
            cost.convoke(color);
            sum += u64::from(cost.remaining());
        }
    }
    sum
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse().unwrap();
    for _ in 0..4 {
        black_box(workload(black_box(n)));
    }
    for _ in 0..7 {
        let start = Instant::now();
        let sum = black_box(workload(black_box(n)));
        println!("{} {}", start.elapsed().as_nanos(), sum);
    }
}
