use crate::types::{ModeId, MoretaId, ProcType, SetId, Type};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct FieldInfo {
    pub name: String,
    pub ty: Type,
}

#[derive(Debug, Clone)]
pub struct VariantAlternativeInfo {
    pub labels: Vec<Vec<crate::ast::CaseLabel>>,
    pub fields: Vec<FieldInfo>,
}

#[derive(Debug, Clone)]
pub struct VariantFieldInfo {
    pub tags: Vec<String>,
    pub alternatives: Vec<VariantAlternativeInfo>,
    pub else_fields: Vec<FieldInfo>,
    pub else_present: bool,
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum VariantItem {
    Fixed(FieldInfo),
    Variant(usize),
}

#[derive(Debug, Clone)]
pub struct VariantMode {
    pub items: Vec<VariantItem>,
    pub occurrences: Vec<VariantFieldInfo>,
    /// Tag fields in fixed-field definition order.
    pub tag_fields: Vec<FieldInfo>,
}

#[derive(Debug, Clone, Copy)]
pub struct VariantFieldRequirement {
    pub occurrence: usize,
    pub alternative: Option<usize>,
    pub is_else: bool,
}

impl VariantMode {
    pub fn tagless_class_count(&self) -> Option<usize> {
        if !self.tag_fields.is_empty() || self.occurrences.is_empty() {
            return None;
        }
        let mut total = 0;
        for occurrence in &self.occurrences {
            let first = occurrence.alternatives.first()?;
            let count = first.labels.len();
            if count == 0 {
                return None;
            }
            if occurrence
                .alternatives
                .iter()
                .any(|alternative| alternative.labels.len() != count)
            {
                return None;
            }
            total += count;
        }
        Some(total)
    }

    pub fn parameter_count(&self) -> Option<usize> {
        if self.tag_fields.is_empty() {
            self.tagless_class_count()
        } else {
            Some(self.tag_fields.len())
        }
    }

    pub fn field_requirement(&self, field: &str) -> Option<VariantFieldRequirement> {
        for (occurrence_index, occurrence) in self.occurrences.iter().enumerate() {
            for (alternative_index, alternative) in occurrence.alternatives.iter().enumerate() {
                if alternative.fields.iter().any(|info| info.name == field) {
                    return Some(VariantFieldRequirement {
                        occurrence: occurrence_index,
                        alternative: Some(alternative_index),
                        is_else: false,
                    });
                }
            }
            if occurrence.else_fields.iter().any(|info| info.name == field) {
                return Some(VariantFieldRequirement {
                    occurrence: occurrence_index,
                    alternative: None,
                    is_else: true,
                });
            }
        }
        None
    }

    pub fn worst_case_fields(&self, modes: &ModeTable) -> Vec<FieldInfo> {
        let mut selected_types = Vec::new();
        let mut selected_fields = Vec::new();
        for item in &self.items {
            match item {
                VariantItem::Fixed(info) => {
                    selected_types.push(info.ty);
                    selected_fields.push(info.clone());
                }
                VariantItem::Variant(index) => {
                    let occurrence = &self.occurrences[*index];
                    let mut candidates = occurrence
                        .alternatives
                        .iter()
                        .map(|alternative| alternative.fields.clone())
                        .collect::<Vec<_>>();
                    if occurrence.else_present {
                        candidates.push(occurrence.else_fields.clone());
                    }
                    let mut best: Option<(u64, Vec<FieldInfo>)> = None;
                    for candidate in candidates {
                        let size = layout_struct_size(
                            selected_types
                                .iter()
                                .copied()
                                .chain(candidate.iter().map(|field| field.ty)),
                            modes,
                        )
                        .map(|(size, _)| size)
                        .unwrap_or(0);
                        if best
                            .as_ref()
                            .is_none_or(|(best_size, _)| size >= *best_size)
                        {
                            best = Some((size, candidate));
                        }
                    }
                    if let Some((_, fields)) = best {
                        selected_types.extend(fields.iter().map(|field| field.ty));
                        selected_fields.extend(fields);
                    }
                }
            }
        }
        selected_fields
    }
}

#[derive(Debug, Clone)]
pub struct StructMode {
    pub name: String,
    /// Qualified `Mode!Component` path for nested modes.
    pub path: Option<String>,
    pub span: Option<crate::lexer::Span>,
    pub package: usize,
    pub module: usize,
    pub package_name: Option<String>,
    pub module_name: Option<String>,
    pub fields: Vec<FieldInfo>,
    pub variant: Option<VariantMode>,
    /// Fields that may only be selected inside the defining module.
    pub forbidden: HashSet<String>,
}

impl StructMode {
    /// Stable symbolic identity used by grant files.
    pub fn symbol(&self) -> String {
        mode_symbol(
            self.package_name.as_deref(),
            self.module_name.as_deref(),
            self.path.as_deref().unwrap_or(&self.name),
        )
    }
}

/// Build the symbolic name `package!Module!Mode` for a structure mode.
pub fn mode_symbol(package: Option<&str>, module: Option<&str>, name: &str) -> String {
    match (package, module) {
        (Some(package), Some(module)) => format!("{package}!{module}!{name}"),
        (None, Some(module)) => format!("{module}!{name}"),
        _ => name.to_owned(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentVisibility {
    Public,
    Internal,
    Private,
}

#[derive(Debug, Clone)]
pub enum MoretaComponent {
    Var {
        name: String,
        ty: Type,
        visibility: ComponentVisibility,
    },
    Proc {
        name: String,
        signature: ProcType,
        span: crate::lexer::Span,
        constructor: bool,
        destructor: bool,
        visibility: ComponentVisibility,
        implemented: bool,
        reimplement: bool,
        final_proc: bool,
        incomplete: bool,
        assertions: bool,
    },
    Mode {
        name: String,
        ty: Type,
        visibility: ComponentVisibility,
    },
}

impl MoretaComponent {
    pub fn name(&self) -> &str {
        match self {
            Self::Var { name, .. } | Self::Proc { name, .. } | Self::Mode { name, .. } => name,
        }
    }

    pub fn visibility(&self) -> ComponentVisibility {
        match self {
            Self::Var { visibility, .. }
            | Self::Proc { visibility, .. }
            | Self::Mode { visibility, .. } => *visibility,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MoretaMode {
    pub name: String,
    /// Qualified `Mode!Component` path for nested modes.
    pub path: Option<String>,
    pub kind: crate::ast::MoretaKind,
    pub package: usize,
    pub module: usize,
    pub package_name: Option<String>,
    pub module_name: Option<String>,
    pub bases: Vec<MoretaId>,
    pub implements: Vec<MoretaId>,
    pub abstract_mode: bool,
    pub final_mode: bool,
    pub assignable: bool,
    pub components: Vec<MoretaComponent>,
    /// Private components inherited from base modes: stored but not name-visible in
    /// the derived mode body.
    pub inherited_private: HashSet<String>,
}

impl MoretaMode {
    /// Stable symbolic identity used by grant files.
    pub fn symbol(&self) -> String {
        mode_symbol(
            self.package_name.as_deref(),
            self.module_name.as_deref(),
            self.path.as_deref().unwrap_or(&self.name),
        )
    }
}

#[derive(Debug, Clone)]
pub struct SetMode {
    pub name: String,
    /// Qualified `Mode!Component` path for nested modes.
    pub path: Option<String>,
    pub package: usize,
    pub module: usize,
    pub package_name: Option<String>,
    pub module_name: Option<String>,
    pub elements: Vec<(String, i128)>,
}

impl SetMode {
    pub fn symbol(&self) -> String {
        mode_symbol(
            self.package_name.as_deref(),
            self.module_name.as_deref(),
            self.path.as_deref().unwrap_or(&self.name),
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModeTable {
    pub modes: Vec<StructMode>,
    pub sets: Vec<SetMode>,
    pub moretas: Vec<MoretaMode>,
}

impl ModeTable {
    pub fn get(&self, id: ModeId) -> &StructMode {
        &self.modes[id.0]
    }

    pub fn get_mut(&mut self, id: ModeId) -> &mut StructMode {
        &mut self.modes[id.0]
    }

    pub fn get_moreta(&self, id: MoretaId) -> &MoretaMode {
        &self.moretas[id.0]
    }

    pub fn moreta_component(&self, id: MoretaId, name: &str) -> Option<&MoretaComponent> {
        self.get_moreta(id)
            .components
            .iter()
            .find(|component| component.name() == name)
    }

    pub fn moreta_var(&self, id: MoretaId, name: &str) -> Option<Type> {
        match self.moreta_component(id, name)? {
            MoretaComponent::Var { ty, .. } => Some(*ty),
            MoretaComponent::Proc { .. } | MoretaComponent::Mode { .. } => None,
        }
    }

    pub fn moreta_visibility(&self, id: MoretaId, name: &str) -> Option<ComponentVisibility> {
        Some(match self.moreta_component(id, name)? {
            MoretaComponent::Var { visibility, .. }
            | MoretaComponent::Proc { visibility, .. }
            | MoretaComponent::Mode { visibility, .. } => *visibility,
        })
    }

    pub fn moreta_component_inherited(&self, id: MoretaId, name: &str) -> Option<&MoretaComponent> {
        let mut visiting = HashSet::new();
        self.moreta_component_inherited_inner(id, name, &mut visiting)
    }

    fn moreta_component_inherited_inner(
        &self,
        id: MoretaId,
        name: &str,
        visiting: &mut HashSet<MoretaId>,
    ) -> Option<&MoretaComponent> {
        if !visiting.insert(id) {
            return None;
        }
        if let Some(component) = self.moreta_component(id, name) {
            return Some(component);
        }
        let mode = self.get_moreta(id);
        for base in mode.bases.iter().chain(mode.implements.iter()) {
            if let Some(component) = self.moreta_component_inherited_inner(*base, name, visiting) {
                return Some(component);
            }
        }
        None
    }

    pub fn moreta_var_inherited(&self, id: MoretaId, name: &str) -> Option<Type> {
        match self.moreta_component_inherited(id, name)? {
            MoretaComponent::Var { ty, .. } => Some(*ty),
            _ => None,
        }
    }

    pub fn moreta_mode_inherited(&self, id: MoretaId, name: &str) -> Option<Type> {
        match self.moreta_component_inherited(id, name)? {
            MoretaComponent::Mode { ty, .. } => Some(*ty),
            _ => None,
        }
    }

    pub fn moreta_proc_inherited(
        &self,
        id: MoretaId,
        name: &str,
    ) -> Option<(ProcType, crate::lexer::Span)> {
        match self.moreta_component_inherited(id, name)? {
            MoretaComponent::Proc {
                signature, span, ..
            } => Some((signature.clone(), *span)),
            _ => None,
        }
    }

    pub fn moreta_is_base_of(&self, current: MoretaId, candidate: MoretaId) -> bool {
        let mut visiting = HashSet::new();
        self.moreta_is_base_of_inner(current, candidate, &mut visiting)
    }

    fn moreta_is_base_of_inner(
        &self,
        current: MoretaId,
        candidate: MoretaId,
        visiting: &mut HashSet<MoretaId>,
    ) -> bool {
        if current == candidate {
            return true;
        }
        if !visiting.insert(current) {
            return false;
        }
        let mode = self.get_moreta(current);
        mode.bases
            .iter()
            .chain(mode.implements.iter())
            .any(|base| self.moreta_is_base_of_inner(*base, candidate, visiting))
    }

    pub fn moreta_proc(&self, id: MoretaId, name: &str) -> Option<(ProcType, crate::lexer::Span)> {
        match self.moreta_component(id, name)? {
            MoretaComponent::Proc {
                signature, span, ..
            } => Some((signature.clone(), *span)),
            MoretaComponent::Var { .. } | MoretaComponent::Mode { .. } => None,
        }
    }

    pub fn moreta_constructor(&self, id: MoretaId) -> Option<(ProcType, crate::lexer::Span)> {
        self.get_moreta(id)
            .components
            .iter()
            .find_map(|component| match component {
                MoretaComponent::Proc {
                    signature,
                    span,
                    constructor: true,
                    ..
                } => Some((signature.clone(), *span)),
                _ => None,
            })
    }

    pub fn moreta_destructor(&self, id: MoretaId) -> Option<(ProcType, crate::lexer::Span)> {
        self.get_moreta(id)
            .components
            .iter()
            .find_map(|component| match component {
                MoretaComponent::Proc {
                    signature,
                    span,
                    destructor: true,
                    ..
                } => Some((signature.clone(), *span)),
                _ => None,
            })
    }

    pub fn get_set(&self, id: SetId) -> &SetMode {
        &self.sets[id.0]
    }

    pub fn set_element(&self, id: SetId, name: &str) -> Option<(usize, i128)> {
        self.get_set(id)
            .elements
            .iter()
            .enumerate()
            .find(|(_, (element, _))| element == name)
            .map(|(index, (_, value))| (index, *value))
    }

    pub fn field(&self, id: ModeId, name: &str) -> Option<(usize, &FieldInfo)> {
        self.get(id)
            .fields
            .iter()
            .enumerate()
            .find(|(_, field)| field.name == name)
    }
}

pub fn layout_type_size(ty: Type, modes: &ModeTable) -> Option<u64> {
    match ty {
        Type::Int(_) | Type::IntLiteral | Type::Range { .. } => Some(8),
        Type::Float | Type::Duration | Type::Time | Type::Instance => Some(8),
        Type::Bool => Some(1),
        Type::Char | Type::WChar => Some(4),
        Type::String
        | Type::BoundedString { .. }
        | Type::WString
        | Type::WBoundedString { .. }
        | Type::Bits
        | Type::BoundedBits { .. }
        | Type::Ref(_)
        | Type::Ptr
        | Type::Row(_)
        | Type::Null
        | Type::Set(_) => Some(8),
        Type::Text { .. } => Some(88),
        Type::Event { .. } => Some(24),
        Type::Buffer { .. } => Some(48),
        Type::Association => Some(24),
        Type::Access(_) => Some(48),
        Type::PowerSet(_) => Some(16),
        Type::DynamicArray { .. } => Some(24),
        Type::Struct(id) => {
            let mode = modes.get(id);
            if let Some(variant) = &mode.variant {
                let fields = variant.worst_case_fields(modes);
                layout_struct_size(fields.iter().map(|field| field.ty), modes).map(|(size, _)| size)
            } else {
                layout_struct_size(mode.fields.iter().map(|field| field.ty), modes)
                    .map(|(size, _)| size)
            }
        }
        Type::Moreta(id) => layout_struct_size(
            modes
                .get_moreta(id)
                .components
                .iter()
                .filter_map(|component| match component {
                    MoretaComponent::Var { ty, .. } => Some(*ty),
                    _ => None,
                }),
            modes,
        )
        .map(|(size, _)| size),
        Type::Array(array) => {
            let element = layout_type_size(array.element.ty(), modes)?;
            let length = u64::try_from(array.high - array.low + 1).ok()?;
            element.checked_mul(length)
        }
        Type::MultiArray(array) => {
            let element = layout_type_size(array.element.ty(), modes)?;
            let length = u64::try_from(array.total_len()).ok()?;
            element.checked_mul(length)
        }
        Type::ArrayTuple => None,
    }
}

pub fn layout_type_align(ty: Type, modes: &ModeTable) -> Option<u64> {
    match ty {
        Type::Int(_) | Type::IntLiteral | Type::Range { .. } => Some(8),
        Type::Float | Type::Duration | Type::Time | Type::Instance => Some(8),
        Type::Bool => Some(1),
        Type::Char | Type::WChar => Some(4),
        Type::String
        | Type::BoundedString { .. }
        | Type::WString
        | Type::WBoundedString { .. }
        | Type::Bits
        | Type::BoundedBits { .. }
        | Type::Ref(_)
        | Type::Ptr
        | Type::Row(_)
        | Type::Null
        | Type::Set(_)
        | Type::Text { .. }
        | Type::Event { .. }
        | Type::Buffer { .. }
        | Type::Association
        | Type::Access(_)
        | Type::PowerSet(_)
        | Type::DynamicArray { .. } => Some(8),
        Type::Struct(id) => {
            let mode = modes.get(id);
            if let Some(variant) = &mode.variant {
                let fields = variant.worst_case_fields(modes);
                layout_struct_size(fields.iter().map(|field| field.ty), modes)
                    .map(|(_, align)| align)
            } else {
                layout_struct_size(mode.fields.iter().map(|field| field.ty), modes)
                    .map(|(_, align)| align)
            }
        }
        Type::Moreta(id) => layout_struct_size(
            modes
                .get_moreta(id)
                .components
                .iter()
                .filter_map(|component| match component {
                    MoretaComponent::Var { ty, .. } => Some(*ty),
                    _ => None,
                }),
            modes,
        )
        .map(|(_, align)| align),
        Type::Array(array) => layout_type_align(array.element.ty(), modes),
        Type::MultiArray(array) => layout_type_align(array.element.ty(), modes),
        Type::ArrayTuple => None,
    }
}

pub fn layout_struct_size(
    fields: impl Iterator<Item = Type>,
    modes: &ModeTable,
) -> Option<(u64, u64)> {
    let mut offset = 0u64;
    let mut max_align = 1u64;
    for field in fields {
        let size = layout_type_size(field, modes)?;
        let align = layout_type_align(field, modes)?;
        offset = offset.div_ceil(align) * align;
        offset += size;
        max_align = max_align.max(align);
    }
    let total = offset.div_ceil(max_align) * max_align;
    Some((total, max_align))
}

pub fn access_record_byte_copyable(record: crate::types::AccessRecord, modes: &ModeTable) -> bool {
    match record {
        crate::types::AccessRecord::Scalar(scalar) => matches!(
            scalar,
            crate::types::Scalar::Int(_)
                | crate::types::Scalar::Float
                | crate::types::Scalar::Bool
                | crate::types::Scalar::Char
                | crate::types::Scalar::WChar
        ),
        crate::types::AccessRecord::Range { .. } => true,
        crate::types::AccessRecord::Struct(id) => {
            let mut visiting = RecordVisiting::default();
            byte_copyable_struct(id, modes, &mut visiting)
        }
        crate::types::AccessRecord::Set(_)
        | crate::types::AccessRecord::PowerSet(_)
        | crate::types::AccessRecord::Moreta(_)
        | crate::types::AccessRecord::Ref(_)
        | crate::types::AccessRecord::Row(_)
        | crate::types::AccessRecord::Ptr => false,
        crate::types::AccessRecord::Array { element, .. }
        | crate::types::AccessRecord::MultiArray { element, .. } => {
            access_record_element_byte_copyable(element, modes)
        }
    }
}

fn access_record_element_byte_copyable(
    element: crate::types::AccessRecordElement,
    modes: &ModeTable,
) -> bool {
    match element {
        crate::types::AccessRecordElement::Scalar(scalar) => matches!(
            scalar,
            crate::types::Scalar::Int(_)
                | crate::types::Scalar::Float
                | crate::types::Scalar::Bool
                | crate::types::Scalar::Char
                | crate::types::Scalar::WChar
        ),
        crate::types::AccessRecordElement::Range { .. } => true,
        crate::types::AccessRecordElement::Struct(id) => {
            let mut visiting = RecordVisiting::default();
            byte_copyable_struct(id, modes, &mut visiting)
        }
        crate::types::AccessRecordElement::Set(_)
        | crate::types::AccessRecordElement::PowerSet(_)
        | crate::types::AccessRecordElement::Moreta(_)
        | crate::types::AccessRecordElement::Ref(_)
        | crate::types::AccessRecordElement::Row(_)
        | crate::types::AccessRecordElement::Ptr => false,
    }
}

#[derive(Default)]
struct RecordVisiting {
    structs: HashSet<ModeId>,
    moretas: HashSet<crate::types::MoretaId>,
}

fn byte_copyable_struct(id: ModeId, modes: &ModeTable, visiting: &mut RecordVisiting) -> bool {
    if !visiting.structs.insert(id) {
        return false;
    }
    let mode = modes.get(id);
    let result = mode.variant.is_none()
        && mode
            .fields
            .iter()
            .all(|field| byte_copyable_type(field.ty, modes, visiting));
    visiting.structs.remove(&id);
    result
}

fn byte_copyable_type(ty: Type, modes: &ModeTable, visiting: &mut RecordVisiting) -> bool {
    match ty {
        Type::Int(_)
        | Type::IntLiteral
        | Type::Range { .. }
        | Type::Float
        | Type::Bool
        | Type::Char
        | Type::WChar => true,
        Type::Struct(id) => byte_copyable_struct(id, modes, visiting),
        Type::Array(array) => byte_copyable_type(array.element.ty(), modes, visiting),
        Type::MultiArray(array) => byte_copyable_type(array.element.ty(), modes, visiting),
        _ => false,
    }
}

pub fn access_record_supported(record: crate::types::AccessRecord, modes: &ModeTable) -> bool {
    let mut visiting = RecordVisiting::default();
    match record {
        crate::types::AccessRecord::Scalar(_)
        | crate::types::AccessRecord::Range { .. }
        | crate::types::AccessRecord::Set(_)
        | crate::types::AccessRecord::PowerSet(_)
        | crate::types::AccessRecord::Ptr => true,
        crate::types::AccessRecord::Struct(id) => byte_recordable_struct(id, modes, &mut visiting),
        crate::types::AccessRecord::Moreta(id) => byte_recordable_moreta(id, modes, &mut visiting),
        crate::types::AccessRecord::Ref(target) | crate::types::AccessRecord::Row(target) => {
            record_ref_target_supported(target, modes, &mut visiting)
        }
        crate::types::AccessRecord::Array { element, .. }
        | crate::types::AccessRecord::MultiArray { element, .. } => {
            access_record_element_supported(element, modes, &mut visiting)
        }
    }
}

fn access_record_element_supported(
    element: crate::types::AccessRecordElement,
    modes: &ModeTable,
    visiting: &mut RecordVisiting,
) -> bool {
    match element {
        crate::types::AccessRecordElement::Scalar(_)
        | crate::types::AccessRecordElement::Range { .. }
        | crate::types::AccessRecordElement::Set(_)
        | crate::types::AccessRecordElement::PowerSet(_)
        | crate::types::AccessRecordElement::Ptr => true,
        crate::types::AccessRecordElement::Struct(id) => {
            byte_recordable_struct(id, modes, visiting)
        }
        crate::types::AccessRecordElement::Moreta(id) => {
            byte_recordable_moreta(id, modes, visiting)
        }
        crate::types::AccessRecordElement::Ref(target)
        | crate::types::AccessRecordElement::Row(target) => {
            record_ref_target_supported(target, modes, visiting)
        }
    }
}

fn record_ref_target_supported(
    target: crate::types::AccessRecordRefTarget,
    modes: &ModeTable,
    visiting: &mut RecordVisiting,
) -> bool {
    match target {
        crate::types::AccessRecordRefTarget::Scalar(_)
        | crate::types::AccessRecordRefTarget::Set(_)
        | crate::types::AccessRecordRefTarget::PowerSet(_) => true,
        crate::types::AccessRecordRefTarget::Struct(id) => {
            if visiting.structs.contains(&id) {
                true
            } else {
                byte_recordable_struct(id, modes, visiting)
            }
        }
        crate::types::AccessRecordRefTarget::Moreta(id) => {
            if visiting.moretas.contains(&id) {
                true
            } else {
                byte_recordable_moreta(id, modes, visiting)
            }
        }
    }
}

fn byte_recordable_struct(id: ModeId, modes: &ModeTable, visiting: &mut RecordVisiting) -> bool {
    if !visiting.structs.insert(id) {
        return false;
    }
    let mode = modes.get(id);
    let result = mode.variant.is_none()
        && mode
            .fields
            .iter()
            .all(|field| byte_recordable_type(field.ty, modes, visiting));
    visiting.structs.remove(&id);
    result
}

fn byte_recordable_moreta(
    id: crate::types::MoretaId,
    modes: &ModeTable,
    visiting: &mut RecordVisiting,
) -> bool {
    if !visiting.moretas.insert(id) {
        return false;
    }
    let mode = modes.get_moreta(id);
    let result = mode.assignable
        && !mode.abstract_mode
        && mode.components.iter().all(|component| match component {
            MoretaComponent::Var { ty, .. } => byte_recordable_type(*ty, modes, visiting),
            _ => true,
        });
    visiting.moretas.remove(&id);
    result
}

fn byte_recordable_ref_target(
    target: crate::types::RefTarget,
    modes: &ModeTable,
    visiting: &mut RecordVisiting,
) -> bool {
    match target {
        crate::types::RefTarget::Struct(id) => {
            if visiting.structs.contains(&id) {
                true
            } else {
                byte_recordable_struct(id, modes, visiting)
            }
        }
        crate::types::RefTarget::Moreta(id) => {
            if visiting.moretas.contains(&id) {
                true
            } else {
                byte_recordable_moreta(id, modes, visiting)
            }
        }
        crate::types::RefTarget::Array(array) => {
            byte_recordable_type(array.element.ty(), modes, visiting)
        }
        crate::types::RefTarget::MultiArray(array) => {
            byte_recordable_type(array.element.ty(), modes, visiting)
        }
        crate::types::RefTarget::DynamicArray { element, .. } => {
            byte_recordable_type(element.ty(), modes, visiting)
        }
        crate::types::RefTarget::Text { .. }
        | crate::types::RefTarget::Association
        | crate::types::RefTarget::Access(_) => false,
        other => byte_recordable_type(other.ty(), modes, visiting),
    }
}

fn byte_recordable_type(ty: Type, modes: &ModeTable, visiting: &mut RecordVisiting) -> bool {
    match ty {
        Type::Int(_)
        | Type::IntLiteral
        | Type::Range { .. }
        | Type::Float
        | Type::Bool
        | Type::Char
        | Type::WChar
        | Type::String
        | Type::BoundedString { .. }
        | Type::WString
        | Type::WBoundedString { .. }
        | Type::Bits
        | Type::BoundedBits { .. }
        | Type::Set(_)
        | Type::PowerSet(_)
        | Type::Ptr => true,
        Type::Struct(id) => byte_recordable_struct(id, modes, visiting),
        Type::Moreta(id) => byte_recordable_moreta(id, modes, visiting),
        Type::Ref(target) | Type::Row(target) => {
            byte_recordable_ref_target(target, modes, visiting)
        }
        Type::Array(array) => byte_recordable_type(array.element.ty(), modes, visiting),
        Type::MultiArray(array) => byte_recordable_type(array.element.ty(), modes, visiting),
        _ => false,
    }
}

pub fn access_record_variable_length(
    record: crate::types::AccessRecord,
    modes: &ModeTable,
) -> bool {
    match record {
        crate::types::AccessRecord::Scalar(scalar) => matches!(
            scalar,
            crate::types::Scalar::String
                | crate::types::Scalar::BoundedString { varying: true, .. }
                | crate::types::Scalar::WString
                | crate::types::Scalar::WBoundedString { varying: true, .. }
                | crate::types::Scalar::Bits
                | crate::types::Scalar::BoundedBits { varying: true, .. }
        ),
        crate::types::AccessRecord::Struct(id) => {
            modes.get(id).variant.is_none()
                && modes
                    .get(id)
                    .fields
                    .iter()
                    .any(|field| record_type_variable_length(field.ty, modes))
        }
        crate::types::AccessRecord::Array { element, .. }
        | crate::types::AccessRecord::MultiArray { element, .. } => {
            record_element_variable_length(element, modes)
        }
        crate::types::AccessRecord::Ref(target) | crate::types::AccessRecord::Row(target) => {
            match target {
                crate::types::AccessRecordRefTarget::Struct(id) => modes
                    .get(id)
                    .fields
                    .iter()
                    .any(|field| record_type_variable_length(field.ty, modes)),
                crate::types::AccessRecordRefTarget::Scalar(
                    crate::types::Scalar::String
                    | crate::types::Scalar::BoundedString { varying: true, .. }
                    | crate::types::Scalar::WString
                    | crate::types::Scalar::WBoundedString { varying: true, .. }
                    | crate::types::Scalar::Bits
                    | crate::types::Scalar::BoundedBits { varying: true, .. },
                ) => true,
                _ => false,
            }
        }
        _ => false,
    }
}

fn record_element_variable_length(
    element: crate::types::AccessRecordElement,
    modes: &ModeTable,
) -> bool {
    match element {
        crate::types::AccessRecordElement::Scalar(scalar) => matches!(
            scalar,
            crate::types::Scalar::String
                | crate::types::Scalar::BoundedString { varying: true, .. }
                | crate::types::Scalar::WString
                | crate::types::Scalar::WBoundedString { varying: true, .. }
                | crate::types::Scalar::Bits
                | crate::types::Scalar::BoundedBits { varying: true, .. }
        ),
        crate::types::AccessRecordElement::Struct(id) => modes
            .get(id)
            .fields
            .iter()
            .any(|field| record_type_variable_length(field.ty, modes)),
        crate::types::AccessRecordElement::Ref(target)
        | crate::types::AccessRecordElement::Row(target) => match target {
            crate::types::AccessRecordRefTarget::Struct(id) => modes
                .get(id)
                .fields
                .iter()
                .any(|field| record_type_variable_length(field.ty, modes)),
            crate::types::AccessRecordRefTarget::Scalar(
                crate::types::Scalar::String
                | crate::types::Scalar::BoundedString { varying: true, .. }
                | crate::types::Scalar::WString
                | crate::types::Scalar::WBoundedString { varying: true, .. }
                | crate::types::Scalar::Bits
                | crate::types::Scalar::BoundedBits { varying: true, .. },
            ) => true,
            _ => false,
        },
        _ => false,
    }
}

fn record_type_variable_length(ty: Type, modes: &ModeTable) -> bool {
    match ty {
        Type::String
        | Type::BoundedString { varying: true, .. }
        | Type::WString
        | Type::WBoundedString { varying: true, .. }
        | Type::Bits
        | Type::BoundedBits { varying: true, .. } => true,
        Type::Struct(id) => modes
            .get(id)
            .fields
            .iter()
            .any(|field| record_type_variable_length(field.ty, modes)),
        Type::Array(array) => record_type_variable_length(array.element.ty(), modes),
        Type::MultiArray(array) => record_type_variable_length(array.element.ty(), modes),
        _ => false,
    }
}
