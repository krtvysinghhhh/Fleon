use std::{
    env, fs,
    path::Path,
    process::{Command, ExitCode},
};

fn usage() -> &'static str {
    "usage: fleonc <source.fl> [-o <program>]"
}

fn parse(source: &str) -> Result<String, String> {
    let body = source
        .trim()
        .strip_prefix("fn main() {")
        .and_then(|s| s.strip_suffix('}'))
        .ok_or_else(|| "expected `fn main() { ... }`".to_owned())?
        .trim();
    let text = body
        .strip_prefix("print(\"")
        .and_then(|s| s.strip_suffix("\")"))
        .ok_or_else(|| "v0.0.1 supports exactly `print(\"text\")` inside main".to_owned())?;
    if text.contains(['\n', '\r', '"', '\\']) {
        return Err("print text cannot contain quotes, backslashes, or newlines".into());
    }
    Ok(text.to_owned())
}

fn c_source(text: &str) -> String {
    format!("#include <stdio.h>\nint main(void) {{ puts(\"{text}\"); return 0; }}\n")
}

fn compile(input: &Path, output: &Path) -> Result<(), String> {
    let text = parse(
        &fs::read_to_string(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?,
    )?;
    let c = output.with_extension("fleon.c");
    fs::write(&c, c_source(&text)).map_err(|e| format!("cannot write {}: {e}", c.display()))?;
    let result = Command::new("clang")
        .args(["-arch", "arm64", "-O2", "-x", "c"])
        .arg(&c)
        .args(["-o"])
        .arg(output)
        .status()
        .map_err(|e| format!("could not run clang: {e}"))?;
    let _ = fs::remove_file(c);
    result
        .success()
        .then_some(())
        .ok_or_else(|| "clang could not produce an executable".into())
}

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let input = args.next().ok_or_else(|| usage().to_owned())?;
    let output = match args.next() {
        Some(flag) if flag == "-o" => args
            .next()
            .ok_or_else(|| "missing path after -o".to_owned())?,
        Some(_) => return Err(usage().into()),
        None => Path::new(&input).with_extension("").into_os_string(),
    };
    if args.next().is_some() {
        return Err(usage().into());
    }
    compile(Path::new(&input), Path::new(&output))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fleonc: {e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;
    #[test]
    fn parses_a_program() {
        assert_eq!(parse("fn main() { print(\"hi\") }").unwrap(), "hi");
    }
    #[test]
    fn rejects_unsupported_syntax() {
        assert!(parse("let x = 1").is_err());
    }
    #[test]
    fn rejects_unsafe_string_content() {
        assert!(parse("fn main() { print(\"a\\\\b\") }").is_err());
    }
}
