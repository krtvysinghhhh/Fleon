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
        let at = self.tokens[self.i].at;
        let t = self.type_at_depth(0)?;
        self.types
            .validate_layout(t)
            .map_err(|e| error(at, &e.to_string()))?;
        Ok(t)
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
            name => self
                .types
                .named_type(name)
                .ok_or_else(|| error(at, "unknown type")),
        }
    }
}
struct CallSig {
    params: Vec<(Type, BorrowKind)>,
    ret: Type,
    user_call: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BorrowKind {
    Value,
    Shared,
    Mutable,
}
struct Func {
    name: String,
    at: usize,
    params: Vec<(String, Type, BorrowKind)>,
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
    pub param_modes: Vec<BorrowKind>,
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
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Expr,
    /// Owned pattern bindings to drop after the arm body is evaluated.
    pub drops: Vec<usize>,
}
/// Patterns are linear over single-payload constructors: every constructor has
/// at most one nested pattern, which keeps binding and test deterministic.
#[derive(Debug)]
pub enum Pattern {
    Wild,
    Bind(usize),
    Int(i64),
    Bool(bool),
    Text(String),
    Ok(Box<Pattern>),
    Err(Box<Pattern>),
    Some(Box<Pattern>),
    None,
    Variant(usize, Option<Box<Pattern>>),
}
#[derive(Debug)]
pub enum ExprKind {
    Int(i64),
    Bool(bool),
    Text(String),
    Local(usize),
    MoveLocal(usize),
    Borrow(BorrowKind, Box<Expr>),
    StructLit(Vec<(usize, Expr)>),
    EnumLit(usize, Option<Box<Expr>>),
    Field(Box<Expr>, usize),
    ResultOk(Box<Expr>),
    ResultErr(Box<Expr>),
    OptionSome(Box<Expr>),
    OptionNone,
    Propagate(Box<Expr>),
    Match(Box<Expr>, Vec<MatchArm>),
    Block(Vec<Stmt>, Vec<usize>, Box<Expr>),
    /// Diverging tail of a statically terminal block arm; never evaluated.
    Unreachable,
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
    borrowed: HashSet<usize>,
    mutable_borrowed: HashSet<usize>,
    active_borrows: Vec<(usize, BorrowKind)>,
    expr_block_loops: Vec<usize>,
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
        self.expr_expected(min, None)
    }
    fn expr_expected(&mut self, min: u8, expected: Option<Type>) -> Result<Expr> {
        self.nested(|this| this.expression(min, expected))
    }
    fn reject_owned_field(&self, e: &Expr) -> Result<()> {
        if self.c.types.owns_resources(e.ty) && matches!(e.kind, ExprKind::Field(_, _)) {
            return Err(error(
                e.at,
                "cannot copy or partially move owned struct field",
            ));
        }
        Ok(())
    }
    fn move_local_if_owned(&mut self, arg: &mut Expr, ty: Type) -> Result<()> {
        if !self.c.types.owns_resources(ty) {
            return Ok(());
        }
        self.reject_owned_field(arg)?;
        let ExprKind::Local(slot) = arg.kind else {
            return Ok(());
        };
        if self.borrowed.contains(&slot) {
            return Err(error(arg.at, "cannot move borrowed owned value"));
        }
        if self
            .active_borrows
            .iter()
            .any(|(borrowed, _)| *borrowed == slot)
        {
            return Err(error(
                arg.at,
                "cannot move owned value while it is borrowed",
            ));
        }
        if self.loops.last().is_some_and(|&first| slot < first) {
            return Err(error(arg.at, "cannot move a loop-carried owned value"));
        }
        if !self.moved.insert(slot) {
            return Err(error(arg.at, "use of moved owned value"));
        }
        arg.kind = ExprKind::MoveLocal(slot);
        Ok(())
    }
    fn consume_if_owned_local(&mut self, e: &mut Expr) -> Result<()> {
        if self.c.types.owns_resources(e.ty) {
            self.reject_owned_field(e)?;
            if let ExprKind::Local(_) = e.kind {
                let ty = e.ty;
                self.move_local_if_owned(e, ty)?;
            }
        }
        Ok(())
    }
    fn struct_literal(&mut self, name: &str, at: usize) -> Result<(Type, ExprKind)> {
        let struct_ty = self
            .c
            .types
            .struct_by_name(name)
            .ok_or_else(|| error(at, &format!("unknown struct `{name}`")))?;
        let TypeKind::Struct(struct_id) = self.c.types.kind(struct_ty) else {
            unreachable!("struct type kind");
        };
        let fields: Vec<(String, Type)> = self.c.types.struct_def(struct_id).fields.clone();
        self.c.need(Kind::LBrace)?;
        let mut seen = vec![false; fields.len()];
        let mut inits = Vec::with_capacity(fields.len());
        while !self.c.eat(&Kind::RBrace) {
            if self.c.kind() == &Kind::End {
                return Err(self.c.err("expected `}`"));
            }
            let field_at = self.c.tokens[self.c.i].at;
            let field_name = self.c.name()?;
            let Some(field_idx) = fields.iter().position(|(f, _)| f == &field_name) else {
                return Err(error(
                    field_at,
                    &format!("unknown field `{field_name}` on struct `{name}`"),
                ));
            };
            if seen[field_idx] {
                return Err(error(
                    field_at,
                    &format!("duplicate field `{field_name}` in struct `{name}`"),
                ));
            }
            seen[field_idx] = true;
            self.c.need(Kind::Colon)?;
            let field_ty = fields[field_idx].1;
            let mut val = self.expr_expected(0, Some(field_ty))?;
            self.check(&val, field_ty, "field value")?;
            self.move_local_if_owned(&mut val, field_ty)?;
            inits.push((field_idx, val));
            if self.c.eat(&Kind::Comma) {
                continue;
            }
            if self.c.kind() == &Kind::RBrace {
                continue;
            }
            return Err(self.c.err("expected `,` or `}` after struct field"));
        }
        for (idx, was_seen) in seen.iter().enumerate() {
            if !was_seen {
                return Err(error(
                    at,
                    &format!("missing field `{}` in struct `{name}`", fields[idx].0),
                ));
            }
        }
        Ok((struct_ty, ExprKind::StructLit(inits)))
    }
    fn enum_literal(&mut self, name: &str, at: usize) -> Result<(Type, ExprKind)> {
        let enum_ty = self
            .c
            .types
            .enum_by_name(name)
            .ok_or_else(|| error(at, &format!("unknown enum `{name}`")))?;
        let TypeKind::Enum(enum_id) = self.c.types.kind(enum_ty) else {
            unreachable!("enum type kind");
        };
        self.c.need(Kind::Dot)?;
        let variant_name = self.c.name()?;
        let variant = self
            .c
            .types
            .enum_def(enum_id)
            .variants
            .iter()
            .position(|variant| variant.name == variant_name)
            .ok_or_else(|| error(at, &format!("unknown variant `{name}.{variant_name}`")))?;
        let field_types = self.c.types.enum_def(enum_id).variants[variant]
            .fields
            .clone();
        let payload = if let Some(&field_ty) = field_types.first() {
            self.c.need(Kind::LParen)?;
            let mut field = self.expr_expected(0, Some(field_ty))?;
            self.check(&field, field_ty, "enum payload")?;
            self.c.need(Kind::RParen)?;
            self.move_local_if_owned(&mut field, field_ty)?;
            Some(Box::new(field))
        } else {
            if self.c.kind() == &Kind::LParen {
                return Err(self.c.err("payload-free enum variant takes no arguments"));
            }
            None
        };
        Ok((enum_ty, ExprKind::EnumLit(variant, payload)))
    }
    fn check_pattern_ty(&self, found: Type, want: Type, at: usize, what: &str) -> Result<()> {
        if found == want {
            Ok(())
        } else {
            Err(error(
                at,
                &format!(
                    "{what} pattern requires {}, found {}",
                    self.c.types.label(want),
                    self.c.types.label(found)
                ),
            ))
        }
    }
    fn pattern(&mut self, ty: Type, pat_at: &mut usize) -> Result<Pattern> {
        let at = self.c.tokens[self.c.i].at;
        *pat_at = at;
        let kind = self.c.kind().clone();
        match kind {
            Kind::Name(n) if n == "_" => {
                self.c.i += 1;
                Ok(Pattern::Wild)
            }
            Kind::Name(n)
                if self.c.types.enum_by_name(&n).is_some()
                    && self
                        .c
                        .tokens
                        .get(self.c.i + 1)
                        .is_some_and(|token| token.kind == Kind::Dot) =>
            {
                let enum_ty = self.c.types.enum_by_name(&n).unwrap();
                self.check_pattern_ty(ty, enum_ty, at, "enum")?;
                let TypeKind::Enum(enum_id) = self.c.types.kind(enum_ty) else {
                    unreachable!("enum type kind");
                };
                self.c.name()?;
                self.c.need(Kind::Dot)?;
                let variant_name = self.c.name()?;
                let variant = self
                    .c
                    .types
                    .enum_def(enum_id)
                    .variants
                    .iter()
                    .position(|variant| variant.name == variant_name)
                    .ok_or_else(|| error(at, &format!("unknown variant `{n}.{variant_name}`")))?;
                let field_types = self.c.types.enum_def(enum_id).variants[variant]
                    .fields
                    .clone();
                let payload = if let Some(&field_ty) = field_types.first() {
                    self.c.need(Kind::LParen)?;
                    let sub = self.pattern(field_ty, &mut 0usize)?;
                    self.c.need(Kind::RParen)?;
                    Some(Box::new(sub))
                } else {
                    if self.c.kind() == &Kind::LParen {
                        return Err(self.c.err("payload-free enum pattern takes no arguments"));
                    }
                    None
                };
                Ok(Pattern::Variant(variant, payload))
            }
            Kind::Name(n) if matches!(n.as_str(), "Ok" | "Err" | "Some" | "None") => {
                self.c.i += 1;
                match n.as_str() {
                    "Ok" | "Err" => {
                        let TypeKind::Result(value, error) = self.c.types.kind(ty) else {
                            return Err(error(
                                at,
                                &format!(
                                    "{n} pattern requires a Result value, found {}",
                                    self.c.types.label(ty)
                                ),
                            ));
                        };
                        let want = if n == "Ok" { value } else { error };
                        self.c.need(Kind::LParen)?;
                        let sub = self.pattern(want, &mut 0usize)?;
                        self.c.need(Kind::RParen)?;
                        Ok(if n == "Ok" {
                            Pattern::Ok(Box::new(sub))
                        } else {
                            Pattern::Err(Box::new(sub))
                        })
                    }
                    "Some" => {
                        let TypeKind::Option(value) = self.c.types.kind(ty) else {
                            return Err(error(
                                at,
                                &format!(
                                    "Some pattern requires an Option value, found {}",
                                    self.c.types.label(ty)
                                ),
                            ));
                        };
                        self.c.need(Kind::LParen)?;
                        let sub = self.pattern(value, &mut 0usize)?;
                        self.c.need(Kind::RParen)?;
                        Ok(Pattern::Some(Box::new(sub)))
                    }
                    _ => {
                        if !self.c.types.is_option(ty) {
                            return Err(error(
                                at,
                                &format!(
                                    "None pattern requires an Option value, found {}",
                                    self.c.types.label(ty)
                                ),
                            ));
                        }
                        if self.c.kind() == &Kind::LParen {
                            return Err(self.c.err("None pattern takes no payload"));
                        }
                        Ok(Pattern::None)
                    }
                }
            }
            Kind::Name(n) => {
                self.c.i += 1;
                let slot = self.bind(n, ty, false)?;
                Ok(Pattern::Bind(slot))
            }
            Kind::Number(n) => {
                self.c.i += 1;
                self.check_pattern_ty(ty, Type::INT, at, "integer")?;
                Ok(Pattern::Int(n))
            }
            Kind::Minus => {
                self.c.i += 1;
                let Kind::Number(n) = self.c.kind().clone() else {
                    return Err(self.c.err("expected integer after `-` in pattern"));
                };
                self.c.i += 1;
                self.check_pattern_ty(ty, Type::INT, at, "integer")?;
                let value = n
                    .checked_neg()
                    .ok_or_else(|| error(at, "integer is too large in pattern"))?;
                Ok(Pattern::Int(value))
            }
            Kind::Bool(b) => {
                self.c.i += 1;
                self.check_pattern_ty(ty, Type::BOOL, at, "boolean")?;
                Ok(Pattern::Bool(b))
            }
            Kind::Text(text) => {
                self.c.i += 1;
                if text.contains('\0') {
                    return Err(error(at, "embedded NUL in pattern text"));
                }
                self.check_pattern_ty(ty, Type::TEXT, at, "text")?;
                Ok(Pattern::Text(text))
            }
            _ => Err(self.c.err("expected pattern")),
        }
    }
    fn at_statement_start(&self) -> bool {
        match self.c.kind() {
            Kind::Let | Kind::If | Kind::Print | Kind::Return => true,
            Kind::Name(n)
                if matches!(n.as_str(), "var" | "while" | "for" | "break" | "continue") =>
            {
                true
            }
            Kind::Name(_) => self
                .c
                .tokens
                .get(self.c.i + 1)
                .is_some_and(|t| t.kind == Kind::Equal),
            _ => false,
        }
    }
    fn arm_body(&mut self, expected: Option<Type>) -> Result<Expr> {
        if self.c.kind() != &Kind::LBrace {
            let mut value = self.expr_expected(0, expected)?;
            self.consume_if_owned_local(&mut value)?;
            return Ok(value);
        }
        let at = self.c.tokens[self.c.i].at;
        self.c.i += 1;
        let outer = self.names.clone();
        let first_local = self.locals.len();
        self.expr_block_loops.push(self.loops.len());
        let mut stmts = Vec::new();
        let mut terminal = false;
        loop {
            if self.c.kind() == &Kind::RBrace {
                break;
            }
            if terminal {
                self.expr_block_loops.pop();
                return Err(self.c.err("unreachable statement"));
            }
            if self.at_statement_start() {
                let (stmt, ends) = self.statement()?;
                terminal = ends;
                stmts.push(stmt);
            } else {
                break;
            }
        }
        let value = if self.c.kind() == &Kind::RBrace {
            if !terminal {
                self.expr_block_loops.pop();
                return Err(self.c.err("match arm block must end with an expression"));
            }
            let ty = expected.ok_or_else(|| {
                error(
                    at,
                    "match arm returns without a value; add a result annotation",
                )
            })?;
            Expr {
                ty,
                kind: ExprKind::Unreachable,
                at,
            }
        } else {
            let mut value = self.expr_expected(0, expected)?;
            self.consume_if_owned_local(&mut value)?;
            value
        };
        self.c.need(Kind::RBrace)?;
        self.expr_block_loops.pop();
        let mut drops = Vec::new();
        for slot in (first_local..self.locals.len()).rev() {
            if self.c.types.owns_resources(self.locals[slot]) {
                drops.push(slot);
            }
        }
        self.names = outer;
        let ty = value.ty;
        Ok(Expr {
            ty,
            kind: ExprKind::Block(stmts, drops, Box::new(value)),
            at,
        })
    }
    fn match_expression(&mut self, at: usize, expected: Option<Type>) -> Result<(Type, ExprKind)> {
        let mut scrutinee = self.expr(0)?;
        self.consume_if_owned_local(&mut scrutinee)?;
        let scrutinee_ty = scrutinee.ty;
        self.c.need(Kind::LBrace)?;
        let incoming = self.moved.clone();
        let mut all_moved = incoming.clone();
        let mut arms: Vec<MatchArm> = Vec::new();
        let mut result_ty = expected;
        while self.c.kind() != &Kind::RBrace {
            if self.c.kind() == &Kind::End {
                return Err(self.c.err("expected `}`"));
            }
            let outer_names = self.names.clone();
            self.moved = incoming.clone();
            let mut pat_at = 0;
            let pattern = self.pattern(scrutinee_ty, &mut pat_at)?;
            self.c.need(Kind::FatArrow)?;
            let mut body = self.arm_body(result_ty)?;
            self.consume_if_owned_local(&mut body)?;
            if let Some(want) = result_ty {
                self.check(&body, want, "match arm")?;
            } else {
                result_ty = Some(body.ty);
            }
            let arm_moved = std::mem::replace(&mut self.moved, incoming.clone());
            all_moved.extend(arm_moved);
            let mut drops = Vec::new();
            collect_bindings(&pattern, &mut drops);
            drops.retain(|&slot| self.c.types.owns_resources(self.locals[slot]));
            drops.reverse();
            let previous: Vec<&Pattern> = arms.iter().map(|arm| &arm.pattern).collect();
            if !pattern_useful(&previous, &pattern, scrutinee_ty, self.c.types) {
                return Err(error(pat_at, "unreachable match arm"));
            }
            self.names = outer_names;
            arms.push(MatchArm {
                pattern,
                body,
                drops,
            });
            if self.c.eat(&Kind::Comma) {
                continue;
            }
            if self.c.kind() == &Kind::RBrace {
                break;
            }
            return Err(self.c.err("expected `,` or `}` after match arm"));
        }
        if arms.is_empty() {
            return Err(error(at, "match requires at least one arm"));
        }
        self.c.need(Kind::RBrace)?;
        self.moved = all_moved;
        let patterns: Vec<&Pattern> = arms.iter().map(|arm| &arm.pattern).collect();
        if pattern_useful(&patterns, &Pattern::Wild, scrutinee_ty, self.c.types) {
            return Err(error(at, "non-exhaustive match"));
        }
        let ty = result_ty.ok_or_else(|| error(at, "cannot infer match result type"))?;
        Ok((ty, ExprKind::Match(Box::new(scrutinee), arms)))
    }
    fn none_constructor(&mut self, at: usize, expected: Option<Type>) -> Result<(Type, ExprKind)> {
        let Some(t) = expected else {
            return Err(error(
                at,
                "cannot infer Option element type; add a type annotation",
            ));
        };
        if !self.c.types.is_option(t) {
            return Err(error(
                at,
                &format!(
                    "expected Option type for None, found {}",
                    self.c.types.label(t)
                ),
            ));
        }
        Ok((t, ExprKind::OptionNone))
    }
    fn constructor(
        &mut self,
        name: &str,
        at: usize,
        expected: Option<Type>,
    ) -> Result<(Type, ExprKind)> {
        match name {
            "Ok" | "Err" => {
                let Some(t) = expected else {
                    return Err(error(
                        at,
                        &format!(
                            "cannot infer Result {} type for {name}; add a type annotation",
                            if name == "Ok" { "error" } else { "value" }
                        ),
                    ));
                };
                let TypeKind::Result(value, error) = self.c.types.kind(t) else {
                    return Err(error(
                        at,
                        &format!(
                            "{name} requires a Result context, found {}",
                            self.c.types.label(t)
                        ),
                    ));
                };
                let (payload_ty, payload_role) = if name == "Ok" {
                    (value, "payload")
                } else {
                    (error, "payload")
                };
                let mut arg = self.expr_expected(0, Some(payload_ty))?;
                self.c.need(Kind::RParen)?;
                self.check(&arg, payload_ty, payload_role)?;
                self.move_local_if_owned(&mut arg, payload_ty)?;
                let kind = if name == "Ok" {
                    ExprKind::ResultOk(Box::new(arg))
                } else {
                    ExprKind::ResultErr(Box::new(arg))
                };
                Ok((t, kind))
            }
            "Some" => match expected {
                Some(t) if self.c.types.is_option(t) => {
                    let TypeKind::Option(value) = self.c.types.kind(t) else {
                        unreachable!("option kind")
                    };
                    let mut arg = self.expr_expected(0, Some(value))?;
                    self.c.need(Kind::RParen)?;
                    self.check(&arg, value, "payload")?;
                    self.move_local_if_owned(&mut arg, value)?;
                    Ok((t, ExprKind::OptionSome(Box::new(arg))))
                }
                Some(t) => Err(error(
                    at,
                    &format!(
                        "Some requires an Option context, found {}",
                        self.c.types.label(t)
                    ),
                )),
                None => {
                    let mut arg = self.expr(0)?;
                    self.c.need(Kind::RParen)?;
                    let value = arg.ty;
                    self.move_local_if_owned(&mut arg, value)?;
                    let t = self.c.types.intern(TypeKind::Option(value));
                    self.c
                        .types
                        .validate_layout(t)
                        .map_err(|e| error(at, &e.to_string()))?;
                    Ok((t, ExprKind::OptionSome(Box::new(arg))))
                }
            },
            _ => unreachable!("constructor name"),
        }
    }
    fn signature(&mut self, name: &str, at: usize) -> Result<CallSig> {
        let (params, ret, user_call) = match name {
            "argInt" => (vec![(Type::INT, BorrowKind::Value)], Type::INT, false),
            "readInt" | "argc" => (vec![], Type::INT, false),
            "tryReadInt" => (vec![], Type::INT_RESULT, false),
            "okInt" | "errorInt" => (
                vec![(Type::INT, BorrowKind::Value)],
                Type::INT_RESULT,
                false,
            ),
            "tryAdd" | "trySub" | "tryMul" | "tryDiv" => (
                vec![
                    (Type::INT, BorrowKind::Value),
                    (Type::INT, BorrowKind::Value),
                ],
                Type::INT_RESULT,
                false,
            ),
            "bufferNew" | "bufferError" => (
                vec![(Type::INT, BorrowKind::Value)],
                Type::BUFFER_RESULT,
                false,
            ),
            "bufferTryNew" => (
                vec![(Type::INT, BorrowKind::Value)],
                self.c.types.intern(TypeKind::Option(Type::BUFFER)),
                false,
            ),
            _ => {
                let f = self
                    .funcs
                    .get(name)
                    .ok_or_else(|| error(at, &format!("unknown function `{name}`")))?;
                (
                    f.params.iter().map(|(_, t, mode)| (*t, *mode)).collect(),
                    f.ret,
                    true,
                )
            }
        };
        Ok(CallSig {
            params,
            ret,
            user_call,
        })
    }
    fn predicate_call(&mut self, name: &str, at: usize) -> Result<(Type, ExprKind)> {
        if self.c.eat(&Kind::RParen) {
            return Err(error(at, "wrong number of arguments"));
        }
        let first = self.expr(0)?;
        let first_ty = first.ty;
        let kind = self.c.types.kind(first_ty);
        match name {
            "isOk" | "isErr" => {
                if !matches!(kind, TypeKind::Result(_, _)) {
                    return Err(error(
                        first.at,
                        &format!(
                            "{name} requires a Result value, found {}",
                            self.c.types.label(first_ty)
                        ),
                    ));
                }
                self.c.need(Kind::RParen)?;
                Ok((Type::BOOL, ExprKind::Call(name.to_owned(), vec![first])))
            }
            "isSome" | "isNone" => {
                if !matches!(kind, TypeKind::Option(_)) {
                    return Err(error(
                        first.at,
                        &format!(
                            "{name} requires an Option value, found {}",
                            self.c.types.label(first_ty)
                        ),
                    ));
                }
                self.c.need(Kind::RParen)?;
                Ok((Type::BOOL, ExprKind::Call(name.to_owned(), vec![first])))
            }
            "errorCode" => {
                let TypeKind::Result(_, error_ty) = kind else {
                    return Err(error(
                        first.at,
                        &format!(
                            "errorCode requires a Result value, found {}",
                            self.c.types.label(first_ty)
                        ),
                    ));
                };
                if error_ty != Type::INT {
                    return Err(error(
                        first.at,
                        "errorCode requires a Result whose error type is Int",
                    ));
                }
                self.c.need(Kind::RParen)?;
                Ok((Type::INT, ExprKind::Call(name.to_owned(), vec![first])))
            }
            "valueOr" | "errorOr" => {
                let payload = match (name, kind) {
                    ("valueOr", TypeKind::Result(value, _))
                    | ("valueOr", TypeKind::Option(value)) => value,
                    ("errorOr", TypeKind::Result(_, error)) => error,
                    _ => {
                        return Err(error(
                            first.at,
                            &format!(
                                "{name} requires a {} value, found {}",
                                if name == "valueOr" {
                                    "Result or Option"
                                } else {
                                    "Result"
                                },
                                self.c.types.label(first_ty)
                            ),
                        ));
                    }
                };
                if self.c.types.owns_resources(payload) {
                    return Err(error(
                        first.at,
                        &format!(
                            "{name} cannot copy owned payload {}",
                            self.c.types.label(payload)
                        ),
                    ));
                }
                self.c.need(Kind::Comma)?;
                if self.c.kind() == &Kind::RParen {
                    return Err(self.c.err("expected argument after `,`"));
                }
                let fallback = self.expr_expected(0, Some(payload))?;
                self.c.need(Kind::RParen)?;
                self.check(&fallback, payload, "fallback")?;
                Ok((
                    payload,
                    ExprKind::Call(name.to_owned(), vec![first, fallback]),
                ))
            }
            _ => unreachable!("predicate builtin"),
        }
    }
    fn buffer_call(&mut self, name: &str, at: usize) -> Result<(Type, ExprKind)> {
        if self.c.eat(&Kind::RParen) {
            return Err(error(at, "wrong number of arguments"));
        }
        let first = self.expr(0)?;
        if !self.c.types.is_buffer_wrapper(first.ty) {
            return Err(error(
                first.at,
                &format!(
                    "{name} requires Result<Buffer, Int> or Option<Buffer>, found {}",
                    self.c.types.label(first.ty)
                ),
            ));
        }
        let mut args = vec![first];
        if matches!(name, "bufferPush" | "bufferGet") {
            self.c.need(Kind::Comma)?;
            if self.c.kind() == &Kind::RParen {
                return Err(self.c.err("expected argument after `,`"));
            }
            let second = self.expr_expected(0, Some(Type::INT))?;
            self.check(&second, Type::INT, "argument")?;
            self.c.need(Kind::RParen)?;
            args.push(second);
        } else {
            self.c.need(Kind::RParen)?;
        }
        if name == "bufferPush" {
            let ExprKind::Local(slot) = args[0].kind else {
                return Err(error(
                    args[0].at,
                    "bufferPush requires a mutable buffer binding",
                ));
            };
            let mutable = self.mutable_borrowed.contains(&slot)
                || self
                    .names
                    .values()
                    .any(|&(candidate, mutable)| candidate == slot && mutable);
            if !mutable {
                return Err(error(
                    args[0].at,
                    "bufferPush requires a mutable buffer binding",
                ));
            }
            if self
                .active_borrows
                .iter()
                .any(|(borrowed, _)| *borrowed == slot)
            {
                return Err(error(
                    args[0].at,
                    "cannot mutate owned value while it is borrowed",
                ));
            }
        }
        for arg in &args {
            if self.c.types.owns_resources(arg.ty)
                && let ExprKind::Local(slot) = arg.kind
                && self.moved.contains(&slot)
            {
                return Err(error(arg.at, "owned value moved during borrowed access"));
            }
        }
        let ret = match name {
            "bufferPush" | "bufferGet" => Type::INT_RESULT,
            "bufferLen" => Type::INT,
            _ => unreachable!("buffer builtin"),
        };
        Ok((ret, ExprKind::Call(name.to_owned(), args)))
    }
    fn call(&mut self, name: &str, at: usize, expected: Option<Type>) -> Result<(Type, ExprKind)> {
        match name {
            "Ok" | "Err" | "Some" => return self.constructor(name, at, expected),
            "None" => {
                if !self.c.eat(&Kind::RParen) {
                    return Err(self.c.err("None takes no arguments"));
                }
                return self.none_constructor(at, expected);
            }
            "isOk" | "isErr" | "isSome" | "isNone" | "valueOr" | "errorOr" | "errorCode" => {
                return self.predicate_call(name, at);
            }
            "bufferPush" | "bufferLen" | "bufferGet" => return self.buffer_call(name, at),
            _ => {}
        }
        let CallSig {
            params,
            ret,
            user_call,
        } = self.signature(name, at)?;
        let saved_borrows = self.active_borrows.len();
        let mut args = Vec::new();
        if !self.c.eat(&Kind::RParen) {
            loop {
                let (want, want_mode) = params
                    .get(args.len())
                    .copied()
                    .ok_or_else(|| error(at, "wrong number of arguments"))?;
                if self.c.eat(&Kind::Amp) {
                    let amp_at = self.c.tokens[self.c.i - 1].at;
                    let mode = if self.c.eat(&Kind::Name("mut".into())) {
                        BorrowKind::Mutable
                    } else {
                        BorrowKind::Shared
                    };
                    if want_mode == BorrowKind::Value {
                        return Err(error(
                            amp_at,
                            "cannot pass borrowed argument `&` to value parameter",
                        ));
                    }
                    if mode != want_mode {
                        return Err(error(
                            amp_at,
                            if want_mode == BorrowKind::Mutable {
                                "expected exclusive mutable argument `&mut` for parameter"
                            } else {
                                "cannot pass mutable borrow `&mut` to read-only parameter"
                            },
                        ));
                    }
                    let inner = self.expr_expected(0, Some(want))?;
                    self.check(&inner, want, "argument")?;
                    if let Some(slot) = root_local(&inner) {
                        let is_mutable = self.mutable_borrowed.contains(&slot)
                            || self
                                .names
                                .values()
                                .any(|&(candidate, mutable)| candidate == slot && mutable);
                        if mode == BorrowKind::Mutable && !is_mutable {
                            return Err(error(amp_at, "mutable borrow requires a mutable binding"));
                        }
                        if self.active_borrows.iter().any(|(active, active_mode)| {
                            *active == slot
                                && (mode == BorrowKind::Mutable
                                    || *active_mode == BorrowKind::Mutable)
                        }) {
                            return Err(error(amp_at, "conflicting borrow of the same value"));
                        }
                        self.active_borrows.push((slot, mode));
                    } else if mode == BorrowKind::Mutable {
                        return Err(error(
                            amp_at,
                            "mutable borrow argument must refer to a local binding",
                        ));
                    }
                    args.push(Expr {
                        ty: want,
                        kind: ExprKind::Borrow(mode, Box::new(inner)),
                        at: amp_at,
                    });
                } else {
                    if want_mode != BorrowKind::Value {
                        return Err(error(
                            self.c.tokens[self.c.i].at,
                            "expected borrowed argument `&` for borrowed parameter",
                        ));
                    }
                    let mut arg = self.expr_expected(0, Some(want))?;
                    self.check(&arg, want, "argument")?;
                    if user_call {
                        self.move_local_if_owned(&mut arg, want)?;
                    }
                    args.push(arg);
                }
                if self.c.eat(&Kind::RParen) {
                    break;
                }
                self.c.need(Kind::Comma)?;
                if self.c.kind() == &Kind::RParen {
                    return Err(self.c.err("expected argument after `,`"));
                }
            }
        }
        self.active_borrows.truncate(saved_borrows);
        if args.len() != params.len() {
            return Err(error(at, "wrong number of arguments"));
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
        Ok((ret, ExprKind::Call(name.to_owned(), args)))
    }
    fn expression(&mut self, min: u8, expected: Option<Type>) -> Result<Expr> {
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
            Kind::Match => self.match_expression(at, expected)?,
            Kind::Name(n) if self.c.eat(&Kind::LParen) => self.call(&n, at, expected)?,
            Kind::Name(n)
                if self.c.types.enum_by_name(&n).is_some() && self.c.kind() == &Kind::Dot =>
            {
                self.enum_literal(&n, at)?
            }
            Kind::Name(n)
                if self.c.types.struct_by_name(&n).is_some() && self.c.kind() == &Kind::LBrace =>
            {
                self.struct_literal(&n, at)?
            }
            Kind::Name(n) if n == "None" => self.none_constructor(at, expected)?,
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
                let x = self.expr_expected(0, expected)?;
                self.c.need(Kind::RParen)?;
                (x.ty, x.kind)
            }
            Kind::Amp => {
                return Err(error(
                    at,
                    "borrow `&` is only allowed for borrowed function parameters",
                ));
            }
            _ => return Err(error(at, "expected expression")),
        };
        let mut left = Expr { ty, kind, at };
        loop {
            if self.c.eat(&Kind::Dot) {
                let dot_at = self.c.tokens[self.c.i - 1].at;
                let field_at = self.c.tokens[self.c.i].at;
                let field_name = self.c.name()?;
                let TypeKind::Struct(struct_id) = self.c.types.kind(left.ty) else {
                    return Err(error(
                        dot_at,
                        &format!(
                            "field access requires a struct value, found {}",
                            self.c.types.label(left.ty)
                        ),
                    ));
                };
                let def = self.c.types.struct_def(struct_id);
                let Some((field_idx, &(_, field_ty))) = def
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, (f, _))| f == &field_name)
                else {
                    return Err(error(
                        field_at,
                        &format!("unknown field `{field_name}` on struct `{}`", def.name),
                    ));
                };
                left = Expr {
                    ty: field_ty,
                    kind: ExprKind::Field(Box::new(left), field_idx),
                    at: dot_at,
                };
                continue;
            }
            if !self.c.eat(&Kind::Question) {
                break;
            }
            let q_at = self.c.tokens[self.c.i - 1].at;
            let operand_ty = left.ty;
            self.consume_if_owned_local(&mut left)?;
            let result_ty = self
                .result
                .ok_or_else(|| error(q_at, "`?` outside value function"))?;
            let payload = match (self.c.types.kind(operand_ty), self.c.types.kind(result_ty)) {
                (TypeKind::Result(value, error), TypeKind::Result(_, target_error))
                    if error == target_error =>
                {
                    value
                }
                (TypeKind::Option(value), TypeKind::Option(_)) => value,
                (TypeKind::Result(_, _), _) => {
                    return Err(error(
                        q_at,
                        &format!(
                            "`?` on {} requires function result Result with the same error type, found {}",
                            self.c.types.label(operand_ty),
                            self.c.types.label(result_ty)
                        ),
                    ));
                }
                (TypeKind::Option(_), _) => {
                    return Err(error(
                        q_at,
                        &format!(
                            "`?` on {} requires an Option function result, found {}",
                            self.c.types.label(operand_ty),
                            self.c.types.label(result_ty)
                        ),
                    ));
                }
                _ => {
                    return Err(error(
                        q_at,
                        &format!(
                            "`?` requires a Result or Option value, found {}",
                            self.c.types.label(operand_ty)
                        ),
                    ));
                }
            };
            left = Expr {
                ty: payload,
                kind: ExprKind::Propagate(Box::new(left)),
                at: q_at,
            };
        }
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
            let expected_ty = match op {
                Kind::Or | Kind::And => Type::BOOL,
                Kind::BangEqual | Kind::EqualEqual => left.ty,
                _ => Type::INT,
            };
            let scalar = |t: Type| matches!(t, Type::INT | Type::BOOL | Type::TEXT);
            if !scalar(left.ty) || !scalar(right.ty) {
                return Err(error(
                    at,
                    "owned or result values must be handled with their typed operations",
                ));
            }
            self.check(&left, expected_ty, "operand")?;
            self.check(&right, expected_ty, "operand")?;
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
                let value = self.expr_expected(0, Some(ty))?;
                self.check(&value, ty, "return value")?;
                self.reject_owned_field(&value)?;
                if self.c.types.owns_resources(ty)
                    && let ExprKind::Local(slot) = value.kind
                    && self.borrowed.contains(&slot)
                {
                    return Err(error(value.at, "cannot return borrowed owned value"));
                }
                return Ok((Stmt::Return(value), true));
            }
            Kind::Print => {
                self.c.need(Kind::LParen)?;
                let value = self.expr(0)?;
                if !matches!(value.ty, Type::INT | Type::BOOL | Type::TEXT) {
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
                if self
                    .expr_block_loops
                    .last()
                    .is_some_and(|&depth| self.loops.len() <= depth)
                {
                    return Err(error(at, "loop control cannot cross a match arm block"));
                }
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
                let slot_ty = self.locals[slot];
                let x = self.expr_expected(0, Some(slot_ty))?;
                self.check(&x, slot_ty, "assignment")?;
                self.reject_owned_field(&x)?;
                if self.c.types.owns_resources(slot_ty) && matches!(x.kind, ExprKind::Local(_)) {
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
        let annotated = if self.c.eat(&Kind::Colon) {
            let t = self.c.ty()?;
            if !t.materializable() {
                return Err(self
                    .c
                    .err("Buffer must be wrapped in Result<Buffer, Int> or Option<Buffer>"));
            }
            Some(t)
        } else {
            None
        };
        self.c.need(Kind::Equal)?;
        let e = self.expr_expected(0, annotated)?;
        if let Some(t) = annotated {
            self.check(&e, t, "binding")?;
        }
        self.reject_owned_field(&e)?;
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

fn root_local(e: &Expr) -> Option<usize> {
    match &e.kind {
        ExprKind::Local(slot) => Some(*slot),
        ExprKind::Field(base, _) => root_local(base),
        _ => None,
    }
}

fn skip_braced(c: &mut Cursor<'_>) -> Result<()> {
    c.need(Kind::LBrace)?;
    let mut depth = 1;
    while depth > 0 {
        match c.kind() {
            Kind::LBrace => depth += 1,
            Kind::RBrace => depth -= 1,
            Kind::End => return Err(c.err("expected `}`")),
            _ => {}
        }
        c.i += 1;
    }
    Ok(())
}

pub fn parse(source: &str) -> Result<Program> {
    let tokens = lex(source)?;
    let mut types = Types::default();
    let mut c = Cursor {
        tokens: &tokens,
        i: 0,
        types: &mut types,
    };
    let mut struct_decls = Vec::new();
    let mut enum_decls = Vec::new();
    let mut fn_starts = Vec::new();
    while !matches!(c.kind(), Kind::End) {
        if c.eat(&Kind::Struct) {
            let decl_at = c.tokens[c.i].at;
            let name = c.name()?;
            if matches!(
                name.as_str(),
                "Int"
                    | "Bool"
                    | "Text"
                    | "Buffer"
                    | "IntResult"
                    | "Result"
                    | "Option"
                    | "Ok"
                    | "Err"
                    | "Some"
                    | "None"
            ) || c.types.named_type(&name).is_some()
            {
                return Err(error(decl_at, "duplicate or reserved struct name"));
            }
            let (struct_id, struct_ty) = c.types.declare_struct(name);
            let body_start = c.i;
            skip_braced(&mut c)?;
            struct_decls.push((struct_id, struct_ty, decl_at, body_start));
        } else if c.eat(&Kind::Enum) {
            let decl_at = c.tokens[c.i].at;
            let name = c.name()?;
            if matches!(
                name.as_str(),
                "Int"
                    | "Bool"
                    | "Text"
                    | "Buffer"
                    | "IntResult"
                    | "Result"
                    | "Option"
                    | "Ok"
                    | "Err"
                    | "Some"
                    | "None"
            ) || c.types.named_type(&name).is_some()
            {
                return Err(error(decl_at, "duplicate or reserved enum name"));
            }
            let (enum_id, enum_ty) = c.types.declare_enum(name);
            let body_start = c.i;
            skip_braced(&mut c)?;
            enum_decls.push((enum_id, enum_ty, decl_at, body_start));
        } else if c.eat(&Kind::Fn) {
            fn_starts.push(c.i);
            // Advance to opening brace of function body and skip it.
            while !matches!(c.kind(), Kind::LBrace | Kind::End) {
                c.i += 1;
            }
            skip_braced(&mut c)?;
        } else {
            return Err(c.err("expected `fn`, `struct`, or `enum`"));
        }
    }

    for &(struct_id, _, decl_at, body_start) in &struct_decls {
        c.i = body_start;
        c.need(Kind::LBrace)?;
        let mut fields: Vec<(String, Type)> = Vec::new();
        while !c.eat(&Kind::RBrace) {
            if c.kind() == &Kind::End {
                return Err(c.err("expected `}`"));
            }
            let field_at = c.tokens[c.i].at;
            let field_name = c.name()?;
            if fields.iter().any(|(f, _)| f == &field_name) {
                return Err(error(field_at, "duplicate struct field"));
            }
            c.need(Kind::Colon)?;
            let field_ty = c.type_at_depth(0)?;
            if !field_ty.materializable() {
                return Err(
                    c.err("Buffer must be wrapped in Result<Buffer, Int> or Option<Buffer>")
                );
            }
            fields.push((field_name, field_ty));
            if fields.len() > 64 {
                return Err(c.err("struct exceeds maximum of 64 fields"));
            }
            if c.eat(&Kind::Comma) {
                continue;
            }
            if c.kind() == &Kind::RBrace {
                continue;
            }
            return Err(c.err("expected `,` or `}` after struct field"));
        }
        if fields.is_empty() {
            return Err(error(decl_at, "struct must declare at least one field"));
        }
        c.types.set_struct_fields(struct_id, fields);
    }

    for &(enum_id, _, decl_at, body_start) in &enum_decls {
        c.i = body_start;
        c.need(Kind::LBrace)?;
        let mut variants = Vec::new();
        while !c.eat(&Kind::RBrace) {
            if c.kind() == &Kind::End {
                return Err(c.err("expected `}`"));
            }
            let variant_at = c.tokens[c.i].at;
            let name = c.name()?;
            if variants
                .iter()
                .any(|variant: &crate::types::EnumVariant| variant.name == name)
            {
                return Err(error(variant_at, "duplicate enum variant"));
            }
            let mut fields = Vec::new();
            if c.eat(&Kind::LParen) {
                if c.kind() == &Kind::RParen {
                    return Err(c.err("enum variant payload must contain one type"));
                }
                let field_ty = c.type_at_depth(0)?;
                if !field_ty.materializable() {
                    return Err(
                        c.err("Buffer must be wrapped in Result<Buffer, Int> or Option<Buffer>")
                    );
                }
                fields.push(field_ty);
                if c.eat(&Kind::Comma) {
                    return Err(c.err("enum variants support at most one payload"));
                }
                c.need(Kind::RParen)?;
            }
            variants.push(crate::types::EnumVariant { name, fields });
            if variants.len() > 64 {
                return Err(c.err("enum exceeds maximum of 64 variants"));
            }
            if c.eat(&Kind::Comma) {
                continue;
            }
            if c.kind() != &Kind::RBrace {
                return Err(c.err("expected `,` or `}` after enum variant"));
            }
        }
        if variants.is_empty() {
            return Err(error(decl_at, "enum must declare at least one variant"));
        }
        c.types.set_enum_variants(enum_id, variants);
    }

    c.types
        .check_struct_cycles()
        .map_err(|msg| error(0, &msg))?;
    for &(_, struct_ty, decl_at, _) in &struct_decls {
        c.types
            .validate_layout(struct_ty)
            .map_err(|e| error(decl_at, &e.to_string()))?;
    }
    for &(_, enum_ty, decl_at, _) in &enum_decls {
        c.types
            .validate_layout(enum_ty)
            .map_err(|e| error(decl_at, &e.to_string()))?;
    }

    let mut order = Vec::new();
    let mut funcs = HashMap::new();
    for fn_start in fn_starts {
        c.i = fn_start;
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
                | "isErr"
                | "isSome"
                | "isNone"
                | "valueOr"
                | "errorOr"
                | "errorCode"
                | "Ok"
                | "Err"
                | "Some"
                | "None"
                | "bufferNew"
                | "bufferTryNew"
                | "bufferError"
                | "bufferPush"
                | "bufferLen"
                | "bufferGet"
        ) || funcs.contains_key(&name)
            || c.types.named_type(&name).is_some()
        {
            return Err(error(decl_at, "duplicate function or reserved function"));
        }
        let mut params = Vec::new();
        c.need(Kind::LParen)?;
        if !c.eat(&Kind::RParen) {
            loop {
                let n = c.name()?;
                if params.iter().any(|(p, _, _)| p == &n) {
                    return Err(c.err("duplicate parameter"));
                }
                let (t, mode) = if c.eat(&Kind::Colon) {
                    let mode = if c.eat(&Kind::Amp) {
                        if c.eat(&Kind::Name("mut".into())) {
                            BorrowKind::Mutable
                        } else {
                            BorrowKind::Shared
                        }
                    } else {
                        BorrowKind::Value
                    };
                    (c.ty()?, mode)
                } else {
                    (Type::INT, BorrowKind::Value)
                };
                if !t.materializable() {
                    return Err(
                        c.err("Buffer must be wrapped in Result<Buffer, Int> or Option<Buffer>")
                    );
                }
                params.push((n, t, mode));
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
            return Err(c.err("Buffer must be wrapped in Result<Buffer, Int> or Option<Buffer>"));
        }
        let body = c.i;
        skip_braced(&mut c)?;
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
            borrowed: HashSet::new(),
            mutable_borrowed: HashSet::new(),
            active_borrows: Vec::new(),
            expr_block_loops: Vec::new(),
        };
        let mut mutable_borrowed = HashSet::new();
        for (p, t, mode) in &f.params {
            let slot = b.bind(p.clone(), *t, false)?;
            if *mode != BorrowKind::Value {
                b.borrowed.insert(slot);
            }
            if *mode == BorrowKind::Mutable {
                mutable_borrowed.insert(slot);
            }
        }
        b.mutable_borrowed = mutable_borrowed;
        let (body, returns) = b.block()?;
        if result.is_some() && !returns {
            return Err(error(tokens[b.c.i - 1].at, "missing return on some paths"));
        }
        functions.push(Function {
            name: f.name.clone(),
            at: f.at,
            local_names: b.local_names,
            params: f.params.len(),
            param_modes: f.params.iter().map(|(_, _, mode)| *mode).collect(),
            result,
            locals: b.locals,
            body,
        });
    }
    let program = Program { functions, types };
    verify(&program)?;
    Ok(program)
}

fn collect_bindings(pattern: &Pattern, slots: &mut Vec<usize>) {
    match pattern {
        Pattern::Bind(slot) => slots.push(*slot),
        Pattern::Ok(sub) | Pattern::Err(sub) | Pattern::Some(sub) => collect_bindings(sub, slots),
        Pattern::Variant(_, Some(sub)) => collect_bindings(sub, slots),
        Pattern::Wild
        | Pattern::Int(_)
        | Pattern::Bool(_)
        | Pattern::Text(_)
        | Pattern::None
        | Pattern::Variant(_, None) => {}
    }
}

fn pattern_covered(rows: &[&Pattern], ty: Type, types: &Types) -> bool {
    if rows.is_empty() {
        return false;
    }
    if rows
        .iter()
        .any(|p| matches!(p, Pattern::Wild | Pattern::Bind(_)))
    {
        return true;
    }
    match types.kind(ty) {
        TypeKind::Int | TypeKind::Text | TypeKind::Buffer | TypeKind::Struct(_) => false,
        TypeKind::Bool => {
            let has = |wanted: bool| {
                rows.iter()
                    .any(|p| matches!(p, Pattern::Bool(b) if *b == wanted))
            };
            has(true) && has(false)
        }
        TypeKind::Result(value, error) => {
            let ok: Vec<&Pattern> = rows
                .iter()
                .filter_map(|p| match p {
                    Pattern::Ok(sub) => Some(&**sub),
                    _ => None,
                })
                .collect();
            let err: Vec<&Pattern> = rows
                .iter()
                .filter_map(|p| match p {
                    Pattern::Err(sub) => Some(&**sub),
                    _ => None,
                })
                .collect();
            pattern_covered(&ok, value, types) && pattern_covered(&err, error, types)
        }
        TypeKind::Option(value) => {
            let has_none = rows.iter().any(|p| matches!(p, Pattern::None));
            let some: Vec<&Pattern> = rows
                .iter()
                .filter_map(|p| match p {
                    Pattern::Some(sub) => Some(&**sub),
                    _ => None,
                })
                .collect();
            has_none && pattern_covered(&some, value, types)
        }
        TypeKind::Enum(enum_id) => {
            types
                .enum_def(enum_id)
                .variants
                .iter()
                .enumerate()
                .all(|(tag, variant)| {
                    let specialized: Vec<&Pattern> = rows
                        .iter()
                        .filter_map(|pattern| match pattern {
                            Pattern::Variant(candidate, payload) if *candidate == tag => {
                                payload.as_deref()
                            }
                            _ => None,
                        })
                        .collect();
                    if variant.fields.is_empty() {
                        rows.iter().any(|pattern| {
                        matches!(pattern, Pattern::Variant(candidate, None) if *candidate == tag)
                    })
                    } else {
                        pattern_covered(&specialized, variant.fields[0], types)
                    }
                })
        }
    }
}

/// Usefulness for a single scrutinised value (Maranget-style specialization).
fn pattern_useful(rows: &[&Pattern], q: &Pattern, ty: Type, types: &Types) -> bool {
    if rows
        .iter()
        .any(|p| matches!(p, Pattern::Wild | Pattern::Bind(_)))
    {
        return false;
    }
    match q {
        Pattern::Wild | Pattern::Bind(_) => !pattern_covered(rows, ty, types),
        Pattern::Bool(b) => !rows.iter().any(|p| matches!(p, Pattern::Bool(x) if x == b)),
        Pattern::Int(n) => !rows.iter().any(|p| matches!(p, Pattern::Int(x) if x == n)),
        Pattern::Text(s) => !rows.iter().any(|p| matches!(p, Pattern::Text(x) if x == s)),
        Pattern::None => !rows.iter().any(|p| matches!(p, Pattern::None)),
        Pattern::Ok(sub) | Pattern::Err(sub) => {
            let is_ok = matches!(q, Pattern::Ok(_));
            let sub_ty = match types.kind(ty) {
                TypeKind::Result(value, error) => {
                    if is_ok {
                        value
                    } else {
                        error
                    }
                }
                _ => return true,
            };
            let specialized: Vec<&Pattern> = rows
                .iter()
                .filter_map(|p| match (p, is_ok) {
                    (Pattern::Ok(inner), true) | (Pattern::Err(inner), false) => Some(&**inner),
                    _ => None,
                })
                .collect();
            pattern_useful(&specialized, sub, sub_ty, types)
        }
        Pattern::Some(sub) => {
            let TypeKind::Option(value) = types.kind(ty) else {
                return true;
            };
            let specialized: Vec<&Pattern> = rows
                .iter()
                .filter_map(|p| match p {
                    Pattern::Some(inner) => Some(&**inner),
                    _ => None,
                })
                .collect();
            pattern_useful(&specialized, sub, value, types)
        }
        Pattern::Variant(tag, payload) => {
            let TypeKind::Enum(enum_id) = types.kind(ty) else {
                return true;
            };
            let Some(variant) = types.enum_def(enum_id).variants.get(*tag) else {
                return true;
            };
            if variant.fields.is_empty() {
                return !rows.iter().any(
                    |row| matches!(row, Pattern::Variant(candidate, None) if candidate == tag),
                );
            }
            let Some(sub) = payload else {
                return true;
            };
            let specialized: Vec<&Pattern> = rows
                .iter()
                .filter_map(|row| match row {
                    Pattern::Variant(candidate, Some(inner)) if candidate == tag => Some(&**inner),
                    _ => None,
                })
                .collect();
            pattern_useful(&specialized, sub, variant.fields[0], types)
        }
    }
}

/// Validate structural invariants of typed IR before lowering. The parser
/// enforces these while building expressions; the verifier re-checks them after
/// optimization and in tests so backend lowering never receives invalid IR.
pub fn verify(program: &Program) -> Result<()> {
    program
        .types
        .check_struct_cycles()
        .map_err(|msg| error(0, &msg))?;
    let mut functions = HashMap::new();
    for function in &program.functions {
        if functions.insert(function.name.as_str(), function).is_some() {
            return Err(error(function.at, "duplicate function in typed IR"));
        }
    }
    for function in &program.functions {
        if function.locals.len() != function.local_names.len() {
            return Err(error(function.at, "local type and name counts differ"));
        }
        if function.params > function.locals.len() {
            return Err(error(function.at, "parameter count exceeds locals"));
        }
        if function.param_modes.len() != function.params {
            return Err(error(
                function.at,
                "borrowed parameter flags do not match parameter count",
            ));
        }
        for ty in &function.locals {
            validate_type(&program.types, *ty).map_err(|e| error(function.at, &e))?;
        }
        if let Some(ty) = function.result {
            validate_type(&program.types, ty).map_err(|e| error(function.at, &e))?;
        }
        let mut check = Verify {
            program,
            functions: &functions,
            function,
        };
        check.block(&function.body)?;
    }
    Ok(())
}

fn validate_type(types: &Types, ty: Type) -> std::result::Result<(), String> {
    if ty.index() >= types.len() {
        return Err(format!("unknown type identity {}", ty.index()));
    }
    types
        .validate_layout(ty)
        .map_err(|e| format!("invalid layout for {}: {e}", types.label(ty)))
}

struct Verify<'a> {
    program: &'a Program,
    functions: &'a HashMap<&'a str, &'a Function>,
    function: &'a Function,
}

impl Verify<'_> {
    fn is_borrowed(&self, slot: usize) -> bool {
        self.function
            .param_modes
            .get(slot)
            .is_some_and(|mode| *mode != BorrowKind::Value)
    }
    fn local(&self, slot: usize, at: usize) -> Result<Type> {
        self.function
            .locals
            .get(slot)
            .copied()
            .ok_or_else(|| error(at, "local slot out of bounds in typed IR"))
    }
    fn expect(&self, expr: &Expr, ty: Type, role: &str) -> Result<()> {
        if expr.ty == ty {
            Ok(())
        } else {
            Err(error(
                expr.at,
                &format!(
                    "IR verifier: expected {} {role}, found {}",
                    self.program.types.label(ty),
                    self.program.types.label(expr.ty)
                ),
            ))
        }
    }
    fn block(&mut self, body: &[Stmt]) -> Result<()> {
        for stmt in body {
            match stmt {
                Stmt::Set(slot, e) => {
                    let ty = self.local(*slot, e.at)?;
                    self.expr(e)?;
                    self.expect(e, ty, "assignment")?;
                    if self.program.types.owns_resources(ty)
                        && let ExprKind::Local(source) = &e.kind
                        && *source == *slot
                    {
                        return Err(error(e.at, "IR verifier: self-move during assignment"));
                    }
                }
                Stmt::Print(e) => {
                    self.expr(e)?;
                    if !matches!(e.ty, Type::INT | Type::BOOL | Type::TEXT) {
                        return Err(error(e.at, "IR verifier: non-scalar print operand"));
                    }
                }
                Stmt::Return(e) => {
                    let ty = self
                        .function
                        .result
                        .ok_or_else(|| error(e.at, "IR verifier: return in entry function"))?;
                    self.expr(e)?;
                    self.expect(e, ty, "return value")?;
                    if self.program.types.owns_resources(ty)
                        && let ExprKind::Local(slot) = e.kind
                        && self.is_borrowed(slot)
                    {
                        return Err(error(e.at, "IR verifier: return of borrowed owned value"));
                    }
                }
                Stmt::If(cond, yes, no) => {
                    self.expr(cond)?;
                    self.expect(cond, Type::BOOL, "condition")?;
                    self.block(yes)?;
                    self.block(no)?;
                }
                Stmt::While(cond, body) => {
                    self.expr(cond)?;
                    self.expect(cond, Type::BOOL, "condition")?;
                    self.block(body)?;
                }
                Stmt::For(index, bound, start, end, body) => {
                    for (slot, at) in [(*index, start.at), (*bound, end.at)] {
                        let ty = self.local(slot, at)?;
                        self.expect(
                            &Expr {
                                ty: Type::INT,
                                kind: ExprKind::Int(0),
                                at,
                            },
                            ty,
                            "range slot",
                        )?;
                    }
                    self.expr(start)?;
                    self.expect(start, Type::INT, "range start")?;
                    self.expr(end)?;
                    self.expect(end, Type::INT, "range end")?;
                    self.block(body)?;
                }
                Stmt::Break(drops) | Stmt::Continue(drops) => {
                    for slot in drops {
                        let ty = self.local(*slot, 0)?;
                        if !self.program.types.owns_resources(ty) {
                            return Err(error(0, "IR verifier: drop of copyable local"));
                        }
                        if self.is_borrowed(*slot) {
                            return Err(error(0, "IR verifier: drop of borrowed parameter"));
                        }
                    }
                }
                Stmt::Drop(slot) => {
                    let ty = self.local(*slot, 0)?;
                    if !self.program.types.owns_resources(ty) {
                        return Err(error(0, "IR verifier: drop of copyable local"));
                    }
                    if self.is_borrowed(*slot) {
                        return Err(error(0, "IR verifier: drop of borrowed parameter"));
                    }
                }
            }
        }
        Ok(())
    }
    fn expr(&mut self, e: &Expr) -> Result<()> {
        validate_type(&self.program.types, e.ty)?;
        let types = &self.program.types;
        match &e.kind {
            ExprKind::Int(_) => self.expect(e, Type::INT, "literal")?,
            ExprKind::Bool(_) => self.expect(e, Type::BOOL, "literal")?,
            ExprKind::Text(text) => {
                self.expect(e, Type::TEXT, "literal")?;
                if text.contains('\0') {
                    return Err(error(e.at, "IR verifier: embedded NUL in text"));
                }
            }
            ExprKind::Local(slot) | ExprKind::MoveLocal(slot) => {
                let ty = self.local(*slot, e.at)?;
                self.expect(e, ty, "local")?;
                if matches!(&e.kind, ExprKind::MoveLocal(_)) {
                    if !types.owns_resources(ty) {
                        return Err(error(e.at, "IR verifier: move of copyable local"));
                    }
                    if self.is_borrowed(*slot) {
                        return Err(error(e.at, "IR verifier: move of borrowed parameter"));
                    }
                }
            }
            ExprKind::Borrow(_, _) => {
                return Err(error(
                    e.at,
                    "IR verifier: borrow expression outside borrowed parameter",
                ));
            }
            ExprKind::StructLit(inits) => {
                let TypeKind::Struct(struct_id) = types.kind(e.ty) else {
                    return Err(error(
                        e.at,
                        "IR verifier: struct literal without struct type",
                    ));
                };
                if struct_id >= types.struct_count() {
                    return Err(error(e.at, "IR verifier: unknown struct id"));
                }
                let def = types.struct_def(struct_id);
                if inits.len() != def.fields.len() {
                    return Err(error(
                        e.at,
                        "IR verifier: struct literal field count mismatch",
                    ));
                }
                let mut seen = vec![false; def.fields.len()];
                for (idx, init) in inits {
                    if *idx >= def.fields.len() || seen[*idx] {
                        return Err(error(
                            e.at,
                            "IR verifier: invalid or duplicate struct literal field",
                        ));
                    }
                    seen[*idx] = true;
                    self.expr(init)?;
                    self.expect(init, def.fields[*idx].1, "struct field")?;
                }
            }
            ExprKind::EnumLit(tag, payload) => {
                let TypeKind::Enum(enum_id) = types.kind(e.ty) else {
                    return Err(error(
                        e.at,
                        "IR verifier: enum constructor without enum type",
                    ));
                };
                let Some(variant) = types.enum_def(enum_id).variants.get(*tag) else {
                    return Err(error(e.at, "IR verifier: enum variant index out of bounds"));
                };
                match (variant.fields.first(), payload) {
                    (Some(want), Some(value)) => {
                        self.expr(value)?;
                        self.expect(value, *want, "enum payload")?;
                    }
                    (None, None) => {}
                    _ => return Err(error(e.at, "IR verifier: enum payload mismatch")),
                }
            }
            ExprKind::Field(base, idx) => {
                self.expr(base)?;
                let TypeKind::Struct(struct_id) = types.kind(base.ty) else {
                    return Err(error(e.at, "IR verifier: field access on non-struct value"));
                };
                let def = types.struct_def(struct_id);
                let Some(&(_, field_ty)) = def.fields.get(*idx) else {
                    return Err(error(e.at, "IR verifier: field index out of bounds"));
                };
                self.expect(e, field_ty, "field access")?;
            }
            ExprKind::ResultOk(inner) => {
                let TypeKind::Result(value, _) = types.kind(e.ty) else {
                    return Err(error(
                        e.at,
                        "IR verifier: Ok constructor without Result type",
                    ));
                };
                self.expr(inner)?;
                self.expect(inner, value, "Ok payload")?;
            }
            ExprKind::ResultErr(inner) => {
                let TypeKind::Result(_, error) = types.kind(e.ty) else {
                    return Err(error(
                        e.at,
                        "IR verifier: Err constructor without Result type",
                    ));
                };
                self.expr(inner)?;
                self.expect(inner, error, "Err payload")?;
            }
            ExprKind::OptionSome(inner) => {
                let TypeKind::Option(value) = types.kind(e.ty) else {
                    return Err(error(
                        e.at,
                        "IR verifier: Some constructor without Option type",
                    ));
                };
                self.expr(inner)?;
                self.expect(inner, value, "Some payload")?;
            }
            ExprKind::OptionNone => {
                if !types.is_option(e.ty) {
                    return Err(error(e.at, "IR verifier: None without Option type"));
                }
            }
            ExprKind::Propagate(inner) => {
                self.expr(inner)?;
                let target = self
                    .function
                    .result
                    .ok_or_else(|| error(e.at, "IR verifier: propagation in entry function"))?;
                let payload = match (types.kind(inner.ty), types.kind(target)) {
                    (TypeKind::Result(value, error), TypeKind::Result(_, target_error))
                        if error == target_error =>
                    {
                        value
                    }
                    (TypeKind::Option(value), TypeKind::Option(_)) => value,
                    _ => {
                        return Err(error(e.at, "IR verifier: incompatible propagation wrapper"));
                    }
                };
                self.expect(e, payload, "propagated payload")?;
            }
            ExprKind::Match(scrutinee, arms) => {
                self.expr(scrutinee)?;
                if arms.is_empty() {
                    return Err(error(e.at, "IR verifier: empty match"));
                }
                let scrutinee_ty = scrutinee.ty;
                for (index, arm) in arms.iter().enumerate() {
                    self.pattern(&arm.pattern, scrutinee_ty, arm.body.at)?;
                    self.expr(&arm.body)?;
                    self.expect(&arm.body, e.ty, "match arm")?;
                    let mut bound = Vec::new();
                    collect_bindings(&arm.pattern, &mut bound);
                    let mut expected = Vec::new();
                    for slot in bound {
                        let ty = self.local(slot, arm.body.at)?;
                        if types.owns_resources(ty) {
                            expected.push(slot);
                        }
                    }
                    expected.reverse();
                    if arm.drops != expected {
                        return Err(error(
                            arm.body.at,
                            "IR verifier: match arm drops do not cover bound owners",
                        ));
                    }
                    let previous: Vec<&Pattern> =
                        arms[..index].iter().map(|prior| &prior.pattern).collect();
                    if !pattern_useful(&previous, &arm.pattern, scrutinee_ty, types) {
                        return Err(error(arm.body.at, "IR verifier: unreachable match arm"));
                    }
                }
                let all: Vec<&Pattern> = arms.iter().map(|arm| &arm.pattern).collect();
                if pattern_useful(&all, &Pattern::Wild, scrutinee_ty, types) {
                    return Err(error(e.at, "IR verifier: non-exhaustive match"));
                }
            }
            ExprKind::Block(stmts, drops, value) => {
                self.block(stmts)?;
                self.expr(value)?;
                self.expect(value, e.ty, "block value")?;
                for slot in drops {
                    let ty = self.local(*slot, value.at)?;
                    if !types.owns_resources(ty) {
                        return Err(error(value.at, "IR verifier: block drops copyable local"));
                    }
                }
            }
            ExprKind::Unreachable => {}
            ExprKind::Unary(op, operand) => {
                self.expr(operand)?;
                let ty = match op {
                    Kind::Bang => Type::BOOL,
                    Kind::Minus | Kind::Plus => Type::INT,
                    _ => return Err(error(e.at, "IR verifier: invalid unary operator")),
                };
                self.expect(operand, ty, "operand")?;
                self.expect(e, ty, "unary result")?;
            }
            ExprKind::Binary(op, left, right) => {
                self.expr(left)?;
                self.expr(right)?;
                let scalar = |t: Type| matches!(t, Type::INT | Type::BOOL | Type::TEXT);
                if !scalar(left.ty) || !scalar(right.ty) {
                    return Err(error(e.at, "IR verifier: non-scalar binary operand"));
                }
                let (operand, result) = match op {
                    Kind::Or | Kind::And => (Type::BOOL, Type::BOOL),
                    Kind::EqualEqual | Kind::BangEqual => (left.ty, Type::BOOL),
                    Kind::Less
                    | Kind::LessEqual
                    | Kind::Greater
                    | Kind::GreaterEqual
                    | Kind::Plus
                    | Kind::Minus
                    | Kind::Star
                    | Kind::Slash => (
                        Type::INT,
                        if matches!(
                            op,
                            Kind::Less | Kind::LessEqual | Kind::Greater | Kind::GreaterEqual
                        ) {
                            Type::BOOL
                        } else {
                            Type::INT
                        },
                    ),
                    _ => return Err(error(e.at, "IR verifier: invalid binary operator")),
                };
                self.expect(left, operand, "left operand")?;
                self.expect(right, operand, "right operand")?;
                self.expect(e, result, "binary result")?;
            }
            ExprKind::Call(name, args) => self.call(e, name, args)?,
        }
        Ok(())
    }
    fn pattern(&self, pattern: &Pattern, ty: Type, at: usize) -> Result<()> {
        let types = &self.program.types;
        match pattern {
            Pattern::Wild => Ok(()),
            Pattern::Bind(slot) => self.expect(
                &Expr {
                    ty: self.local(*slot, at)?,
                    kind: ExprKind::Int(0),
                    at,
                },
                ty,
                "pattern binding",
            ),
            Pattern::Int(_) => {
                if ty != Type::INT {
                    return Err(error(at, "IR verifier: integer pattern type mismatch"));
                }
                Ok(())
            }
            Pattern::Bool(_) => {
                if ty != Type::BOOL {
                    return Err(error(at, "IR verifier: boolean pattern type mismatch"));
                }
                Ok(())
            }
            Pattern::Text(text) => {
                if ty != Type::TEXT || text.contains('\0') {
                    return Err(error(at, "IR verifier: text pattern type mismatch"));
                }
                Ok(())
            }
            Pattern::Ok(sub) | Pattern::Err(sub) => {
                let is_ok = matches!(pattern, Pattern::Ok(_));
                let TypeKind::Result(value, error) = types.kind(ty) else {
                    return Err(error(at, "IR verifier: Result pattern type mismatch"));
                };
                self.pattern(sub, if is_ok { value } else { error }, at)
            }
            Pattern::Some(sub) => {
                let TypeKind::Option(value) = types.kind(ty) else {
                    return Err(error(at, "IR verifier: Some pattern type mismatch"));
                };
                self.pattern(sub, value, at)
            }
            Pattern::None => {
                if !types.is_option(ty) {
                    return Err(error(at, "IR verifier: None pattern type mismatch"));
                }
                Ok(())
            }
            Pattern::Variant(tag, payload) => {
                let TypeKind::Enum(enum_id) = types.kind(ty) else {
                    return Err(error(at, "IR verifier: enum pattern on non-enum value"));
                };
                let Some(variant) = types.enum_def(enum_id).variants.get(*tag) else {
                    return Err(error(at, "IR verifier: enum pattern index out of bounds"));
                };
                match (variant.fields.first(), payload) {
                    (Some(want), Some(sub)) => self.pattern(sub, *want, at),
                    (None, None) => Ok(()),
                    _ => Err(error(at, "IR verifier: enum pattern payload mismatch")),
                }
            }
        }
    }
    fn call(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Result<()> {
        let types = &self.program.types;
        let is_user = self.functions.contains_key(name);
        if !is_user {
            for arg in args {
                self.expr(arg)?;
            }
        }
        let arity = |n: usize| -> Result<()> {
            if args.len() == n {
                Ok(())
            } else {
                Err(error(e.at, "IR verifier: wrong builtin arity"))
            }
        };
        match name {
            "readInt" | "argc" => {
                arity(0)?;
                self.expect(e, Type::INT, "call result")?;
            }
            "argInt" => {
                arity(1)?;
                self.expect(&args[0], Type::INT, "argument")?;
                self.expect(e, Type::INT, "call result")?;
            }
            "tryReadInt" => {
                arity(0)?;
                self.expect(e, Type::INT_RESULT, "call result")?;
            }
            "okInt" | "errorInt" => {
                arity(1)?;
                self.expect(&args[0], Type::INT, "argument")?;
                self.expect(e, Type::INT_RESULT, "call result")?;
            }
            "tryAdd" | "trySub" | "tryMul" | "tryDiv" => {
                arity(2)?;
                self.expect(&args[0], Type::INT, "argument")?;
                self.expect(&args[1], Type::INT, "argument")?;
                self.expect(e, Type::INT_RESULT, "call result")?;
            }
            "bufferNew" | "bufferError" => {
                arity(1)?;
                self.expect(&args[0], Type::INT, "argument")?;
                self.expect(e, Type::BUFFER_RESULT, "call result")?;
            }
            "bufferTryNew" => {
                arity(1)?;
                self.expect(&args[0], Type::INT, "argument")?;
                if types.kind(e.ty) != TypeKind::Option(Type::BUFFER) {
                    return Err(error(e.at, "IR verifier: wrong bufferTryNew result type"));
                }
            }
            "isOk" | "isErr" => {
                arity(1)?;
                if !matches!(types.kind(args[0].ty), TypeKind::Result(_, _)) {
                    return Err(error(e.at, "IR verifier: wrong predicate operand"));
                }
                self.expect(e, Type::BOOL, "call result")?;
            }
            "isSome" | "isNone" => {
                arity(1)?;
                if !types.is_option(args[0].ty) {
                    return Err(error(e.at, "IR verifier: wrong predicate operand"));
                }
                self.expect(e, Type::BOOL, "call result")?;
            }
            "errorCode" => {
                arity(1)?;
                if !matches!(types.kind(args[0].ty), TypeKind::Result(_, Type::INT)) {
                    return Err(error(e.at, "IR verifier: work errorCode operand"));
                }
                self.expect(e, Type::INT, "call result")?;
            }
            "valueOr" | "errorOr" => {
                arity(2)?;
                let payload = match (name, types.kind(args[0].ty)) {
                    ("valueOr", TypeKind::Result(value, _)) => value,
                    ("valueOr", TypeKind::Option(value)) => value,
                    ("errorOr", TypeKind::Result(_, error)) => error,
                    _ => return Err(error(e.at, "IR verifier: wrong fallback builtin operand")),
                };
                if !types.copyable(payload) {
                    return Err(error(e.at, "IR verifier: fallback copies owned payload"));
                }
                self.expect(&args[1], payload, "fallback")?;
                self.expect(e, payload, "call result")?;
            }
            "bufferPush" | "bufferGet" => {
                arity(2)?;
                if !types.is_buffer_wrapper(args[0].ty) {
                    return Err(error(e.at, "IR verifier: wrong buffer wrapper"));
                }
                self.expect(&args[1], Type::INT, "argument")?;
                self.expect(e, Type::INT_RESULT, "call result")?;
            }
            "bufferLen" => {
                arity(1)?;
                if !types.is_buffer_wrapper(args[0].ty) {
                    return Err(error(e.at, "IR verifier: wrong buffer wrapper"));
                }
                self.expect(e, Type::INT, "call result")?;
            }
            _ => {
                let function = self.functions.get(name).ok_or_else(|| {
                    error(e.at, &format!("IR verifier: unknown function `{name}`"))
                })?;
                if args.len() != function.params {
                    return Err(error(e.at, "IR verifier: wrong user call arity"));
                }
                for (index, arg) in args.iter().enumerate() {
                    let want_mode = function.param_modes[index];
                    match &arg.kind {
                        ExprKind::Borrow(mode, inner) => {
                            if want_mode == BorrowKind::Value {
                                return Err(error(
                                    arg.at,
                                    "IR verifier: borrow passed to value parameter",
                                ));
                            }
                            if *mode != want_mode {
                                return Err(error(arg.at, "IR verifier: wrong borrow mode"));
                            }
                            self.expr(inner)?;
                            self.expect(inner, arg.ty, "borrowed argument")?;
                        }
                        _ => {
                            if want_mode != BorrowKind::Value {
                                return Err(error(
                                    arg.at,
                                    "IR verifier: missing borrow for borrowed parameter",
                                ));
                            }
                            self.expr(arg)?;
                        }
                    }
                    self.expect(arg, function.locals[index], "argument")?;
                }
                let result = function
                    .result
                    .ok_or_else(|| error(e.at, "IR verifier: call to entry function"))?;
                self.expect(e, result, "call result")?;
            }
        }
        Ok(())
    }
}

/// Fold only total operations on literal operands. Overflow and division by
/// zero stay as runtime operations with their original failure behavior.
pub fn optimize(program: &mut Program) -> Result<()> {
    for function in &mut program.functions {
        optimize_block(&mut function.body);
    }
    verify(program)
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
        ExprKind::ResultOk(inner) | ExprKind::ResultErr(inner) | ExprKind::OptionSome(inner) => {
            fold(inner);
            None
        }
        ExprKind::Propagate(inner) | ExprKind::Field(inner, _) => {
            fold(inner);
            None
        }
        ExprKind::Borrow(_, inner) => {
            fold(inner);
            None
        }
        ExprKind::StructLit(inits) => {
            for (_, init) in inits {
                fold(init);
            }
            None
        }
        ExprKind::Match(scrutinee, arms) => {
            fold(scrutinee);
            for arm in arms {
                fold(&mut arm.body);
            }
            None
        }
        ExprKind::Block(_, _, value) => {
            fold(value);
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
        optimize(&mut p).unwrap();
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
    fn verifier_rejects_corrupted_typed_ir() {
        let mut program = parse(
            "fn id(x: Int) -> Int { return x } fn main() { let n = 1 let a = bufferNew(1) print(isOk(a)) }",
        )
        .unwrap();
        assert!(verify(&program).is_ok());
        let original = std::mem::replace(
            &mut program.functions[0].body,
            vec![Stmt::Return(Expr {
                ty: Type::INT,
                kind: ExprKind::Local(3),
                at: 0,
            })],
        );
        assert!(
            verify(&program)
                .unwrap_err()
                .contains("local slot out of bounds")
        );
        program.functions[0].body = original;
        program.functions[1].body = vec![Stmt::Print(Expr {
            ty: Type::INT,
            kind: ExprKind::Call("isOk".into(), vec![]),
            at: 0,
        })];
        assert!(verify(&program).unwrap_err().contains("builtin arity"));
        program.functions[1].body = vec![Stmt::Drop(0)];
        assert!(verify(&program).unwrap_err().contains("copyable local"));
        let mut matched = parse(
            "fn f(r: Result<Buffer, Int>) -> Int { return match r { Ok(b) => bufferLen(Some(b)), Err(_) => 0 } } fn main() {}",
        )
        .unwrap();
        if let Stmt::Return(Expr {
            kind: ExprKind::Match(_, arms),
            ..
        }) = &mut matched.functions[0].body[0]
        {
            arms[0].drops.clear();
        }
        assert!(verify(&matched).unwrap_err().contains("match arm drops"));

        let mut borrowed = parse(
            "fn inspect(b: &Result<Buffer, Int>) -> Int { return bufferLen(b) } fn main() { let a = bufferNew(1) print(inspect(&a)) }",
        )
        .unwrap();
        assert!(verify(&borrowed).is_ok());
        borrowed.functions[0].body.push(Stmt::Drop(0));
        assert!(
            verify(&borrowed)
                .unwrap_err()
                .contains("drop of borrowed parameter")
        );
        borrowed.functions[0].body.pop();
        borrowed.functions[0].param_modes = vec![BorrowKind::Value];
        assert!(
            verify(&borrowed)
                .unwrap_err()
                .contains("borrow passed to value parameter")
        );
    }
    #[test]
    fn checks_forward_calls_and_else_if() {
        let p=parse("fn a(x) { return b(x) } fn main() { if true { print(a(1)) } else if false { print(0) } } fn b(x) { return x }").unwrap();
        assert_eq!(p.functions.len(), 3);
    }
}
