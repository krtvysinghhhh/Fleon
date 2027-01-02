use std::env;

fn collatz_steps(start: i64) -> i64 {
    let mut n = start;
    let mut steps = 0i64;
    while n > 1 {
        let half = n / 2;
        if half * 2 == n {
            n = half;
        } else {
            n = n * 3 + 1;
        }
        steps += 1;
    }
    steps
}

fn main() {
    let limit: i64 = env::args()
        .nth(1)
        .expect("limit")
        .parse()
        .expect("integer limit");
    let mut total = 0i64;
    for i in 1..=limit {
        total += collatz_steps(i);
    }
    println!("{total}");
}
