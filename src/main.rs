mod c_backend;
mod driver;
mod eval;
mod ir;
mod modules;
mod types;
use std::{env, path::Path, process::ExitCode};
use types::Type;

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Fn,
    Struct,
    Enum,
    Main,
    Return,
    Print,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    Arrow,
    Plus,
    Minus,
    Star,
    Slash,
    Equal,
    EqualEqual,
    BangEqual,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
    Bang,
    Amp,
    And,
    Or,
    Let,
    If,
    Else,
    Match,
    FatArrow,
    Question,
    Bool(bool),
    Name(String),
    Text(String),
    Number(i64),
    End,
}
#[derive(Clone)]
struct Token {
    kind: Kind,
    at: usize,
}
fn error(at: usize, message: &str) -> String {
    format!("at byte {at}: {message}")
}

fn lex(source: &str) -> Result<Vec<Token>, String> {
    let bytes = source.as_bytes();
    let mut tokens = vec![];
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i].is_ascii_whitespace() || bytes[i] == b';' {
            i += 1;
            continue;
        }
        let at = i;
        let kind = match bytes[i] {
            b'&' => {
                i += 1;
                if i < bytes.len() && bytes[i] == b'&' {
                    i += 1;
                    Kind::And
                } else {
                    Kind::Amp
                }
            }
            b'|' if bytes.get(i + 1) == Some(&b'|') => {
                i += 2;
                Kind::Or
            }
            b'(' => {
                i += 1;
                Kind::LParen
            }
            b')' => {
                i += 1;
                Kind::RParen
            }
            b'{' => {
                i += 1;
                Kind::LBrace
            }
            b',' => {
                i += 1;
                Kind::Comma
            }
            b':' => {
                i += 1;
                Kind::Colon
            }
            b'.' => {
                i += 1;
                Kind::Dot
            }
            b'}' => {
                i += 1;
                Kind::RBrace
            }
            b'+' => {
                i += 1;
                Kind::Plus
            }
            b'-' => {
                i += 1;
                if i < bytes.len() && bytes[i] == b'>' {
                    i += 1;
                    Kind::Arrow
                } else {
                    Kind::Minus
                }
            }
            b'*' => {
                i += 1;
                Kind::Star
            }
            b'/' => {
                i += 1;
                Kind::Slash
            }
            b'=' => {
                i += 1;
                if i < bytes.len() && bytes[i] == b'=' {
                    i += 1;
                    Kind::EqualEqual
                } else if i < bytes.len() && bytes[i] == b'>' {
                    i += 1;
                    Kind::FatArrow
                } else {
                    Kind::Equal
                }
            }
            b'?' => {
                i += 1;
                Kind::Question
            }
            b'!' => {
                i += 1;
                if i < bytes.len() && bytes[i] == b'=' {
                    i += 1;
                    Kind::BangEqual
                } else {
                    Kind::Bang
                }
            }
            b'<' => {
                i += 1;
                if i < bytes.len() && bytes[i] == b'=' {
                    i += 1;
                    Kind::LessEqual
                } else {
                    Kind::Less
                }
            }
            b'>' => {
                i += 1;
                if i < bytes.len() && bytes[i] == b'=' {
                    i += 1;
                    Kind::GreaterEqual
                } else {
                    Kind::Greater
                }
            }
            b'"' => {
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != b'"' {
                    if matches!(bytes[i], b'\\' | b'\n' | b'\r') {
                        return Err(error(
                            i,
                            "text cannot contain quotes, backslashes, or newlines",
                        ));
                    }
                    i += 1;
                }
                if i == bytes.len() {
                    return Err(error(at, "unterminated text literal"));
                }
                let text = source[start..i].to_owned();
                i += 1;
                Kind::Text(text)
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                i += 1;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                match &source[at..i] {
                    "fn" => Kind::Fn,
                    "struct" => Kind::Struct,
                    "enum" => Kind::Enum,
                    "main" => Kind::Main,
                    "print" => Kind::Print,
                    "let" => Kind::Let,
                    "return" => Kind::Return,
                    "if" => Kind::If,
                    "else" => Kind::Else,
                    "match" => Kind::Match,
                    "true" => Kind::Bool(true),
                    "false" => Kind::Bool(false),
                    word => Kind::Name(word.into()),
                }
            }
            c if c.is_ascii_digit() => {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                Kind::Number(
                    source[at..i]
                        .parse()
                        .map_err(|_| error(at, "integer is too large"))?,
                )
            }
            _ => return Err(error(at, "unexpected character")),
        };
        tokens.push(Token { kind, at });
    }
    tokens.push(Token {
        kind: Kind::End,
        at: source.len(),
    });
    Ok(tokens)
}

#[derive(Clone, Debug, PartialEq)]
enum Output {
    Text(String),
    Number(i64),
    Bool(bool),
}
#[cfg(test)]
fn parse(source: &str) -> Result<Vec<Output>, String> {
    eval::evaluate(&ir::parse(source)?)
}
fn source_program(
    input: &Path,
    optimize: bool,
) -> Result<(modules::SourceMap, ir::Program), String> {
    let mapped = modules::mapped(input)?;
    let mut program = ir::parse(&mapped.source).map_err(|e| mapped.diagnostic(e))?;
    if optimize {
        ir::optimize(&mut program).map_err(|e| mapped.diagnostic(e))?;
    }
    Ok((mapped, program))
}
fn program(input: &Path) -> Result<ir::Program, String> {
    source_program(input, true).map(|(_, program)| program)
}
fn compile(input: &Path, output: &Path, debug: bool) -> Result<(), String> {
    let (map, program) = source_program(input, !debug)?;
    let source = if debug {
        c_backend::emit_debug(&program, &map)
    } else {
        c_backend::emit(&program)
    };
    driver::native(source, output, debug)
}
fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let input = args
        .next()
        .ok_or_else(|| "usage: fleonc <source.fl> [-o <program>]".to_owned())?;
    if input == "wasm" {
        let source = args.next().ok_or("usage: fleonc wasm <source.fl>")?;
        if args.next().is_some() {
            return Err("usage: fleonc wasm <source.fl>".into());
        }
        let bytes = driver::wasm(c_backend::emit(&program(Path::new(&source))?))?;
        use std::io::Write;
        return std::io::stdout()
            .lock()
            .write_all(&bytes)
            .map_err(|e| e.to_string());
    }
    if input == "eval" {
        let path = args.next().ok_or("usage: fleonc eval <source.fl>")?;
        if args.next().is_some() {
            return Err("usage: fleonc eval <source.fl>".into());
        }
        for value in eval::evaluate(&program(Path::new(&path))?)? {
            match value {
                Output::Number(n) => println!("{n}"),
                Output::Text(s) => println!("{s}"),
                Output::Bool(b) => println!("{b}"),
            }
        }
        return Ok(());
    }
    if (input == "--version" || input == "-V") && args.next().is_none() {
        println!("fleonc {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if (input == "--help" || input == "-h") && args.next().is_none() {
        println!(
            "usage: fleonc <source.fl> [-o <program>]\n\nCompile a Fleon source file for native ARM64 macOS."
        );
        return Ok(());
    }
    let mode = input.to_str();
    let compatibility_runtime = mode == Some("runtime");
    let debug = mode == Some("debug");
    let input = if compatibility_runtime || debug {
        args.next()
            .ok_or("usage: fleonc [debug] <source.fl> [-o <program>]")?
    } else {
        input
    };
    let output = match args.next() {
        Some(flag) if flag == "-o" => args
            .next()
            .ok_or_else(|| "missing path after -o".to_owned())?,
        Some(_) => return Err("usage: fleonc <source.fl> [-o <program>]".into()),
        None => Path::new(&input)
            .with_extension(if cfg!(windows) { "exe" } else { "" })
            .into_os_string(),
    };
    if args.next().is_some() {
        return Err("usage: fleonc <source.fl> [-o <program>]".into());
    }
    if Path::new(&input)
        .extension()
        .and_then(|value| value.to_str())
        != Some("fl")
    {
        return Err("source file must use the `.fl` extension".into());
    }
    if Path::new(&input) == Path::new(&output)
        || Path::new(&output)
            .extension()
            .is_some_and(|ext| ext == "fl")
    {
        return Err("output path must not overwrite the source file".into());
    }
    compile(Path::new(&input), Path::new(&output), debug)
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
    use super::{Output, parse};
    #[test]
    fn accepts_whitespace() {
        assert_eq!(
            parse(" fn main ( ) { print ( \"hi\" ) } ").unwrap(),
            vec![Output::Text("hi".into())]
        );
    }
    #[test]
    fn ignores_line_comments() {
        assert_eq!(
            parse("// note\nfn main() { // value\n print(42) }").unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn locates_unexpected_words() {
        assert_eq!(
            parse("fn main() { hello(\"x\") }").unwrap_err(),
            "at byte 12: expected an assignment or statement, found `hello`"
        );
    }
    #[test]
    fn expects_a_print_expression() {
        assert_eq!(
            parse("fn main() { print() }").unwrap_err(),
            "at byte 18: expected expression"
        );
    }
    #[test]
    fn rejects_an_unterminated_literal() {
        assert_eq!(
            parse("fn main() { print(\"x) }").unwrap_err(),
            "at byte 18: unterminated text literal"
        );
    }
    #[test]
    fn adds_integers() {
        assert_eq!(
            parse("fn main() { print(40 + 2) }").unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn subtracts_integers() {
        assert_eq!(
            parse("fn main() { print(42 - 2) }").unwrap(),
            vec![Output::Number(40)]
        );
    }
    #[test]
    fn calls_integer_function() {
        assert_eq!(
            parse("fn double(value) { return value * 2 } fn main() { print(double(21)) }").unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn uses_function_calls_in_integer_expressions() {
        assert_eq!(
            parse("fn double(value) { return value * 2 } fn main() { print(double(20) + 2) }")
                .unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn rejects_invalid_function_calls() {
        assert!(
            parse("fn double(value) { return value * 2 } fn main() { print(double()) }")
                .unwrap_err()
                .contains("wrong number of arguments")
        );
        assert!(
            parse("fn main() { print(missing(1)) }")
                .unwrap_err()
                .contains("unknown function")
        );
        assert!(
            parse("fn twice(value, value) { return value } fn main() {}")
                .unwrap_err()
                .contains("duplicate parameter")
        );
        assert!(
            parse("fn f() { return 1 } fn f() { return 2 } fn main() {}")
                .unwrap_err()
                .contains("duplicate function")
        );
    }
    #[test]
    fn rejects_malformed_argument_lists() {
        assert!(
            parse("fn f(x: Int) { return x } fn main() { print(f(1,)) }")
                .unwrap_err()
                .contains("expected argument after `,`")
        );
        assert!(
            parse("fn f(x: Int,) { return x } fn main() {}")
                .unwrap_err()
                .contains("expected parameter after `,`")
        );
    }
    #[test]
    fn calls_typed_functions() {
        assert_eq!(parse("fn label(value: Text) -> Text { return value } fn enabled(flag: Bool) -> Bool { return flag } fn double(value: Int) -> Int { return value * 2 } fn main() { print(label(\"ok\")) print(enabled(true)) print(double(21)) }").unwrap(), vec![Output::Text("ok".into()), Output::Bool(true), Output::Number(42)]);
    }
    #[test]
    fn rejects_function_type_errors() {
        assert!(
            parse("fn f(x: Int) -> Int { return x } fn main() { print(f(true)) }")
                .unwrap_err()
                .contains("expected Int argument")
        );
        assert!(
            parse("fn f(x: Bool) -> Int { return x } fn main() { print(f(true)) }")
                .unwrap_err()
                .contains("expected Int return value")
        );
    }
    #[test]
    fn rejects_malformed_function_bodies() {
        assert!(
            parse("fn f(x: Int) { x } fn main() {}")
                .unwrap_err()
                .contains("expected an assignment or statement, found `x`")
        );
        assert!(
            parse("fn f(x: Int) { return x")
                .unwrap_err()
                .contains("expected `}`")
        );
    }
    #[test]
    fn accepts_negative_integers() {
        assert_eq!(
            parse("fn main() { print(-42) }").unwrap(),
            vec![Output::Number(-42)]
        );
    }
    #[test]
    fn multiplies_integers() {
        assert_eq!(
            parse("fn main() { print(6 * 7) }").unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn groups_integers() {
        assert_eq!(
            parse("fn main() { print((40 + 2)) }").unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn chains_named_arithmetic_and_compares_calls() {
        let source =
            "fn id(x) { return x } fn main() { let n = 20 print(n - 4 * 2 - 3) print(id(9) >= 8) }";
        assert_eq!(
            parse(source).unwrap(),
            vec![Output::Number(9), Output::Bool(true)]
        );
    }
    #[test]
    fn multiplication_has_precedence() {
        assert_eq!(
            parse("fn main() { print(2 + 3 * 4) }").unwrap(),
            vec![Output::Number(14)]
        );
    }
    #[test]
    fn divides_integers() {
        assert_eq!(
            parse("fn main() { print(84 / 2) }").unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn rejects_zero_divisor() {
        assert!(
            parse("fn main() { print(1 / 0) }")
                .unwrap_err()
                .contains("division by zero")
        );
    }
    #[test]
    fn prints_booleans() {
        assert_eq!(
            parse("fn main() { print(true) print(false) }").unwrap(),
            vec![Output::Bool(true), Output::Bool(false)]
        );
    }
    #[test]
    fn compares_booleans() {
        assert_eq!(
            parse("fn main() { print(true == false) print(true != false) }").unwrap(),
            vec![Output::Bool(false), Output::Bool(true)]
        );
    }
    #[test]
    fn compares_text() {
        assert_eq!(
            parse("fn main() { print(\"a\" == \"a\") print(\"a\" != \"b\") }").unwrap(),
            vec![Output::Bool(true), Output::Bool(true)]
        );
    }
    #[test]
    fn compares_named_values() {
        assert_eq!(parse("fn main() { let message = \"hi\" let enabled = true print(message == \"hi\") print(enabled != false) }").unwrap(), vec![Output::Bool(true), Output::Bool(true)]);
    }
    #[test]
    fn compares_named_integers_by_order() {
        assert_eq!(
            parse("fn main() { let score = 84 print(score >= 75) }").unwrap(),
            vec![Output::Bool(true)]
        );
    }
    #[test]
    fn negates_booleans() {
        assert_eq!(
            parse("fn main() { print(!false) }").unwrap(),
            vec![Output::Bool(true)]
        );
    }
    #[test]
    fn compares_integers_for_equality() {
        assert_eq!(
            parse("fn main() { print(42 == 42) print(42 == 7) }").unwrap(),
            vec![Output::Bool(true), Output::Bool(false)]
        );
    }
    #[test]
    fn compares_integers_for_inequality() {
        assert_eq!(
            parse("fn main() { print(42 != 7) }").unwrap(),
            vec![Output::Bool(true)]
        );
    }
    #[test]
    fn compares_integer_order() {
        assert_eq!(
            parse("fn main() { print(2 < 3) print(3 > 2) }").unwrap(),
            vec![Output::Bool(true), Output::Bool(true)]
        );
    }
    #[test]
    fn compares_integers_inclusively() {
        assert_eq!(
            parse("fn main() { print(2 <= 2) print(3 >= 2) }").unwrap(),
            vec![Output::Bool(true), Output::Bool(true)]
        );
    }
    #[test]
    fn selects_a_boolean_branch() {
        assert_eq!(
            parse("fn main() { if false { print(1) } else { print(2) } }").unwrap(),
            vec![Output::Number(2)]
        );
    }
    #[test]
    fn selects_a_multi_statement_branch() {
        assert_eq!(
            parse("fn main() { if true { print(1) print(2) } else { print(3) } }").unwrap(),
            vec![Output::Number(1), Output::Number(2)]
        );
    }
    #[test]
    fn selects_else_if_branch() {
        assert_eq!(
            parse(
                "fn main() { if false { print(1) } else if true { print(2) } else { print(3) } }"
            )
            .unwrap(),
            vec![Output::Number(2)]
        );
    }
    #[test]
    fn parentheses_override_precedence() {
        assert_eq!(
            parse("fn main() { print((2 + 3) * 4) }").unwrap(),
            vec![Output::Number(20)]
        );
    }
    #[test]
    fn accepts_multiple_statements() {
        assert_eq!(
            parse("fn main() { print(1) print(2) }").unwrap(),
            vec![Output::Number(1), Output::Number(2)]
        );
    }
    #[test]
    fn accepts_optional_semicolons() {
        assert_eq!(
            parse("fn main() { print(1); print(2); }").unwrap(),
            vec![Output::Number(1), Output::Number(2)]
        );
    }
    #[test]
    fn prints_a_named_integer() {
        assert_eq!(
            parse("fn main() { let answer = 40 + 2 print(answer) }").unwrap(),
            vec![Output::Number(42)]
        );
    }
    #[test]
    fn rejects_redefined_bindings() {
        assert!(
            parse("fn main() { let value = 1 let value = 2 }")
                .unwrap_err()
                .contains("already defined")
        );
    }
}
