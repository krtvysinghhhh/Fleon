use std::{
    env, fs,
    path::Path,
    process::{Command, ExitCode},
};

#[derive(Debug, PartialEq)]
enum Kind {
    Fn,
    Main,
    Print,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Plus,
    Text(String),
    Number(i64),
    End,
}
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
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let at = i;
        let kind = match bytes[i] {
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
            b'}' => {
                i += 1;
                Kind::RBrace
            }
            b'+' => {
                i += 1;
                Kind::Plus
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
                    "main" => Kind::Main,
                    "print" => Kind::Print,
                    word => return Err(error(at, &format!("unsupported word `{word}`"))),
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

struct Parser {
    tokens: Vec<Token>,
    current: usize,
}
impl Parser {
    fn take(&mut self, expected: Kind, name: &str) -> Result<(), String> {
        let token = &self.tokens[self.current];
        if std::mem::discriminant(&token.kind) != std::mem::discriminant(&expected) {
            return Err(error(token.at, &format!("expected {name}")));
        }
        self.current += 1;
        Ok(())
    }
    fn value(&mut self) -> Result<Output, String> {
        let token = &self.tokens[self.current];
        match &token.kind {
            Kind::Text(text) => {
                self.current += 1;
                Ok(Output::Text(text.clone()))
            }
            Kind::Number(number) => {
                self.current += 1;
                let mut total = *number;
                while matches!(self.tokens[self.current].kind, Kind::Plus) {
                    self.current += 1;
                    let token = &self.tokens[self.current];
                    let Kind::Number(value) = token.kind else {
                        return Err(error(token.at, "expected integer after `+`"));
                    };
                    total = total
                        .checked_add(value)
                        .ok_or_else(|| error(token.at, "integer addition overflow"))?;
                    self.current += 1;
                }
                Ok(Output::Number(total))
            }
            _ => Err(error(token.at, "expected text or integer in print")),
        }
    }
    fn statement(&mut self) -> Result<Output, String> {
        self.take(Kind::Print, "`print`")?;
        self.take(Kind::LParen, "`(`")?;
        let output = self.value()?;
        self.take(Kind::RParen, "`)`")?;
        Ok(output)
    }
    fn program(&mut self) -> Result<Vec<Output>, String> {
        self.take(Kind::Fn, "`fn`")?;
        self.take(Kind::Main, "`main`")?;
        self.take(Kind::LParen, "`(`")?;
        self.take(Kind::RParen, "`)`")?;
        self.take(Kind::LBrace, "`{`")?;
        let mut output = vec![];
        while !matches!(self.tokens[self.current].kind, Kind::RBrace) {
            output.push(self.statement()?);
        }
        self.take(Kind::RBrace, "`}`")?;
        self.take(Kind::End, "end of file")?;
        Ok(output)
    }
}
#[derive(Debug, PartialEq)]
enum Output {
    Text(String),
    Number(i64),
}
fn parse(source: &str) -> Result<Vec<Output>, String> {
    Parser {
        tokens: lex(source)?,
        current: 0,
    }
    .program()
}
fn c_source(output: Vec<Output>) -> String {
    let body = output
        .into_iter()
        .map(|item| match item {
            Output::Text(text) => format!("puts(\"{text}\");"),
            Output::Number(number) => format!("printf(\"%lld\\n\", (long long){number});"),
        })
        .collect::<String>();
    format!("#include <stdio.h>\nint main(void) {{ {body} }}\n")
}
fn compile(input: &Path, output: &Path) -> Result<(), String> {
    let program = parse(
        &fs::read_to_string(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?,
    )?;
    let c = output.with_extension("fleon.c");
    fs::write(&c, c_source(program)).map_err(|e| format!("cannot write {}: {e}", c.display()))?;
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
    let input = args
        .next()
        .ok_or_else(|| "usage: fleonc <source.fl> [-o <program>]".to_owned())?;
    let output = match args.next() {
        Some(flag) if flag == "-o" => args
            .next()
            .ok_or_else(|| "missing path after -o".to_owned())?,
        Some(_) => return Err("usage: fleonc <source.fl> [-o <program>]".into()),
        None => Path::new(&input).with_extension("").into_os_string(),
    };
    if args.next().is_some() {
        return Err("usage: fleonc <source.fl> [-o <program>]".into());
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
    use super::{Output, parse};
    #[test]
    fn accepts_whitespace() {
        assert_eq!(
            parse(" fn main ( ) { print ( \"hi\" ) } ").unwrap(),
            vec![Output::Text("hi".into())]
        );
    }
    #[test]
    fn locates_unexpected_words() {
        assert_eq!(
            parse("fn main() { hello(\"x\") }").unwrap_err(),
            "at byte 12: unsupported word `hello`"
        );
    }
    #[test]
    fn expects_a_text_literal() {
        assert_eq!(
            parse("fn main() { print() }").unwrap_err(),
            "at byte 18: expected text or integer in print"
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
    fn accepts_multiple_statements() {
        assert_eq!(
            parse("fn main() { print(1) print(2) }").unwrap(),
            vec![Output::Number(1), Output::Number(2)]
        );
    }
}
