//! Canonical, program-local identities, classifications and target layouts for
//! structural types.
use std::collections::HashMap;
use std::fmt;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Type(usize);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum TypeKind {
    Int,
    Bool,
    Text,
    Buffer,
    Result(Type, Type),
    Option(Type),
    Struct(usize),
    Enum(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct StructDef {
    pub name: String,
    pub fields: Vec<(String, Type)>,
}

#[derive(Clone, Debug)]
pub(crate) struct EnumVariant {
    pub name: String,
    pub fields: Vec<Type>,
}

#[derive(Clone, Debug)]
pub(crate) struct EnumDef {
    pub name: String,
    pub variants: Vec<EnumVariant>,
}

/// Compiler limit on structural type nesting. The parser reports a diagnostic
/// before this is exceeded; the layout engine enforces it independently.
pub(crate) const MAX_TYPE_DEPTH: usize = 64;
/// Upper bound on the byte size of any single runtime type layout.
pub(crate) const MAX_TYPE_SIZE: usize = 1 << 30;
pub(crate) const MIN_POINTER_WIDTH: usize = 4;
pub(crate) const MAX_POINTER_WIDTH: usize = 8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Layout {
    /// Total size of the value in bytes, including padding.
    pub size: usize,
    /// Required alignment in bytes.
    pub align: usize,
    /// Discriminant size in bytes; zero for scalar types.
    pub tag_size: usize,
    /// Byte offset of the payload union inside a sum type; zero for scalars.
    pub payload_offset: usize,
    /// Rounded size of the payload union; zero for scalars.
    pub payload_size: usize,
    /// Alignment of the payload union; zero for scalars.
    pub payload_align: usize,
}

impl Layout {
    const fn scalar(size: usize, align: usize) -> Self {
        Self {
            size,
            align,
            tag_size: 0,
            payload_offset: 0,
            payload_size: 0,
            payload_align: 0,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum LayoutError {
    DepthLimit,
    SizeOverflow,
    TooLarge,
    UnsupportedPointerWidth(usize),
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DepthLimit => write!(f, "type nesting exceeds layout limit"),
            Self::SizeOverflow => write!(f, "type layout size overflows"),
            Self::TooLarge => write!(f, "type layout exceeds the compiler size limit"),
            Self::UnsupportedPointerWidth(w) => {
                write!(f, "unsupported target pointer width {w} bytes")
            }
        }
    }
}

impl Type {
    pub const INT: Self = Self(0);
    pub const BOOL: Self = Self(1);
    pub const TEXT: Self = Self(2);
    pub const BUFFER: Self = Self(3);
    pub const INT_RESULT: Self = Self(4);
    pub const BUFFER_RESULT: Self = Self(5);

    pub fn index(self) -> usize {
        self.0
    }

    /// Whether this type can appear as a declared parameter, return type or
    /// binding type. `Buffer` is only usable as the payload of a `Result` or
    /// `Option`, where ownership is tracked by its enclosing structural type.
    pub fn materializable(self) -> bool {
        self != Self::BUFFER
    }
}

#[derive(Debug)]
pub(crate) struct Types {
    kinds: Vec<TypeKind>,
    ids: HashMap<TypeKind, Type>,
    structs: Vec<StructDef>,
    struct_names: HashMap<String, Type>,
    enums: Vec<EnumDef>,
    enum_names: HashMap<String, Type>,
}

impl Default for Types {
    fn default() -> Self {
        let mut table = Self {
            kinds: Vec::new(),
            ids: HashMap::new(),
            structs: Vec::new(),
            struct_names: HashMap::new(),
            enums: Vec::new(),
            enum_names: HashMap::new(),
        };
        for kind in [
            TypeKind::Int,
            TypeKind::Bool,
            TypeKind::Text,
            TypeKind::Buffer,
            TypeKind::Result(Type::INT, Type::INT),
            TypeKind::Result(Type::BUFFER, Type::INT),
        ] {
            table.intern(kind);
        }
        table
    }
}

impl Types {
    pub fn intern(&mut self, kind: TypeKind) -> Type {
        if let Some(&id) = self.ids.get(&kind) {
            return id;
        }
        let id = Type(self.kinds.len());
        self.kinds.push(kind);
        self.ids.insert(kind, id);
        id
    }

    pub fn declare_struct(&mut self, name: String) -> (usize, Type) {
        let struct_id = self.structs.len();
        self.structs.push(StructDef {
            name: name.clone(),
            fields: Vec::new(),
        });
        let ty = self.intern(TypeKind::Struct(struct_id));
        self.struct_names.insert(name, ty);
        (struct_id, ty)
    }

    pub fn set_struct_fields(&mut self, struct_id: usize, fields: Vec<(String, Type)>) {
        self.structs[struct_id].fields = fields;
    }

    pub fn struct_by_name(&self, name: &str) -> Option<Type> {
        self.struct_names.get(name).copied()
    }

    pub fn named_type(&self, name: &str) -> Option<Type> {
        self.struct_by_name(name)
            .or_else(|| self.enum_names.get(name).copied())
    }

    pub fn declare_enum(&mut self, name: String) -> (usize, Type) {
        let enum_id = self.enums.len();
        self.enums.push(EnumDef {
            name: name.clone(),
            variants: Vec::new(),
        });
        let ty = self.intern(TypeKind::Enum(enum_id));
        self.enum_names.insert(name, ty);
        (enum_id, ty)
    }

    pub fn set_enum_variants(&mut self, enum_id: usize, variants: Vec<EnumVariant>) {
        self.enums[enum_id].variants = variants;
    }

    pub fn enum_by_name(&self, name: &str) -> Option<Type> {
        self.enum_names.get(name).copied()
    }

    pub fn enum_def(&self, enum_id: usize) -> &EnumDef {
        &self.enums[enum_id]
    }

    pub fn struct_def(&self, struct_id: usize) -> &StructDef {
        &self.structs[struct_id]
    }

    pub fn struct_count(&self) -> usize {
        self.structs.len()
    }

    pub fn check_struct_cycles(&self) -> Result<(), String> {
        // 0 = unvisited, 1 = visiting, 2 = done
        let mut state = vec![0u8; self.structs.len()];
        let mut enum_state = vec![0u8; self.enums.len()];
        fn visit_type(
            types: &Types,
            ty: Type,
            state: &mut [u8],
            enum_state: &mut [u8],
        ) -> Result<(), String> {
            match types.kinds[ty.0] {
                TypeKind::Result(v, e) => {
                    visit_type(types, v, state, enum_state)?;
                    visit_type(types, e, state, enum_state)
                }
                TypeKind::Option(v) => visit_type(types, v, state, enum_state),
                TypeKind::Struct(id) => visit_struct(types, id, state, enum_state),
                TypeKind::Enum(id) => visit_enum(types, id, state, enum_state),
                _ => Ok(()),
            }
        }
        fn visit_struct(
            types: &Types,
            id: usize,
            state: &mut [u8],
            enum_state: &mut [u8],
        ) -> Result<(), String> {
            match state[id] {
                1 => {
                    return Err(format!(
                        "recursive struct type `{}` is not supported",
                        types.structs[id].name
                    ));
                }
                2 => return Ok(()),
                _ => {}
            }
            state[id] = 1;
            for &(_, field_ty) in &types.structs[id].fields {
                visit_type(types, field_ty, state, enum_state)?;
            }
            state[id] = 2;
            Ok(())
        }
        fn visit_enum(
            types: &Types,
            id: usize,
            state: &mut [u8],
            enum_state: &mut [u8],
        ) -> Result<(), String> {
            match enum_state[id] {
                1 => {
                    return Err(format!(
                        "recursive enum type `{}` is not supported",
                        types.enums[id].name
                    ));
                }
                2 => return Ok(()),
                _ => {}
            }
            enum_state[id] = 1;
            for variant in &types.enums[id].variants {
                for &field_ty in &variant.fields {
                    visit_type(types, field_ty, state, enum_state)?;
                }
            }
            enum_state[id] = 2;
            Ok(())
        }
        for id in 0..self.structs.len() {
            visit_struct(self, id, &mut state, &mut enum_state)?;
        }
        for id in 0..self.enums.len() {
            visit_enum(self, id, &mut state, &mut enum_state)?;
        }
        Ok(())
    }

    pub fn struct_field_offsets(
        &self,
        struct_id: usize,
        pointer_width: usize,
    ) -> Result<Vec<usize>, LayoutError> {
        if !(MIN_POINTER_WIDTH..=MAX_POINTER_WIDTH).contains(&pointer_width)
            || !pointer_width.is_power_of_two()
        {
            return Err(LayoutError::UnsupportedPointerWidth(pointer_width));
        }
        let mut offset = 0usize;
        let mut offsets = Vec::with_capacity(self.structs[struct_id].fields.len());
        for &(_, field_ty) in &self.structs[struct_id].fields {
            let fl = self.layout_at(field_ty, pointer_width, MAX_TYPE_SIZE, 1)?;
            offset = round_up(offset, fl.align)?;
            offsets.push(offset);
            offset = offset
                .checked_add(fl.size)
                .ok_or(LayoutError::SizeOverflow)?;
        }
        Ok(offsets)
    }

    pub fn len(&self) -> usize {
        self.kinds.len()
    }

    pub fn type_at(&self, index: usize) -> Type {
        Type(index)
    }

    pub fn kind(&self, t: Type) -> TypeKind {
        self.kinds[t.0]
    }

    pub fn label(&self, t: Type) -> String {
        match self.kinds[t.0] {
            TypeKind::Int => "Int".into(),
            TypeKind::Bool => "Bool".into(),
            TypeKind::Text => "Text".into(),
            TypeKind::Buffer => "Buffer".into(),
            TypeKind::Result(value, error) => {
                format!("Result<{}, {}>", self.label(value), self.label(error))
            }
            TypeKind::Option(value) => format!("Option<{}>", self.label(value)),
            TypeKind::Struct(id) => self.structs[id].name.clone(),
            TypeKind::Enum(id) => self.enums[id].name.clone(),
        }
    }

    /// Whether values of this type own heap resources and therefore require
    /// move semantics and recursive destruction.
    pub fn owns_resources(&self, t: Type) -> bool {
        match self.kinds[t.0] {
            TypeKind::Buffer => true,
            TypeKind::Result(value, error) => {
                self.owns_resources(value) || self.owns_resources(error)
            }
            TypeKind::Option(value) => self.owns_resources(value),
            TypeKind::Struct(id) => self.structs[id]
                .fields
                .iter()
                .any(|&(_, fty)| self.owns_resources(fty)),
            TypeKind::Enum(id) => self.enums[id]
                .variants
                .iter()
                .flat_map(|variant| &variant.fields)
                .any(|&fty| self.owns_resources(fty)),
            _ => false,
        }
    }

    /// Copyable values may be duplicated freely and never require destruction.
    pub fn copyable(&self, t: Type) -> bool {
        !self.owns_resources(t)
    }

    pub fn is_option(&self, t: Type) -> bool {
        matches!(self.kinds[t.0], TypeKind::Option(_))
    }

    /// Whether a type is an `Option<Buffer>` or `Result<Buffer, Int>` wrapper
    /// accepted by the buffer builtins.
    pub fn is_buffer_wrapper(&self, t: Type) -> bool {
        match self.kinds[t.0] {
            TypeKind::Result(value, error) => value == Type::BUFFER && error == Type::INT,
            TypeKind::Option(value) => value == Type::BUFFER,
            _ => false,
        }
    }

    /// Compute the target layout of `t` for a pointer width of `pointer_width`
    /// bytes. Sizes use checked arithmetic and reject layouts above the
    /// compiler limit.
    pub fn layout(&self, t: Type, pointer_width: usize) -> Result<Layout, LayoutError> {
        self.layout_with_limit(t, pointer_width, MAX_TYPE_SIZE)
    }

    fn layout_with_limit(
        &self,
        t: Type,
        pointer_width: usize,
        max_size: usize,
    ) -> Result<Layout, LayoutError> {
        if !(MIN_POINTER_WIDTH..=MAX_POINTER_WIDTH).contains(&pointer_width)
            || !pointer_width.is_power_of_two()
        {
            return Err(LayoutError::UnsupportedPointerWidth(pointer_width));
        }
        self.layout_at(t, pointer_width, max_size, 0)
    }

    fn layout_at(
        &self,
        t: Type,
        pointer_width: usize,
        max_size: usize,
        depth: usize,
    ) -> Result<Layout, LayoutError> {
        if depth >= MAX_TYPE_DEPTH {
            return Err(LayoutError::DepthLimit);
        }
        let scalar = |size: usize, align: usize| {
            if size > max_size {
                Err(LayoutError::TooLarge)
            } else {
                Ok(Layout::scalar(size, align))
            }
        };
        match self.kinds[t.0] {
            TypeKind::Int => scalar(8, 8),
            TypeKind::Bool => scalar(4, 4),
            TypeKind::Text => scalar(
                pointer_width
                    .checked_mul(2)
                    .ok_or(LayoutError::SizeOverflow)?,
                pointer_width,
            ),
            TypeKind::Buffer => scalar(
                pointer_width
                    .checked_mul(3)
                    .ok_or(LayoutError::SizeOverflow)?,
                pointer_width,
            ),
            TypeKind::Result(value, error) => {
                let value = self.layout_at(value, pointer_width, max_size, depth + 1)?;
                let error = self.layout_at(error, pointer_width, max_size, depth + 1)?;
                self.sum_layout(&[value, error], max_size)
            }
            TypeKind::Option(value) => {
                let value = self.layout_at(value, pointer_width, max_size, depth + 1)?;
                self.sum_layout(&[value], max_size)
            }
            TypeKind::Struct(id) => {
                let mut offset = 0usize;
                let mut align = 1usize;
                for &(_, field_ty) in &self.structs[id].fields {
                    let fl = self.layout_at(field_ty, pointer_width, max_size, depth + 1)?;
                    offset = round_up(offset, fl.align)?;
                    offset = offset
                        .checked_add(fl.size)
                        .ok_or(LayoutError::SizeOverflow)?;
                    align = align.max(fl.align);
                }
                let size = round_up(offset, align)?;
                if size > max_size {
                    return Err(LayoutError::TooLarge);
                }
                Ok(Layout::scalar(size, align))
            }
            TypeKind::Enum(id) => {
                let mut variants = Vec::with_capacity(self.enums[id].variants.len());
                for variant in &self.enums[id].variants {
                    let mut offset = 0usize;
                    let mut align = 1usize;
                    for &field_ty in &variant.fields {
                        let field = self.layout_at(field_ty, pointer_width, max_size, depth + 1)?;
                        offset = round_up(offset, field.align)?;
                        offset = offset
                            .checked_add(field.size)
                            .ok_or(LayoutError::SizeOverflow)?;
                        align = align.max(field.align);
                    }
                    variants.push(Layout::scalar(round_up(offset.max(1), align)?, align));
                }
                self.sum_layout(&variants, max_size)
            }
        }
    }

    fn sum_layout(&self, variants: &[Layout], max_size: usize) -> Result<Layout, LayoutError> {
        let payload_align = variants.iter().map(|l| l.align).max().unwrap_or(1);
        let payload_max = variants.iter().map(|l| l.size).max().unwrap_or(0);
        let payload_size = round_up(payload_max, payload_align)?;
        let payload_offset = round_up(1, payload_align)?;
        let size = round_up(
            payload_offset
                .checked_add(payload_size)
                .ok_or(LayoutError::SizeOverflow)?,
            payload_align,
        )?;
        if size > max_size {
            return Err(LayoutError::TooLarge);
        }
        Ok(Layout {
            size,
            align: payload_align,
            tag_size: 1,
            payload_offset,
            payload_size,
            payload_align,
        })
    }

    /// Validate a declaring occurrence of a structural type for both the
    /// native (64-bit pointer) and WebAssembly (32-bit pointer) layouts.
    pub fn validate_layout(&self, t: Type) -> Result<(), LayoutError> {
        self.layout(t, 8)?;
        self.layout(t, 4)?;
        Ok(())
    }
}

fn round_up(value: usize, align: usize) -> Result<usize, LayoutError> {
    let align = align.max(1);
    let remainder = value % align;
    if remainder == 0 {
        Ok(value)
    } else {
        value
            .checked_add(align - remainder)
            .ok_or(LayoutError::SizeOverflow)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interns_nested_types_and_inherits_ownership() {
        let mut types = Types::default();
        assert_eq!(
            types.intern(TypeKind::Result(Type::INT, Type::INT)),
            Type::INT_RESULT
        );
        assert_eq!(
            types.intern(TypeKind::Result(Type::BUFFER, Type::INT)),
            Type::BUFFER_RESULT
        );
        let x = types.intern(TypeKind::Option(Type::BUFFER_RESULT));
        assert_eq!(types.intern(TypeKind::Option(Type::BUFFER_RESULT)), x);
        let nested = types.intern(TypeKind::Result(x, Type::TEXT));
        assert_eq!(
            types.label(nested),
            "Result<Option<Result<Buffer, Int>>, Text>"
        );
        assert!(types.owns_resources(nested));
        assert!(!types.owns_resources(Type::INT_RESULT));
        assert!(types.copyable(Type::INT_RESULT));
        assert!(types.is_buffer_wrapper(Type::BUFFER_RESULT));
    }

    #[test]
    fn computes_target_layouts_for_native_and_wasm32() {
        let mut types = Types::default();
        let option_int = types.intern(TypeKind::Option(Type::INT));
        let result_text_int = types.intern(TypeKind::Result(Type::TEXT, Type::INT));
        let option_buffer = types.intern(TypeKind::Option(Type::BUFFER));
        let result_buffer_text = types.intern(TypeKind::Result(Type::BUFFER, Type::TEXT));

        assert_eq!(types.layout(Type::INT, 8).unwrap(), Layout::scalar(8, 8));
        assert_eq!(types.layout(Type::TEXT, 8).unwrap(), Layout::scalar(16, 8));
        assert_eq!(
            types.layout(Type::BUFFER, 4).unwrap(),
            Layout::scalar(12, 4)
        );

        let native = types.layout(Type::INT_RESULT, 8).unwrap();
        assert_eq!((native.size, native.align), (16, 8));
        assert_eq!((native.tag_size, native.payload_offset), (1, 8));
        assert_eq!((native.payload_size, native.payload_align), (8, 8));

        let wasm = types.layout(Type::INT_RESULT, 4).unwrap();
        assert_eq!((wasm.size, wasm.align), (16, 8));

        let option_int = types.layout(option_int, 8).unwrap();
        assert_eq!((option_int.size, option_int.align), (16, 8));

        let result_text = types.layout(result_text_int, 8).unwrap();
        assert_eq!((result_text.size, result_text.align), (24, 8));
        let result_text_wasm = types.layout(result_text_int, 4).unwrap();
        assert_eq!((result_text_wasm.size, result_text_wasm.align), (16, 8));

        let option_buffer_native = types.layout(option_buffer, 8).unwrap();
        assert_eq!(
            (option_buffer_native.size, option_buffer_native.align),
            (32, 8)
        );
        let option_buffer_wasm = types.layout(option_buffer, 4).unwrap();
        assert_eq!((option_buffer_wasm.size, option_buffer_wasm.align), (16, 4));

        let nested = types.layout(result_buffer_text, 8).unwrap();
        assert_eq!((nested.size, nested.align), (32, 8));
        let nested_wasm = types.layout(result_buffer_text, 4).unwrap();
        assert_eq!((nested_wasm.size, nested_wasm.align), (16, 4));
    }

    #[test]
    fn rejects_invalid_layouts_deterministically() {
        let mut types = Types::default();
        assert_eq!(
            types.layout(Type::INT_RESULT, 3),
            Err(LayoutError::UnsupportedPointerWidth(3))
        );
        assert_eq!(
            types.layout_with_limit(Type::INT_RESULT, 8, 8),
            Err(LayoutError::TooLarge)
        );
        let mut deep = Type::INT;
        for _ in 0..MAX_TYPE_DEPTH {
            deep = types.intern(TypeKind::Option(deep));
        }
        assert_eq!(types.layout(deep, 8), Err(LayoutError::DepthLimit));
        assert!(types.validate_layout(Type::BUFFER_RESULT).is_ok());
    }

    #[test]
    fn computes_struct_layouts_ownership_and_cycles() {
        let mut types = Types::default();
        let (point_id, point_ty) = types.declare_struct("Point".into());
        types.set_struct_fields(
            point_id,
            vec![
                ("flag".into(), Type::BOOL),
                ("x".into(), Type::INT),
                ("label".into(), Type::TEXT),
            ],
        );
        assert!(types.check_struct_cycles().is_ok());
        assert!(!types.owns_resources(point_ty));
        let native = types.layout(point_ty, 8).unwrap();
        assert_eq!((native.size, native.align), (32, 8));
        assert_eq!(
            types.struct_field_offsets(point_id, 8).unwrap(),
            vec![0, 8, 16]
        );
        let wasm = types.layout(point_ty, 4).unwrap();
        assert_eq!((wasm.size, wasm.align), (24, 8));
        assert_eq!(
            types.struct_field_offsets(point_id, 4).unwrap(),
            vec![0, 8, 16]
        );

        let (holder_id, holder_ty) = types.declare_struct("Holder".into());
        types.set_struct_fields(holder_id, vec![("buf".into(), Type::BUFFER_RESULT)]);
        assert!(types.owns_resources(holder_ty));

        let (node_id, node_ty) = types.declare_struct("Node".into());
        let opt_node = types.intern(TypeKind::Option(node_ty));
        types.set_struct_fields(node_id, vec![("next".into(), opt_node)]);
        assert!(
            types
                .check_struct_cycles()
                .unwrap_err()
                .contains("recursive struct")
        );
    }
}
