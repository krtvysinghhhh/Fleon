use super::Output;

fn unsigned(mut n: usize, bytes: &mut Vec<u8>) {
    loop {
        let low = (n & 127) as u8;
        n >>= 7;
        bytes.push(if n == 0 { low } else { low | 128 });
        if n == 0 {
            break;
        }
    }
}

fn section(id: u8, payload: &[u8], module: &mut Vec<u8>) {
    module.push(id);
    unsigned(payload.len(), module);
    module.extend_from_slice(payload);
}

pub fn emit(program: Vec<Output>) -> Result<Vec<u8>, String> {
    use std::fmt::Write;
    let mut output = String::new();
    for value in program {
        match value {
            Output::Number(n) => writeln!(output, "{n}"),
            Output::Text(s) => writeln!(output, "{s}"),
            Output::Bool(b) => writeln!(output, "{b}"),
        }
        .unwrap();
    }
    if output.len() > i32::MAX as usize {
        return Err("output exceeds wasm32 limit".into());
    }
    let mut module = b"\0asm\x01\0\0\0".to_vec();
    // Types: write(i32, i32), main().
    section(1, &[2, 96, 2, 127, 127, 0, 96, 0, 0], &mut module);
    section(2, b"\x01\x03env\x05write\0\0", &mut module);
    section(3, &[1, 1], &mut module);
    let mut memory = vec![1, 0];
    unsigned(output.len().div_ceil(65536), &mut memory);
    section(5, &memory, &mut module);
    section(7, b"\x02\x06memory\x02\0\x04main\0\x01", &mut module);
    let mut body = vec![0, 0x41, 0, 0x41]; // No locals. Pass address zero and output length.
    unsigned(output.len(), &mut body);
    if body.last().unwrap() & 64 != 0 {
        *body.last_mut().unwrap() |= 128;
        body.push(0);
    }
    body.extend([0x10, 0, 0x0b]);
    let mut code = vec![1];
    unsigned(body.len(), &mut code);
    code.extend(body);
    section(10, &code, &mut module);
    let mut data = vec![1, 0, 0x41, 0, 0x0b];
    unsigned(output.len(), &mut data);
    data.extend(output.as_bytes());
    section(11, &data, &mut module);
    Ok(module)
}
