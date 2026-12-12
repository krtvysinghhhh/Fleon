//! Canonical, program-local identities for structural types.
use std::collections::HashMap;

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
}

impl Type {
    pub const INT: Self = Self(0);
    pub const BOOL: Self = Self(1);
    pub const TEXT: Self = Self(2);
    pub const BUFFER: Self = Self(3);
    pub const INT_RESULT: Self = Self(4);
    pub const BUFFER_RESULT: Self = Self(5);

    pub fn materializable(self) -> bool {
        matches!(
            self,
            Self::INT | Self::BOOL | Self::TEXT | Self::INT_RESULT | Self::BUFFER_RESULT
        )
    }
}

#[derive(Debug)]
pub(crate) struct Types {
    kinds: Vec<TypeKind>,
    ids: HashMap<TypeKind, Type>,
}

impl Default for Types {
    fn default() -> Self {
        let mut table = Self {
            kinds: Vec::new(),
            ids: HashMap::new(),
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
        }
    }

    pub fn owns_resources(&self, t: Type) -> bool {
        match self.kinds[t.0] {
            TypeKind::Buffer => true,
            TypeKind::Result(value, error) => {
                self.owns_resources(value) || self.owns_resources(error)
            }
            TypeKind::Option(value) => self.owns_resources(value),
            _ => false,
        }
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
    }
}
