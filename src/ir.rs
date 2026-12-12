use super::{Kind, Token, Type, error, lex};
use crate::types::{TypeKind, Types};
use std::collections::{HashMap, HashSet};

type Result<T> = std::result::Result<T, String>;
struct Cursor<'a> {
    tokens: &'a [Token],
    i: usize,
    types: &'a mut Types,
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
        self.type_at_depth(0)
    }
    fn type_at_depth(&mut self, depth: usize) -> Result<Type> {
        if depth >= 64 {
            return Err(self.err("type nesting limit exceeded"));
        }
        let at = self.tokens[self.i].at;
        match self.name()?.as_str() {
            "Int" => Ok(Type::INT),
            "Bool" => Ok(Type::BOOL),
            "Text" => Ok(Type::TEXT),
            "IntResult" => Ok(Type::INT_RESULT),
            "Buffer" => Ok(Type::BUFFER),
            "Result" => {
                self.need(Kind::Less)?;
                let value = self.type_at_depth(depth + 1)?;
                self.need(Kind::Comma)?;
                let error_ty = self.type_at_depth(depth + 1)?;
                self.need(Kind::Greater)?;
                Ok(self.types.intern(TypeKind::Result(value, error_ty)))
            }
            "Option" => {
                self.need(Kind::Less)?;
                let value = self.type_at_depth(depth + 1)?;
                self.need(Kind::Greater)?;
                Ok(self.types.intern(TypeKind::Option(value)))
            }
            _ => Err(error(at, "unknown type")),
        }
    }
}
struct Func {
    name: String,
    at: usize,
    params: Vec<(String, Type)>,
    ret: Type,
    body: usize,
}

#[derive(Debug)]
pub struct Program {
    pub functions: Vec<Function>,
    pub types: Types,
}
#[derive(Debug)]
pub struct Function {
    pub name: String,
    pub at: usize,
    pub local_names: Vec<String>,
    pub params: usize,
    pub result: Option<Type>,
    pub locals: Vec<Type>,
    pub body: Vec<Stmt>,
}
#[derive(Debug)]
pub enum Stmt {
    Set(usize, Expr),
    Print(Expr),
    Return(Expr),
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For(usize, usize, Expr, Expr, Vec<Stmt>),
    Break(Vec<usize>),
    Continue(Vec<usize>),
    Drop(usize),
}
#[derive(Debug)]
pub struct Expr {
    pub ty: Type,
    pub kind: ExprKind,
    pub at: usize,
}
#[derive(Debug)]
pub enum ExprKind {
    Int(i64),
    Bool(bool),
    Text(String),
    Local(usize),
    MoveLocal(usize),
    Call(String, Vec<Expr>),
    Unary(Kind, Box<Expr>),
    Binary(Kind, Box<Expr>, Box<Expr>),
}

struct Body<'a> {
    c: Cursor<'a>,
    funcs: &'a HashMap<String, Func>,
    names: HashMap<String, (usize, bool)>,
    locals: Vec<Type>,
    local_names: Vec<String>,
    result: Option<Type>,
    loops: Vec<usize>,
    nesting: usize,
    moved: HashSet<usize>,
}
impl Body<'_> {
    fn bind(&mut self, n: String, t: Type, mutable: bool) -> Result<usize> {
        if self.names.contains_key(&n) {
            return Err(self.c.err(&format!("name `{n}` is already defined")));
        }
        let slot = self.locals.len();
        if slot >= 4095 {
            return Err(self.c.err("too many local bindings"));
        }
        self.locals.push(t);
        self.local_names.push(n.clone());
        self.names.insert(n, (slot, mutable));
        Ok(slot)
    }
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.nesting >= 64 {
            return Err(self.c.err("parser nesting limit exceeded"));
        }
        self.nesting += 1;
        let result = f(self);
        self.nesting -= 1;
        result
    }
    fn check(&self, e: &Expr, ty: Type, role: &str) -> Result<()> {
        if e.ty == ty {
            Ok(())
        } else {
            Err(error(
                e.at,
                &format!(
                    "expected {} {role}, found {}",
                    self.c.types.label(ty),
                    self.c.types.label(e.ty)
                ),
            ))
        }
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.nested(|this| this.expression(min))
    }
    fn expression(&mut self, min: u8) -> Result<Expr> {
        let at = self.c.tokens[self.c.i].at;
        let token = self.c.kind().clone();
        if token == Kind::End {
            return Err(error(at, "expected expression"));
        }
        self.c.i += 1;
        let (ty, kind) = match token {
            Kind::Number(n) => (Type::INT, ExprKind::Int(n)),
            Kind::Bool(b) => (Type::BOOL, ExprKind::Bool(b)),
            Kind::Text(s) => {
                if s.contains('\0') {
                    return Err(error(at, "embedded NUL in runtime text"));
                }
                (Type::TEXT, ExprKind::Text(s))
            }
            Kind::Name(n) if self.c.eat(&Kind::LParen) => {
                let polymorphic_result = matches!(n.as_str(), "isOk" | "errorCode");
                let (params, ty, user_call) = match n.as_str() {
                    "argInt" => (vec![Type::INT], Type::INT, false),
                    "readInt" | "argc" => (vec![], Type::INT, false),
                    "tryReadInt" => (vec![], Type::INT_RESULT, false),
                    "okInt" | "errorInt" => (vec![Type::INT], Type::INT_RESULT, false),
                    "tryAdd" | "trySub" | "tryMul" | "tryDiv" => {
                        (vec![Type::INT, Type::INT], Type::INT_RESULT, false)
                    }
                    "isOk" => (vec![], Type::BOOL, false),
                    "errorCode" => (vec![], Type::INT, false),
                    "valueOr" => (vec![Type::INT_RESULT, Type::INT], Type::INT, false),
                    "bufferNew" => (vec![Type::INT], Type::BUFFER_RESULT, false),
                    "bufferError" => (vec![Type::INT], Type::BUFFER_RESULT, false),
                    "bufferPush" => (
                        vec![Type::BUFFER_RESULT, Type::INT],
                        Type::INT_RESULT,
                        false,
                    ),
                    "bufferLen" => (vec![Type::BUFFER_RESULT], Type::INT, false),
                    "bufferGet" => (
                        vec![Type::BUFFER_RESULT, Type::INT],
                        Type::INT_RESULT,
                        false,
                    ),
                    _ => {
                        let f = self
                            .funcs
                            .get(&n)
                            .ok_or_else(|| error(at, &format!("unknown function `{n}`")))?;
                        (f.params.iter().map(|(_, t)| *t).collect(), f.ret, true)
                    }
                };
                let mut args = Vec::new();
                if !self.c.eat(&Kind::RParen) {
                    loop {
                        let want = if polymorphic_result {
                            None
                        } else {
                            Some(
                                params
                                    .get(args.len())
                                    .ok_or_else(|| error(at, "wrong number of arguments"))?,
                            )
                        };
                        let mut arg = self.expr(0)?;
                        if let Some(want) = want {
                            self.check(&arg, *want, "argument")?;
                            if user_call
                                && self.c.types.owns_resources(*want)
                                && let ExprKind::Local(slot) = arg.kind
                            {
                                if self.loops.last().is_some_and(|&first| slot < first) {
                                    return Err(error(
                                        arg.at,
                                        "cannot move a loop-carried owned value",
                                    ));
                                }
                                if !self.moved.insert(slot) {
                                    return Err(error(arg.at, "use of moved owned value"));
                                }
                                arg.kind = ExprKind::MoveLocal(slot);
                            }
                        }
                        args.push(arg);
                        if self.c.eat(&Kind::RParen) {
                            break;
                        }
                        self.c.need(Kind::Comma)?;
                        if self.c.kind() == &Kind::RParen {
                            return Err(self.c.err("expected argument after `,`"));
                        }
                    }
                }
                if polymorphic_result {
                    if args.len() != 1
                        || !matches!(args[0].ty, Type::INT_RESULT | Type::BUFFER_RESULT)
                    {
                        return Err(error(at, "expected one Result argument"));
                    }
                } else if args.len() != params.len() {
                    return Err(error(at, "wrong number of arguments"));
                }
                if n == "bufferPush" {
                    let ExprKind::Local(slot) = args[0].kind else {
                        return Err(error(
                            args[0].at,
                            "bufferPush requires a mutable buffer binding",
                        ));
                    };
                    let mutable = self
                        .names
                        .values()
                        .any(|&(candidate, mutable)| candidate == slot && mutable);
                    if !mutable {
                        return Err(error(
                            args[0].at,
                            "bufferPush requires a mutable buffer binding",
                        ));
                    }
                }
                if !user_call {
                    for arg in &args {
                        if self.c.types.owns_resources(arg.ty)
                            && let ExprKind::Local(slot) = arg.kind
                            && self.moved.contains(&slot)
                        {
                            return Err(error(arg.at, "owned value moved during borrowed access"));
                        }
                    }
                }
                (ty, ExprKind::Call(n, args))
            }
            Kind::Name(n) => {
                let &(slot, _) = self
                    .names
                    .get(&n)
                    .ok_or_else(|| error(at, &format!("unknown name `{n}`")))?;
                if self.moved.contains(&slot) {
                    return Err(error(at, "use of moved owned value"));
                }
                (self.locals[slot], ExprKind::Local(slot))
            }
            Kind::Bang | Kind::Minus | Kind::Plus => {
                let x = self.expr(6)?;
                let ty = if token == Kind::Bang {
                    Type::BOOL
                } else {
                    Type::INT
                };
                self.check(&x, ty, "operand")?;
                (ty, ExprKind::Unary(token, Box::new(x)))
            }
            Kind::LParen => {
                let x = self.expr(0)?;
                self.c.need(Kind::RParen)?;
                (x.ty, x.kind)
            }
            _ => return Err(error(at, "expected expression")),
        };
        let mut left = Expr { ty, kind, at };
        let mut chain = 0;
        loop {
            let op = self.c.kind().clone();
            let p = match op {
                Kind::Or => 1,
                Kind::And => 2,
                Kind::Less
                | Kind::LessEqual
                | Kind::Greater
                | Kind::GreaterEqual
                | Kind::EqualEqual
                | Kind::BangEqual => 3,
                Kind::Plus | Kind::Minus => 4,
                Kind::Star | Kind::Slash => 5,
                _ => break,
            };
            if p < min {
                break;
            }
            chain += 1;
            if chain > 128 {
                return Err(self.c.err("expression chain limit exceeded"));
            }
            self.c.i += 1;
            let right = self.expr(p + 1)?;
            let expected = match op {
                Kind::Or | Kind::And => Type::BOOL,
                Kind::BangEqual | Kind::EqualEqual => left.ty,
                _ => Type::INT,
            };
            if matches!(
                left.ty,
                Type::INT_RESULT | Type::BUFFER_RESULT | Type::BUFFER
            ) {
                return Err(error(
                    at,
                    "owned or result values must be handled with their typed operations",
                ));
            }
            self.check(&left, expected, "operand")?;
            self.check(&right, expected, "operand")?;
            left = Expr {
                at,
                ty: if p <= 3 { Type::BOOL } else { Type::INT },
                kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
            };
        }
        Ok(left)
    }
    fn block(&mut self) -> Result<(Vec<Stmt>, bool)> {
        self.nested(|this| {
            this.c.need(Kind::LBrace)?;
            let outer = this.names.clone();
            let first_local = this.locals.len();
            let mut body = Vec::new();
            let mut terminal = false;
            while !this.c.eat(&Kind::RBrace) {
                if terminal {
                    return Err(this.c.err("unreachable statement"));
                }
                let (stmt, ends) = this.statement()?;
                terminal = ends;
                body.push(stmt);
            }
            for slot in (first_local..this.locals.len()).rev() {
                if this.c.types.owns_resources(this.locals[slot]) {
                    body.push(Stmt::Drop(slot));
                }
            }
            this.names = outer;
            Ok((body, terminal))
        })
    }
    fn statement(&mut self) -> Result<(Stmt, bool)> {
        let k = self.c.kind().clone();
        if k == Kind::End {
            return Err(self.c.err("expected closing brace"));
        }
        let at = self.c.tokens[self.c.i].at;
        self.c.i += 1;
        let stmt = match k {
            Kind::If => {
                let condition = self.expr(0)?;
                self.check(&condition, Type::BOOL, "condition")?;
                let incoming = self.moved.clone();
                let (yes, y) = self.block()?;
                let then_moves = std::mem::replace(&mut self.moved, incoming);
                let (no, n) = if self.c.eat(&Kind::Else) {
                    if self.c.kind() == &Kind::If {
                        let (s, ends) = self.nested(|this| this.statement())?;
                        (vec![s], ends)
                    } else {
                        self.block()?
                    }
                } else {
                    (Vec::new(), false)
                };
                if !y {
                    if n {
                        self.moved = then_moves;
                    } else {
                        self.moved.extend(then_moves);
                    }
                }
                return Ok((Stmt::If(condition, yes, no), y && n));
            }
            Kind::Return => {
                let ty = self
                    .result
                    .ok_or_else(|| error(at, "return outside value function"))?;
                let value = self.expr(0)?;
                self.check(&value, ty, "return value")?;
                return Ok((Stmt::Return(value), true));
            }
            Kind::Print => {
                self.c.need(Kind::LParen)?;
                let value = self.expr(0)?;
                if matches!(
                    value.ty,
                    Type::INT_RESULT | Type::BUFFER_RESULT | Type::BUFFER
                ) {
                    return Err(error(
                        value.at,
                        "owned or result value must be handled before printing",
                    ));
                }
                self.c.need(Kind::RParen)?;
                Stmt::Print(value)
            }
            Kind::Let => self.binding(false)?,
            Kind::Name(n) if n == "var" => self.binding(true)?,
            Kind::Name(n) if n == "while" => {
                self.loops.push(self.locals.len());
                let cond = self.expr(0)?;
                self.check(&cond, Type::BOOL, "condition")?;
                let body = self.block()?.0;
                self.loops.pop();
                Stmt::While(cond, body)
            }
            Kind::Name(n) if n == "for" => {
                let name = self.c.name()?;
                self.c.need(Kind::Name("in".into()))?;
                self.c.need(Kind::Name("range".into()))?;
                self.c.need(Kind::LParen)?;
                let start = self.expr(0)?;
                self.check(&start, Type::INT, "range start")?;
                self.c.need(Kind::Comma)?;
                let end = self.expr(0)?;
                self.check(&end, Type::INT, "range end")?;
                self.c.need(Kind::RParen)?;
                let slot = self.bind(name.clone(), Type::INT, false)?;
                let bound = self.locals.len();
                self.locals.push(Type::INT);
                self.local_names.push(format!("_range_bound_{bound}"));
                self.loops.push(self.locals.len());
                let body = self.block()?.0;
                self.loops.pop();
                self.names.remove(&name);
                Stmt::For(slot, bound, start, end, body)
            }
            Kind::Name(n) if n == "break" || n == "continue" => {
                let first = *self
                    .loops
                    .last()
                    .ok_or_else(|| error(at, "loop control outside loop"))?;
                let drops = (first..self.locals.len())
                    .rev()
                    .filter(|&slot| self.c.types.owns_resources(self.locals[slot]))
                    .collect();
                return Ok((
                    if n == "break" {
                        Stmt::Break(drops)
                    } else {
                        Stmt::Continue(drops)
                    },
                    true,
                ));
            }
            Kind::Name(n) => {
                if self.c.kind() != &Kind::Equal {
                    return Err(error(
                        at,
                        &format!("expected an assignment or statement, found `{n}`"),
                    ));
                }
                let &(slot, mutable) = self
                    .names
                    .get(&n)
                    .ok_or_else(|| error(at, "unknown assignment target"))?;
                if !mutable {
                    return Err(error(at, "immutable binding"));
                }
                self.c.need(Kind::Equal)?;
                let x = self.expr(0)?;
                self.check(&x, self.locals[slot], "assignment")?;
                if self.c.types.owns_resources(self.locals[slot])
                    && matches!(x.kind, ExprKind::Local(_))
                {
                    return Err(error(
                        at,
                        "owned values cannot be copied during reassignment",
                    ));
                }
                self.moved.remove(&slot);
                Stmt::Set(slot, x)
            }
            _ => return Err(error(at, "expected statement")),
        };
        Ok((stmt, false))
    }
    fn binding(&mut self, mutable: bool) -> Result<Stmt> {
        let name = self.c.name()?;
        self.c.need(Kind::Equal)?;
        let e = self.expr(0)?;
        if self.c.types.owns_resources(e.ty) && matches!(e.kind, ExprKind::Local(_)) {
            return Err(error(
                e.at,
                "owned values cannot be copied; return them to transfer ownership",
            ));
        }
        let slot = self.bind(name, e.ty, mutable)?;
        Ok(Stmt::Set(slot, e))
    }
}

pub fn parse(source: &str) -> Result<Program> {
    let tokens = lex(source)?;
    let mut types = Types::default();
    let mut c = Cursor {
        tokens: &tokens,
        i: 0,
        types: &mut types,
    };
    let mut order = Vec::new();
    let mut funcs = HashMap::new();
    while !matches!(c.kind(), Kind::End) {
        c.need(Kind::Fn)?;
        let decl_at = c.tokens[c.i].at;
        let main = c.eat(&Kind::Main);
        let name = if main { "main".to_owned() } else { c.name()? };
        if matches!(
            name.as_str(),
            "readInt"
                | "argc"
                | "argInt"
                | "tryReadInt"
                | "okInt"
                | "errorInt"
                | "tryAdd"
                | "trySub"
                | "tryMul"
                | "tryDiv"
                | "isOk"
                | "valueOr"
                | "errorCode"
                | "bufferNew"
                | "bufferError"
                | "bufferPush"
                | "bufferLen"
                | "bufferGet"
        ) || funcs.contains_key(&name)
        {
            return Err(error(decl_at, "duplicate function or reserved function"));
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
                    Type::INT
                };
                if !t.materializable() {
                    return Err(c.err(&format!("{} has no runtime layout yet", c.types.label(t))));
                }
                params.push((n, t));
                if params.len() > 8 {
                    return Err(c.err("runtime supports up to eight parameters"));
                }
                if c.eat(&Kind::RParen) {
                    break;
                }
                c.need(Kind::Comma)?;
                if c.kind() == &Kind::RParen {
                    return Err(c.err("expected parameter after `,`"));
                }
            }
        }
        let annotated = c.eat(&Kind::Arrow);
        if main && (!params.is_empty() || annotated) {
            return Err(c.err("main must take no parameters and have no return annotation"));
        }
        let ret = if annotated { c.ty()? } else { Type::INT };
        if !ret.materializable() {
            return Err(c.err(&format!("{} has no runtime layout yet", c.types.label(ret))));
        }
        let body = c.i;
        c.need(Kind::LBrace)?;
        let mut depth = 1;
        while depth > 0 {
            match c.kind() {
                Kind::LBrace => depth += 1,
                Kind::RBrace => depth -= 1,
                Kind::End => return Err(c.err("expected `}`")),
                _ => {}
            }
            c.i += 1
        }
        order.push(name.clone());
        funcs.insert(
            name.clone(),
            Func {
                name,
                at: decl_at,
                params,
                ret,
                body,
            },
        );
    }
    if !funcs.contains_key("main") {
        return Err(c.err("missing main"));
    }

    let mut functions = Vec::new();
    for name in order {
        let f = &funcs[&name];
        let result = (name != "main").then_some(f.ret);
        let mut b = Body {
            c: Cursor {
                tokens: &tokens,
                i: f.body,
                types: &mut types,
            },
            funcs: &funcs,
            names: HashMap::new(),
            locals: Vec::new(),
            local_names: Vec::new(),
            result,
            loops: Vec::new(),
            nesting: 0,
            moved: HashSet::new(),
        };
        for (p, t) in &f.params {
            b.bind(p.clone(), *t, false)?;
        }
        let (body, returns) = b.block()?;
        if result.is_some() && !returns {
            return Err(error(tokens[b.c.i - 1].at, "missing return on some paths"));
        }
        functions.push(Function {
            name: f.name.clone(),
            at: f.at,
            local_names: b.local_names,
            params: f.params.len(),
            result,
            locals: b.locals,
            body,
        });
    }
    Ok(Program { functions, types })
}

/// Fold only total operations on literal operands. Overflow and division by
/// zero stay as runtime operations with their original failure behavior.
pub fn optimize(program: &mut Program) {
    for function in &mut program.functions {
        optimize_block(&mut function.body);
    }
}

fn optimize_block(block: &mut Vec<Stmt>) {
    let mut output = Vec::with_capacity(block.len());
    for mut statement in std::mem::take(block) {
        match &mut statement {
            Stmt::Print(e) | Stmt::Set(_, e) | Stmt::Return(e) => fold(e),
            Stmt::If(test, yes, no) => {
                fold(test);
                if let ExprKind::Bool(b) = test.kind {
                    let selected = if b { yes } else { no };
                    optimize_block(selected);
                    output.append(selected);
                    continue;
                }
                optimize_block(yes);
                optimize_block(no);
            }
            Stmt::While(test, body) => {
                fold(test);
                if matches!(test.kind, ExprKind::Bool(false)) {
                    continue;
                }
                optimize_block(body);
            }
            Stmt::For(_, _, start, end, body) => {
                fold(start);
                fold(end);
                if matches!((&start.kind,&end.kind),(ExprKind::Int(a),ExprKind::Int(b)) if a>=b) {
                    continue;
                }
                optimize_block(body);
            }
            Stmt::Break(_) | Stmt::Continue(_) | Stmt::Drop(_) => {}
        }
        output.push(statement);
    }
    *block = output;
}

fn fold(e: &mut Expr) {
    use ExprKind::{Bool, Int, Text};
    let replacement = match &mut e.kind {
        ExprKind::Unary(op, operand) => {
            fold(operand);
            match (&*op, &operand.kind) {
                (Kind::Plus, Int(n)) => Some(Int(*n)),
                (Kind::Minus, Int(n)) => n.checked_neg().map(Int),
                (Kind::Bang, Bool(b)) => Some(Bool(!b)),
                _ => None,
            }
        }
        ExprKind::Binary(op, left, right) => {
            fold(left);
            if matches!(
                (&*op, &left.kind),
                (Kind::And, Bool(false)) | (Kind::Or, Bool(true))
            ) {
                Some(Bool(matches!(op, Kind::Or)))
            } else {
                fold(right);
                match (&*op, &left.kind, &right.kind) {
                    (Kind::Plus, Int(a), Int(b)) => a.checked_add(*b).map(Int),
                    (Kind::Minus, Int(a), Int(b)) => a.checked_sub(*b).map(Int),
                    (Kind::Star, Int(a), Int(b)) => a.checked_mul(*b).map(Int),
                    (Kind::Slash, Int(a), Int(b)) => a.checked_div(*b).map(Int),
                    (Kind::Less, Int(a), Int(b)) => Some(Bool(a < b)),
                    (Kind::LessEqual, Int(a), Int(b)) => Some(Bool(a <= b)),
                    (Kind::Greater, Int(a), Int(b)) => Some(Bool(a > b)),
                    (Kind::GreaterEqual, Int(a), Int(b)) => Some(Bool(a >= b)),
                    (Kind::And, Bool(a), Bool(b)) => Some(Bool(*a && *b)),
                    (Kind::Or, Bool(a), Bool(b)) => Some(Bool(*a || *b)),
                    (op @ (Kind::EqualEqual | Kind::BangEqual), a, b) => {
                        let equal = match (a, b) {
                            (Int(a), Int(b)) => Some(a == b),
                            (Bool(a), Bool(b)) => Some(a == b),
                            (Text(a), Text(b)) => Some(a == b),
                            _ => None,
                        };
                        equal.map(|same| Bool(same == (*op == Kind::EqualEqual)))
                    }
                    _ => None,
                }
            }
        }
        ExprKind::Call(_, args) => {
            args.iter_mut().for_each(fold);
            None
        }
        _ => None,
    };
    if let Some(kind) = replacement {
        e.kind = kind;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folding_retains_live_faults_and_effects() {
        let mut p=parse("fn main() { if 3==3 { print(1+2*3) } else { print(readInt()) } print(1/0) print(readInt()*0) print(false && readInt()==1) }").unwrap();
        optimize(&mut p);
        let body = &p.functions[0].body;
        assert_eq!(body.len(), 4);
        assert!(matches!(
            body[0],
            Stmt::Print(Expr {
                kind: ExprKind::Int(7),
                ..
            })
        ));
        assert!(matches!(
            &body[1],
            Stmt::Print(Expr {
                kind: ExprKind::Binary(Kind::Slash, _, _),
                ..
            })
        ));
        assert!(
            matches!(&body[2],Stmt::Print(Expr{kind:ExprKind::Binary(Kind::Star,l,_),..}) if matches!(l.kind,ExprKind::Call(..)))
        );
        assert!(matches!(
            body[3],
            Stmt::Print(Expr {
                kind: ExprKind::Bool(false),
                ..
            })
        ));
    }
    #[test]
    fn checks_unexecuted_functions_and_arms() {
        for source in [
            "fn a() { return missing(2) } fn main() {}",
            "fn main() { if false { print(missing()) } }",
            "fn main() { if true { let x = 1 } print(x) }",
            "fn main() { if true { var x = 1 x = false } }",
            "fn main() { print(3 && true) }",
            "fn a(x) { if x > 0 { return x } } fn main() {}",
        ] {
            assert!(parse(source).is_err(), "{source}");
        }
    }
    #[test]
    fn checks_forward_calls_and_else_if() {
        let p=parse("fn a(x) { return b(x) } fn main() { if true { print(a(1)) } else if false { print(0) } } fn b(x) { return x }").unwrap();
        assert_eq!(p.functions.len(), 3);
    }
}
