use super::{Kind, Token, Type, error, lex};
use std::{collections::HashMap, fmt::Write};

type Result<T> = std::result::Result<T, String>;
struct Cursor<'a> {
    tokens: &'a [Token],
    i: usize,
}
impl Cursor<'_> {
    fn kind(&self) -> &Kind {
        &self.tokens[self.i].kind
    }
    fn err(&self, msg: &str) -> String {
        error(self.tokens[self.i].at, msg)
    }
    fn eat(&mut self, k: &Kind) -> bool {
        if self.kind() == k {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, k: Kind) -> Result<()> {
        if self.eat(&k) {
            Ok(())
        } else {
            Err(self.err(&format!("expected {k:?}")))
        }
    }
    fn name(&mut self) -> Result<String> {
        if let Kind::Name(n) = self.kind() {
            let n = n.clone();
            self.i += 1;
            Ok(n)
        } else {
            Err(self.err("expected name"))
        }
    }
    fn ty(&mut self) -> Result<Type> {
        let at = self.tokens[self.i].at;
        match self.name()?.as_str() {
            "Int" => Ok(Type::Int),
            "Bool" => Ok(Type::Bool),
            "Text" => Ok(Type::Text),
            _ => Err(error(at, "unknown type")),
        }
    }
}
struct Func {
    name: String,
    params: Vec<(String, Type)>,
    ret: Type,
    body: usize,
}
struct Emit<'a> {
    c: Cursor<'a>,
    funcs: &'a HashMap<String, Func>,
    locals: HashMap<String, (usize, Type, bool)>,
    code: String,
    data: String,
    label: usize,
    slots: usize,
    ret: Type,
    main: bool,
    loops: Vec<usize>,
    nesting: usize,
}
impl Emit<'_> {
    fn line(&mut self, s: impl AsRef<str>) {
        writeln!(self.code, "{}", s.as_ref()).unwrap();
    }
    fn id(&mut self) -> usize {
        self.label += 1;
        self.label
    }
    fn push(&mut self) {
        self.line("str x0,[sp,#-16]!");
    }
    fn slot(&mut self, n: usize) {
        self.line(format!("mov x9,#{}\nsub x9,x29,x9", n * 8));
    }
    fn bind(&mut self, n: String, t: Type, mutable: bool) -> Result<()> {
        if self.locals.contains_key(&n) {
            return Err(self.c.err("duplicate local"));
        }
        self.slots += 1;
        if self.slots > 4095 {
            return Err(self.c.err("too many local bindings"));
        }
        self.slot(self.slots);
        self.line("str x0,[x9]");
        self.locals.insert(n, (self.slots, t, mutable));
        Ok(())
    }
    fn expect(&self, got: Type, want: Type) -> Result<()> {
        if got == want {
            Ok(())
        } else {
            Err(self
                .c
                .err(&format!("expected {}, found {}", want.label(), got.label())))
        }
    }
    fn expr(&mut self, min: u8) -> Result<Type> {
        self.enter()?;
        let result = self.expression(min);
        self.nesting -= 1;
        result
    }
    fn enter(&mut self) -> Result<()> {
        if self.nesting >= 96 {
            return Err(self.c.err("runtime parser nesting limit exceeded"));
        }
        self.nesting += 1;
        Ok(())
    }
    fn expression(&mut self, min: u8) -> Result<Type> {
        let k = self.c.kind().clone();
        if k == Kind::End {
            return Err(self.c.err("expected expression"));
        }
        self.c.i += 1;
        let mut t = match k {
            Kind::Number(n) => {
                let bits = n as u64;
                self.line(format!("movz x0,#{}", bits & 65535));
                for shift in [16, 32, 48] {
                    self.line(format!("movk x0,#{},lsl #{shift}", (bits >> shift) & 65535));
                }
                Type::Int
            }
            Kind::Bool(b) => {
                self.line(format!("mov x0,#{}", b as u8));
                Type::Bool
            }
            Kind::Text(s) => {
                if s.contains('\0') {
                    return Err(self.c.err("embedded NUL in runtime text"));
                }
                let id = self.id();
                writeln!(self.data, "Ltext{id}:").unwrap();
                for b in s.bytes() {
                    writeln!(self.data, ".byte {b}").unwrap()
                }
                self.data.push_str(".byte 0\n");
                self.line(format!(
                    "adrp x0,Ltext{id}@PAGE\nadd x0,x0,Ltext{id}@PAGEOFF"
                ));
                Type::Text
            }
            Kind::LParen => {
                let t = self.expr(0)?;
                self.c.need(Kind::RParen)?;
                t
            }
            Kind::Minus | Kind::Plus | Kind::Bang => {
                let t = self.expr(6)?;
                self.expect(
                    t,
                    if k == Kind::Bang {
                        Type::Bool
                    } else {
                        Type::Int
                    },
                )?;
                match k {
                    Kind::Minus => self.line("negs x0,x0\nb.vs Lfault"),
                    Kind::Bang => self.line("eor x0,x0,#1"),
                    _ => {}
                }
                t
            }
            Kind::Name(n) if self.c.eat(&Kind::LParen) => {
                if n == "argInt" {
                    let t = self.expr(0)?;
                    self.expect(t, Type::Int)?;
                    self.c.need(Kind::RParen)?;
                    self.line("bl _fleon_arg_int");
                    Type::Int
                } else if matches!(n.as_str(), "readInt" | "argc") {
                    self.c.need(Kind::RParen)?;
                    self.line(if n == "argc" {
                        "bl _fleon_argc"
                    } else {
                        "bl _fleon_read_int"
                    });
                    Type::Int
                } else {
                    let f = self
                        .funcs
                        .get(&n)
                        .filter(|_| n != "main")
                        .ok_or_else(|| self.c.err(&format!("unknown function `{n}`")))?;
                    for (i, (_, want)) in f.params.iter().enumerate() {
                        if i > 0 {
                            self.c.need(Kind::Comma)?
                        }
                        let got = self.expr(0)?;
                        self.expect(got, *want)?;
                        self.push();
                    }
                    self.c.need(Kind::RParen)?;
                    for i in (0..f.params.len()).rev() {
                        self.line(format!("ldr x{i},[sp],#16"))
                    }
                    self.line(format!("bl Lfn_{n}"));
                    f.ret
                }
            }
            Kind::Name(n) => {
                let &(slot, t, _) = self
                    .locals
                    .get(&n)
                    .ok_or_else(|| self.c.err(&format!("unknown name `{n}`")))?;
                self.slot(slot);
                self.line("ldr x0,[x9]");
                t
            }
            _ => return Err(error(self.c.tokens[self.c.i - 1].at, "expected expression")),
        };
        loop {
            let op = self.c.kind().clone();
            let p = match op {
                Kind::Or => 1,
                Kind::And => 2,
                Kind::EqualEqual
                | Kind::BangEqual
                | Kind::Less
                | Kind::LessEqual
                | Kind::Greater
                | Kind::GreaterEqual => 3,
                Kind::Plus | Kind::Minus => 4,
                Kind::Star | Kind::Slash => 5,
                _ => break,
            };
            if p < min {
                break;
            }
            self.c.i += 1;
            if matches!(op, Kind::And | Kind::Or) {
                self.expect(t, Type::Bool)?;
                let id = self.id();
                self.line(format!(
                    "{} x0,Llogic{id}",
                    if op == Kind::And { "cbz" } else { "cbnz" }
                ));
                let rhs = self.expr(p + 1)?;
                self.expect(rhs, Type::Bool)?;
                self.line(format!("Llogic{id}:"));
                continue;
            }
            self.push();
            let rhs = self.expr(p + 1)?;
            self.expect(rhs, t)?;
            self.line("ldr x1,[sp],#16");
            if matches!(op, Kind::EqualEqual | Kind::BangEqual) {
                if t == Type::Text {
                    self.line("bl _strcmp\ncmp w0,#0")
                } else {
                    self.line("cmp x1,x0")
                }
                self.line(if op == Kind::EqualEqual {
                    "cset x0,eq"
                } else {
                    "cset x0,ne"
                });
                t = Type::Bool;
                continue;
            }
            self.expect(t, Type::Int)?;
            self.line(match op {
                Kind::Plus => "adds x0,x1,x0\nb.vs Lfault",
                Kind::Minus => "subs x0,x1,x0\nb.vs Lfault",
                Kind::Star => "smulh x2,x1,x0\nmul x0,x1,x0\ncmp x2,x0,asr #63\nb.ne Lfault",
                Kind::Slash => {
                    "cbz x0,Lfault\ncmn x0,#1\nccmp x1,#1,#0,eq\nb.vs Lfault\nsdiv x0,x1,x0"
                }
                _ => {
                    t = Type::Bool;
                    match op {
                        Kind::Less => "cmp x1,x0\ncset x0,lt",
                        Kind::LessEqual => "cmp x1,x0\ncset x0,le",
                        Kind::Greater => "cmp x1,x0\ncset x0,gt",
                        _ => "cmp x1,x0\ncset x0,ge",
                    }
                }
            });
        }
        Ok(t)
    }
    fn block(&mut self) -> Result<bool> {
        self.enter()?;
        let result = self.statements();
        self.nesting -= 1;
        result
    }
    fn statements(&mut self) -> Result<bool> {
        self.c.need(Kind::LBrace)?;
        let outer = self.locals.clone();
        let mut returns = false;
        while !self.c.eat(&Kind::RBrace) {
            if returns {
                return Err(self.c.err("unreachable statement"));
            }
            if self.c.eat(&Kind::Return) {
                if self.main {
                    return Err(self.c.err("return outside value function"));
                }
                let t = self.expr(0)?;
                self.expect(t, self.ret)?;
                self.line("mov sp,x29\nldp x29,x30,[sp],#16\nret");
                returns = true
            } else if self.c.eat(&Kind::If) {
                let id = self.id();
                let t = self.expr(0)?;
                self.expect(t, Type::Bool)?;
                self.line(format!("cbz x0,Lelse{id}"));
                let yes = self.block()?;
                self.line(format!("b Lend{id}\nLelse{id}:"));
                let no = if self.c.eat(&Kind::Else) {
                    self.block()?
                } else {
                    false
                };
                self.line(format!("Lend{id}:"));
                returns = yes && no
            } else if self.c.kind() == &Kind::Let || self.c.kind() == &Kind::Name("var".into()) {
                let mutable = self.c.kind() != &Kind::Let;
                self.c.i += 1;
                let n = self.c.name()?;
                self.c.need(Kind::Equal)?;
                let t = self.expr(0)?;
                self.bind(n, t, mutable)?
            } else if self.c.eat(&Kind::Print) {
                self.c.need(Kind::LParen)?;
                let t = self.expr(0)?;
                self.c.need(Kind::RParen)?;
                let instructions = match t {
                    Type::Int => {
                        "str x0,[sp,#-16]!\nadrp x0,Lfmt@PAGE\nadd x0,x0,Lfmt@PAGEOFF\nbl _printf\nadd sp,sp,#16"
                    }
                    Type::Text => "bl _puts",
                    Type::Bool => {
                        "adrp x1,Ltrue@PAGE\nadd x1,x1,Ltrue@PAGEOFF\nadrp x2,Lfalse@PAGE\nadd x2,x2,Lfalse@PAGEOFF\ncmp x0,#0\ncsel x0,x1,x2,ne\nbl _puts"
                    }
                };
                self.line(instructions);
            } else if self.c.eat(&Kind::Name("while".into())) {
                let id = self.id();
                self.line(format!("Lcontinue{id}:"));
                let t = self.expr(0)?;
                self.expect(t, Type::Bool)?;
                self.line(format!("cbz x0,Lwend{id}"));
                self.loops.push(id);
                self.block()?;
                self.loops.pop();
                self.line(format!("b Lcontinue{id}\nLwend{id}:"))
            } else if self.c.eat(&Kind::Name("for".into())) {
                self.for_loop()?;
            } else if let Kind::Name(n) = self.c.kind().clone() {
                self.c.i += 1;
                if matches!(n.as_str(), "break" | "continue") {
                    let id = self
                        .loops
                        .last()
                        .ok_or_else(|| self.c.err("loop control outside loop"))?;
                    self.line(format!(
                        "b L{}{id}",
                        if n == "break" { "wend" } else { "continue" }
                    ));
                } else {
                    let &(slot, want, true) = self
                        .locals
                        .get(&n)
                        .ok_or_else(|| self.c.err("unknown assignment target"))?
                    else {
                        return Err(self.c.err("immutable binding"));
                    };
                    self.c.need(Kind::Equal)?;
                    let t = self.expr(0)?;
                    self.expect(t, want)?;
                    self.slot(slot);
                    self.line("str x0,[x9]");
                }
            } else {
                return Err(self.c.err("expected statement"));
            }
        }
        self.locals = outer;
        Ok(returns)
    }

    fn for_loop(&mut self) -> Result<()> {
        let name = self.c.name()?;
        self.c.need(Kind::Name("in".into()))?;
        self.c.need(Kind::Name("range".into()))?;
        self.c.need(Kind::LParen)?;
        let start = self.expr(0)?;
        self.expect(start, Type::Int)?;
        self.push();
        self.c.need(Kind::Comma)?;
        let end = self.expr(0)?;
        self.expect(end, Type::Int)?;
        self.c.need(Kind::RParen)?;
        let id = self.id();
        let bound = format!("#bound{id}");
        self.bind(bound.clone(), Type::Int, false)?;
        let end = self.slots;
        self.line("ldr x0,[sp],#16");
        self.bind(name.clone(), Type::Int, false)?;
        let index = self.slots;
        self.line(format!("Lfor{id}:"));
        self.slot(index);
        self.line("ldr x0,[x9]");
        self.slot(end);
        self.line(format!("ldr x1,[x9]\ncmp x0,x1\nb.ge Lwend{id}"));
        self.loops.push(id);
        self.block()?;
        self.loops.pop();
        self.line(format!("Lcontinue{id}:"));
        self.slot(index);
        self.line(format!(
            "ldr x0,[x9]\nadd x0,x0,#1\nstr x0,[x9]\nb Lfor{id}\nLwend{id}:"
        ));
        self.locals.remove(&name);
        self.locals.remove(&bound);
        Ok(())
    }
}

pub(super) fn assembly(source: &str) -> Result<String> {
    let tokens = lex(source)?;
    let mut c = Cursor {
        tokens: &tokens,
        i: 0,
    };
    let mut order = Vec::new();
    let mut funcs = HashMap::new();
    while !matches!(c.kind(), Kind::End) {
        c.need(Kind::Fn)?;
        let main = c.eat(&Kind::Main);
        let name = if main { "main".to_owned() } else { c.name()? };
        if matches!(name.as_str(), "readInt" | "argc" | "argInt") || funcs.contains_key(&name) {
            return Err(c.err("duplicate or reserved function"));
        }
        let mut params = Vec::new();
        c.need(Kind::LParen)?;
        if !c.eat(&Kind::RParen) {
            loop {
                let n = c.name()?;
                if params.iter().any(|(p, _)| p == &n) {
                    return Err(c.err("duplicate parameter"));
                }
                let t = if c.eat(&Kind::Colon) {
                    c.ty()?
                } else {
                    Type::Int
                };
                params.push((n, t));
                if params.len() > 8 {
                    return Err(c.err("runtime supports up to eight parameters"));
                }
                if c.eat(&Kind::RParen) {
                    break;
                }
                c.need(Kind::Comma)?;
            }
        }
        let annotated = c.eat(&Kind::Arrow);
        if main && (!params.is_empty() || annotated) {
            return Err(c.err("main must take no parameters and have no return annotation"));
        }
        let ret = if annotated { c.ty()? } else { Type::Int };
        let body = c.i;
        c.need(Kind::LBrace)?;
        let mut depth = 1;
        while depth > 0 {
            match c.kind() {
                Kind::LBrace => depth += 1,
                Kind::RBrace => depth -= 1,
                Kind::End => return Err(c.err("expected closing brace")),
                _ => {}
            }
            c.i += 1
        }
        order.push(name.clone());
        funcs.insert(
            name.clone(),
            Func {
                name,
                params,
                ret,
                body,
            },
        );
    }
    if !funcs.contains_key("main") {
        return Err(c.err("missing main"));
    }
    let mut output = String::from(".text\n.p2align 2\n.globl _main\n");
    let mut emit = Emit {
        c,
        funcs: &funcs,
        locals: HashMap::new(),
        code: String::new(),
        data: String::new(),
        label: 0,
        slots: 0,
        ret: Type::Int,
        main: false,
        loops: Vec::new(),
        nesting: 0,
    };
    for n in order {
        let f = &funcs[&n];
        emit.c.i = f.body;
        emit.slots = 0;
        emit.locals.clear();
        emit.ret = f.ret;
        emit.main = n == "main";
        for (i, (p, t)) in f.params.iter().enumerate() {
            emit.line(format!("mov x0,x{i}"));
            emit.bind(p.clone(), *t, false)?;
        }
        let returns = emit.block()?;
        if !emit.main && !returns {
            return Err(emit.c.err("missing return on some paths"));
        }
        let label = if emit.main {
            "_main".into()
        } else {
            format!("Lfn_{}", f.name)
        };
        writeln!(output, "{label}:\nstp x29,x30,[sp,#-16]!\nmov x29,sp").unwrap();
        if emit.slots > 0 {
            writeln!(
                output,
                "mov x9,#{}\nsub sp,sp,x9",
                (emit.slots * 8).next_multiple_of(16)
            )
            .unwrap()
        }
        if emit.main {
            output.push_str("bl _fleon_init_args\n");
        }
        output.push_str(&emit.code);
        emit.code.clear();
        if emit.main {
            output.push_str("mov x0,#0\nmov sp,x29\nldp x29,x30,[sp],#16\nret\n")
        }
    }
    output.push_str("Lfault:\nmov w0,#66\nbl _exit\nbrk #0\n.section __TEXT,__const\nLfmt: .asciz \"%lld\\n\"\nLtrue: .asciz \"true\"\nLfalse: .asciz \"false\"\n");
    output.push_str(&emit.data);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::assembly;

    #[test]
    fn rejects_errors_even_in_unused_functions() {
        for (body, message) in [
            ("return false", "expected Int"),
            ("if true { return 1 }", "missing return"),
            ("let x = 1 x = 2 return x", "immutable binding"),
            ("return 0 return 1", "unreachable statement"),
            ("return missing()", "unknown function"),
            ("if true { let x = 1 } return x", "unknown name"),
        ] {
            let source = format!("fn f() {{ {body} }} fn main() {{}}");
            assert!(assembly(&source).unwrap_err().contains(message), "{body}");
        }
    }

    #[test]
    fn resolves_mutual_recursion_and_mutable_loop_bindings() {
        let source = "fn a(x) { if x == 0 { return 0 } return b(x-1) }
                      fn b(x) { return a(x) }
                      fn main() { var x = 2 while x > 0 { x = x-1 print(a(x)) } }";
        assert!(assembly(source).is_ok());
    }

    #[test]
    fn rejects_excessive_expression_nesting() {
        let source = format!("fn main() {{ print({}true) }}", "!".repeat(512));
        assert!(assembly(&source).unwrap_err().contains("nesting limit"));
    }
}
