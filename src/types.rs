use crate::ast::{ArrayBounds, ModeRef, Passing};
use crate::manifest::WidthProfile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IntKind {
    Short,
    Int,
    Long,
}

impl IntKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Short => "SHORT_INT",
            Self::Int => "INT",
            Self::Long => "LONG_INT",
        }
    }

    pub fn width(self, profile: WidthProfile) -> u16 {
        match self {
            Self::Short => profile.short,
            Self::Int => profile.int,
            Self::Long => profile.long,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModeId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SetId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MoretaId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scalar {
    Int(IntKind),
    Float,
    Bool,
    Char,
    String,
    BoundedString { length: usize, varying: bool },
    WChar,
    WString,
    WBoundedString { length: usize, varying: bool },
    Bits,
    BoundedBits { length: usize, varying: bool },
}

/// A referent that can be used as an array element. Array/multi-array targets are
/// excluded to keep `ArrayElement` non-recursive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(clippy::large_enum_variant)]
pub enum ArrayRefTarget {
    Scalar(Scalar),
    Struct(ModeId),
    Set(SetId),
    Moreta(MoretaId),
    Association,
    Access(AccessType),
    PowerSet(PowerSetType),
    Text { length: usize, wide: bool },
}

impl ArrayRefTarget {
    pub fn from_target(target: RefTarget) -> Option<Self> {
        Some(match target {
            RefTarget::Int(kind) => Self::Scalar(Scalar::Int(kind)),
            RefTarget::Float => Self::Scalar(Scalar::Float),
            RefTarget::Bool => Self::Scalar(Scalar::Bool),
            RefTarget::Char => Self::Scalar(Scalar::Char),
            RefTarget::String => Self::Scalar(Scalar::String),
            RefTarget::BoundedString { length, varying } => {
                Self::Scalar(Scalar::BoundedString { length, varying })
            }
            RefTarget::WChar => Self::Scalar(Scalar::WChar),
            RefTarget::WString => Self::Scalar(Scalar::WString),
            RefTarget::WBoundedString { length, varying } => {
                Self::Scalar(Scalar::WBoundedString { length, varying })
            }
            RefTarget::Bits => Self::Scalar(Scalar::Bits),
            RefTarget::BoundedBits { length, varying } => {
                Self::Scalar(Scalar::BoundedBits { length, varying })
            }
            RefTarget::Text { length, wide } => Self::Text { length, wide },
            RefTarget::Struct(id) => Self::Struct(id),
            RefTarget::Set(id) => Self::Set(id),
            RefTarget::Moreta(id) => Self::Moreta(id),
            RefTarget::Association => Self::Association,
            RefTarget::Access(access) => Self::Access(access),
            RefTarget::PowerSet(set) => Self::PowerSet(set),
            RefTarget::Array(_) | RefTarget::MultiArray(_) | RefTarget::DynamicArray { .. } => {
                return None
            }
        })
    }

    pub fn to_target(self) -> RefTarget {
        match self {
            Self::Scalar(scalar) => match scalar {
                Scalar::Int(kind) => RefTarget::Int(kind),
                Scalar::Float => RefTarget::Float,
                Scalar::Bool => RefTarget::Bool,
                Scalar::Char => RefTarget::Char,
                Scalar::String => RefTarget::String,
                Scalar::BoundedString { length, varying } => {
                    RefTarget::BoundedString { length, varying }
                }
                Scalar::WChar => RefTarget::WChar,
                Scalar::WString => RefTarget::WString,
                Scalar::WBoundedString { length, varying } => {
                    RefTarget::WBoundedString { length, varying }
                }
                Scalar::Bits => RefTarget::Bits,
                Scalar::BoundedBits { length, varying } => {
                    RefTarget::BoundedBits { length, varying }
                }
            },
            Self::Struct(id) => RefTarget::Struct(id),
            Self::Set(id) => RefTarget::Set(id),
            Self::Moreta(id) => RefTarget::Moreta(id),
            Self::Association => RefTarget::Association,
            Self::Access(access) => RefTarget::Access(access),
            Self::PowerSet(set) => RefTarget::PowerSet(set),
            Self::Text { length, wide } => RefTarget::Text { length, wide },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArrayElement {
    Scalar(Scalar),
    Struct(ModeId),
    Set(SetId),
    PowerSet(PowerSetType),
    Moreta(MoretaId),
    Association,
    Access(AccessType),
    Ref(ArrayRefTarget),
    Row(ArrayRefTarget),
    Ptr,
}

impl ArrayElement {
    pub fn from_type(ty: Type) -> Option<Self> {
        match ty {
            Type::Int(kind) => Some(Self::Scalar(Scalar::Int(kind))),
            Type::Range { .. } => Some(Self::Scalar(Scalar::Int(IntKind::Long))),
            Type::Float => Some(Self::Scalar(Scalar::Float)),
            Type::Bool => Some(Self::Scalar(Scalar::Bool)),
            Type::Char => Some(Self::Scalar(Scalar::Char)),
            Type::String => Some(Self::Scalar(Scalar::String)),
            Type::BoundedString { length, varying } => {
                Some(Self::Scalar(Scalar::BoundedString { length, varying }))
            }
            Type::WChar => Some(Self::Scalar(Scalar::WChar)),
            Type::WString => Some(Self::Scalar(Scalar::WString)),
            Type::WBoundedString { length, varying } => {
                Some(Self::Scalar(Scalar::WBoundedString { length, varying }))
            }
            Type::Bits => Some(Self::Scalar(Scalar::Bits)),
            Type::BoundedBits { length, varying } => {
                Some(Self::Scalar(Scalar::BoundedBits { length, varying }))
            }
            Type::Struct(id) => Some(Self::Struct(id)),
            Type::Set(id) => Some(Self::Set(id)),
            Type::PowerSet(set) => Some(Self::PowerSet(set)),
            Type::Moreta(id) => Some(Self::Moreta(id)),
            Type::Association => Some(Self::Association),
            Type::Access(access) => Some(Self::Access(access)),
            Type::Ref(target) => ArrayRefTarget::from_target(target).map(Self::Ref),
            Type::Row(target) => ArrayRefTarget::from_target(target).map(Self::Row),
            Type::Ptr => Some(Self::Ptr),
            Type::IntLiteral
            | Type::Array(_)
            | Type::MultiArray(_)
            | Type::DynamicArray { .. }
            | Type::ArrayTuple
            | Type::Text { .. }
            | Type::Event { .. }
            | Type::Buffer { .. }
            | Type::Duration
            | Type::Instance
            | Type::Time
            | Type::Null => None,
        }
    }

    pub fn ty(self) -> Type {
        match self {
            Self::Scalar(scalar) => Type::from_scalar(scalar),
            Self::Struct(id) => Type::Struct(id),
            Self::Set(id) => Type::Set(id),
            Self::PowerSet(set) => Type::PowerSet(set),
            Self::Moreta(id) => Type::Moreta(id),
            Self::Association => Type::Association,
            Self::Access(access) => Type::Access(access),
            Self::Ref(target) => Type::Ref(target.to_target()),
            Self::Row(target) => Type::Row(target.to_target()),
            Self::Ptr => Type::Ptr,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArrayType {
    pub low: i128,
    pub high: i128,
    pub element: ArrayElement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PowerSetMember {
    Int(IntKind),
    Bool,
    Char,
    WChar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PowerSetType {
    pub member: PowerSetMember,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessRecordRefTarget {
    Scalar(Scalar),
    Struct(ModeId),
    Set(SetId),
    PowerSet(PowerSetType),
    Moreta(MoretaId),
}

impl AccessRecordRefTarget {
    pub fn from_ref_target(target: RefTarget) -> Option<Self> {
        Some(match target {
            RefTarget::Int(kind) => Self::Scalar(Scalar::Int(kind)),
            RefTarget::Float => Self::Scalar(Scalar::Float),
            RefTarget::Bool => Self::Scalar(Scalar::Bool),
            RefTarget::Char => Self::Scalar(Scalar::Char),
            RefTarget::String => Self::Scalar(Scalar::String),
            RefTarget::BoundedString { length, varying } => {
                Self::Scalar(Scalar::BoundedString { length, varying })
            }
            RefTarget::WChar => Self::Scalar(Scalar::WChar),
            RefTarget::WString => Self::Scalar(Scalar::WString),
            RefTarget::WBoundedString { length, varying } => {
                Self::Scalar(Scalar::WBoundedString { length, varying })
            }
            RefTarget::Bits => Self::Scalar(Scalar::Bits),
            RefTarget::BoundedBits { length, varying } => {
                Self::Scalar(Scalar::BoundedBits { length, varying })
            }
            RefTarget::Struct(id) => Self::Struct(id),
            RefTarget::Set(id) => Self::Set(id),
            RefTarget::PowerSet(set) => Self::PowerSet(set),
            RefTarget::Moreta(id) => Self::Moreta(id),
            RefTarget::Text { .. }
            | RefTarget::Array(_)
            | RefTarget::MultiArray(_)
            | RefTarget::DynamicArray { .. }
            | RefTarget::Association
            | RefTarget::Access(_) => return None,
        })
    }

    pub fn to_ref_target(self) -> RefTarget {
        match self {
            Self::Scalar(scalar) => match scalar {
                Scalar::Int(kind) => RefTarget::Int(kind),
                Scalar::Float => RefTarget::Float,
                Scalar::Bool => RefTarget::Bool,
                Scalar::Char => RefTarget::Char,
                Scalar::String => RefTarget::String,
                Scalar::BoundedString { length, varying } => {
                    RefTarget::BoundedString { length, varying }
                }
                Scalar::WChar => RefTarget::WChar,
                Scalar::WString => RefTarget::WString,
                Scalar::WBoundedString { length, varying } => {
                    RefTarget::WBoundedString { length, varying }
                }
                Scalar::Bits => RefTarget::Bits,
                Scalar::BoundedBits { length, varying } => {
                    RefTarget::BoundedBits { length, varying }
                }
            },
            Self::Struct(id) => RefTarget::Struct(id),
            Self::Set(id) => RefTarget::Set(id),
            Self::PowerSet(set) => RefTarget::PowerSet(set),
            Self::Moreta(id) => RefTarget::Moreta(id),
        }
    }

    pub fn to_type(self) -> Type {
        self.to_ref_target().ty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessRecordElement {
    Scalar(Scalar),
    Range { low: i128, high: i128 },
    Struct(ModeId),
    Set(SetId),
    PowerSet(PowerSetType),
    Moreta(MoretaId),
    Ref(AccessRecordRefTarget),
    Row(AccessRecordRefTarget),
    Ptr,
}

impl AccessRecordElement {
    pub fn from_type(ty: Type) -> Option<Self> {
        Some(match ty {
            Type::Int(kind) => Self::Scalar(Scalar::Int(kind)),
            Type::IntLiteral => Self::Scalar(Scalar::Int(IntKind::Long)),
            Type::Range { low, high } => Self::Range { low, high },
            Type::Float => Self::Scalar(Scalar::Float),
            Type::Bool => Self::Scalar(Scalar::Bool),
            Type::Char => Self::Scalar(Scalar::Char),
            Type::WChar => Self::Scalar(Scalar::WChar),
            Type::String => Self::Scalar(Scalar::String),
            Type::BoundedString { length, varying } => {
                Self::Scalar(Scalar::BoundedString { length, varying })
            }
            Type::WString => Self::Scalar(Scalar::WString),
            Type::WBoundedString { length, varying } => {
                Self::Scalar(Scalar::WBoundedString { length, varying })
            }
            Type::Bits => Self::Scalar(Scalar::Bits),
            Type::BoundedBits { length, varying } => {
                Self::Scalar(Scalar::BoundedBits { length, varying })
            }
            Type::Struct(id) => Self::Struct(id),
            Type::Set(id) => Self::Set(id),
            Type::PowerSet(set) => Self::PowerSet(set),
            Type::Moreta(id) => Self::Moreta(id),
            Type::Ref(target) => Self::Ref(AccessRecordRefTarget::from_ref_target(target)?),
            Type::Row(target) => Self::Row(AccessRecordRefTarget::from_ref_target(target)?),
            Type::Ptr => Self::Ptr,
            _ => return None,
        })
    }

    pub fn to_type(self) -> Type {
        match self {
            Self::Scalar(scalar) => Type::from_scalar(scalar),
            Self::Range { low, high } => Type::Range { low, high },
            Self::Struct(id) => Type::Struct(id),
            Self::Set(id) => Type::Set(id),
            Self::PowerSet(set) => Type::PowerSet(set),
            Self::Moreta(id) => Type::Moreta(id),
            Self::Ref(target) => Type::Ref(target.to_ref_target()),
            Self::Row(target) => Type::Row(target.to_ref_target()),
            Self::Ptr => Type::Ptr,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessRecord {
    Scalar(Scalar),
    Range {
        low: i128,
        high: i128,
    },
    Struct(ModeId),
    Set(SetId),
    PowerSet(PowerSetType),
    Moreta(MoretaId),
    Ref(AccessRecordRefTarget),
    Row(AccessRecordRefTarget),
    Ptr,
    Array {
        low: i128,
        high: i128,
        element: AccessRecordElement,
    },
    MultiArray {
        dims: [ArrayDimension; MAX_ARRAY_RANK],
        rank: usize,
        element: AccessRecordElement,
    },
}

impl AccessRecord {
    pub fn from_type(ty: Type) -> Option<Self> {
        Some(match ty {
            Type::Int(kind) => Self::Scalar(Scalar::Int(kind)),
            Type::IntLiteral => Self::Scalar(Scalar::Int(IntKind::Long)),
            Type::Range { low, high } => Self::Range { low, high },
            Type::Float => Self::Scalar(Scalar::Float),
            Type::Bool => Self::Scalar(Scalar::Bool),
            Type::Char => Self::Scalar(Scalar::Char),
            Type::WChar => Self::Scalar(Scalar::WChar),
            Type::String => Self::Scalar(Scalar::String),
            Type::BoundedString { length, varying } => {
                Self::Scalar(Scalar::BoundedString { length, varying })
            }
            Type::WString => Self::Scalar(Scalar::WString),
            Type::WBoundedString { length, varying } => {
                Self::Scalar(Scalar::WBoundedString { length, varying })
            }
            Type::Bits => Self::Scalar(Scalar::Bits),
            Type::BoundedBits { length, varying } => {
                Self::Scalar(Scalar::BoundedBits { length, varying })
            }
            Type::Struct(id) => Self::Struct(id),
            Type::Set(id) => Self::Set(id),
            Type::PowerSet(set) => Self::PowerSet(set),
            Type::Moreta(id) => Self::Moreta(id),
            Type::Ref(target) => Self::Ref(AccessRecordRefTarget::from_ref_target(target)?),
            Type::Row(target) => Self::Row(AccessRecordRefTarget::from_ref_target(target)?),
            Type::Ptr => Self::Ptr,
            Type::Array(array) => Self::Array {
                low: array.low,
                high: array.high,
                element: AccessRecordElement::from_type(array.element.ty())?,
            },
            Type::MultiArray(array) => {
                let mut dims = [ArrayDimension { low: 0, high: 0 }; MAX_ARRAY_RANK];
                dims[..array.rank()].copy_from_slice(array.dimensions());
                Self::MultiArray {
                    dims,
                    rank: array.rank(),
                    element: AccessRecordElement::from_type(array.element.ty())?,
                }
            }
            _ => return None,
        })
    }

    pub fn to_type(self) -> Type {
        match self {
            Self::Scalar(scalar) => Type::from_scalar(scalar),
            Self::Range { low, high } => Type::Range { low, high },
            Self::Struct(id) => Type::Struct(id),
            Self::Set(id) => Type::Set(id),
            Self::PowerSet(set) => Type::PowerSet(set),
            Self::Moreta(id) => Type::Moreta(id),
            Self::Ref(target) => Type::Ref(target.to_ref_target()),
            Self::Row(target) => Type::Row(target.to_ref_target()),
            Self::Ptr => Type::Ptr,
            Self::Array { low, high, element } => Type::Array(ArrayType {
                low,
                high,
                element: ArrayElement::from_type(element.to_type())
                    .expect("valid access record array element"),
            }),
            Self::MultiArray {
                dims,
                rank,
                element,
            } => Type::MultiArray(
                MultiArrayType::new(
                    &dims[..rank],
                    ArrayElement::from_type(element.to_type())
                        .expect("valid access record array element"),
                )
                .expect("valid access record dimensions"),
            ),
        }
    }

    pub fn is_line_string(self) -> bool {
        matches!(
            self,
            Self::Scalar(
                Scalar::String
                    | Scalar::BoundedString { .. }
                    | Scalar::WString
                    | Scalar::WBoundedString { .. }
            )
        )
    }

    pub fn is_varying_string(self) -> bool {
        matches!(
            self,
            Self::Scalar(
                Scalar::String
                    | Scalar::BoundedString { varying: true, .. }
                    | Scalar::WString
                    | Scalar::WBoundedString { varying: true, .. }
                    | Scalar::Bits
                    | Scalar::BoundedBits { varying: true, .. }
            )
        )
    }

    pub fn wide(self) -> bool {
        matches!(
            self,
            Self::Scalar(Scalar::WString | Scalar::WBoundedString { .. })
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AccessType {
    pub indexed: bool,
    pub index: Option<ArrayDimension>,
    pub wide: bool,
    pub dynamic: bool,
    pub record: AccessRecord,
}

pub const MAX_ARRAY_RANK: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArrayDimension {
    pub low: i128,
    pub high: i128,
}

impl ArrayDimension {
    pub fn length(self) -> i128 {
        self.high - self.low + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MultiArrayType {
    dims: [ArrayDimension; MAX_ARRAY_RANK],
    rank: usize,
    pub element: ArrayElement,
}

impl MultiArrayType {
    pub fn new(dims: &[ArrayDimension], element: ArrayElement) -> Option<Self> {
        if dims.is_empty() || dims.len() > MAX_ARRAY_RANK {
            return None;
        }
        let mut slots = [ArrayDimension { low: 0, high: 0 }; MAX_ARRAY_RANK];
        slots[..dims.len()].copy_from_slice(dims);
        Some(Self {
            dims: slots,
            rank: dims.len(),
            element,
        })
    }

    pub fn dimensions(&self) -> &[ArrayDimension] {
        &self.dims[..self.rank]
    }

    pub fn rank(&self) -> usize {
        self.rank
    }

    pub fn total_len(&self) -> i128 {
        self.dimensions().iter().map(|dim| dim.length()).product()
    }
}

/// The referent of a bound reference or row mode. Kept separate from `Type` so
/// `Type` remains `Copy` and can stay embedded in arrays and table entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefTarget {
    Int(IntKind),
    Float,
    Bool,
    Char,
    String,
    BoundedString { length: usize, varying: bool },
    WChar,
    WString,
    WBoundedString { length: usize, varying: bool },
    Bits,
    BoundedBits { length: usize, varying: bool },
    Text { length: usize, wide: bool },
    Struct(ModeId),
    Set(SetId),
    Moreta(MoretaId),
    Array(ArrayType),
    MultiArray(MultiArrayType),
    DynamicArray { low: i128, element: ArrayElement },
    Association,
    Access(AccessType),
    PowerSet(PowerSetType),
}

impl RefTarget {
    pub fn from_type(ty: Type) -> Option<Self> {
        Some(match ty {
            Type::Int(kind) => Self::Int(kind),
            Type::Float => Self::Float,
            Type::Bool => Self::Bool,
            Type::Char => Self::Char,
            Type::String => Self::String,
            Type::BoundedString { length, varying } => Self::BoundedString { length, varying },
            Type::WChar => Self::WChar,
            Type::WString => Self::WString,
            Type::WBoundedString { length, varying } => Self::WBoundedString { length, varying },
            Type::Bits => Self::Bits,
            Type::BoundedBits { length, varying } => Self::BoundedBits { length, varying },
            Type::Text { length, wide, .. } => Self::Text { length, wide },
            Type::Struct(id) => Self::Struct(id),
            Type::Set(id) => Self::Set(id),
            Type::Moreta(id) => Self::Moreta(id),
            Type::Array(array) => Self::Array(array),
            Type::MultiArray(array) => Self::MultiArray(array),
            Type::DynamicArray { low, element } => Self::DynamicArray { low, element },
            Type::Association => Self::Association,
            Type::Access(access) => Self::Access(access),
            Type::PowerSet(set) => Self::PowerSet(set),
            Type::Range { .. }
            | Type::IntLiteral
            | Type::ArrayTuple
            | Type::Event { .. }
            | Type::Buffer { .. }
            | Type::Duration
            | Type::Instance
            | Type::Time
            | Type::Null
            | Type::Ref(_)
            | Type::Ptr
            | Type::Row(_) => {
                return None;
            }
        })
    }

    pub fn ty(self) -> Type {
        match self {
            Self::Int(kind) => Type::Int(kind),
            Self::Float => Type::Float,
            Self::Bool => Type::Bool,
            Self::Char => Type::Char,
            Self::String => Type::String,
            Self::BoundedString { length, varying } => Type::BoundedString { length, varying },
            Self::WChar => Type::WChar,
            Self::WString => Type::WString,
            Self::WBoundedString { length, varying } => Type::WBoundedString { length, varying },
            Self::Bits => Type::Bits,
            Self::BoundedBits { length, varying } => Type::BoundedBits { length, varying },
            Self::Text { length, wide } => Type::Text {
                length,
                wide,
                indexed: false,
                index: None,
            },
            Self::Struct(id) => Type::Struct(id),
            Self::Set(id) => Type::Set(id),
            Self::Moreta(id) => Type::Moreta(id),
            Self::Array(array) => Type::Array(array),
            Self::MultiArray(array) => Type::MultiArray(array),
            Self::DynamicArray { low, element } => Type::DynamicArray { low, element },
            Self::Association => Type::Association,
            Self::Access(access) => Type::Access(access),
            Self::PowerSet(set) => Type::PowerSet(set),
        }
    }

    pub fn describe(self) -> &'static str {
        self.ty().describe()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Int(IntKind),
    /// The `&INT`-derived class of an integer literal.
    IntLiteral,
    /// `RANGE(low:high)`, represented as a checked integer subrange.
    Range {
        low: i128,
        high: i128,
    },
    Float,
    Bool,
    Char,
    String,
    /// `CHARS(n)` fixed or `CHARS(n) VARYING` bounded string mode.
    BoundedString {
        length: usize,
        varying: bool,
    },
    /// A `WCHAR` value, a UCS-2 character.
    WChar,
    WString,
    /// `WCHARS(n)` fixed or `WCHARS(n) VARYING` bounded wide string mode.
    WBoundedString {
        length: usize,
        varying: bool,
    },
    /// An unbounded bit string (`BOOLS`).
    Bits,
    /// `BOOLS(n)` fixed or `BOOLS(n) VARYING` bounded bit string mode.
    BoundedBits {
        length: usize,
        varying: bool,
    },
    /// A `TEXT(n)` or `WTEXT(n)` text location mode.
    Text {
        length: usize,
        wide: bool,
        indexed: bool,
        index: Option<ArrayDimension>,
    },
    /// `EVENT [(length)]`.
    Event {
        length: Option<usize>,
    },
    /// `BUFFER [(length)] element-mode`.
    Buffer {
        length: Option<usize>,
        element: RefTarget,
    },
    /// A duration value, represented in milliseconds.
    Duration,
    /// A process instance value.
    Instance,
    /// An absolute time value, represented as Unix milliseconds.
    Time,
    /// A bound reference mode `REF M`.
    Ref(RefTarget),
    /// The free reference mode `PTR`.
    Ptr,
    /// A row mode `ROW M`.
    Row(RefTarget),
    /// The emptiness literal class.
    Null,
    Struct(ModeId),
    Set(SetId),
    Moreta(MoretaId),
    Array(ArrayType),
    MultiArray(MultiArrayType),
    /// A slice whose upper bound is only known at runtime. The lower bound is
    /// inherited from the source array.
    DynamicArray {
        low: i128,
        element: ArrayElement,
    },
    /// An opaque association-mode value.
    Association,
    /// An opaque access-mode value.
    Access(AccessType),
    /// A powerset over a discrete scalar member mode.
    PowerSet(PowerSetType),
    /// An array tuple before its target array mode is known.
    ArrayTuple,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcType {
    pub params: Vec<Type>,
    pub passing: Vec<Passing>,
    pub result: Option<Type>,
    /// Exceptions that may escape to the caller. `None` means the set is not
    /// statically known (for example an interface loaded from a grant file).
    pub exceptions: Option<Vec<String>>,
}

impl Type {
    pub fn is_int(self) -> bool {
        matches!(self, Self::Int(_) | Self::IntLiteral | Self::Range { .. })
    }

    pub fn scalar(self) -> Option<Scalar> {
        match self {
            Self::Int(kind) => Some(Scalar::Int(kind)),
            Self::Range { .. } => Some(Scalar::Int(crate::types::IntKind::Long)),
            Self::Float => Some(Scalar::Float),
            Self::Bool => Some(Scalar::Bool),
            Self::Char => Some(Scalar::Char),
            Self::String => Some(Scalar::String),
            Self::BoundedString { length, varying } => {
                Some(Scalar::BoundedString { length, varying })
            }
            Self::WChar => Some(Scalar::WChar),
            Self::WString => Some(Scalar::WString),
            Self::WBoundedString { length, varying } => {
                Some(Scalar::WBoundedString { length, varying })
            }
            Self::Bits => Some(Scalar::Bits),
            Self::BoundedBits { length, varying } => Some(Scalar::BoundedBits { length, varying }),
            Self::Association
            | Self::Access(_)
            | Self::PowerSet(_)
            | Self::Set(_)
            | Self::Moreta(_)
            | Self::IntLiteral
            | Self::Struct(_)
            | Self::Array(_)
            | Self::MultiArray(_)
            | Self::DynamicArray { .. }
            | Self::ArrayTuple
            | Self::Text { .. }
            | Self::Event { .. }
            | Self::Buffer { .. }
            | Self::Duration
            | Self::Instance
            | Self::Time
            | Self::Ref(_)
            | Self::Ptr
            | Self::Row(_)
            | Self::Null => None,
        }
    }

    pub fn from_scalar(scalar: Scalar) -> Self {
        match scalar {
            Scalar::Int(kind) => Self::Int(kind),
            Scalar::Float => Self::Float,
            Scalar::Bool => Self::Bool,
            Scalar::Char => Self::Char,
            Scalar::String => Self::String,
            Scalar::BoundedString { length, varying } => Self::BoundedString { length, varying },
            Scalar::WChar => Self::WChar,
            Scalar::WString => Self::WString,
            Scalar::WBoundedString { length, varying } => Self::WBoundedString { length, varying },
            Scalar::Bits => Self::Bits,
            Scalar::BoundedBits { length, varying } => Self::BoundedBits { length, varying },
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Self::Int(kind) => kind.name(),
            Self::IntLiteral => "integer literal",
            Self::Range { .. } => "integer range",
            Self::Float => "FLOAT",
            Self::Bool => "BOOL",
            Self::Char => "CHAR",
            Self::String => "character string",
            Self::BoundedString { varying: true, .. } => "varying character string",
            Self::BoundedString { .. } => "fixed character string",
            Self::WChar => "WCHAR",
            Self::WString => "wide character string",
            Self::WBoundedString { varying: true, .. } => "varying wide character string",
            Self::WBoundedString { .. } => "fixed wide character string",
            Self::Bits => "bit string",
            Self::BoundedBits { varying: true, .. } => "varying bit string",
            Self::BoundedBits { .. } => "fixed bit string",
            Self::Text { wide: true, .. } => "wide text",
            Self::Text { .. } => "text",
            Self::Event { .. } => "event",
            Self::Buffer { .. } => "buffer",
            Self::Duration => "duration",
            Self::Instance => "INSTANCE",
            Self::Time => "TIME",
            Self::Ref(target) => match target {
                RefTarget::Struct(_) => "bound reference",
                _ => "bound reference",
            },
            Self::Ptr => "free reference",
            Self::Row(_) => "row",
            Self::Null => "NULL",
            Self::Struct(_) => "structure",
            Self::Set(_) => "set",
            Self::Moreta(_) => "module mode object",
            Self::Array(_) => "array",
            Self::MultiArray(_) => "multidimensional array",
            Self::DynamicArray { .. } => "dynamic array slice",
            Self::Association => "association",
            Self::Access(_) => "access",
            Self::PowerSet(_) => "powerset",
            Self::ArrayTuple => "array literal",
        }
    }
}

/// Resolve a mode name supported by the v0 subset.
pub fn resolve_mode(name: &str) -> Option<Type> {
    match name {
        "SHORT_INT" => Some(Type::Int(IntKind::Short)),
        "INT" => Some(Type::Int(IntKind::Int)),
        "FLOAT" => Some(Type::Float),
        "LONG_INT" => Some(Type::Int(IntKind::Long)),
        "BOOL" => Some(Type::Bool),
        "CHAR" => Some(Type::Char),
        "CHARS" => Some(Type::String),
        "WCHAR" => Some(Type::WChar),
        "WCHARS" => Some(Type::WString),
        "BOOLS" => Some(Type::Bits),
        "TEXT" => Some(Type::String),
        "WTEXT" => Some(Type::WString),
        "EVENT" => Some(Type::Event { length: None }),
        "DURATION" => Some(Type::Duration),
        "INSTANCE" => Some(Type::Instance),
        "TIME" => Some(Type::Time),
        "PTR" => Some(Type::Ptr),
        "ASSOCIATION" => Some(Type::Association),
        _ => None,
    }
}

pub fn array_type_from_bounds(bounds: &[ArrayBounds], element: ArrayElement) -> Option<Type> {
    match bounds {
        [] => None,
        [bounds] => Some(Type::Array(ArrayType {
            low: bounds.low,
            high: bounds.high,
            element,
        })),
        bounds => {
            let dims: Vec<ArrayDimension> = bounds
                .iter()
                .map(|bounds| ArrayDimension {
                    low: bounds.low,
                    high: bounds.high,
                })
                .collect();
            Some(Type::MultiArray(MultiArrayType::new(&dims, element)?))
        }
    }
}

/// Resolve a mode reference, including an inline `ARRAY (low:high) element` shape.
pub fn resolve_mode_ref(
    mode: &ModeRef,
    mode_names: &std::collections::HashMap<String, Type>,
) -> Option<Type> {
    if let Some(bounds) = mode.range {
        if !mode.arrays.is_empty()
            || mode.reference
            || mode.row
            || mode.string_length.is_some()
            || mode.access
            || mode.powerset
        {
            return None;
        }
        return Some(Type::Range {
            low: bounds.low,
            high: bounds.high,
        });
    }
    if mode.reference || mode.row {
        let mut inner = mode.clone();
        inner.reference = false;
        inner.row = false;
        let base = resolve_mode_ref(&inner, mode_names)?;
        return if mode.reference {
            RefTarget::from_type(base).map(Type::Ref)
        } else {
            RefTarget::from_type(base).map(Type::Row)
        };
    }
    if !mode.arrays.is_empty() {
        let mut element_mode = mode.clone();
        element_mode.arrays.clear();
        element_mode.reference = mode.element_reference;
        element_mode.row = mode.element_row;
        let base = resolve_mode_ref(&element_mode, mode_names)?;
        let element = ArrayElement::from_type(base)?;
        return array_type_from_bounds(&mode.arrays, element);
    }
    if mode.powerset {
        let member = match resolve_mode(&mode.name)? {
            Type::Int(kind) => PowerSetMember::Int(kind),
            Type::Bool => PowerSetMember::Bool,
            Type::Char => PowerSetMember::Char,
            Type::WChar => PowerSetMember::WChar,
            _ => return None,
        };
        return Some(Type::PowerSet(PowerSetType { member }));
    }
    if mode.access {
        let record_ref = mode.buffer_element.as_deref()?;
        let record_ty = resolve_mode_ref(record_ref, mode_names)?;
        let record = AccessRecord::from_type(record_ty)?;
        return Some(Type::Access(AccessType {
            indexed: mode.access_indexed,
            index: mode.access_index.map(|bounds| ArrayDimension {
                low: bounds.low,
                high: bounds.high,
            }),
            wide: record.wide(),
            dynamic: mode.access_dynamic,
            record,
        }));
    }
    if mode.name == "BUFFER" {
        let element = mode.buffer_element.as_ref()?;
        let element = resolve_mode_ref(element, mode_names)?;
        return Some(Type::Buffer {
            length: mode.string_length,
            element: RefTarget::from_type(element)?,
        });
    }
    if mode.name == "EVENT" {
        return Some(Type::Event {
            length: mode.string_length,
        });
    }
    if matches!(mode.name.as_str(), "TEXT" | "WTEXT") {
        return Some(Type::Text {
            length: mode.string_length?,
            wide: mode.name == "WTEXT",
            indexed: mode.access_indexed,
            index: mode.access_index.map(|bounds| ArrayDimension {
                low: bounds.low,
                high: bounds.high,
            }),
        });
    }
    let base = mode_names
        .get(&mode.name)
        .copied()
        .or_else(|| resolve_mode(&mode.name))?;
    let base = match mode.string_length {
        Some(length) => match base {
            Type::WString => Type::WBoundedString {
                length,
                varying: mode.varying,
            },
            Type::Bits => Type::BoundedBits {
                length,
                varying: mode.varying,
            },
            _ => Type::BoundedString {
                length,
                varying: mode.varying,
            },
        },
        None => base,
    };
    if mode.reference {
        return RefTarget::from_type(base).map(Type::Ref);
    }
    if mode.row {
        return RefTarget::from_type(base).map(Type::Row);
    }
    Some(base)
}

/// Inclusive bounds for a signed integer mode, or `None` if the width is
/// outside the range this implementation can represent.
pub fn int_bounds(kind: IntKind, profile: WidthProfile) -> Option<(i128, i128)> {
    let width = kind.width(profile);
    if width == 0 || width > 127 {
        return None;
    }
    let magnitude = 1i128 << (width - 1);
    Some((-magnitude, magnitude - 1))
}

pub fn contains(kind: IntKind, value: i128, profile: WidthProfile) -> bool {
    int_bounds(kind, profile).is_some_and(|(low, high)| (low..=high).contains(&value))
}
