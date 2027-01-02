use super::{
    Kind, Output, error,
    ir::{Expr, ExprKind, Function, Pattern, Program, Stmt},
};
use std::collections::HashMap;
use std::{cell::RefCell, rc::Rc};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, PartialEq)]
enum Value<'a> {
    Int(i64),
    Bool(bool),
    Text(&'a str),
    Buffer(Rc<RefCell<Vec<i64>>>),
    ResultOk(Box<Value<'a>>),
    ResultErr(Box<Value<'a>>),
    OptionSome(Box<Value<'a>>),
    OptionNone,
    Enum(usize, Option<Box<Value<'a>>>),
    Struct(Vec<Value<'a>>),
}

impl Value<'_> {
    fn int(&self) -> i64 {
        match self {
            Self::Int(n) => *n,
            _ => unreachable!("typed integer expression"),
        }
    }
    fn boolean(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            _ => unreachable!("typed boolean expression"),
        }
    }
}

fn result_ok(value: i64) -> Value<'static> {
    Value::ResultOk(Box::new(Value::Int(value)))
}

fn result_err(code: i64) -> Value<'static> {
    Value::ResultErr(Box::new(Value::Int(code)))
}

fn active_buffer(value: &Value<'_>) -> Option<Rc<RefCell<Vec<i64>>>> {
    match value {
        Value::Buffer(b) => Some(Rc::clone(b)),
        Value::ResultOk(inner) | Value::OptionSome(inner) => match &**inner {
            Value::Buffer(b) => Some(Rc::clone(b)),
            _ => None,
        },
        _ => None,
    }
}

fn inactive_error(value: &Value<'_>) -> i64 {
    match value {
        Value::ResultErr(inner) => inner.int(),
        Value::OptionNone => 1,
        _ => unreachable!("inactive buffer wrapper"),
    }
}

#[derive(Debug)]
enum Flow {
    Next,
    Break,
    Continue,
}

/// Expression evaluation can fail with a diagnostic or propagate an early
/// return from `?`.
enum Abort<'a> {
    Error(String),
    Return(Value<'a>),
}

type EvalResult<'a, T> = std::result::Result<T, Abort<'a>>;

fn bind_pattern<'a>(pattern: &Pattern, value: &Value<'a>, slots: &mut [Option<Value<'a>>]) -> bool {
    match pattern {
        Pattern::Wild => true,
        Pattern::Bind(slot) => {
            slots[*slot] = Some(value.clone());
            true
        }
        Pattern::Int(n) => matches!(value, Value::Int(x) if x == n),
        Pattern::Bool(b) => matches!(value, Value::Bool(x) if x == b),
        Pattern::Text(s) => matches!(value, Value::Text(x) if x == s),
        Pattern::Ok(sub) => match value {
            Value::ResultOk(inner) => bind_pattern(sub, inner, slots),
            _ => false,
        },
        Pattern::Err(sub) => match value {
            Value::ResultErr(inner) => bind_pattern(sub, inner, slots),
            _ => false,
        },
        Pattern::Some(sub) => match value {
            Value::OptionSome(inner) => bind_pattern(sub, inner, slots),
            _ => false,
        },
        Pattern::None => matches!(value, Value::OptionNone),
        Pattern::Variant(tag, payload) => match value {
            Value::Enum(found, inner) if found == tag => match (payload, inner) {
                (Some(pattern), Some(value)) => bind_pattern(pattern, value, slots),
                (None, None) => true,
                _ => false,
            },
            _ => false,
        },
    }
}

struct Eval<'a> {
    functions: HashMap<&'a str, &'a Function>,
    steps: usize,
    bytes: usize,
    output: Vec<Output>,
}

impl<'a> Eval<'a> {
    fn tick(&mut self, depth: usize, at: usize) -> EvalResult<'a, ()> {
        if depth > 128 {
            return Err(Abort::Error(error(
                at,
                "call depth exceeded during evaluation",
            )));
        }
        self.steps = self
            .steps
            .checked_sub(1)
            .ok_or_else(|| Abort::Error(error(at, "evaluation step limit exceeded")))?;
        Ok(())
    }
    fn expr(
        &mut self,
        e: &'a Expr,
        slots: &mut [Option<Value<'a>>],
        depth: usize,
    ) -> EvalResult<'a, Value<'a>> {
        self.tick(depth, e.at)?;
        let fault = || Abort::Error(error(e.at, "integer overflow or division by zero"));
        Ok(match &e.kind {
            ExprKind::Int(n) => Value::Int(*n),
            ExprKind::Text(s) => Value::Text(s),
            ExprKind::Bool(b) => Value::Bool(*b),
            ExprKind::Local(i) => slots[*i].clone().expect("initialized binding"),
            ExprKind::MoveLocal(i) => slots[*i].take().expect("available owned binding"),
            ExprKind::Borrow(_, inner) => self.expr(inner, slots, depth + 1)?,
            ExprKind::StructLit(inits) => {
                let mut fields = vec![None; inits.len()];
                for (idx, init) in inits {
                    fields[*idx] = Some(self.expr(init, slots, depth + 1)?);
                }
                Value::Struct(
                    fields
                        .into_iter()
                        .map(|v| v.expect("initialized field"))
                        .collect(),
                )
            }
            ExprKind::EnumLit(tag, payload) => {
                let value = if let Some(value) = payload {
                    Some(Box::new(self.expr(value, slots, depth + 1)?))
                } else {
                    None
                };
                Value::Enum(*tag, value)
            }
            ExprKind::Field(base, idx) => match self.expr(base, slots, depth + 1)? {
                Value::Struct(fields) => fields[*idx].clone(),
                _ => unreachable!("typed struct field access"),
            },
            ExprKind::ResultOk(inner) => {
                Value::ResultOk(Box::new(self.expr(inner, slots, depth + 1)?))
            }
            ExprKind::ResultErr(inner) => {
                Value::ResultErr(Box::new(self.expr(inner, slots, depth + 1)?))
            }
            ExprKind::OptionSome(inner) => {
                Value::OptionSome(Box::new(self.expr(inner, slots, depth + 1)?))
            }
            ExprKind::OptionNone => Value::OptionNone,
            ExprKind::Propagate(inner) => match self.expr(inner, slots, depth + 1)? {
                Value::ResultOk(inner) | Value::OptionSome(inner) => *inner,
                Value::ResultErr(inner) => return Err(Abort::Return(Value::ResultErr(inner))),
                Value::OptionNone => return Err(Abort::Return(Value::OptionNone)),
                _ => unreachable!("typed propagation operand"),
            },
            ExprKind::Match(scrutinee, arms) => {
                let value = self.expr(scrutinee, slots, depth + 1)?;
                let mut chosen = None;
                for arm in arms {
                    if bind_pattern(&arm.pattern, &value, slots) {
                        chosen = Some(arm);
                        break;
                    }
                }
                let arm =
                    chosen.ok_or_else(|| Abort::Error(error(e.at, "match failed at runtime")))?;
                let result = self.expr(&arm.body, slots, depth + 1);
                for &slot in &arm.drops {
                    slots[slot] = None;
                }
                result?
            }
            ExprKind::Block(stmts, drops, value) => {
                match self.block(stmts, slots, depth + 1)? {
                    Flow::Next => {}
                    Flow::Break | Flow::Continue => {
                        return Err(Abort::Error(error(
                            e.at,
                            "loop control crossed a block expression",
                        )));
                    }
                }
                let result = self.expr(value, slots, depth + 1);
                for &slot in drops {
                    slots[slot] = None;
                }
                result?
            }
            ExprKind::Unreachable => {
                return Err(Abort::Error(error(e.at, "unreachable match arm reached")));
            }
            ExprKind::Call(name, args) => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.expr(arg, slots, depth + 1)?);
                }
                if name == "argc" {
                    return Ok(Value::Int(0));
                }
                let integer = |n: usize| values[n].int();
                match name.as_str() {
                    "tryReadInt" => {
                        return Err(Abort::Error(error(
                            e.at,
                            "runtime input requires an executable",
                        )));
                    }
                    "okInt" => return Ok(result_ok(integer(0))),
                    "errorInt" => return Ok(result_err(integer(0).max(1))),
                    "tryAdd" => {
                        return Ok(integer(0)
                            .checked_add(integer(1))
                            .map_or(result_err(3), result_ok));
                    }
                    "trySub" => {
                        return Ok(integer(0)
                            .checked_sub(integer(1))
                            .map_or(result_err(3), result_ok));
                    }
                    "tryMul" => {
                        return Ok(integer(0)
                            .checked_mul(integer(1))
                            .map_or(result_err(3), result_ok));
                    }
                    "tryDiv" => {
                        let divisor = integer(1);
                        return Ok(if divisor == 0 {
                            result_err(4)
                        } else {
                            integer(0)
                                .checked_div(divisor)
                                .map_or(result_err(3), result_ok)
                        });
                    }
                    "isOk" => {
                        return Ok(Value::Bool(matches!(values[0], Value::ResultOk(_))));
                    }
                    "isErr" => {
                        return Ok(Value::Bool(matches!(values[0], Value::ResultErr(_))));
                    }
                    "isSome" => {
                        return Ok(Value::Bool(matches!(values[0], Value::OptionSome(_))));
                    }
                    "isNone" => {
                        return Ok(Value::Bool(matches!(values[0], Value::OptionNone)));
                    }
                    "valueOr" => {
                        let value = match &values[0] {
                            Value::ResultOk(inner) | Value::OptionSome(inner) => (**inner).clone(),
                            _ => values[1].clone(),
                        };
                        return Ok(value);
                    }
                    "errorOr" => {
                        let value = match &values[0] {
                            Value::ResultErr(inner) => (**inner).clone(),
                            _ => values[1].clone(),
                        };
                        return Ok(value);
                    }
                    "errorCode" => {
                        return Ok(Value::Int(match &values[0] {
                            Value::ResultErr(inner) => inner.int(),
                            Value::ResultOk(_) => 0,
                            _ => unreachable!("typed Result expression"),
                        }));
                    }
                    "bufferNew" => {
                        let capacity = integer(0);
                        let mut data = Vec::new();
                        let code = if capacity < 0 || capacity > (isize::MAX / 8) as i64 {
                            5
                        } else if data.try_reserve_exact(capacity as usize).is_err() {
                            6
                        } else {
                            0
                        };
                        return Ok(if code == 0 {
                            Value::ResultOk(Box::new(Value::Buffer(Rc::new(RefCell::new(data)))))
                        } else {
                            result_err(code)
                        });
                    }
                    "bufferTryNew" => {
                        let capacity = integer(0);
                        let mut data = Vec::new();
                        let failed = capacity < 0
                            || capacity > (isize::MAX / 8) as i64
                            || data.try_reserve_exact(capacity.max(0) as usize).is_err();
                        return Ok(if failed {
                            Value::OptionNone
                        } else {
                            Value::OptionSome(Box::new(Value::Buffer(Rc::new(RefCell::new(data)))))
                        });
                    }
                    "bufferError" => return Ok(result_err(integer(0).max(1))),
                    "bufferPush" => {
                        let value = integer(1);
                        if let Some(buffer) = active_buffer(&values[0]) {
                            let mut data = buffer.borrow_mut();
                            if data.try_reserve(1).is_err() {
                                return Ok(result_err(6));
                            }
                            data.push(value);
                            return Ok(result_ok(value));
                        }
                        return Ok(result_err(inactive_error(&values[0])));
                    }
                    "bufferLen" => {
                        return Ok(Value::Int(
                            active_buffer(&values[0])
                                .map_or(0, |buffer| buffer.borrow().len() as i64),
                        ));
                    }
                    "bufferGet" => {
                        let index = integer(1);
                        let Some(buffer) = active_buffer(&values[0]) else {
                            return Ok(result_err(inactive_error(&values[0])));
                        };
                        let data = buffer.borrow();
                        let value = if index < 0 {
                            None
                        } else {
                            data.get(index as usize).copied()
                        };
                        return Ok(value.map_or(result_err(7), result_ok));
                    }
                    _ => {}
                }
                let f = self.functions.get(name.as_str()).copied().ok_or_else(|| {
                    Abort::Error(error(e.at, "runtime input requires an executable"))
                })?;
                let mut frame = vec![None; f.locals.len()];
                for (slot, value) in frame.iter_mut().zip(values) {
                    *slot = Some(value);
                }
                match self.block(&f.body, &mut frame, depth + 1) {
                    Err(Abort::Return(v)) => v,
                    Err(Abort::Error(message)) => return Err(Abort::Error(message)),
                    Ok(_) => {
                        return Err(Abort::Error(error(
                            e.at,
                            "function ended without returning a value",
                        )));
                    }
                }
            }
            ExprKind::Unary(op, arg) => {
                let v = self.expr(arg, slots, depth + 1)?;
                match op {
                    Kind::Bang => Value::Bool(!v.boolean()),
                    Kind::Plus => v,
                    Kind::Minus => Value::Int(v.int().checked_neg().ok_or_else(fault)?),
                    _ => unreachable!("typed unary operator"),
                }
            }
            ExprKind::Binary(op, left, right) => {
                let a = self.expr(left, slots, depth + 1)?;
                if matches!(
                    (op, &a),
                    (Kind::And, Value::Bool(false)) | (Kind::Or, Value::Bool(true))
                ) {
                    return Ok(a);
                }
                let b = self.expr(right, slots, depth + 1)?;
                match op {
                    Kind::And | Kind::Or => b,
                    Kind::EqualEqual => Value::Bool(a == b),
                    Kind::BangEqual => Value::Bool(a != b),
                    Kind::Less => Value::Bool(a.int() < b.int()),
                    Kind::Greater => Value::Bool(a.int() > b.int()),
                    Kind::LessEqual => Value::Bool(a.int() <= b.int()),
                    Kind::GreaterEqual => Value::Bool(a.int() >= b.int()),
                    op => Value::Int(
                        match op {
                            Kind::Plus => a.int().checked_add(b.int()),
                            Kind::Minus => a.int().checked_sub(b.int()),
                            Kind::Star => a.int().checked_mul(b.int()),
                            Kind::Slash => a.int().checked_div(b.int()),
                            _ => unreachable!("typed binary operator"),
                        }
                        .ok_or_else(fault)?,
                    ),
                }
            }
        })
    }
    fn block(
        &mut self,
        stmts: &'a [Stmt],
        slots: &mut [Option<Value<'a>>],
        depth: usize,
    ) -> EvalResult<'a, Flow> {
        for stmt in stmts {
            self.tick(depth, 0)?;
            match stmt {
                Stmt::Set(i, e) => slots[*i] = Some(self.expr(e, slots, depth + 1)?),
                Stmt::Print(e) => {
                    let v = self.expr(e, slots, depth + 1)?;
                    let size = match v {
                        Value::Text(s) => s.len() + 1,
                        _ => 24,
                    };
                    self.bytes = self.bytes.checked_sub(size).ok_or_else(|| {
                        Abort::Error(error(e.at, "evaluation output limit exceeded"))
                    })?;
                    self.output.push(match v {
                        Value::Int(n) => Output::Number(n),
                        Value::Bool(b) => Output::Bool(b),
                        Value::Text(s) => Output::Text(s.to_owned()),
                        _ => unreachable!("non-scalar value cannot be printed"),
                    });
                }
                Stmt::Return(e) => {
                    let value = self.expr(e, slots, depth + 1)?;
                    return Err(Abort::Return(value));
                }
                Stmt::Break(drops) | Stmt::Continue(drops) => {
                    for &slot in drops {
                        slots[slot] = None;
                    }
                    return Ok(if matches!(stmt, Stmt::Break(_)) {
                        Flow::Break
                    } else {
                        Flow::Continue
                    });
                }
                Stmt::Drop(slot) => slots[*slot] = None,
                Stmt::If(e, yes, no) => {
                    let selected = if self.expr(e, slots, depth + 1)?.boolean() {
                        yes
                    } else {
                        no
                    };
                    match self.block(selected, slots, depth + 1)? {
                        Flow::Next => (),
                        flow => return Ok(flow),
                    }
                }
                Stmt::While(e, body) => {
                    while self.expr(e, slots, depth + 1)?.boolean() {
                        match self.block(body, slots, depth + 1)? {
                            Flow::Next | Flow::Continue => (),
                            Flow::Break => break,
                        }
                    }
                }
                Stmt::For(i, bound, start, end, body) => {
                    let start = self.expr(start, slots, depth + 1)?.int();
                    let end_value = self.expr(end, slots, depth + 1)?.int();
                    slots[*bound] = Some(Value::Int(end_value));
                    for n in start..end_value {
                        self.tick(depth, end.at)?;
                        slots[*i] = Some(Value::Int(n));
                        match self.block(body, slots, depth + 1)? {
                            Flow::Next | Flow::Continue => (),
                            Flow::Break => break,
                        }
                    }
                }
            }
        }
        Ok(Flow::Next)
    }
}

pub(super) fn evaluate(program: &Program) -> Result<Vec<Output>> {
    let mut eval = Eval {
        functions: program
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f))
            .collect(),
        steps: 1_000_000,
        bytes: 4 * 1024 * 1024,
        output: Vec::new(),
    };
    let main = eval.functions["main"];
    let mut slots = vec![None; main.locals.len()];
    match eval.block(&main.body, &mut slots, 0) {
        Ok(_) => Ok(eval.output),
        Err(Abort::Error(message)) => Err(message),
        Err(Abort::Return(_)) => Err("return from entry function".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> Result<Vec<Output>> {
        evaluate(&crate::ir::parse(source)?)
    }

    #[test]
    fn checks_arithmetic_only_on_executed_paths() {
        assert_eq!(
            run("fn main() { if false && readInt() == 0 { print(1/0) } print(42) }").unwrap(),
            vec![Output::Number(42)]
        );
        assert!(
            run("fn main() { print(1/0) }")
                .unwrap_err()
                .contains("division by zero")
        );
        assert!(
            run("fn main() { print(readInt()) }")
                .unwrap_err()
                .contains("runtime input")
        );
    }

    #[test]
    fn empty_loops_consume_budget() {
        assert!(
            run("fn main() { for i in range(0, 9223372036854775807) {} }")
                .unwrap_err()
                .contains("step limit")
        );
    }

    #[test]
    fn frame_scoped_mutation_loops_and_recursive_text_results() {
        let result = run(r#"
            fn label(n) -> Text {
                if n == 0 { return "zero" }
                if n > 1 { return label(n - 1) }
                return "one"
            }
            fn main() {
                var s = 0
                for i in range(-2, 5) {
                    if i < 0 { continue }
                    if i == 4 { break }
                    s = s + i
                }
                while s > 3 { s = s - 1 }
                print(s)
                print(label(s) == "one")
                print(label(0))
            }
        "#)
        .unwrap();
        assert_eq!(
            result,
            [
                Output::Number(3),
                Output::Bool(true),
                Output::Text("zero".into())
            ]
        );
    }

    #[test]
    fn closed_interval_arithmetic_and_empty_argv() {
        let result = run("fn main() { print(-9223372036854775807 - 1) print(9223372036854775807) print(argc()) }").unwrap();
        assert_eq!(
            result,
            [
                Output::Number(i64::MIN),
                Output::Number(i64::MAX),
                Output::Number(0)
            ]
        );
        for expr in [
            "9223372036854775807 + 1",
            "(-9223372036854775807 - 1) / -1",
            "9223372036854775807 * 2",
        ] {
            assert!(
                run(&format!("fn main() {{ print({expr}) }}"))
                    .unwrap_err()
                    .contains("overflow"),
                "{expr}"
            );
        }
    }

    #[test]
    fn evaluates_general_structural_results_and_options() {
        let result = run(r#"
            fn nested() -> Result<Option<Int>, Int> { return Ok(Some(7)) }
            fn missing() -> Option<Result<Int, Int>> { return None }
            fn flag() -> Result<Bool, Int> { return Ok(true) }
            fn word() -> Result<Text, Int> { return Ok("ok") }
            fn main() {
                let maybe: Option<Int> = valueOr(nested(), None)
                print(valueOr(maybe, -1))
                print(isNone(missing()))
                print(valueOr(flag(), false))
                print(valueOr(word(), "no"))
                let number: Option<Int> = Some(3)
                print(valueOr(number, 0))
                let inner: Result<Option<Int>, Int> = Ok(Some(5))
                let unwrapped: Option<Int> = valueOr(inner, None)
                print(valueOr(unwrapped, 9))
            }
        "#)
        .unwrap();
        assert_eq!(
            result,
            [
                Output::Number(7),
                Output::Bool(true),
                Output::Bool(true),
                Output::Text("ok".into()),
                Output::Number(3),
                Output::Number(5)
            ]
        );
    }

    #[test]
    fn evaluates_match_and_propagation() {
        let result = run(r#"
            fn parse(flag: Bool) -> Result<Option<Int>, Int> {
                if flag { return Ok(Some(7)) }
                return Err(2)
            }
            fn doubled(flag: Bool) -> Result<Int, Int> {
                let some: Result<Option<Int>, Int> = parse(flag)
                let inner: Option<Int> = some?
                let value = match inner {
                    Some(n) => n * 2,
                    None => 0,
                }
                return Ok(value)
            }
            fn fallible(flag: Bool) -> Int {
                let value = match parse(flag) {
                    Ok(Some(n)) => n,
                    Ok(None) => 10,
                    Err(_) => { return -1 },
                }
                return value
            }
            fn opt(flag: Bool) -> Option<Int> {
                if !flag { return None }
                let present: Option<Int> = Some(3)
                let value = present? + 1
                return Some(value)
            }
            fn main() {
                print(valueOr(doubled(true), -1))
                print(errorCode(doubled(false)))
                print(fallible(false))
                print(fallible(true))
                print(valueOr(opt(true), -1))
                print(isNone(opt(false)))
                let r: Result<Int, Int> = Ok(5)
                print(match r { Ok(v) => v, Err(e) => e })
            }
        "#)
        .unwrap();
        assert_eq!(
            result,
            [
                Output::Number(14),
                Output::Number(2),
                Output::Number(-1),
                Output::Number(7),
                Output::Number(4),
                Output::Bool(true),
                Output::Number(5)
            ]
        );
    }
}
