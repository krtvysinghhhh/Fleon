//! Lower the typed program to a C translation unit. Every effectful
//! expression becomes a separate statement, including function arguments.
//! Sum types use a general tagged representation generated from the type
//! table with layout assertions and recursive destruction helpers.
use crate::ir::{BorrowKind, Expr, ExprKind, Function, MatchArm, Pattern, Program, Stmt};
use crate::modules::SourceMap;
use crate::types::{TypeKind, Types};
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
extern void *fleon_alloc(Size);
extern void *fleon_realloc(void *, Size, Size);
extern void fleon_free(void *, Size);
extern void fleon_assert_no_leaks(void);
typedef struct { const unsigned char *data; Size size; } Text;
typedef struct { I *data; Size length; Size capacity; } Buffer;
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
static void drop_buffer_value(Buffer *b) {
    if (b->data) fleon_free(b->data, b->capacity * sizeof(I));
    b->data = 0; b->length = 0; b->capacity = 0;
}
static Buffer empty_buffer(void) { Buffer b = {0, 0, 0}; return b; }
static Buffer take_buffer_value(Buffer *p) { Buffer b = *p; *p = empty_buffer(); return b; }
static int buffer_alloc(I capacity, Buffer *out) {
    if (capacity < 0 || capacity > (I)(((Size)-1)/sizeof(I))) return 5;
    Buffer b = {0, 0, (Size)capacity};
    if (b.capacity) {
        b.data = fleon_alloc(b.capacity * sizeof(I));
        if (!b.data) return 6;
    }
    *out = b;
    return 0;
}
static int buffer_push_value(Buffer *r, I value) {
    if (r->length == r->capacity) {
        Size next = r->capacity ? r->capacity * 2 : 4;
        if (next < r->capacity || next > ((Size)-1)/sizeof(I)) return 5;
        I *data = fleon_realloc(r->data, r->capacity * sizeof(I), next * sizeof(I));
        if (!data) return 6;
        r->data = data;
        r->capacity = next;
    }
    r->data[r->length++] = value;
    return 0;
}
"#;

fn c_type(t: Type) -> String {
    match t {
        Type::INT => "I".into(),
        Type::BOOL => "int".into(),
        Type::TEXT => "Text".into(),
        Type::BUFFER => "Buffer".into(),
        t => format!("F{}", t.index()),
    }
}

fn signature(f: &Function) -> String {
    let mut params = (0..f.params)
        .map(|i| match f.param_modes[i] {
            BorrowKind::Value => format!("{} v{i}", c_type(f.locals[i])),
            BorrowKind::Shared => format!("const {} *v{i}", c_type(f.locals[i])),
            BorrowKind::Mutable => format!("{} *v{i}", c_type(f.locals[i])),
        })
        .collect::<Vec<_>>()
        .join(",");
    if params.is_empty() {
        params.push_str("void");
    }
    format!(
        "static {} fn_{}({params})",
        f.result.map(c_type).unwrap_or_else(|| "void".into()),
        f.name
    )
}

fn emit_layout_asserts(out: &mut String, types: &Types, t: Type, index: usize) {
    if let (Ok(wasm), Ok(native)) = (types.layout(t, 4), types.layout(t, 8)) {
        writeln!(
            out,
            "#ifdef FLEON_WASM\n_Static_assert(sizeof(F{index}) == {} && _Alignof(F{index}) == {} && __builtin_offsetof(struct F{index}, tag) == 0 && sizeof(((struct F{index}*)0)->tag) == {} && __builtin_offsetof(struct F{index}, u) == {} && sizeof(((struct F{index}*)0)->u) == {}, \"F{index} wasm layout\");\n#else\n_Static_assert(sizeof(F{index}) == {} && _Alignof(F{index}) == {} && __builtin_offsetof(struct F{index}, tag) == 0 && sizeof(((struct F{index}*)0)->tag) == {} && __builtin_offsetof(struct F{index}, u) == {} && sizeof(((struct F{index}*)0)->u) == {}, \"F{index} native layout\");\n#endif",
            wasm.size,
            wasm.align,
            wasm.tag_size,
            wasm.payload_offset,
            wasm.payload_size,
            native.size,
            native.align,
            native.tag_size,
            native.payload_offset,
            native.payload_size
        )
        .unwrap();
    }
}

fn emit_scalar_layout_asserts(out: &mut String, types: &Types) {
    for (ty, name) in [
        (Type::INT, "I"),
        (Type::BOOL, "int"),
        (Type::TEXT, "Text"),
        (Type::BUFFER, "Buffer"),
    ] {
        if let (Ok(wasm), Ok(native)) = (types.layout(ty, 4), types.layout(ty, 8)) {
            writeln!(
                out,
                "#ifdef FLEON_WASM\n_Static_assert(sizeof({name}) == {} && _Alignof({name}) == {}, \"{name} wasm scalar layout\");\n#else\n_Static_assert(sizeof({name}) == {} && _Alignof({name}) == {}, \"{name} native scalar layout\");\n#endif",
                wasm.size, wasm.align, native.size, native.align
            )
            .unwrap();
        }
    }
}

fn emit_drop_field(out: &mut String, types: &Types, ty: Type, target: &str) {
    if !types.owns_resources(ty) {
        return;
    }
    if ty == Type::BUFFER {
        writeln!(out, "    drop_buffer_value(&{target});").unwrap();
    } else {
        writeln!(out, "    drop_{}(&{target});", ty.index()).unwrap();
    }
}

fn emit_zero_init(types: &Types, ty: Type) -> String {
    match types.kind(ty) {
        TypeKind::Int | TypeKind::Bool => "0".into(),
        TypeKind::Text => "(Text){0, 0}".into(),
        TypeKind::Buffer => "empty_buffer()".into(),
        TypeKind::Result(_, _) | TypeKind::Option(_) | TypeKind::Struct(_) | TypeKind::Enum(_) => {
            format!("empty_{}()", ty.index())
        }
    }
}

fn emit_struct_layout_asserts(
    out: &mut String,
    types: &Types,
    t: Type,
    struct_id: usize,
    index: usize,
) {
    if let (Ok(wasm), Ok(native), Ok(wasm_off), Ok(native_off)) = (
        types.layout(t, 4),
        types.layout(t, 8),
        types.struct_field_offsets(struct_id, 4),
        types.struct_field_offsets(struct_id, 8),
    ) {
        let wasm_fields = wasm_off
            .iter()
            .enumerate()
            .map(|(fi, off)| format!(" && __builtin_offsetof(struct F{index}, f{fi}) == {off}"))
            .collect::<String>();
        let native_fields = native_off
            .iter()
            .enumerate()
            .map(|(fi, off)| format!(" && __builtin_offsetof(struct F{index}, f{fi}) == {off}"))
            .collect::<String>();
        writeln!(
            out,
            "#ifdef FLEON_WASM\n_Static_assert(sizeof(F{index}) == {} && _Alignof(F{index}) == {}{wasm_fields}, \"F{index} wasm struct layout\");\n#else\n_Static_assert(sizeof(F{index}) == {} && _Alignof(F{index}) == {}{native_fields}, \"F{index} native struct layout\");\n#endif",
            wasm.size, wasm.align, native.size, native.align
        )
        .unwrap();
    }
}

fn topo_order(types: &Types) -> Vec<usize> {
    let mut visited = vec![false; types.len()];
    let mut order = Vec::with_capacity(types.len());
    fn visit(types: &Types, idx: usize, visited: &mut [bool], order: &mut Vec<usize>) {
        if visited[idx] {
            return;
        }
        visited[idx] = true;
        match types.kind(types.type_at(idx)) {
            TypeKind::Result(v, e) => {
                visit(types, v.index(), visited, order);
                visit(types, e.index(), visited, order);
            }
            TypeKind::Option(v) => visit(types, v.index(), visited, order),
            TypeKind::Struct(id) => {
                for &(_, fty) in &types.struct_def(id).fields {
                    visit(types, fty.index(), visited, order);
                }
            }
            TypeKind::Enum(id) => {
                for variant in &types.enum_def(id).variants {
                    for field in &variant.fields {
                        visit(types, field.index(), visited, order);
                    }
                }
            }
            _ => {}
        }
        order.push(idx);
    }
    for idx in 0..types.len() {
        visit(types, idx, &mut visited, &mut order);
    }
    order
}

fn emit_type_support(program: &Program) -> String {
    let mut out = String::new();
    let types = &program.types;
    emit_scalar_layout_asserts(&mut out, types);
    for index in topo_order(types) {
        let t = types.type_at(index);
        match types.kind(t) {
            TypeKind::Struct(struct_id) => {
                let name = format!("F{index}");
                let def = types.struct_def(struct_id);
                writeln!(out, "typedef struct {name} {name};").unwrap();
                write!(out, "struct {name} {{ ").unwrap();
                for (fi, &(_, fty)) in def.fields.iter().enumerate() {
                    write!(out, "{} f{fi}; ", c_type(fty)).unwrap();
                }
                writeln!(out, "}};").unwrap();
                emit_struct_layout_asserts(&mut out, types, t, struct_id, index);
                let params = def
                    .fields
                    .iter()
                    .enumerate()
                    .map(|(fi, &(_, fty))| format!("{} a{fi}", c_type(fty)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let inits = (0..def.fields.len())
                    .map(|fi| format!("a{fi}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(
                    out,
                    "static {name} make_{index}({params}) {{ {name} s = {{ {inits} }}; return s; }}"
                )
                .unwrap();
                let empties = def
                    .fields
                    .iter()
                    .map(|&(_, fty)| emit_zero_init(types, fty))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(
                    out,
                    "static {name} empty_{index}(void) {{ {name} s = {{ {empties} }}; return s; }}"
                )
                .unwrap();
                if types.owns_resources(t) {
                    writeln!(
                        out,
                        "static {name} take_{index}({name} *p) {{ {name} r = *p; *p = empty_{index}(); return r; }}"
                    )
                    .unwrap();
                    writeln!(out, "static void drop_{index}({name} *p) {{").unwrap();
                    for (fi, &(_, fty)) in def.fields.iter().enumerate().rev() {
                        emit_drop_field(&mut out, types, fty, &format!("p->f{fi}"));
                    }
                    writeln!(out, "    *p = empty_{index}();").unwrap();
                    writeln!(out, "}}").unwrap();
                }
            }
            TypeKind::Enum(enum_id) => {
                let name = format!("F{index}");
                let def = types.enum_def(enum_id);
                writeln!(out, "typedef struct {name} {name};").unwrap();
                write!(out, "struct {name} {{ unsigned char tag; union {{ ").unwrap();
                for (tag, variant) in def.variants.iter().enumerate() {
                    let field = variant
                        .fields
                        .first()
                        .map(|ty| c_type(*ty))
                        .unwrap_or_else(|| "unsigned char".into());
                    write!(out, "{field} v{tag}; ").unwrap();
                }
                writeln!(out, "}} u; }};").unwrap();
                emit_layout_asserts(&mut out, types, t, index);
                for (tag, variant) in def.variants.iter().enumerate() {
                    let field_ty = variant.fields.first().copied();
                    let params = field_ty
                        .map(|ty| format!("{} a", c_type(ty)))
                        .unwrap_or_else(|| "void".into());
                    let payload = field_ty
                        .map(|_| format!(" r.u.v{tag} = a;"))
                        .unwrap_or_default();
                    writeln!(
                        out,
                        "static {name} make_{index}_{tag}({params}) {{ {name} r = {{0}}; r.tag = {tag};{payload} return r; }}"
                    )
                    .unwrap();
                }
                writeln!(
                    out,
                    "static {name} empty_{index}(void) {{ {name} r = {{0}}; r.tag = 255; return r; }}"
                )
                .unwrap();
                if types.owns_resources(t) {
                    writeln!(
                        out,
                        "static {name} take_{index}({name} *p) {{ {name} r = *p; *p = empty_{index}(); return r; }}"
                    )
                    .unwrap();
                    writeln!(out, "static void drop_{index}({name} *p) {{").unwrap();
                    for (tag, variant) in def.variants.iter().enumerate() {
                        if let Some(&field_ty) = variant.fields.first()
                            && types.owns_resources(field_ty)
                        {
                            writeln!(out, "    if (p->tag == {tag}) {{").unwrap();
                            emit_drop_field(&mut out, types, field_ty, &format!("p->u.v{tag}"));
                            writeln!(out, "    }}").unwrap();
                        }
                    }
                    writeln!(out, "    *p = empty_{index}();").unwrap();
                    writeln!(out, "}}\n").unwrap();
                }
            }
            TypeKind::Result(value, error) => {
                let name = format!("F{index}");
                let value_ty = c_type(value);
                let error_ty = c_type(error);
                writeln!(out, "typedef struct {name} {name};").unwrap();
                writeln!(
                    out,
                    "struct {name} {{ unsigned char tag; union {{ {value_ty} ok; {error_ty} err; }} u; }};"
                )
                .unwrap();
                emit_layout_asserts(&mut out, types, t, index);
                writeln!(
                    out,
                    "static {name} ok_{index}({value_ty} a) {{ {name} r = {{0}}; r.tag = 0; r.u.ok = a; return r; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static {name} err_{index}({error_ty} a) {{ {name} r = {{0}}; r.tag = 1; r.u.err = a; return r; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static int is_ok_{index}({name} r) {{ return r.tag == 0; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static int is_err_{index}({name} r) {{ return r.tag == 1; }}"
                )
                .unwrap();
                if types.copyable(value) {
                    writeln!(
                        out,
                        "static {value_ty} value_or_{index}({name} r, {value_ty} fallback) {{ return r.tag == 0 ? r.u.ok : fallback; }}"
                    )
                    .unwrap();
                }
                if types.copyable(error) {
                    writeln!(
                        out,
                        "static {error_ty} error_or_{index}({name} r, {error_ty} fallback) {{ return r.tag == 1 ? r.u.err : fallback; }}"
                    )
                    .unwrap();
                }
                if error == Type::INT {
                    writeln!(
                        out,
                        "static I error_code_{index}({name} r) {{ return r.tag == 1 ? r.u.err : 0; }}"
                    )
                    .unwrap();
                }
                writeln!(
                    out,
                    "static {name} empty_{index}(void) {{ {name} r = {{0}}; r.tag = 2; return r; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static {value_ty} take_ok_{index}({name} *p) {{ {value_ty} v = p->u.ok; *p = empty_{index}(); return v; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static {error_ty} take_err_{index}({name} *p) {{ {error_ty} v = p->u.err; *p = empty_{index}(); return v; }}"
                )
                .unwrap();
                if types.owns_resources(t) {
                    writeln!(
                        out,
                        "static {name} take_{index}({name} *p) {{ {name} r = *p; *p = empty_{index}(); return r; }}"
                    )
                    .unwrap();
                    writeln!(out, "static void drop_{index}({name} *p) {{").unwrap();
                    if types.owns_resources(value) {
                        writeln!(out, "    if (p->tag == 0) {{").unwrap();
                        emit_drop_field(&mut out, types, value, "p->u.ok");
                        writeln!(out, "    }}").unwrap();
                    }
                    if types.owns_resources(error) {
                        writeln!(out, "    if (p->tag == 1) {{").unwrap();
                        emit_drop_field(&mut out, types, error, "p->u.err");
                        writeln!(out, "    }}").unwrap();
                    }
                    writeln!(out, "    *p = empty_{index}();").unwrap();
                    writeln!(out, "}}").unwrap();
                }
                if types.is_buffer_wrapper(t) {
                    let ri = Type::INT_RESULT.index();
                    writeln!(
                        out,
                        "static F{ri} buffer_push_{index}({name} *r, I value) {{\n    if (r->tag != 0) return err_{ri}(r->tag == 1 ? r->u.err : 1);\n    int code = buffer_push_value(&r->u.ok, value);\n    return code ? err_{ri}(code) : ok_{ri}(value);\n}}"
                    )
                    .unwrap();
                    writeln!(
                        out,
                        "static I buffer_len_{index}({name} r) {{ return r.tag == 0 ? (I)r.u.ok.length : 0; }}"
                    )
                    .unwrap();
                    writeln!(
                        out,
                        "static F{ri} buffer_get_{index}({name} r, I index) {{\n    if (r.tag != 0) return err_{ri}(r.tag == 1 ? r.u.err : 1);\n    return index < 0 || index >= (I)r.u.ok.length ? err_{ri}(7) : ok_{ri}(r.u.ok.data[index]);\n}}"
                    )
                    .unwrap();
                }
            }
            TypeKind::Option(value) => {
                let name = format!("F{index}");
                let value_ty = c_type(value);
                writeln!(out, "typedef struct {name} {name};").unwrap();
                writeln!(
                    out,
                    "struct {name} {{ unsigned char tag; union {{ {value_ty} some; }} u; }};"
                )
                .unwrap();
                emit_layout_asserts(&mut out, types, t, index);
                writeln!(
                    out,
                    "static {name} some_{index}({value_ty} a) {{ {name} r = {{0}}; r.tag = 1; r.u.some = a; return r; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static {name} none_{index}(void) {{ {name} r = {{0}}; r.tag = 0; return r; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static int is_some_{index}({name} r) {{ return r.tag == 1; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static int is_none_{index}({name} r) {{ return r.tag == 0; }}"
                )
                .unwrap();
                if types.copyable(value) {
                    writeln!(
                        out,
                        "static {value_ty} value_or_{index}({name} r, {value_ty} fallback) {{ return r.tag == 1 ? r.u.some : fallback; }}"
                    )
                    .unwrap();
                }
                writeln!(
                    out,
                    "static {name} empty_{index}(void) {{ {name} r = {{0}}; r.tag = 2; return r; }}"
                )
                .unwrap();
                writeln!(
                    out,
                    "static {value_ty} take_some_{index}({name} *p) {{ {value_ty} v = p->u.some; *p = empty_{index}(); return v; }}"
                )
                .unwrap();
                if types.owns_resources(t) {
                    writeln!(
                        out,
                        "static {name} take_{index}({name} *p) {{ {name} r = *p; *p = empty_{index}(); return r; }}"
                    )
                    .unwrap();
                    writeln!(out, "static void drop_{index}({name} *p) {{").unwrap();
                    writeln!(out, "    if (p->tag == 1) {{").unwrap();
                    emit_drop_field(&mut out, types, value, "p->u.some");
                    writeln!(out, "    }}").unwrap();
                    writeln!(out, "    *p = empty_{index}();").unwrap();
                    writeln!(out, "}}").unwrap();
                }
                if value == Type::BUFFER {
                    writeln!(
                        out,
                        "static {name} buffer_try_new_{index}(I capacity) {{\n    Buffer b;\n    if (buffer_alloc(capacity, &b)) return none_{index}();\n    return some_{index}(b);\n}}"
                    )
                    .unwrap();
                    let ri = Type::INT_RESULT.index();
                    writeln!(
                        out,
                        "static F{ri} buffer_push_{index}({name} *r, I value) {{\n    if (r->tag != 1) return err_{ri}(1);\n    int code = buffer_push_value(&r->u.some, value);\n    return code ? err_{ri}(code) : ok_{ri}(value);\n}}"
                    )
                    .unwrap();
                    writeln!(
                        out,
                        "static I buffer_len_{index}({name} r) {{ return r.tag == 1 ? (I)r.u.some.length : 0; }}"
                    )
                    .unwrap();
                    writeln!(
                        out,
                        "static F{ri} buffer_get_{index}({name} r, I index) {{\n    if (r.tag != 1) return err_{ri}(1);\n    return index < 0 || index >= (I)r.u.some.length ? err_{ri}(7) : ok_{ri}(r.u.some.data[index]);\n}}"
                    )
                    .unwrap();
                }
            }
            _ => {}
        }
    }
    let ri = Type::INT_RESULT.index();
    let br = Type::BUFFER_RESULT.index();
    write!(
        out,
        r#"
static F{ri} try_read_int(void) {{ I v, e; fleon_try_read_int(&v, &e); return e ? err_{ri}(e) : ok_{ri}(v); }}
static F{ri} ok_int(I v) {{ return ok_{ri}(v); }}
static F{ri} error_int(I code) {{ return err_{ri}(code > 0 ? code : 1); }}
static F{ri} try_add(I a, I b) {{ I c; return __builtin_add_overflow(a, b, &c) ? err_{ri}(3) : ok_{ri}(c); }}
static F{ri} try_sub(I a, I b) {{ I c; return __builtin_sub_overflow(a, b, &c) ? err_{ri}(3) : ok_{ri}(c); }}
static F{ri} try_mul(I a, I b) {{
#ifdef FLEON_WASM
    if (a > 0 ? (b > F_MAX/a || b < F_MIN/a) :
        a < 0 && (b < 0 ? a < F_MAX/b : b > 0 && a < F_MIN/b)) return err_{ri}(3);
    return ok_{ri}(a * b);
#else
    I c; return __builtin_mul_overflow(a, b, &c) ? err_{ri}(3) : ok_{ri}(c);
#endif
}}
static F{ri} try_quot(I a, I b) {{ return !b ? err_{ri}(4) : a == F_MIN && b == -1 ? err_{ri}(3) : ok_{ri}(a / b); }}
static F{br} buffer_new(I capacity) {{ Buffer b; I e = buffer_alloc(capacity, &b); return e ? err_{br}(e) : ok_{br}(b); }}
static F{br} buffer_error(I code) {{ return err_{br}(code > 0 ? code : 1); }}
"#
    )
    .unwrap();
    out
}

struct Lower<'a> {
    c: String,
    next: usize,
    map: Option<&'a SourceMap>,
    owned: Vec<usize>,
    local_types: Vec<Type>,
    param_modes: Vec<BorrowKind>,
    owned_temps: Vec<(Type, String)>,
    result: Option<Type>,
    types: &'a Types,
}

impl Lower<'_> {
    fn is_borrowed(&self, slot: usize) -> bool {
        self.param_modes
            .get(slot)
            .is_some_and(|mode| *mode != BorrowKind::Value)
    }
    fn place_expr(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Local(slot) => Some(if self.is_borrowed(*slot) {
                format!("(*v{slot})")
            } else {
                format!("v{slot}")
            }),
            ExprKind::Field(base, idx) => self.place_expr(base).map(|p| format!("{p}.f{idx}")),
            _ => None,
        }
    }
    fn borrow_place(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Local(slot) => Some(if self.is_borrowed(*slot) {
                format!("v{slot}")
            } else {
                format!("&v{slot}")
            }),
            ExprKind::Field(base, idx) => self.place_expr(base).map(|p| format!("&({p}.f{idx})")),
            _ => None,
        }
    }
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
        writeln!(self.c, "{} t{id} = {init};", c_type(t)).unwrap();
        let name = format!("t{id}");
        if self.types.owns_resources(t) {
            self.owned_temps.push((t, name.clone()));
        }
        name
    }
    fn raw_temp(&mut self, t: Type, init: &str) -> String {
        let id = self.next;
        self.next += 1;
        writeln!(self.c, "{} t{id} = {init};", c_type(t)).unwrap();
        format!("t{id}")
    }
    fn raw_declared(&mut self, t: Type) -> String {
        let id = self.next;
        self.next += 1;
        writeln!(self.c, "{} t{id};", c_type(t)).unwrap();
        format!("t{id}")
    }
    fn forget_temp(&mut self, name: &str) {
        if let Some(position) = self
            .owned_temps
            .iter()
            .rposition(|(_, candidate)| candidate == name)
        {
            self.owned_temps.remove(position);
        }
    }
    fn consume_owned(&mut self, ty: Type, lowered: &str) -> String {
        if self.types.owns_resources(ty) {
            let taken = self.take_place(ty, lowered);
            self.forget_temp(lowered);
            taken
        } else {
            lowered.to_owned()
        }
    }
    fn c_int_literal(n: i64) -> String {
        if n == i64::MIN {
            "F_MIN".into()
        } else {
            format!("((I){n}LL)")
        }
    }
    fn c_text(text: &str) -> String {
        let mut lit = String::new();
        for byte in text.bytes() {
            write!(lit, "\\{byte:03o}").unwrap();
        }
        format!(
            "((Text){{(const unsigned char *)\"{lit}\",{}}})",
            text.len()
        )
    }
    fn drop_place(&mut self, ty: Type, place: &str) {
        if !self.types.owns_resources(ty) {
            return;
        }
        if ty == Type::BUFFER {
            writeln!(self.c, "drop_buffer_value(&{place});").unwrap();
        } else {
            writeln!(self.c, "drop_{}(&{place});", ty.index()).unwrap();
        }
    }
    fn take_place(&self, ty: Type, place: &str) -> String {
        if ty == Type::BUFFER {
            format!("take_buffer_value(&{place})")
        } else {
            format!("take_{}(&{place})", ty.index())
        }
    }
    fn expr(&mut self, e: &Expr) -> String {
        use ExprKind::*;
        self.location(e.at);
        match &e.kind {
            Int(n) => Self::c_int_literal(*n),
            Bool(b) => i32::from(*b).to_string(),
            Text(s) => Self::c_text(s),
            Local(n) => {
                if self.is_borrowed(*n) {
                    format!("(*v{n})")
                } else {
                    format!("v{n}")
                }
            }
            MoveLocal(n) => {
                let taken = self.take_place(e.ty, &format!("v{n}"));
                self.temp(e.ty, &taken)
            }
            Borrow(_, _) => unreachable!("verified borrow outside call"),
            StructLit(inits) => {
                let mut lowered = vec![String::new(); inits.len()];
                for (idx, init) in inits {
                    let val = self.expr(init);
                    lowered[*idx] = self.consume_owned(init.ty, &val);
                }
                self.temp(
                    e.ty,
                    &format!("make_{}({})", e.ty.index(), lowered.join(",")),
                )
            }
            EnumLit(tag, payload) => {
                let arg = if let Some(payload) = payload {
                    let value = self.expr(payload);
                    self.consume_owned(payload.ty, &value)
                } else {
                    String::new()
                };
                self.temp(e.ty, &format!("make_{}_{}({arg})", e.ty.index(), tag))
            }
            Field(base, idx) => {
                if let Local(slot) = base.kind {
                    let place = if self.is_borrowed(slot) {
                        format!("(*v{slot}).f{idx}")
                    } else {
                        format!("v{slot}.f{idx}")
                    };
                    if self.types.owns_resources(e.ty) {
                        place
                    } else {
                        self.temp(e.ty, &place)
                    }
                } else {
                    let lowered = self.expr(base);
                    if self.types.owns_resources(e.ty) {
                        format!("({lowered}).f{idx}")
                    } else {
                        let out = self.temp(e.ty, &format!("({lowered}).f{idx}"));
                        if self.types.owns_resources(base.ty) {
                            self.drop_place(base.ty, &lowered);
                            self.forget_temp(&lowered);
                        }
                        out
                    }
                }
            }
            ResultOk(inner) => {
                let id = e.ty.index();
                let arg = self.expr(inner);
                let arg = self.consume_owned(inner.ty, &arg);
                self.temp(e.ty, &format!("ok_{id}({arg})"))
            }
            ResultErr(inner) => {
                let id = e.ty.index();
                let arg = self.expr(inner);
                let arg = self.consume_owned(inner.ty, &arg);
                self.temp(e.ty, &format!("err_{id}({arg})"))
            }
            OptionSome(inner) => {
                let id = e.ty.index();
                let arg = self.expr(inner);
                let arg = self.consume_owned(inner.ty, &arg);
                self.temp(e.ty, &format!("some_{id}({arg})"))
            }
            OptionNone => {
                let id = e.ty.index();
                self.temp(e.ty, &format!("none_{id}()"))
            }
            Propagate(inner) => self.propagate(inner),
            Match(scrutinee, arms) => self.match_expr(e.ty, scrutinee, arms),
            Block(stmts, drops, value) => {
                self.block(stmts);
                let result = self.expr(value);
                for slot in drops {
                    let ty = self.local_types[*slot];
                    self.drop_place(ty, &format!("v{slot}"));
                }
                result
            }
            Unreachable => {
                let init = if e.ty == Type::BUFFER {
                    "empty_buffer()".to_owned()
                } else if matches!(
                    self.types.kind(e.ty),
                    TypeKind::Result(_, _)
                        | TypeKind::Option(_)
                        | TypeKind::Struct(_)
                        | TypeKind::Enum(_)
                ) {
                    format!("empty_{}()", e.ty.index())
                } else {
                    "0".to_owned()
                };
                let dummy = self.raw_temp(e.ty, &init);
                writeln!(self.c, "fleon_fault();").unwrap();
                dummy
            }
            Call(n, args) => {
                let mut borrowed_temps: Vec<(Type, String)> = Vec::new();
                let mut lowered = Vec::with_capacity(args.len());
                for arg in args {
                    if let Borrow(_, inner) = &arg.kind {
                        let ptr = if let Some(lval) = self.borrow_place(inner) {
                            lval
                        } else {
                            let val = self.expr(inner);
                            if self.types.owns_resources(inner.ty) {
                                borrowed_temps.push((inner.ty, val.clone()));
                                format!("&{val}")
                            } else {
                                let tmp = self.raw_temp(inner.ty, &val);
                                format!("&{tmp}")
                            }
                        };
                        lowered.push(ptr);
                    } else {
                        lowered.push(self.expr(arg));
                    }
                }
                let args_text = lowered.join(",");
                let name = match n.as_str() {
                    "readInt" => "fleon_read_int".to_owned(),
                    "argInt" => "fleon_arg_int".to_owned(),
                    "argc" => "fleon_argc".to_owned(),
                    "tryReadInt" => "try_read_int".to_owned(),
                    "okInt" => "ok_int".to_owned(),
                    "errorInt" => "error_int".to_owned(),
                    "tryAdd" => "try_add".to_owned(),
                    "trySub" => "try_sub".to_owned(),
                    "tryMul" => "try_mul".to_owned(),
                    "tryDiv" => "try_quot".to_owned(),
                    "bufferNew" => "buffer_new".to_owned(),
                    "bufferError" => "buffer_error".to_owned(),
                    "bufferTryNew" => format!("buffer_try_new_{}", e.ty.index()),
                    "isOk" => format!("is_ok_{}", args[0].ty.index()),
                    "isErr" => format!("is_err_{}", args[0].ty.index()),
                    "isSome" => format!("is_some_{}", args[0].ty.index()),
                    "isNone" => format!("is_none_{}", args[0].ty.index()),
                    "valueOr" => format!("value_or_{}", args[0].ty.index()),
                    "errorOr" => format!("error_or_{}", args[0].ty.index()),
                    "errorCode" => format!("error_code_{}", args[0].ty.index()),
                    "bufferPush" => format!("buffer_push_{}", args[0].ty.index()),
                    "bufferLen" => format!("buffer_len_{}", args[0].ty.index()),
                    "bufferGet" => format!("buffer_get_{}", args[0].ty.index()),
                    n => format!("fn_{n}"),
                };
                let call_args = if n == "bufferPush" {
                    format!("&{},{}", lowered[0], lowered[1])
                } else {
                    args_text
                };
                let result = self.temp(e.ty, &format!("{name}({call_args})"));
                let builtin = matches!(
                    n.as_str(),
                    "readInt"
                        | "argInt"
                        | "argc"
                        | "tryReadInt"
                        | "okInt"
                        | "errorInt"
                        | "tryAdd"
                        | "trySub"
                        | "tryMul"
                        | "tryDiv"
                        | "bufferNew"
                        | "bufferError"
                        | "bufferTryNew"
                        | "isOk"
                        | "isErr"
                        | "isSome"
                        | "isNone"
                        | "valueOr"
                        | "errorOr"
                        | "errorCode"
                        | "bufferPush"
                        | "bufferLen"
                        | "bufferGet"
                );
                if builtin {
                    if matches!(
                        n.as_str(),
                        "isOk"
                            | "isErr"
                            | "isSome"
                            | "isNone"
                            | "valueOr"
                            | "errorOr"
                            | "errorCode"
                            | "bufferLen"
                            | "bufferGet"
                    ) {
                        for (arg, lowered) in args.iter().zip(&lowered) {
                            if self.types.owns_resources(arg.ty)
                                && !matches!(arg.kind, Local(_) | Field(_, _))
                            {
                                self.drop_place(arg.ty, lowered);
                                self.forget_temp(lowered);
                            }
                        }
                    }
                } else {
                    for (ty, name) in borrowed_temps.into_iter().rev() {
                        self.drop_place(ty, &name);
                        self.forget_temp(&name);
                    }
                    for (arg, lowered) in args.iter().zip(&lowered) {
                        if !matches!(arg.kind, Borrow(_, _)) && self.types.owns_resources(arg.ty) {
                            self.forget_temp(lowered);
                        }
                    }
                }
                result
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
                    let result = self.temp(Type::BOOL, &a);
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
                    Kind::EqualEqual | Kind::BangEqual if left.ty == Type::TEXT => {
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
                    if self.types.owns_resources(e.ty) {
                        self.drop_place(e.ty, &format!("v{slot}"));
                    }
                    writeln!(self.c, "v{slot} = {x};").unwrap();
                    if self.types.owns_resources(e.ty) {
                        self.forget_temp(&x);
                    }
                }
                Stmt::Print(e) => {
                    let arg = self.expr(e);
                    match e.ty {
                        Type::INT => writeln!(self.c, "fleon_print_int({arg});"),
                        Type::BOOL => writeln!(self.c,"fleon_print_text((const unsigned char *)({arg} ? \"true\" : \"false\"), {arg} ? 4 : 5);"),
                        Type::TEXT => writeln!(self.c, "fleon_print_text(({arg}).data, ({arg}).size);"),
                        _ => unreachable!("non-scalar value cannot be printed"),
                    }
                    .unwrap();
                }
                Stmt::Return(e) => {
                    let mut arg = self.expr(e);
                    if self.types.owns_resources(e.ty) {
                        if let ExprKind::Local(slot) = e.kind {
                            arg = self.take_place(e.ty, &format!("v{slot}"));
                        } else {
                            self.forget_temp(&arg);
                        }
                    }
                    let result = self.raw_temp(e.ty, &arg);
                    self.cleanup();
                    writeln!(self.c, "--call_depth; return {result};").unwrap();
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
                Stmt::Break(drops) | Stmt::Continue(drops) => {
                    for slot in drops {
                        let ty = self.local_types[*slot];
                        self.drop_place(ty, &format!("v{slot}"));
                    }
                    self.c.push_str(if matches!(s, Stmt::Break(_)) {
                        "break;\n"
                    } else {
                        "continue;\n"
                    });
                }
                Stmt::Drop(slot) => {
                    let ty = self.local_types[*slot];
                    self.drop_place(ty, &format!("v{slot}"));
                }
            }
        }
    }

    fn emit_all_drops(&mut self) {
        let temps = self.owned_temps.clone();
        for (ty, name) in temps.into_iter().rev() {
            self.drop_place(ty, &name);
        }
        for slot in self.owned.clone().into_iter().rev() {
            let ty = self.local_types[slot];
            self.drop_place(ty, &format!("v{slot}"));
        }
    }
    fn cleanup(&mut self) {
        self.emit_all_drops();
        self.owned_temps.clear();
    }
    fn propagate(&mut self, inner: &Expr) -> String {
        let operand_ty = inner.ty;
        let operand = self.expr(inner);
        let target = self.result.expect("verified propagation");
        let is_result = matches!(self.types.kind(operand_ty), TypeKind::Result(_, _));
        let payload_ty = match self.types.kind(operand_ty) {
            TypeKind::Result(value, _) => value,
            TypeKind::Option(value) => value,
            _ => unreachable!("typed propagation operand"),
        };
        let oi = operand_ty.index();
        let ti = target.index();
        let owned = self.types.owns_resources(operand_ty);
        let condition = if is_result {
            format!("{operand}.tag == 1")
        } else {
            format!("{operand}.tag == 0")
        };
        writeln!(self.c, "if ({condition}) {{").unwrap();
        let init = if is_result {
            if owned {
                format!("err_{ti}(take_err_{oi}(&{operand}))")
            } else {
                format!("err_{ti}({operand}.u.err)")
            }
        } else {
            format!("none_{ti}()")
        };
        let ret = self.raw_temp(target, &init);
        self.emit_all_drops();
        writeln!(self.c, "--call_depth; return {ret};").unwrap();
        writeln!(self.c, "}}").unwrap();
        let success = if is_result {
            if owned {
                format!("take_ok_{oi}(&{operand})")
            } else {
                format!("{operand}.u.ok")
            }
        } else if owned {
            format!("take_some_{oi}(&{operand})")
        } else {
            format!("{operand}.u.some")
        };
        if owned {
            self.forget_temp(&operand);
        }
        self.temp(payload_ty, &success)
    }
    fn pattern_test(&self, path: &str, ty: Type, pattern: &Pattern) -> String {
        match pattern {
            Pattern::Wild | Pattern::Bind(_) => "1".into(),
            Pattern::Int(n) => format!("(({path}) == {})", Self::c_int_literal(*n)),
            Pattern::Bool(b) => format!("(({path}) == {})", i32::from(*b)),
            Pattern::Text(s) => format!("same_text({path}, {})", Self::c_text(s)),
            Pattern::Ok(sub) => {
                let TypeKind::Result(value, _) = self.types.kind(ty) else {
                    return "0".into();
                };
                format!(
                    "(({path}).tag == 0 && ({}))",
                    self.pattern_test(&format!("({path}).u.ok"), value, sub)
                )
            }
            Pattern::Err(sub) => {
                let TypeKind::Result(_, error) = self.types.kind(ty) else {
                    return "0".into();
                };
                format!(
                    "(({path}).tag == 1 && ({}))",
                    self.pattern_test(&format!("({path}).u.err"), error, sub)
                )
            }
            Pattern::Some(sub) => {
                let TypeKind::Option(value) = self.types.kind(ty) else {
                    return "0".into();
                };
                format!(
                    "(({path}).tag == 1 && ({}))",
                    self.pattern_test(&format!("({path}).u.some"), value, sub)
                )
            }
            Pattern::None => format!("(({path}).tag == 0)"),
            Pattern::Variant(tag, payload) => {
                let condition = if let Some(payload) = payload {
                    let TypeKind::Enum(enum_id) = self.types.kind(ty) else {
                        return "0".into();
                    };
                    let Some(field_ty) = self.types.enum_def(enum_id).variants[*tag].fields.first()
                    else {
                        return "0".into();
                    };
                    self.pattern_test(&format!("({path}).u.v{tag}"), *field_ty, payload)
                } else {
                    "1".into()
                };
                format!("(({path}).tag == {tag} && ({condition}))")
            }
        }
    }
    fn pattern_bind(&mut self, path: &str, ty: Type, pattern: &Pattern) {
        match pattern {
            Pattern::Wild
            | Pattern::Int(_)
            | Pattern::Bool(_)
            | Pattern::Text(_)
            | Pattern::None
            | Pattern::Variant(_, None) => {}
            Pattern::Bind(slot) => {
                if ty == Type::BUFFER {
                    writeln!(self.c, "v{slot} = take_buffer_value(&({path}));").unwrap();
                } else if self.types.owns_resources(ty) {
                    writeln!(self.c, "v{slot} = take_{}(&({path}));", ty.index()).unwrap();
                } else {
                    writeln!(self.c, "v{slot} = {path};").unwrap();
                }
            }
            Pattern::Ok(sub) => {
                if let TypeKind::Result(value, _) = self.types.kind(ty) {
                    self.pattern_bind(&format!("({path}).u.ok"), value, sub);
                }
            }
            Pattern::Err(sub) => {
                if let TypeKind::Result(_, error) = self.types.kind(ty) {
                    self.pattern_bind(&format!("({path}).u.err"), error, sub);
                }
            }
            Pattern::Some(sub) => {
                if let TypeKind::Option(value) = self.types.kind(ty) {
                    self.pattern_bind(&format!("({path}).u.some"), value, sub);
                }
            }
            Pattern::Variant(tag, Some(sub)) => {
                if let TypeKind::Enum(enum_id) = self.types.kind(ty)
                    && let Some(&field_ty) =
                        self.types.enum_def(enum_id).variants[*tag].fields.first()
                {
                    self.pattern_bind(&format!("({path}).u.v{tag}"), field_ty, sub);
                }
            }
        }
    }
    fn match_expr(&mut self, result_ty: Type, scrutinee: &Expr, arms: &[MatchArm]) -> String {
        let scrutinee_ty = scrutinee.ty;
        let s = self.expr(scrutinee);
        let res = self.raw_declared(result_ty);
        let matched = self.next;
        self.next += 1;
        writeln!(self.c, "int m{matched} = 0;").unwrap();
        for arm in arms {
            let condition = self.pattern_test(&s, scrutinee_ty, &arm.pattern);
            writeln!(self.c, "if (!m{matched} && ({condition})) {{").unwrap();
            writeln!(self.c, "m{matched} = 1;").unwrap();
            self.pattern_bind(&s, scrutinee_ty, &arm.pattern);
            let value = self.expr(&arm.body);
            writeln!(self.c, "{res} = {value};").unwrap();
            if self.types.owns_resources(arm.body.ty) {
                self.forget_temp(&value);
            }
            for slot in &arm.drops {
                let ty = self.local_types[*slot];
                self.drop_place(ty, &format!("v{slot}"));
            }
            writeln!(self.c, "}}").unwrap();
        }
        writeln!(self.c, "if (!m{matched}) fleon_fault();").unwrap();
        if self.types.owns_resources(scrutinee_ty) {
            self.drop_place(scrutinee_ty, &s);
            self.forget_temp(&s);
        }
        if self.types.owns_resources(result_ty) {
            self.owned_temps.push((result_ty, res.clone()));
        }
        res
    }
}

pub(super) fn emit(program: &Program) -> String {
    lower(program, None)
}

pub(super) fn emit_debug(program: &Program, map: &SourceMap) -> String {
    lower(program, Some(map))
}

fn lower(program: &Program, map: Option<&SourceMap>) -> String {
    let support = emit_type_support(program);
    let mut out = Lower {
        c: format!("{PRELUDE}{support}"),
        next: 0,
        map,
        owned: Vec::new(),
        local_types: Vec::new(),
        param_modes: Vec::new(),
        owned_temps: Vec::new(),
        result: None,
        types: &program.types,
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
        out.local_types = f.locals.clone();
        out.param_modes = f.param_modes.clone();
        out.result = f.result;
        out.owned_temps.clear();
        out.owned = f
            .locals
            .iter()
            .enumerate()
            .filter_map(|(slot, ty)| {
                (program.types.owns_resources(*ty)
                    && f.param_modes
                        .get(slot)
                        .is_none_or(|mode| *mode == BorrowKind::Value))
                .then_some(slot)
            })
            .collect();
        for (i, local) in f.locals.iter().enumerate().skip(f.params) {
            if program.types.owns_resources(*local) {
                let init = if *local == Type::BUFFER {
                    "empty_buffer()".to_owned()
                } else {
                    format!("empty_{}()", local.index())
                };
                writeln!(out.c, "{} v{i} = {init};", c_type(*local)).unwrap();
            } else {
                writeln!(out.c, "{} v{i};", c_type(*local)).unwrap();
            }
        }
        out.block(&f.body);
        if f.result.is_none() {
            out.cleanup();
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
    fleon_assert_no_leaks();
    return 0;
}
#endif
"#,
    );
    out.c
}
