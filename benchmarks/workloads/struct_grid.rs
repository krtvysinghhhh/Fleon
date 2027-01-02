use std::env;

struct Vec2 {
    x: i64,
    y: i64,
}

fn step(p: &Vec2, k: i64) -> Result<Vec2, i64> {
    if k == 0 {
        return Err(1);
    }
    Ok(Vec2 {
        x: p.x + k,
        y: p.y + p.x - k,
    })
}

fn main() {
    let iters: i64 = env::args()
        .nth(1)
        .expect("iters")
        .parse()
        .expect("integer iters");
    let mut cur = Vec2 { x: 1, y: 2 };
    let mut acc = 0i64;
    for i in 1..=iters {
        let next = match step(&cur, i - (i / 17) * 17 + 1) {
            Ok(v) => v,
            Err(_) => Vec2 { x: 0, y: 0 },
        };
        acc += next.x - next.y;
        cur = Vec2 {
            x: next.x - (next.x / 1000) * 1000,
            y: next.y - (next.y / 1000) * 1000,
        };
    }
    println!("{acc}");
}
