//! Lower the typed program to a C translation unit. Every effectful
//! expression becomes a separate statement, including function arguments.
use crate::ir::{Expr, ExprKind, Function, Program, Stmt};
use crate::modules::SourceMap;
use crate::{Kind, Type};
use std::fmt::Write;

const PRELUDE: &str = r#"
#ifdef FLEON_WASM
typedef __INT64_TYPE__ I;
typedef __SIZE_TYPE__ Size;
extern void fleon_print_int(I);
extern void fleon_print_text(const unsigned char *, Size);
extern _Noreturn void fleon_fault(void);
extern _Noreturn void fleon_depth_fault(void);
#else
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#ifdef _WIN32
#include <io.h>
#include <fcntl.h>
#endif
typedef int64_t I;
typedef size_t Size;
static void fleon_print_int(I n) { printf("%" PRId64 "\n", n); }
static void fleon_print_text(const unsigned char *s, Size n) { fwrite(s, 1, n, stdout); putchar('\n'); }
static _Noreturn void fleon_fault(void) { fputs("fleon: integer arithmetic fault\n", stderr); exit(66); }
static _Noreturn void fleon_depth_fault(void) { fputs("fleon: call depth exceeded\n", stderr); exit(1); }
extern void fleon_init_args(int, char **);
#endif
extern I fleon_read_int(void);
extern I fleon_argc(void);
extern I fleon_arg_int(I);
extern void fleon_try_read_int(I *, I *);
typedef struct { const unsigned char *data; Size size; } Text;
typedef struct { I value; I error; } IntResult;
static unsigned call_depth;
static void enter(void) { if (call_depth >= 256) fleon_depth_fault(); ++call_depth; }
static int same_text(Text a, Text b) {
    if (a.size != b.size) return 0;
    for (Size j = 0; j < a.size; ++j) if (a.data[j] != b.data[j]) return 0;
    return 1;
}
static I add(I a, I b) { I c; if (__builtin_add_overflow(a,b,&c)) fleon_fault(); return c; }
static I sub(I a, I b) { I c; if (__builtin_sub_overflow(a,b,&c)) fleon_fault(); return c; }
#define F_MAX ((I)9223372036854775807LL)
#define F_MIN (-F_MAX - 1)
static I mul(I a, I b) {
#ifdef FLEON_WASM
    if (a > 0 ? (b > F_MAX/a || b < F_MIN/a) :
        a < 0 && (b < 0 ? a < F_MAX/b : b > 0 && a < F_MIN/b)) fleon_fault();
    return a * b;
#else
    I c; if (__builtin_mul_overflow(a,b,&c)) fleon_fault(); return c;
#endif
}
static I quot(I a, I b) { if (!b || (a == F_MIN && b == -1)) fleon_fault(); return a/b; }
static IntResult int_result(I value, I error) { IntResult r = {value,error}; return r; }
static IntResult ok_int(I value) { return int_result(value,0); }
static IntResult error_int(I code) { return int_result(0,code > 0 ? code : 1); }
static IntResult try_read_int(void) { IntResult r; fleon_try_read_int(&r.value,&r.error); return r; }
static IntResult try_add(I a, I b) { I c; return __builtin_add_overflow(a,b,&c) ? int_result(0,3) : ok_int(c); }
static IntResult try_sub(I a, I b) { I c; return __builtin_sub_overflow(a,b,&c) ? int_result(0,3) : ok_int(c); }
static IntResult try_mul(I a, I b) {
#ifdef FLEON_WASM
    if (a > 0 ? (b > F_MAX/a || b < F_MIN/a) :
        a < 0 && (b < 0 ? a < F_MAX/b : b > 0 && a < F_MIN/b)) return int_result(0,3);
    return ok_int(a*b);
#else
    I c; return __builtin_mul_overflow(a,b,&c) ? int_result(0,3) : ok_int(c);
#endif
}
static IntResult try_quot(I a, I b) { return !b ? int_result(0,4) : a == F_MIN && b == -1 ? int_result(0,3) : ok_int(a/b); }
static int is_ok(IntResult r) { return r.error == 0; }
static I value_or(IntResult r, I fallback) { return is_ok(r) ? r.value : fallback; }
static I error_code(IntResult r) { return r.error; }
"#;

fn ty(t: Type) -> &'static str {
    match t {
        Type::Int => "I",
        Type::Bool => "int",
        Type::Text => "Text",
        Type::IntResult => "IntResult",
    }
}

fn signature(f: &Function) -> String {
    let mut params = (0..f.params)
        .map(|i| format!("{} v{i}", ty(f.locals[i])))
        .collect::<Vec<_>>()
        .join(",");
    if params.is_empty() {
        params.push_str("void");
    }
    format!(
        "static {} fn_{}({params})",
        f.result.map(ty).unwrap_or("void"),
        f.name
    )
}

struct Lower<'a> {
    c: String,
    next: usize,
    map: Option<&'a SourceMap>,
}

impl Lower<'_> {
    fn location(&mut self, at: usize) {
        if let Some((path, line, _)) = self.map.and_then(|map| map.location(at)) {
            write!(self.c, "#line {line} \"").unwrap();
            for byte in path.to_string_lossy().bytes() {
                match byte {
                    b' '..=b'~' if !matches!(byte, b'"' | b'\\' | b'?') => {
                        self.c.push(byte as char)
                    }
                    _ => write!(self.c, "\\{byte:03o}").unwrap(),
                }
            }
            self.c.push_str("\"\n");
        }
    }
    fn temp(&mut self, t: Type, init: &str) -> String {
        let id = self.next;
        self.next += 1;
        writeln!(self.c, "{} t{id} = {init};", ty(t)).unwrap();
        format!("t{id}")
    }

    fn expr(&mut self, e: &Expr) -> String {
        use ExprKind::*;
        self.location(e.at);
        match &e.kind {
            Int(i64::MIN) => "F_MIN".into(),
            Int(n) => format!("((I){n}LL)"),
            Bool(b) => i32::from(*b).to_string(),
            Text(s) => {
                let mut lit = String::new();
                for byte in s.bytes() {
                    write!(lit, "\\{byte:03o}").unwrap();
                }
                format!("((Text){{(const unsigned char *)\"{lit}\",{}}})", s.len())
            }
            Local(n) => format!("v{n}"),
            Call(n, args) => {
                let args = args
                    .iter()
                    .map(|a| self.expr(a))
                    .collect::<Vec<_>>()
                    .join(",");
                let name = match n.as_str() {
                    "readInt" => "fleon_read_int".into(),
                    "argInt" => "fleon_arg_int".into(),
                    "argc" => "fleon_argc".into(),
                    "tryReadInt" => "try_read_int".into(),
                    "okInt" => "ok_int".into(),
                    "errorInt" => "error_int".into(),
                    "tryAdd" => "try_add".into(),
                    "trySub" => "try_sub".into(),
                    "tryMul" => "try_mul".into(),
                    "tryDiv" => "try_quot".into(),
                    "isOk" => "is_ok".into(),
                    "valueOr" => "value_or".into(),
                    "errorCode" => "error_code".into(),
                    n => format!("fn_{n}"),
                };
                self.temp(e.ty, &format!("{name}({args})"))
            }
            Unary(op, arg) => {
                let a = self.expr(arg);
                match op {
                    Kind::Plus => a,
                    Kind::Minus => self.temp(e.ty, &format!("sub(0,{a})")),
                    Kind::Bang => self.temp(e.ty, &format!("!({a})")),
                    _ => unreachable!("typed unary operator"),
                }
            }
            Binary(op, left, right) => {
                let a = self.expr(left);
                if matches!(op, Kind::And | Kind::Or) {
                    let result = self.temp(Type::Bool, &a);
                    let invert = if *op == Kind::Or { "!" } else { "" };
                    writeln!(self.c, "if ({invert}{result}) {{").unwrap();
                    let b = self.expr(right);
                    writeln!(self.c, "{result} = {b};\n}}").unwrap();
                    return result;
                }
                let b = self.expr(right);
                let init = match op {
                    Kind::Plus => format!("add({a},{b})"),
                    Kind::Minus => format!("sub({a},{b})"),
                    Kind::Star => format!("mul({a},{b})"),
                    Kind::Slash => format!("quot({a},{b})"),
                    Kind::EqualEqual | Kind::BangEqual if left.ty == Type::Text => {
                        format!(
                            "{}same_text({a},{b})",
                            if *op == Kind::BangEqual { "!" } else { "" }
                        )
                    }
                    cmp => {
                        let symbol = match cmp {
                            Kind::Less => "<",
                            Kind::Greater => ">",
                            Kind::LessEqual => "<=",
                            Kind::GreaterEqual => ">=",
                            Kind::EqualEqual => "==",
                            Kind::BangEqual => "!=",
                            _ => unreachable!("typed binary operator"),
                        };
                        format!("({a}) {symbol} ({b})")
                    }
                };
                self.temp(e.ty, &init)
            }
        }
    }

    fn block(&mut self, body: &[Stmt]) {
        for s in body {
            match s {
                Stmt::Set(slot, e) => {
                    let x = self.expr(e);
                    writeln!(self.c, "v{slot} = {x};").unwrap();
                }
                Stmt::Print(e) => {
                    let arg = self.expr(e);
                    match e.ty {
                        Type::Int => writeln!(self.c,"fleon_print_int({arg});"),
                        Type::Bool => writeln!(self.c,"fleon_print_text((const unsigned char *)({arg} ? \"true\" : \"false\"), {arg} ? 4 : 5);"),
                        Type::Text => writeln!(self.c,"fleon_print_text(({arg}).data, ({arg}).size);"),
                        Type::IntResult => unreachable!("IntResult cannot be printed"),
                    }.unwrap();
                }
                Stmt::Return(e) => {
                    let arg = self.expr(e);
                    writeln!(self.c, "--call_depth; return {arg};").unwrap();
                }
                Stmt::If(cond, yes, no) => {
                    let cond = self.expr(cond);
                    writeln!(self.c, "if ({cond}) {{").unwrap();
                    self.block(yes);
                    self.c.push_str("} else {\n");
                    self.block(no);
                    self.c.push_str("}\n");
                }
                Stmt::While(cond, body) => {
                    self.c.push_str("for (;;) {\n");
                    let cond = self.expr(cond);
                    writeln!(self.c, "if (!({cond})) break;").unwrap();
                    self.block(body);
                    self.c.push_str("}\n");
                }
                Stmt::For(idx, bound, a, b, body) => {
                    let a = self.expr(a);
                    let b = self.expr(b);
                    writeln!(
                        self.c,
                        "v{bound} = {b};\nfor (v{idx} = {a}; v{idx} < v{bound}; ++v{idx}) {{"
                    )
                    .unwrap();
                    self.block(body);
                    self.c.push_str("}\n");
                }
                Stmt::Break => self.c.push_str("break;\n"),
                Stmt::Continue => self.c.push_str("continue;\n"),
            }
        }
    }
}

pub(super) fn emit(program: &Program) -> String {
    lower(program, None)
}

pub(super) fn emit_debug(program: &Program, map: &SourceMap) -> String {
    lower(program, Some(map))
}

fn lower(program: &Program, map: Option<&SourceMap>) -> String {
    let mut out = Lower {
        c: PRELUDE.into(),
        next: 0,
        map,
    };
    for f in &program.functions {
        writeln!(out.c, "{};", signature(f)).unwrap();
    }
    for f in &program.functions {
        if map.is_some() {
            for (slot, name) in f.local_names.iter().enumerate() {
                // Source identifiers are ASCII. The synthetic range endpoint
                // has no source identifier and keeps its internal slot name.
                if name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    writeln!(out.c, "#define v{slot} fl_{name}_{slot}").unwrap();
                }
            }
            out.location(f.at);
        }
        writeln!(out.c, "{} {{\nenter();", signature(f)).unwrap();
        for (i, local) in f.locals.iter().enumerate().skip(f.params) {
            writeln!(out.c, "{} v{i};", ty(*local)).unwrap();
        }
        out.block(&f.body);
        if f.result.is_none() {
            out.c.push_str("--call_depth;\n");
        }
        out.c.push_str("}\n");
        if map.is_some() {
            for i in 0..f.locals.len() {
                writeln!(out.c, "#undef v{i}").unwrap();
            }
            out.c.push_str("#line 1 \"fleon-internal\"\n");
        }
    }
    out.c.push_str(
        r#"
#ifdef FLEON_WASM
void fleon_main(void) { fn_main(); }
#else
int main(int argc, char **argv) {
#ifdef _WIN32
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    fleon_init_args(argc, argv);
    fn_main();
    return 0;
}
#endif
"#,
    );
    out.c
}
