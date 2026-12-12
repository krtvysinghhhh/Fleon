use super::{
    Kind, Output, error,
    ir::{Expr, ExprKind, Function, Program, Stmt},
};
use std::collections::HashMap;
use std::{cell::RefCell, rc::Rc};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, PartialEq)]
enum Value<'a> {
    Int(i64),
    Bool(bool),
    Text(&'a str),
    IntResult {
        value: i64,
        error: i64,
    },
    BufferResult {
        data: Rc<RefCell<Vec<i64>>>,
        error: i64,
    },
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
    fn result(&self) -> (i64, i64) {
        match self {
            Self::IntResult { value, error } => (*value, *error),
            _ => unreachable!("typed IntResult expression"),
        }
    }
}

enum Flow<'a> {
    Next,
    Break,
    Continue,
    Return(Value<'a>),
}

struct Eval<'a> {
    functions: HashMap<&'a str, &'a Function>,
    steps: usize,
    bytes: usize,
    output: Vec<Output>,
}

impl<'a> Eval<'a> {
    fn tick(&mut self, depth: usize, at: usize) -> Result<()> {
        if depth > 128 {
            return Err(error(at, "call depth exceeded during evaluation"));
        }
        self.steps = self
            .steps
            .checked_sub(1)
            .ok_or_else(|| error(at, "evaluation step limit exceeded"))?;
        Ok(())
    }
    fn expr(
        &mut self,
        e: &'a Expr,
        slots: &mut [Option<Value<'a>>],
        depth: usize,
    ) -> Result<Value<'a>> {
        self.tick(depth, e.at)?;
        let fault = || error(e.at, "integer overflow or division by zero");
        Ok(match &e.kind {
            ExprKind::Int(n) => Value::Int(*n),
            ExprKind::Text(s) => Value::Text(s),
            ExprKind::Bool(b) => Value::Bool(*b),
            ExprKind::Local(i) => slots[*i].clone().expect("initialized binding"),
            ExprKind::MoveLocal(i) => slots[*i].take().expect("available owned binding"),
            ExprKind::Call(name, args) => {
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    values.push(self.expr(arg, slots, depth + 1)?);
                }
                if name == "argc" {
                    return Ok(Value::Int(0));
                }
                let integer = |n: usize| values[n].int();
                let result = |value, error| Value::IntResult { value, error };
                match name.as_str() {
                    "tryReadInt" => {
                        return Err(error(e.at, "runtime input requires an executable"));
                    }
                    "okInt" => return Ok(result(integer(0), 0)),
                    "errorInt" => return Ok(result(0, integer(0).max(1))),
                    "tryAdd" => {
                        return Ok(integer(0)
                            .checked_add(integer(1))
                            .map_or(result(0, 3), |n| result(n, 0)));
                    }
                    "trySub" => {
                        return Ok(integer(0)
                            .checked_sub(integer(1))
                            .map_or(result(0, 3), |n| result(n, 0)));
                    }
                    "tryMul" => {
                        return Ok(integer(0)
                            .checked_mul(integer(1))
                            .map_or(result(0, 3), |n| result(n, 0)));
                    }
                    "tryDiv" => {
                        let divisor = integer(1);
                        return Ok(if divisor == 0 {
                            result(0, 4)
                        } else {
                            integer(0)
                                .checked_div(divisor)
                                .map_or(result(0, 3), |n| result(n, 0))
                        });
                    }
                    "isOk" => {
                        return Ok(Value::Bool(match &values[0] {
                            Value::IntResult { error, .. } | Value::BufferResult { error, .. } => {
                                *error == 0
                            }
                            _ => unreachable!("typed Result expression"),
                        }));
                    }
                    "valueOr" => {
                        let (value, code) = values[0].result();
                        return Ok(Value::Int(if code == 0 { value } else { integer(1) }));
                    }
                    "errorCode" => {
                        return Ok(Value::Int(match &values[0] {
                            Value::IntResult { error, .. } | Value::BufferResult { error, .. } => {
                                *error
                            }
                            _ => unreachable!("typed Result expression"),
                        }));
                    }
                    "bufferNew" => {
                        let capacity = integer(0);
                        let mut data = Vec::new();
                        let error = if capacity < 0 || capacity > (isize::MAX / 8) as i64 {
                            5
                        } else if data.try_reserve_exact(capacity as usize).is_err() {
                            6
                        } else {
                            0
                        };
                        return Ok(Value::BufferResult {
                            data: Rc::new(RefCell::new(data)),
                            error,
                        });
                    }
                    "bufferError" => {
                        return Ok(Value::BufferResult {
                            data: Rc::new(RefCell::new(Vec::new())),
                            error: integer(0).max(1),
                        });
                    }
                    "bufferPush" => {
                        let Value::BufferResult { data, error } = &values[0] else {
                            unreachable!()
                        };
                        if *error != 0 {
                            return Ok(result(0, *error));
                        }
                        let mut data = data.borrow_mut();
                        if data.try_reserve(1).is_err() {
                            return Ok(result(0, 6));
                        }
                        data.push(integer(1));
                        return Ok(result(integer(1), 0));
                    }
                    "bufferLen" => {
                        let Value::BufferResult { data, error } = &values[0] else {
                            unreachable!()
                        };
                        return Ok(Value::Int(if *error == 0 {
                            data.borrow().len() as i64
                        } else {
                            0
                        }));
                    }
                    "bufferGet" => {
                        let Value::BufferResult { data, error } = &values[0] else {
                            unreachable!()
                        };
                        let index = integer(1);
                        if *error != 0 {
                            return Ok(result(0, *error));
                        }
                        return Ok(data
                            .borrow()
                            .get(index.max(0) as usize)
                            .copied()
                            .filter(|_| index >= 0)
                            .map_or(result(0, 7), |value| result(value, 0)));
                    }
                    _ => {}
                }
                let f = self
                    .functions
                    .get(name.as_str())
                    .copied()
                    .ok_or_else(|| error(e.at, "runtime input requires an executable"))?;
                let mut frame = vec![None; f.locals.len()];
                for (slot, value) in frame.iter_mut().zip(values) {
                    *slot = Some(value);
                }
                match self.block(&f.body, &mut frame, depth + 1)? {
                    Flow::Return(v) => v,
                    _ => return Err(error(e.at, "function ended without returning a value")),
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
    ) -> Result<Flow<'a>> {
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
                    self.bytes = self
                        .bytes
                        .checked_sub(size)
                        .ok_or_else(|| error(e.at, "evaluation output limit exceeded"))?;
                    self.output.push(match v {
                        Value::Int(n) => Output::Number(n),
                        Value::Bool(b) => Output::Bool(b),
                        Value::Text(s) => Output::Text(s.to_owned()),
                        Value::IntResult { .. } | Value::BufferResult { .. } => {
                            unreachable!("Result cannot be printed")
                        }
                    });
                }
                Stmt::Return(e) => return Ok(Flow::Return(self.expr(e, slots, depth + 1)?)),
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
                            flow => return Ok(flow),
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
                            flow => return Ok(flow),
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
    eval.block(&main.body, &mut vec![None; main.locals.len()], 0)?;
    Ok(eval.output)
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
}
