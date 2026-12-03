//! Initial LLVM backend: emits textual LLVM IR for the scalar/core typed-IR subset.
//!
//! This deliberately starts as a vertical slice. Unsupported IR constructs return a
//! clear diagnostic instead of silently lowering incorrectly.

use crate::ast::{BinaryOp, Declaration, ModeRef, Module, Passing, ProcDef, Program, UnaryOp};
use crate::ir::{self, DoControlIr, Lowered, Node, Stmt};
use crate::modes::ModeTable;
use crate::sema::{CheckResult, ImportedKind};
use crate::types::{ModeId, Type};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArrayElement {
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
    fn text(self) -> String {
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
            Self::Bits => "%ZBits".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum BoundKind {
    String,
    Text,
    Bits,
}

#[derive(Debug, Clone, Copy)]
struct BoundInfo {
    kind: BoundKind,
    length: usize,
    varying: bool,
    wide: bool,
}

fn bound_info(ty: &Type) -> Option<BoundInfo> {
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
enum LlvmType {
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
    },
    Moreta(crate::types::MoretaId),
    Bits,
    Event,
}

impl ArrayElement {
    fn llvm_type(self) -> LlvmType {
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
    fn text(self) -> String {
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
            Self::Bits => "%ZBits".to_owned(),
            Self::Event => "%ZEvent".to_owned(),
        }
    }

    fn is_array(self) -> bool {
        matches!(self, Self::Array(_, _))
    }

    fn array_parts(self) -> Option<(ArrayElement, usize)> {
        match self {
            Self::Array(element, len) => Some((element, len)),
            _ => None,
        }
    }

    fn array_element(self) -> Option<ArrayElement> {
        match self {
            Self::Array(element, _) | Self::Slice(element) => Some(element),
            _ => None,
        }
    }

    fn is_slice(self) -> bool {
        matches!(self, Self::Slice(_))
    }
}

#[derive(Debug, Clone)]
struct Value {
    repr: String,
    ty: LlvmType,
}

#[derive(Debug, Clone)]
struct Local {
    symbol: String,
    ty: LlvmType,
    bound: Option<BoundInfo>,
}

#[derive(Debug, Clone)]
struct Global {
    symbol: String,
    ty: LlvmType,
    bound: Option<BoundInfo>,
}

#[derive(Debug, Clone)]
struct ProcSig {
    symbol: String,
    params: Vec<LlvmType>,
    result: Option<LlvmType>,
}

#[derive(Clone)]
struct TaskCallSig {
    symbol: String,
    env_type: String,
    params: Vec<LlvmType>,
}

type MethodLock = (String, String, Vec<(String, usize)>);

#[derive(Clone)]
struct ProcessSig {
    symbol: String,
    env_type: String,
    params: Vec<LlvmType>,
    passing: Vec<Passing>,
}

struct Generator<'a> {
    check: &'a CheckResult,
    lowered: &'a Lowered,
    modes: &'a ModeTable,
    module_modes: &'a [HashMap<String, Type>],
    profile: crate::manifest::WidthProfile,
    module: usize,
    globals: &'a HashMap<(usize, String), Global>,
    procs: &'a HashMap<(usize, String), ProcSig>,
    processes: &'a HashMap<(usize, String), ProcessSig>,
    signals: &'a HashMap<(usize, String), String>,
    signal_types: &'a HashMap<(usize, String), Vec<Type>>,
    buffers: &'a HashMap<(usize, String), String>,
    buffer_types: &'a HashMap<(usize, String), Vec<Type>>,
    in_process: bool,
    moreta_methods: &'a HashMap<crate::lexer::Span, String>,
    task_calls: &'a HashMap<(crate::types::MoretaId, String), TaskCallSig>,
    missing_outs: &'a HashMap<(usize, String), Vec<String>>,
    undefined_globals: &'a HashSet<(usize, String)>,
    moreta_sigs: &'a HashMap<crate::lexer::Span, ProcSig>,
    self_symbol: Option<String>,
    self_mode: Option<crate::types::MoretaId>,
    method_lock: Option<MethodLock>,
    moreta_inits: &'a HashMap<(crate::types::MoretaId, String), crate::ast::Expr>,
    moreta_invariants: &'a HashMap<crate::types::MoretaId, crate::ast::Expr>,
    body: String,
    scopes: Vec<HashMap<String, Local>>,
    result: Option<(String, LlvmType)>,
    return_label: String,
    terminated: bool,
    temp: usize,
    label: usize,
    strings: &'a mut Vec<(String, String)>,
    break_labels: Vec<(String, String)>,
    labels: Vec<(String, String, String)>,
    function_cleanup: Option<String>,
    scope_cleanup: Vec<String>,
    handler_states: HashMap<crate::lexer::Span, String>,
    entry_handler: Option<String>,
    int_kinds: HashMap<String, crate::types::IntKind>,
    range_bounds: HashMap<String, (i64, i64)>,
    result_kind: Option<crate::types::IntKind>,
}

pub fn generate(
    program: &Program,
    check: &CheckResult,
    _package: &str,
    modes: &ModeTable,
    module_modes: &[HashMap<String, Type>],
    profile: crate::manifest::WidthProfile,
) -> Result<String, String> {
    let mut module_modes_owned = module_modes.to_vec();
    for ((module, name), symbol) in &check.imports {
        if let ImportedKind::Mode(ty) = &symbol.kind {
            if let Some(modes) = module_modes_owned.get_mut(*module) {
                modes.entry(name.clone()).or_insert(**ty);
            }
        }
    }
    for (index, struct_mode) in modes.modes.iter().enumerate() {
        let leaf = struct_mode
            .name
            .rsplit('!')
            .next()
            .unwrap_or(&struct_mode.name);
        for map in module_modes_owned.iter_mut() {
            map.entry(leaf.to_owned())
                .or_insert(Type::Struct(ModeId(index)));
            map.entry(struct_mode.name.clone())
                .or_insert(Type::Struct(ModeId(index)));
        }
    }
    for (index, set_mode) in modes.sets.iter().enumerate() {
        let leaf = set_mode.name.rsplit('!').next().unwrap_or(&set_mode.name);
        for map in module_modes_owned.iter_mut() {
            map.entry(leaf.to_owned())
                .or_insert(Type::Set(crate::types::SetId(index)));
            map.entry(set_mode.name.clone())
                .or_insert(Type::Set(crate::types::SetId(index)));
        }
    }
    for moreta in &modes.moretas {
        for component in &moreta.components {
            if let crate::modes::MoretaComponent::Mode { name, ty, .. } = component {
                let leaf = name.rsplit('!').next().unwrap_or(name);
                for map in module_modes_owned.iter_mut() {
                    map.entry(leaf.to_owned()).or_insert(*ty);
                    map.entry(name.clone()).or_insert(*ty);
                }
            }
        }
    }
    let lowered = ir::lower(program, check)
        .map_err(|error| format!("llvm backend: lowering failed: {}", error.message))?;
    let mut out = String::new();
    out.push_str("; generated by z200c (llvm backend)\n\n");
    out.push_str("@str_empty = private unnamed_addr constant [1 x i8] c\"\\00\"\n\n");
    out.push_str("%slice = type { ptr, i64, i64 }\n");
    out.push_str("%ZAccess = type { ptr, i32, i32, i32, i64, i32, ptr }\n");
    out.push_str("%ZText = type { ptr, ptr, i64, i64, %ZAccess, ptr }\n");
    out.push_str("%ZPowerSet = type { ptr, i64 }\n");
    out.push_str("%ZAssociation = type { ptr, i32, i32, i32 }\n");
    out.push_str("%ZBits = type { i64, i64, i64, i64, i64, i64, i64, i64, i64 }\n");
    out.push_str("%ZEvent = type { ptr, i64, i64 }\n");
    out.push_str("%ZSignal = type { ptr, ptr }\n");
    out.push_str("%ZBuffer = type { ptr, ptr, i64, i64, ptr, ptr }\n");
    out.push_str("%ZReceiveEntry = type { i32, ptr }\n");
    out.push_str("%ZPSRange = type { i64, i64 }\n\n");
    out.push_str("declare i32 @puts(ptr)\n");
    out.push_str("declare i32 @printf(ptr, ...)\n");
    out.push_str("declare void @abort()\n");
    out.push_str("declare ptr @calloc(i64, i64)\n");
    out.push_str("declare void @z_runtime_init()\n");
    out.push_str("declare void @z_runtime_shutdown()\n");
    out.push_str("declare void @z_runtime_terminate()\n");
    out.push_str("declare i32 @z_runtime_terminated_flag()\n");
    out.push_str("declare ptr @z_process_start(ptr, ptr, i64)\n");
    out.push_str("declare ptr @z_task_for(ptr)\n");
    out.push_str("declare void @z_task_enqueue(ptr, ptr, ptr, i64)\n");
    out.push_str("declare void @z_task_stop(ptr)\n");
    out.push_str("declare void @z_process_stop()\n");
    out.push_str("declare void @z_process_yield()\n");
    out.push_str("declare void @z_event_init(ptr, i64)\n");
    out.push_str("declare void @z_event_wait(ptr, i64)\n");
    out.push_str("declare void @z_event_continue(ptr)\n");
    out.push_str("declare i32 @z_delay_case(ptr, i64, i64)\n");
    out.push_str("declare void @z_signal_send(ptr, ptr, i64, ptr, i64)\n");
    out.push_str("declare i32 @z_receive(ptr, i64, ptr, i64, i32)\n");
    out.push_str("declare void @z_buffer_init(ptr, i64)\n");
    out.push_str("declare void @z_buffer_send(ptr, ptr, i64, i64)\n");
    out.push_str("declare i32 @z_receive_mixed(ptr, i64, ptr, i64, i32)\n");
    out.push_str("declare ptr @z_last_sender()\n");
    out.push_str("declare ptr @z_process_current()\n");
    out.push_str("declare ptr @z_region_lock(ptr)\n");
    out.push_str("declare void @z_lock_enter(ptr)\n");
    out.push_str("declare void @z_lock_leave(ptr)\n");
    out.push_str("declare void @z_deadline_push(i64)\n");
    out.push_str("declare void @z_deadline_pop()\n");
    out.push_str("declare void @z_sleep_ms(i64)\n");
    out.push_str("declare i64 @z_runtime_now()\n");
    out.push_str("declare i64 @z_abs_time(i64, i64, i64, i64, i64, i64)\n");
    out.push_str("declare void @z_runtime_pump()\n");
    out.push_str("declare void @z_runtime_pump_one()\n");
    out.push_str("declare void @free(ptr)\n");
    out.push_str("declare i64 @z_add(i64, i64)\n");
    out.push_str("declare i64 @z_sub(i64, i64)\n");
    out.push_str("declare i64 @z_mul(i64, i64)\n");
    out.push_str("declare i64 @z_div(i64, i64)\n");
    out.push_str("declare i64 @z_mod(i64, i64)\n");
    out.push_str("declare i64 @z_neg(i64)\n");
    out.push_str("declare double @z_fdiv(double, double)\n");
    out.push_str("declare void @z_check_bounded_string(ptr, i64, i32, i32)\n");
    out.push_str("declare void @z_check_text_string(ptr, i64, i32)\n");
    out.push_str("declare void @z_check_bounded_bits(ptr byval(%ZBits) align 8, i64, i32)\n");
    out.push_str("declare %ZBits @z_bits_literal(i64, ptr)\n");
    out.push_str("declare %ZBits @z_bits_not(ptr byval(%ZBits) align 8)\n");
    out.push_str(
        "declare %ZBits @z_bits_and(ptr byval(%ZBits) align 8, ptr byval(%ZBits) align 8)\n",
    );
    out.push_str(
        "declare %ZBits @z_bits_or(ptr byval(%ZBits) align 8, ptr byval(%ZBits) align 8)\n",
    );
    out.push_str(
        "declare %ZBits @z_bits_xor(ptr byval(%ZBits) align 8, ptr byval(%ZBits) align 8)\n",
    );
    out.push_str(
        "declare %ZBits @z_bits_concat(ptr byval(%ZBits) align 8, ptr byval(%ZBits) align 8)\n",
    );
    out.push_str(
        "declare i32 @z_bits_equal(ptr byval(%ZBits) align 8, ptr byval(%ZBits) align 8)\n",
    );
    out.push_str(
        "declare i32 @z_bits_compare(ptr byval(%ZBits) align 8, ptr byval(%ZBits) align 8)\n",
    );
    out.push_str("declare i64 @z_pow(i64, i64)\n");
    out.push_str("declare void @z_fail(ptr, ptr)\n");
    out.push_str("declare i64 @z_check_index(i64, i64, i64)\n");
    out.push_str("declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)\n");
    out.push_str("declare ptr @z_concat(ptr, ptr)\n");
    out.push_str("declare ptr @z_readline()\n");
    out.push_str("declare i32 @strcmp(ptr, ptr)\n");
    out.push_str("declare ptr @getenv(ptr)\n");
    out.push_str("declare ptr @z_cleanup_mark()\n");
    out.push_str("declare void @z_cleanup_push(ptr, ptr)\n");
    out.push_str("declare void @z_cleanup_run(ptr)\n");
    out.push_str("declare void @z_string_assign(ptr, ptr)\n");
    out.push_str("declare void @z_string_drop(ptr)\n");
    out.push_str("declare void @z_string_drop_slot(ptr)\n");
    out.push_str("declare i64 @z_rc_live_count()\n");
    out.push_str("declare ptr @z_check_ref(ptr)\n");
    out.push_str("declare i64 @z_check_range(i64, i64, i64)\n");
    out.push_str("declare i64 @z_check_int(i64, i64, i64)\n");
    out.push_str("declare void @z_associate(ptr, ptr)\n");
    out.push_str("declare void @z_dissociate(ptr)\n");
    out.push_str("declare void @z_create_association(ptr)\n");
    out.push_str("declare void @z_delete_association(ptr)\n");
    out.push_str("declare i32 @z_association_is_associated(ptr)\n");
    out.push_str("declare i32 @z_association_attribute(ptr, i32)\n");
    out.push_str("declare ptr @z_get_association(ptr)\n");
    out.push_str("declare i64 @z_access_usage(ptr)\n");
    out.push_str("declare i32 @z_access_out_of_file(ptr)\n");
    out.push_str("declare void @z_connect_access(ptr, ptr, i32, i32, i32, i32, i64, i64, i64)\n");
    out.push_str("declare void @z_disconnect_access(ptr)\n");
    out.push_str("declare ptr @z_read_record(ptr, i32, i64, i64, i64)\n");
    out.push_str("declare void @z_write_record(ptr, i32, i64, ptr, i64, i64)\n");
    out.push_str("declare void @z_connect_text(ptr, ptr, i32, i32, i32, i32, i64, i64, i64)\n");
    out.push_str("declare void @z_disconnect_text(ptr)\n");
    out.push_str("declare i64 @z_text_usage(ptr)\n");
    out.push_str("declare i32 @z_text_out_of_file(ptr)\n");
    out.push_str("declare ptr @z_text_get_access(ptr)\n");
    out.push_str("declare void @z_text_set_access(ptr, ptr)\n");
    out.push_str("declare ptr @z_text_get_record(ptr)\n");
    out.push_str("declare void @z_text_set_record(ptr, ptr)\n");
    out.push_str("declare void @z_association_assign_slot(ptr, ptr)\n");
    out.push_str("declare void @z_association_drop(ptr)\n");
    out.push_str("declare void @z_association_drop_slot(ptr)\n");
    out.push_str("declare void @z_access_assign_slot(ptr, ptr)\n");
    out.push_str("declare void @z_access_drop(ptr)\n");
    out.push_str("declare void @z_access_drop_slot(ptr)\n");
    out.push_str("declare %ZPowerSet @z_ps_literal(i64, ptr)\n");
    out.push_str("declare void @z_ps_assign_slot(ptr, ptr)\n");
    out.push_str("declare void @z_ps_drop(ptr)\n");
    out.push_str("declare void @z_ps_drop_slot(ptr)\n");
    out.push_str("declare i32 @z_ps_equal_slot(ptr, ptr)\n");
    out.push_str("declare i32 @z_ps_contains_slot(ptr, i64)\n");
    out.push_str("declare i32 @z_ps_le_slot(ptr, ptr)\n");
    out.push_str("declare i32 @z_ps_lt_slot(ptr, ptr)\n");
    out.push_str("declare i32 @z_ps_ge_slot(ptr, ptr)\n");
    out.push_str("declare i32 @z_ps_gt_slot(ptr, ptr)\n");
    out.push_str("declare %ZPowerSet @z_ps_union_slot(ptr, ptr)\n");
    out.push_str("declare %ZPowerSet @z_ps_intersection_slot(ptr, ptr)\n");
    out.push_str("declare %ZPowerSet @z_ps_difference_slot(ptr, ptr)\n");

    out.push_str("declare i32 @z_text_equal_text(ptr, ptr)\n");
    out.push_str("declare i32 @z_text_equal_string(ptr, ptr)\n");
    out.push_str("declare i64 @z_text_index_slot(ptr)\n");
    out.push_str("declare void @z_text_set_index(ptr, i64, i64)\n");
    out.push_str("declare void @z_text_edit_write(ptr, i32, i64, i64)\n");
    out.push_str("declare void @z_text_edit_read(ptr, i32, i64, i64)\n");
    out.push_str("declare void @z_text_io_write(ptr, i32, i64)\n");
    out.push_str("declare void @z_text_io_read(ptr, i32, i64)\n");
    out.push_str("declare i32 @z_text_begin_read(ptr, i32, i64, i64, i64, i64)\n");
    out.push_str("declare void @z_text_reset_index(ptr)\n");
    out.push_str("declare void @z_text_read_literal(ptr, ptr, i64)\n");
    out.push_str("declare i64 @z_text_read_int_format(ptr, i64, i32, i64, i32, i32)\n");
    out.push_str("declare i32 @z_text_read_bool_format(ptr, i64, i64, i32, i32)\n");
    out.push_str("declare i64 @z_text_read_char_format(ptr, i64, i64, i32, i32)\n");
    out.push_str("declare ptr @z_text_read_string_format(ptr, i64, i64)\n");
    out.push_str("declare double @z_text_read_float_format(ptr, i64, i64, i32, i32)\n");
    out.push_str("declare %ZText @z_text_from_string(ptr)\n");
    out.push_str("declare void @z_text_begin_write(ptr, i32, i64, i64, i64, i64)\n");
    out.push_str("declare void @z_text_end_write(ptr)\n");
    out.push_str("declare void @z_text_write(ptr, ptr, i64)\n");
    out.push_str("declare void @z_text_write_int_format(ptr, i64, i64, i32, i64, i32, i32, i32)\n");
    out.push_str("declare void @z_text_write_bool_format(ptr, i32, i64, i64, i32, i32, i32)\n");
    out.push_str("declare void @z_text_write_char_format(ptr, i32, i64, i64, i32, i32, i32)\n");
    out.push_str("declare void @z_text_write_string_format(ptr, ptr, i64, i64, i32, i32, i32)\n");
    out.push_str("declare void @z_text_write_float_format(ptr, double, i64, i32, i64, i32, i32, i32, i32, i32)\n");
    out.push_str("declare void @z_text_drop(ptr)\n");
    out.push_str("declare void @z_text_drop_slot(ptr)\n");
    out.push_str("declare ptr @z_text_view(ptr)\n");
    out.push_str("declare void @z_text_assign(ptr, ptr, i64)\n");
    out.push_str("declare void @z_text_assign_slot(ptr, ptr)\n");
    out.push_str(
        "declare void @z_slice_make(ptr sret(%slice) align 8, ptr, i64, i64, i64, i64, i32, i64)\n",
    );
    out.push_str("declare i32 @setjmp(ptr) returns_twice\n");
    out.push_str("declare void @z_throw(ptr) noreturn\n");
    out.push_str("declare ptr @z_exception_current()\n");
    out.push_str("declare i64 @z_handler_size()\n");
    out.push_str("declare void @z_handler_init(ptr, ptr)\n");
    out.push_str("declare void @z_handler_leave(ptr)\n");
    out.push_str("declare ptr @z_handler_env(ptr)\n");
    out.push_str("declare ptr @z_handler_current()\n");
    out.push_str("declare void @z_handler_set(ptr)\n\n");

    let mut globals = HashMap::new();
    let mut procs = HashMap::new();
    let modules = program
        .modules
        .iter()
        .enumerate()
        .filter(|(_, module)| !module.kind.is_spec())
        .collect::<Vec<_>>();

    let mut ast_mode_defs = Vec::new();
    for mode_def in &program.mode_declarations {
        ast_mode_defs.push(mode_def);
        if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body {
            collect_mode_defs_ast(declarations, &mut ast_mode_defs);
        }
    }
    for (_, module) in &modules {
        collect_mode_defs_ast(&module.declarations, &mut ast_mode_defs);
    }
    for mode_def in ast_mode_defs {
        if let Some(ty) = check.types.get(&mode_def.span).copied() {
            for map in module_modes_owned.iter_mut() {
                map.entry(mode_def.name.clone()).or_insert(ty);
                let leaf = mode_def.name.rsplit('!').next().unwrap_or(&mode_def.name);
                map.entry(leaf.to_owned()).or_insert(ty);
            }
        }
    }

    let module_modes = module_modes_owned.as_slice();
    let mut signals = HashMap::new();
    let mut signal_types = HashMap::new();
    let mut buffers = HashMap::new();
    let mut buffer_types = HashMap::new();
    for (index, module) in &modules {
        for declaration in &module.declarations {
            if let Declaration::Var(vars) = declaration {
                for var in vars {
                    if let Ok(Type::Buffer { element, .. }) =
                        resolve_mode(&var.mode, module_modes, *index)
                    {
                        buffers.insert((*index, var.name.clone()), global_name(*index, &var.name));
                        buffer_types.insert((*index, var.name.clone()), vec![element.ty()]);
                    }
                }
            }
        }
    }

    for (index, module) in &modules {
        for declaration in &module.declarations {
            if let Declaration::Signal(definitions) = declaration {
                for signal in definitions {
                    signals.insert(
                        (*index, signal.name.clone()),
                        format!("@signal_{}_{}", index, ident(&signal.name)),
                    );
                    let mut types = Vec::new();
                    for mode in &signal.modes {
                        types.push(resolve_mode(mode, module_modes, *index)?);
                    }
                    signal_types.insert((*index, signal.name.clone()), types);
                }
            }
        }
    }

    let mut process_defs = HashMap::new();
    for (index, module) in &modules {
        collect_process_defs(&module.declarations, *index, &mut process_defs);
    }
    let mut processes = HashMap::new();
    let mut process_list = process_defs
        .iter()
        .map(|((module, name), def)| (*module, name.clone(), def.clone()))
        .collect::<Vec<_>>();
    process_list.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    for (index, (module, name, def)) in process_list.iter().enumerate() {
        let params = def
            .params
            .iter()
            .map(|param| {
                check
                    .types
                    .get(&param.span)
                    .copied()
                    .map(Ok)
                    .unwrap_or_else(|| resolve_mode(&param.mode, module_modes, *module))
                    .and_then(|ty| llvm_type(&ty, modes))
            })
            .collect::<Result<Vec<_>, _>>()?;
        processes.insert(
            (*module, name.clone()),
            ProcessSig {
                symbol: format!("@process_{}_{}", module, ident(name)),
                env_type: format!("%process_env.{}.{}", module, index),
                params,
                passing: def.params.iter().map(|param| param.passing).collect(),
            },
        );
    }

    for (index, module) in &modules {
        for declaration in &module.declarations {
            match declaration {
                Declaration::Var(vars) => {
                    for var in vars {
                        let resolved = check
                            .types
                            .get(&var.span)
                            .copied()
                            .map(Ok)
                            .unwrap_or_else(|| resolve_mode(&var.mode, module_modes, *index))?;
                        let ty = llvm_type(&resolved, modes)?;
                        globals.insert(
                            (*index, var.name.clone()),
                            Global {
                                symbol: global_name(*index, &var.name),
                                ty,
                                bound: bound_info(&resolved),
                            },
                        );
                    }
                }
                Declaration::Proc(proc_def) => {
                    procs.insert(
                        (*index, proc_def.name.clone()),
                        proc_signature(*index, proc_def, modes, module_modes, Some(check))?,
                    );
                }
                _ => {}
            }
        }
    }

    let mut struct_ids = HashSet::new();
    for (index, module) in &modules {
        collect_decl_types(
            &module.declarations,
            *index,
            module_modes,
            modes,
            &mut struct_ids,
        )?;
        if let Some(body) = lowered.bodies.get(module.span) {
            collect_stmt_types(&body, *index, module_modes, modes, &mut struct_ids)?;
        }
        for declaration in &module.declarations {
            if let Declaration::Proc(proc_def) = declaration {
                for param in &proc_def.params {
                    collect_type(
                        &resolve_mode(&param.mode, module_modes, *index)?,
                        modes,
                        &mut struct_ids,
                    )?;
                }
                if let Some(mode) = &proc_def.result {
                    collect_type(
                        &resolve_mode(mode, module_modes, *index)?,
                        modes,
                        &mut struct_ids,
                    )?;
                }
                collect_decl_types(
                    &proc_def.declarations,
                    *index,
                    module_modes,
                    modes,
                    &mut struct_ids,
                )?;
                if let Some(body) = lowered.bodies.get(proc_def.span) {
                    collect_stmt_types(&body, *index, module_modes, modes, &mut struct_ids)?;
                }
            }
        }
        for declaration in &module.declarations {
            if let Declaration::Mode(mode_def) = declaration {
                if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body
                {
                    collect_mode_proc_types(
                        declarations,
                        *index,
                        module_modes,
                        modes,
                        &lowered,
                        &mut struct_ids,
                    )?;
                }
            }
        }
    }
    for ty in check.types.values() {
        collect_type(ty, modes, &mut struct_ids)?;
    }
    let mut struct_list = struct_ids.into_iter().collect::<Vec<_>>();
    struct_list.sort_by_key(|id| id.0);
    emit_struct_types(&mut out, modes, &struct_list)?;
    emit_struct_drop_functions(&mut out, modes, &struct_list)?;
    emit_moreta_types(&mut out, modes)?;
    emit_moreta_drop_functions(&mut out, modes)?;
    for (module, name, _def) in &process_list {
        let sig = processes
            .get(&(*module, name.clone()))
            .expect("process signature collected");
        let fields = sig.params.iter().map(|ty| ty.text()).collect::<Vec<_>>();
        out.push_str(&format!(
            "{} = type {{ {} }}\n",
            sig.env_type,
            fields.join(", ")
        ));
    }
    out.push('\n');

    let mut moreta_proc_defs = HashMap::new();
    for mode_def in &program.mode_declarations {
        if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body {
            collect_moreta_proc_defs(declarations, &mut moreta_proc_defs);
        }
    }
    for (_, module) in &modules {
        collect_moreta_proc_defs(&module.declarations, &mut moreta_proc_defs);
    }
    let mut moreta_methods = HashMap::new();
    let mut moreta_sigs = HashMap::new();
    for (index, moreta) in modes.moretas.iter().enumerate() {
        if !matches!(
            moreta.kind,
            crate::ast::MoretaKind::Module
                | crate::ast::MoretaKind::Region
                | crate::ast::MoretaKind::Task
        ) {
            continue;
        }
        for component in &moreta.components {
            let crate::modes::MoretaComponent::Proc {
                name,
                span,
                signature,
                ..
            } = component
            else {
                continue;
            };
            moreta_methods.insert(*span, format!("@moreta_{}_{}", index, ident(name)));
            let params = signature
                .params
                .iter()
                .map(|ty| llvm_type(ty, modes))
                .collect::<Result<Vec<_>, _>>()?;
            let result = signature
                .result
                .as_ref()
                .map(|ty| llvm_type(ty, modes))
                .transpose()?;
            moreta_sigs.insert(
                *span,
                ProcSig {
                    symbol: format!("@moreta_{}_{}", index, ident(name)),
                    params,
                    result,
                },
            );
        }
    }

    let mut moreta_defs = HashMap::new();
    for (index, module) in &modules {
        collect_mode_defs(&module.declarations, *index, &mut moreta_defs);
    }
    let mut moreta_inits = HashMap::new();
    for (index, moreta) in modes.moretas.iter().enumerate() {
        if !matches!(
            moreta.kind,
            crate::ast::MoretaKind::Module
                | crate::ast::MoretaKind::Region
                | crate::ast::MoretaKind::Task
        ) {
            continue;
        }
        let id = crate::types::MoretaId(index);
        for component in &moreta.components {
            let crate::modes::MoretaComponent::Var { name, .. } = component else {
                continue;
            };
            if let Some(expr) = moreta_init_expr(id, name, &moreta_defs, &modes.moretas, 0) {
                moreta_inits.insert((id, name.clone()), expr);
            }
        }
    }

    let mut moreta_invariants = HashMap::new();
    for (index, moreta) in modes.moretas.iter().enumerate() {
        if !matches!(
            moreta.kind,
            crate::ast::MoretaKind::Module
                | crate::ast::MoretaKind::Region
                | crate::ast::MoretaKind::Task
        ) {
            continue;
        }
        if let Some(def) = moreta_defs.get(&(moreta.module, moreta.name.clone())) {
            if let crate::ast::ModeDefinitionBody::Moreta {
                invariant: Some(invariant),
                ..
            } = &def.body
            {
                moreta_invariants.insert(crate::types::MoretaId(index), invariant.clone());
            }
        }
    }

    for symbol in signals.values() {
        out.push_str(&format!(
            "{} = internal global %ZSignal zeroinitializer\n",
            symbol
        ));
    }
    out.push('\n');

    let mut task_calls = HashMap::new();
    for (index, moreta) in modes.moretas.iter().enumerate() {
        if moreta.kind != crate::ast::MoretaKind::Task {
            continue;
        }
        let id = crate::types::MoretaId(index);
        for component in &moreta.components {
            let crate::modes::MoretaComponent::Proc { name, span, .. } = component else {
                continue;
            };
            let Some(sig) = moreta_sigs.get(span) else {
                continue;
            };
            task_calls.insert(
                (id, name.clone()),
                TaskCallSig {
                    symbol: format!("@task_{}_{}", index, ident(name)),
                    env_type: format!("%task_env.{}.{}", index, ident(name)),
                    params: sig.params.clone(),
                },
            );
        }
    }

    for sig in task_calls.values() {
        let mut fields = vec!["ptr".to_owned()];
        fields.extend(sig.params.iter().map(|ty| ty.text()));
        out.push_str(&format!(
            "{} = type {{ {} }}\n",
            sig.env_type,
            fields.join(", ")
        ));
    }
    out.push('\n');

    let mut strings = Vec::new();
    for (index, module) in &modules {
        for declaration in &module.declarations {
            if let Declaration::Var(vars) = declaration {
                for var in vars {
                    let global = globals
                        .get(&(*index, var.name.clone()))
                        .expect("global collected");
                    if global.ty == LlvmType::Ptr {
                        out.push_str(&format!(
                            "{} = internal global ptr @str_empty\n",
                            global.symbol
                        ));
                    } else {
                        out.push_str(&format!(
                            "{} = internal global {} zeroinitializer\n",
                            global.symbol,
                            global.ty.text()
                        ));
                    }
                }
            }
        }
    }
    out.push('\n');

    let mut undefined_globals = HashSet::new();
    for (index, module) in &modules {
        for declaration in &module.declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                let resolved = check
                    .types
                    .get(&var.span)
                    .copied()
                    .map(Ok)
                    .unwrap_or_else(|| resolve_mode(&var.mode, module_modes, *index))?;
                if matches!(resolved, Type::Struct(_))
                    && var.init.is_none()
                    && !lowered
                        .bodies
                        .values()
                        .any(|body| stmts_assign_name(body.as_slice(), &var.name))
                    && !lowered.exprs.values().any(|expr| {
                        matches!(
                            expr.as_ref(),
                            ir::Expr::AddressOf { target, .. }
                                if assign_target_name(target) == Some(var.name.as_str())
                        )
                    })
                {
                    undefined_globals.insert((*index, var.name.clone()));
                }
            }
        }
    }

    let mut missing_outs = HashMap::new();
    for (index, module) in &modules {
        for declaration in &module.declarations {
            let Declaration::Proc(proc_def) = declaration else {
                continue;
            };
            let Some(body) = lowered.bodies.get(proc_def.span) else {
                continue;
            };
            let missing = proc_def
                .params
                .iter()
                .filter(|param| param.passing == Passing::Out)
                .filter(|param| !stmts_assign_name(body.as_slice(), &param.name))
                .map(|param| param.name.clone())
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                missing_outs.insert((*index, proc_def.name.clone()), missing);
            }
        }
    }

    for (index, module) in &modules {
        for declaration in &module.declarations {
            if let Declaration::Proc(proc_def) = declaration {
                let mut generator = Generator {
                    check,
                    lowered: &lowered,
                    modes,
                    module_modes,
                    profile,
                    module: *index,
                    globals: &globals,
                    procs: &procs,
                    processes: &processes,
                    signals: &signals,
                    signal_types: &signal_types,
                    buffers: &buffers,
                    buffer_types: &buffer_types,
                    in_process: false,
                    moreta_methods: &moreta_methods,
                    task_calls: &task_calls,
                    missing_outs: &missing_outs,
                    undefined_globals: &undefined_globals,
                    moreta_sigs: &moreta_sigs,
                    self_symbol: None,
                    self_mode: None,
                    method_lock: None,
                    moreta_inits: &moreta_inits,
                    moreta_invariants: &moreta_invariants,
                    body: String::new(),
                    scopes: vec![HashMap::new()],
                    result: None,
                    return_label: String::new(),
                    terminated: false,
                    temp: 0,
                    label: 0,
                    strings: &mut strings,
                    break_labels: Vec::new(),
                    labels: Vec::new(),
                    function_cleanup: None,
                    scope_cleanup: Vec::new(),
                    handler_states: HashMap::new(),
                    entry_handler: None,
                    int_kinds: HashMap::new(),
                    range_bounds: HashMap::new(),
                    result_kind: None,
                };
                let function = generator.procedure(proc_def, module)?;
                out.push_str(&function);
                out.push('\n');
            }
        }
    }

    for (index, moreta) in modes.moretas.iter().enumerate() {
        if !matches!(
            moreta.kind,
            crate::ast::MoretaKind::Module
                | crate::ast::MoretaKind::Region
                | crate::ast::MoretaKind::Task
        ) {
            continue;
        }
        let id = crate::types::MoretaId(index);
        for component in &moreta.components {
            let crate::modes::MoretaComponent::Proc { name, span, .. } = component else {
                continue;
            };
            let Some(proc_def) = moreta_proc_defs.get(span) else {
                continue;
            };
            let mut generator = Generator {
                check,
                lowered: &lowered,
                modes,
                module_modes,
                profile,
                module: moreta.module,
                globals: &globals,
                procs: &procs,
                processes: &processes,
                signals: &signals,
                signal_types: &signal_types,
                buffers: &buffers,
                buffer_types: &buffer_types,
                in_process: false,
                moreta_methods: &moreta_methods,
                task_calls: &task_calls,
                missing_outs: &missing_outs,
                undefined_globals: &undefined_globals,
                moreta_sigs: &moreta_sigs,
                self_symbol: None,
                self_mode: None,
                method_lock: None,
                moreta_inits: &moreta_inits,
                moreta_invariants: &moreta_invariants,
                body: String::new(),
                scopes: vec![HashMap::new()],
                result: None,
                return_label: String::new(),
                terminated: false,
                temp: 0,
                label: 0,
                strings: &mut strings,
                break_labels: Vec::new(),
                labels: Vec::new(),
                function_cleanup: None,
                scope_cleanup: Vec::new(),
                handler_states: HashMap::new(),
                entry_handler: None,
                int_kinds: HashMap::new(),
                range_bounds: HashMap::new(),
                result_kind: None,
            };
            let function = generator.moreta_method(id, proc_def, name)?;
            out.push_str(&function);
            out.push('\n');
        }
    }

    for (module, name, process) in &process_list {
        let sig = processes
            .get(&(*module, name.clone()))
            .expect("process signature collected")
            .clone();
        let mut generator = Generator {
            check,
            lowered: &lowered,
            modes,
            module_modes,
            profile,
            module: *module,
            globals: &globals,
            procs: &procs,
            processes: &processes,
            signals: &signals,
            signal_types: &signal_types,
            buffers: &buffers,
            buffer_types: &buffer_types,
            in_process: false,
            moreta_methods: &moreta_methods,
            task_calls: &task_calls,
            missing_outs: &missing_outs,
            undefined_globals: &undefined_globals,
            moreta_sigs: &moreta_sigs,
            self_symbol: None,
            self_mode: None,
            method_lock: None,
            moreta_inits: &moreta_inits,
            moreta_invariants: &moreta_invariants,
            body: String::new(),
            scopes: vec![HashMap::new()],
            result: None,
            return_label: String::new(),
            terminated: false,
            temp: 0,
            label: 0,
            strings: &mut strings,
            break_labels: Vec::new(),
            labels: Vec::new(),
            function_cleanup: None,
            scope_cleanup: Vec::new(),
            handler_states: HashMap::new(),
            entry_handler: None,
            int_kinds: HashMap::new(),
            range_bounds: HashMap::new(),
            result_kind: None,
        };
        let function = generator.process_function(*module, process, &sig)?;
        out.push_str(&function);
        out.push('\n');
    }

    for ((mode, name), sig) in &task_calls {
        out.push_str(&format!(
            "define internal void {}(ptr %env) {{\nentry:\n",
            sig.symbol
        ));
        out.push_str("  %task_self = load ptr, ptr %env\n");
        let mut arguments = vec!["ptr %task_self".to_owned()];
        for (index, ty) in sig.params.iter().enumerate() {
            let field = format!("%task_arg_{index}_field");
            out.push_str(&format!(
                "  {} = getelementptr {}, ptr %env, i32 0, i32 {}\n",
                field,
                sig.env_type,
                index + 1
            ));
            let value = format!("%task_arg_{index}");
            out.push_str(&format!(
                "  {} = load {}, ptr {}\n",
                value,
                ty.text(),
                field
            ));
            arguments.push(format!("{} {}", ty.text(), value));
        }
        out.push_str(&format!(
            "  call void @moreta_{}_{}({})\n",
            mode.0,
            ident(name),
            arguments.join(", ")
        ));
        out.push_str("  ret void\n}\n\n");
    }

    for (index, module) in &modules {
        let mut generator = Generator {
            check,
            lowered: &lowered,
            modes,
            module_modes,
            profile,
            module: *index,
            globals: &globals,
            procs: &procs,
            processes: &processes,
            signals: &signals,
            signal_types: &signal_types,
            buffers: &buffers,
            buffer_types: &buffer_types,
            in_process: false,
            moreta_methods: &moreta_methods,
            task_calls: &task_calls,
            missing_outs: &missing_outs,
            undefined_globals: &undefined_globals,
            moreta_sigs: &moreta_sigs,
            self_symbol: None,
            self_mode: None,
            method_lock: None,
            moreta_inits: &moreta_inits,
            moreta_invariants: &moreta_invariants,
            body: String::new(),
            scopes: vec![HashMap::new()],
            result: None,
            return_label: String::new(),
            terminated: false,
            temp: 0,
            label: 0,
            strings: &mut strings,
            break_labels: Vec::new(),
            labels: Vec::new(),
            function_cleanup: None,
            scope_cleanup: Vec::new(),
            handler_states: HashMap::new(),
            entry_handler: None,
            int_kinds: HashMap::new(),
            range_bounds: HashMap::new(),
            result_kind: None,
        };
        let run = generator.module_run(module)?;
        out.push_str(&run);
        out.push('\n');
    }

    let rc_env = format!("@str_{}", strings.len());
    strings.push((rc_env.clone(), "Z200C_RC_STATS".to_owned()));
    let rc_fmt = format!("@str_{}", strings.len());
    strings.push((rc_fmt.clone(), "live-payloads: %zu\n".to_owned()));

    out.push_str("define i32 @main() {\nentry:\n");
    out.push_str("  call void @z_runtime_init()\n");
    if modules.is_empty() {
        out.push_str("  call void @z_runtime_shutdown()\n");
    } else {
        out.push_str("  br label %module_run_0\n");
        for (position, (index, _)) in modules.iter().enumerate() {
            out.push_str(&format!("module_run_{position}:\n"));
            out.push_str(&format!("  call void @run_module_{index}()\n"));
            let terminated = format!("%runtime_terminated_{position}");
            out.push_str(&format!(
                "  {} = call i32 @z_runtime_terminated_flag()\n",
                terminated
            ));
            let stop = format!("%runtime_stop_{position}");
            out.push_str(&format!("  {} = icmp ne i32 {}, 0\n", stop, terminated));
            let next = if position + 1 < modules.len() {
                format!("module_run_{}", position + 1)
            } else {
                "after_modules".to_owned()
            };
            out.push_str(&format!(
                "  br i1 {}, label %after_modules, label %{}\n",
                stop, next
            ));
        }
        out.push_str("after_modules:\n");
        out.push_str("  call void @z_runtime_shutdown()\n");
    }
    for (index, module) in &modules {
        for declaration in &module.declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                let Some(global) = globals.get(&(*index, var.name.clone())) else {
                    continue;
                };
                if global.ty == LlvmType::Ptr {
                    let tmp = format!("%drop_g_{}_{}", index, ident(&var.name));
                    out.push_str(&format!("  {} = load ptr, ptr {}\n", tmp, global.symbol));
                    out.push_str(&format!("  call void @z_string_drop(ptr {})\n", tmp));
                } else if matches!(global.ty, LlvmType::Text { .. }) {
                    out.push_str(&format!(
                        "  call void @z_text_drop(ptr {})\n",
                        global.symbol
                    ));
                } else if matches!(global.ty, LlvmType::PowerSet) {
                    out.push_str(&format!("  call void @z_ps_drop(ptr {})\n", global.symbol));
                } else if global.ty == LlvmType::Association {
                    out.push_str(&format!(
                        "  call void @z_association_drop(ptr {})\n",
                        global.symbol
                    ));
                } else if let LlvmType::Moreta(id) = global.ty {
                    if modes.get_moreta(id).components.iter().any(|component| {
                        matches!(
                            component,
                            crate::modes::MoretaComponent::Proc {
                                destructor: true,
                                ..
                            }
                        )
                    }) {
                        out.push_str(&format!(
                            "  call void @z200_dest_moreta_{}(ptr {})\n",
                            id.0, global.symbol
                        ));
                    } else {
                        out.push_str(&format!(
                            "  call void @z200_drop_moreta_{}(ptr {})\n",
                            id.0, global.symbol
                        ));
                    }
                } else if matches!(global.ty, LlvmType::Access { .. }) {
                    out.push_str(&format!(
                        "  call void @z_access_drop(ptr {})\n",
                        global.symbol
                    ));
                } else if let Some((ArrayElement::PowerSet, len)) = global.ty.array_parts() {
                    for position in 0..len {
                        let slot = format!("%drop_ps_{}_{}_{}", index, ident(&var.name), position);
                        out.push_str(&format!(
                            "  {} = getelementptr [{} x %ZPowerSet], ptr {}, i64 0, i64 {}\n",
                            slot, len, global.symbol, position
                        ));
                        out.push_str(&format!("  call void @z_ps_drop_slot(ptr {})\n", slot));
                    }
                } else if let Some((ArrayElement::Ptr, len)) = global.ty.array_parts() {
                    for position in 0..len {
                        let slot = format!("%drop_ga_{}_{}_{}", index, ident(&var.name), position);
                        let value =
                            format!("%drop_gav_{}_{}_{}", index, ident(&var.name), position);
                        out.push_str(&format!(
                            "  {} = getelementptr [{} x ptr], ptr {}, i64 0, i64 {}\n",
                            slot, len, global.symbol, position
                        ));
                        out.push_str(&format!("  {} = load ptr, ptr {}\n", value, slot));
                        out.push_str(&format!("  call void @z_string_drop(ptr {})\n", value));
                    }
                } else if let Some((ArrayElement::Struct(id), len)) = global.ty.array_parts() {
                    if llvm_type_owns(LlvmType::Struct(id), modes)? {
                        for position in 0..len {
                            let slot =
                                format!("%drop_gs_{}_{}_{}", index, ident(&var.name), position);
                            out.push_str(&format!(
                                "  {} = getelementptr [{} x %struct.{}], ptr {}, i64 0, i64 {}\n",
                                slot, len, id.0, global.symbol, position
                            ));
                            out.push_str(&format!(
                                "  call void @z200_drop_struct_{}(ptr {})\n",
                                id.0, slot
                            ));
                        }
                    }
                } else if matches!(global.ty, LlvmType::Struct(_))
                    && llvm_type_owns(global.ty, modes)?
                {
                    let LlvmType::Struct(id) = global.ty else {
                        unreachable!();
                    };
                    out.push_str(&format!(
                        "  call void @z200_drop_struct_{}(ptr {})\n",
                        id.0, global.symbol
                    ));
                }
            }
        }
    }
    out.push_str(&format!("  %rc_env = call ptr @getenv(ptr {rc_env})\n"));
    out.push_str("  %rc_is_null = icmp eq ptr %rc_env, null\n");
    out.push_str("  br i1 %rc_is_null, label %rc_done, label %rc_print\n");
    out.push_str("rc_print:\n");
    out.push_str("  %rc_live = call i64 @z_rc_live_count()\n");
    out.push_str(&format!(
        "  call i32 (ptr, ...) @printf(ptr {rc_fmt}, i64 %rc_live)\n"
    ));
    out.push_str("  br label %rc_done\n");
    out.push_str("rc_done:\n  ret i32 0\n}\n\n");

    for (name, value) in &strings {
        let bytes = value
            .as_bytes()
            .iter()
            .map(|byte| format!("\\{:02X}", byte))
            .collect::<String>();
        out.push_str(&format!(
            "{} = private unnamed_addr constant [{} x i8] c\"{}\\00\"\n",
            name,
            value.len() + 1,
            bytes
        ));
    }
    Ok(out)
}

fn collect_type(ty: &Type, modes: &ModeTable, out: &mut HashSet<ModeId>) -> Result<(), String> {
    match ty {
        Type::Struct(id) => {
            if !out.insert(*id) {
                return Ok(());
            }
            let fields = modes
                .get(*id)
                .fields
                .iter()
                .map(|field| field.ty)
                .collect::<Vec<_>>();
            for field in fields {
                collect_type(&field, modes, out)?;
            }
        }
        Type::Array(array) => collect_type(&array.element.ty(), modes, out)?,
        Type::MultiArray(array) => collect_type(&array.element.ty(), modes, out)?,
        Type::Ref(target) => collect_type(&target.ty(), modes, out)?,
        Type::Moreta(id) => {
            for component in &modes.get_moreta(*id).components {
                if let crate::modes::MoretaComponent::Var { ty, .. } = component {
                    collect_type(ty, modes, out)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn collect_decl_types(
    declarations: &[Declaration],
    module: usize,
    module_modes: &[HashMap<String, Type>],
    modes: &ModeTable,
    out: &mut HashSet<ModeId>,
) -> Result<(), String> {
    for declaration in declarations {
        if let Declaration::Var(vars) = declaration {
            for var in vars {
                collect_type(&resolve_mode(&var.mode, module_modes, module)?, modes, out)?;
            }
        }
    }
    Ok(())
}

fn collect_stmt_types(
    stmts: &[Stmt],
    module: usize,
    module_modes: &[HashMap<String, Type>],
    modes: &ModeTable,
    out: &mut HashSet<ModeId>,
) -> Result<(), String> {
    for stmt in stmts {
        match stmt {
            Stmt::Begin {
                declarations,
                actions,
                ..
            } => {
                collect_decl_types(declarations, module, module_modes, modes, out)?;
                collect_stmt_types(actions, module, module_modes, modes, out)?;
            }
            Stmt::If {
                branches,
                else_actions,
                ..
            } => {
                for branch in branches {
                    collect_stmt_types(&branch.body, module, module_modes, modes, out)?;
                }
                if let Some(actions) = else_actions {
                    collect_stmt_types(actions, module, module_modes, modes, out)?;
                }
            }
            Stmt::Do { body, .. } => {
                collect_stmt_types(body, module, module_modes, modes, out)?;
            }
            Stmt::Case {
                alternatives,
                else_actions,
                ..
            } => {
                for alternative in alternatives {
                    collect_stmt_types(&alternative.body, module, module_modes, modes, out)?;
                }
                if let Some(actions) = else_actions {
                    collect_stmt_types(actions, module, module_modes, modes, out)?;
                }
            }
            Stmt::Labelled { action, .. } => {
                collect_stmt_types(
                    std::slice::from_ref(action.as_ref()),
                    module,
                    module_modes,
                    modes,
                    out,
                )?;
            }
            Stmt::Handled { action, .. } => {
                collect_stmt_types(
                    std::slice::from_ref(action.as_ref()),
                    module,
                    module_modes,
                    modes,
                    out,
                )?;
            }
            Stmt::Module {
                declarations,
                actions,
                ..
            } => {
                collect_decl_types(declarations, module, module_modes, modes, out)?;
                collect_stmt_types(actions, module, module_modes, modes, out)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn collect_timing_spans(stmts: &[Stmt], out: &mut Vec<crate::lexer::Span>) {
    for stmt in stmts {
        match stmt {
            Stmt::Timing {
                body,
                timeout,
                span,
                ..
            } => {
                out.push(*span);
                collect_timing_spans(body, out);
                collect_timing_spans(timeout, out);
            }
            Stmt::Cycle { body, .. } => collect_timing_spans(body, out),
            Stmt::Begin { actions, .. } => collect_timing_spans(actions, out),
            Stmt::If {
                branches,
                else_actions,
                ..
            } => {
                for branch in branches {
                    collect_timing_spans(&branch.body, out);
                }
                if let Some(actions) = else_actions {
                    collect_timing_spans(actions, out);
                }
            }
            Stmt::Do { body, .. } => collect_timing_spans(body, out),
            Stmt::Case {
                alternatives,
                else_actions,
                ..
            } => {
                for alternative in alternatives {
                    collect_timing_spans(&alternative.body, out);
                }
                if let Some(actions) = else_actions {
                    collect_timing_spans(actions, out);
                }
            }
            Stmt::Labelled { action, .. } | Stmt::Handled { action, .. } => {
                collect_timing_spans(std::slice::from_ref(action.as_ref()), out);
            }
            Stmt::Module { actions, .. } => collect_timing_spans(actions, out),
            _ => {}
        }
    }
}

/// The body table keys a handled `BEGIN` block by the block span, not by the
/// `Handled` wrapper span.
fn handler_key(stmt: &Stmt, span: crate::lexer::Span) -> crate::lexer::Span {
    match stmt {
        Stmt::Begin { span, .. } => *span,
        _ => span,
    }
}

fn collect_handler_spans(stmts: &[Stmt], out: &mut Vec<crate::lexer::Span>) {
    for stmt in stmts {
        match stmt {
            Stmt::Begin { actions, .. } => collect_handler_spans(actions, out),
            Stmt::If {
                branches,
                else_actions,
                ..
            } => {
                for branch in branches {
                    collect_handler_spans(&branch.body, out);
                }
                if let Some(actions) = else_actions {
                    collect_handler_spans(actions, out);
                }
            }
            Stmt::Do { body, .. } => collect_handler_spans(body, out),
            Stmt::Case {
                alternatives,
                else_actions,
                ..
            } => {
                for alternative in alternatives {
                    collect_handler_spans(&alternative.body, out);
                }
                if let Some(actions) = else_actions {
                    collect_handler_spans(actions, out);
                }
            }
            Stmt::Labelled { action, .. } => {
                collect_handler_spans(std::slice::from_ref(action.as_ref()), out);
            }
            Stmt::Handled { action, span } => {
                out.push(handler_key(action, *span));
                collect_handler_spans(std::slice::from_ref(action.as_ref()), out);
            }
            Stmt::Timing {
                body,
                timeout,
                span,
                ..
            } => {
                out.push(*span);
                collect_handler_spans(body, out);
                collect_handler_spans(timeout, out);
            }
            Stmt::Cycle { body, .. } => collect_handler_spans(body, out),
            Stmt::Module { actions, .. } => collect_handler_spans(actions, out),
            _ => {}
        }
    }
}

fn collect_mode_defs(
    declarations: &[Declaration],
    module: usize,
    out: &mut HashMap<(usize, String), crate::ast::ModeDefinition>,
) {
    for declaration in declarations {
        if let Declaration::Mode(mode_def) = declaration {
            out.insert((module, mode_def.name.clone()), mode_def.clone());
            if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body {
                collect_mode_defs(declarations, module, out);
            }
        }
    }
}

fn moreta_init_expr(
    id: crate::types::MoretaId,
    component: &str,
    defs: &HashMap<(usize, String), crate::ast::ModeDefinition>,
    modes: &[crate::modes::MoretaMode],
    depth: usize,
) -> Option<crate::ast::Expr> {
    if depth > 32 {
        return None;
    }
    let moreta = &modes[id.0];
    if let Some(def) = defs.get(&(moreta.module, moreta.name.clone())) {
        if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &def.body {
            for declaration in declarations {
                if let Declaration::Var(vars) = declaration {
                    for var in vars {
                        if var.name == component {
                            if let Some(init) = &var.init {
                                return Some(init.value.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    for base in &moreta.bases {
        if let Some(expr) = moreta_init_expr(*base, component, defs, modes, depth + 1) {
            return Some(expr);
        }
    }
    None
}

fn collect_mode_defs_ast<'a>(
    declarations: &'a [Declaration],
    out: &mut Vec<&'a crate::ast::ModeDefinition>,
) {
    for declaration in declarations {
        if let Declaration::Mode(mode_def) = declaration {
            out.push(mode_def);
            if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body {
                collect_mode_defs_ast(declarations, out);
            }
        }
    }
}

fn assign_target_name(target: &ir::AssignTarget) -> Option<&str> {
    match target {
        ir::AssignTarget::Var(name) => Some(name),
        ir::AssignTarget::Field { root, .. } => Some(root),
        ir::AssignTarget::Index { name, .. }
        | ir::AssignTarget::Slice { name, .. }
        | ir::AssignTarget::SliceDynamic { name, .. }
        | ir::AssignTarget::MultiSlice { name, .. } => Some(name),
        _ => None,
    }
}

fn stmts_assign_name(stmts: &[Stmt], name: &str) -> bool {
    stmts.iter().any(|stmt| match stmt {
        Stmt::Assign { target, .. } => assign_target_name(target) == Some(name),
        Stmt::If {
            branches,
            else_actions,
            ..
        } => {
            branches
                .iter()
                .any(|branch| stmts_assign_name(&branch.body, name))
                || else_actions
                    .as_ref()
                    .is_some_and(|actions| stmts_assign_name(actions, name))
        }
        Stmt::Do { body, .. } => stmts_assign_name(body, name),
        Stmt::Case {
            alternatives,
            else_actions,
            ..
        } => {
            alternatives
                .iter()
                .any(|alternative| stmts_assign_name(&alternative.body, name))
                || else_actions
                    .as_ref()
                    .is_some_and(|actions| stmts_assign_name(actions, name))
        }
        Stmt::Timing { body, timeout, .. } => {
            stmts_assign_name(body, name) || stmts_assign_name(timeout, name)
        }
        Stmt::Cycle { body, .. } => stmts_assign_name(body, name),
        Stmt::Labelled { action, .. } => stmts_assign_name(std::slice::from_ref(action), name),
        Stmt::Begin { actions, .. } | Stmt::Module { actions, .. } => {
            stmts_assign_name(actions, name)
        }
        Stmt::Handled { action, .. } => stmts_assign_name(std::slice::from_ref(action), name),
        Stmt::ReceiveCase {
            alternatives,
            else_actions,
            ..
        } => {
            alternatives
                .iter()
                .any(|alternative| stmts_assign_name(&alternative.actions, name))
                || else_actions
                    .as_ref()
                    .is_some_and(|actions| stmts_assign_name(actions, name))
        }
        Stmt::DelayCase { alternatives, .. } => alternatives
            .iter()
            .any(|alternative| stmts_assign_name(&alternative.actions, name)),
        _ => false,
    })
}

fn collect_mode_proc_types(
    declarations: &[Declaration],
    module: usize,
    module_modes: &[HashMap<String, Type>],
    modes: &ModeTable,
    lowered: &Lowered,
    out: &mut HashSet<ModeId>,
) -> Result<(), String> {
    for declaration in declarations {
        match declaration {
            Declaration::Proc(proc_def) => {
                for param in &proc_def.params {
                    collect_type(
                        &resolve_mode(&param.mode, module_modes, module)?,
                        modes,
                        out,
                    )?;
                }
                if let Some(mode) = &proc_def.result {
                    collect_type(&resolve_mode(mode, module_modes, module)?, modes, out)?;
                }
                collect_decl_types(&proc_def.declarations, module, module_modes, modes, out)?;
                if let Some(body) = lowered.bodies.get(proc_def.span) {
                    collect_stmt_types(&body, module, module_modes, modes, out)?;
                }
            }
            Declaration::Mode(mode_def) => {
                if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body
                {
                    collect_mode_proc_types(
                        declarations,
                        module,
                        module_modes,
                        modes,
                        lowered,
                        out,
                    )?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn collect_process_defs(
    declarations: &[Declaration],
    module: usize,
    out: &mut HashMap<(usize, String), crate::ast::ProcessDef>,
) {
    for declaration in declarations {
        if let Declaration::Process(process) = declaration {
            out.insert((module, process.name.clone()), process.clone());
        }
    }
}

fn collect_moreta_proc_defs(
    declarations: &[Declaration],
    out: &mut HashMap<crate::lexer::Span, ProcDef>,
) {
    for declaration in declarations {
        match declaration {
            Declaration::Mode(mode_def) => {
                if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body
                {
                    collect_moreta_proc_defs(declarations, out);
                }
            }
            Declaration::Proc(proc_def) => {
                out.insert(proc_def.span, proc_def.clone());
            }
            Declaration::Process(process_def) => {
                collect_moreta_proc_defs(&process_def.declarations, out);
            }
            _ => {}
        }
    }
}

fn emit_struct_types(out: &mut String, modes: &ModeTable, ids: &[ModeId]) -> Result<(), String> {
    fn visit(
        id: ModeId,
        modes: &ModeTable,
        done: &mut HashSet<ModeId>,
        visiting: &mut HashSet<ModeId>,
        out: &mut String,
    ) -> Result<(), String> {
        if done.contains(&id) {
            return Ok(());
        }
        if !visiting.insert(id) {
            return Err(format!(
                "llvm backend: recursive structure mode `{}` is not supported",
                modes.get(id).name
            ));
        }
        let fields = modes.get(id).fields.clone();
        for field in &fields {
            if let Type::Struct(dependency) = field.ty {
                visit(dependency, modes, done, visiting, out)?;
            }
        }
        let fields = fields
            .iter()
            .map(|field| llvm_type(&field.ty, modes).map(|ty| ty.text()))
            .collect::<Result<Vec<_>, _>>()?;
        out.push_str(&format!(
            "%struct.{} = type {{ {} }}\n",
            id.0,
            fields.join(", ")
        ));
        visiting.remove(&id);
        done.insert(id);
        Ok(())
    }

    let mut done = HashSet::new();
    for id in ids {
        visit(*id, modes, &mut done, &mut HashSet::new(), out)?;
    }
    out.push('\n');
    Ok(())
}

fn llvm_type_owns(ty: LlvmType, modes: &ModeTable) -> Result<bool, String> {
    match ty {
        LlvmType::Ptr
        | LlvmType::Text { .. }
        | LlvmType::PowerSet
        | LlvmType::Association
        | LlvmType::Access { .. } => Ok(true),
        LlvmType::Struct(id) => {
            for field in &modes.get(id).fields {
                let field_ty = llvm_type(&field.ty, modes)?;
                if llvm_type_owns(field_ty, modes)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        LlvmType::Array(element, _) => array_element_owns(element, modes),
        _ => Ok(false),
    }
}

fn array_element_owns(element: ArrayElement, modes: &ModeTable) -> Result<bool, String> {
    match element {
        ArrayElement::Ptr | ArrayElement::PowerSet => Ok(true),
        ArrayElement::Struct(id) => llvm_type_owns(LlvmType::Struct(id), modes),
        _ => Ok(false),
    }
}

fn moreta_var_components(id: crate::types::MoretaId, modes: &ModeTable) -> Vec<(String, Type)> {
    modes
        .get_moreta(id)
        .components
        .iter()
        .filter_map(|component| match component {
            crate::modes::MoretaComponent::Var { name, ty, .. } => Some((name.clone(), *ty)),
            _ => None,
        })
        .collect()
}

fn emit_moreta_types(out: &mut String, modes: &ModeTable) -> Result<(), String> {
    for (index, moreta) in modes.moretas.iter().enumerate() {
        if !matches!(
            moreta.kind,
            crate::ast::MoretaKind::Module
                | crate::ast::MoretaKind::Region
                | crate::ast::MoretaKind::Task
        ) {
            continue;
        }
        let fields = moreta_var_components(crate::types::MoretaId(index), modes)
            .iter()
            .map(|(_, ty)| llvm_type(ty, modes).map(|ty| ty.text()))
            .collect::<Result<Vec<_>, _>>()?;
        out.push_str(&format!(
            "%moreta.{} = type {{ {} }}\n",
            index,
            fields.join(", ")
        ));
    }
    out.push('\n');
    Ok(())
}

fn emit_moreta_drop_functions(out: &mut String, modes: &ModeTable) -> Result<(), String> {
    for (index, moreta) in modes.moretas.iter().enumerate() {
        if !matches!(
            moreta.kind,
            crate::ast::MoretaKind::Module
                | crate::ast::MoretaKind::Region
                | crate::ast::MoretaKind::Task
        ) {
            continue;
        }
        let components = moreta_var_components(crate::types::MoretaId(index), modes);
        let owns = components
            .iter()
            .map(|(_, ty)| llvm_type(ty, modes).and_then(|ty| llvm_type_owns(ty, modes)))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .any(|owns| owns);
        let _ = owns;
        out.push_str(&format!(
            "define internal void @z200_drop_moreta_{}(ptr %value) {{\n",
            index
        ));
        if moreta.kind == crate::ast::MoretaKind::Task {
            out.push_str("  call void @z_task_stop(ptr %value)\n");
        }
        for (field_index, (_, ty)) in components.iter().enumerate() {
            let ty = llvm_type(ty, modes)?;
            let pointer = format!("%drop_moreta_field_{field_index}");
            out.push_str(&format!(
                "  {} = getelementptr %moreta.{}, ptr %value, i32 0, i32 {}\n",
                pointer, index, field_index
            ));
            let mut counter = 0usize;
            emit_drop_value(out, &pointer, ty, modes, &mut counter, 1)?;
        }
        out.push_str("  ret void\n}\n\n");
        let destructor = moreta
            .components
            .iter()
            .find_map(|component| match component {
                crate::modes::MoretaComponent::Proc {
                    name,
                    destructor: true,
                    ..
                } => Some(name),
                _ => None,
            });
        if let Some(destructor) = destructor {
            out.push_str(&format!(
                "define internal void @z200_dest_moreta_{}(ptr %value) {{\n",
                index
            ));
            out.push_str(&format!(
                "  call void @moreta_{}_{}(ptr %value)\n",
                index,
                ident(destructor)
            ));
            out.push_str(&format!(
                "  call void @z200_drop_moreta_{}(ptr %value)\n",
                index
            ));
            out.push_str("  ret void\n}\n\n");
        }
    }
    Ok(())
}

fn emit_struct_drop_functions(
    out: &mut String,
    modes: &ModeTable,
    ids: &[ModeId],
) -> Result<(), String> {
    for id in ids {
        if !llvm_type_owns(LlvmType::Struct(*id), modes)? {
            continue;
        }
        out.push_str(&format!(
            "define internal void @z200_drop_struct_{}(ptr %value) {{\n",
            id.0
        ));
        let fields = modes.get(*id).fields.clone();
        for (index, field) in fields.iter().enumerate() {
            let ty = llvm_type(&field.ty, modes)?;
            let pointer = format!("%drop_field_{index}");
            out.push_str(&format!(
                "  {} = getelementptr %struct.{}, ptr %value, i32 0, i32 {}\n",
                pointer, id.0, index
            ));
            let mut counter = 0usize;
            emit_drop_value(out, &pointer, ty, modes, &mut counter, 1)?;
        }
        out.push_str("  ret void\n}\n\n");
    }
    Ok(())
}

fn emit_drop_value(
    out: &mut String,
    pointer: &str,
    ty: LlvmType,
    modes: &ModeTable,
    counter: &mut usize,
    indent: usize,
) -> Result<(), String> {
    let prefix = "  ".repeat(indent);
    match ty {
        LlvmType::Ptr => {
            out.push_str(&format!(
                "{prefix}call void @z_string_drop_slot(ptr {pointer})\n"
            ));
        }
        LlvmType::Text { .. } => {
            out.push_str(&format!(
                "{prefix}call void @z_text_drop_slot(ptr {pointer})\n"
            ));
        }
        LlvmType::PowerSet => {
            out.push_str(&format!(
                "{prefix}call void @z_ps_drop_slot(ptr {pointer})\n"
            ));
        }
        LlvmType::Struct(id) => {
            if llvm_type_owns(ty, modes)? {
                out.push_str(&format!(
                    "{prefix}call void @z200_drop_struct_{}(ptr {pointer})\n",
                    id.0
                ));
            }
        }
        LlvmType::Array(element, len) => {
            if !array_element_owns(element, modes)? {
                return Ok(());
            }
            let id = *counter;
            *counter += 1;
            let limit = format!("%drop_i_{id}");
            let cond = format!("drop_cond_{id}");
            let body = format!("drop_body_{id}");
            let end = format!("drop_end_{id}");
            out.push_str(&format!("{prefix}{limit} = alloca i64\n"));
            out.push_str(&format!("{prefix}store i64 0, ptr {limit}\n"));
            out.push_str(&format!("{prefix}br label %{cond}\n"));
            out.push_str(&format!("{cond}:\n"));
            let current = format!("%drop_cur_{id}");
            out.push_str(&format!("{prefix}{current} = load i64, ptr {limit}\n"));
            let compare = format!("%drop_cmp_{id}");
            out.push_str(&format!(
                "{prefix}{compare} = icmp slt i64 {current}, {len}\n"
            ));
            out.push_str(&format!(
                "{prefix}br i1 {compare}, label %{body}, label %{end}\n"
            ));
            out.push_str(&format!("{body}:\n"));
            let element_pointer = format!("%drop_elem_{id}");
            out.push_str(&format!(
                "{prefix}{element_pointer} = getelementptr [{} x {}], ptr {pointer}, i64 0, i64 {current}\n",
                len,
                element.text()
            ));
            emit_drop_value(
                out,
                &element_pointer,
                element.llvm_type(),
                modes,
                counter,
                indent,
            )?;
            let next = format!("%drop_next_{id}");
            out.push_str(&format!("{prefix}{next} = add i64 {current}, 1\n"));
            out.push_str(&format!("{prefix}store i64 {next}, ptr {limit}\n"));
            out.push_str(&format!("{prefix}br label %{cond}\n"));
            out.push_str(&format!("{end}:\n"));
        }
        _ => {}
    }
    Ok(())
}

fn proc_signature(
    module: usize,
    proc_def: &ProcDef,
    modes: &ModeTable,
    module_modes: &[HashMap<String, Type>],
    check: Option<&CheckResult>,
) -> Result<ProcSig, String> {
    let mut params = Vec::new();
    for param in &proc_def.params {
        let ty = if let Some(ty) = check.and_then(|check| {
            check
                .types
                .get(&param.span)
                .or_else(|| check.types.get(&param.mode.span))
                .copied()
        }) {
            ty
        } else if let Ok(ty) = resolve_mode(&param.mode, module_modes, module) {
            ty
        } else if let Some(ty) = nested_mode_type(modes, &param.mode.name) {
            ty
        } else {
            return Err(format!(
                "llvm backend: unsupported mode `{}`",
                param.mode.name
            ));
        };
        params.push(llvm_type(&ty, modes)?);
    }
    let result = proc_def
        .result
        .as_ref()
        .map(|mode| {
            let ty = if let Some(ty) = check.and_then(|check| check.types.get(&mode.span).copied())
            {
                ty
            } else if let Ok(ty) = resolve_mode(mode, module_modes, module) {
                ty
            } else if let Some(ty) = nested_mode_type(modes, &mode.name) {
                ty
            } else {
                return Err(format!("llvm backend: unsupported mode `{}`", mode.name));
            };
            llvm_type(&ty, modes)
        })
        .transpose()?;
    Ok(ProcSig {
        symbol: proc_name(module, &proc_def.name),
        params,
        result,
    })
}

fn nested_mode_type(modes: &ModeTable, name: &str) -> Option<Type> {
    let leaf = name.rsplit('!').next().unwrap_or(name);
    for moreta in &modes.moretas {
        for component in &moreta.components {
            if let crate::modes::MoretaComponent::Mode {
                name: component_name,
                ty,
                ..
            } = component
            {
                let component_leaf = component_name.rsplit('!').next().unwrap_or(component_name);
                if component_name == name || component_leaf == leaf {
                    return Some(*ty);
                }
            }
        }
    }
    for (index, mode) in modes.modes.iter().enumerate() {
        let mode_leaf = mode.name.rsplit('!').next().unwrap_or(&mode.name);
        if mode.name == name || mode_leaf == leaf {
            return Some(Type::Struct(ModeId(index)));
        }
    }
    for (index, mode) in modes.sets.iter().enumerate() {
        let mode_leaf = mode.name.rsplit('!').next().unwrap_or(&mode.name);
        if mode.name == name || mode_leaf == leaf {
            return Some(Type::Set(crate::types::SetId(index)));
        }
    }
    None
}

fn resolve_mode(
    mode: &ModeRef,
    module_modes: &[HashMap<String, Type>],
    module: usize,
) -> Result<Type, String> {
    let names = module_modes
        .get(module)
        .cloned()
        .or_else(|| module_modes.first().cloned())
        .unwrap_or_default();
    let resolved = crate::types::resolve_mode_ref(mode, &names);
    resolved.ok_or_else(|| format!("llvm backend: unsupported mode `{}`", mode.name))
}

fn llvm_type(ty: &Type, modes: &ModeTable) -> Result<LlvmType, String> {
    match ty {
        Type::Int(_) | Type::IntLiteral | Type::Set(_) => Ok(LlvmType::I64),
        Type::Bool => Ok(LlvmType::I1),
        Type::Char | Type::WChar => Ok(LlvmType::I32),
        Type::Float => Ok(LlvmType::Double),
        Type::String | Type::BoundedString { .. } | Type::WString | Type::WBoundedString { .. } => {
            Ok(LlvmType::Ptr)
        }
        Type::Text {
            length,
            indexed,
            index,
            ..
        } => Ok(LlvmType::Text {
            length: *length,
            indexed: *indexed,
            low: index.map(|index| index.low).unwrap_or(0),
            high: index.map(|index| index.high).unwrap_or(0),
        }),
        Type::PowerSet(_) => Ok(LlvmType::PowerSet),
        Type::Buffer { .. } => Ok(LlvmType::Buffer),
        Type::Instance => Ok(LlvmType::Ref),
        Type::Moreta(id) => Ok(LlvmType::Moreta(*id)),
        Type::Bits | Type::BoundedBits { .. } => Ok(LlvmType::Bits),
        Type::Event { .. } => Ok(LlvmType::Event),
        Type::Association => Ok(LlvmType::Association),
        Type::Access(access) => Ok(LlvmType::Access {
            indexed: access.indexed,
            low: access.index.map(|index| index.low).unwrap_or(0),
            high: access.index.map(|index| index.high).unwrap_or(0),
        }),
        Type::Ref(_) | Type::Row(_) | Type::Ptr => Ok(LlvmType::Ref),
        Type::Null => Ok(LlvmType::Ref),
        Type::Range { low, high } => Ok(LlvmType::Range {
            low: *low,
            high: *high,
        }),
        Type::DynamicArray { element, .. } => {
            let element = llvm_array_element(element.ty(), modes)?;
            Ok(LlvmType::Slice(element))
        }
        Type::Struct(id) => Ok(LlvmType::Struct(*id)),
        Type::Array(array) => {
            let element = llvm_array_element(array.element.ty(), modes)?;
            Ok(LlvmType::Array(element, array_len(array.low, array.high)))
        }
        Type::MultiArray(array) => {
            let element = llvm_array_element(array.element.ty(), modes)?;
            Ok(LlvmType::Array(element, array.total_len().max(0) as usize))
        }
        other => Err(format!(
            "llvm backend: mode `{}` is not supported yet",
            other.describe()
        )),
    }
}

fn llvm_array_element(ty: Type, _modes: &ModeTable) -> Result<ArrayElement, String> {
    match ty {
        Type::Int(_) | Type::IntLiteral | Type::Set(_) => Ok(ArrayElement::I64),
        Type::Bool => Ok(ArrayElement::I1),
        Type::Char | Type::WChar => Ok(ArrayElement::I32),
        Type::Float => Ok(ArrayElement::Double),
        Type::String | Type::BoundedString { .. } | Type::WString | Type::WBoundedString { .. } => {
            Ok(ArrayElement::Ptr)
        }
        Type::Struct(id) => Ok(ArrayElement::Struct(id)),
        Type::PowerSet(_) => Ok(ArrayElement::PowerSet),
        Type::Ref(_) | Type::Row(_) | Type::Ptr => Ok(ArrayElement::Ref),
        Type::Moreta(id) => Ok(ArrayElement::Moreta(id)),
        Type::Bits | Type::BoundedBits { .. } => Ok(ArrayElement::Bits),
        other => Err(format!(
            "llvm backend: array element mode `{}` is not supported yet",
            other.describe()
        )),
    }
}

fn array_len(low: i128, high: i128) -> usize {
    (high - low + 1).max(0) as usize
}

fn global_name(module: usize, name: &str) -> String {
    format!("@m{module}_{}", ident(name))
}

fn proc_name(module: usize, name: &str) -> String {
    format!("@m{module}_p_{}", ident(name))
}

fn ident(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

impl<'a> Generator<'a> {
    fn module_run(&mut self, module: &Module) -> Result<String, String> {
        self.return_label = self.new_label("module_end");
        self.line("entry:");
        let body = self.lowered.bodies.get(module.span).ok_or_else(|| {
            format!(
                "llvm backend: missing body for module `{}`",
                module.span.start
            )
        })?;
        self.register_imported_globals();
        self.prepare_handlers(module.span, body.as_slice())?;
        let cleanup = self.cleanup_mark();
        self.function_cleanup = Some(cleanup.clone());
        self.scope_cleanup.push(cleanup.clone());
        for declaration in &module.declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                let resolved = self
                    .check
                    .types
                    .get(&var.span)
                    .copied()
                    .map(Ok)
                    .unwrap_or_else(|| resolve_mode(&var.mode, self.module_modes, self.module))?;
                if let Type::Int(kind) = resolved {
                    if let Some(global) = self.globals.get(&(self.module, var.name.clone())) {
                        self.int_kinds.insert(global.symbol.clone(), kind);
                    }
                }
            }
        }
        for declaration in &module.declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                if let Some(global) = self.globals.get(&(self.module, var.name.clone())) {
                    let resolved = self
                        .check
                        .types
                        .get(&var.span)
                        .copied()
                        .map(Ok)
                        .unwrap_or_else(|| {
                            resolve_mode(&var.mode, self.module_modes, self.module)
                        })?;
                    if let Type::Event { length } = resolved {
                        let length = length.map(|value| value as i64).unwrap_or(0);
                        let symbol = global.symbol.clone();
                        self.inst(&format!(
                            "call void @z_event_init(ptr {}, i64 {})",
                            symbol, length
                        ));
                    }
                    if let Type::Buffer { length, .. } = resolved {
                        let length = length.map(|value| value as i64).unwrap_or(1);
                        let symbol = global.symbol.clone();
                        self.inst(&format!(
                            "call void @z_buffer_init(ptr {}, i64 {})",
                            symbol, length
                        ));
                    }
                    if let LlvmType::Moreta(id) = global.ty {
                        let symbol = global.symbol.clone();
                        self.initialize_moreta(&symbol, id)?;
                        if let Some(args) = &var.constructor_args {
                            if !args.is_empty() {
                                self.call_moreta_constructor(&symbol, id, args)?;
                            }
                        }
                        self.check_moreta_invariants(&symbol, id)?;
                    }
                }
            }
        }
        for declaration in &module.declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                let Some(init) = &var.init else {
                    continue;
                };
                let global = self
                    .globals
                    .get(&(self.module, var.name.clone()))
                    .ok_or_else(|| format!("llvm backend: unknown global `{}`", var.name))?
                    .clone();
                let expr = self
                    .lowered
                    .exprs
                    .get(init.value.span())
                    .ok_or_else(|| "llvm backend: missing initializer expression".to_owned())?;
                if global.ty.is_array() {
                    self.store_array(&global.symbol, global.ty, &expr)?;
                } else if global.ty == LlvmType::Ptr {
                    let value = self.expr(&expr)?;
                    self.check_bound(&value, global.bound)?;
                    self.string_assign(&global.symbol, &value.repr);
                } else if let LlvmType::Text { length, .. } = global.ty {
                    let value = self.expr(&expr)?;
                    self.check_bound(&value, global.bound)?;
                    let symbol = global.symbol.clone();
                    self.text_assign(&symbol, length, &value)?;
                } else if matches!(global.ty, LlvmType::PowerSet) {
                    let value = self.expr(&expr)?;
                    let symbol = global.symbol.clone();
                    self.ps_assign(&symbol, &value)?;
                } else if global.ty == LlvmType::Association {
                    let value = self.expr(&expr)?;
                    let symbol = global.symbol.clone();
                    self.assoc_assign(&symbol, &value)?;
                } else if matches!(global.ty, LlvmType::Access { .. }) {
                    let value = self.expr(&expr)?;
                    let symbol = global.symbol.clone();
                    self.access_assign(&symbol, &value)?;
                } else if self.type_owns(global.ty)? {
                    let symbol = global.symbol.clone();
                    self.store_owned_value(&symbol, global.ty, &expr)?;
                } else {
                    let value = self.expr(&expr)?;
                    let converted = self.convert(value, global.ty)?;
                    self.check_bound(&converted, global.bound)?;
                    let converted = self.check_int_symbol(&global.symbol.clone(), converted)?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        global.ty.text(),
                        converted.repr,
                        global.symbol
                    ));
                }
            }
        }
        if module.handler.is_some() {
            self.handled(module.span, body.as_slice())?;
        } else {
            self.stmts_with_pump(body.as_slice())?;
        }
        if !self.terminated {
            self.cleanup_run(&cleanup);
            self.br(&self.return_label.clone());
        }
        self.scope_cleanup.clear();
        self.line(&format!("{}:", self.return_label));
        self.restore_entry_handler();
        self.inst("ret void");
        Ok(format!(
            "define internal void @run_module_{}() {{\n{}}}\n",
            self.module, self.body
        ))
    }

    fn commit_moreta_components(
        &mut self,
        mode: crate::types::MoretaId,
        object: &str,
        components: &[(String, usize)],
    ) -> Result<(), String> {
        for (name, index) in components {
            let Some(local) = self.find_local(name) else {
                continue;
            };
            let ty = local.ty;
            if ty.is_array() || matches!(ty, LlvmType::Event | LlvmType::Buffer) {
                continue;
            }
            let field = self.temp("commit_field");
            self.inst(&format!(
                "{} = getelementptr %moreta.{}, ptr {}, i32 0, i32 {}",
                field, mode.0, object, index
            ));
            let loaded = self.temp("commit_value");
            self.inst(&format!(
                "{} = load {}, ptr {}",
                loaded,
                ty.text(),
                local.symbol
            ));
            if ty == LlvmType::Ptr {
                self.string_assign(&field, &loaded);
            } else {
                self.inst(&format!("store {} {}, ptr {}", ty.text(), loaded, field));
            }
        }
        Ok(())
    }

    fn reload_moreta_components(
        &mut self,
        mode: crate::types::MoretaId,
        object: &str,
        components: &[(String, usize)],
    ) -> Result<(), String> {
        for (name, index) in components {
            let Some(local) = self.find_local(name) else {
                continue;
            };
            let ty = local.ty;
            if ty.is_array() || matches!(ty, LlvmType::Event | LlvmType::Buffer) {
                continue;
            }
            let field = self.temp("reload_field");
            self.inst(&format!(
                "{} = getelementptr %moreta.{}, ptr {}, i32 0, i32 {}",
                field, mode.0, object, index
            ));
            let loaded = self.temp("reload_value");
            self.inst(&format!("{} = load {}, ptr {}", loaded, ty.text(), field));
            if ty == LlvmType::Ptr {
                self.inst(&format!(
                    "call void @z_string_assign(ptr {}, ptr {})",
                    local.symbol, loaded
                ));
            } else {
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    ty.text(),
                    loaded,
                    local.symbol
                ));
            }
        }
        Ok(())
    }

    fn moreta_method(
        &mut self,
        id: crate::types::MoretaId,
        proc_def: &ProcDef,
        name: &str,
    ) -> Result<String, String> {
        let sig = self
            .moreta_sigs
            .get(&proc_def.span)
            .cloned()
            .ok_or_else(|| format!("llvm backend: missing method signature for `{name}`"))?;
        self.return_label = self.new_label("ret");
        self.result_kind = match &proc_def.result {
            Some(mode) => {
                let ty = self
                    .check
                    .types
                    .get(&mode.span)
                    .copied()
                    .or_else(|| resolve_mode(mode, self.module_modes, self.module).ok());
                match ty {
                    Some(Type::Int(kind)) => Some(kind),
                    _ => None,
                }
            }
            None => None,
        };
        let mut param_texts = vec!["ptr %self".to_owned()];
        for (param, ty) in proc_def.params.iter().zip(&sig.params) {
            let pointer = ty.is_array()
                || param.passing != Passing::In
                || matches!(ty, LlvmType::PowerSet)
                || (matches!(ty, LlvmType::Struct(_)) && self.type_owns(*ty)?);
            let text = if pointer { "ptr".to_owned() } else { ty.text() };
            param_texts.push(format!("{} %arg_{}", text, ident(&param.name)));
        }
        let pointer_result = match sig.result {
            Some(result) if result.is_array() => true,
            Some(LlvmType::PowerSet) => true,
            Some(result) if matches!(result, LlvmType::Struct(_)) => self.type_owns(result)?,
            _ => false,
        };
        if pointer_result {
            param_texts.insert(1, "ptr %arg_result".to_owned());
        }
        let params = param_texts.join(", ");
        self.self_symbol = Some("%self".to_owned());
        self.self_mode = Some(id);
        self.line("entry:");
        let body = self
            .lowered
            .bodies
            .get(proc_def.span)
            .ok_or_else(|| format!("llvm backend: missing body for method `{name}`"))?;
        self.prepare_handlers(proc_def.span, body.as_slice())?;
        let cleanup = self.cleanup_mark();
        self.function_cleanup = Some(cleanup.clone());
        self.scope_cleanup.push(cleanup.clone());
        if let Some(result_ty) = sig.result {
            if pointer_result {
                self.result = Some(("%arg_result".to_owned(), result_ty));
            } else {
                let symbol = self.temp("result");
                self.inst(&format!("{} = alloca {}", symbol, result_ty.text()));
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    result_ty.text(),
                    zero(result_ty),
                    symbol
                ));
                self.result = Some((symbol, result_ty));
            }
        }
        for (param, ty) in proc_def.params.iter().zip(&sig.params) {
            if ty.is_array()
                || param.passing != Passing::In
                || matches!(ty, LlvmType::PowerSet)
                || (matches!(ty, LlvmType::Struct(_)) && self.type_owns(*ty)?)
            {
                let symbol = format!("%arg_{}", ident(&param.name));
                let param_type = if let Some(ty) = self
                    .check
                    .types
                    .get(&param.span)
                    .or_else(|| self.check.types.get(&param.mode.span))
                    .copied()
                {
                    ty
                } else if let Ok(ty) = resolve_mode(&param.mode, self.module_modes, self.module) {
                    ty
                } else if let Some(ty) = nested_mode_type(self.modes, &param.mode.name) {
                    ty
                } else {
                    Type::IntLiteral
                };
                match param_type {
                    Type::Int(kind) => {
                        self.int_kinds.insert(symbol.clone(), kind);
                    }
                    Type::Range { low, high } => {
                        let low = i64::try_from(low).unwrap_or(i64::MIN);
                        let high = i64::try_from(high).unwrap_or(i64::MAX);
                        self.range_bounds.insert(symbol.clone(), (low, high));
                    }
                    _ => {}
                }
                self.scopes.last_mut().expect("scope").insert(
                    param.name.clone(),
                    Local {
                        symbol,
                        ty: *ty,
                        bound: None,
                    },
                );
                continue;
            }
            let symbol = self.temp(&format!("{}_addr", ident(&param.name)));
            self.inst(&format!("{} = alloca {}", symbol, ty.text()));
            if *ty == LlvmType::Ptr {
                self.inst(&format!("store ptr @str_empty, ptr {}", symbol));
                self.string_assign(&symbol, &format!("%arg_{}", ident(&param.name)));
                self.string_slot_push(&symbol);
            } else {
                let mut value = Value {
                    repr: format!("%arg_{}", ident(&param.name)),
                    ty: *ty,
                };
                let param_type =
                    self.check
                        .types
                        .get(&param.span)
                        .copied()
                        .unwrap_or_else(|| {
                            resolve_mode(&param.mode, self.module_modes, self.module)
                                .unwrap_or_else(|_| {
                                    nested_mode_type(self.modes, &param.mode.name)
                                        .unwrap_or(Type::IntLiteral)
                                })
                        });
                value = self.check_int_type(&param_type, value)?;
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    ty.text(),
                    value.repr,
                    symbol
                ));
            }
            self.scopes.last_mut().expect("scope").insert(
                param.name.clone(),
                Local {
                    symbol,
                    ty: *ty,
                    bound: None,
                },
            );
        }
        self.locals(&proc_def.declarations)?;
        let components = moreta_var_components(id, self.modes);
        let method_lock = if matches!(
            self.modes.get_moreta(id).kind,
            crate::ast::MoretaKind::Region | crate::ast::MoretaKind::Task
        ) {
            let lock = self.temp("method_lock");
            self.inst(&format!("{} = call ptr @z_region_lock(ptr %self)", lock));
            self.inst(&format!("call void @z_lock_enter(ptr {})", lock));
            Some(lock)
        } else {
            None
        };
        self.method_lock = method_lock.clone().map(|lock| {
            (
                lock,
                "%self".to_owned(),
                components
                    .iter()
                    .enumerate()
                    .map(|(index, (name, _))| (name.clone(), index))
                    .collect::<Vec<_>>(),
            )
        });
        for (index, (component_name, component_type)) in components.iter().enumerate() {
            let ty = llvm_type(component_type, self.modes)?;
            if self.type_owns(ty)? && ty != LlvmType::Ptr {
                return Err(format!(
                    "llvm backend: owned component `{component_name}` is not supported in methods yet"
                ));
            }
            let field = self.temp("self_field");
            self.inst(&format!(
                "{} = getelementptr %moreta.{}, ptr %self, i32 0, i32 {}",
                field, id.0, index
            ));
            if ty.is_array() || matches!(ty, LlvmType::Event | LlvmType::Buffer) {
                self.scopes.last_mut().expect("scope").insert(
                    component_name.clone(),
                    Local {
                        symbol: field.clone(),
                        ty,
                        bound: None,
                    },
                );
                continue;
            }
            let symbol = self.temp(&format!("{}_value", ident(component_name)));
            self.inst(&format!("{} = alloca {}", symbol, ty.text()));
            if ty == LlvmType::Ptr {
                self.inst(&format!("store ptr @str_empty, ptr {}", symbol));
                let loaded = self.temp("self_string");
                self.inst(&format!("{} = load ptr, ptr {}", loaded, field));
                self.string_assign(&symbol, &loaded);
                self.string_slot_push(&symbol);
            } else {
                let loaded = self.temp("self_value");
                self.inst(&format!("{} = load {}, ptr {}", loaded, ty.text(), field));
                self.inst(&format!("store {} {}, ptr {}", ty.text(), loaded, symbol));
            }
            self.scopes.last_mut().expect("scope").insert(
                component_name.clone(),
                Local {
                    symbol,
                    ty,
                    bound: None,
                },
            );
        }
        self.stmts(body.as_slice())?;
        if !self.terminated {
            self.cleanup_run(&cleanup);
            self.br(&self.return_label.clone());
        }
        self.scope_cleanup.clear();
        self.line(&format!("{}:", self.return_label));
        for (index, (component_name, component_type)) in components.iter().enumerate() {
            let ty = llvm_type(component_type, self.modes)?;
            if ty.is_array() || matches!(ty, LlvmType::Event | LlvmType::Buffer) {
                continue;
            }
            let field = self.temp("self_field");
            self.inst(&format!(
                "{} = getelementptr %moreta.{}, ptr %self, i32 0, i32 {}",
                field, id.0, index
            ));
            let symbol = self
                .find_local(component_name)
                .map(|local| local.symbol)
                .ok_or_else(|| "llvm backend: missing method component".to_owned())?;
            let loaded = self.temp("self_commit");
            self.inst(&format!("{} = load {}, ptr {}", loaded, ty.text(), symbol));
            if ty == LlvmType::Ptr {
                self.string_assign(&field, &loaded);
            } else {
                self.inst(&format!("store {} {}, ptr {}", ty.text(), loaded, field));
            }
        }
        if let Some((lock, _, _)) = self.method_lock.clone() {
            self.inst(&format!("call void @z_lock_leave(ptr {})", lock));
        }
        self.restore_entry_handler();
        match sig.result {
            Some(_) if pointer_result => self.inst("ret void"),
            Some(result_ty) => {
                let (symbol, _) = self.result.clone().expect("result");
                let value = self.temp("retval");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    value,
                    result_ty.text(),
                    symbol
                ));
                self.inst(&format!("ret {} {}", result_ty.text(), value));
            }
            None => self.inst("ret void"),
        }
        let return_text = match sig.result {
            Some(_) if pointer_result => "void".to_owned(),
            Some(result_ty) => result_ty.text(),
            None => "void".to_owned(),
        };
        let symbol = format!("@moreta_{}_{}", id.0, ident(name));
        Ok(format!(
            "define internal {} {}({}) {{\n{}}}\n",
            return_text, symbol, params, self.body
        ))
    }

    fn process_function(
        &mut self,
        module: usize,
        process: &crate::ast::ProcessDef,
        sig: &ProcessSig,
    ) -> Result<String, String> {
        self.in_process = true;
        self.return_label = self.new_label("process_end");
        self.line("entry:");
        let body =
            self.lowered.bodies.get(process.span).ok_or_else(|| {
                format!("llvm backend: missing body for process `{}`", process.name)
            })?;
        self.prepare_handlers(process.span, body.as_slice())?;
        let cleanup = self.cleanup_mark();
        self.function_cleanup = Some(cleanup.clone());
        self.scope_cleanup.push(cleanup.clone());
        let mut loc_writebacks: Vec<(String, String, LlvmType)> = Vec::new();
        for (index, ((param, ty), passing)) in process
            .params
            .iter()
            .zip(&sig.params)
            .zip(&sig.passing)
            .enumerate()
        {
            let field = self.temp("process_arg_field");
            self.inst(&format!(
                "{} = getelementptr {}, ptr %env, i32 0, i32 {}",
                field, sig.env_type, index
            ));
            let symbol = self.temp(&format!("{}_addr", ident(&param.name)));
            self.inst(&format!("{} = alloca {}", symbol, ty.text()));
            if *passing == Passing::Loc {
                let pointer = self.temp("process_loc_ptr");
                self.inst(&format!("{} = load ptr, ptr {}", pointer, field));
                let loaded = self.temp("process_loc_value");
                self.inst(&format!("{} = load {}, ptr {}", loaded, ty.text(), pointer));
                self.inst(&format!("store {} {}, ptr {}", ty.text(), loaded, symbol));
                loc_writebacks.push((symbol.clone(), pointer, *ty));
                self.scopes.last_mut().expect("scope").insert(
                    param.name.clone(),
                    Local {
                        symbol,
                        ty: *ty,
                        bound: None,
                    },
                );
                continue;
            }
            if *ty == LlvmType::Ptr {
                self.inst(&format!("store ptr @str_empty, ptr {}", symbol));
                let loaded = self.temp("process_string");
                self.inst(&format!("{} = load ptr, ptr {}", loaded, field));
                self.string_assign(&symbol, &loaded);
                self.string_slot_push(&symbol);
            } else {
                let loaded = self.temp("process_value");
                self.inst(&format!("{} = load {}, ptr {}", loaded, ty.text(), field));
                let mut value = Value {
                    repr: loaded,
                    ty: *ty,
                };
                let param_type = resolve_mode(&param.mode, self.module_modes, module)?;
                value = self.check_int_type(&param_type, value)?;
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    ty.text(),
                    value.repr,
                    symbol
                ));
            }
            self.scopes.last_mut().expect("scope").insert(
                param.name.clone(),
                Local {
                    symbol,
                    ty: *ty,
                    bound: None,
                },
            );
        }
        self.locals(&process.declarations)?;
        if process.handler.is_some() {
            self.handled(process.span, body.as_slice())?;
        } else {
            self.stmts(body.as_slice())?;
        }
        if !self.terminated {
            self.cleanup_run(&cleanup);
            self.br(&self.return_label.clone());
        }
        self.scope_cleanup.clear();
        self.line(&format!("{}:", self.return_label));
        for (symbol, pointer, ty) in &loc_writebacks {
            let value = self.temp("process_loc_commit");
            self.inst(&format!("{} = load {}, ptr {}", value, ty.text(), symbol));
            self.inst(&format!("store {} {}, ptr {}", ty.text(), value, pointer));
        }
        self.restore_entry_handler();
        self.inst("ret void");
        Ok(format!(
            "define internal void {}(ptr %env) {{\n{}}}\n",
            sig.symbol, self.body
        ))
    }

    fn procedure(&mut self, proc_def: &ProcDef, _module: &Module) -> Result<String, String> {
        let sig = self
            .procs
            .get(&(self.module, proc_def.name.clone()))
            .ok_or_else(|| format!("llvm backend: missing signature for `{}`", proc_def.name))?
            .clone();
        self.return_label = self.new_label("ret");
        self.result_kind = match &proc_def.result {
            Some(mode) => {
                let ty = resolve_mode(mode, self.module_modes, self.module)?;
                match ty {
                    Type::Int(kind) => Some(kind),
                    _ => None,
                }
            }
            None => None,
        };
        let mut param_texts = Vec::new();
        for (param, ty) in proc_def.params.iter().zip(&sig.params) {
            let pointer = ty.is_array()
                || param.passing != Passing::In
                || matches!(ty, LlvmType::PowerSet)
                || (matches!(ty, LlvmType::Struct(_)) && self.type_owns(*ty)?);
            let text = if pointer { "ptr".to_owned() } else { ty.text() };
            param_texts.push(format!("{} %arg_{}", text, ident(&param.name)));
        }
        let pointer_result = match sig.result {
            Some(result) if result.is_array() => true,
            Some(LlvmType::PowerSet) => true,
            Some(result) if matches!(result, LlvmType::Struct(_)) => self.type_owns(result)?,
            _ => false,
        };
        if pointer_result {
            param_texts.insert(0, "ptr %arg_result".to_owned());
        }
        let params = param_texts.join(", ");
        self.line("entry:");
        let body = self.lowered.bodies.get(proc_def.span).ok_or_else(|| {
            format!(
                "llvm backend: missing body for procedure `{}`",
                proc_def.name
            )
        })?;
        self.register_imported_globals();
        self.prepare_handlers(proc_def.span, body.as_slice())?;
        let cleanup = self.cleanup_mark();
        self.function_cleanup = Some(cleanup.clone());
        self.scope_cleanup.push(cleanup.clone());
        if let Some(result_ty) = sig.result {
            if pointer_result {
                self.result = Some(("%arg_result".to_owned(), result_ty));
            } else {
                let symbol = self.temp("result");
                self.inst(&format!("{} = alloca {}", symbol, result_ty.text()));
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    result_ty.text(),
                    zero(result_ty),
                    symbol
                ));
                self.result = Some((symbol, result_ty));
            }
        }
        for (param, ty) in proc_def.params.iter().zip(&sig.params) {
            if ty.is_array()
                || param.passing != Passing::In
                || matches!(ty, LlvmType::PowerSet)
                || (matches!(ty, LlvmType::Struct(_)) && self.type_owns(*ty)?)
            {
                let symbol = format!("%arg_{}", ident(&param.name));
                let param_type =
                    self.check
                        .types
                        .get(&param.span)
                        .copied()
                        .unwrap_or_else(|| {
                            resolve_mode(&param.mode, self.module_modes, self.module)
                                .unwrap_or_else(|_| {
                                    nested_mode_type(self.modes, &param.mode.name)
                                        .unwrap_or(Type::IntLiteral)
                                })
                        });
                match param_type {
                    Type::Int(kind) => {
                        self.int_kinds.insert(symbol.clone(), kind);
                    }
                    Type::Range { low, high } => {
                        let low = i64::try_from(low).unwrap_or(i64::MIN);
                        let high = i64::try_from(high).unwrap_or(i64::MAX);
                        self.range_bounds.insert(symbol.clone(), (low, high));
                    }
                    _ => {}
                }
                self.scopes.last_mut().expect("scope").insert(
                    param.name.clone(),
                    Local {
                        symbol,
                        ty: *ty,
                        bound: None,
                    },
                );
                continue;
            }
            let symbol = self.temp(&format!("{}_addr", ident(&param.name)));
            self.inst(&format!("{} = alloca {}", symbol, ty.text()));
            if *ty == LlvmType::Ptr {
                self.inst(&format!("store ptr @str_empty, ptr {}", symbol));
                self.string_assign(&symbol, &format!("%arg_{}", ident(&param.name)));
                self.string_slot_push(&symbol);
            } else {
                let mut value = Value {
                    repr: format!("%arg_{}", ident(&param.name)),
                    ty: *ty,
                };
                let param_type =
                    self.check
                        .types
                        .get(&param.span)
                        .copied()
                        .unwrap_or_else(|| {
                            resolve_mode(&param.mode, self.module_modes, self.module)
                                .unwrap_or_else(|_| {
                                    nested_mode_type(self.modes, &param.mode.name)
                                        .unwrap_or(Type::IntLiteral)
                                })
                        });
                value = self.check_int_type(&param_type, value)?;
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    ty.text(),
                    value.repr,
                    symbol
                ));
            }
            self.scopes.last_mut().expect("scope").insert(
                param.name.clone(),
                Local {
                    symbol,
                    ty: *ty,
                    bound: None,
                },
            );
        }
        self.locals(&proc_def.declarations)?;
        if proc_def.handler.is_some() {
            self.handled(proc_def.span, body.as_slice())?;
        } else {
            self.stmts(body.as_slice())?;
        }
        if !self.terminated {
            self.cleanup_run(&cleanup);
            self.br(&self.return_label.clone());
        }
        self.scope_cleanup.clear();
        self.line(&format!("{}:", self.return_label));
        self.restore_entry_handler();
        match sig.result {
            Some(_) if pointer_result => self.inst("ret void"),
            Some(result_ty) => {
                let (symbol, _) = self.result.clone().expect("result");
                let value = self.temp("retval");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    value,
                    result_ty.text(),
                    symbol
                ));
                self.inst(&format!("ret {} {}", result_ty.text(), value));
            }
            None => self.inst("ret void"),
        }
        let return_text = match sig.result {
            Some(_) if pointer_result => "void".to_owned(),
            Some(result_ty) => result_ty.text(),
            None => "void".to_owned(),
        };
        Ok(format!(
            "define internal {} {}({}) {{\n{}}}\n",
            return_text, sig.symbol, params, self.body
        ))
    }

    fn call_moreta_constructor(
        &mut self,
        object: &str,
        id: crate::types::MoretaId,
        args: &[crate::ast::Expr],
    ) -> Result<(), String> {
        let Some((signature, span)) = self.modes.moreta_constructor(id) else {
            return Err("llvm backend: module mode has no constructor".to_owned());
        };
        let symbol = self
            .moreta_methods
            .get(&span)
            .cloned()
            .ok_or_else(|| "llvm backend: missing constructor symbol".to_owned())?;
        let mut lowered = vec![format!("ptr {}", object)];
        for (arg, ty) in args.iter().zip(&signature.params) {
            let expr = self
                .lowered
                .exprs
                .get(arg.span())
                .ok_or_else(|| "llvm backend: missing constructor argument".to_owned())?;
            let ty = llvm_type(ty, self.modes)?;
            let value = self.expr(&expr)?;
            let value = self.convert(value, ty)?;
            lowered.push(format!("{} {}", ty.text(), value.repr));
        }
        self.inst(&format!("call void {}({})", symbol, lowered.join(", ")));
        Ok(())
    }

    fn refresh_self_components(&mut self) -> Result<(), String> {
        let (Some(_), Some(mode)) = (self.self_symbol.clone(), self.self_mode) else {
            return Ok(());
        };
        let components = moreta_var_components(mode, self.modes);
        for (index, (name, component_type)) in components.iter().enumerate() {
            let Some(local) = self.find_local(name) else {
                continue;
            };
            let ty = llvm_type(component_type, self.modes)?;
            if ty.is_array() {
                continue;
            }
            let field = self.temp("self_refresh_field");
            self.inst(&format!(
                "{} = getelementptr %moreta.{}, ptr %self, i32 0, i32 {}",
                field, mode.0, index
            ));
            let loaded = self.temp("self_refresh");
            self.inst(&format!("{} = load {}, ptr {}", loaded, ty.text(), field));
            if ty == LlvmType::Ptr {
                self.inst(&format!(
                    "call void @z_string_assign(ptr {}, ptr {})",
                    local.symbol, loaded
                ));
            } else {
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    ty.text(),
                    loaded,
                    local.symbol
                ));
            }
        }
        Ok(())
    }

    fn check_moreta_invariants(
        &mut self,
        object: &str,
        id: crate::types::MoretaId,
    ) -> Result<(), String> {
        let components = moreta_var_components(id, self.modes);
        let mut pushed_scope = false;
        for component in &components {
            let _ = component;
        }
        let mut current = Some(id);
        let mut chain = Vec::new();
        while let Some(mode) = current {
            chain.push(mode);
            current = self.modes.get_moreta(mode).bases.first().copied();
        }
        for mode in chain.into_iter().rev() {
            let Some(ast_expr) = self.moreta_invariants.get(&mode).cloned() else {
                continue;
            };
            if !pushed_scope {
                self.scopes.push(HashMap::new());
                for (index, (name, component_type)) in
                    moreta_var_components(id, self.modes).iter().enumerate()
                {
                    let ty = llvm_type(component_type, self.modes)?;
                    let field = self.temp("invariant_field");
                    self.inst(&format!(
                        "{} = getelementptr %moreta.{}, ptr {}, i32 0, i32 {}",
                        field, id.0, object, index
                    ));
                    self.scopes.last_mut().expect("scope").insert(
                        name.clone(),
                        Local {
                            symbol: field,
                            ty,
                            bound: None,
                        },
                    );
                }
                pushed_scope = true;
            }
            let expr = self
                .lowered
                .exprs
                .get(ast_expr.span())
                .ok_or_else(|| "llvm backend: missing invariant expression".to_owned())?;
            let value = self.expr(&expr)?;
            let value = self.convert(value, LlvmType::I1)?;
            let ok = self.new_label("invariant_ok");
            let fail = self.new_label("invariant_fail");
            self.inst(&format!(
                "br i1 {}, label %{}, label %{}",
                value.repr, ok, fail
            ));
            self.terminated = true;
            self.start_block(&fail);
            let code = self.string_constant("INVFAIL");
            let message = self.string_constant("module-mode invariant failed");
            self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
            self.inst("unreachable");
            self.terminated = true;
            self.start_block(&ok);
        }
        if pushed_scope {
            self.scopes.pop();
        }
        Ok(())
    }

    fn call_moreta_constructor_ir(
        &mut self,
        object: &str,
        id: crate::types::MoretaId,
        args: &[Node],
    ) -> Result<(), String> {
        let Some((signature, span)) = self.modes.moreta_constructor(id) else {
            return Err("llvm backend: module mode has no constructor".to_owned());
        };
        let symbol = self
            .moreta_methods
            .get(&span)
            .cloned()
            .ok_or_else(|| "llvm backend: missing constructor symbol".to_owned())?;
        let mut lowered = vec![format!("ptr {}", object)];
        for (arg, ty) in args.iter().zip(&signature.params) {
            let ty = llvm_type(ty, self.modes)?;
            let value = self.expr(arg)?;
            let value = self.convert(value, ty)?;
            lowered.push(format!("{} {}", ty.text(), value.repr));
        }
        self.inst(&format!("call void {}({})", symbol, lowered.join(", ")));
        Ok(())
    }

    fn initialize_moreta(
        &mut self,
        object: &str,
        id: crate::types::MoretaId,
    ) -> Result<(), String> {
        let components = moreta_var_components(id, self.modes);
        self.scopes.push(HashMap::new());
        for (index, (name, component_type)) in components.iter().enumerate() {
            let ty = llvm_type(component_type, self.modes)?;
            if matches!(ty, LlvmType::Moreta(_)) {
                self.scopes.pop();
                return Err(
                    "llvm backend: nested module-mode component initializers are not supported yet"
                        .to_owned(),
                );
            }
            let field = self.temp("moreta_init_field");
            self.inst(&format!(
                "{} = getelementptr %moreta.{}, ptr {}, i32 0, i32 {}",
                field, id.0, object, index
            ));
            self.scopes.last_mut().expect("scope").insert(
                name.clone(),
                Local {
                    symbol: field.clone(),
                    ty,
                    bound: None,
                },
            );
            let Some(ast_expr) = self.moreta_inits.get(&(id, name.clone())).cloned() else {
                continue;
            };
            let expr = self
                .lowered
                .exprs
                .get(ast_expr.span())
                .ok_or_else(|| "llvm backend: missing component initializer".to_owned())?;
            match ty {
                LlvmType::Ptr => {
                    let value = self.expr(&expr)?;
                    self.string_assign(&field, &value.repr);
                }
                LlvmType::Text { length, .. } => {
                    let value = self.expr(&expr)?;
                    self.text_assign(&field, length, &value)?;
                }
                LlvmType::PowerSet => {
                    let value = self.expr(&expr)?;
                    self.ps_assign(&field, &value)?;
                }
                LlvmType::Association => {
                    let value = self.expr(&expr)?;
                    self.assoc_assign(&field, &value)?;
                }
                LlvmType::Access { .. } => {
                    let value = self.expr(&expr)?;
                    self.access_assign(&field, &value)?;
                }
                LlvmType::Struct(_) if self.type_owns(ty)? => {
                    self.store_owned_value(&field, ty, &expr)?;
                }
                _ => {
                    let value = self.expr(&expr)?;
                    let value = self.convert(value, ty)?;
                    let value = self.check_int_type(component_type, value)?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        ty.text(),
                        value.repr,
                        field
                    ));
                }
            }
        }
        self.scopes.pop();
        Ok(())
    }

    fn locals(&mut self, declarations: &[Declaration]) -> Result<(), String> {
        for declaration in declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                let resolved = self
                    .check
                    .types
                    .get(&var.span)
                    .copied()
                    .map(Ok)
                    .unwrap_or_else(|| resolve_mode(&var.mode, self.module_modes, self.module))?;
                let ty = llvm_type(&resolved, self.modes)?;
                let symbol = self.temp(&format!("{}_addr", ident(&var.name)));
                if let Type::Int(kind) = resolved {
                    self.int_kinds.insert(symbol.clone(), kind);
                }
                self.inst(&format!("{} = alloca {}", symbol, ty.text()));
                self.inst(&format!("store {} {}, ptr {}", ty.text(), zero(ty), symbol));
                if ty == LlvmType::Ptr {
                    self.string_slot_push(&symbol);
                } else if let LlvmType::Text { .. } = ty {
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr @z_text_drop_slot, ptr {})",
                        symbol
                    ));
                } else if matches!(ty, LlvmType::PowerSet) {
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr @z_ps_drop_slot, ptr {})",
                        symbol
                    ));
                } else if matches!(ty, LlvmType::Association) {
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr @z_association_drop_slot, ptr {})",
                        symbol
                    ));
                } else if matches!(ty, LlvmType::Access { .. }) {
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr @z_access_drop_slot, ptr {})",
                        symbol
                    ));
                } else if let LlvmType::Moreta(id) = ty {
                    let drop = if self.modes.moreta_destructor(id).is_some() {
                        format!("@z200_dest_moreta_{}", id.0)
                    } else {
                        format!("@z200_drop_moreta_{}", id.0)
                    };
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr {}, ptr {})",
                        drop, symbol
                    ));
                } else if let LlvmType::Struct(id) = ty {
                    if self.type_owns(ty)? {
                        self.inst(&format!(
                            "call void @z_cleanup_push(ptr @z200_drop_struct_{}, ptr {})",
                            id.0, symbol
                        ));
                    }
                } else if let Some((ArrayElement::Ptr, len)) = ty.array_parts() {
                    for index in 0..len {
                        let element = self.temp("str_array_slot");
                        self.inst(&format!(
                            "{} = getelementptr [{} x ptr], ptr {}, i64 0, i64 {}",
                            element, len, symbol, index
                        ));
                        self.string_slot_push(&element);
                    }
                } else if let Some((ArrayElement::Struct(id), len)) = ty.array_parts() {
                    if self.type_owns(LlvmType::Struct(id))? {
                        self.register_array_cleanup(&symbol, ArrayElement::Struct(id), len)?;
                    }
                }
                if let Type::Event { length } = resolved {
                    let length = length.map(|value| value as i64).unwrap_or(0);
                    self.inst(&format!(
                        "call void @z_event_init(ptr {}, i64 {})",
                        symbol, length
                    ));
                }
                if let Type::Buffer { length, .. } = resolved {
                    let length = length.map(|value| value as i64).unwrap_or(1);
                    self.inst(&format!(
                        "call void @z_buffer_init(ptr {}, i64 {})",
                        symbol, length
                    ));
                }
                if let LlvmType::Moreta(id) = ty {
                    self.initialize_moreta(&symbol, id)?;
                    if let Some(args) = &var.constructor_args {
                        if !args.is_empty() {
                            self.call_moreta_constructor(&symbol, id, args)?;
                        }
                    }
                    self.check_moreta_invariants(&symbol, id)?;
                }
                self.scopes.last_mut().expect("scope").insert(
                    var.name.clone(),
                    Local {
                        symbol: symbol.clone(),
                        ty,
                        bound: bound_info(&resolved),
                    },
                );
                if let Some(init) = &var.init {
                    let expr = self.lowered.exprs.get(init.value.span()).ok_or_else(|| {
                        "llvm backend: missing local initializer expression".to_owned()
                    })?;
                    if ty.is_array() {
                        self.store_array(&symbol, ty, &expr)?;
                    } else if ty == LlvmType::Ptr {
                        let value = self.expr(&expr)?;
                        self.check_bound(&value, bound_info(&resolved))?;
                        self.string_assign(&symbol, &value.repr);
                    } else if let LlvmType::Text { length, .. } = ty {
                        let value = self.expr(&expr)?;
                        self.check_bound(&value, bound_info(&resolved))?;
                        self.text_assign(&symbol, length, &value)?;
                    } else if matches!(ty, LlvmType::PowerSet) {
                        let value = self.expr(&expr)?;
                        self.ps_assign(&symbol, &value)?;
                    } else if ty == LlvmType::Association {
                        let value = self.expr(&expr)?;
                        self.assoc_assign(&symbol, &value)?;
                    } else if matches!(ty, LlvmType::Access { .. }) {
                        let value = self.expr(&expr)?;
                        self.access_assign(&symbol, &value)?;
                    } else {
                        let value = self.expr(&expr)?;
                        let value = self.convert(value, ty)?;
                        self.check_bound(&value, bound_info(&resolved))?;
                        let value = self.check_int_symbol(&symbol, value)?;
                        self.inst(&format!(
                            "store {} {}, ptr {}",
                            ty.text(),
                            value.repr,
                            symbol
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Reserve one handler-state slot per handled action in this function. The
    /// allocas go in the entry block so a handled action inside a loop reuses its
    /// slot instead of growing the stack.
    fn register_imported_globals(&mut self) {
        let imports = self
            .check
            .imports
            .iter()
            .filter(|((module, _), _)| *module == self.module)
            .map(|((_, name), symbol)| (name.clone(), symbol.clone()))
            .collect::<Vec<_>>();
        for (name, symbol) in imports {
            let ImportedKind::Var(ty) = symbol.kind else {
                continue;
            };
            let Some(global) = self.globals.get(&(symbol.module, symbol.name)) else {
                let _ = name;
                continue;
            };
            match *ty {
                Type::Int(kind) => {
                    self.int_kinds.insert(global.symbol.clone(), kind);
                }
                Type::Range { low, high } => {
                    let low = i64::try_from(low).unwrap_or(i64::MIN);
                    let high = i64::try_from(high).unwrap_or(i64::MAX);
                    self.range_bounds.insert(global.symbol.clone(), (low, high));
                }
                _ => {}
            }
        }
    }

    fn prepare_handlers(
        &mut self,
        function_span: crate::lexer::Span,
        body: &[Stmt],
    ) -> Result<(), String> {
        let mut keys = Vec::new();
        if self.lowered.bodies.handler(function_span).is_some() {
            keys.push(function_span);
        }
        collect_handler_spans(body, &mut keys);
        keys.sort_by_key(|span| (span.source.0, span.start, span.end));
        keys.dedup();
        keys.retain(|span| self.lowered.bodies.handler(*span).is_some());
        let mut timing_keys = Vec::new();
        collect_timing_spans(body, &mut timing_keys);
        keys.extend(timing_keys);
        keys.sort_by_key(|span| (span.source.0, span.start, span.end));
        keys.dedup();

        let size = self.temp("handler_size");
        if !keys.is_empty() {
            self.inst(&format!("{} = call i64 @z_handler_size()", size));
        }
        for key in keys {
            if self.handler_states.contains_key(&key) {
                continue;
            }
            let slot = self.temp("handler_state");
            self.inst(&format!("{} = alloca i8, i64 {}, align 16", slot, size));
            self.handler_states.insert(key, slot);
        }
        let entry = self.temp("entry_handler");
        self.inst(&format!("{} = call ptr @z_handler_current()", entry));
        self.entry_handler = Some(entry);
        Ok(())
    }

    fn restore_entry_handler(&mut self) {
        if let Some(entry) = self.entry_handler.clone() {
            self.inst(&format!("call void @z_handler_set(ptr {})", entry));
        }
    }

    fn handled(&mut self, key: crate::lexer::Span, body: &[Stmt]) -> Result<(), String> {
        let handler = self
            .lowered
            .bodies
            .handler(key)
            .ok_or_else(|| "llvm backend: missing handler body".to_owned())?;
        let state = self
            .handler_states
            .get(&key)
            .cloned()
            .ok_or_else(|| "llvm backend: missing handler state".to_owned())?;
        let begin_block = if body.len() == 1 {
            if let Stmt::Begin {
                declarations,
                actions,
                ..
            } = &body[0]
            {
                self.scopes.push(HashMap::new());
                let decl_mark = self.cleanup_mark();
                self.locals(declarations)?;
                Some((actions.as_slice(), decl_mark))
            } else {
                None
            }
        } else {
            None
        };
        let mark = self.cleanup_mark();
        self.inst(&format!(
            "call void @z_handler_init(ptr {}, ptr {})",
            state, mark
        ));
        let env = self.temp("handler_env");
        self.inst(&format!("{} = call ptr @z_handler_env(ptr {})", env, state));
        let setjmp = self.temp("handler_setjmp");
        self.inst(&format!("{} = call i32 @setjmp(ptr {})", setjmp, env));
        let failed = self.temp("handler_failed");
        self.inst(&format!("{} = icmp ne i32 {}, 0", failed, setjmp));

        let caught = self.new_label("handler_caught");
        let action = self.new_label("handler_action");
        let end = self.new_label("handler_end");
        self.inst(&format!(
            "br i1 {}, label %{}, label %{}",
            failed, caught, action
        ));
        self.terminated = true;

        self.start_block(&action);
        if let Some((actions, _)) = &begin_block {
            self.stmts(actions)?;
        } else {
            self.stmts(body)?;
        }
        if !self.terminated {
            self.inst(&format!("call void @z_handler_leave(ptr {})", state));
            self.cleanup_run(&mark);
            self.br(&end);
        }

        self.start_block(&caught);
        self.inst(&format!("call void @z_handler_leave(ptr {})", state));
        let exception = self.temp("exception");
        self.inst(&format!("{} = call ptr @z_exception_current()", exception));

        let catch_all = handler
            .alternatives
            .iter()
            .find(|alternative| alternative.exceptions.is_empty());
        if let Some(alternative) = catch_all {
            self.stmts(&alternative.actions)?;
            if !self.terminated {
                self.br(&end);
            }
        } else {
            for alternative in &handler.alternatives {
                let mut condition: Option<String> = None;
                for name in &alternative.exceptions {
                    let name = self.string_constant(name);
                    let compare = self.temp("exception_cmp");
                    self.inst(&format!(
                        "{} = call i32 @strcmp(ptr {}, ptr {})",
                        compare, exception, name
                    ));
                    let equal = self.temp("exception_eq");
                    self.inst(&format!("{} = icmp eq i32 {}, 0", equal, compare));
                    condition = Some(match condition {
                        None => equal,
                        Some(previous) => {
                            let combined = self.temp("exception_or");
                            self.inst(&format!("{} = or i1 {}, {}", combined, previous, equal));
                            combined
                        }
                    });
                }
                let Some(condition) = condition else {
                    continue;
                };
                let alternative_label = self.new_label("handler_alt");
                let next = self.new_label("handler_next");
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    condition, alternative_label, next
                ));
                self.terminated = true;
                self.start_block(&alternative_label);
                self.stmts(&alternative.actions)?;
                if !self.terminated {
                    self.br(&end);
                }
                self.start_block(&next);
            }
            if let Some(actions) = &handler.else_actions {
                self.stmts(actions)?;
                if !self.terminated {
                    self.br(&end);
                }
            } else {
                self.inst(&format!("call void @z_throw(ptr {})", exception));
                self.inst("unreachable");
                self.terminated = true;
            }
        }

        self.start_block(&end);
        if let Some((_, decl_mark)) = &begin_block {
            self.cleanup_run(decl_mark);
            self.scopes.pop();
        }
        Ok(())
    }

    fn stmts_with_pump(&mut self, stmts: &[Stmt]) -> Result<(), String> {
        for (index, stmt) in stmts.iter().enumerate() {
            if self.terminated {
                break;
            }
            if index > 0
                && !matches!(
                    stmt,
                    Stmt::Delay { .. }
                        | Stmt::DelayCase { .. }
                        | Stmt::Timing { .. }
                        | Stmt::Start { .. }
                )
            {
                self.inst("call void @z_runtime_pump_one()");
            }
            let mark = self.cleanup_mark();
            self.stmt(stmt)?;
            if !self.terminated {
                self.cleanup_run(&mark);
            }
        }
        Ok(())
    }

    fn stmts(&mut self, stmts: &[Stmt]) -> Result<(), String> {
        let mut first = true;
        for stmt in stmts {
            if self.terminated {
                break;
            }
            if first {
                first = false;
            } else if self.in_process {
                self.inst("call void @z_process_yield()");
            }
            let mark = self.cleanup_mark();
            self.stmt(stmt)?;
            if !self.terminated {
                self.cleanup_run(&mark);
            }
        }
        Ok(())
    }

    fn timing_stmt(
        &mut self,
        span: crate::lexer::Span,
        duration: &Node,
        absolute: bool,
        body: &[Stmt],
        timeout: &[Stmt],
    ) -> Result<(), String> {
        let duration = self.expr(duration)?;
        let duration = self.convert(duration, LlvmType::I64)?.repr;
        let deadline = if absolute {
            duration
        } else {
            let now = self.temp("now");
            self.inst(&format!("{} = call i64 @z_runtime_now()", now));
            let deadline = self.temp("deadline");
            self.inst(&format!("{} = add i64 {}, {}", deadline, now, duration));
            deadline
        };
        self.inst(&format!("call void @z_deadline_push(i64 {})", deadline));
        let mark = self.cleanup_mark();
        let state = self
            .handler_states
            .get(&span)
            .cloned()
            .ok_or_else(|| "llvm backend: missing timing handler state".to_owned())?;
        self.inst(&format!(
            "call void @z_handler_init(ptr {}, ptr {})",
            state, mark
        ));
        let env = self.temp("timing_env");
        self.inst(&format!("{} = call ptr @z_handler_env(ptr {})", env, state));
        let setjmp = self.temp("timing_setjmp");
        self.inst(&format!("{} = call i32 @setjmp(ptr {})", setjmp, env));
        let failed = self.temp("timing_failed");
        self.inst(&format!("{} = icmp ne i32 {}, 0", failed, setjmp));
        let caught = self.new_label("timing_caught");
        let action = self.new_label("timing_action");
        let end = self.new_label("timing_end");
        self.inst(&format!(
            "br i1 {}, label %{}, label %{}",
            failed, caught, action
        ));
        self.terminated = true;

        self.start_block(&action);
        self.stmts(body)?;
        if !self.terminated {
            self.inst(&format!("call void @z_handler_leave(ptr {})", state));
            self.inst("call void @z_deadline_pop()");
            self.cleanup_run(&mark);
            self.br(&end);
        }

        self.start_block(&caught);
        self.inst(&format!("call void @z_handler_leave(ptr {})", state));
        self.inst("call void @z_deadline_pop()");
        let exception = self.temp("timing_exception");
        self.inst(&format!("{} = call ptr @z_exception_current()", exception));
        let timeout_name = self.string_constant("Z200_TIMEOUT");
        let comparison = self.temp("timing_exception_cmp");
        self.inst(&format!(
            "{} = call i32 @strcmp(ptr {}, ptr {})",
            comparison, exception, timeout_name
        ));
        let is_timeout = self.temp("timing_is_timeout");
        self.inst(&format!("{} = icmp eq i32 {}, 0", is_timeout, comparison));
        let run_timeout = self.new_label("timing_timeout");
        let rethrow = self.new_label("timing_rethrow");
        self.inst(&format!(
            "br i1 {}, label %{}, label %{}",
            is_timeout, run_timeout, rethrow
        ));
        self.terminated = true;
        self.start_block(&rethrow);
        self.inst(&format!("call void @z_throw(ptr {})", exception));
        self.inst("unreachable");
        self.terminated = true;
        self.start_block(&run_timeout);
        self.stmts(timeout)?;
        if !self.terminated {
            self.br(&end);
        }
        self.start_block(&end);
        Ok(())
    }

    fn stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::Assign {
                target:
                    ir::AssignTarget::Slice {
                        name,
                        offset,
                        count,
                        ty,
                    },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound slice assignment is not supported yet".to_owned(),
                    );
                }
                let Type::Array(array) = ty else {
                    return Err("llvm backend: slice target requires an array".to_owned());
                };
                self.store_slice(name, *offset, *count, array, value)?;
            }
            Stmt::Assign {
                target:
                    ir::AssignTarget::MultiSlice {
                        name,
                        source,
                        result,
                        span,
                    },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound multidimensional slice assignment is not supported yet"
                            .to_owned(),
                    );
                }
                let _ = span;
                self.store_multi_slice(name, source, result, value)?;
            }
            Stmt::Assign {
                target:
                    ir::AssignTarget::SliceDynamic {
                        name,
                        first,
                        last,
                        up,
                        low,
                        ty,
                    },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound slice assignment is not supported yet".to_owned(),
                    );
                }
                let Type::DynamicArray { element, .. } = ty else {
                    return Err("llvm backend: slice target requires an array".to_owned());
                };
                let element = llvm_array_element(element.ty(), self.modes)?;
                let target = self.make_slice(name, first, last, *up, *low)?;
                self.store_slice_value(target, element, value)?;
            }
            Stmt::Assign {
                target:
                    ir::AssignTarget::DerefIndex {
                        reference,
                        indices,
                        array,
                        ty,
                    },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound dereference assignment is not supported yet"
                            .to_owned(),
                    );
                }
                let reference = self.expr(reference)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: indexed dereference requires a reference".to_owned());
                }
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                let base_ty = llvm_type(array, self.modes)?;
                let pointer = self.pointer_index(checked, base_ty, indices, array)?;
                let target = llvm_type(ty, self.modes)?;
                if target == LlvmType::Ptr || self.type_owns(target)? {
                    self.store_owned_value(&pointer, target, value)?;
                } else {
                    let value = self.expr(value)?;
                    let value = self.convert(value, target)?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        target.text(),
                        value.repr,
                        pointer
                    ));
                }
            }
            Stmt::Assign {
                target:
                    ir::AssignTarget::DerefField {
                        reference,
                        path,
                        ty: _,
                    },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound dereference assignment is not supported yet"
                            .to_owned(),
                    );
                }
                let base_ty = match reference.ty() {
                    Some(Type::Ref(target)) => llvm_type(&target.ty(), self.modes)?,
                    Some(Type::Ptr) => {
                        return Err(
                            "llvm backend: PTR structure fields are not supported yet".to_owned()
                        )
                    }
                    _ => return Err("llvm backend: dereference requires a reference".to_owned()),
                };
                let reference = self.expr(reference)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: dereference requires a reference".to_owned());
                }
                let mut pointer = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    pointer, reference.repr
                ));
                let mut current = base_ty;
                for field in path {
                    let (next, field_ty) = self.field_pointer_from(pointer, current, field)?;
                    pointer = next;
                    current = field_ty;
                }
                if current == LlvmType::Ptr || self.type_owns(current)? {
                    self.store_owned_value(&pointer, current, value)?;
                } else {
                    let value = self.expr(value)?;
                    let value = self.convert(value, current)?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        current.text(),
                        value.repr,
                        pointer
                    ));
                }
            }
            Stmt::Assign {
                target: ir::AssignTarget::Deref { reference, ty },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound dereference assignment is not supported yet"
                            .to_owned(),
                    );
                }
                let reference = self.expr(reference)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: dereference requires a reference".to_owned());
                }
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                let target = llvm_type(ty, self.modes)?;
                if target == LlvmType::Ptr {
                    let value = self.expr(value)?;
                    self.check_bound(&value, bound_info(ty))?;
                    self.string_assign(&checked, &value.repr);
                } else if self.type_owns(target)? {
                    self.store_owned_value(&checked, target, value)?;
                } else {
                    let value = self.expr(value)?;
                    let value = self.convert(value, target)?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        target.text(),
                        value.repr,
                        checked
                    ));
                }
            }
            Stmt::Assign {
                target:
                    ir::AssignTarget::Field {
                        root,
                        indices,
                        array,
                        path,
                        ty,
                    },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound structure field assignment is not supported yet"
                            .to_owned(),
                    );
                }
                let (mut pointer, mut current) = if indices.is_empty() {
                    let location = self.location(root)?;
                    (location.symbol, location.ty)
                } else {
                    let Some(array) = array else {
                        return Err("llvm backend: missing array mode".to_owned());
                    };
                    let pointer = self.array_index_pointer(root, indices, array)?;
                    let element = match array {
                        Type::Array(array) => array.element.ty(),
                        Type::MultiArray(array) => array.element.ty(),
                        _ => {
                            return Err(
                                "llvm backend: structure field base is not an array".to_owned()
                            )
                        }
                    };
                    (pointer, llvm_type(&element, self.modes)?)
                };
                for field in path {
                    let (next, field_ty) = self.field_pointer_from(pointer, current, field)?;
                    pointer = next;
                    current = field_ty;
                }
                let expected = llvm_type(ty, self.modes)?;
                if current != expected {
                    return Err("llvm backend: field assignment type mismatch".to_owned());
                }
                let task_lock = if indices.is_empty() {
                    let location = self.location(root)?;
                    if let LlvmType::Moreta(id) = location.ty {
                        if self.modes.get_moreta(id).kind == crate::ast::MoretaKind::Task {
                            let lock = self.temp("task_field_lock");
                            self.inst(&format!(
                                "{} = call ptr @z_region_lock(ptr {})",
                                lock, location.symbol
                            ));
                            self.inst(&format!("call void @z_lock_enter(ptr {})", lock));
                            Some(lock)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let LlvmType::Text { length, .. } = expected {
                    let value = self.expr(value)?;
                    self.text_assign(&pointer, length, &value)?;
                } else if matches!(expected, LlvmType::PowerSet) {
                    let value = self.expr(value)?;
                    self.ps_assign(&pointer, &value)?;
                } else if expected == LlvmType::Association {
                    let value = self.expr(value)?;
                    self.assoc_assign(&pointer, &value)?;
                } else if matches!(expected, LlvmType::Access { .. }) {
                    let value = self.expr(value)?;
                    self.access_assign(&pointer, &value)?;
                } else if expected == LlvmType::Ptr || self.type_owns(expected)? {
                    self.store_owned_value(&pointer, expected, value)?;
                } else {
                    let value = self.expr(value)?;
                    let value = self.convert(value, expected)?;
                    let value = self.check_int_type(ty, value)?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        expected.text(),
                        value.repr,
                        pointer
                    ));
                }
                if let Some(lock) = task_lock {
                    self.inst(&format!("call void @z_lock_leave(ptr {})", lock));
                }
            }
            Stmt::Assign {
                target:
                    ir::AssignTarget::Index {
                        name,
                        indices,
                        array,
                        ty,
                    },
                op,
                value,
                ..
            } => {
                if *op != crate::ast::AssignOp::Assign {
                    return Err(
                        "llvm backend: compound array element assignment is not supported yet"
                            .to_owned(),
                    );
                }
                let pointer = self.array_index_pointer(name, indices, array)?;
                let element_ty = llvm_type(ty, self.modes)?;
                if element_ty == LlvmType::PowerSet {
                    let value = self.expr(value)?;
                    self.ps_assign(&pointer, &value)?;
                } else if element_ty == LlvmType::Ptr || self.type_owns(element_ty)? {
                    self.store_owned_value(&pointer, element_ty, value)?;
                } else {
                    let value = self.expr(value)?;
                    let value = self.convert(value, element_ty)?;
                    let value = self.check_int_type(ty, value)?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        element_ty.text(),
                        value.repr,
                        pointer
                    ));
                }
            }
            Stmt::Assign {
                target: ir::AssignTarget::Var(name),
                op,
                value,
                ..
            } => {
                let local = self.local(name)?;
                if local.ty.is_array() {
                    if *op != crate::ast::AssignOp::Assign {
                        return Err(
                            "llvm backend: compound array assignment is not supported yet"
                                .to_owned(),
                        );
                    }
                    self.store_array(&local.symbol, local.ty, value)?;
                    return Ok(());
                }
                if let LlvmType::Text { length, .. } = local.ty {
                    if *op != crate::ast::AssignOp::Assign {
                        return Err(
                            "llvm backend: compound text assignment is not supported yet"
                                .to_owned(),
                        );
                    }
                    let value = self.expr(value)?;
                    self.check_bound(&value, local.bound)?;
                    self.text_assign(&local.symbol, length, &value)?;
                    return Ok(());
                }
                if matches!(local.ty, LlvmType::PowerSet) {
                    if *op != crate::ast::AssignOp::Assign {
                        return Err(
                            "llvm backend: compound powerset assignment is not supported yet"
                                .to_owned(),
                        );
                    }
                    let value = self.expr(value)?;
                    self.ps_assign(&local.symbol, &value)?;
                    return Ok(());
                }
                if local.ty == LlvmType::Association {
                    if *op != crate::ast::AssignOp::Assign {
                        return Err(
                            "llvm backend: compound association assignment is not supported yet"
                                .to_owned(),
                        );
                    }
                    let value = self.expr(value)?;
                    self.assoc_assign(&local.symbol, &value)?;
                    return Ok(());
                }
                if matches!(local.ty, LlvmType::Access { .. }) {
                    if *op != crate::ast::AssignOp::Assign {
                        return Err(
                            "llvm backend: compound access assignment is not supported yet"
                                .to_owned(),
                        );
                    }
                    let value = self.expr(value)?;
                    self.access_assign(&local.symbol, &value)?;
                    return Ok(());
                }
                if let LlvmType::Struct(_) = local.ty {
                    if *op != crate::ast::AssignOp::Assign {
                        return Err(
                            "llvm backend: compound structure assignment is not supported yet"
                                .to_owned(),
                        );
                    }
                    if self.type_owns(local.ty)? {
                        let value = self.expr(value)?;
                        let value = self.convert(value, local.ty)?;
                        let source = self.struct_value_pointer(value, local.ty)?;
                        self.copy_struct(&local.symbol.clone(), &source, local.ty)?;
                        return Ok(());
                    }
                }
                if local.ty == LlvmType::Ptr {
                    if *op == crate::ast::AssignOp::Assign {
                        let value = self.expr(value)?;
                        self.check_bound(&value, local.bound)?;
                        self.string_assign(&local.symbol, &value.repr);
                        return Ok(());
                    }
                    if *op == crate::ast::AssignOp::Concat {
                        let current = self.temp("concat_old");
                        self.inst(&format!("{} = load ptr, ptr {}", current, local.symbol));
                        let value = self.expr(value)?;
                        let result = self.temp("concat_assign");
                        self.inst(&format!(
                            "{} = call ptr @z_concat(ptr {}, ptr {})",
                            result, current, value.repr
                        ));
                        let result = self.own_string(result);
                        self.check_bound(&result, local.bound)?;
                        self.string_assign(&local.symbol, &result.repr);
                        return Ok(());
                    }
                    return Err(
                        "llvm backend: this compound string assignment is not supported".to_owned(),
                    );
                }
                let mut value = self.expr(value)?;
                if *op != crate::ast::AssignOp::Assign {
                    let current = self.temp("assign_old");
                    self.inst(&format!(
                        "{} = load {}, ptr {}",
                        current,
                        local.ty.text(),
                        local.symbol
                    ));
                    let current_ty = match local.ty {
                        LlvmType::Range { .. } => LlvmType::I64,
                        ty => ty,
                    };
                    value = self.binary_values(
                        match op {
                            crate::ast::AssignOp::Add => BinaryOp::Add,
                            crate::ast::AssignOp::Sub => BinaryOp::Sub,
                            crate::ast::AssignOp::Mul => BinaryOp::Mul,
                            crate::ast::AssignOp::Div => BinaryOp::Div,
                            crate::ast::AssignOp::Concat => {
                                if local.ty != LlvmType::Ptr {
                                    return Err(
                                        "llvm backend: `//=` requires a string target".to_owned()
                                    );
                                }
                                let current = self.temp("concat_old");
                                self.inst(&format!("{} = load ptr, ptr {}", current, local.symbol));
                                let result = self.temp("concat_assign");
                                self.inst(&format!(
                                    "{} = call ptr @z_concat(ptr {}, ptr {})",
                                    result, current, value.repr
                                ));
                                self.inst(&format!("store ptr {}, ptr {}", result, local.symbol));
                                return Ok(());
                            }
                            crate::ast::AssignOp::Assign => unreachable!(),
                        },
                        Value {
                            repr: current,
                            ty: current_ty,
                        },
                        value,
                    )?;
                }
                let value = self.convert(value, local.ty)?;
                self.check_bound(&value, local.bound)?;
                let value = self.check_int_symbol(&local.symbol.clone(), value)?;
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    local.ty.text(),
                    value.repr,
                    local.symbol
                ));
            }
            Stmt::Assert { condition, .. } => {
                let condition = self.expr(condition)?;
                let ok = self.new_label("assert_ok");
                let fail = self.new_label("assert_fail");
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    condition.repr, ok, fail
                ));
                self.terminated = true;
                self.start_block(&fail);
                let code = self.string_constant("ASSERTFAIL");
                let message = self.string_constant("assertion failed");
                self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
                self.inst("unreachable");
                self.terminated = true;
                self.start_block(&ok);
            }
            Stmt::Call { call, .. } => {
                let value = self.expr(call)?;
                let _ = value;
            }
            Stmt::Return { value, .. } => {
                if let Some(value) = value {
                    let Some((symbol, ty)) = self.result.clone() else {
                        return Err(
                            "llvm backend: RETURN with a value outside a value procedure"
                                .to_owned(),
                        );
                    };
                    if ty.is_array() {
                        let value = self.array_value(value, ty)?;
                        self.copy_array_into(&symbol, ty, &value)?;
                    } else if ty == LlvmType::PowerSet {
                        let value = self.expr(value)?;
                        self.ps_assign(&symbol, &value)?;
                    } else if matches!(ty, LlvmType::Struct(_)) && self.type_owns(ty)? {
                        let value = self.expr(value)?;
                        let value = self.convert(value, ty)?;
                        let source = self.struct_value_pointer(value, ty)?;
                        self.copy_struct(&symbol, &source, ty)?;
                    } else {
                        let value = self.expr(value)?;
                        let value = self.convert(value, ty)?;
                        let value = match self.result_kind {
                            Some(kind) => self.check_int_kind(value, kind)?,
                            None => value,
                        };
                        if ty == LlvmType::Ptr {
                            self.string_assign(&symbol, &value.repr);
                        } else {
                            self.inst(&format!(
                                "store {} {}, ptr {}",
                                ty.text(),
                                value.repr,
                                symbol
                            ));
                        }
                    }
                }
                if let Some(mark) = self.function_cleanup.clone() {
                    self.cleanup_run(&mark);
                }
                self.br(&self.return_label.clone());
            }
            Stmt::Result { value, .. } => {
                let Some((symbol, ty)) = self.result.clone() else {
                    return Err("llvm backend: RESULT outside a value procedure".to_owned());
                };
                if ty.is_array() {
                    let value = self.array_value(value, ty)?;
                    self.copy_array_into(&symbol, ty, &value)?;
                } else if ty == LlvmType::PowerSet {
                    let value = self.expr(value)?;
                    self.ps_assign(&symbol, &value)?;
                } else if matches!(ty, LlvmType::Struct(_)) && self.type_owns(ty)? {
                    let value = self.expr(value)?;
                    let value = self.convert(value, ty)?;
                    let source = self.struct_value_pointer(value, ty)?;
                    self.copy_struct(&symbol, &source, ty)?;
                } else {
                    let value = self.expr(value)?;
                    let value = self.convert(value, ty)?;
                    let value = match self.result_kind {
                        Some(kind) => self.check_int_kind(value, kind)?,
                        None => value,
                    };
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        ty.text(),
                        value.repr,
                        symbol
                    ));
                }
            }
            Stmt::If {
                branches,
                else_actions,
                ..
            } => {
                let end = self.new_label("if_end");
                for (index, branch) in branches.iter().enumerate() {
                    let then = self.new_label("if_then");
                    let next = self.new_label("if_next");
                    let condition = self.expr(&branch.condition)?;
                    self.inst(&format!(
                        "br i1 {}, label %{}, label %{}",
                        condition.repr, then, next
                    ));
                    self.terminated = true;
                    self.start_block(&then);
                    self.scopes.push(HashMap::new());
                    self.stmts(&branch.body)?;
                    self.scopes.pop();
                    if !self.terminated {
                        self.br(&end);
                    }
                    self.start_block(&next);
                    let _ = index;
                }
                if let Some(actions) = else_actions {
                    self.scopes.push(HashMap::new());
                    self.stmts(actions)?;
                    self.scopes.pop();
                }
                if !self.terminated {
                    self.br(&end);
                }
                self.start_block(&end);
            }
            Stmt::Do { control, body, .. } => self.do_loop(control, body)?,
            Stmt::Case {
                selectors,
                alternatives,
                else_actions,
                ..
            } => self.case_stmt(selectors, alternatives, else_actions.as_deref())?,
            Stmt::Exit { label, .. } => {
                let (target, mark) = if let Some(label) = label {
                    self.labels
                        .iter()
                        .rev()
                        .find(|(name, _, _)| name == label)
                        .map(|(_, target, mark)| (target.clone(), mark.clone()))
                        .ok_or_else(|| format!("llvm backend: unknown labelled EXIT `{label}`"))?
                } else {
                    self.break_labels.last().cloned().ok_or_else(|| {
                        "llvm backend: EXIT outside a loop is not supported yet".to_owned()
                    })?
                };
                self.cleanup_run(&mark);
                self.br(&target);
            }
            Stmt::Labelled { label, action, .. } => {
                let end = self.new_label("label_end");
                let mark = self.cleanup_mark();
                self.labels.push((label.clone(), end.clone(), mark.clone()));
                self.stmt(action)?;
                if !self.terminated {
                    self.cleanup_run(&mark);
                    self.br(&end);
                }
                self.start_block(&end);
                self.labels.pop();
            }
            Stmt::Begin {
                declarations,
                actions,
                ..
            } => {
                let mark = self.cleanup_mark();
                self.scopes.push(HashMap::new());
                self.locals(declarations)?;
                self.stmts(actions)?;
                if !self.terminated {
                    self.cleanup_run(&mark);
                }
                self.scopes.pop();
            }
            Stmt::Empty { .. } => {}
            Stmt::Module {
                declarations,
                actions,
                ..
            } => {
                // Nested modules export their declarations into the enclosing
                // reach. Keep them in the current scope so sibling SEIZEs and
                // later actions can resolve them.
                self.locals(declarations)?;
                self.stmts(actions)?;
            }
            Stmt::Timing {
                duration,
                absolute,
                body,
                timeout,
                span,
            } => self.timing_stmt(*span, duration, *absolute, body, timeout)?,
            Stmt::Cycle { duration, body, .. } => {
                let duration = self.expr(duration)?;
                let duration = self.convert(duration, LlvmType::I64)?.repr;
                let start = self.new_label("cycle_start");
                let end = self.new_label("cycle_end");
                let mark = self.cleanup_mark();
                self.break_labels.push((end.clone(), mark.clone()));
                if !self.terminated {
                    self.br(&start);
                }
                self.start_block(&start);
                self.stmts(body)?;
                if !self.terminated {
                    self.inst(&format!("call void @z_sleep_ms(i64 {})", duration));
                    self.cleanup_run(&mark);
                    self.br(&start);
                }
                self.break_labels.pop();
                self.start_block(&end);
            }
            Stmt::Send {
                signal,
                values,
                target,
                priority,
                ..
            } => {
                let count = values.len();
                let array = self.temp("send_values");
                if count == 0 {
                    self.inst(&format!("{} = alloca i64", array));
                } else {
                    self.inst(&format!("{} = alloca [{} x i64]", array, count));
                    for (index, value) in values.iter().enumerate() {
                        let value = self.expr(value)?;
                        let value = self.convert(value, LlvmType::I64)?;
                        let slot = self.temp("send_value_slot");
                        self.inst(&format!(
                            "{} = getelementptr [{} x i64], ptr {}, i64 0, i64 {}",
                            slot, count, array, index
                        ));
                        self.inst(&format!("store i64 {}, ptr {}", value.repr, slot));
                    }
                }
                let data = self.temp("send_values_data");
                self.inst(&format!(
                    "{} = getelementptr [{} x i64], ptr {}, i64 0, i64 0",
                    data,
                    count.max(1),
                    array
                ));
                let priority = match priority {
                    Some(priority) => {
                        let value = self.expr(priority)?;
                        self.convert(value, LlvmType::I64)?.repr
                    }
                    None => "0".to_owned(),
                };
                if let Some(symbol) = self.signals.get(&(self.module, signal.clone())).cloned() {
                    let target_pointer = match target {
                        Some(target) => {
                            let value = self.expr(target)?;
                            if value.ty != LlvmType::Ref {
                                return Err(
                                    "llvm backend: SEND target must be an INSTANCE".to_owned()
                                );
                            }
                            value.repr
                        }
                        None => "null".to_owned(),
                    };
                    self.inst(&format!(
                        "call void @z_signal_send(ptr {}, ptr {}, i64 {}, ptr {}, i64 {})",
                        symbol, data, count, target_pointer, priority
                    ));
                } else if let Some(symbol) =
                    self.buffers.get(&(self.module, signal.clone())).cloned()
                {
                    self.inst(&format!(
                        "call void @z_buffer_send(ptr {}, ptr {}, i64 {}, i64 {})",
                        symbol, data, count, priority
                    ));
                } else {
                    return Err(format!(
                        "llvm backend: signal/buffer send `{signal}` is not supported yet"
                    ));
                }
            }
            Stmt::ReceiveCase {
                set,
                alternatives,
                else_actions,
                ..
            } => {
                let count = alternatives.len();
                let entries = self.temp("receive_entries");
                if count == 0 {
                    self.inst(&format!("{} = alloca %ZReceiveEntry", entries));
                } else {
                    self.inst(&format!(
                        "{} = alloca [{} x %ZReceiveEntry]",
                        entries, count
                    ));
                    for (index, alternative) in alternatives.iter().enumerate() {
                        let (kind, symbol) = if let Some(symbol) = self
                            .signals
                            .get(&(self.module, alternative.signal.clone()))
                            .cloned()
                        {
                            (0i32, symbol)
                        } else if let Some(symbol) = self
                            .buffers
                            .get(&(self.module, alternative.signal.clone()))
                            .cloned()
                        {
                            (1i32, symbol)
                        } else {
                            return Err(format!(
                                "llvm backend: unknown signal or buffer `{}`",
                                alternative.signal
                            ));
                        };
                        let slot = self.temp("receive_entry");
                        self.inst(&format!(
                            "{} = getelementptr [{} x %ZReceiveEntry], ptr {}, i64 0, i64 {}",
                            slot, count, entries, index
                        ));
                        let kind_slot = self.temp("receive_entry_kind");
                        self.inst(&format!(
                            "{} = getelementptr %ZReceiveEntry, ptr {}, i32 0, i32 0",
                            kind_slot, slot
                        ));
                        self.inst(&format!("store i32 {}, ptr {}", kind, kind_slot));
                        let location_slot = self.temp("receive_entry_location");
                        self.inst(&format!(
                            "{} = getelementptr %ZReceiveEntry, ptr {}, i32 0, i32 1",
                            location_slot, slot
                        ));
                        self.inst(&format!("store ptr {}, ptr {}", symbol, location_slot));
                    }
                }
                let data = self.temp("receive_entries_data");
                self.inst(&format!(
                    "{} = getelementptr [{} x %ZReceiveEntry], ptr {}, i64 0, i64 0",
                    data,
                    count.max(1),
                    entries
                ));
                let max_values = alternatives
                    .iter()
                    .map(|alternative| alternative.bindings.len())
                    .max()
                    .unwrap_or(0);
                let values = self.temp("receive_values");
                self.inst(&format!(
                    "{} = alloca [{} x i64]",
                    values,
                    max_values.max(1)
                ));
                let block = if else_actions.is_some() { 0 } else { 1 };
                let selected = self.temp("receive_selected");
                self.inst(&format!(
                    "{} = call i32 @z_receive_mixed(ptr {}, i64 {}, ptr {}, i64 {}, i32 {})",
                    selected, data, count, values, max_values, block
                ));
                if let Some(set) = set {
                    let location = self.target_pointer(set)?;
                    let sender = self.temp("receive_sender");
                    self.inst(&format!("{} = call ptr @z_last_sender()", sender));
                    self.inst(&format!("store ptr {}, ptr {}", sender, location));
                }
                let end = self.new_label("receive_end");
                if else_actions.is_none() {
                    let timeout = self.new_label("receive_timeout");
                    let ready = self.new_label("receive_ready");
                    let expired = self.temp("receive_expired");
                    self.inst(&format!("{} = icmp slt i32 {}, 0", expired, selected));
                    self.inst(&format!(
                        "br i1 {}, label %{}, label %{}",
                        expired, timeout, ready
                    ));
                    self.terminated = true;
                    self.start_block(&timeout);
                    let name = self.string_constant("Z200_TIMEOUT");
                    self.inst(&format!("call void @z_throw(ptr {})", name));
                    self.inst("unreachable");
                    self.terminated = true;
                    self.start_block(&ready);
                }
                let mut dispatch = false;
                if else_actions.is_some() {
                    let else_label = self.new_label("receive_else");
                    let no_message = self.temp("receive_empty");
                    self.inst(&format!("{} = icmp slt i32 {}, 0", no_message, selected));
                    let ready = self.new_label("receive_ready");
                    self.inst(&format!(
                        "br i1 {}, label %{}, label %{}",
                        no_message, else_label, ready
                    ));
                    self.terminated = true;
                    self.start_block(&else_label);
                    self.stmts(else_actions.as_ref().expect("else actions"))?;
                    if !self.terminated {
                        self.br(&end);
                    }
                    self.start_block(&ready);
                    dispatch = true;
                }
                let _ = dispatch;
                for (index, alternative) in alternatives.iter().enumerate() {
                    let next = self.new_label("receive_next");
                    let body = self.new_label("receive_body");
                    let condition = self.temp("receive_match");
                    self.inst(&format!(
                        "{} = icmp eq i32 {}, {}",
                        condition, selected, index
                    ));
                    self.inst(&format!(
                        "br i1 {}, label %{}, label %{}",
                        condition, body, next
                    ));
                    self.terminated = true;
                    self.start_block(&body);
                    let binding_types = if let Some(types) = self
                        .signal_types
                        .get(&(self.module, alternative.signal.clone()))
                    {
                        types.clone()
                    } else {
                        self.buffer_types
                            .get(&(self.module, alternative.signal.clone()))
                            .cloned()
                            .ok_or_else(|| {
                                format!(
                                    "llvm backend: unknown signal or buffer `{}`",
                                    alternative.signal
                                )
                            })?
                    };
                    self.scopes.push(HashMap::new());
                    for (position, binding) in alternative.bindings.iter().enumerate() {
                        let ty = binding_types
                            .get(position)
                            .copied()
                            .map(|ty| llvm_type(&ty, self.modes))
                            .transpose()?
                            .ok_or_else(|| {
                                "llvm backend: signal binding mode mismatch".to_owned()
                            })?;
                        let slot = self.temp("receive_value_slot");
                        self.inst(&format!(
                            "{} = getelementptr [{} x i64], ptr {}, i64 0, i64 {}",
                            slot,
                            max_values.max(1),
                            values,
                            position
                        ));
                        let loaded = self.temp("receive_value");
                        self.inst(&format!("{} = load i64, ptr {}", loaded, slot));
                        let local = self.temp(&format!("{}_addr", ident(binding)));
                        self.inst(&format!("{} = alloca {}", local, ty.text()));
                        match ty {
                            LlvmType::Ptr => {
                                return Err(
                                    "llvm backend: string-valued signal bindings are not supported yet"
                                        .to_owned(),
                                );
                            }
                            _ => {
                                let value = self.convert(
                                    Value {
                                        repr: loaded,
                                        ty: LlvmType::I64,
                                    },
                                    ty,
                                )?;
                                self.inst(&format!(
                                    "store {} {}, ptr {}",
                                    ty.text(),
                                    value.repr,
                                    local
                                ));
                            }
                        }
                        self.scopes.last_mut().expect("scope").insert(
                            binding.clone(),
                            Local {
                                symbol: local,
                                ty,
                                bound: None,
                            },
                        );
                    }
                    self.stmts(&alternative.actions)?;
                    self.scopes.pop();
                    if !self.terminated {
                        self.br(&end);
                    }
                    self.start_block(&next);
                }
                self.br(&end);
                self.start_block(&end);
            }
            Stmt::Delay {
                event, priority, ..
            } => {
                let location = self.location(event)?;
                let priority = match priority {
                    Some(priority) => {
                        let value = self.expr(priority)?;
                        self.convert(value, LlvmType::I64)?.repr
                    }
                    None => "0".to_owned(),
                };
                let held_lock = self.method_lock.clone().filter(|_| {
                    self.self_mode
                        .map(|mode| {
                            self.modes.get_moreta(mode).kind == crate::ast::MoretaKind::Region
                        })
                        .unwrap_or(false)
                });
                if let Some((lock, object, components)) = &held_lock {
                    self.commit_moreta_components(
                        self.self_mode.expect("method mode"),
                        object,
                        components,
                    )?;
                    self.inst(&format!("call void @z_lock_leave(ptr {})", lock));
                }
                let timed_out = self.temp("delay_timeout");
                self.inst(&format!(
                    "{} = call i32 @z_event_wait(ptr {}, i64 {})",
                    timed_out, location.symbol, priority
                ));
                if let Some((lock, object, components)) = &held_lock {
                    self.inst(&format!("call void @z_lock_enter(ptr {})", lock));
                    self.reload_moreta_components(
                        self.self_mode.expect("method mode"),
                        object,
                        components,
                    )?;
                }
                let ok = self.new_label("delay_ok");
                let fail = self.new_label("delay_timeout_throw");
                let condition = self.temp("delay_expired");
                self.inst(&format!("{} = icmp ne i32 {}, 0", condition, timed_out));
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    condition, fail, ok
                ));
                self.terminated = true;
                self.start_block(&fail);
                let name = self.string_constant("Z200_TIMEOUT");
                self.inst(&format!("call void @z_throw(ptr {})", name));
                self.inst("unreachable");
                self.terminated = true;
                self.start_block(&ok);
            }
            Stmt::Continue { event, .. } => {
                let location = self.location(event)?;
                self.inst(&format!(
                    "call void @z_event_continue(ptr {})",
                    location.symbol
                ));
            }
            Stmt::DelayCase {
                alternatives,
                priority,
                ..
            } => {
                let priority = match priority {
                    Some(priority) => {
                        let value = self.expr(priority)?;
                        self.convert(value, LlvmType::I64)?.repr
                    }
                    None => "0".to_owned(),
                };
                let mut entries = Vec::new();
                for (index, alternative) in alternatives.iter().enumerate() {
                    for event in &alternative.events {
                        let location = self.location(event)?;
                        entries.push((location.symbol, index));
                    }
                }
                let count = entries.len();
                let array = self.temp("delay_events");
                if count == 0 {
                    self.inst(&format!("{} = alloca ptr", array));
                } else {
                    self.inst(&format!("{} = alloca [{} x ptr]", array, count));
                    for (position, (pointer, _)) in entries.iter().enumerate() {
                        let slot = self.temp("delay_event_slot");
                        self.inst(&format!(
                            "{} = getelementptr [{} x ptr], ptr {}, i64 0, i64 {}",
                            slot, count, array, position
                        ));
                        self.inst(&format!("store ptr {}, ptr {}", pointer, slot));
                    }
                }
                let data = self.temp("delay_events_data");
                self.inst(&format!(
                    "{} = getelementptr [{} x ptr], ptr {}, i64 0, i64 0",
                    data,
                    count.max(1),
                    array
                ));
                let selected = self.temp("delay_selected");
                self.inst(&format!(
                    "{} = call i32 @z_delay_case(ptr {}, i64 {}, i64 {})",
                    selected, data, count, priority
                ));
                let timeout = self.new_label("delay_case_timeout");
                let timed_out = self.temp("delay_case_timed_out");
                self.inst(&format!("{} = icmp slt i32 {}, 0", timed_out, selected));
                let ready = self.new_label("delay_case_ready");
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    timed_out, timeout, ready
                ));
                self.terminated = true;
                self.start_block(&timeout);
                let name = self.string_constant("Z200_TIMEOUT");
                self.inst(&format!("call void @z_throw(ptr {})", name));
                self.inst("unreachable");
                self.terminated = true;
                self.start_block(&ready);
                let end = self.new_label("delay_case_end");
                for (index, alternative) in alternatives.iter().enumerate() {
                    let next = self.new_label("delay_case_next");
                    let body = self.new_label("delay_case_body");
                    let condition = self.temp("delay_case_match");
                    self.inst(&format!(
                        "{} = icmp eq i32 {}, {}",
                        condition, selected, index
                    ));
                    self.inst(&format!(
                        "br i1 {}, label %{}, label %{}",
                        condition, body, next
                    ));
                    self.terminated = true;
                    self.start_block(&body);
                    self.stmts(&alternative.actions)?;
                    if !self.terminated {
                        self.br(&end);
                    }
                    self.start_block(&next);
                }
                self.br(&end);
                self.start_block(&end);
            }
            Stmt::Start {
                process,
                args,
                passing,
                ..
            } => {
                let sig = self
                    .processes
                    .get(&(self.module, process.clone()))
                    .cloned()
                    .ok_or_else(|| format!("llvm backend: unknown process `{process}`"))?;
                if args.len() != sig.params.len() {
                    return Err("llvm backend: process argument count mismatch".to_owned());
                }
                if passing
                    .iter()
                    .any(|mode| !matches!(mode, Passing::In | Passing::Loc))
                {
                    return Err(
                        "llvm backend: OUT/INOUT process parameters are not supported yet"
                            .to_owned(),
                    );
                }
                let env = self.temp("process_env");
                self.inst(&format!("{} = alloca {}", env, sig.env_type));
                for (index, ((arg, ty), passing)) in
                    args.iter().zip(&sig.params).zip(&sig.passing).enumerate()
                {
                    let field = self.temp("process_env_field");
                    self.inst(&format!(
                        "{} = getelementptr {}, ptr {}, i32 0, i32 {}",
                        field, sig.env_type, env, index
                    ));
                    if *passing == Passing::Loc {
                        let pointer = self.expr_location_pointer(arg)?;
                        self.inst(&format!("store ptr {}, ptr {}", pointer, field));
                    } else {
                        let value = self.expr(arg)?;
                        let value = self.convert(value, *ty)?;
                        self.inst(&format!(
                            "store {} {}, ptr {}",
                            ty.text(),
                            value.repr,
                            field
                        ));
                    }
                }
                let size_ptr = self.temp("process_env_size_ptr");
                self.inst(&format!(
                    "{} = getelementptr [1 x {}], ptr null, i64 1",
                    size_ptr, sig.env_type
                ));
                let size = self.temp("process_env_size");
                self.inst(&format!("{} = ptrtoint ptr {} to i64", size, size_ptr));
                let started = self.temp("process");
                self.inst(&format!(
                    "{} = call ptr @z_process_start(ptr {}, ptr {}, i64 {})",
                    started, sig.symbol, env, size
                ));
            }
            Stmt::Stop { .. } => {
                if self.in_process {
                    self.inst("call void @z_process_stop()");
                    self.inst("unreachable");
                    self.terminated = true;
                } else {
                    self.inst("call void @z_runtime_terminate()");
                    self.br(&self.return_label.clone());
                }
            }
            Stmt::Cause { name, .. } => {
                let name = self.string_constant(name);
                self.inst(&format!("call void @z_throw(ptr {})", name));
                self.inst("unreachable");
                self.terminated = true;
            }
            Stmt::Handled { action, span } => {
                let key = handler_key(action, *span);
                self.handled(key, std::slice::from_ref(action.as_ref()))?;
            }
        }
        Ok(())
    }

    fn case_stmt(
        &mut self,
        selectors: &[Node],
        alternatives: &[ir::CaseAlternativeIr],
        else_actions: Option<&[Stmt]>,
    ) -> Result<(), String> {
        let mut values = Vec::with_capacity(selectors.len());
        for selector in selectors {
            values.push(self.expr(selector)?);
        }
        let mut explicit = Vec::with_capacity(values.len());
        for (index, value) in values.iter().enumerate() {
            let mut groups = Vec::new();
            for alternative in alternatives {
                let Some(labels) = alternative.labels.get(index) else {
                    continue;
                };
                let mut conditions = Vec::new();
                let mut complete = true;
                for label in labels {
                    match self.label_condition(label, value, None)? {
                        Some(condition) => conditions.push(condition),
                        None => {
                            complete = false;
                            break;
                        }
                    }
                }
                if complete && !conditions.is_empty() {
                    groups.push(self.or_conditions(conditions));
                }
            }
            explicit.push(if groups.is_empty() {
                None
            } else {
                Some(self.or_conditions(groups))
            });
        }

        let end = self.new_label("case_end");
        for alternative in alternatives {
            let next = self.new_label("case_next");
            let body = self.new_label("case_body");
            let mut groups = Vec::new();
            for (index, value) in values.iter().enumerate() {
                let Some(labels) = alternative.labels.get(index) else {
                    return Err("llvm backend: CASE label/selector mismatch".to_owned());
                };
                let mut conditions = Vec::new();
                for label in labels {
                    if let Some(condition) =
                        self.label_condition(label, value, explicit[index].as_deref())?
                    {
                        conditions.push(condition);
                    }
                }
                groups.push(if conditions.is_empty() {
                    "true".to_owned()
                } else {
                    self.or_conditions(conditions)
                });
            }
            let condition = self.and_conditions(groups);
            self.inst(&format!(
                "br i1 {}, label %{}, label %{}",
                condition, body, next
            ));
            self.terminated = true;
            self.start_block(&body);
            self.scopes.push(HashMap::new());
            self.stmts(&alternative.body)?;
            self.scopes.pop();
            if !self.terminated {
                self.br(&end);
            }
            self.start_block(&next);
        }
        if let Some(actions) = else_actions {
            self.scopes.push(HashMap::new());
            self.stmts(actions)?;
            self.scopes.pop();
        }
        if !self.terminated {
            self.br(&end);
        }
        self.start_block(&end);
        Ok(())
    }

    fn label_condition(
        &mut self,
        label: &crate::ast::CaseLabel,
        selector: &Value,
        explicit: Option<&str>,
    ) -> Result<Option<String>, String> {
        use crate::ast::CaseLabel;
        match label {
            CaseLabel::Any => Ok(Some("true".to_owned())),
            CaseLabel::Else => Ok(Some(match explicit {
                Some(condition) => {
                    let tmp = self.temp("case_else");
                    self.inst(&format!("{} = xor i1 {}, true", tmp, condition));
                    tmp
                }
                None => return Ok(None),
            })),
            CaseLabel::Value(value) => {
                if selector.ty != LlvmType::I64 {
                    return Err(
                        "llvm backend: integer CASE label requires an integer selector".to_owned(),
                    );
                }
                let tmp = self.temp("case_value");
                self.inst(&format!(
                    "{} = icmp eq i64 {}, {}",
                    tmp, selector.repr, value
                ));
                Ok(Some(tmp))
            }
            CaseLabel::Bool(value) => {
                if selector.ty != LlvmType::I1 {
                    return Err("llvm backend: BOOL CASE label requires a BOOL selector".to_owned());
                }
                let tmp = self.temp("case_bool");
                self.inst(&format!(
                    "{} = icmp eq i1 {}, {}",
                    tmp,
                    selector.repr,
                    if *value { "true" } else { "false" }
                ));
                Ok(Some(tmp))
            }
            CaseLabel::Char(value) => {
                if selector.ty != LlvmType::I32 {
                    return Err("llvm backend: CHAR CASE label requires a CHAR selector".to_owned());
                }
                let tmp = self.temp("case_char");
                self.inst(&format!(
                    "{} = icmp eq i32 {}, {}",
                    tmp, selector.repr, *value as u32
                ));
                Ok(Some(tmp))
            }
            CaseLabel::Range { low, high } => {
                if selector.ty != LlvmType::I64 {
                    return Err(
                        "llvm backend: integer CASE range requires an integer selector".to_owned(),
                    );
                }
                self.range_condition(selector, "i64", *low, *high)
            }
            CaseLabel::CharRange { low, high } => {
                if selector.ty != LlvmType::I32 {
                    return Err("llvm backend: CHAR CASE range requires a CHAR selector".to_owned());
                }
                self.range_condition(selector, "i32", *low as i128, *high as i128)
            }
        }
    }

    fn range_condition(
        &mut self,
        selector: &Value,
        ty: &str,
        low: i128,
        high: i128,
    ) -> Result<Option<String>, String> {
        let low_ok = self.temp("case_low");
        let high_ok = self.temp("case_high");
        self.inst(&format!(
            "{} = icmp sge {} {}, {}",
            low_ok, ty, selector.repr, low
        ));
        self.inst(&format!(
            "{} = icmp sle {} {}, {}",
            high_ok, ty, selector.repr, high
        ));
        let both = self.temp("case_range");
        self.inst(&format!("{} = and i1 {}, {}", both, low_ok, high_ok));
        Ok(Some(both))
    }

    fn or_conditions(&mut self, mut conditions: Vec<String>) -> String {
        let mut result = conditions.remove(0);
        for condition in conditions {
            let tmp = self.temp("case_or");
            self.inst(&format!("{} = or i1 {}, {}", tmp, result, condition));
            result = tmp;
        }
        result
    }

    fn and_conditions(&mut self, mut conditions: Vec<String>) -> String {
        let mut result = conditions.remove(0);
        for condition in conditions {
            let tmp = self.temp("case_and");
            self.inst(&format!("{} = and i1 {}, {}", tmp, result, condition));
            result = tmp;
        }
        result
    }

    fn expr_location_pointer(&mut self, expr: &ir::Expr) -> Result<String, String> {
        match expr {
            ir::Expr::Name { name, .. } => Ok(self.location(name)?.symbol),
            ir::Expr::Field { base, field, .. } => {
                let (pointer, _) = self.field_pointer(base, field)?;
                Ok(pointer)
            }
            ir::Expr::Index {
                name,
                indices,
                array,
                ..
            } => self.array_index_pointer(name, indices, array),
            ir::Expr::Deref { base, .. } => {
                let reference = self.expr(base)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: dereference requires a reference".to_owned());
                }
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                Ok(checked)
            }
            ir::Expr::DerefIndex {
                reference,
                indices,
                array,
                ..
            } => {
                let reference = self.expr(reference)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: indexed dereference requires a reference".to_owned());
                }
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                let base_ty = llvm_type(array, self.modes)?;
                self.pointer_index(checked, base_ty, indices, array)
            }
            _ => Err("llvm backend: OUT, INOUT, and LOC arguments must be locations".to_owned()),
        }
    }

    fn target_pointer(&mut self, target: &ir::AssignTarget) -> Result<String, String> {
        match target {
            ir::AssignTarget::Var(name) => Ok(self.location(name)?.symbol),
            ir::AssignTarget::Index {
                name,
                indices,
                array,
                ..
            } => self.array_index_pointer(name, indices, array),
            ir::AssignTarget::Field {
                root,
                indices,
                array,
                path,
                ..
            } => {
                let (mut pointer, mut current) = if indices.is_empty() {
                    let location = self.location(root)?;
                    (location.symbol, location.ty)
                } else {
                    let Some(array) = array else {
                        return Err("llvm backend: missing array mode".to_owned());
                    };
                    let pointer = self.array_index_pointer(root, indices, array)?;
                    let element = match array {
                        Type::Array(array) => array.element.ty(),
                        Type::MultiArray(array) => array.element.ty(),
                        _ => {
                            return Err(
                                "llvm backend: structure field base is not an array".to_owned()
                            )
                        }
                    };
                    (pointer, llvm_type(&element, self.modes)?)
                };
                for field in path {
                    let (next, field_ty) = self.field_pointer_from(pointer, current, field)?;
                    pointer = next;
                    current = field_ty;
                }
                Ok(pointer)
            }
            ir::AssignTarget::Deref { reference, .. } => Ok(self.expr(reference)?.repr),
            ir::AssignTarget::DerefIndex {
                reference,
                indices,
                array,
                ..
            } => {
                let reference = self.expr(reference)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: indexed dereference requires a reference".to_owned());
                }
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                let base_ty = llvm_type(array, self.modes)?;
                self.pointer_index(checked, base_ty, indices, array)
            }
            ir::AssignTarget::DerefField {
                reference,
                path,
                ty: _,
            } => {
                let base_ty = match reference.ty() {
                    Some(Type::Ref(target)) => llvm_type(&target.ty(), self.modes)?,
                    Some(Type::Ptr) => {
                        return Err(
                            "llvm backend: PTR structure fields are not supported yet".to_owned()
                        )
                    }
                    _ => return Err("llvm backend: dereference requires a reference".to_owned()),
                };
                let reference = self.expr(reference)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: dereference requires a reference".to_owned());
                }
                let mut pointer = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    pointer, reference.repr
                ));
                let mut current = base_ty;
                for field in path {
                    let (next, field_ty) = self.field_pointer_from(pointer, current, field)?;
                    pointer = next;
                    current = field_ty;
                }
                Ok(pointer)
            }
            _ => Err("llvm backend: address-of target is not supported yet".to_owned()),
        }
    }

    fn imported_global(&self, name: &str) -> Option<Local> {
        let import = self.check.imports.get(&(self.module, name.to_owned()))?;
        if !matches!(import.kind, ImportedKind::Var(_)) {
            return None;
        }
        self.globals
            .get(&(import.module, import.name.clone()))
            .map(|global| Local {
                symbol: global.symbol.clone(),
                ty: global.ty,
                bound: global.bound,
            })
    }

    fn location(&self, name: &str) -> Result<Local, String> {
        self.find_local(name)
            .or_else(|| {
                self.globals
                    .get(&(self.module, name.to_owned()))
                    .map(|global| Local {
                        symbol: global.symbol.clone(),
                        ty: global.ty,
                        bound: global.bound,
                    })
            })
            .or_else(|| self.imported_global(name))
            .ok_or_else(|| format!("llvm backend: unknown location `{name}`"))
    }

    fn task_lock_for_expr(&mut self, base: &ir::Expr) -> Result<Option<String>, String> {
        let name = match base {
            ir::Expr::Name { name, .. } => name,
            _ => return Ok(None),
        };
        let location = self.location(name)?;
        if let LlvmType::Moreta(id) = location.ty {
            if self.modes.get_moreta(id).kind == crate::ast::MoretaKind::Task {
                let lock = self.temp("task_field_lock");
                self.inst(&format!(
                    "{} = call ptr @z_region_lock(ptr {})",
                    lock, location.symbol
                ));
                return Ok(Some(lock));
            }
        }
        Ok(None)
    }

    fn field_pointer(
        &mut self,
        base: &ir::Expr,
        field: &str,
    ) -> Result<(String, LlvmType), String> {
        match base {
            ir::Expr::Name { name, .. } => {
                self.check_defined_name(name)?;
                let location = self.location(name)?;
                self.field_pointer_from(location.symbol, location.ty, field)
            }
            ir::Expr::Field {
                base,
                field: parent,
                ..
            } => {
                let (pointer, ty) = self.field_pointer(base, parent)?;
                self.field_pointer_from(pointer, ty, field)
            }
            ir::Expr::Index {
                name,
                indices,
                array,
                ..
            } => {
                let pointer = self.array_index_pointer(name, indices, array)?;
                let element = match array {
                    Type::Array(array) => array.element.ty(),
                    Type::MultiArray(array) => array.element.ty(),
                    _ => {
                        return Err("llvm backend: structure field base is not an array".to_owned())
                    }
                };
                let ty = llvm_type(&element, self.modes)?;
                self.field_pointer_from(pointer, ty, field)
            }
            ir::Expr::Deref { base, ty, .. } => {
                let reference = self.expr(base)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: dereference requires a reference".to_owned());
                }
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                let ty = llvm_type(ty, self.modes)?;
                self.field_pointer_from(checked, ty, field)
            }
            ir::Expr::SelfField {
                component, path, ..
            } => {
                let symbol = self
                    .self_symbol
                    .clone()
                    .ok_or_else(|| "llvm backend: SELF outside a method".to_owned())?;
                let mode = self
                    .self_mode
                    .ok_or_else(|| "llvm backend: SELF outside a method".to_owned())?;
                let (mut pointer, mut ty) = if let Some(local) = self.find_local(component) {
                    (local.symbol, local.ty)
                } else {
                    self.field_pointer_from(symbol, LlvmType::Moreta(mode), component)?
                };
                for field in path {
                    let (next, next_ty) = self.field_pointer_from(pointer, ty, field)?;
                    pointer = next;
                    ty = next_ty;
                }
                self.field_pointer_from(pointer, ty, field)
            }
            _ => Err("llvm backend: field base is not supported yet".to_owned()),
        }
    }

    fn field_pointer_from(
        &mut self,
        pointer: String,
        ty: LlvmType,
        field: &str,
    ) -> Result<(String, LlvmType), String> {
        match ty {
            LlvmType::Struct(id) => {
                let mode = self.modes.get(id);
                let Some((index, info)) = mode
                    .fields
                    .iter()
                    .enumerate()
                    .find(|(_, info)| info.name == field)
                else {
                    return Err(format!(
                        "llvm backend: unknown field `{field}` in `{}`",
                        mode.name
                    ));
                };
                let field_ty = llvm_type(&info.ty, self.modes)?;
                let result = self.temp("field_ptr");
                self.inst(&format!(
                    "{} = getelementptr %struct.{}, ptr {}, i32 0, i32 {}",
                    result, id.0, pointer, index
                ));
                Ok((result, field_ty))
            }
            LlvmType::Moreta(id) => {
                let components = moreta_var_components(id, self.modes);
                let Some((index, (_, ty))) = components
                    .iter()
                    .enumerate()
                    .find(|(_, (name, _))| name == field)
                else {
                    return Err(format!(
                        "llvm backend: unknown component `{field}` in `{}`",
                        self.modes.get_moreta(id).name
                    ));
                };
                let field_ty = llvm_type(ty, self.modes)?;
                let result = self.temp("moreta_field_ptr");
                self.inst(&format!(
                    "{} = getelementptr %moreta.{}, ptr {}, i32 0, i32 {}",
                    result, id.0, pointer, index
                ));
                Ok((result, field_ty))
            }
            _ => {
                Err("llvm backend: field selection requires a structure or module mode".to_owned())
            }
        }
    }

    fn materialize_slice(
        &mut self,
        name: &str,
        offset: i128,
        count: i128,
        array: &crate::types::ArrayType,
    ) -> Result<Value, String> {
        let source = self.location(name)?;
        let (element, source_len) = source
            .ty
            .array_parts()
            .ok_or_else(|| format!("llvm backend: `{name}` is not an array"))?;
        let count = count.max(0) as usize;
        let temp = self.temp("slice");
        self.inst(&format!(
            "{} = alloca [{} x {}]",
            temp,
            count,
            element.text()
        ));
        for index in 0..count {
            let source_pointer = self.temp("slice_src");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                source_pointer,
                source_len,
                element.text(),
                source.symbol,
                offset + index as i128
            ));
            let value = self.temp("slice_value");
            self.inst(&format!(
                "{} = load {}, ptr {}",
                value,
                element.text(),
                source_pointer
            ));
            let target_pointer = self.temp("slice_dst");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                target_pointer,
                count,
                element.text(),
                temp,
                index
            ));
            self.inst(&format!(
                "store {} {}, ptr {}",
                element.text(),
                value,
                target_pointer
            ));
        }
        let element_kind = llvm_array_element(array.element.ty(), self.modes)?;
        Ok(Value {
            repr: temp,
            ty: LlvmType::Array(element_kind, count),
        })
    }

    fn slice_field(&mut self, slice: &str, index: usize) -> String {
        let value = self.temp("slice_field");
        self.inst(&format!(
            "{} = extractvalue %slice {}, {}",
            value, slice, index
        ));
        value
    }

    fn slice_check_len(&mut self, slice: &str, expected: &str) -> String {
        let len = self.slice_field(slice, 1);
        let ok = self.temp("slice_len_ok");
        self.inst(&format!("{} = icmp eq i64 {}, {}", ok, len, expected));
        let fail = self.new_label("slice_len_fail");
        let cont = self.new_label("slice_len_cont");
        self.inst(&format!("br i1 {}, label %{}, label %{}", ok, cont, fail));
        self.terminated = true;
        self.start_block(&fail);
        let code = self.string_constant("RANGEFAIL");
        let message = self.string_constant("array slice length mismatch");
        self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
        self.inst("unreachable");
        self.terminated = true;
        self.start_block(&cont);
        self.slice_field(slice, 0)
    }

    fn element_size(&mut self, element: ArrayElement) -> String {
        let pointer = self.temp("elem_size_ptr");
        self.inst(&format!(
            "{} = getelementptr [1 x {}], ptr null, i64 1",
            pointer,
            element.text()
        ));
        let size = self.temp("elem_size");
        self.inst(&format!("{} = ptrtoint ptr {} to i64", size, pointer));
        size
    }

    fn make_slice(
        &mut self,
        name: &str,
        first: &Node,
        last: &Node,
        up: bool,
        low: i128,
    ) -> Result<Value, String> {
        let location = self.location(name)?;
        let (element, len) = location
            .ty
            .array_parts()
            .ok_or_else(|| format!("llvm backend: `{name}` is not an array"))?;
        let high = low + len as i128 - 1;
        let first = self.expr(first)?;
        let first = self.convert(first, LlvmType::I64)?;
        let last = self.expr(last)?;
        let last = self.convert(last, LlvmType::I64)?;
        let size = self.element_size(element);
        let slot = self.temp("slice_slot");
        self.inst(&format!("{} = alloca %slice, align 8", slot));
        self.inst(&format!(
            "call void @z_slice_make(ptr sret(%slice) align 8 {}, ptr {}, i64 {}, i64 {}, i64 {}, i64 {}, i32 {}, i64 {})",
            slot,
            location.symbol,
            low,
            high,
            first.repr,
            last.repr,
            if up { 1 } else { 0 },
            size
        ));
        let slice = self.temp("slice");
        self.inst(&format!("{} = load %slice, ptr {}", slice, slot));
        Ok(Value {
            repr: slice,
            ty: LlvmType::Slice(element),
        })
    }

    fn register_array_cleanup(
        &mut self,
        array: &str,
        element: ArrayElement,
        len: usize,
    ) -> Result<(), String> {
        let struct_owns = match element {
            ArrayElement::Struct(id) => self.type_owns(LlvmType::Struct(id))?,
            _ => false,
        };
        match (element, struct_owns) {
            (ArrayElement::Ptr, _) => {
                for index in 0..len {
                    let slot = self.temp("str_slice_slot");
                    self.inst(&format!(
                        "{} = getelementptr [{} x ptr], ptr {}, i64 0, i64 {}",
                        slot, len, array, index
                    ));
                    self.string_slot_push(&slot);
                }
            }
            (ArrayElement::Struct(id), true) => {
                for index in 0..len {
                    let slot = self.temp("struct_slice_slot");
                    self.inst(&format!(
                        "{} = getelementptr [{} x %struct.{}], ptr {}, i64 0, i64 {}",
                        slot, len, id.0, array, index
                    ));
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr @z200_drop_struct_{}, ptr {})",
                        id.0, slot
                    ));
                }
            }
            (ArrayElement::PowerSet, _) => {
                for index in 0..len {
                    let slot = self.temp("ps_slice_slot");
                    self.inst(&format!(
                        "{} = getelementptr [{} x %ZPowerSet], ptr {}, i64 0, i64 {}",
                        slot, len, array, index
                    ));
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr @z_ps_drop_slot, ptr {})",
                        slot
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn multi_slice_offsets(
        source: &crate::types::MultiArrayType,
        result: &crate::types::MultiArrayType,
    ) -> Result<Vec<usize>, String> {
        let source_dims = source.dimensions();
        let result_dims = result.dimensions();
        let rank = result_dims.len();
        if source_dims.len() != rank {
            return Err("llvm backend: multidimensional slice rank mismatch".to_owned());
        }
        let mut source_strides = vec![1i128; rank];
        let mut result_strides = vec![1i128; rank];
        for index in (0..rank).rev() {
            if index + 1 < rank {
                source_strides[index] = source_strides[index + 1] * source_dims[index + 1].length();
                result_strides[index] = result_strides[index + 1] * result_dims[index + 1].length();
            }
        }
        let total = result.total_len().max(0) as usize;
        let mut offsets = Vec::with_capacity(total);
        for flat in 0..total {
            let mut offset = 0i128;
            for index in 0..rank {
                let length = result_dims[index].length().max(1);
                let local = (flat as i128 / result_strides[index]) % length;
                let source_index = result_dims[index].low + local;
                offset += (source_index - source_dims[index].low) * source_strides[index];
            }
            offsets.push(offset.max(0) as usize);
        }
        Ok(offsets)
    }

    fn materialize_multi_slice(
        &mut self,
        name: &str,
        source: &crate::types::MultiArrayType,
        result: &crate::types::MultiArrayType,
    ) -> Result<Value, String> {
        let location = self.location(name)?;
        let (element, source_len) = location
            .ty
            .array_parts()
            .ok_or_else(|| format!("llvm backend: `{name}` is not an array"))?;
        let element_ty = element.llvm_type();
        let result_ty = llvm_type(&Type::MultiArray(*result), self.modes)?;
        let total = result.total_len().max(0) as usize;
        let temp = self.temp("multislice");
        self.inst(&format!("{} = alloca {}", temp, result_ty.text()));
        self.inst(&format!(
            "store {} zeroinitializer, ptr {}",
            result_ty.text(),
            temp
        ));
        let offsets = Self::multi_slice_offsets(source, result)?;
        for (index, offset) in offsets.iter().enumerate() {
            let source_pointer = self.temp("multislice_src");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                source_pointer,
                source_len,
                element.text(),
                location.symbol,
                offset
            ));
            let target_pointer = self.temp("multislice_dst");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                target_pointer,
                total,
                element.text(),
                temp,
                index
            ));
            self.copy_element_at(&target_pointer, &source_pointer, element)?;
        }
        self.register_array_cleanup(&temp, element, total)?;
        let _ = element_ty;
        Ok(Value {
            repr: temp,
            ty: result_ty,
        })
    }

    fn materialize_array_value(
        &mut self,
        value: &ir::Expr,
        expected: LlvmType,
    ) -> Result<Value, String> {
        let (element, len) = expected
            .array_parts()
            .ok_or_else(|| "llvm backend: expected an array value".to_owned())?;
        if let ir::Expr::LabelledArrayLiteral { entries, array, .. } = value {
            let temp = self.temp("array_value");
            self.inst(&format!("{} = alloca {}", temp, expected.text()));
            self.inst(&format!(
                "store {} zeroinitializer, ptr {}",
                expected.text(),
                temp
            ));
            for (indices, item) in entries {
                for index in indices {
                    let position = index - array.low;
                    if position < 0 || position >= len as i128 {
                        return Err(
                            "llvm backend: labelled array index is out of bounds".to_owned()
                        );
                    }
                    let pointer = self.temp("array_value_ptr");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        pointer,
                        len,
                        element.text(),
                        temp,
                        position
                    ));
                    if element == ArrayElement::Ptr || self.array_element_owns(element)? {
                        self.store_owned_value(&pointer, element.llvm_type(), item)?;
                    } else {
                        let value = self.expr(item)?;
                        let value = self.convert(value, element.llvm_type())?;
                        self.inst(&format!(
                            "store {} {} , ptr {}",
                            element.text(),
                            value.repr,
                            pointer
                        ));
                    }
                }
            }
            self.register_array_cleanup(&temp, element, len)?;
            return Ok(Value {
                repr: temp,
                ty: expected,
            });
        }
        if let ir::Expr::MultiArrayLiteral { values, .. } | ir::Expr::ArrayLiteral { values, .. } =
            value
        {
            if values.len() != len {
                return Err("llvm backend: array literal length mismatch".to_owned());
            }
            let temp = self.temp("array_value");
            self.inst(&format!("{} = alloca {}", temp, expected.text()));
            self.inst(&format!(
                "store {} zeroinitializer, ptr {}",
                expected.text(),
                temp
            ));
            for (index, item) in values.iter().enumerate().take(len) {
                let pointer = self.temp("array_value_ptr");
                self.inst(&format!(
                    "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                    pointer,
                    len,
                    element.text(),
                    temp,
                    index
                ));
                if element == ArrayElement::Ptr || self.array_element_owns(element)? {
                    self.store_owned_value(&pointer, element.llvm_type(), item)?;
                } else {
                    let value = self.expr(item)?;
                    let value = self.convert(value, element.llvm_type())?;
                    self.inst(&format!(
                        "store {} {}, ptr {}",
                        element.text(),
                        value.repr,
                        pointer
                    ));
                }
            }
            self.register_array_cleanup(&temp, element, len)?;
            return Ok(Value {
                repr: temp,
                ty: expected,
            });
        }
        let value = self.expr(value)?;
        let (source_element, source_len) = value
            .ty
            .array_parts()
            .ok_or_else(|| "llvm backend: array value expected".to_owned())?;
        if source_element != element || source_len != len {
            return Err("llvm backend: array value mode mismatch".to_owned());
        }
        Ok(value)
    }

    fn copy_elements_loop(
        &mut self,
        target: &str,
        source: &str,
        element: ArrayElement,
        len: &str,
    ) -> Result<(), String> {
        let index = self.temp("slice_copy_i");
        self.inst(&format!("{} = alloca i64", index));
        self.inst(&format!("store i64 0, ptr {}", index));
        let cond = self.new_label("slice_copy_cond");
        let body = self.new_label("slice_copy_body");
        let end = self.new_label("slice_copy_end");
        self.inst(&format!("br label %{cond}"));
        self.terminated = true;
        self.start_block(&cond);
        let current = self.temp("slice_copy_cur");
        self.inst(&format!("{} = load i64, ptr {}", current, index));
        let compare = self.temp("slice_copy_cmp");
        self.inst(&format!("{} = icmp slt i64 {}, {}", compare, current, len));
        self.inst(&format!(
            "br i1 {}, label %{}, label %{}",
            compare, body, end
        ));
        self.terminated = true;
        self.start_block(&body);
        let target_pointer = self.temp("slice_copy_dst");
        self.inst(&format!(
            "{} = getelementptr {}, ptr {}, i64 {}",
            target_pointer,
            element.text(),
            target,
            current
        ));
        let source_pointer = self.temp("slice_copy_src");
        self.inst(&format!(
            "{} = getelementptr {}, ptr {}, i64 {}",
            source_pointer,
            element.text(),
            source,
            current
        ));
        self.copy_element_at(&target_pointer, &source_pointer, element)?;
        let next = self.temp("slice_copy_next");
        self.inst(&format!("{} = add i64 {}, 1", next, current));
        self.inst(&format!("store i64 {}, ptr {}", next, index));
        self.inst(&format!("br label %{cond}"));
        self.terminated = true;
        self.start_block(&end);
        Ok(())
    }

    fn store_slice_value(
        &mut self,
        target: Value,
        element: ArrayElement,
        value: &ir::Expr,
    ) -> Result<(), String> {
        let value = self.expr(value)?;
        match value.ty {
            LlvmType::Slice(source_element) => {
                if source_element != element {
                    return Err("llvm backend: slice assignment mode mismatch".to_owned());
                }
                let source_len = self.slice_field(&value.repr, 1);
                let target_data = self.slice_check_len(&target.repr, &source_len);
                let source_data = self.slice_field(&value.repr, 0);
                self.copy_elements_loop(&target_data, &source_data, element, &source_len)?;
            }
            LlvmType::Array(source_element, len) => {
                if source_element != element {
                    return Err("llvm backend: slice assignment mode mismatch".to_owned());
                }
                let expected = len.to_string();
                let target_data = self.slice_check_len(&target.repr, &expected);
                for index in 0..len {
                    let target_pointer = self.temp("slice_assign_dst");
                    self.inst(&format!(
                        "{} = getelementptr {}, ptr {}, i64 {}",
                        target_pointer,
                        element.text(),
                        target_data,
                        index
                    ));
                    let source_pointer = self.temp("slice_assign_src");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        source_pointer,
                        len,
                        element.text(),
                        value.repr,
                        index
                    ));
                    self.copy_element_at(&target_pointer, &source_pointer, element)?;
                }
            }
            _ => return Err("llvm backend: slice assignment requires an array value".to_owned()),
        }
        Ok(())
    }

    fn store_multi_slice(
        &mut self,
        name: &str,
        source: &crate::types::MultiArrayType,
        result: &crate::types::MultiArrayType,
        value: &ir::Expr,
    ) -> Result<(), String> {
        let expected = llvm_type(&Type::MultiArray(*result), self.modes)?;
        let value = self.materialize_array_value(value, expected)?;
        let location = self.location(name)?;
        let (element, target_len) = location
            .ty
            .array_parts()
            .ok_or_else(|| format!("llvm backend: `{name}` is not an array"))?;
        let total = result.total_len().max(0) as usize;
        let source_pointers = Self::multi_slice_offsets(source, result)?;
        for (index, offset) in source_pointers.iter().enumerate() {
            let value_pointer = self.temp("multislice_value_ptr");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                value_pointer,
                total,
                element.text(),
                value.repr,
                index
            ));
            let target_pointer = self.temp("multislice_target_ptr");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                target_pointer,
                target_len,
                element.text(),
                location.symbol,
                offset
            ));
            self.copy_element_at(&target_pointer, &value_pointer, element)?;
        }
        Ok(())
    }

    fn store_slice(
        &mut self,
        name: &str,
        offset: i128,
        count: i128,
        array: &crate::types::ArrayType,
        value: &ir::Expr,
    ) -> Result<(), String> {
        let target = self.location(name)?;
        let (element, target_len) = target
            .ty
            .array_parts()
            .ok_or_else(|| format!("llvm backend: `{name}` is not an array"))?;
        let count = count.max(0) as usize;
        if let ir::Expr::ArrayLiteral { values, .. } = value {
            if values.len() != count {
                return Err("llvm backend: array slice length mismatch".to_owned());
            }
            for (index, value) in values.iter().enumerate() {
                let pointer = self.temp("slice_store_ptr");
                self.inst(&format!(
                    "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                    pointer,
                    target_len,
                    element.text(),
                    target.symbol,
                    offset + index as i128
                ));
                let value = self.expr(value)?;
                let value = self.convert(value, element.llvm_type())?;
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    element.text(),
                    value.repr,
                    pointer
                ));
            }
            return Ok(());
        }
        let source = self.expr(value)?;
        let (source_element, source_len) = source
            .ty
            .array_parts()
            .ok_or_else(|| "llvm backend: slice assignment requires an array value".to_owned())?;
        if source_element != element || source_len != count {
            return Err("llvm backend: array slice mode mismatch".to_owned());
        }
        let _ = array;
        for index in 0..count {
            let source_pointer = self.temp("slice_copy_src");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                source_pointer,
                source_len,
                source_element.text(),
                source.repr,
                index
            ));
            let value = self.temp("slice_copy_value");
            self.inst(&format!(
                "{} = load {}, ptr {}",
                value,
                source_element.text(),
                source_pointer
            ));
            let target_pointer = self.temp("slice_copy_dst");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                target_pointer,
                target_len,
                element.text(),
                target.symbol,
                offset + index as i128
            ));
            self.inst(&format!(
                "store {} {}, ptr {}",
                element.text(),
                value,
                target_pointer
            ));
        }
        Ok(())
    }

    fn array_index_pointer(
        &mut self,
        name: &str,
        indices: &[Node],
        array: &Type,
    ) -> Result<String, String> {
        let local = self.local(name)?;
        self.pointer_index(local.symbol, local.ty, indices, array)
    }

    fn pointer_index(
        &mut self,
        base: String,
        base_ty: LlvmType,
        indices: &[Node],
        array: &Type,
    ) -> Result<String, String> {
        let (dims, element_type) = match array {
            Type::Array(array) => (vec![(array.low, array.high)], array.element.ty()),
            Type::MultiArray(array) => (
                array
                    .dimensions()
                    .iter()
                    .map(|dim| (dim.low, dim.high))
                    .collect::<Vec<_>>(),
                array.element.ty(),
            ),
            _ => return Err("llvm backend: index expression requires an array mode".to_owned()),
        };
        if indices.len() != dims.len() {
            return Err(format!(
                "llvm backend: array index requires {} index expression(s)",
                dims.len()
            ));
        }
        let (element, len) = base_ty
            .array_parts()
            .ok_or_else(|| "llvm backend: index base is not an array".to_owned())?;
        let _ = element_type;
        let mut strides = vec![1i128; dims.len()];
        for index in (0..dims.len()).rev() {
            if index + 1 < dims.len() {
                strides[index] = strides[index + 1] * (dims[index + 1].1 - dims[index + 1].0 + 1);
            }
        }
        let mut offset: Option<String> = None;
        for (index, (argument, (low, high))) in indices.iter().zip(dims.iter()).enumerate() {
            let value = self.expr(argument)?;
            let checked = self.temp("index");
            self.inst(&format!(
                "{} = call i64 @z_check_index(i64 {}, i64 {}, i64 {})",
                checked, value.repr, low, high
            ));
            let relative = self.temp("index_relative");
            self.inst(&format!("{} = sub i64 {}, {}", relative, checked, low));
            let term = if strides[index] == 1 {
                relative
            } else {
                let term = self.temp("index_term");
                self.inst(&format!(
                    "{} = mul i64 {}, {}",
                    term, relative, strides[index]
                ));
                term
            };
            offset = Some(match offset {
                Some(previous) => {
                    let sum = self.temp("index_sum");
                    self.inst(&format!("{} = add i64 {}, {}", sum, previous, term));
                    sum
                }
                None => term,
            });
        }
        let offset = offset.unwrap_or_else(|| "0".to_owned());
        let pointer = self.temp("array_element");
        self.inst(&format!(
            "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
            pointer,
            len,
            element.text(),
            base,
            offset
        ));
        Ok(pointer)
    }

    fn array_value(&mut self, value: &ir::Expr, expected: LlvmType) -> Result<Value, String> {
        if matches!(
            value,
            ir::Expr::ArrayLiteral { .. } | ir::Expr::MultiArrayLiteral { .. }
        ) {
            return self.materialize_array_value(value, expected);
        }
        let value = self.expr(value)?;
        if let Some((element, len)) = expected.array_parts() {
            match value.ty {
                LlvmType::Array(source_element, source_len)
                    if source_element == element && source_len == len =>
                {
                    Ok(value)
                }
                LlvmType::Slice(source_element) if source_element == element => Ok(value),
                _ => Err("llvm backend: array value mode mismatch".to_owned()),
            }
        } else {
            Err("llvm backend: array value expected".to_owned())
        }
    }

    fn copy_array_into(
        &mut self,
        target: &str,
        target_ty: LlvmType,
        value: &Value,
    ) -> Result<(), String> {
        let (element, len) = target_ty
            .array_parts()
            .ok_or_else(|| "llvm backend: expected an array target".to_owned())?;
        let source = match value.ty {
            LlvmType::Array(source_element, source_len) => {
                if source_element != element || source_len != len {
                    return Err("llvm backend: array value mode mismatch".to_owned());
                }
                value.repr.clone()
            }
            LlvmType::Slice(source_element) => {
                if source_element != element {
                    return Err("llvm backend: array value mode mismatch".to_owned());
                }
                let expected = len.to_string();
                self.slice_check_len(&value.repr, &expected)
            }
            _ => return Err("llvm backend: array value expected".to_owned()),
        };
        for index in 0..len {
            let target_pointer = self.temp("array_result_dst");
            self.inst(&format!(
                "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                target_pointer,
                len,
                element.text(),
                target,
                index
            ));
            let source_pointer = self.temp("array_result_src");
            self.inst(&format!(
                "{} = getelementptr {}, ptr {}, i64 {}",
                source_pointer,
                element.text(),
                source,
                index
            ));
            self.copy_element_at(&target_pointer, &source_pointer, element)?;
        }
        Ok(())
    }

    fn store_array(
        &mut self,
        target: &str,
        target_ty: LlvmType,
        value: &ir::Expr,
    ) -> Result<(), String> {
        let (element, len) = target_ty
            .array_parts()
            .ok_or_else(|| "llvm backend: expected an array target".to_owned())?;
        match value {
            ir::Expr::LabelledArrayLiteral { entries, array, .. } => {
                for (indices, value) in entries {
                    for index in indices {
                        let position = index - array.low;
                        if position < 0 || position >= len as i128 {
                            return Err(
                                "llvm backend: labelled array index is out of bounds".to_owned()
                            );
                        }
                        let pointer = self.temp("labelled_array_ptr");
                        self.inst(&format!(
                            "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                            pointer,
                            len,
                            element.text(),
                            target,
                            position
                        ));
                        if element == ArrayElement::Ptr || self.array_element_owns(element)? {
                            self.store_owned_value(&pointer, element.llvm_type(), value)?;
                        } else {
                            let value = self.expr(value)?;
                            let value = self.convert(value, element.llvm_type())?;
                            self.inst(&format!(
                                "store {} {}, ptr {}",
                                element.text(),
                                value.repr,
                                pointer
                            ));
                        }
                    }
                }
            }
            ir::Expr::ArrayLiteral { values, .. } => {
                for (index, value) in values.iter().enumerate() {
                    let pointer = self.temp("array_init_ptr");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        pointer,
                        len,
                        element.text(),
                        target,
                        index
                    ));
                    if element == ArrayElement::Ptr || self.array_element_owns(element)? {
                        self.store_owned_value(&pointer, element.llvm_type(), value)?;
                    } else {
                        let value = self.expr(value)?;
                        let value = self.convert(value, element.llvm_type())?;
                        self.inst(&format!(
                            "store {} {}, ptr {}",
                            element.text(),
                            value.repr,
                            pointer
                        ));
                    }
                }
            }
            ir::Expr::MultiArrayLiteral { values, .. } => {
                for (index, value) in values.iter().enumerate() {
                    let pointer = self.temp("array_init_ptr");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        pointer,
                        len,
                        element.text(),
                        target,
                        index
                    ));
                    if element == ArrayElement::Ptr || self.array_element_owns(element)? {
                        self.store_owned_value(&pointer, element.llvm_type(), value)?;
                    } else {
                        let value = self.expr(value)?;
                        let value = self.convert(value, element.llvm_type())?;
                        self.inst(&format!(
                            "store {} {}, ptr {}",
                            element.text(),
                            value.repr,
                            pointer
                        ));
                    }
                }
            }
            ir::Expr::Name { name, .. } => {
                let source = self.local(name)?;
                if source.ty != target_ty {
                    return Err("llvm backend: array assignment mode mismatch".to_owned());
                }
                if element == ArrayElement::Ptr || self.array_element_owns(element)? {
                    for index in 0..len {
                        let source_pointer = self.temp("array_copy_src");
                        self.inst(&format!(
                            "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                            source_pointer,
                            len,
                            element.text(),
                            source.symbol,
                            index
                        ));
                        let target_pointer = self.temp("array_copy_dst");
                        self.inst(&format!(
                            "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                            target_pointer,
                            len,
                            element.text(),
                            target,
                            index
                        ));
                        self.copy_element_at(&target_pointer, &source_pointer, element)?;
                    }
                    return Ok(());
                }
                let size_ptr = self.temp("array_size_ptr");
                self.inst(&format!(
                    "{} = getelementptr [{} x {}], ptr null, i64 1",
                    size_ptr,
                    len,
                    element.text()
                ));
                let size = self.temp("array_bytes");
                self.inst(&format!("{} = ptrtoint ptr {} to i64", size, size_ptr));
                self.inst(&format!(
                    "call void @llvm.memcpy.p0.p0.i64(ptr {}, ptr {}, i64 {}, i1 false)",
                    target, source.symbol, size
                ));
            }
            other => {
                let value = self.expr(other)?;
                if let LlvmType::Slice(source_element) = value.ty {
                    if source_element != element {
                        return Err("llvm backend: array assignment mode mismatch".to_owned());
                    }
                    let expected = len.to_string();
                    let data = self.slice_check_len(&value.repr, &expected);
                    for index in 0..len {
                        let source_pointer = self.temp("slice_copy_src");
                        self.inst(&format!(
                            "{} = getelementptr {}, ptr {}, i64 {}",
                            source_pointer,
                            element.text(),
                            data,
                            index
                        ));
                        let target_pointer = self.temp("slice_copy_dst");
                        self.inst(&format!(
                            "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                            target_pointer,
                            len,
                            element.text(),
                            target,
                            index
                        ));
                        self.copy_element_at(&target_pointer, &source_pointer, element)?;
                    }
                    return Ok(());
                }
                let (source_element, source_len) = value.ty.array_parts().ok_or_else(|| {
                    "llvm backend: array assignment requires an array value".to_owned()
                })?;
                if source_element != element || source_len != len {
                    return Err("llvm backend: array assignment mode mismatch".to_owned());
                }
                for index in 0..len {
                    let source_pointer = self.temp("array_copy_src");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        source_pointer,
                        source_len,
                        source_element.text(),
                        value.repr,
                        index
                    ));
                    let item = self.temp("array_copy_value");
                    self.inst(&format!(
                        "{} = load {}, ptr {}",
                        item,
                        source_element.text(),
                        source_pointer
                    ));
                    let target_pointer = self.temp("array_copy_dst");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        target_pointer,
                        len,
                        element.text(),
                        target,
                        index
                    ));
                    if element == ArrayElement::Ptr || self.array_element_owns(element)? {
                        self.copy_element_at(&target_pointer, &source_pointer, element)?;
                    } else {
                        self.inst(&format!(
                            "store {} {}, ptr {}",
                            element.text(),
                            item,
                            target_pointer
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn do_loop(&mut self, control: &DoControlIr, body: &[Stmt]) -> Result<(), String> {
        let end = self.new_label("loop_end");
        let loop_mark = self.cleanup_mark();
        self.break_labels.push((end.clone(), loop_mark.clone()));
        match control {
            DoControlIr::While(condition) => {
                let check = self.new_label("while_check");
                let inner = self.new_label("while_body");
                self.br(&check);
                self.start_block(&check);
                if self.in_process {
                    self.inst("call void @z_process_yield()");
                }
                let condition = self.expr(condition)?;
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    condition.repr, inner, end
                ));
                self.terminated = true;
                self.start_block(&inner);
                self.scopes.push(HashMap::new());
                self.stmts(body)?;
                self.scopes.pop();
                if !self.terminated {
                    self.br(&check);
                }
                self.start_block(&end);
                self.cleanup_run(&loop_mark);
            }
            DoControlIr::ForEver | DoControlIr::None => {
                let inner = self.new_label("loop_body");
                self.br(&inner);
                self.start_block(&inner);
                if self.in_process {
                    self.inst("call void @z_process_yield()");
                }
                self.scopes.push(HashMap::new());
                self.stmts(body)?;
                self.scopes.pop();
                if !self.terminated {
                    self.br(&inner);
                }
                self.start_block(&end);
                self.cleanup_run(&loop_mark);
            }
            DoControlIr::For {
                counter,
                start,
                end: end_expr,
                step,
                down,
            } => {
                let start = self.expr(start)?;
                let end_value = self.expr(end_expr)?;
                let step = match step {
                    Some(step) => self.expr(step)?,
                    None => Value {
                        repr: "1".to_owned(),
                        ty: LlvmType::I64,
                    },
                };
                let symbol = self.temp(&format!("{}_loop", ident(counter)));
                self.inst(&format!("{} = alloca i64", symbol));
                self.inst(&format!("store i64 {}, ptr {}", start.repr, symbol));
                let check = self.new_label("for_check");
                let inner = self.new_label("for_body");
                self.br(&check);
                self.start_block(&check);
                if self.in_process {
                    self.inst("call void @z_process_yield()");
                }
                let current = self.temp("for_current");
                self.inst(&format!("{} = load i64, ptr {}", current, symbol));
                let comparison = if *down { "sge" } else { "sle" };
                let condition = self.temp("for_cond");
                self.inst(&format!(
                    "{} = icmp {} i64 {}, {}",
                    condition, comparison, current, end_value.repr
                ));
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    condition, inner, end
                ));
                self.terminated = true;
                self.start_block(&inner);
                let previous = self.scopes.last_mut().expect("scope").insert(
                    counter.clone(),
                    Local {
                        symbol: symbol.clone(),
                        ty: LlvmType::I64,
                        bound: None,
                    },
                );
                self.scopes.push(HashMap::new());
                self.stmts(body)?;
                self.scopes.pop();
                if !self.terminated {
                    let current = self.temp("for_next_current");
                    self.inst(&format!("{} = load i64, ptr {}", current, symbol));
                    let next = self.temp("for_next");
                    let operation = if *down { "sub" } else { "add" };
                    self.inst(&format!(
                        "{} = {} i64 {}, {}",
                        next, operation, current, step.repr
                    ));
                    self.inst(&format!("store i64 {}, ptr {}", next, symbol));
                    self.br(&check);
                }
                if let Some(previous) = previous {
                    self.scopes
                        .last_mut()
                        .expect("scope")
                        .insert(counter.clone(), previous);
                }
                self.start_block(&end);
                self.cleanup_run(&loop_mark);
            }
        }
        self.break_labels.pop();
        Ok(())
    }

    fn expr(&mut self, expr: &ir::Expr) -> Result<Value, String> {
        match expr {
            ir::Expr::Integer { value, .. } => Ok(Value {
                repr: value.to_string(),
                ty: LlvmType::I64,
            }),
            ir::Expr::Float { value, .. } => Ok(Value {
                repr: llvm_float(*value),
                ty: LlvmType::Double,
            }),
            ir::Expr::Bool { value, .. } => Ok(Value {
                repr: if *value { "true" } else { "false" }.to_owned(),
                ty: LlvmType::I1,
            }),
            ir::Expr::Char { value, .. } => Ok(Value {
                repr: (*value as u32).to_string(),
                ty: LlvmType::I32,
            }),
            ir::Expr::String { value, .. } => {
                let name = self.string_constant(value);
                Ok(Value {
                    repr: name,
                    ty: LlvmType::Ptr,
                })
            }
            ir::Expr::SetValue { value, .. } => Ok(Value {
                repr: value.to_string(),
                ty: LlvmType::I64,
            }),
            ir::Expr::Bits { value, .. } => {
                let name = self.string_constant(value);
                let tmp = self.temp("bits");
                self.inst(&format!(
                    "{} = call %ZBits @z_bits_literal(i64 {}, ptr {})",
                    tmp,
                    value.len(),
                    name
                ));
                Ok(Value {
                    repr: tmp,
                    ty: LlvmType::Bits,
                })
            }
            ir::Expr::Name { name, .. } => self.load_name(name),
            ir::Expr::Unary { op, operand, .. } => {
                let operand = self.expr(operand)?;
                match (op, operand.ty) {
                    (UnaryOp::Neg, LlvmType::I64) => {
                        let tmp = self.temp("neg");
                        self.inst(&format!("{} = call i64 @z_neg(i64 {})", tmp, operand.repr));
                        Ok(Value {
                            repr: tmp,
                            ty: LlvmType::I64,
                        })
                    }
                    (UnaryOp::Neg, LlvmType::Double) => {
                        let tmp = self.temp("fneg");
                        self.inst(&format!("{} = fneg double {}", tmp, operand.repr));
                        Ok(Value {
                            repr: tmp,
                            ty: LlvmType::Double,
                        })
                    }
                    (UnaryOp::Not, LlvmType::I1) => {
                        let tmp = self.temp("not");
                        self.inst(&format!("{} = xor i1 {}, true", tmp, operand.repr));
                        Ok(Value {
                            repr: tmp,
                            ty: LlvmType::I1,
                        })
                    }
                    (UnaryOp::Not, LlvmType::Bits) => {
                        let slot = self.bits_slot(&operand)?;
                        let tmp = self.temp("bits_not");
                        self.inst(&format!(
                            "{} = call %ZBits @z_bits_not(ptr byval(%ZBits) align 8 {})",
                            tmp, slot
                        ));
                        Ok(Value {
                            repr: tmp,
                            ty: LlvmType::Bits,
                        })
                    }
                    _ => Err("llvm backend: unsupported unary operation".to_owned()),
                }
            }
            ir::Expr::Binary {
                op,
                left,
                right,
                ty,
                ..
            } => {
                let left = self.expr(left)?;
                let right = self.expr(right)?;
                let value = self.binary_values(*op, left, right)?;
                if matches!(
                    op,
                    BinaryOp::Add
                        | BinaryOp::Sub
                        | BinaryOp::Mul
                        | BinaryOp::Div
                        | BinaryOp::Mod
                        | BinaryOp::Rem
                        | BinaryOp::Pow
                ) {
                    return self.check_int_type(ty, value);
                }
                Ok(value)
            }
            ir::Expr::Conversion { arg, .. } => {
                let value = self.expr(arg)?;
                self.convert(value, LlvmType::I64)
            }
            ir::Expr::FloatConversion { arg, .. } => {
                let value = self.expr(arg)?;
                let tmp = self.temp("sitofp");
                self.inst(&format!("{} = sitofp i64 {} to double", tmp, value.repr));
                Ok(Value {
                    repr: tmp,
                    ty: LlvmType::Double,
                })
            }
            ir::Expr::Null { .. } => Ok(Value {
                repr: "null".to_owned(),
                ty: LlvmType::Ref,
            }),
            ir::Expr::AddressOf { target, .. } => {
                let pointer = self.target_pointer(target)?;
                Ok(Value {
                    repr: pointer,
                    ty: LlvmType::Ref,
                })
            }
            ir::Expr::Deref { base, ty, .. } => {
                let reference = self.expr(base)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: dereference requires a reference".to_owned());
                }
                let target = llvm_type(ty, self.modes)?;
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                if matches!(target, LlvmType::Array(_, _)) {
                    return Ok(Value {
                        repr: checked,
                        ty: target,
                    });
                }
                let tmp = self.temp("deref");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    tmp,
                    target.text(),
                    checked
                ));
                let value_ty = match target {
                    LlvmType::Range { .. } => LlvmType::I64,
                    ty => ty,
                };
                Ok(Value {
                    repr: tmp,
                    ty: value_ty,
                })
            }
            ir::Expr::DerefIndex {
                reference,
                indices,
                array,
                ty,
                ..
            } => {
                let reference = self.expr(reference)?;
                if reference.ty != LlvmType::Ref {
                    return Err("llvm backend: indexed dereference requires a reference".to_owned());
                }
                let checked = self.temp("checked_ref");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, reference.repr
                ));
                let base_ty = llvm_type(array, self.modes)?;
                let pointer = self.pointer_index(checked, base_ty, indices, array)?;
                let target = llvm_type(ty, self.modes)?;
                if matches!(target, LlvmType::Array(_, _)) {
                    return Ok(Value {
                        repr: pointer,
                        ty: target,
                    });
                }
                let tmp = self.temp("deref_index");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    tmp,
                    target.text(),
                    pointer
                ));
                let value_ty = match target {
                    LlvmType::Range { .. } => LlvmType::I64,
                    ty => ty,
                };
                Ok(Value {
                    repr: tmp,
                    ty: value_ty,
                })
            }
            ir::Expr::Field {
                base, field, ty, ..
            } => {
                let (pointer, field_ty) = self.field_pointer(base, field)?;
                let expected = llvm_type(ty, self.modes)?;
                if field_ty != expected {
                    return Err("llvm backend: field type mismatch".to_owned());
                }
                if matches!(
                    field_ty,
                    LlvmType::Text { .. }
                        | LlvmType::PowerSet
                        | LlvmType::Association
                        | LlvmType::Access { .. }
                ) {
                    return Ok(Value {
                        repr: pointer,
                        ty: field_ty,
                    });
                }
                let task_lock = self.task_lock_for_expr(base)?;
                if let Some(lock) = &task_lock {
                    self.inst(&format!("call void @z_lock_enter(ptr {})", lock));
                }
                let tmp = self.temp("field_load");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    tmp,
                    field_ty.text(),
                    pointer
                ));
                if let Some(lock) = &task_lock {
                    self.inst(&format!("call void @z_lock_leave(ptr {})", lock));
                }
                let value_ty = match field_ty {
                    LlvmType::Range { .. } => LlvmType::I64,
                    ty => ty,
                };
                Ok(Value {
                    repr: tmp,
                    ty: value_ty,
                })
            }
            ir::Expr::Index {
                name,
                indices,
                array,
                ..
            } => {
                let pointer = self.array_index_pointer(name, indices, array)?;
                let element_ty = match array {
                    Type::Array(array) => {
                        llvm_array_element(array.element.ty(), self.modes)?.llvm_type()
                    }
                    Type::MultiArray(array) => {
                        llvm_array_element(array.element.ty(), self.modes)?.llvm_type()
                    }
                    _ => {
                        return Err(
                            "llvm backend: index expression requires an array mode".to_owned()
                        )
                    }
                };
                if element_ty == LlvmType::PowerSet {
                    return Ok(Value {
                        repr: pointer,
                        ty: element_ty,
                    });
                }
                let tmp = self.temp("array_load");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    tmp,
                    element_ty.text(),
                    pointer
                ));
                Ok(Value {
                    repr: tmp,
                    ty: element_ty,
                })
            }
            ir::Expr::ArraySlice {
                name,
                offset,
                count,
                array,
                ..
            } => self.materialize_slice(name, *offset, *count, array),
            ir::Expr::MultiArraySlice {
                name,
                source,
                result,
                ..
            } => self.materialize_multi_slice(name, source, result),
            ir::Expr::ArraySliceDynamic {
                name,
                first,
                last,
                up,
                low,
                ..
            } => self.make_slice(name, first, last, *up, *low),
            ir::Expr::StructLiteral { values, ty, .. } => {
                let struct_ty = llvm_type(ty, self.modes)?;
                let LlvmType::Struct(id) = struct_ty else {
                    return Err("llvm backend: structure literal has no structure mode".to_owned());
                };
                let fields = self.modes.get(id).fields.clone();
                if values.len() != fields.len() {
                    return Err("llvm backend: structure literal field count mismatch".to_owned());
                }
                let slot = self.temp("struct_literal");
                self.inst(&format!("{} = alloca {}", slot, struct_ty.text()));
                self.inst(&format!(
                    "store {} zeroinitializer, ptr {}",
                    struct_ty.text(),
                    slot
                ));
                for (value, field) in values.iter().zip(fields) {
                    let (pointer, field_ty) =
                        self.field_pointer_from(slot.clone(), struct_ty, &field.name)?;
                    self.store_owned_value(&pointer, field_ty, value)?;
                }
                if self.type_owns(struct_ty)? {
                    self.inst(&format!(
                        "call void @z_cleanup_push(ptr @z200_drop_struct_{}, ptr {})",
                        id.0, slot
                    ));
                }
                let value = self.temp("struct_literal_value");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    value,
                    struct_ty.text(),
                    slot
                ));
                Ok(Value {
                    repr: value,
                    ty: struct_ty,
                })
            }
            ir::Expr::ArrayLiteral { array, .. } => {
                let expected = llvm_type(&Type::Array(*array), self.modes)?;
                self.materialize_array_value(expr, expected)
            }
            ir::Expr::MultiArrayLiteral { array, .. } => {
                let expected = llvm_type(&Type::MultiArray(*array), self.modes)?;
                self.materialize_array_value(expr, expected)
            }
            ir::Expr::LabelledArrayLiteral { array, .. } => {
                let expected = llvm_type(&Type::Array(*array), self.modes)?;
                self.materialize_array_value(expr, expected)
            }
            ir::Expr::Call {
                name,
                args,
                passing,
                ..
            } => self.call(name, args, passing),
            ir::Expr::Builtin { builtin, args, .. } => self.builtin(*builtin, args),
            ir::Expr::TextIndex {
                get, target, value, ..
            } => {
                let location = self.location(target)?;
                let LlvmType::Text { length, .. } = location.ty else {
                    return Err("llvm backend: text index requires a TEXT location".to_owned());
                };
                if *get {
                    let index = self.temp("text_index");
                    self.inst(&format!(
                        "{} = call i64 @z_text_index_slot(ptr {})",
                        index, location.symbol
                    ));
                    Ok(Value {
                        repr: index,
                        ty: LlvmType::I64,
                    })
                } else {
                    let value = value
                        .as_ref()
                        .ok_or_else(|| "llvm backend: SETTEXTINDEX requires an index".to_owned())?;
                    let value = self.expr(value)?;
                    let value = self.convert(value, LlvmType::I64)?;
                    self.inst(&format!(
                        "call void @z_text_set_index(ptr {}, i64 {}, i64 {})",
                        location.symbol, value.repr, length
                    ));
                    Ok(Value {
                        repr: "0".to_owned(),
                        ty: LlvmType::I64,
                    })
                }
            }
            ir::Expr::PowerSetLiteral { entries, .. } => {
                let slot = self.temp("ps_literal");
                self.inst(&format!("{} = alloca %ZPowerSet", slot));
                self.inst(&format!("store %ZPowerSet zeroinitializer, ptr {}", slot));
                let mut low_values = Vec::with_capacity(entries.len());
                let mut high_values = Vec::with_capacity(entries.len());
                for (low, high) in entries {
                    let low = self.expr(low)?;
                    let low = self.convert(low, LlvmType::I64)?;
                    let high = match high {
                        Some(high) => {
                            let high = self.expr(high)?;
                            self.convert(high, LlvmType::I64)?
                        }
                        None => low.clone(),
                    };
                    low_values.push(low.repr);
                    high_values.push(high.repr);
                }
                let ranges = if entries.is_empty() {
                    "null".to_owned()
                } else {
                    let ranges = self.temp("ps_ranges");
                    self.inst(&format!(
                        "{} = alloca [{} x %ZPSRange]",
                        ranges,
                        entries.len()
                    ));
                    for (index, (low, high)) in low_values.iter().zip(&high_values).enumerate() {
                        let pointer = self.temp("ps_range");
                        self.inst(&format!(
                            "{} = getelementptr [{} x %ZPSRange], ptr {}, i64 0, i64 {}",
                            pointer,
                            entries.len(),
                            ranges,
                            index
                        ));
                        let low_slot = self.temp("ps_range_low");
                        self.inst(&format!(
                            "{} = getelementptr %ZPSRange, ptr {}, i32 0, i32 0",
                            low_slot, pointer
                        ));
                        self.inst(&format!("store i64 {}, ptr {}", low, low_slot));
                        let high_slot = self.temp("ps_range_high");
                        self.inst(&format!(
                            "{} = getelementptr %ZPSRange, ptr {}, i32 0, i32 1",
                            high_slot, pointer
                        ));
                        self.inst(&format!("store i64 {}, ptr {}", high, high_slot));
                    }
                    ranges
                };
                let value = self.temp("ps_value");
                self.inst(&format!(
                    "{} = call %ZPowerSet @z_ps_literal(i64 {}, ptr {})",
                    value,
                    entries.len(),
                    ranges
                ));
                self.inst(&format!("store %ZPowerSet {}, ptr {}", value, slot));
                self.inst(&format!(
                    "call void @z_cleanup_push(ptr @z_ps_drop_slot, ptr {})",
                    slot
                ));
                Ok(Value {
                    repr: slot,
                    ty: LlvmType::PowerSet,
                })
            }
            ir::Expr::BaseCall {
                mode,
                name,
                args,
                passing,
                ..
            } => {
                let Type::Moreta(base_id) = mode else {
                    return Err("llvm backend: base call requires a module mode".to_owned());
                };
                let symbol = format!("@moreta_{}_{}", base_id.0, ident(name));
                let self_pointer = self
                    .self_symbol
                    .clone()
                    .ok_or_else(|| "llvm backend: base call outside a method".to_owned())?;
                let base_sig = self
                    .modes
                    .moreta_proc(*base_id, name)
                    .map(|(signature, _)| signature);
                let Some(base_sig) = base_sig else {
                    return Err(format!(
                        "llvm backend: unknown base-mode procedure `{name}`"
                    ));
                };
                let mut lowered = vec![format!("ptr {}", self_pointer)];
                for ((arg, param_ty), passing) in args.iter().zip(&base_sig.params).zip(passing) {
                    let ty = llvm_type(param_ty, self.modes)?;
                    if *passing != Passing::In {
                        let pointer = self.expr_location_pointer(arg)?;
                        lowered.push(format!("ptr {}", pointer));
                        continue;
                    }
                    if matches!(ty, LlvmType::PowerSet) {
                        let value = self.expr(arg)?;
                        lowered.push(format!("ptr {}", value.repr));
                        continue;
                    }
                    if matches!(ty, LlvmType::Struct(_)) && self.type_owns(ty)? {
                        let value = self.expr(arg)?;
                        let value = self.convert(value, ty)?;
                        let slot = self.struct_value_pointer(value, ty)?;
                        lowered.push(format!("ptr {}", slot));
                        continue;
                    }
                    let value = self.expr(arg)?;
                    let value = self.convert(value, ty)?;
                    lowered.push(format!("{} {}", ty.text(), value.repr));
                }
                match base_sig.result {
                    Some(result) => {
                        let result_ty = llvm_type(&result, self.modes)?;
                        let tmp = self.temp("base_call");
                        self.inst(&format!(
                            "{} = call {} {}({})",
                            tmp,
                            result_ty.text(),
                            symbol,
                            lowered.join(", ")
                        ));
                        self.refresh_self_components()?;
                        if result_ty == LlvmType::Ptr {
                            Ok(self.own_string(tmp))
                        } else {
                            Ok(Value {
                                repr: tmp,
                                ty: result_ty,
                            })
                        }
                    }
                    None => {
                        self.inst(&format!("call void {}({})", symbol, lowered.join(", ")));
                        self.refresh_self_components()?;
                        Ok(Value {
                            repr: "0".to_owned(),
                            ty: LlvmType::I64,
                        })
                    }
                }
            }
            ir::Expr::MethodCall {
                object,
                deref,
                proc_span,
                args,
                passing,
                ..
            } => {
                let (object_pointer, object_ty) = if object == "<self>" {
                    let symbol = self
                        .self_symbol
                        .clone()
                        .ok_or_else(|| "llvm backend: SELF outside a method".to_owned())?;
                    let mode = self
                        .self_mode
                        .ok_or_else(|| "llvm backend: SELF outside a method".to_owned())?;
                    (symbol, LlvmType::Moreta(mode))
                } else if object == "<deref>" {
                    let base = deref
                        .as_ref()
                        .ok_or_else(|| "llvm backend: method dereference is missing".to_owned())?;
                    let reference = self.expr(base)?;
                    if reference.ty != LlvmType::Ref {
                        return Err("llvm backend: method call through a non-reference".to_owned());
                    }
                    let checked = self.temp("method_ref");
                    self.inst(&format!(
                        "{} = call ptr @z_check_ref(ptr {})",
                        checked, reference.repr
                    ));
                    let ty = base
                        .ty()
                        .as_ref()
                        .and_then(Self::ref_target_type)
                        .ok_or_else(|| {
                            "llvm backend: unsupported method reference target".to_owned()
                        })?;
                    (checked, ty)
                } else {
                    if deref.is_some() {
                        return Err(
                            "llvm backend: method calls through references are not supported yet"
                                .to_owned(),
                        );
                    }
                    let location = self.location(object)?;
                    (location.symbol, location.ty)
                };
                let LlvmType::Moreta(mode_id) = object_ty else {
                    return Err(
                        "llvm backend: method call requires a module-mode object".to_owned()
                    );
                };
                if self.modes.get_moreta(mode_id).kind == crate::ast::MoretaKind::Task {
                    let task_name = self
                        .modes
                        .get_moreta(mode_id)
                        .components
                        .iter()
                        .find_map(|component| match component {
                            crate::modes::MoretaComponent::Proc { name, span, .. }
                                if span == proc_span =>
                            {
                                Some(name.clone())
                            }
                            _ => None,
                        })
                        .ok_or_else(|| "llvm backend: missing task method component".to_owned())?;
                    let Some(sig) = self.task_calls.get(&(mode_id, task_name.clone())).cloned()
                    else {
                        return Err(format!("llvm backend: unknown task method `{task_name}`"));
                    };
                    if sig.params.len() != args.len() {
                        return Err("llvm backend: task argument count mismatch".to_owned());
                    }
                    let env = self.temp("task_env");
                    self.inst(&format!("{} = alloca {}", env, sig.env_type));
                    let self_slot = self.temp("task_self_slot");
                    self.inst(&format!(
                        "{} = getelementptr {}, ptr {}, i32 0, i32 0",
                        self_slot, sig.env_type, env
                    ));
                    self.inst(&format!("store ptr {}, ptr {}", object_pointer, self_slot));
                    for (index, (arg, ty)) in args.iter().zip(&sig.params).enumerate() {
                        let field = self.temp("task_arg_field");
                        self.inst(&format!(
                            "{} = getelementptr {}, ptr {}, i32 0, i32 {}",
                            field,
                            sig.env_type,
                            env,
                            index + 1
                        ));
                        let value = self.expr(arg)?;
                        let value = self.convert(value, *ty)?;
                        self.inst(&format!(
                            "store {} {}, ptr {}",
                            ty.text(),
                            value.repr,
                            field
                        ));
                    }
                    let size_ptr = self.temp("task_env_size_ptr");
                    self.inst(&format!(
                        "{} = getelementptr [1 x {}], ptr null, i64 1",
                        size_ptr, sig.env_type
                    ));
                    let size = self.temp("task_env_size");
                    self.inst(&format!("{} = ptrtoint ptr {} to i64", size, size_ptr));
                    let task = self.temp("task_worker");
                    self.inst(&format!(
                        "{} = call ptr @z_task_for(ptr {})",
                        task, object_pointer
                    ));
                    self.inst(&format!(
                        "call void @z_task_enqueue(ptr {}, ptr {}, ptr {}, i64 {})",
                        task, sig.symbol, env, size
                    ));
                    return Ok(Value {
                        repr: "0".to_owned(),
                        ty: LlvmType::I64,
                    });
                }
                let sig = self
                    .moreta_sigs
                    .get(proc_span)
                    .cloned()
                    .ok_or_else(|| "llvm backend: missing method signature".to_owned())?;
                let symbol = self
                    .moreta_methods
                    .get(proc_span)
                    .cloned()
                    .ok_or_else(|| "llvm backend: missing method symbol".to_owned())?;
                let result_slot = match sig.result {
                    Some(result @ LlvmType::Array(element, len)) => {
                        let slot = self.temp("array_result");
                        self.inst(&format!("{} = alloca {}", slot, result.text()));
                        self.inst(&format!(
                            "store {} zeroinitializer, ptr {}",
                            result.text(),
                            slot
                        ));
                        self.register_array_cleanup(&slot, element, len)?;
                        Some((slot, result))
                    }
                    Some(result @ LlvmType::PowerSet) => {
                        let slot = self.temp("ps_result");
                        self.inst(&format!("{} = alloca {}", slot, result.text()));
                        self.inst(&format!(
                            "store {} zeroinitializer, ptr {}",
                            result.text(),
                            slot
                        ));
                        self.inst(&format!(
                            "call void @z_cleanup_push(ptr @z_ps_drop_slot, ptr {})",
                            slot
                        ));
                        Some((slot, result))
                    }
                    Some(result @ LlvmType::Struct(id)) if self.type_owns(result)? => {
                        let slot = self.temp("struct_result");
                        self.inst(&format!("{} = alloca {}", slot, result.text()));
                        self.inst(&format!(
                            "store {} zeroinitializer, ptr {}",
                            result.text(),
                            slot
                        ));
                        self.inst(&format!(
                            "call void @z_cleanup_push(ptr @z200_drop_struct_{}, ptr {})",
                            id.0, slot
                        ));
                        Some((slot, result))
                    }
                    _ => None,
                };
                if let LlvmType::Moreta(mode) = object_ty {
                    self.check_moreta_invariants(&object_pointer, mode)?;
                }
                let region_lock: Option<String> = None;
                let mut lowered = Vec::new();
                lowered.push(format!("ptr {}", object_pointer));
                if let Some((slot, _)) = &result_slot {
                    lowered.push(format!("ptr {}", slot));
                }
                for ((arg, ty), passing) in args.iter().zip(&sig.params).zip(passing) {
                    if let Some((element, len)) = ty.array_parts() {
                        let value = self.array_value(arg, *ty)?;
                        let data = match value.ty {
                            LlvmType::Array(source_element, source_len) => {
                                if source_element != element || source_len != len {
                                    return Err(
                                        "llvm backend: array argument mode mismatch".to_owned()
                                    );
                                }
                                value.repr
                            }
                            LlvmType::Slice(source_element) => {
                                if source_element != element {
                                    return Err(
                                        "llvm backend: array argument mode mismatch".to_owned()
                                    );
                                }
                                let expected = len.to_string();
                                self.slice_check_len(&value.repr, &expected)
                            }
                            _ => return Err("llvm backend: array argument expected".to_owned()),
                        };
                        lowered.push(format!("ptr {}", data));
                        continue;
                    }
                    if *passing != Passing::In {
                        let pointer = self.expr_location_pointer(arg)?;
                        lowered.push(format!("ptr {}", pointer));
                        continue;
                    }
                    if matches!(ty, LlvmType::PowerSet) {
                        let value = self.expr(arg)?;
                        lowered.push(format!("ptr {}", value.repr));
                        continue;
                    }
                    if matches!(ty, LlvmType::Struct(_)) && self.type_owns(*ty)? {
                        let value = self.expr(arg)?;
                        let value = self.convert(value, *ty)?;
                        let slot = self.struct_value_pointer(value, *ty)?;
                        lowered.push(format!("ptr {}", slot));
                        continue;
                    }
                    let value = self.expr(arg)?;
                    let value = self.convert(value, *ty)?;
                    lowered.push(format!("{} {}", ty.text(), value.repr));
                }
                match sig.result {
                    Some(result) if result_slot.is_some() => {
                        self.inst(&format!("call void {}({})", symbol, lowered.join(", ")));
                        if let LlvmType::Moreta(mode) = object_ty {
                            self.check_moreta_invariants(&object_pointer, mode)?;
                        }
                        if object == "<self>" {
                            self.refresh_self_components()?;
                        }
                        if let Some(lock) = &region_lock {
                            self.inst(&format!("call void @z_lock_leave(ptr {})", lock));
                        }
                        let (slot, _) = result_slot.clone().expect("result slot");
                        if result.is_array() || result == LlvmType::PowerSet {
                            Ok(Value {
                                repr: slot,
                                ty: result,
                            })
                        } else {
                            let value = self.temp("struct_result_value");
                            self.inst(&format!("{} = load {}, ptr {}", value, result.text(), slot));
                            Ok(Value {
                                repr: value,
                                ty: result,
                            })
                        }
                    }
                    Some(result) => {
                        let tmp = self.temp("call");
                        self.inst(&format!(
                            "{} = call {} {}({})",
                            tmp,
                            result.text(),
                            symbol,
                            lowered.join(", ")
                        ));
                        if let LlvmType::Moreta(mode) = object_ty {
                            self.check_moreta_invariants(&object_pointer, mode)?;
                        }
                        if object == "<self>" {
                            self.refresh_self_components()?;
                        }
                        if let Some(lock) = &region_lock {
                            self.inst(&format!("call void @z_lock_leave(ptr {})", lock));
                        }
                        if result == LlvmType::Ptr {
                            Ok(self.own_string(tmp))
                        } else {
                            let value_ty = match result {
                                LlvmType::Range { .. } => LlvmType::I64,
                                ty => ty,
                            };
                            Ok(Value {
                                repr: tmp,
                                ty: value_ty,
                            })
                        }
                    }
                    None => {
                        self.inst(&format!("call void {}({})", symbol, lowered.join(", ")));
                        if let LlvmType::Moreta(mode) = object_ty {
                            self.check_moreta_invariants(&object_pointer, mode)?;
                        }
                        if object == "<self>" {
                            self.refresh_self_components()?;
                        }
                        if let Some(lock) = &region_lock {
                            self.inst(&format!("call void @z_lock_leave(ptr {})", lock));
                        }
                        Ok(Value {
                            repr: "0".to_owned(),
                            ty: LlvmType::I64,
                        })
                    }
                }
            }
            ir::Expr::This { .. } => {
                let current = self.temp("this_process");
                self.inst(&format!("{} = call ptr @z_process_current()", current));
                Ok(Value {
                    repr: current,
                    ty: LlvmType::Ref,
                })
            }
            ir::Expr::Allocate {
                mode,
                value,
                constructor_args,
                ..
            } => {
                if let Type::Moreta(id) = mode {
                    let size_ptr = self.temp("object_size_ptr");
                    self.inst(&format!(
                        "{} = getelementptr [1 x %moreta.{}], ptr null, i64 1",
                        size_ptr, id.0
                    ));
                    let size = self.temp("object_size");
                    self.inst(&format!("{} = ptrtoint ptr {} to i64", size, size_ptr));
                    let object = self.temp("object");
                    self.inst(&format!(
                        "{} = call ptr @calloc(i64 1, i64 {})",
                        object, size
                    ));
                    self.initialize_moreta(&object, *id)?;
                    if let Some(args) = constructor_args {
                        if !args.is_empty() {
                            self.call_moreta_constructor_ir(&object, *id, args)?;
                        }
                    }
                    self.check_moreta_invariants(&object, *id)?;
                    return Ok(Value {
                        repr: object,
                        ty: LlvmType::Ref,
                    });
                }
                let target = llvm_type(mode, self.modes)?;
                let size_ptr = self.temp("alloc_size_ptr");
                self.inst(&format!(
                    "{} = getelementptr [1 x {}], ptr null, i64 1",
                    size_ptr,
                    target.text()
                ));
                let size = self.temp("alloc_size");
                self.inst(&format!("{} = ptrtoint ptr {} to i64", size, size_ptr));
                let object = self.temp("allocated");
                self.inst(&format!(
                    "{} = call ptr @calloc(i64 1, i64 {})",
                    object, size
                ));
                if let Some(value) = value {
                    match target {
                        LlvmType::Ptr => {
                            let value = self.expr(value)?;
                            self.string_assign(&object, &value.repr);
                        }
                        LlvmType::Text { length, .. } => {
                            let value = self.expr(value)?;
                            self.text_assign(&object, length, &value)?;
                        }
                        LlvmType::PowerSet => {
                            let value = self.expr(value)?;
                            self.ps_assign(&object, &value)?;
                        }
                        LlvmType::Struct(_) if self.type_owns(target)? => {
                            self.store_owned_value(&object, target, value)?;
                        }
                        _ => {
                            let value = self.expr(value)?;
                            let value = self.convert(value, target)?;
                            let value = self.check_int_kind(
                                value,
                                match mode {
                                    Type::Int(kind) => *kind,
                                    _ => crate::types::IntKind::Long,
                                },
                            )?;
                            self.inst(&format!(
                                "store {} {}, ptr {}",
                                target.text(),
                                value.repr,
                                object
                            ));
                        }
                    }
                }
                Ok(Value {
                    repr: object,
                    ty: LlvmType::Ref,
                })
            }
            ir::Expr::SelfField {
                component, path, ..
            } => {
                let symbol = self
                    .self_symbol
                    .clone()
                    .ok_or_else(|| "llvm backend: SELF field outside a method".to_owned())?;
                let mode = self
                    .self_mode
                    .ok_or_else(|| "llvm backend: SELF field outside a method".to_owned())?;
                let (mut pointer, mut ty) = if let Some(local) = self.find_local(component) {
                    (local.symbol, local.ty)
                } else {
                    self.field_pointer_from(symbol, LlvmType::Moreta(mode), component)?
                };
                for field in path {
                    let (next, next_ty) = self.field_pointer_from(pointer, ty, field)?;
                    pointer = next;
                    ty = next_ty;
                }
                if matches!(
                    ty,
                    LlvmType::Text { .. }
                        | LlvmType::PowerSet
                        | LlvmType::Association
                        | LlvmType::Access { .. }
                        | LlvmType::Moreta(_)
                ) {
                    return Ok(Value { repr: pointer, ty });
                }
                let tmp = self.temp("self_field_load");
                self.inst(&format!("{} = load {}, ptr {}", tmp, ty.text(), pointer));
                Ok(Value { repr: tmp, ty })
            }
            ir::Expr::Association {
                op,
                first,
                first_ref,
                second,
                index,
                usage,
                where_expr,
                value,
                ..
            } => {
                use crate::builtins::AssociationOp;
                let (target, target_ty) = self.association_target(first, first_ref)?;
                let wants_text = matches!(target_ty, LlvmType::Text { .. });
                let (low, high, indexed) = match target_ty {
                    LlvmType::Access { low, high, indexed } => (low, high, indexed),
                    LlvmType::Text {
                        low, high, indexed, ..
                    } => (low, high, indexed),
                    _ => (0, 0, false),
                };
                let index_value = if let Some(index) = index {
                    let value = self.expr(index)?;
                    self.convert(value, LlvmType::I64)?.repr
                } else {
                    "0".to_owned()
                };
                let has_index = if index.is_some() { 1 } else { 0 };
                match op {
                    AssociationOp::Associate => {
                        let path = value
                            .as_ref()
                            .ok_or_else(|| "llvm backend: ASSOCIATE requires a path".to_owned())?;
                        let path = self.expr(path)?;
                        self.inst(&format!(
                            "call void @z_associate(ptr {}, ptr {})",
                            target, path.repr
                        ));
                    }
                    AssociationOp::Dissociate => {
                        self.inst(&format!("call void @z_dissociate(ptr {})", target));
                    }
                    AssociationOp::Create => {
                        self.inst(&format!("call void @z_create_association(ptr {})", target));
                    }
                    AssociationOp::Delete => {
                        self.inst(&format!("call void @z_delete_association(ptr {})", target));
                    }
                    AssociationOp::IsAssociated => {
                        let result = self.temp("assoc_associated");
                        self.inst(&format!(
                            "{} = call i32 @z_association_is_associated(ptr {})",
                            result, target
                        ));
                        let value = self.temp("assoc_bool");
                        self.inst(&format!("{} = icmp ne i32 {}, 0", value, result));
                        return Ok(Value {
                            repr: value,
                            ty: LlvmType::I1,
                        });
                    }
                    AssociationOp::Existing
                    | AssociationOp::Readable
                    | AssociationOp::Writeable
                    | AssociationOp::Indexable
                    | AssociationOp::Sequencible
                    | AssociationOp::Variable => {
                        let attribute = match op {
                            AssociationOp::Existing => 0,
                            AssociationOp::Readable => 1,
                            AssociationOp::Writeable => 2,
                            AssociationOp::Indexable => 3,
                            AssociationOp::Sequencible => 4,
                            AssociationOp::Variable => 5,
                            _ => unreachable!(),
                        };
                        let result = self.temp("assoc_attribute");
                        self.inst(&format!(
                            "{} = call i32 @z_association_attribute(ptr {}, i32 {})",
                            result, target, attribute
                        ));
                        let value = self.temp("assoc_bool");
                        self.inst(&format!("{} = icmp ne i32 {}, 0", value, result));
                        return Ok(Value {
                            repr: value,
                            ty: LlvmType::I1,
                        });
                    }
                    AssociationOp::GetAssociation => {
                        let result = self.temp("assoc_ref");
                        self.inst(&format!(
                            "{} = call ptr @z_get_association(ptr {})",
                            result, target
                        ));
                        return Ok(Value {
                            repr: result,
                            ty: LlvmType::Ref,
                        });
                    }
                    AssociationOp::GetUsage => {
                        let result = self.temp("access_usage");
                        let function = if wants_text {
                            "z_text_usage"
                        } else {
                            "z_access_usage"
                        };
                        self.inst(&format!(
                            "{} = call i64 @{}(ptr {})",
                            result, function, target
                        ));
                        return Ok(Value {
                            repr: result,
                            ty: LlvmType::I64,
                        });
                    }
                    AssociationOp::OutOfFile => {
                        let result = self.temp("access_out_of_file");
                        let function = if wants_text {
                            "z_text_out_of_file"
                        } else {
                            "z_access_out_of_file"
                        };
                        self.inst(&format!(
                            "{} = call i32 @{}(ptr {})",
                            result, function, target
                        ));
                        let value = self.temp("access_bool");
                        self.inst(&format!("{} = icmp ne i32 {}, 0", value, result));
                        return Ok(Value {
                            repr: value,
                            ty: LlvmType::I1,
                        });
                    }
                    AssociationOp::Connect => {
                        let association = second.as_ref().ok_or_else(|| {
                            "llvm backend: CONNECT requires an association".to_owned()
                        })?;
                        let association = self.location(association)?;
                        let usage = match usage {
                            Some(usage) => {
                                let value = self.expr(usage)?;
                                self.convert(value, LlvmType::I64)?.repr
                            }
                            None => "2".to_owned(),
                        };
                        let where_value = match where_expr {
                            Some(where_expr) => {
                                let value = self.expr(where_expr)?;
                                self.convert(value, LlvmType::I64)?.repr
                            }
                            None => "0".to_owned(),
                        };
                        let function = if wants_text {
                            "z_connect_text"
                        } else {
                            "z_connect_access"
                        };
                        self.inst(&format!(
                            "call void @{}(ptr {}, ptr {}, i32 {}, i32 {}, i32 {}, i32 {}, i64 {}, i64 {}, i64 {})",
                            function,
                            target,
                            association.symbol,
                            usage,
                            where_value,
                            if indexed { 1 } else { 0 },
                            has_index,
                            index_value,
                            low,
                            high
                        ));
                    }
                    AssociationOp::Disconnect => {
                        let function = if wants_text {
                            "z_disconnect_text"
                        } else {
                            "z_disconnect_access"
                        };
                        self.inst(&format!("call void @{}(ptr {})", function, target));
                    }
                    AssociationOp::ReadRecord => {
                        let result = self.temp("record");
                        self.inst(&format!(
                            "{} = call ptr @z_read_record(ptr {}, i32 {}, i64 {}, i64 {}, i64 {})",
                            result, target, has_index, index_value, low, high
                        ));
                        if let Some(destination) = second {
                            let destination = self.location(destination)?;
                            self.string_assign(&destination.symbol, &result);
                        }
                    }
                    AssociationOp::WriteRecord => {
                        let record = value.as_ref().ok_or_else(|| {
                            "llvm backend: WRITERECORD requires a record".to_owned()
                        })?;
                        let record = self.expr(record)?;
                        self.inst(&format!(
                            "call void @z_write_record(ptr {}, i32 {}, i64 {}, ptr {}, i64 {}, i64 {})",
                            target, has_index, index_value, record.repr, low, high
                        ));
                    }
                    AssociationOp::Modify => {}
                }
                Ok(Value {
                    repr: "0".to_owned(),
                    ty: LlvmType::I64,
                })
            }
            ir::Expr::TextSub {
                op,
                target,
                source,
                source_ref,
                ..
            } => {
                use crate::builtins::TextSubOp;
                let location = self.location(target)?;
                let LlvmType::Text { .. } = location.ty else {
                    return Err(
                        "llvm backend: text sub-location requires a TEXT location".to_owned()
                    );
                };
                let source_pointer = |this: &mut Self| -> Result<String, String> {
                    if let Some(source) = source_ref {
                        return Ok(this.expr(source)?.repr);
                    }
                    let name = source.as_ref().ok_or_else(|| {
                        "llvm backend: text sub-location source is missing".to_owned()
                    })?;
                    Ok(this.location(name)?.symbol)
                };
                match op {
                    TextSubOp::GetAccess => {
                        let result = self.temp("text_access");
                        self.inst(&format!(
                            "{} = call ptr @z_text_get_access(ptr {})",
                            result, location.symbol
                        ));
                        Ok(Value {
                            repr: result,
                            ty: LlvmType::Ref,
                        })
                    }
                    TextSubOp::SetAccess => {
                        let source = source_pointer(self)?;
                        self.inst(&format!(
                            "call void @z_text_set_access(ptr {}, ptr {})",
                            location.symbol, source
                        ));
                        Ok(Value {
                            repr: "0".to_owned(),
                            ty: LlvmType::I64,
                        })
                    }
                    TextSubOp::GetRecord => {
                        let result = self.temp("text_record");
                        self.inst(&format!(
                            "{} = call ptr @z_text_get_record(ptr {})",
                            result, location.symbol
                        ));
                        Ok(Value {
                            repr: result,
                            ty: LlvmType::Ref,
                        })
                    }
                    TextSubOp::SetRecord => {
                        let source = source_pointer(self)?;
                        self.inst(&format!(
                            "call void @z_text_set_record(ptr {}, ptr {})",
                            location.symbol, source
                        ));
                        Ok(Value {
                            repr: "0".to_owned(),
                            ty: LlvmType::I64,
                        })
                    }
                }
            }
            ir::Expr::TextIo {
                kind,
                target,
                index,
                ops,
                io,
                ..
            } => {
                if *kind == crate::builtins::TextIo::Read {
                    return self.text_io_read(target, index, ops, io);
                }
                let location = self.location(target)?;
                let (text_ptr, length, low, high, string_target) =
                    match location.ty {
                        LlvmType::Text {
                            length, low, high, ..
                        } => (location.symbol.clone(), length, low, high, None),
                        LlvmType::Ptr => {
                            let text = self.temp("text_string");
                            self.inst(&format!("{} = alloca %ZText", text));
                            self.inst(&format!("store %ZText zeroinitializer, ptr {}", text));
                            let current = self.temp("text_string_value");
                            self.inst(&format!("{} = load ptr, ptr {}", current, location.symbol));
                            let value = self.temp("text_string_init");
                            self.inst(&format!(
                                "{} = call %ZText @z_text_from_string(ptr {})",
                                value, current
                            ));
                            self.inst(&format!("store %ZText {}, ptr {}", value, text));
                            (
                                text,
                                9223372036854775807,
                                0,
                                0,
                                Some(location.symbol.clone()),
                            )
                        }
                        _ => return Err(
                            "llvm backend: text transfer target must be a TEXT or CHARS location"
                                .to_owned(),
                        ),
                    };
                let has_index = if index.is_some() { 1 } else { 0 };
                let index_value = if let Some(index) = index {
                    let value = self.expr(index)?;
                    self.convert(value, LlvmType::I64)?.repr
                } else {
                    "0".to_owned()
                };
                self.inst(&format!(
                    "call void @z_text_begin_write(ptr {}, i32 {}, i64 {}, i64 {}, i64 {}, i64 {})",
                    text_ptr, has_index, index_value, low, high, length
                ));
                let mut io_index = 0usize;
                for operation in ops {
                    use crate::builtins::{ClauseWidth, ConversionCode, FormatOp};
                    match operation {
                        FormatOp::Text(text) => {
                            let text = self.string_constant(text);
                            self.inst(&format!(
                                "call void @z_text_write(ptr {}, ptr {}, i64 {})",
                                text_ptr, text, length
                            ));
                        }
                        FormatOp::Convert(conversion) => {
                            let width = match conversion.width {
                                ClauseWidth::Fixed(width) => width.to_string(),
                                ClauseWidth::Variable => {
                                    let node = match io.get(io_index) {
                                        Some(ir::TextIoArg::Value(node)) => node.clone(),
                                        _ => {
                                            return Err(
                                                "llvm backend: text transfer is missing a variable width argument"
                                                    .to_owned(),
                                            )
                                        }
                                    };
                                    io_index += 1;
                                    let value = self.expr(&node)?;
                                    let value = self.convert(value, LlvmType::I64)?;
                                    value.repr
                                }
                            };
                            let node = match io.get(io_index) {
                                Some(ir::TextIoArg::Value(node)) => node.clone(),
                                _ => {
                                    return Err(
                                        "llvm backend: text transfer is missing an io argument"
                                            .to_owned(),
                                    )
                                }
                            };
                            io_index += 1;
                            let value = self.expr(&node)?;
                            let left = if conversion.left { 1 } else { 0 };
                            let overflow = if conversion.overflow { 1 } else { 0 };
                            let pad = conversion.pad as u32;
                            let base = match conversion.code {
                                ConversionCode::Binary => 2,
                                ConversionCode::Octal => 8,
                                ConversionCode::Hex => 16,
                                ConversionCode::Default | ConversionCode::Scientific => 10,
                            };
                            let fractional = conversion
                                .fractional_width
                                .map(|value| value as i32)
                                .unwrap_or(-1);
                            let exponent = conversion
                                .exponent_width
                                .map(|value| value as i32)
                                .unwrap_or(-1);
                            let scientific =
                                if matches!(conversion.code, ConversionCode::Scientific) {
                                    1
                                } else {
                                    0
                                };
                            match value.ty {
                                LlvmType::I64 | LlvmType::Range { .. } => {
                                    self.inst(&format!(
                                        "call void @z_text_write_int_format(ptr {}, i64 {}, i64 {}, i32 {}, i64 {}, i32 {}, i32 {}, i32 {})",
                                        text_ptr,
                                        value.repr,
                                        length,
                                        base,
                                        width,
                                        left,
                                        pad,
                                        overflow
                                    ));
                                }
                                LlvmType::I1 => {
                                    let widened = self.temp("text_bool");
                                    self.inst(&format!(
                                        "{} = zext i1 {} to i32",
                                        widened, value.repr
                                    ));
                                    self.inst(&format!(
                                        "call void @z_text_write_bool_format(ptr {}, i32 {}, i64 {}, i64 {}, i32 {}, i32 {}, i32 {})",
                                        text_ptr,
                                        widened,
                                        length,
                                        width,
                                        left,
                                        pad,
                                        overflow
                                    ));
                                }
                                LlvmType::I32 => {
                                    self.inst(&format!(
                                        "call void @z_text_write_char_format(ptr {}, i32 {}, i64 {}, i64 {}, i32 {}, i32 {}, i32 {})",
                                        text_ptr,
                                        value.repr,
                                        length,
                                        width,
                                        left,
                                        pad,
                                        overflow
                                    ));
                                }
                                LlvmType::Ptr => {
                                    self.inst(&format!(
                                        "call void @z_text_write_string_format(ptr {}, ptr {}, i64 {}, i64 {}, i32 {}, i32 {}, i32 {})",
                                        text_ptr,
                                        value.repr,
                                        length,
                                        width,
                                        left,
                                        pad,
                                        overflow
                                    ));
                                }
                                LlvmType::Double => {
                                    self.inst(&format!(
                                        "call void @z_text_write_float_format(ptr {}, double {}, i64 {}, i32 {}, i64 {}, i32 {}, i32 {}, i32 {}, i32 {}, i32 {})",
                                        text_ptr,
                                        value.repr,
                                        length,
                                        scientific,
                                        width,
                                        left,
                                        pad,
                                        overflow,
                                        fractional,
                                        exponent
                                    ));
                                }
                                other => {
                                    return Err(format!(
                                        "llvm backend: cannot write {} with a text conversion",
                                        other.text()
                                    ))
                                }
                            }
                        }
                        FormatOp::Edit(editing) => {
                            let width = match editing.width {
                                ClauseWidth::Fixed(width) => width.to_string(),
                                ClauseWidth::Variable => {
                                    let node = match io.get(io_index) {
                                        Some(ir::TextIoArg::Value(node)) => node.clone(),
                                        _ => {
                                            return Err(
                                                "llvm backend: text transfer is missing a variable width argument"
                                                    .to_owned(),
                                            )
                                        }
                                    };
                                    io_index += 1;
                                    let value = self.expr(&node)?;
                                    self.convert(value, LlvmType::I64)?.repr
                                }
                            };
                            let code = match editing.code {
                                crate::builtins::EditingCode::Space => 0,
                                crate::builtins::EditingCode::SkipRight => 1,
                                crate::builtins::EditingCode::SkipLeft => 2,
                                crate::builtins::EditingCode::Tab => 3,
                            };
                            self.inst(&format!(
                                "call void @z_text_edit_write(ptr {}, i32 {}, i64 {}, i64 {})",
                                text_ptr, code, width, length
                            ));
                        }
                        FormatOp::Io(control) => {
                            let code = match control {
                                crate::builtins::IoControl::NextRecord => 0,
                                crate::builtins::IoControl::NextPage => 1,
                                crate::builtins::IoControl::CurrentLine => 2,
                                crate::builtins::IoControl::Prompt => 3,
                                crate::builtins::IoControl::Emit => 4,
                                crate::builtins::IoControl::EndPage => 5,
                            };
                            self.inst(&format!(
                                "call void @z_text_io_write(ptr {}, i32 {}, i64 {})",
                                text_ptr, code, length
                            ));
                        }
                    }
                }
                self.inst(&format!("call void @z_text_end_write(ptr {})", text_ptr));
                if let Some(slot) = string_target {
                    let view = self.temp("text_string_view");
                    self.inst(&format!(
                        "{} = call ptr @z_text_view(ptr {})",
                        view, text_ptr
                    ));
                    self.inst(&format!(
                        "call void @z_string_assign(ptr {}, ptr {})",
                        slot, view
                    ));
                    self.inst(&format!("call void @z_text_drop(ptr {})", text_ptr));
                }
                Ok(Value {
                    repr: "0".to_owned(),
                    ty: LlvmType::I64,
                })
            }
            other => Err(format!(
                "llvm backend: expression `{}` is not supported yet",
                expression_name(other)
            )),
        }
    }

    fn sequence_parts(&mut self, value: &Value) -> Result<(String, String), String> {
        match value.ty {
            LlvmType::Array(_, len) => Ok((value.repr.clone(), len.to_string())),
            LlvmType::Slice(_) => {
                let data = self.slice_field(&value.repr, 0);
                let len = self.slice_field(&value.repr, 1);
                Ok((data, len))
            }
            _ => Err("llvm backend: array value expected".to_owned()),
        }
    }

    fn compare_struct_at(&mut self, left: &str, right: &str, id: ModeId) -> Result<String, String> {
        let fields = self
            .modes
            .get(id)
            .fields
            .iter()
            .map(|field| field.name.clone())
            .collect::<Vec<_>>();
        let mut accumulator: Option<String> = None;
        for name in fields {
            let (left_pointer, field_ty) =
                self.field_pointer_from(left.to_owned(), LlvmType::Struct(id), &name)?;
            let (right_pointer, _) =
                self.field_pointer_from(right.to_owned(), LlvmType::Struct(id), &name)?;
            let equal = self.compare_values_at(&left_pointer, &right_pointer, field_ty)?;
            accumulator = Some(match accumulator {
                Some(previous) => {
                    let combined = self.temp("struct_field_eq");
                    self.inst(&format!("{} = and i1 {}, {}", combined, previous, equal));
                    combined
                }
                None => equal,
            });
        }
        Ok(accumulator.unwrap_or_else(|| "true".to_owned()))
    }

    fn compare_values_at(
        &mut self,
        left: &str,
        right: &str,
        ty: LlvmType,
    ) -> Result<String, String> {
        match ty {
            LlvmType::Ptr => {
                let left_value = self.temp("cmp_string_left");
                self.inst(&format!("{} = load ptr, ptr {}", left_value, left));
                let right_value = self.temp("cmp_string_right");
                self.inst(&format!("{} = load ptr, ptr {}", right_value, right));
                let comparison = self.temp("cmp_strcmp");
                self.inst(&format!(
                    "{} = call i32 @strcmp(ptr {}, ptr {})",
                    comparison, left_value, right_value
                ));
                let result = self.temp("cmp_string_eq");
                self.inst(&format!("{} = icmp eq i32 {}, 0", result, comparison));
                Ok(result)
            }
            LlvmType::Struct(id) => self.compare_struct_at(left, right, id),
            LlvmType::Array(element, len) => {
                let mut accumulator: Option<String> = None;
                for index in 0..len {
                    let left_pointer = self.temp("cmp_array_left");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        left_pointer,
                        len,
                        element.text(),
                        left,
                        index
                    ));
                    let right_pointer = self.temp("cmp_array_right");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        right_pointer,
                        len,
                        element.text(),
                        right,
                        index
                    ));
                    let equal =
                        self.compare_values_at(&left_pointer, &right_pointer, element.llvm_type())?;
                    accumulator = Some(match accumulator {
                        Some(previous) => {
                            let combined = self.temp("cmp_array_item");
                            self.inst(&format!("{} = and i1 {}, {}", combined, previous, equal));
                            combined
                        }
                        None => equal,
                    });
                }
                Ok(accumulator.unwrap_or_else(|| "true".to_owned()))
            }
            LlvmType::Double => {
                let left_value = self.temp("cmp_double_left");
                self.inst(&format!("{} = load double, ptr {}", left_value, left));
                let right_value = self.temp("cmp_double_right");
                self.inst(&format!("{} = load double, ptr {}", right_value, right));
                let result = self.temp("cmp_double_eq");
                self.inst(&format!(
                    "{} = fcmp oeq double {}, {}",
                    result, left_value, right_value
                ));
                Ok(result)
            }
            _ => {
                let left_value = self.temp("cmp_scalar_left");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    left_value,
                    ty.text(),
                    left
                ));
                let right_value = self.temp("cmp_scalar_right");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    right_value,
                    ty.text(),
                    right
                ));
                let result = self.temp("cmp_scalar_eq");
                self.inst(&format!(
                    "{} = icmp eq {} {}, {}",
                    result,
                    ty.text(),
                    left_value,
                    right_value
                ));
                Ok(result)
            }
        }
    }

    fn compare_elements(
        &mut self,
        left: &str,
        right: &str,
        index: &str,
        element: ArrayElement,
    ) -> Result<String, String> {
        let left_pointer = self.temp("cmp_elem_left");
        self.inst(&format!(
            "{} = getelementptr {}, ptr {}, i64 {}",
            left_pointer,
            element.text(),
            left,
            index
        ));
        let right_pointer = self.temp("cmp_elem_right");
        self.inst(&format!(
            "{} = getelementptr {}, ptr {}, i64 {}",
            right_pointer,
            element.text(),
            right,
            index
        ));
        let result = self.temp("cmp_elem");
        match element {
            ArrayElement::Ptr => {
                let left_value = self.temp("cmp_string_left");
                self.inst(&format!("{} = load ptr, ptr {}", left_value, left_pointer));
                let right_value = self.temp("cmp_string_right");
                self.inst(&format!(
                    "{} = load ptr, ptr {}",
                    right_value, right_pointer
                ));
                let comparison = self.temp("cmp_strcmp");
                self.inst(&format!(
                    "{} = call i32 @strcmp(ptr {}, ptr {})",
                    comparison, left_value, right_value
                ));
                self.inst(&format!("{} = icmp eq i32 {}, 0", result, comparison));
            }
            ArrayElement::Double => {
                let left_value = self.temp("cmp_double_left");
                self.inst(&format!(
                    "{} = load double, ptr {}",
                    left_value, left_pointer
                ));
                let right_value = self.temp("cmp_double_right");
                self.inst(&format!(
                    "{} = load double, ptr {}",
                    right_value, right_pointer
                ));
                self.inst(&format!(
                    "{} = fcmp oeq double {}, {}",
                    result, left_value, right_value
                ));
            }
            ArrayElement::Struct(id) => {
                return self.compare_struct_at(&left_pointer, &right_pointer, id);
            }
            ArrayElement::Bits => {
                let left_value = self.temp("cmp_bits_left");
                self.inst(&format!(
                    "{} = load %ZBits, ptr {}",
                    left_value, left_pointer
                ));
                let right_value = self.temp("cmp_bits_right");
                self.inst(&format!(
                    "{} = load %ZBits, ptr {}",
                    right_value, right_pointer
                ));
                let left_slot = self.temp("cmp_bits_left_slot");
                self.inst(&format!("{} = alloca %ZBits", left_slot));
                self.inst(&format!("store %ZBits {}, ptr {}", left_value, left_slot));
                let right_slot = self.temp("cmp_bits_right_slot");
                self.inst(&format!("{} = alloca %ZBits", right_slot));
                self.inst(&format!("store %ZBits {}, ptr {}", right_value, right_slot));
                let comparison = self.temp("cmp_bits");
                self.inst(&format!(
                    "{} = call i32 @z_bits_equal(ptr byval(%ZBits) align 8 {}, ptr byval(%ZBits) align 8 {})",
                    comparison, left_slot, right_slot
                ));
                self.inst(&format!("{} = icmp ne i32 {}, 0", result, comparison));
            }
            ArrayElement::PowerSet => {
                let comparison = self.temp("cmp_ps");
                self.inst(&format!(
                    "{} = call i32 @z_ps_equal_slot(ptr {}, ptr {})",
                    comparison, left_pointer, right_pointer
                ));
                self.inst(&format!("{} = icmp ne i32 {}, 0", result, comparison));
            }
            _ => {
                let ty = element.llvm_type();
                let left_value = self.temp("cmp_scalar_left");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    left_value,
                    ty.text(),
                    left_pointer
                ));
                let right_value = self.temp("cmp_scalar_right");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    right_value,
                    ty.text(),
                    right_pointer
                ));
                self.inst(&format!(
                    "{} = icmp eq {} {}, {}",
                    result,
                    ty.text(),
                    left_value,
                    right_value
                ));
            }
        }
        Ok(result)
    }

    fn array_equality(&mut self, op: BinaryOp, left: Value, right: Value) -> Result<Value, String> {
        if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
            return Err(
                "llvm backend: only equality comparison is supported for arrays".to_owned(),
            );
        }
        let left_element = left
            .ty
            .array_element()
            .ok_or_else(|| "llvm backend: array equality requires arrays".to_owned())?;
        let right_element = right
            .ty
            .array_element()
            .ok_or_else(|| "llvm backend: array equality requires arrays".to_owned())?;
        if left_element != right_element {
            return Err("llvm backend: array equality mode mismatch".to_owned());
        }
        let (left_data, left_len) = self.sequence_parts(&left)?;
        let (right_data, right_len) = self.sequence_parts(&right)?;
        let dynamic = left.ty.is_slice() || right.ty.is_slice();
        if !dynamic && left_len != right_len {
            let value = if op == BinaryOp::Eq { "false" } else { "true" };
            return Ok(Value {
                repr: value.to_owned(),
                ty: LlvmType::I1,
            });
        }
        let accumulator = self.temp("array_cmp_acc");
        self.inst(&format!("{} = alloca i1", accumulator));
        let index = self.temp("array_cmp_i");
        self.inst(&format!("{} = alloca i64", index));
        self.inst(&format!("store i64 0, ptr {}", index));
        let loop_entry = self.new_label("array_cmp_entry");
        let loop_cond = self.new_label("array_cmp_cond");
        let loop_body = self.new_label("array_cmp_body");
        let loop_end = self.new_label("array_cmp_end");
        if dynamic {
            let lengths_equal = self.temp("array_cmp_len");
            self.inst(&format!(
                "{} = icmp eq i64 {}, {}",
                lengths_equal, left_len, right_len
            ));
            self.inst(&format!("store i1 {}, ptr {}", lengths_equal, accumulator));
            self.inst(&format!(
                "br i1 {}, label %{}, label %{}",
                lengths_equal, loop_entry, loop_end
            ));
            self.terminated = true;
        } else {
            self.inst(&format!("store i1 true, ptr {}", accumulator));
            self.inst(&format!("br label %{}", loop_entry));
            self.terminated = true;
        }
        self.start_block(&loop_entry);
        self.inst(&format!("br label %{}", loop_cond));
        self.terminated = true;
        self.start_block(&loop_cond);
        let current = self.temp("array_cmp_cur");
        self.inst(&format!("{} = load i64, ptr {}", current, index));
        let in_range = self.temp("array_cmp_range");
        self.inst(&format!(
            "{} = icmp slt i64 {}, {}",
            in_range, current, left_len
        ));
        self.inst(&format!(
            "br i1 {}, label %{}, label %{}",
            in_range, loop_body, loop_end
        ));
        self.terminated = true;
        self.start_block(&loop_body);
        let equal = self.compare_elements(&left_data, &right_data, &current, left_element)?;
        let previous = self.temp("array_cmp_prev");
        self.inst(&format!("{} = load i1, ptr {}", previous, accumulator));
        let combined = self.temp("array_cmp_next");
        self.inst(&format!("{} = and i1 {}, {}", combined, previous, equal));
        self.inst(&format!("store i1 {}, ptr {}", combined, accumulator));
        let next = self.temp("array_cmp_next_i");
        self.inst(&format!("{} = add i64 {}, 1", next, current));
        self.inst(&format!("store i64 {}, ptr {}", next, index));
        self.inst(&format!("br label %{}", loop_cond));
        self.terminated = true;
        self.start_block(&loop_end);
        let result = self.temp("array_cmp_result");
        self.inst(&format!("{} = load i1, ptr {}", result, accumulator));
        if op == BinaryOp::Ne {
            let inverted = self.temp("array_cmp_inverted");
            self.inst(&format!("{} = xor i1 {}, true", inverted, result));
            return Ok(Value {
                repr: inverted,
                ty: LlvmType::I1,
            });
        }
        Ok(Value {
            repr: result,
            ty: LlvmType::I1,
        })
    }

    fn ps_binary(&mut self, op: BinaryOp, left: Value, right: Value) -> Result<Value, String> {
        if left.ty != LlvmType::PowerSet || right.ty != LlvmType::PowerSet {
            return Err(format!(
                "llvm backend: cannot combine {} with {}",
                left.ty.text(),
                right.ty.text()
            ));
        }
        let result = self.temp("ps_result");
        match op {
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => {
                let function = match op {
                    BinaryOp::Eq | BinaryOp::Ne => "z_ps_equal_slot",
                    BinaryOp::Lt => "z_ps_lt_slot",
                    BinaryOp::Le => "z_ps_le_slot",
                    BinaryOp::Gt => "z_ps_gt_slot",
                    BinaryOp::Ge => "z_ps_ge_slot",
                    _ => unreachable!(),
                };
                self.inst(&format!(
                    "{} = call i32 @{}(ptr {}, ptr {})",
                    result, function, left.repr, right.repr
                ));
                let compared = self.temp("ps_compare");
                self.inst(&format!("{} = icmp ne i32 {}, 0", compared, result));
                if op == BinaryOp::Ne {
                    let inverted = self.temp("ps_not_equal");
                    self.inst(&format!("{} = xor i1 {}, true", inverted, compared));
                    return Ok(Value {
                        repr: inverted,
                        ty: LlvmType::I1,
                    });
                }
                Ok(Value {
                    repr: compared,
                    ty: LlvmType::I1,
                })
            }
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul => {
                let function = match op {
                    BinaryOp::Add => "z_ps_union_slot",
                    BinaryOp::Sub => "z_ps_difference_slot",
                    BinaryOp::Mul => "z_ps_intersection_slot",
                    _ => unreachable!(),
                };
                self.inst(&format!(
                    "{} = call %ZPowerSet @{}(ptr {}, ptr {})",
                    result, function, left.repr, right.repr
                ));
                let slot = self.temp("ps_owned");
                self.inst(&format!("{} = alloca %ZPowerSet", slot));
                self.inst(&format!("store %ZPowerSet {}, ptr {}", result, slot));
                self.inst(&format!(
                    "call void @z_cleanup_push(ptr @z_ps_drop_slot, ptr {})",
                    slot
                ));
                Ok(Value {
                    repr: slot,
                    ty: LlvmType::PowerSet,
                })
            }
            _ => Err(format!(
                "llvm backend: operator `{:?}` is not supported for powersets",
                op
            )),
        }
    }

    fn text_equality(&mut self, op: BinaryOp, left: Value, right: Value) -> Result<Value, String> {
        if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
            return Err(
                "llvm backend: only equality comparison is supported for text locations".to_owned(),
            );
        }
        let compared = self.temp("text_cmp");
        match (left.ty, right.ty) {
            (LlvmType::Text { .. }, LlvmType::Text { .. }) => {
                self.inst(&format!(
                    "{} = call i32 @z_text_equal_text(ptr {}, ptr {})",
                    compared, left.repr, right.repr
                ));
            }
            (LlvmType::Text { .. }, LlvmType::Ptr) => {
                self.inst(&format!(
                    "{} = call i32 @z_text_equal_string(ptr {}, ptr {})",
                    compared, left.repr, right.repr
                ));
            }
            (LlvmType::Ptr, LlvmType::Text { .. }) => {
                self.inst(&format!(
                    "{} = call i32 @z_text_equal_string(ptr {}, ptr {})",
                    compared, right.repr, left.repr
                ));
            }
            (left, right) => {
                return Err(format!(
                    "llvm backend: cannot compare {} with {}",
                    left.text(),
                    right.text()
                ))
            }
        }
        let equal = self.temp("text_equal");
        self.inst(&format!("{} = icmp ne i32 {}, 0", equal, compared));
        if op == BinaryOp::Ne {
            let inverted = self.temp("text_not_equal");
            self.inst(&format!("{} = xor i1 {}, true", inverted, equal));
            return Ok(Value {
                repr: inverted,
                ty: LlvmType::I1,
            });
        }
        Ok(Value {
            repr: equal,
            ty: LlvmType::I1,
        })
    }

    fn binary_values(&mut self, op: BinaryOp, left: Value, right: Value) -> Result<Value, String> {
        if let LlvmType::Struct(id) = left.ty {
            if left.ty != right.ty {
                return Err("llvm backend: structure equality mode mismatch".to_owned());
            }
            if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
                return Err(
                    "llvm backend: only equality comparison is supported for structures".to_owned(),
                );
            }
            let left_pointer = self.struct_value_pointer(left, LlvmType::Struct(id))?;
            let right_pointer = self.struct_value_pointer(right, LlvmType::Struct(id))?;
            let result = self.compare_struct_at(&left_pointer, &right_pointer, id)?;
            if op == BinaryOp::Ne {
                let inverted = self.temp("struct_cmp_inverted");
                self.inst(&format!("{} = xor i1 {}, true", inverted, result));
                return Ok(Value {
                    repr: inverted,
                    ty: LlvmType::I1,
                });
            }
            return Ok(Value {
                repr: result,
                ty: LlvmType::I1,
            });
        }
        if left.ty.array_element().is_some() || right.ty.array_element().is_some() {
            return self.array_equality(op, left, right);
        }
        if op == BinaryOp::In && right.ty == LlvmType::PowerSet {
            let member = match left.ty {
                LlvmType::I64 | LlvmType::Range { .. } => left,
                LlvmType::I1 => {
                    let widened = self.temp("ps_member_bool");
                    self.inst(&format!("{} = zext i1 {} to i64", widened, left.repr));
                    Value {
                        repr: widened,
                        ty: LlvmType::I64,
                    }
                }
                LlvmType::I32 => {
                    let widened = self.temp("ps_member_char");
                    self.inst(&format!("{} = sext i32 {} to i64", widened, left.repr));
                    Value {
                        repr: widened,
                        ty: LlvmType::I64,
                    }
                }
                other => {
                    return Err(format!(
                        "llvm backend: `{}` cannot be a powerset member",
                        other.text()
                    ))
                }
            };
            let contained = self.temp("ps_contains");
            self.inst(&format!(
                "{} = call i32 @z_ps_contains_slot(ptr {}, i64 {})",
                contained, right.repr, member.repr
            ));
            let result = self.temp("ps_in");
            self.inst(&format!("{} = icmp ne i32 {}, 0", result, contained));
            return Ok(Value {
                repr: result,
                ty: LlvmType::I1,
            });
        }
        if left.ty == LlvmType::PowerSet || right.ty == LlvmType::PowerSet {
            return self.ps_binary(op, left, right);
        }
        if matches!(left.ty, LlvmType::Text { .. }) || matches!(right.ty, LlvmType::Text { .. }) {
            return self.text_equality(op, left, right);
        }
        let ty = left.ty;
        if ty != right.ty {
            return Err("llvm backend: binary operand type mismatch".to_owned());
        }
        let tmp = self.temp("bin");
        if ty == LlvmType::Bits {
            let left_slot = self.bits_slot(&left)?;
            let right_slot = self.bits_slot(&right)?;
            let function = match op {
                BinaryOp::And | BinaryOp::AndIf => "z_bits_and",
                BinaryOp::Or | BinaryOp::OrIf => "z_bits_or",
                BinaryOp::Xor => "z_bits_xor",
                BinaryOp::Concat => "z_bits_concat",
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge => {
                    let comparison = self.temp("bits_cmp");
                    let (function, predicate) = match op {
                        BinaryOp::Eq => ("z_bits_equal", "ne"),
                        BinaryOp::Ne => ("z_bits_equal", "eq"),
                        BinaryOp::Lt => ("z_bits_compare", "slt"),
                        BinaryOp::Le => ("z_bits_compare", "sle"),
                        BinaryOp::Gt => ("z_bits_compare", "sgt"),
                        BinaryOp::Ge => ("z_bits_compare", "sge"),
                        _ => unreachable!(),
                    };
                    self.inst(&format!(
                        "{} = call i32 @{}(ptr byval(%ZBits) align 8 {}, ptr byval(%ZBits) align 8 {})",
                        comparison, function, left_slot, right_slot
                    ));
                    let result = self.temp("bits_result");
                    self.inst(&format!(
                        "{} = icmp {} i32 {}, 0",
                        result, predicate, comparison
                    ));
                    return Ok(Value {
                        repr: result,
                        ty: LlvmType::I1,
                    });
                }
                _ => {
                    return Err(format!(
                        "llvm backend: binary operator `{:?}` is not supported for bit strings",
                        op
                    ))
                }
            };
            self.inst(&format!(
                "{} = call %ZBits @{}(ptr byval(%ZBits) align 8 {}, ptr byval(%ZBits) align 8 {})",
                tmp, function, left_slot, right_slot
            ));
            return Ok(Value {
                repr: tmp,
                ty: LlvmType::Bits,
            });
        }
        if ty == LlvmType::Ref {
            if !matches!(op, BinaryOp::Eq | BinaryOp::Ne) {
                return Err(
                    "llvm backend: only equality comparison is supported for references yet"
                        .to_owned(),
                );
            }
            let predicate = if op == BinaryOp::Eq { "eq" } else { "ne" };
            let result = self.temp("ref_cmp");
            self.inst(&format!(
                "{} = icmp {} ptr {}, {}",
                result, predicate, left.repr, right.repr
            ));
            return Ok(Value {
                repr: result,
                ty: LlvmType::I1,
            });
        }
        if ty == LlvmType::Ptr {
            match op {
                BinaryOp::Concat => {
                    self.inst(&format!(
                        "{} = call ptr @z_concat(ptr {}, ptr {})",
                        tmp, left.repr, right.repr
                    ));
                    return Ok(self.own_string(tmp));
                }
                BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge => {
                    let comparison = self.temp("strcmp");
                    self.inst(&format!(
                        "{} = call i32 @strcmp(ptr {}, ptr {})",
                        comparison, left.repr, right.repr
                    ));
                    let predicate = match op {
                        BinaryOp::Eq => "eq",
                        BinaryOp::Ne => "ne",
                        BinaryOp::Lt => "slt",
                        BinaryOp::Le => "sle",
                        BinaryOp::Gt => "sgt",
                        BinaryOp::Ge => "sge",
                        _ => unreachable!(),
                    };
                    let result = self.temp("str_cmp");
                    self.inst(&format!(
                        "{} = icmp {} i32 {}, 0",
                        result, predicate, comparison
                    ));
                    return Ok(Value {
                        repr: result,
                        ty: LlvmType::I1,
                    });
                }
                _ => return Err("llvm backend: unsupported string binary operation".to_owned()),
            }
        }
        match op {
            BinaryOp::Add
            | BinaryOp::Sub
            | BinaryOp::Mul
            | BinaryOp::Div
            | BinaryOp::Mod
            | BinaryOp::Rem
            | BinaryOp::Pow => {
                if ty == LlvmType::I64 {
                    let function = match op {
                        BinaryOp::Add => "z_add",
                        BinaryOp::Sub => "z_sub",
                        BinaryOp::Mul => "z_mul",
                        BinaryOp::Div => "z_div",
                        BinaryOp::Mod | BinaryOp::Rem => "z_mod",
                        BinaryOp::Pow => "z_pow",
                        _ => unreachable!(),
                    };
                    self.inst(&format!(
                        "{} = call i64 @{}(i64 {}, i64 {})",
                        tmp, function, left.repr, right.repr
                    ));
                } else {
                    if ty == LlvmType::Double && op == BinaryOp::Div {
                        self.inst(&format!(
                            "{} = call double @z_fdiv(double {}, double {})",
                            tmp, left.repr, right.repr
                        ));
                    } else {
                        let instruction = match (ty, op) {
                            (LlvmType::Double, BinaryOp::Add) => "fadd",
                            (LlvmType::Double, BinaryOp::Sub) => "fsub",
                            (LlvmType::Double, BinaryOp::Mul) => "fmul",
                            _ => {
                                return Err(
                                    "llvm backend: unsupported arithmetic operands".to_owned()
                                )
                            }
                        };
                        self.inst(&format!(
                            "{} = {} {} {}, {}",
                            tmp,
                            instruction,
                            ty.text(),
                            left.repr,
                            right.repr
                        ));
                    }
                }
                Ok(Value { repr: tmp, ty })
            }
            BinaryOp::And | BinaryOp::AndIf | BinaryOp::Or | BinaryOp::OrIf | BinaryOp::Xor => {
                let instruction = match op {
                    BinaryOp::And | BinaryOp::AndIf => "and",
                    BinaryOp::Or | BinaryOp::OrIf => "or",
                    _ => "xor",
                };
                self.inst(&format!(
                    "{} = {} {} {}, {}",
                    tmp,
                    instruction,
                    ty.text(),
                    left.repr,
                    right.repr
                ));
                Ok(Value { repr: tmp, ty })
            }
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => {
                let predicate = match (ty, op) {
                    (LlvmType::I64 | LlvmType::I32 | LlvmType::I1, BinaryOp::Eq) => "eq",
                    (LlvmType::I64 | LlvmType::I32 | LlvmType::I1, BinaryOp::Ne) => "ne",
                    (LlvmType::I64 | LlvmType::I32, BinaryOp::Lt) => "slt",
                    (LlvmType::I64 | LlvmType::I32, BinaryOp::Le) => "sle",
                    (LlvmType::I64 | LlvmType::I32, BinaryOp::Gt) => "sgt",
                    (LlvmType::I64 | LlvmType::I32, BinaryOp::Ge) => "sge",
                    (LlvmType::Double, BinaryOp::Eq) => "oeq",
                    (LlvmType::Double, BinaryOp::Ne) => "une",
                    (LlvmType::Double, BinaryOp::Lt) => "olt",
                    (LlvmType::Double, BinaryOp::Le) => "ole",
                    (LlvmType::Double, BinaryOp::Gt) => "ogt",
                    (LlvmType::Double, BinaryOp::Ge) => "oge",
                    _ => return Err("llvm backend: unsupported comparison operands".to_owned()),
                };
                let instruction = if ty == LlvmType::Double {
                    "fcmp"
                } else {
                    "icmp"
                };
                self.inst(&format!(
                    "{} = {} {} {} {}, {}",
                    tmp,
                    instruction,
                    predicate,
                    ty.text(),
                    left.repr,
                    right.repr
                ));
                Ok(Value {
                    repr: tmp,
                    ty: LlvmType::I1,
                })
            }
            BinaryOp::Concat | BinaryOp::In => Err(format!(
                "llvm backend: binary operator `{:?}` is not supported yet",
                op
            )),
        }
    }

    fn call(&mut self, name: &str, args: &[Node], passing: &[Passing]) -> Result<Value, String> {
        let sig = self.resolve_proc(name)?;
        if sig.params.len() != args.len() {
            return Err("llvm backend: procedure argument count mismatch".to_owned());
        }
        if let Some(missing) = self
            .missing_outs
            .get(&(self.module, name.to_owned()))
            .cloned()
        {
            for parameter in missing {
                let code = self.string_constant("OUTFAIL");
                let message =
                    self.string_constant(&format!("OUT parameter `{parameter}` was not assigned"));
                self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
            }
            return Ok(Value {
                repr: "0".to_owned(),
                ty: LlvmType::I64,
            });
        }
        let result_slot = match sig.result {
            Some(result @ LlvmType::PowerSet) => {
                let slot = self.temp("ps_result");
                self.inst(&format!("{} = alloca {}", slot, result.text()));
                self.inst(&format!(
                    "store {} zeroinitializer, ptr {}",
                    result.text(),
                    slot
                ));
                self.inst(&format!(
                    "call void @z_cleanup_push(ptr @z_ps_drop_slot, ptr {})",
                    slot
                ));
                Some((slot, result))
            }
            Some(result @ LlvmType::Array(element, len)) => {
                let slot = self.temp("array_result");
                self.inst(&format!("{} = alloca {}", slot, result.text()));
                self.inst(&format!(
                    "store {} zeroinitializer, ptr {}",
                    result.text(),
                    slot
                ));
                self.register_array_cleanup(&slot, element, len)?;
                Some((slot, result))
            }
            Some(result @ LlvmType::Struct(id)) if self.type_owns(result)? => {
                let slot = self.temp("struct_result");
                self.inst(&format!("{} = alloca {}", slot, result.text()));
                self.inst(&format!(
                    "store {} zeroinitializer, ptr {}",
                    result.text(),
                    slot
                ));
                self.inst(&format!(
                    "call void @z_cleanup_push(ptr @z200_drop_struct_{}, ptr {})",
                    id.0, slot
                ));
                Some((slot, result))
            }
            _ => None,
        };
        let mut lowered = Vec::new();
        if let Some((slot, _)) = &result_slot {
            lowered.push(format!("ptr {}", slot));
        }
        for ((arg, ty), passing) in args.iter().zip(&sig.params).zip(passing) {
            if let Some((element, len)) = ty.array_parts() {
                if *passing != Passing::In
                    && matches!(
                        arg.as_ref(),
                        ir::Expr::ArrayLiteral { .. } | ir::Expr::MultiArrayLiteral { .. }
                    )
                {
                    return Err(
                        "llvm backend: array literals cannot be passed to OUT, INOUT, or LOC parameters"
                            .to_owned(),
                    );
                }
                let value = self.array_value(arg, *ty)?;
                let data = match value.ty {
                    LlvmType::Array(source_element, source_len) => {
                        if source_element != element || source_len != len {
                            return Err("llvm backend: array argument mode mismatch".to_owned());
                        }
                        value.repr
                    }
                    LlvmType::Slice(source_element) => {
                        if source_element != element {
                            return Err("llvm backend: array argument mode mismatch".to_owned());
                        }
                        let expected = len.to_string();
                        self.slice_check_len(&value.repr, &expected)
                    }
                    _ => return Err("llvm backend: array argument expected".to_owned()),
                };
                lowered.push(format!("ptr {}", data));
                continue;
            }
            if *passing != Passing::In {
                let pointer = self.expr_location_pointer(arg)?;
                lowered.push(format!("ptr {}", pointer));
                continue;
            }
            if matches!(ty, LlvmType::PowerSet) {
                let value = self.expr(arg)?;
                if value.ty != LlvmType::PowerSet {
                    return Err("llvm backend: powerset argument mode mismatch".to_owned());
                }
                lowered.push(format!("ptr {}", value.repr));
                continue;
            }
            if matches!(ty, LlvmType::Struct(_)) && self.type_owns(*ty)? {
                let value = self.expr(arg)?;
                let value = self.convert(value, *ty)?;
                let slot = self.struct_value_pointer(value, *ty)?;
                lowered.push(format!("ptr {}", slot));
                continue;
            }
            let value = self.expr(arg)?;
            let value = self.convert(value, *ty)?;
            lowered.push(format!("{} {}", ty.text(), value.repr));
        }
        match sig.result {
            Some(result) if result_slot.is_some() => {
                self.inst(&format!("call void {}({})", sig.symbol, lowered.join(", ")));
                let (slot, _) = result_slot.clone().expect("result slot");
                if result.is_array() || result == LlvmType::PowerSet {
                    Ok(Value {
                        repr: slot,
                        ty: result,
                    })
                } else {
                    let value = self.temp("struct_result_value");
                    self.inst(&format!("{} = load {}, ptr {}", value, result.text(), slot));
                    Ok(Value {
                        repr: value,
                        ty: result,
                    })
                }
            }
            Some(result) => {
                let tmp = self.temp("call");
                self.inst(&format!(
                    "{} = call {} {}({})",
                    tmp,
                    result.text(),
                    sig.symbol,
                    lowered.join(", ")
                ));
                if result == LlvmType::Ptr {
                    Ok(self.own_string(tmp))
                } else {
                    let value_ty = match result {
                        LlvmType::Range { .. } => LlvmType::I64,
                        ty => ty,
                    };
                    Ok(Value {
                        repr: tmp,
                        ty: value_ty,
                    })
                }
            }
            None => {
                self.inst(&format!("call void {}({})", sig.symbol, lowered.join(", ")));
                Ok(Value {
                    repr: "0".to_owned(),
                    ty: LlvmType::I64,
                })
            }
        }
    }

    fn builtin(
        &mut self,
        builtin: crate::builtins::Builtin,
        args: &[Node],
    ) -> Result<Value, String> {
        use crate::builtins::Builtin;
        match builtin {
            Builtin::Write | Builtin::WriteLine => {
                let newline = builtin == Builtin::WriteLine;
                if args.len() > 1 {
                    return Err("llvm backend: WRITE accepts at most one argument".to_owned());
                }
                if let Some(arg) = args.first() {
                    let value = self.expr(arg)?;
                    match value.ty {
                        LlvmType::Ptr if newline => {
                            self.inst(&format!("call i32 @puts(ptr {})", value.repr));
                        }
                        LlvmType::Ptr => {
                            let fmt = self.string_constant("%s");
                            self.inst(&format!(
                                "call i32 (ptr, ...) @printf(ptr {}, ptr {})",
                                fmt, value.repr
                            ));
                        }
                        LlvmType::PowerSet => {
                            return Err(
                                "llvm backend: powersets cannot be written with WRITE/WRITELINE"
                                    .to_owned(),
                            )
                        }
                        LlvmType::Buffer => {
                            return Err(
                                "llvm backend: buffers cannot be written with WRITE/WRITELINE"
                                    .to_owned(),
                            )
                        }
                        LlvmType::Association | LlvmType::Access { .. } => {
                            return Err(
                                "llvm backend: associations cannot be written with WRITE/WRITELINE"
                                    .to_owned(),
                            )
                        }
                        LlvmType::Moreta(_) | LlvmType::Event | LlvmType::Bits => {
                            return Err(
                                "llvm backend: this location cannot be written with WRITE/WRITELINE"
                                    .to_owned(),
                            )
                        }
                        LlvmType::Text { .. } => {
                            let view = self.temp("text_view");
                            self.inst(&format!(
                                "{} = call ptr @z_text_view(ptr {})",
                                view, value.repr
                            ));
                            if newline {
                                self.inst(&format!("call i32 @puts(ptr {})", view));
                            } else {
                                let fmt = self.string_constant("%s");
                                self.inst(&format!(
                                    "call i32 (ptr, ...) @printf(ptr {}, ptr {})",
                                    fmt, view
                                ));
                            }
                        }
                        LlvmType::I64 | LlvmType::Range { .. } => {
                            let fmt = self.string_constant(if newline { "%lld\n" } else { "%lld" });
                            self.inst(&format!(
                                "call i32 (ptr, ...) @printf(ptr {}, i64 {})",
                                fmt, value.repr
                            ));
                        }
                        LlvmType::I32 => {
                            let fmt = self.string_constant(if newline { "%c\n" } else { "%c" });
                            self.inst(&format!(
                                "call i32 (ptr, ...) @printf(ptr {}, i32 {})",
                                fmt, value.repr
                            ));
                        }
                        LlvmType::I1 => {
                            let wide = self.temp("bool_wide");
                            self.inst(&format!("{} = zext i1 {} to i32", wide, value.repr));
                            let fmt = self.string_constant(if newline { "%d\n" } else { "%d" });
                            self.inst(&format!(
                                "call i32 (ptr, ...) @printf(ptr {}, i32 {})",
                                fmt, wide
                            ));
                        }
                        LlvmType::Double => {
                            let fmt = self.string_constant(if newline { "%g\n" } else { "%g" });
                            self.inst(&format!(
                                "call i32 (ptr, ...) @printf(ptr {}, double {})",
                                fmt, value.repr
                            ));
                        }
                        LlvmType::Array(_, _)
                        | LlvmType::Struct(_)
                        | LlvmType::Ref
                        | LlvmType::Slice(_) => {
                            return Err(
                                "llvm backend: arrays, structures, and references cannot be passed to WRITE yet"
                                    .to_owned(),
                            )
                        }
                    }
                } else if newline {
                    let fmt = self.string_constant("\n");
                    self.inst(&format!("call i32 (ptr, ...) @printf(ptr {})", fmt));
                }
                Ok(Value {
                    repr: "0".to_owned(),
                    ty: LlvmType::I64,
                })
            }
            Builtin::Duration(unit) => {
                let value = args
                    .first()
                    .ok_or_else(|| "llvm backend: duration requires an argument".to_owned())?;
                let value = self.expr(value)?;
                let value = self.convert(value, LlvmType::I64)?;
                let multiplier = match unit {
                    crate::builtins::DurationUnit::Milliseconds => 1,
                    crate::builtins::DurationUnit::Seconds => 1_000,
                    crate::builtins::DurationUnit::Minutes => 60_000,
                    crate::builtins::DurationUnit::Hours => 3_600_000,
                    crate::builtins::DurationUnit::Days => 86_400_000,
                };
                let result = self.temp("duration");
                self.inst(&format!(
                    "{} = mul i64 {}, {}",
                    result, value.repr, multiplier
                ));
                Ok(Value {
                    repr: result,
                    ty: LlvmType::I64,
                })
            }
            Builtin::AbsoluteTime => {
                if args.is_empty() {
                    let value = self.temp("abstime");
                    self.inst(&format!("{} = call i64 @z_runtime_now()", value));
                    return Ok(Value {
                        repr: value,
                        ty: LlvmType::I64,
                    });
                }
                if args.len() != 6 {
                    return Err("llvm backend: ABSTIME expects zero or six arguments".to_owned());
                }
                let mut lowered = Vec::new();
                for arg in args {
                    let value = self.expr(arg)?;
                    let value = self.convert(value, LlvmType::I64)?;
                    lowered.push(value.repr);
                }
                let value = self.temp("abstime");
                self.inst(&format!(
                    "{} = call i64 @z_abs_time(i64 {}, i64 {}, i64 {}, i64 {}, i64 {}, i64 {})",
                    value, lowered[0], lowered[1], lowered[2], lowered[3], lowered[4], lowered[5]
                ));
                Ok(Value {
                    repr: value,
                    ty: LlvmType::I64,
                })
            }
            Builtin::Terminate => {
                let arg = args
                    .first()
                    .ok_or_else(|| "llvm backend: TERMINATE requires an argument".to_owned())?;
                let pointer = self.expr(arg)?;
                if pointer.ty != LlvmType::Ref {
                    return Err("llvm backend: TERMINATE requires a reference".to_owned());
                }
                let checked = self.temp("terminate_checked");
                self.inst(&format!(
                    "{} = call ptr @z_check_ref(ptr {})",
                    checked, pointer.repr
                ));
                let pointer = Value {
                    repr: checked,
                    ty: pointer.ty,
                };
                let pointee = arg.ty().as_ref().and_then(Self::ref_target_type);
                match pointee {
                    Some(LlvmType::Moreta(id)) => {
                        let name = if self.modes.moreta_destructor(id).is_some() {
                            format!("@z200_dest_moreta_{}", id.0)
                        } else {
                            format!("@z200_drop_moreta_{}", id.0)
                        };
                        self.inst(&format!("call void {}(ptr {})", name, pointer.repr));
                    }
                    Some(LlvmType::Ptr) => {
                        let value = self.temp("terminate_string");
                        self.inst(&format!("{} = load ptr, ptr {}", value, pointer.repr));
                        self.inst(&format!("call void @z_string_drop(ptr {})", value));
                    }
                    Some(LlvmType::Struct(id)) if self.type_owns(LlvmType::Struct(id))? => {
                        self.inst(&format!(
                            "call void @z200_drop_struct_{}(ptr {})",
                            id.0, pointer.repr
                        ));
                    }
                    _ => {}
                }
                self.inst(&format!("call void @free(ptr {})", pointer.repr));
                Ok(Value {
                    repr: "0".to_owned(),
                    ty: LlvmType::I64,
                })
            }
            Builtin::ReadLine => {
                if !args.is_empty() {
                    return Err("llvm backend: READLINE takes no arguments".to_owned());
                }
                let tmp = self.temp("readline");
                self.inst(&format!("{} = call ptr @z_readline()", tmp));
                Ok(self.own_string(tmp))
            }
            other => Err(format!(
                "llvm backend: builtin `{:?}` is not supported yet",
                other
            )),
        }
    }

    fn check_defined_name(&mut self, name: &str) -> Result<(), String> {
        if self.globals.get(&(self.module, name.to_owned())).is_some()
            && self
                .undefined_globals
                .contains(&(self.module, name.to_owned()))
        {
            let code = self.string_constant("UNDEFINED");
            let message = self.string_constant("undefined value");
            self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
        }
        Ok(())
    }

    fn load_name(&mut self, name: &str) -> Result<Value, String> {
        let local = self.find_local(name).or_else(|| {
            self.globals
                .get(&(self.module, name.to_owned()))
                .map(|global| Local {
                    symbol: global.symbol.clone(),
                    ty: global.ty,
                    bound: global.bound,
                })
        });
        if let Some(local) = local {
            self.check_defined_name(name)?;
            if local.ty.is_array() || matches!(local.ty, LlvmType::Text { .. } | LlvmType::PowerSet)
            {
                return Ok(Value {
                    repr: local.symbol,
                    ty: local.ty,
                });
            }
            let value_ty = match local.ty {
                LlvmType::Range { .. } => LlvmType::I64,
                ty => ty,
            };
            let tmp = self.temp("load");
            self.inst(&format!(
                "{} = load {}, ptr {}",
                tmp,
                local.ty.text(),
                local.symbol
            ));
            return Ok(Value {
                repr: tmp,
                ty: value_ty,
            });
        }
        if let Some(symbol) = self.check.imports.get(&(self.module, name.to_owned())) {
            if let ImportedKind::Var(_) = &symbol.kind {
                let global = self
                    .globals
                    .get(&(symbol.module, symbol.name.clone()))
                    .ok_or_else(|| format!("llvm backend: unknown imported variable `{name}`"))?;
                if global.ty.is_array() {
                    return Ok(Value {
                        repr: global.symbol.clone(),
                        ty: global.ty,
                    });
                }
                let value_ty = match global.ty {
                    LlvmType::Range { .. } => LlvmType::I64,
                    ty => ty,
                };
                let tmp = self.temp("load_import");
                self.inst(&format!(
                    "{} = load {}, ptr {}",
                    tmp,
                    global.ty.text(),
                    global.symbol
                ));
                return Ok(Value {
                    repr: tmp,
                    ty: value_ty,
                });
            }
        }
        Err(format!("llvm backend: unknown variable `{name}`"))
    }

    fn local(&self, name: &str) -> Result<Local, String> {
        self.find_local(name)
            .or_else(|| {
                self.globals
                    .get(&(self.module, name.to_owned()))
                    .map(|global| Local {
                        symbol: global.symbol.clone(),
                        ty: global.ty,
                        bound: global.bound,
                    })
            })
            .or_else(|| self.imported_global(name))
            .ok_or_else(|| format!("llvm backend: unknown assignment target `{name}`"))
    }

    fn find_local(&self, name: &str) -> Option<Local> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name).cloned())
    }

    fn resolve_proc(&self, name: &str) -> Result<ProcSig, String> {
        if let Some(sig) = self.procs.get(&(self.module, name.to_owned())) {
            return Ok(sig.clone());
        }
        if let Some(symbol) = self.check.imports.get(&(self.module, name.to_owned())) {
            if matches!(symbol.kind, ImportedKind::Proc) {
                return self
                    .procs
                    .get(&(symbol.module, symbol.name.clone()))
                    .cloned()
                    .ok_or_else(|| format!("llvm backend: unknown imported procedure `{name}`"));
            }
        }
        Err(format!("llvm backend: unknown procedure `{name}`"))
    }

    fn check_bound(&mut self, value: &Value, bound: Option<BoundInfo>) -> Result<(), String> {
        let Some(bound) = bound else {
            return Ok(());
        };
        match bound.kind {
            BoundKind::String => {
                self.inst(&format!(
                    "call void @z_check_bounded_string(ptr {}, i64 {}, i32 {}, i32 {})",
                    value.repr,
                    bound.length,
                    i32::from(bound.wide),
                    i32::from(bound.varying)
                ));
            }
            BoundKind::Text => {
                self.inst(&format!(
                    "call void @z_check_text_string(ptr {}, i64 {}, i32 {})",
                    value.repr,
                    bound.length,
                    i32::from(bound.wide)
                ));
            }
            BoundKind::Bits => {
                let slot = self.bits_slot(value)?;
                self.inst(&format!(
                    "call void @z_check_bounded_bits(ptr byval(%ZBits) align 8 {}, i64 {}, i32 {})",
                    slot,
                    bound.length,
                    i32::from(bound.varying)
                ));
            }
        }
        Ok(())
    }

    fn bits_slot(&mut self, value: &Value) -> Result<String, String> {
        if value.ty != LlvmType::Bits {
            return Err("llvm backend: expected a bit string value".to_owned());
        }
        let slot = self.temp("bits_slot");
        self.inst(&format!("{} = alloca %ZBits", slot));
        self.inst(&format!("store %ZBits {}, ptr {}", value.repr, slot));
        Ok(slot)
    }

    fn convert(&mut self, value: Value, ty: LlvmType) -> Result<Value, String> {
        if let LlvmType::Range { low, high } = ty {
            let value = self.convert(value, LlvmType::I64)?;
            let checked = self.temp("range_check");
            self.inst(&format!(
                "{} = call i64 @z_check_range(i64 {}, i64 {}, i64 {})",
                checked, value.repr, low, high
            ));
            return Ok(Value {
                repr: checked,
                ty: LlvmType::I64,
            });
        }
        if value.ty == ty {
            return Ok(value);
        }
        let tmp = self.temp("convert");
        match (value.ty, ty) {
            (LlvmType::Text { .. }, LlvmType::Ptr) => {
                self.inst(&format!(
                    "{} = call ptr @z_text_view(ptr {})",
                    tmp, value.repr
                ));
            }
            (LlvmType::I1, LlvmType::I64) => {
                self.inst(&format!("{} = zext i1 {} to i64", tmp, value.repr));
            }
            (LlvmType::I32, LlvmType::I64) => {
                self.inst(&format!("{} = sext i32 {} to i64", tmp, value.repr));
            }
            (LlvmType::I64, LlvmType::I1) => {
                self.inst(&format!("{} = icmp ne i64 {}, 0", tmp, value.repr));
            }
            (LlvmType::I64, LlvmType::I32) => {
                self.inst(&format!("{} = trunc i64 {} to i32", tmp, value.repr));
            }
            (LlvmType::I64, LlvmType::Double) => {
                self.inst(&format!("{} = sitofp i64 {} to double", tmp, value.repr));
            }
            _ => {
                return Err(format!(
                    "llvm backend: cannot convert {} to {}",
                    value.ty.text(),
                    ty.text()
                ))
            }
        }
        Ok(Value { repr: tmp, ty })
    }

    fn string_constant(&mut self, value: &str) -> String {
        let name = format!("@str_{}", self.strings.len());
        self.strings.push((name.clone(), value.to_owned()));
        name
    }

    fn type_owns(&self, ty: LlvmType) -> Result<bool, String> {
        match ty {
            LlvmType::Ptr
            | LlvmType::Text { .. }
            | LlvmType::PowerSet
            | LlvmType::Association
            | LlvmType::Access { .. }
            | LlvmType::Moreta(_) => Ok(true),
            LlvmType::Struct(id) => {
                for field in &self.modes.get(id).fields {
                    let field_ty = llvm_type(&field.ty, self.modes)?;
                    if self.type_owns(field_ty)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            LlvmType::Array(element, _) => self.array_element_owns(element),
            _ => Ok(false),
        }
    }

    fn array_element_owns(&self, element: ArrayElement) -> Result<bool, String> {
        match element {
            ArrayElement::Ptr => Ok(true),
            ArrayElement::Struct(id) => self.type_owns(LlvmType::Struct(id)),
            _ => Ok(false),
        }
    }

    fn struct_value_pointer(&mut self, value: Value, ty: LlvmType) -> Result<String, String> {
        let slot = self.temp("struct_value");
        self.inst(&format!("{} = alloca {}", slot, ty.text()));
        self.inst(&format!("store {} {}, ptr {}", ty.text(), value.repr, slot));
        Ok(slot)
    }

    fn copy_struct(&mut self, target: &str, source: &str, ty: LlvmType) -> Result<(), String> {
        let LlvmType::Struct(id) = ty else {
            return Err("llvm backend: structure copy requires a structure".to_owned());
        };
        let fields = self
            .modes
            .get(id)
            .fields
            .iter()
            .map(|field| field.name.clone())
            .collect::<Vec<_>>();
        for name in fields {
            let (target_ptr, field_ty) = self.field_pointer_from(target.to_owned(), ty, &name)?;
            let (source_ptr, _) = self.field_pointer_from(source.to_owned(), ty, &name)?;
            self.copy_value_at(&target_ptr, &source_ptr, field_ty)?;
        }
        Ok(())
    }

    fn copy_value_at(&mut self, target: &str, source: &str, ty: LlvmType) -> Result<(), String> {
        match ty {
            LlvmType::Ptr => {
                let value = self.temp("copy_string");
                self.inst(&format!("{} = load ptr, ptr {}", value, source));
                self.string_assign(target, &value);
            }
            LlvmType::Struct(_) => self.copy_struct(target, source, ty)?,
            LlvmType::Array(element, len) if self.array_element_owns(element)? => {
                for index in 0..len {
                    let target_ptr = self.temp("copy_array_dst");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        target_ptr,
                        len,
                        element.text(),
                        target,
                        index
                    ));
                    let source_ptr = self.temp("copy_array_src");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        source_ptr,
                        len,
                        element.text(),
                        source,
                        index
                    ));
                    self.copy_element_at(&target_ptr, &source_ptr, element)?;
                }
            }
            _ => {
                let value = self.temp("copy_scalar");
                self.inst(&format!("{} = load {}, ptr {}", value, ty.text(), source));
                self.inst(&format!("store {} {}, ptr {}", ty.text(), value, target));
            }
        }
        Ok(())
    }

    fn copy_element_at(
        &mut self,
        target: &str,
        source: &str,
        element: ArrayElement,
    ) -> Result<(), String> {
        match element {
            ArrayElement::Ptr => {
                let value = self.temp("copy_string");
                self.inst(&format!("{} = load ptr, ptr {}", value, source));
                self.string_assign(target, &value);
            }
            ArrayElement::Struct(id) => self.copy_struct(target, source, LlvmType::Struct(id))?,
            ArrayElement::PowerSet => {
                self.inst(&format!(
                    "call void @z_ps_assign_slot(ptr {}, ptr {})",
                    target, source
                ));
            }
            _ => {
                let ty = element.llvm_type();
                let value = self.temp("copy_scalar");
                self.inst(&format!("{} = load {}, ptr {}", value, ty.text(), source));
                self.inst(&format!("store {} {}, ptr {}", ty.text(), value, target));
            }
        }
        Ok(())
    }

    fn store_owned_value(
        &mut self,
        target: &str,
        ty: LlvmType,
        value: &ir::Expr,
    ) -> Result<(), String> {
        let value = self.expr(value)?;
        let value = self.convert(value, ty)?;
        match ty {
            LlvmType::Ptr => self.string_assign(target, &value.repr),
            LlvmType::Struct(_) => {
                let source = self.struct_value_pointer(value, ty)?;
                self.copy_struct(target, &source, ty)?;
            }
            LlvmType::PowerSet => self.ps_assign(target, &value)?,
            _ => {
                self.inst(&format!(
                    "store {} {}, ptr {}",
                    ty.text(),
                    value.repr,
                    target
                ));
            }
        }
        Ok(())
    }

    fn cleanup_mark(&mut self) -> String {
        let mark = self.temp("cleanup_mark");
        self.inst(&format!("{} = call ptr @z_cleanup_mark()", mark));
        mark
    }

    fn cleanup_run(&mut self, mark: &str) {
        self.inst(&format!("call void @z_cleanup_run(ptr {mark})"));
    }

    fn string_slot_push(&mut self, slot: &str) {
        self.inst(&format!(
            "call void @z_cleanup_push(ptr @z_string_drop_slot, ptr {slot})"
        ));
    }

    fn text_io_read(
        &mut self,
        target: &str,
        index: &Option<Node>,
        ops: &[crate::builtins::FormatOp],
        io: &[ir::TextIoArg],
    ) -> Result<Value, String> {
        let location = self.location(target)?;
        let (text_ptr, length, low, high, string_target) = match location.ty {
            LlvmType::Text {
                length, low, high, ..
            } => (location.symbol.clone(), length, low, high, None),
            LlvmType::Ptr => {
                let text = self.temp("text_string");
                self.inst(&format!("{} = alloca %ZText", text));
                self.inst(&format!("store %ZText zeroinitializer, ptr {}", text));
                let current = self.temp("text_string_value");
                self.inst(&format!("{} = load ptr, ptr {}", current, location.symbol));
                let value = self.temp("text_string_init");
                self.inst(&format!(
                    "{} = call %ZText @z_text_from_string(ptr {})",
                    value, current
                ));
                self.inst(&format!("store %ZText {}, ptr {}", value, text));
                (text, usize::MAX, 0, 0, Some(location.symbol.clone()))
            }
            _ => {
                return Err(
                    "llvm backend: text transfer target must be a TEXT or CHARS location"
                        .to_owned(),
                )
            }
        };
        let has_index = if index.is_some() { 1 } else { 0 };
        let index_value = if let Some(index) = index {
            let value = self.expr(index)?;
            self.convert(value, LlvmType::I64)?.repr
        } else {
            "0".to_owned()
        };
        let guard = self.temp("text_read_guard");
        self.inst(&format!(
            "{} = call i32 @z_text_begin_read(ptr {}, i32 {}, i64 {}, i64 {}, i64 {}, i64 {})",
            guard, text_ptr, has_index, index_value, low, high, length
        ));
        let eof = self.temp("text_read_eof");
        self.inst(&format!("{} = icmp eq i32 {}, 0", eof, guard));
        let body = self.new_label("text_read_body");
        let end = self.new_label("text_read_end");
        self.inst(&format!("br i1 {}, label %{}, label %{}", eof, end, body));
        self.terminated = true;
        self.start_block(&body);

        let mut io_index = 0usize;
        for operation in ops {
            use crate::builtins::{ClauseWidth, ConversionCode, FormatOp};
            match operation {
                FormatOp::Text(text) => {
                    let text = self.string_constant(text);
                    self.inst(&format!(
                        "call void @z_text_read_literal(ptr {}, ptr {}, i64 {})",
                        text_ptr, text, length
                    ));
                }
                FormatOp::Convert(conversion) => {
                    let width = match conversion.width {
                        ClauseWidth::Fixed(width) => width.to_string(),
                        ClauseWidth::Variable => {
                            let node = match io.get(io_index) {
                                Some(ir::TextIoArg::Value(node)) => node.clone(),
                                _ => {
                                    return Err(
                                        "llvm backend: text transfer is missing a variable width argument"
                                            .to_owned(),
                                    )
                                }
                            };
                            io_index += 1;
                            let value = self.expr(&node)?;
                            self.convert(value, LlvmType::I64)?.repr
                        }
                    };
                    let name = match io.get(io_index) {
                        Some(ir::TextIoArg::Location(name)) => name.clone(),
                        _ => {
                            return Err(
                                "llvm backend: text transfer is missing an io location".to_owned()
                            )
                        }
                    };
                    io_index += 1;
                    let local = self.location(&name)?;
                    let left = if conversion.left { 1 } else { 0 };
                    let pad = conversion.pad as u32;
                    let base = match conversion.code {
                        ConversionCode::Binary => 2,
                        ConversionCode::Octal => 8,
                        ConversionCode::Hex => 16,
                        ConversionCode::Default | ConversionCode::Scientific => 10,
                    };
                    let read = self.temp("text_read");
                    match local.ty {
                        LlvmType::I64 | LlvmType::Range { .. } => {
                            self.inst(&format!(
                                "{} = call i64 @z_text_read_int_format(ptr {}, i64 {}, i32 {}, i64 {}, i32 {}, i32 {})",
                                read, text_ptr, length, base, width, left, pad
                            ));
                            let value = self.convert(
                                Value {
                                    repr: read,
                                    ty: LlvmType::I64,
                                },
                                local.ty,
                            )?;
                            self.inst(&format!(
                                "store {} {}, ptr {}",
                                local.ty.text(),
                                value.repr,
                                local.symbol
                            ));
                        }
                        LlvmType::I1 => {
                            let raw = self.temp("text_read_bool");
                            self.inst(&format!(
                                "{} = call i32 @z_text_read_bool_format(ptr {}, i64 {}, i64 {}, i32 {}, i32 {})",
                                raw, text_ptr, length, width, left, pad
                            ));
                            self.inst(&format!("{} = trunc i32 {} to i1", read, raw));
                            self.inst(&format!("store i1 {}, ptr {}", read, local.symbol));
                        }
                        LlvmType::I32 => {
                            self.inst(&format!(
                                "{} = call i64 @z_text_read_char_format(ptr {}, i64 {}, i64 {}, i32 {}, i32 {})",
                                read, text_ptr, length, width, left, pad
                            ));
                            let value = self.convert(
                                Value {
                                    repr: read,
                                    ty: LlvmType::I64,
                                },
                                LlvmType::I32,
                            )?;
                            self.inst(&format!("store i32 {}, ptr {}", value.repr, local.symbol));
                        }
                        LlvmType::Ptr => {
                            self.inst(&format!(
                                "{} = call ptr @z_text_read_string_format(ptr {}, i64 {}, i64 {})",
                                read, text_ptr, length, width
                            ));
                            self.string_assign(&local.symbol, &read);
                        }
                        LlvmType::Double => {
                            self.inst(&format!(
                                "{} = call double @z_text_read_float_format(ptr {}, i64 {}, i64 {}, i32 {}, i32 {})",
                                read, text_ptr, length, width, left, pad
                            ));
                            self.inst(&format!("store double {}, ptr {}", read, local.symbol));
                        }
                        other => {
                            return Err(format!(
                                "llvm backend: cannot read a text conversion into {}",
                                other.text()
                            ))
                        }
                    }
                }
                FormatOp::Edit(editing) => {
                    let width = match editing.width {
                        ClauseWidth::Fixed(width) => width.to_string(),
                        ClauseWidth::Variable => {
                            let node = match io.get(io_index) {
                                Some(ir::TextIoArg::Value(node)) => node.clone(),
                                _ => {
                                    return Err(
                                        "llvm backend: text transfer is missing a variable width argument"
                                            .to_owned(),
                                    )
                                }
                            };
                            io_index += 1;
                            let value = self.expr(&node)?;
                            self.convert(value, LlvmType::I64)?.repr
                        }
                    };
                    let code = match editing.code {
                        crate::builtins::EditingCode::Space => 0,
                        crate::builtins::EditingCode::SkipRight => 1,
                        crate::builtins::EditingCode::SkipLeft => 2,
                        crate::builtins::EditingCode::Tab => 3,
                    };
                    self.inst(&format!(
                        "call void @z_text_edit_read(ptr {}, i32 {}, i64 {}, i64 {})",
                        text_ptr, code, width, length
                    ));
                }
                FormatOp::Io(control) => {
                    let code = match control {
                        crate::builtins::IoControl::NextRecord => 0,
                        crate::builtins::IoControl::NextPage => 1,
                        crate::builtins::IoControl::CurrentLine => 2,
                        crate::builtins::IoControl::Prompt => 3,
                        crate::builtins::IoControl::Emit => 4,
                        crate::builtins::IoControl::EndPage => 5,
                    };
                    self.inst(&format!(
                        "call void @z_text_io_read(ptr {}, i32 {}, i64 {})",
                        text_ptr, code, length
                    ));
                }
            }
        }
        self.br(&end);
        self.start_block(&end);
        self.inst(&format!("call void @z_text_reset_index(ptr {})", text_ptr));
        if string_target.is_some() {
            self.inst(&format!("call void @z_text_drop(ptr {})", text_ptr));
        }
        Ok(Value {
            repr: "0".to_owned(),
            ty: LlvmType::I64,
        })
    }

    fn int_kind_bounds(&self, kind: crate::types::IntKind) -> Option<(i64, i64)> {
        let (low, high) = crate::types::int_bounds(kind, self.profile)?;
        if low < i64::MIN as i128 || high > i64::MAX as i128 {
            return None;
        }
        Some((low as i64, high as i64))
    }

    fn check_int_kind(
        &mut self,
        value: Value,
        kind: crate::types::IntKind,
    ) -> Result<Value, String> {
        if value.ty != LlvmType::I64 {
            return Ok(value);
        }
        let Some((low, high)) = self.int_kind_bounds(kind) else {
            return Ok(value);
        };
        let checked = self.temp("int_check");
        self.inst(&format!(
            "{} = call i64 @z_check_int(i64 {}, i64 {}, i64 {})",
            checked, value.repr, low, high
        ));
        Ok(Value {
            repr: checked,
            ty: LlvmType::I64,
        })
    }

    fn check_int_symbol(&mut self, symbol: &str, value: Value) -> Result<Value, String> {
        if let Some(kind) = self.int_kinds.get(symbol).copied() {
            return self.check_int_kind(value, kind);
        }
        if let Some((low, high)) = self.range_bounds.get(symbol).copied() {
            if value.ty == LlvmType::I64 {
                let checked = self.temp("range_check");
                self.inst(&format!(
                    "{} = call i64 @z_check_range(i64 {}, i64 {}, i64 {})",
                    checked, value.repr, low, high
                ));
                return Ok(Value {
                    repr: checked,
                    ty: LlvmType::I64,
                });
            }
        }
        Ok(value)
    }

    fn check_int_type(&mut self, ty: &Type, value: Value) -> Result<Value, String> {
        if let Type::Int(kind) = ty {
            return self.check_int_kind(value, *kind);
        }
        if matches!(ty, Type::IntLiteral | Type::Range { .. }) {
            return self.check_int_kind(value, crate::types::IntKind::Long);
        }
        Ok(value)
    }

    fn ref_target_type(ty: &Type) -> Option<LlvmType> {
        use crate::types::RefTarget;
        match ty {
            Type::Ref(RefTarget::Text {
                length,
                wide: false,
            }) => Some(LlvmType::Text {
                length: *length,
                indexed: false,
                low: 0,
                high: 0,
            }),
            Type::Ref(RefTarget::Access(access)) => Some(LlvmType::Access {
                indexed: access.indexed,
                low: access.index.map(|index| index.low).unwrap_or(0),
                high: access.index.map(|index| index.high).unwrap_or(0),
            }),
            Type::Ref(RefTarget::Association) => Some(LlvmType::Association),
            Type::Ref(RefTarget::Moreta(id)) => Some(LlvmType::Moreta(*id)),
            _ => None,
        }
    }

    fn association_target(
        &mut self,
        first: &str,
        first_ref: &Option<Node>,
    ) -> Result<(String, LlvmType), String> {
        if let Some(base) = first_ref {
            let value = self.expr(base)?;
            let ty = base
                .ty()
                .as_ref()
                .and_then(Self::ref_target_type)
                .ok_or_else(|| {
                    "llvm backend: unsupported association reference target".to_owned()
                })?;
            return Ok((value.repr, ty));
        }
        let location = self.location(first)?;
        Ok((location.symbol, location.ty))
    }

    fn assoc_assign(&mut self, target: &str, value: &Value) -> Result<(), String> {
        if value.ty != LlvmType::Association {
            return Err("llvm backend: association assignment mode mismatch".to_owned());
        }
        self.inst(&format!(
            "call void @z_association_assign_slot(ptr {}, ptr {})",
            target, value.repr
        ));
        Ok(())
    }

    fn access_assign(&mut self, target: &str, value: &Value) -> Result<(), String> {
        if !matches!(value.ty, LlvmType::Access { .. }) {
            return Err("llvm backend: access assignment mode mismatch".to_owned());
        }
        self.inst(&format!(
            "call void @z_access_assign_slot(ptr {}, ptr {})",
            target, value.repr
        ));
        Ok(())
    }

    fn ps_assign(&mut self, target: &str, value: &Value) -> Result<(), String> {
        if value.ty != LlvmType::PowerSet {
            return Err(format!(
                "llvm backend: cannot assign {} to a powerset",
                value.ty.text()
            ));
        }
        self.inst(&format!(
            "call void @z_ps_assign_slot(ptr {}, ptr {})",
            target, value.repr
        ));
        Ok(())
    }

    fn text_assign(&mut self, target: &str, length: usize, value: &Value) -> Result<(), String> {
        match value.ty {
            LlvmType::Text { .. } => {
                self.inst(&format!(
                    "call void @z_text_assign_slot(ptr {}, ptr {})",
                    target, value.repr
                ));
            }
            LlvmType::Ptr => {
                self.inst(&format!(
                    "call void @z_text_assign(ptr {}, ptr {}, i64 {})",
                    target, value.repr, length
                ));
            }
            other => {
                return Err(format!(
                    "llvm backend: cannot assign {} to a TEXT location",
                    other.text()
                ))
            }
        }
        Ok(())
    }

    fn string_assign(&mut self, target: &str, value: &str) {
        self.inst(&format!(
            "call void @z_string_assign(ptr {target}, ptr {value})"
        ));
    }

    fn own_string(&mut self, value: String) -> Value {
        let slot = self.temp("owned_string");
        self.inst(&format!("{} = alloca ptr", slot));
        self.inst(&format!("store ptr {}, ptr {}", value, slot));
        self.string_slot_push(&slot);
        Value {
            repr: value,
            ty: LlvmType::Ptr,
        }
    }

    fn temp(&mut self, prefix: &str) -> String {
        let id = self.temp;
        self.temp += 1;
        format!("%{}_{}", ident(prefix), id)
    }

    fn new_label(&mut self, prefix: &str) -> String {
        let id = self.label;
        self.label += 1;
        format!("{}_{}", ident(prefix), id)
    }

    fn line(&mut self, text: &str) {
        self.body.push_str(text);
        self.body.push('\n');
    }

    fn inst(&mut self, text: &str) {
        self.body.push_str("  ");
        self.body.push_str(text);
        self.body.push('\n');
    }

    fn br(&mut self, label: &str) {
        self.inst(&format!("br label %{label}"));
        self.terminated = true;
    }

    fn start_block(&mut self, label: &str) {
        self.line(&format!("{label}:"));
        self.terminated = false;
    }
}

fn llvm_float(value: f64) -> String {
    if value.is_nan() {
        return "0x7FF8000000000000".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "0xFFF0000000000000".to_owned()
        } else {
            "0x7FF0000000000000".to_owned()
        };
    }
    let mut text = format!("{value:e}");
    if let Some(index) = text.find('e') {
        if !text[..index].contains('.') {
            text.insert_str(index, ".0");
        }
    } else if !text.contains('.') {
        text.push_str(".0");
    }
    text
}

fn zero(ty: LlvmType) -> String {
    match ty {
        LlvmType::I1 => "false".to_owned(),
        LlvmType::I32 | LlvmType::I64 => "0".to_owned(),
        LlvmType::Double => "0.0".to_owned(),
        LlvmType::Ptr => "@str_empty".to_owned(),
        LlvmType::Ref => "null".to_owned(),
        LlvmType::Range { .. } => "0".to_owned(),
        LlvmType::Slice(_) => "zeroinitializer".to_owned(),
        LlvmType::Struct(_)
        | LlvmType::Text { .. }
        | LlvmType::PowerSet
        | LlvmType::Association
        | LlvmType::Access { .. }
        | LlvmType::Moreta(_)
        | LlvmType::Bits
        | LlvmType::Event => "zeroinitializer".to_owned(),
        LlvmType::Array(_, _) => "zeroinitializer".to_owned(),
        LlvmType::Buffer => "zeroinitializer".to_owned(),
    }
}

fn expression_name(expr: &ir::Expr) -> &'static str {
    match expr {
        ir::Expr::Integer { .. } => "integer",
        ir::Expr::Float { .. } => "float",
        ir::Expr::FloatConversion { .. } => "FLOAT conversion",
        ir::Expr::Bool { .. } => "BOOL",
        ir::Expr::Char { .. } => "CHAR",
        ir::Expr::String { .. } => "CHARS",
        ir::Expr::Bits { .. } => "bits",
        ir::Expr::Null { .. } => "NULL",
        ir::Expr::This { .. } => "THIS",
        ir::Expr::Start { .. } => "START",
        ir::Expr::SelfValue { .. } => "SELF",
        ir::Expr::SelfField { .. } => "self field",
        ir::Expr::AddressOf { .. } => "address-of",
        ir::Expr::Deref { .. } => "dereference",
        ir::Expr::DerefIndex { .. } => "indexed dereference",
        ir::Expr::Allocate { .. } => "ALLOCATE",
        ir::Expr::Name { .. } => "name",
        ir::Expr::SetValue { .. } => "set value",
        ir::Expr::Conversion { .. } => "conversion",
        ir::Expr::Call { .. } => "call",
        ir::Expr::BaseCall { .. } => "base-mode call",
        ir::Expr::Unary { .. } => "unary",
        ir::Expr::Binary { .. } => "binary",
        ir::Expr::Field { .. } => "field",
        ir::Expr::Index { .. } => "index",
        ir::Expr::Builtin { .. } => "builtin",
        ir::Expr::TextIo { .. } => "text I/O",
        ir::Expr::TextIndex { .. } => "text index",
        ir::Expr::TextSub { .. } => "text sub-location",
        ir::Expr::StructLiteral { .. } => "structure literal",
        ir::Expr::ArrayLiteral { .. } => "array literal",
        ir::Expr::MultiArrayLiteral { .. } => "multidimensional array literal",
        ir::Expr::ArraySlice { .. } => "array slice",
        ir::Expr::ArraySliceDynamic { .. } => "dynamic array slice",
        ir::Expr::MultiArraySlice { .. } => "multidimensional array slice",
        ir::Expr::LabelledArrayLiteral { .. } => "labelled array literal",
        ir::Expr::PowerSetLiteral { .. } => "powerset literal",
        ir::Expr::MethodCall { .. } => "method call",
        ir::Expr::Association { .. } => "association operation",
    }
}
