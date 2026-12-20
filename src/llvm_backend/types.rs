use crate::ast::Passing;
use crate::types::{ModeId, Type};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArrayElement {
    I1,
    I32,
    I64,
    Double,
    Ptr,
    Struct(ModeId),
    PowerSet,
    Ref,
    Moreta(crate::types::MoretaId),
    Bits,
}

impl ArrayElement {
    pub(super) fn text(self) -> String {
        match self {
            Self::I1 => "i1".to_owned(),
            Self::I32 => "i32".to_owned(),
            Self::I64 => "i64".to_owned(),
            Self::Double => "double".to_owned(),
            Self::Ptr => "ptr".to_owned(),
            Self::Struct(id) => format!("%struct.{}", id.0),
            Self::PowerSet => "%ZPowerSet".to_owned(),
            Self::Ref => "ptr".to_owned(),
            Self::Moreta(id) => format!("%moreta.{}", id.0),
            Self::Bits => "ptr".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum BoundKind {
    String,
    Text,
    Bits,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct BoundInfo {
    pub(super) kind: BoundKind,
    pub(super) length: usize,
    pub(super) varying: bool,
    pub(super) wide: bool,
}

pub(super) fn is_owned_string(ty: LlvmType) -> bool {
    matches!(ty, LlvmType::Ptr | LlvmType::Bits)
}

pub(super) fn bound_info(ty: &Type) -> Option<BoundInfo> {
    match ty {
        Type::BoundedString { length, varying } => Some(BoundInfo {
            kind: BoundKind::String,
            length: *length,
            varying: *varying,
            wide: false,
        }),
        Type::WBoundedString { length, varying } => Some(BoundInfo {
            kind: BoundKind::String,
            length: *length,
            varying: *varying,
            wide: true,
        }),
        Type::BoundedBits { length, varying } => Some(BoundInfo {
            kind: BoundKind::Bits,
            length: *length,
            varying: *varying,
            wide: false,
        }),
        Type::Text { length, wide, .. } => Some(BoundInfo {
            kind: BoundKind::Text,
            length: *length,
            varying: true,
            wide: *wide,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LlvmType {
    I1,
    I32,
    I64,
    Double,
    Ptr,
    Ref,
    Range {
        low: i128,
        high: i128,
    },
    Struct(ModeId),
    Array(ArrayElement, usize),
    Slice(ArrayElement),
    Text {
        length: usize,
        indexed: bool,
        low: i128,
        high: i128,
    },
    PowerSet,
    Buffer,
    Association,
    Access {
        indexed: bool,
        low: i128,
        high: i128,
        record: crate::types::AccessRecord,
    },
    Moreta(crate::types::MoretaId),
    Bits,
    Event,
}

impl ArrayElement {
    pub(super) fn llvm_type(self) -> LlvmType {
        match self {
            Self::I1 => LlvmType::I1,
            Self::I32 => LlvmType::I32,
            Self::I64 => LlvmType::I64,
            Self::Double => LlvmType::Double,
            Self::Ptr => LlvmType::Ptr,
            Self::Struct(id) => LlvmType::Struct(id),
            Self::PowerSet => LlvmType::PowerSet,
            Self::Ref => LlvmType::Ref,
            Self::Moreta(id) => LlvmType::Moreta(id),
            Self::Bits => LlvmType::Bits,
        }
    }
}

impl LlvmType {
    pub(super) fn text(self) -> String {
        match self {
            Self::I1 => "i1".to_owned(),
            Self::I32 => "i32".to_owned(),
            Self::I64 => "i64".to_owned(),
            Self::Double => "double".to_owned(),
            Self::Ptr | Self::Ref => "ptr".to_owned(),
            Self::Range { .. } => "i64".to_owned(),
            Self::Struct(id) => format!("%struct.{}", id.0),
            Self::Array(element, len) => format!("[{} x {}]", len, element.text()),
            Self::Slice(_) => "%slice".to_owned(),
            Self::Text { .. } => "%ZText".to_owned(),
            Self::PowerSet => "%ZPowerSet".to_owned(),
            Self::Buffer => "%ZBuffer".to_owned(),
            Self::Association => "%ZAssociation".to_owned(),
            Self::Access { .. } => "%ZAccess".to_owned(),
            Self::Moreta(id) => format!("%moreta.{}", id.0),
            Self::Bits => "ptr".to_owned(),
            Self::Event => "%ZEvent".to_owned(),
        }
    }

    pub(super) fn is_array(self) -> bool {
        matches!(self, Self::Array(_, _))
    }

    pub(super) fn array_parts(self) -> Option<(ArrayElement, usize)> {
        match self {
            Self::Array(element, len) => Some((element, len)),
            _ => None,
        }
    }

    pub(super) fn array_element(self) -> Option<ArrayElement> {
        match self {
            Self::Array(element, _) | Self::Slice(element) => Some(element),
            _ => None,
        }
    }

    pub(super) fn is_slice(self) -> bool {
        matches!(self, Self::Slice(_))
    }
}

#[derive(Debug, Clone)]
pub(super) struct Value {
    pub(super) repr: String,
    pub(super) ty: LlvmType,
}

#[derive(Debug, Clone)]
pub(super) struct Local {
    pub(super) symbol: String,
    pub(super) ty: LlvmType,
    pub(super) bound: Option<BoundInfo>,
}

impl Local {
    pub(super) fn new(symbol: impl Into<String>, ty: LlvmType) -> Self {
        Self {
            symbol: symbol.into(),
            ty,
            bound: None,
        }
    }

    pub(super) fn bounded(
        symbol: impl Into<String>,
        ty: LlvmType,
        bound: Option<BoundInfo>,
    ) -> Self {
        Self {
            symbol: symbol.into(),
            ty,
            bound,
        }
    }

    pub(super) fn from_global(global: &Global) -> Self {
        Self::bounded(global.symbol.clone(), global.ty, global.bound)
    }
}

#[derive(Debug, Clone)]
pub(super) struct Global {
    pub(super) symbol: String,
    pub(super) ty: LlvmType,
    pub(super) bound: Option<BoundInfo>,
}

impl Global {
    pub(super) fn new(symbol: impl Into<String>, ty: LlvmType, bound: Option<BoundInfo>) -> Self {
        Self {
            symbol: symbol.into(),
            ty,
            bound,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct ProcSig {
    pub(super) symbol: String,
    pub(super) params: Vec<LlvmType>,
    pub(super) result: Option<LlvmType>,
}

#[derive(Clone)]
pub(super) struct TaskCallSig {
    pub(super) symbol: String,
    pub(super) env_type: String,
    pub(super) params: Vec<LlvmType>,
}

pub(super) type MethodLock = (String, String, Vec<(String, usize)>);

#[derive(Clone)]
pub(super) struct ProcessSig {
    pub(super) symbol: String,
    pub(super) env_type: String,
    pub(super) params: Vec<LlvmType>,
    pub(super) passing: Vec<Passing>,
}
