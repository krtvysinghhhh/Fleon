mod modules;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod portable;
mod runtime;
mod wasm;
use std::{
    collections::HashMap,
    env,
    path::Path,
    process::{Command, ExitCode},
};

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Fn,
    Main,
    Return,
    Print,
    LParen,
    RParen,
    LBrace,
    RBrace,
    Comma,
    Colon,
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
    And,
    Or,
    Let,
    If,
    Else,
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
            b'&' | b'|' if bytes.get(i + 1) == Some(&bytes[i]) => {
                i += 2;
                if bytes[at] == b'&' {
                    Kind::And
                } else {
                    Kind::Or
                }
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
                } else {
                    Kind::Equal
                }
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
                    "main" => Kind::Main,
                    "print" => Kind::Print,
                    "let" => Kind::Let,
                    "return" => Kind::Return,
                    "if" => Kind::If,
                    "else" => Kind::Else,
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

struct Parser {
    call_depth: usize,
    tokens: Vec<Token>,
    current: usize,
    names: HashMap<String, Output>,
    functions: HashMap<String, Function>,
}
#[derive(Clone)]
struct Function {
    params: Vec<(String, Type)>,
    returns: Type,
    body: Vec<Token>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Type {
    Int,
    Bool,
    Text,
}
impl Type {
    fn of(value: &Output) -> Self {
        match value {
            Output::Number(_) => Self::Int,
            Output::Bool(_) => Self::Bool,
            Output::Text(_) => Self::Text,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Int => "Int",
            Self::Bool => "Bool",
            Self::Text => "Text",
        }
    }
}
impl Parser {
    fn type_name(&mut self) -> Result<Type, String> {
        let token = &self.tokens[self.current];
        let Kind::Name(name) = &token.kind else {
            return Err(error(token.at, "expected type name"));
        };
        let result = match name.as_str() {
            "Int" => Type::Int,
            "Bool" => Type::Bool,
            "Text" => Type::Text,
            _ => return Err(error(token.at, "unknown type")),
        };
        self.current += 1;
        Ok(result)
    }
    fn take(&mut self, expected: Kind, name: &str) -> Result<(), String> {
        let token = &self.tokens[self.current];
        if std::mem::discriminant(&token.kind) != std::mem::discriminant(&expected) {
            return Err(error(token.at, &format!("expected {name}")));
        }
        self.current += 1;
        Ok(())
    }
    fn atom(&mut self) -> Result<i64, String> {
        let token = &self.tokens[self.current];
        match &token.kind {
            Kind::Plus => {
                self.current += 1;
                self.atom()
            }
            Kind::Minus => {
                self.current += 1;
                let at = self.tokens[self.current].at;
                self.atom()?
                    .checked_neg()
                    .ok_or_else(|| error(at, "integer negation overflow"))
            }
            Kind::LParen => {
                self.current += 1;
                let output = self.integer()?;
                self.take(Kind::RParen, "`)`")?;
                Ok(output)
            }
            Kind::Number(number) => {
                self.current += 1;
                Ok(*number)
            }
            Kind::Name(name) => {
                let at = token.at;
                let name = name.clone();
                self.current += 1;
                if matches!(self.tokens[self.current].kind, Kind::LParen) {
                    let Output::Number(value) = self.call(at, name)? else {
                        return Err(error(at, "expected integer"));
                    };
                    return Ok(value);
                }
                match self.names.get(&name) {
                    Some(Output::Number(value)) => Ok(*value),
                    Some(_) => Err(error(token.at, "expected integer")),
                    None => Err(error(token.at, &format!("unknown name `{name}`"))),
                }
            }
            _ => Err(error(token.at, "expected integer")),
        }
    }
    fn integer(&mut self) -> Result<i64, String> {
        let value = self.atom()?;
        self.integer_from(value)
    }
    fn product_from(&mut self, mut total: i64) -> Result<i64, String> {
        while matches!(self.tokens[self.current].kind, Kind::Star | Kind::Slash) {
            let divide = matches!(self.tokens[self.current].kind, Kind::Slash);
            self.current += 1;
            let at = self.tokens[self.current].at;
            let value = self.atom()?;
            total = if divide {
                total
                    .checked_div(value)
                    .ok_or_else(|| error(at, "integer division overflow or division by zero"))?
            } else {
                total
                    .checked_mul(value)
                    .ok_or_else(|| error(at, "integer multiplication overflow"))?
            };
        }
        Ok(total)
    }
    fn integer_from(&mut self, first: i64) -> Result<i64, String> {
        let mut total = self.product_from(first)?;
        while matches!(self.tokens[self.current].kind, Kind::Plus | Kind::Minus) {
            let minus = matches!(self.tokens[self.current].kind, Kind::Minus);
            self.current += 1;
            let at = self.tokens[self.current].at;
            let first = self.atom()?;
            let value = self.product_from(first)?;
            total = if minus {
                total.checked_sub(value)
            } else {
                total.checked_add(value)
            }
            .ok_or_else(|| error(at, "integer overflow"))?;
        }
        Ok(total)
    }
    fn call(&mut self, at: usize, name: String) -> Result<Output, String> {
        self.take(Kind::LParen, "`(`")?;
        let mut args = vec![];
        while !matches!(self.tokens[self.current].kind, Kind::RParen | Kind::End) {
            args.push(self.value()?);
            if !matches!(self.tokens[self.current].kind, Kind::RParen) {
                self.take(Kind::Comma, "`,`")?;
                if matches!(self.tokens[self.current].kind, Kind::RParen) {
                    return Err(error(
                        self.tokens[self.current].at,
                        "expected argument after `,`",
                    ));
                }
            }
        }
        self.take(Kind::RParen, "`)`")?;
        let function = self
            .functions
            .get(&name)
            .cloned()
            .ok_or_else(|| error(at, &format!("unknown function `{name}`")))?;
        if args.len() != function.params.len() {
            return Err(error(at, "wrong number of arguments"));
        }
        for ((_, expected), actual) in function.params.iter().zip(&args) {
            if Type::of(actual) != *expected {
                return Err(error(
                    at,
                    &format!("expected {} argument", expected.label()),
                ));
            }
        }
        let mut call = Parser {
            call_depth: self.call_depth + 1,
            tokens: function.body,
            current: 0,
            names: function
                .params
                .into_iter()
                .map(|(name, _)| name)
                .zip(args)
                .collect(),
            functions: self.functions.clone(),
        };
        if call.call_depth > 64 {
            return Err(error(at, "compile-time call depth exceeded"));
        }
        let value = call
            .return_block()?
            .ok_or_else(|| error(at, "expected return on selected path"))?;
        if Type::of(&value) != function.returns {
            return Err(error(
                at,
                &format!("expected {} return value", function.returns.label()),
            ));
        }
        call.take(Kind::End, "end of function")?;
        Ok(value)
    }
    fn value(&mut self) -> Result<Output, String> {
        if matches!(self.tokens[self.current].kind, Kind::Bang) {
            self.current += 1;
            let Output::Bool(value) = self.value()? else {
                return Err(error(
                    self.tokens[self.current].at,
                    "expected boolean after `!`",
                ));
            };
            return Ok(Output::Bool(!value));
        }
        if let Kind::Name(name) = &self.tokens[self.current].kind {
            let at = self.tokens[self.current].at;
            let name = name.clone();
            self.current += 1;
            let value = if matches!(self.tokens[self.current].kind, Kind::LParen) {
                self.call(at, name)?
            } else {
                self.names
                    .get(&name)
                    .cloned()
                    .ok_or_else(|| error(at, &format!("unknown name `{name}`")))?
            };
            let value = match value {
                Output::Number(n) => Output::Number(self.integer_from(n)?),
                other => other,
            };
            if matches!(
                self.tokens[self.current].kind,
                Kind::EqualEqual | Kind::BangEqual
            ) {
                let unequal = matches!(self.tokens[self.current].kind, Kind::BangEqual);
                self.current += 1;
                let right = self.value()?;
                return Ok(Output::Bool((value == right) != unequal));
            }
            if matches!(
                self.tokens[self.current].kind,
                Kind::Less | Kind::Greater | Kind::LessEqual | Kind::GreaterEqual
            ) {
                let Output::Number(left) = value else {
                    return Err(error(at, "ordered comparisons require integers"));
                };
                let less = matches!(self.tokens[self.current].kind, Kind::Less);
                let greater = matches!(self.tokens[self.current].kind, Kind::Greater);
                let less_equal = matches!(self.tokens[self.current].kind, Kind::LessEqual);
                self.current += 1;
                let right = self.integer()?;
                return Ok(Output::Bool(if less {
                    left < right
                } else if greater {
                    left > right
                } else if less_equal {
                    left <= right
                } else {
                    left >= right
                }));
            }
            return Ok(value);
        }
        if let Kind::Text(text) = &self.tokens[self.current].kind {
            let text = text.clone();
            self.current += 1;
            if matches!(
                self.tokens[self.current].kind,
                Kind::EqualEqual | Kind::BangEqual
            ) {
                let unequal = matches!(self.tokens[self.current].kind, Kind::BangEqual);
                self.current += 1;
                let token = &self.tokens[self.current];
                let Kind::Text(right) = &token.kind else {
                    return Err(error(token.at, "expected text after comparison"));
                };
                let equal = text == *right;
                self.current += 1;
                Ok(Output::Bool(equal != unequal))
            } else {
                Ok(Output::Text(text))
            }
        } else if let Kind::Bool(value) = self.tokens[self.current].kind {
            self.current += 1;
            if matches!(
                self.tokens[self.current].kind,
                Kind::EqualEqual | Kind::BangEqual
            ) {
                let unequal = matches!(self.tokens[self.current].kind, Kind::BangEqual);
                self.current += 1;
                let token = &self.tokens[self.current];
                let Kind::Bool(right) = token.kind else {
                    return Err(error(token.at, "expected boolean after comparison"));
                };
                self.current += 1;
                Ok(Output::Bool((value == right) != unequal))
            } else {
                Ok(Output::Bool(value))
            }
        } else {
            let left = self.integer()?;
            if matches!(
                self.tokens[self.current].kind,
                Kind::EqualEqual
                    | Kind::BangEqual
                    | Kind::Less
                    | Kind::Greater
                    | Kind::LessEqual
                    | Kind::GreaterEqual
            ) {
                let unequal = matches!(self.tokens[self.current].kind, Kind::BangEqual);
                let less = matches!(self.tokens[self.current].kind, Kind::Less);
                let greater = matches!(self.tokens[self.current].kind, Kind::Greater);
                let less_equal = matches!(self.tokens[self.current].kind, Kind::LessEqual);
                let greater_equal = matches!(self.tokens[self.current].kind, Kind::GreaterEqual);
                self.current += 1;
                let right = self.integer()?;
                Ok(Output::Bool(if less_equal {
                    left <= right
                } else if greater_equal {
                    left >= right
                } else if less {
                    left < right
                } else if greater {
                    left > right
                } else {
                    (left == right) != unequal
                }))
            } else {
                Ok(Output::Number(left))
            }
        }
    }
    fn return_block(&mut self) -> Result<Option<Output>, String> {
        let outer = self.names.clone();
        let mut result = None;
        while !matches!(self.tokens[self.current].kind, Kind::RBrace | Kind::End) {
            let next = match self.tokens[self.current].kind {
                Kind::Let => {
                    self.statement()?;
                    None
                }
                Kind::Return => {
                    self.current += 1;
                    Some(self.value()?)
                }
                Kind::If => {
                    self.current += 1;
                    let Output::Bool(test) = self.value()? else {
                        return Err(error(
                            self.tokens[self.current].at,
                            "expected boolean condition",
                        ));
                    };
                    self.take(Kind::LBrace, "`{`")?;
                    let yes = self.return_block()?;
                    self.take(Kind::RBrace, "`}`")?;
                    let no = if self.tokens[self.current].kind == Kind::Else {
                        self.current += 1;
                        self.take(Kind::LBrace, "`{`")?;
                        let no = self.return_block()?;
                        self.take(Kind::RBrace, "`}`")?;
                        no
                    } else {
                        None
                    };
                    if test { yes } else { no }
                }
                _ => {
                    return Err(error(
                        self.tokens[self.current].at,
                        "expected binding, conditional or return",
                    ));
                }
            };
            result = result.or(next);
        }
        self.names = outer;
        Ok(result)
    }
    fn block(&mut self) -> Result<Vec<Output>, String> {
        let outer = self.names.clone();
        self.take(Kind::LBrace, "`{`")?;
        let mut output = vec![];
        while !matches!(self.tokens[self.current].kind, Kind::RBrace) {
            output.extend(self.statement()?);
        }
        self.take(Kind::RBrace, "`}`")?;
        self.names = outer;
        Ok(output)
    }
    fn statement(&mut self) -> Result<Vec<Output>, String> {
        if matches!(self.tokens[self.current].kind, Kind::If) {
            self.current += 1;
            let Output::Bool(condition) = self.value()? else {
                return Err(error(
                    self.tokens[self.current].at,
                    "expected boolean condition",
                ));
            };
            let then_output = self.block()?;
            let else_output = if matches!(self.tokens[self.current].kind, Kind::Else) {
                self.current += 1;
                if matches!(self.tokens[self.current].kind, Kind::If) {
                    self.statement()?
                } else {
                    self.block()?
                }
            } else {
                vec![]
            };
            return Ok(if condition { then_output } else { else_output });
        }
        if matches!(self.tokens[self.current].kind, Kind::Let) {
            self.current += 1;
            let token = &self.tokens[self.current];
            let Kind::Name(name) = &token.kind else {
                return Err(error(token.at, "expected name after `let`"));
            };
            let name = name.clone();
            self.current += 1;
            if self.names.contains_key(&name) {
                return Err(error(
                    token.at,
                    &format!("name `{name}` is already defined"),
                ));
            }
            self.take(Kind::Equal, "`=`")?;
            let value = self.value()?;
            self.names.insert(name, value);
            return Ok(vec![]);
        }
        self.take(Kind::Print, "`print`")?;
        self.take(Kind::LParen, "`(`")?;
        let output = self.value()?;
        self.take(Kind::RParen, "`)`")?;
        Ok(vec![output])
    }
    fn program(&mut self) -> Result<Vec<Output>, String> {
        while matches!(self.tokens[self.current].kind, Kind::Fn)
            && !matches!(self.tokens[self.current + 1].kind, Kind::Main)
        {
            self.current += 1;
            let Kind::Name(name) = &self.tokens[self.current].kind else {
                return Err(error(
                    self.tokens[self.current].at,
                    "expected function name",
                ));
            };
            let name = name.clone();
            self.current += 1;
            self.take(Kind::LParen, "`(`")?;
            let mut params = vec![];
            while !matches!(self.tokens[self.current].kind, Kind::RParen | Kind::End) {
                let Kind::Name(param) = &self.tokens[self.current].kind else {
                    return Err(error(
                        self.tokens[self.current].at,
                        "expected parameter name",
                    ));
                };
                if params
                    .iter()
                    .any(|(name, _): &(String, Type)| name == param)
                {
                    return Err(error(
                        self.tokens[self.current].at,
                        &format!("duplicate parameter `{param}`"),
                    ));
                }
                let param = param.clone();
                self.current += 1;
                let ty = if matches!(self.tokens[self.current].kind, Kind::Colon) {
                    self.current += 1;
                    self.type_name()?
                } else {
                    Type::Int
                };
                params.push((param, ty));
                if !matches!(self.tokens[self.current].kind, Kind::RParen) {
                    self.take(Kind::Comma, "`,`")?;
                    if matches!(self.tokens[self.current].kind, Kind::RParen) {
                        return Err(error(
                            self.tokens[self.current].at,
                            "expected parameter after `,`",
                        ));
                    }
                }
            }
            self.take(Kind::RParen, "`)`")?;
            let returns = if matches!(self.tokens[self.current].kind, Kind::Arrow) {
                self.current += 1;
                self.type_name()?
            } else {
                Type::Int
            };
            self.take(Kind::LBrace, "`{`")?;
            let start = self.current;
            let mut depth = 0;
            while self.tokens[self.current].kind != Kind::End {
                match self.tokens[self.current].kind {
                    Kind::LBrace => depth += 1,
                    Kind::RBrace if depth == 0 => break,
                    Kind::RBrace => depth -= 1,
                    _ => {}
                }
                self.current += 1;
            }
            if !self.tokens[start..self.current]
                .iter()
                .any(|t| t.kind == Kind::Return)
            {
                return Err(error(
                    self.tokens[start].at,
                    "expected `return` in function body",
                ));
            }
            if matches!(self.tokens[self.current].kind, Kind::End) {
                return Err(error(self.tokens[self.current].at, "expected `}`"));
            }
            let mut body = self.tokens[start..self.current]
                .iter()
                .map(|t| Token {
                    kind: t.kind.clone(),
                    at: t.at,
                })
                .collect::<Vec<_>>();
            body.push(Token {
                kind: Kind::End,
                at: self.tokens[self.current].at,
            });
            self.take(Kind::RBrace, "`}`")?;
            if self.functions.contains_key(&name) {
                return Err(error(
                    self.tokens[self.current].at,
                    &format!("duplicate function `{name}`"),
                ));
            }
            self.functions.insert(
                name,
                Function {
                    params,
                    returns,
                    body,
                },
            );
        }
        self.take(Kind::Fn, "`fn`")?;
        self.take(Kind::Main, "`main`")?;
        self.take(Kind::LParen, "`(`")?;
        self.take(Kind::RParen, "`)`")?;
        let output = self.block()?;
        self.take(Kind::End, "end of file")?;
        Ok(output)
    }
}
#[derive(Clone, Debug, PartialEq)]
enum Output {
    Text(String),
    Number(i64),
    Bool(bool),
}
fn parse(source: &str) -> Result<Vec<Output>, String> {
    Parser {
        call_depth: 0,
        tokens: lex(source)?,
        current: 0,
        names: HashMap::new(),
        functions: HashMap::new(),
    }
    .program()
}
fn arm64_source(program: Vec<Output>) -> String {
    use std::fmt::Write;
    let mut code = String::from(
        ".text\n.p2align 2\n.globl _main\n_main:\nstp x29, x30, [sp, #-16]!\nmov x29, sp\n",
    );
    let mut data = String::from(".section __TEXT,__const\n");
    let mut labels = HashMap::new();
    for value in program {
        let text = match value {
            Output::Text(s) => s,
            Output::Number(n) => n.to_string(),
            Output::Bool(b) => b.to_string(),
        };
        let i = labels.len();
        let label = labels.get(&text).copied().unwrap_or(i);
        writeln!(
            code,
            "adrp x0, Lstr{label}@PAGE\nadd x0, x0, Lstr{label}@PAGEOFF\nbl _puts"
        )
        .unwrap();
        if label != i {
            continue;
        }
        writeln!(data, "Lstr{i}:").unwrap();
        for part in text.as_bytes().chunks(32) {
            data.push_str(".byte ");
            for byte in part {
                write!(data, "{byte},").unwrap();
            }
            data.pop();
            data.push('\n');
        }
        data.push_str(".byte 0\n");
        labels.insert(text, i);
    }
    code.push_str("mov w0, #0\nldp x29, x30, [sp], #16\nret\n");
    code.push_str(&data);
    code
}
fn compile(input: &Path, output: &Path, runtime: bool) -> Result<(), String> {
    use std::{io::Write, process::Stdio};
    let source = modules::load(input)?;
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if !runtime {
        return portable::compile(parse(&source)?, output);
    }
    if runtime && !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return Err("runtime mode requires ARM64 macOS".into());
    }
    let asm = if runtime {
        runtime::assembly(&source)?
    } else {
        arm64_source(parse(&source)?)
    };
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = parent.join(format!(".fleon-build-{}", std::process::id()));
    std::fs::create_dir(&dir).map_err(|e| format!("cannot stage output: {e}"))?;
    let result = (|| {
        let staged = dir.join("program");
        let mut command = Command::new("clang");
        command.args(["-arch", "arm64", "-x", "assembler", "-"]);
        if runtime {
            let io = dir.join("io.c");
            std::fs::write(&io, include_bytes!("io.c")).map_err(|e| e.to_string())?;
            command.args(["-x", "c", "-O2"]).arg(io);
        }
        let mut child = command
            .arg("-o")
            .arg(&staged)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not run clang: {e}"))?;
        let sent = child.stdin.take().unwrap().write_all(asm.as_bytes());
        let status = child.wait().map_err(|e| e.to_string())?;
        sent.map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("clang could not produce an executable".into());
        }
        std::fs::rename(staged, output).map_err(|e| e.to_string())
    })();
    let _ = std::fs::remove_dir_all(dir);
    result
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
        let bytes = wasm::emit(parse(&modules::load(Path::new(&source))?)?)?;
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
        for value in parse(&modules::load(Path::new(&path))?)? {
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
    let runtime = input == "runtime";
    let input = if runtime {
        args.next()
            .ok_or("usage: fleonc runtime <source.fl> [-o <program>]")?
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
    compile(Path::new(&input), Path::new(&output), runtime)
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
            "at byte 12: expected `print`"
        );
    }
    #[test]
    fn expects_a_text_literal() {
        assert_eq!(
            parse("fn main() { print() }").unwrap_err(),
            "at byte 18: expected integer"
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
                .contains("expected `return`")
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
