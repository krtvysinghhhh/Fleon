use std::env;

fn sum_buffer(buf: &Result<Vec<i64>, i64>) -> i64 {
    let mut total = 0i64;
    if let Ok(data) = buf {
        for i in 0..data.len() {
            total += data.get(i).copied().unwrap_or(0);
        }
    }
    total
}

fn main() {
    let count: usize = env::args()
        .nth(1)
        .expect("count")
        .parse()
        .expect("integer count");
    let mut buf: Result<Vec<i64>, i64> = Ok(Vec::with_capacity(64));
    for i in 0..count {
        if let Ok(ref mut data) = buf {
            data.push((i as i64) * 3 + 1);
        }
    }
    println!("{}", sum_buffer(&buf));
}
