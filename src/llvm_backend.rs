//! Initial LLVM backend: emits textual LLVM IR for the scalar/core typed-IR subset.
//!
//! This deliberately starts as a vertical slice. Unsupported IR constructs return a
//! clear diagnostic instead of silently lowering incorrectly.

use crate::ast::{BinaryOp, Declaration, ModeRef, Module, Passing, ProcDef, Program, UnaryOp};
use crate::ir::{self, DoControlIr, Lowered, Node, Stmt};
use crate::modes::ModeTable;
use crate::sema::{CheckResult, ImportedKind};
use crate::source::SourceMap;
use crate::types::{ModeId, Type};
use std::collections::{HashMap, HashSet};

mod declarations;
mod expr;
mod moreta;
mod stmt;
mod types;

use declarations::*;
use types::*;

#[derive(Debug, Clone)]
enum GotoExitOp {
    Cleanup(String),
    HandlerLeave(String),
    DeadlinePop(String),
}

#[derive(Debug, Clone)]
struct GotoScope {
    key: String,
    ops: Vec<GotoExitOp>,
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
    undefined_global_fields: &'a HashSet<(String, Vec<String>)>,
    source_map: &'a SourceMap,
    source_files: HashMap<crate::lexer::SourceId, String>,
    global_defined_flags: &'a HashMap<(usize, String), String>,
    global_field_defined_flags: &'a HashMap<(usize, String, Vec<String>), String>,
    defined_flags: HashMap<String, String>,
    field_defined_flags: HashMap<(String, Vec<String>), String>,
    moreta_sigs: &'a HashMap<crate::lexer::Span, ProcSig>,
    self_symbol: Option<String>,
    self_mode: Option<crate::types::MoretaId>,
    method_lock: Option<MethodLock>,
    moreta_inits: &'a HashMap<(crate::types::MoretaId, String), crate::ast::Expr>,
    moreta_invariants: &'a HashMap<crate::types::MoretaId, crate::ast::Expr>,
    body: String,
    entry_allocas: String,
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
    checked_ints: HashSet<(String, i64, i64)>,
    procedure_post: Option<Node>,
    goto_labels: HashMap<String, Vec<String>>,
    goto_scopes: Vec<GotoScope>,
    result_kind: Option<crate::types::IntKind>,
}

const RUNTIME_ABI_VERSION: i32 = 1;

const RUNTIME_DECLARATIONS: &str = r#"declare i32 @puts(ptr)
declare i32 @printf(ptr, ...)
declare void @abort()
declare ptr @calloc(i64, i64)
declare void @z_runtime_init()
declare void @z_runtime_shutdown()
declare void @z_runtime_terminate()
declare i32 @z_runtime_terminated_flag()
declare i32 @z_runtime_abi_version()
declare ptr @z_process_start(ptr, ptr, i64)
declare ptr @z_task_for(ptr)
declare void @z_task_enqueue(ptr, ptr, ptr, i64)
declare void @z_task_enqueue_priority(ptr, ptr, ptr, i64, i64)
declare void @z_task_stop(ptr)
declare void @z_process_stop()
declare void @z_process_yield()
declare void @z_event_init(ptr, i64)
declare void @z_event_wait(ptr, i64)
declare void @z_event_continue(ptr)
declare i32 @z_delay_case(ptr, i64, i64)
declare void @z_signal_send(ptr, ptr, i64, ptr, i64)
declare i32 @z_receive(ptr, i64, ptr, i64, i32)
declare void @z_buffer_init(ptr, i64)
declare void @z_buffer_send(ptr, ptr, i64, i64)
declare i32 @z_receive_mixed(ptr, i64, ptr, i64, i32)
declare ptr @z_last_sender()
declare ptr @z_process_current()
declare ptr @z_this_process()
declare ptr @z_region_lock(ptr)
declare void @z_lock_enter(ptr)
declare void @z_lock_leave(ptr)
declare void @z_deadline_push(i64)
declare void @z_deadline_pop()
declare i64 @z_timeout_push(i64)
declare i64 @z_timeout_push_pending(i64)
declare void @z_timeout_pop(i64)
declare i64 @z_timeout_expire()
declare i64 @z_last_timeout_id()
declare void @z_sleep_ms(i64)
declare i64 @z_runtime_now()
declare i64 @z_abs_time(i64, i64, i64, i64, i64, i64)
declare void @z_runtime_pump()
declare void @z_run_main_body(ptr)
declare void @z_runtime_pump_one()
declare void @free(ptr)
declare i64 @z_add(i64, i64)
declare i64 @z_sub(i64, i64)
declare i64 @z_mul(i64, i64)
declare i64 @z_div(i64, i64)
declare i64 @z_mod(i64, i64)
declare i64 @z_neg(i64)
declare double @z_fdiv(double, double)
declare void @z_check_bounded_string(ptr, i64, i32, i32)
declare void @z_check_text_string(ptr, i64, i32)
declare void @z_check_bounded_bits(ptr, i64, i32)
declare ptr @z_bits_literal(i64, ptr)
declare ptr @z_bits_not(ptr)
declare ptr @z_bits_and(ptr, ptr)
declare ptr @z_bits_or(ptr, ptr)
declare ptr @z_bits_xor(ptr, ptr)
declare ptr @z_bits_concat(ptr, ptr)
declare i32 @z_bits_equal(ptr, ptr)
declare i32 @z_bits_compare(ptr, ptr)
declare i64 @z_pow(i64, i64)
declare void @z_fail(ptr, ptr)
declare void @z_set_location(ptr, i64, i64)
declare i64 @z_check_index(i64, i64, i64)
declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)
declare ptr @z_concat(ptr, ptr)
declare ptr @z_readline()
declare i32 @strcmp(ptr, ptr)
declare ptr @getenv(ptr)
declare ptr @z_cleanup_mark()
declare void @z_cleanup_push(ptr, ptr)
declare void @z_cleanup_run(ptr)
declare void @z_string_assign(ptr, ptr)
declare void @z_string_drop(ptr)
declare void @z_string_drop_slot(ptr)
declare i64 @z_rc_live_count()
declare ptr @z_check_ref(ptr)
declare i64 @z_check_range(i64, i64, i64)
declare i64 @z_check_int(i64, i64, i64)
declare void @z_associate(ptr, ptr)
declare void @z_dissociate(ptr)
declare void @z_create_association(ptr)
declare void @z_delete_association(ptr)
declare i32 @z_association_is_associated(ptr)
declare i32 @z_association_attribute(ptr, i32)
declare void @z_modify_association_usage(ptr, i64)
declare void @z_modify_association_chars(ptr, ptr)
declare ptr @z_get_association(ptr)
declare i64 @z_access_usage(ptr)
declare i32 @z_access_out_of_file(ptr)
declare void @z_connect_access_ex(ptr, ptr, i32, i32, i32, i32, i64, i64, i64, i32)
declare void @z_disconnect_access(ptr)
declare ptr @z_read_record(ptr, i32, i64, i64, i64)
declare void @z_write_record(ptr, i32, i64, ptr, i64, i64)
declare i32 @z_read_record_hex(ptr, i32, i64, i64, i64, ptr, i64)
declare void @z_write_record_hex(ptr, i32, i64, ptr, i64, i64, i64)
declare void @z_record_buffer_init(ptr)
declare void @z_record_buffer_free(ptr)
declare void @z_record_buffer_u8(ptr, i32)
declare void @z_record_buffer_i32(ptr, i32)
declare void @z_record_buffer_i64(ptr, i64)
declare void @z_record_buffer_f64(ptr, double)
declare void @z_record_buffer_string(ptr, ptr)
declare void @z_record_buffer_powerset(ptr, ptr)
declare void @z_record_buffer_ptr(ptr, ptr)
declare void @z_record_reader_init(ptr, ptr, i64)
declare i32 @z_record_reader_u8(ptr)
declare i32 @z_record_reader_i32(ptr)
declare i64 @z_record_reader_i64(ptr)
declare double @z_record_reader_f64(ptr)
declare void @z_record_reader_string(ptr, ptr)
declare void @z_record_reader_powerset(ptr, ptr)
declare ptr @z_record_reader_ptr(ptr)
declare ptr @z_read_record_bytes(ptr, i32, i64, i64, i64, ptr)
declare void @z_write_record_buffer(ptr, i32, i64, ptr, i64, i64)
declare void @z_record_bytes_release(ptr)
declare void @z_connect_text_ex(ptr, ptr, i32, i32, i32, i32, i64, i64, i64, i32)
declare void @z_disconnect_text(ptr)
declare i64 @z_text_usage(ptr)
declare i32 @z_text_out_of_file(ptr)
declare ptr @z_text_get_access(ptr)
declare void @z_text_set_access(ptr, ptr)
declare ptr @z_text_get_record(ptr)
declare void @z_text_set_record(ptr, ptr)
declare void @z_association_assign_slot(ptr, ptr)
declare void @z_association_drop(ptr)
declare void @z_association_drop_slot(ptr)
declare void @z_access_assign_slot(ptr, ptr)
declare void @z_access_drop(ptr)
declare void @z_access_drop_slot(ptr)
declare %ZPowerSet @z_ps_literal(i64, ptr)
declare void @z_ps_assign_slot(ptr, ptr)
declare void @z_ps_drop(ptr)
declare void @z_ps_drop_slot(ptr)
declare i32 @z_ps_equal_slot(ptr, ptr)
declare i32 @z_ps_contains_slot(ptr, i64)
declare i32 @z_ps_le_slot(ptr, ptr)
declare i32 @z_ps_lt_slot(ptr, ptr)
declare i32 @z_ps_ge_slot(ptr, ptr)
declare i32 @z_ps_gt_slot(ptr, ptr)
declare %ZPowerSet @z_ps_union_slot(ptr, ptr)
declare %ZPowerSet @z_ps_intersection_slot(ptr, ptr)
declare %ZPowerSet @z_ps_difference_slot(ptr, ptr)
declare i32 @z_text_equal_text(ptr, ptr)
declare i32 @z_text_equal_string(ptr, ptr)
declare i64 @z_text_index_slot(ptr)
declare void @z_text_set_index(ptr, i64, i64)
declare void @z_text_edit_write(ptr, i32, i64, i64)
declare void @z_text_edit_read(ptr, i32, i64, i64)
declare void @z_text_io_write(ptr, i32, i64)
declare void @z_text_io_read(ptr, i32, i64)
declare i32 @z_text_begin_read(ptr, i32, i64, i64, i64, i64)
declare void @z_text_reset_index(ptr)
declare void @z_text_read_literal(ptr, ptr, i64)
declare i64 @z_text_read_int_format(ptr, i64, i32, i64, i32, i32)
declare i32 @z_text_read_bool_format(ptr, i64, i64, i32, i32)
declare i64 @z_text_read_char_format(ptr, i64, i64, i32, i32)
declare ptr @z_text_read_string_format(ptr, i64, i64)
declare double @z_text_read_float_format(ptr, i64, i64, i32, i32)
declare %ZText @z_text_from_string(ptr)
declare void @z_text_begin_write(ptr, i32, i64, i64, i64, i64)
declare void @z_text_end_write(ptr)
declare void @z_text_write(ptr, ptr, i64)
declare void @z_text_write_int_format(ptr, i64, i64, i32, i64, i32, i32, i32)
declare void @z_text_write_bool_format(ptr, i32, i64, i64, i32, i32, i32)
declare void @z_text_write_char_format(ptr, i32, i64, i64, i32, i32, i32)
declare void @z_text_write_string_format(ptr, ptr, i64, i64, i32, i32, i32)
declare void @z_text_write_float_format(ptr, double, i64, i32, i64, i32, i32, i32, i32, i32)
declare void @z_text_drop(ptr)
declare void @z_text_drop_slot(ptr)
declare ptr @z_text_view(ptr)
declare void @z_text_assign(ptr, ptr, i64)
declare void @z_text_assign_slot(ptr, ptr)
declare void @z_slice_make(ptr sret(%slice) align 8, ptr, i64, i64, i64, i64, i32, i64)
declare i32 @_setjmp(ptr) returns_twice
declare void @z_wait_deadline()
declare void @z_expired()
declare i64 @z_inttime_component(i64, i64)
declare i64 @strlen(ptr)
declare double @sin(double)
declare double @cos(double)
declare double @tan(double)
declare double @asin(double)
declare double @acos(double)
declare double @atan(double)
declare double @exp(double)
declare double @log(double)
declare double @log10(double)
declare double @sqrt(double)
declare double @llvm.fabs.f64(double)
declare void @z_throw(ptr) noreturn
declare ptr @z_exception_current()
declare i64 @z_handler_size()
declare void @z_handler_init(ptr, ptr)
declare void @z_handler_leave(ptr)
declare ptr @z_handler_env(ptr)
declare ptr @z_handler_current()
declare void @z_handler_set(ptr)

"#;

pub fn generate(
    program: &Program,
    check: &CheckResult,
    _package: &str,
    source_map: &SourceMap,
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
    out.push_str("%ZAccess = type { ptr, i32, i32, i32, i64, i32, i32, ptr }\n");
    out.push_str("%ZText = type { ptr, ptr, i64, i64, %ZAccess, ptr }\n");
    out.push_str("%ZPowerSet = type { ptr, i64 }\n");
    out.push_str(
        "%ZAssociation = type { ptr, i32, i32, i32, i32, i32, i32, i32, i64, i64, i64 }\n",
    );
    out.push_str("%ZEvent = type { ptr, i64, i64 }\n");
    out.push_str("%ZSignal = type { ptr, ptr }\n");
    out.push_str("%ZBuffer = type { ptr, ptr, i64, i64, ptr, ptr }\n");
    out.push_str("%ZRecordBuffer = type { ptr, i64, i64 }\n");
    out.push_str("%ZRecordReader = type { ptr, i64, i64 }\n");
    out.push_str("%ZReceiveEntry = type { i32, ptr }\n");
    out.push_str("%ZPSRange = type { i64, i64 }\n\n");
    out.push_str(RUNTIME_DECLARATIONS);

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
                            Global::new(global_name(*index, &var.name), ty, bound_info(&resolved)),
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
    emit_moreta_types(&mut out, modes)?;
    emit_struct_types(&mut out, modes, &struct_list)?;
    if llvm_debug_enabled() {
        emit_debug_struct_markers(&mut out, modes, &struct_list, source_map, profile);
    }
    emit_struct_drop_functions(&mut out, modes, &struct_list)?;
    if llvm_debug_enabled() {
        emit_debug_moreta_markers(&mut out, modes, profile);
    }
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

    let mut global_defined_flags = HashMap::new();
    let mut global_field_defined_flags = HashMap::new();
    for (index, module) in &modules {
        for declaration in &module.declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                if var.init.is_some() {
                    continue;
                }
                let resolved = check
                    .types
                    .get(&var.span)
                    .copied()
                    .map(Ok)
                    .unwrap_or_else(|| resolve_mode(&var.mode, module_modes, *index))?;
                let Type::Struct(id) = resolved else {
                    continue;
                };
                let global = globals
                    .get(&(*index, var.name.clone()))
                    .expect("global collected");
                global_defined_flags.insert(
                    (*index, var.name.clone()),
                    format!("{}_defined", global.symbol),
                );
                let mut paths = Vec::new();
                collect_struct_leaf_paths(id, modes, Vec::new(), &mut paths);
                for path in paths {
                    let suffix = path
                        .iter()
                        .map(|part| ident(part))
                        .collect::<Vec<_>>()
                        .join("_");
                    global_field_defined_flags.insert(
                        (*index, var.name.clone(), path),
                        format!("{}_defined_{}", global.symbol, suffix),
                    );
                }
            }
        }
    }

    let mut strings = Vec::new();
    for (index, module) in &modules {
        for declaration in &module.declarations {
            if let Declaration::Var(vars) = declaration {
                for var in vars {
                    let global = globals
                        .get(&(*index, var.name.clone()))
                        .expect("global collected");
                    if is_owned_string(global.ty) {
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
                    if llvm_debug_enabled() {
                        let resolved = check
                            .types
                            .get(&var.span)
                            .copied()
                            .map(Ok)
                            .unwrap_or_else(|| resolve_mode(&var.mode, module_modes, *index));
                        if let Ok(resolved) = resolved {
                            if let (Type::MultiArray(array), Some(file)) =
                                (resolved, source_map.get(var.span.source))
                            {
                                if let LlvmType::Array(element, _) = global.ty {
                                    if let Some(descriptor) = debug_element_descriptor(element) {
                                        let dims = array
                                            .dimensions()
                                            .iter()
                                            .map(|dim| dim.length().max(0) as usize)
                                            .map(|length| length.to_string())
                                            .collect::<Vec<_>>()
                                            .join(",");
                                        let (line, _) =
                                            crate::lexer::line_col(&file.text, var.span.start);
                                        out.push_str(&format!(
                                            "; z200c-global-multiarray {} {} {} {} {}|{}\n",
                                            global.symbol,
                                            var.name,
                                            dims,
                                            descriptor,
                                            line,
                                            file.path.display()
                                        ));
                                    }
                                }
                            }
                            let struct_id = match resolved {
                                Type::Struct(id) => Some(id.0),
                                _ => None,
                            };
                            if let (Some(id), Some(file)) =
                                (struct_id, source_map.get(var.span.source))
                            {
                                let (line, _) = crate::lexer::line_col(&file.text, var.span.start);
                                out.push_str(&format!(
                                    "; z200c-global-struct {} {} {} {}|{}\n",
                                    global.symbol,
                                    var.name,
                                    id,
                                    line,
                                    file.path.display()
                                ));
                            }
                            if let (LlvmType::Array(ArrayElement::Struct(id), length), Some(file)) =
                                (global.ty, source_map.get(var.span.source))
                            {
                                let (line, _) = crate::lexer::line_col(&file.text, var.span.start);
                                out.push_str(&format!(
                                    "; z200c-global-array-struct {} {} {} {} {}|{}\n",
                                    global.symbol,
                                    var.name,
                                    id.0,
                                    length,
                                    line,
                                    file.path.display()
                                ));
                            }
                            let moreta_described = if let LlvmType::Moreta(id) = global.ty {
                                if debug_moreta_fields(id, modes, profile).is_some() {
                                    if let Some(file) = source_map.get(var.span.source) {
                                        let (line, _) =
                                            crate::lexer::line_col(&file.text, var.span.start);
                                        out.push_str(&format!(
                                            "; z200c-global-struct {} {} {} {}|{}\n",
                                            global.symbol,
                                            var.name,
                                            debug_moreta_id(id),
                                            line,
                                            file.path.display()
                                        ));
                                    }
                                    true
                                } else {
                                    false
                                }
                            } else {
                                false
                            };
                            if let (Some(type_name), Some(file)) = (
                                debug_opaque_type(&global.ty),
                                source_map.get(var.span.source),
                            ) {
                                if !moreta_described {
                                    let (line, _) =
                                        crate::lexer::line_col(&file.text, var.span.start);
                                    out.push_str(&format!(
                                        "; z200c-global-opaque {} {} {} {}|{}\n",
                                        global.symbol,
                                        var.name,
                                        type_name,
                                        line,
                                        file.path.display()
                                    ));
                                }
                            }
                            let described = debug_scalar_type(&resolved, profile)
                                .map(|(name, size, encoding)| (name, size, encoding, None))
                                .or_else(|| match global.ty {
                                    LlvmType::Array(element, length) => debug_array_element(
                                        element,
                                    )
                                    .map(|(name, size, encoding)| {
                                        (name, size, encoding, Some(length))
                                    }),
                                    _ => None,
                                });
                            if let Some((type_name, size, encoding, array_length)) = described {
                                if let Some(file) = source_map.get(var.span.source) {
                                    let (line, _) =
                                        crate::lexer::line_col(&file.text, var.span.start);
                                    match array_length {
                                        Some(length) => out.push_str(&format!(
                                            "; z200c-global-array {} {} {} {} {} {} {}|{}\n",
                                            global.symbol,
                                            var.name,
                                            type_name,
                                            size,
                                            encoding,
                                            length,
                                            line,
                                            file.path.display()
                                        )),
                                        None => out.push_str(&format!(
                                            "; z200c-global {} {} {} {} {} {}|{}\n",
                                            global.symbol,
                                            var.name,
                                            type_name,
                                            size,
                                            encoding,
                                            line,
                                            file.path.display()
                                        )),
                                    }
                                }
                            }
                        }
                    }
                    if let Some(flag) = global_defined_flags.get(&(*index, var.name.clone())) {
                        out.push_str(&format!("{} = internal global i1 false\n", flag));
                    }
                    for ((flag_index, flag_name, _), flag) in &global_field_defined_flags {
                        if flag_index == index && flag_name == &var.name {
                            out.push_str(&format!("{} = internal global i1 false\n", flag));
                        }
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
                        ) || matches!(
                            expr.as_ref(),
                            ir::Expr::Association {
                                op: crate::builtins::AssociationOp::ReadRecord,
                                second: Some(target),
                                ..
                            } if target == &var.name
                        )
                    })
                {
                    undefined_globals.insert((*index, var.name.clone()));
                }
            }
        }
    }

    let mut undefined_global_fields = HashSet::new();
    for (index, module) in &modules {
        for declaration in &module.declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                if var.init.is_some() {
                    continue;
                }
                let resolved = check
                    .types
                    .get(&var.span)
                    .copied()
                    .map(Ok)
                    .unwrap_or_else(|| resolve_mode(&var.mode, module_modes, *index))?;
                let Type::Struct(id) = resolved else {
                    continue;
                };
                let mut referenced = false;
                for expr in lowered.exprs.values() {
                    if let ir::Expr::AddressOf { target, .. } = expr.as_ref() {
                        if assign_target_name(target) == Some(var.name.as_str()) {
                            referenced = true;
                            break;
                        }
                    }
                }
                if referenced {
                    continue;
                }
                let mut assigned = lowered
                    .bodies
                    .values()
                    .flat_map(|body| stmts_assigned_paths(body.as_slice(), &var.name))
                    .collect::<Vec<_>>();
                if lowered.exprs.values().any(|expr| {
                    matches!(
                        expr.as_ref(),
                        ir::Expr::Association {
                            op: crate::builtins::AssociationOp::ReadRecord,
                            second: Some(target),
                            ..
                        } if target == &var.name
                    )
                }) {
                    assigned.push(Vec::new());
                }
                let mut leaves = Vec::new();
                collect_struct_leaf_paths(id, modes, Vec::new(), &mut leaves);
                for path in leaves {
                    if !path_defined(&path, &assigned) {
                        undefined_global_fields.insert((var.name.clone(), path));
                    }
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
                .filter(|param| !stmts_definitely_assign_name(body.as_slice(), &param.name))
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
                    undefined_global_fields: &undefined_global_fields,
                    source_map,
                    source_files: HashMap::new(),
                    global_defined_flags: &global_defined_flags,
                    global_field_defined_flags: &global_field_defined_flags,
                    defined_flags: HashMap::new(),
                    field_defined_flags: HashMap::new(),
                    moreta_sigs: &moreta_sigs,
                    self_symbol: None,
                    self_mode: None,
                    method_lock: None,
                    moreta_inits: &moreta_inits,
                    moreta_invariants: &moreta_invariants,
                    body: String::new(),
                    entry_allocas: String::new(),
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
                    checked_ints: HashSet::new(),
                    procedure_post: None,
                    goto_labels: HashMap::new(),
                    goto_scopes: Vec::new(),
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
                undefined_global_fields: &undefined_global_fields,
                source_map,
                source_files: HashMap::new(),
                global_defined_flags: &global_defined_flags,
                global_field_defined_flags: &global_field_defined_flags,
                defined_flags: HashMap::new(),
                field_defined_flags: HashMap::new(),
                moreta_sigs: &moreta_sigs,
                self_symbol: None,
                self_mode: None,
                method_lock: None,
                moreta_inits: &moreta_inits,
                moreta_invariants: &moreta_invariants,
                body: String::new(),
                entry_allocas: String::new(),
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
                checked_ints: HashSet::new(),
                procedure_post: None,
                goto_labels: HashMap::new(),
                goto_scopes: Vec::new(),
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
            undefined_global_fields: &undefined_global_fields,
            source_map,
            source_files: HashMap::new(),
            global_defined_flags: &global_defined_flags,
            global_field_defined_flags: &global_field_defined_flags,
            defined_flags: HashMap::new(),
            field_defined_flags: HashMap::new(),
            moreta_sigs: &moreta_sigs,
            self_symbol: None,
            self_mode: None,
            method_lock: None,
            moreta_inits: &moreta_inits,
            moreta_invariants: &moreta_invariants,
            body: String::new(),
            entry_allocas: String::new(),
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
            checked_ints: HashSet::new(),
            procedure_post: None,
            goto_labels: HashMap::new(),
            goto_scopes: Vec::new(),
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
            undefined_global_fields: &undefined_global_fields,
            source_map,
            source_files: HashMap::new(),
            global_defined_flags: &global_defined_flags,
            global_field_defined_flags: &global_field_defined_flags,
            defined_flags: HashMap::new(),
            field_defined_flags: HashMap::new(),
            moreta_sigs: &moreta_sigs,
            self_symbol: None,
            self_mode: None,
            method_lock: None,
            moreta_inits: &moreta_inits,
            moreta_invariants: &moreta_invariants,
            body: String::new(),
            entry_allocas: String::new(),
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
            checked_ints: HashSet::new(),
            procedure_post: None,
            goto_labels: HashMap::new(),
            goto_scopes: Vec::new(),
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

    let abi_code = format!("@str_{}", strings.len());
    strings.push((abi_code.clone(), "ABIFAIL".to_owned()));
    let abi_message = format!("@str_{}", strings.len());
    strings.push((
        abi_message.clone(),
        "LLVM runtime ABI version mismatch".to_owned(),
    ));
    for (position, (index, _)) in modules.iter().enumerate() {
        out.push_str(&format!(
            "define internal void @main_body_{position}(ptr %env) {{\nentry:\n  call void @run_module_{index}()\n  ret void\n}}\n\n"
        ));
    }
    out.push_str("define i32 @main() {\nentry:\n");
    out.push_str("  call void @z_runtime_init()\n");
    out.push_str("  %runtime_abi = call i32 @z_runtime_abi_version()\n");
    out.push_str(&format!(
        "  %runtime_abi_ok = icmp eq i32 %runtime_abi, {RUNTIME_ABI_VERSION}\n"
    ));
    out.push_str("  br i1 %runtime_abi_ok, label %runtime_abi_valid, label %runtime_abi_invalid\n");
    out.push_str("runtime_abi_invalid:\n");
    out.push_str(&format!(
        "  call void @z_fail(ptr {}, ptr {})\n",
        abi_code, abi_message
    ));
    out.push_str("  unreachable\n");
    out.push_str("runtime_abi_valid:\n");
    if modules.is_empty() {
        out.push_str("  call void @z_runtime_shutdown()\n");
    } else {
        out.push_str("  br label %module_run_0\n");
        for (position, _) in modules.iter().enumerate() {
            out.push_str(&format!("module_run_{position}:\n"));
            out.push_str(&format!(
                "  call void @z_run_main_body(ptr @main_body_{position})\n"
            ));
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
                if is_owned_string(global.ty) {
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
    if std::env::var("Z200C_LLVM_DEBUG")
        .map(|value| value != "0")
        .unwrap_or(false)
    {
        out = add_debug_metadata(&out, &strings);
    }
    Ok(out)
}

fn debug_struct_fields(
    id: crate::types::ModeId,
    modes: &ModeTable,
    profile: crate::manifest::WidthProfile,
    visiting: &mut HashSet<crate::types::ModeId>,
) -> Option<Vec<String>> {
    if !visiting.insert(id) {
        return None;
    }
    let mode = modes.get(id);
    let mut fields = Vec::new();
    for field in &mode.fields {
        if let Some((type_name, size, encoding)) = debug_scalar_type(&field.ty, profile) {
            fields.push(format!(
                "{}:b:{}:{}:{}",
                field.name, type_name, size, encoding
            ));
        } else if let Type::Struct(nested) = field.ty {
            debug_struct_fields(nested, modes, profile, visiting)?;
            fields.push(format!("{}:s:{}", field.name, nested.0));
        } else {
            visiting.remove(&id);
            return None;
        }
    }
    visiting.remove(&id);
    if fields.is_empty() {
        None
    } else {
        Some(fields)
    }
}

fn debug_type_descriptor(
    ty: &Type,
    modes: &ModeTable,
    profile: crate::manifest::WidthProfile,
) -> Option<String> {
    if let Some((name, size, encoding)) = debug_scalar_type(ty, profile) {
        return Some(format!("b:{name}:{size}:{encoding}"));
    }
    if let Type::Struct(id) = ty {
        debug_struct_fields(*id, modes, profile, &mut HashSet::new())?;
        return Some(format!("s:{}", id.0));
    }
    None
}

fn debug_moreta_fields(
    id: crate::types::MoretaId,
    modes: &ModeTable,
    profile: crate::manifest::WidthProfile,
) -> Option<Vec<String>> {
    let components = moreta_var_components(id, modes);
    if components.is_empty() {
        return None;
    }
    let mut fields = Vec::with_capacity(components.len());
    for (name, ty) in components {
        let descriptor = debug_type_descriptor(&ty, modes, profile)?;
        fields.push(format!("{name}:{descriptor}"));
    }
    Some(fields)
}

const DEBUG_MORETA_ID_BASE: usize = 1_000_000;

fn debug_moreta_id(id: crate::types::MoretaId) -> usize {
    DEBUG_MORETA_ID_BASE + id.0
}

fn emit_debug_moreta_markers(
    out: &mut String,
    modes: &ModeTable,
    profile: crate::manifest::WidthProfile,
) {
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
        let Some(fields) = debug_moreta_fields(id, modes, profile) else {
            continue;
        };
        out.push_str(&format!(
            "; z200c-struct {} {} 0|unknown.ch {}\n",
            debug_moreta_id(id),
            moreta.name,
            fields.join(",")
        ));
    }
}

fn emit_debug_struct_markers(
    out: &mut String,
    modes: &ModeTable,
    ids: &[crate::types::ModeId],
    source_map: &SourceMap,
    profile: crate::manifest::WidthProfile,
) {
    for id in ids {
        let Some(fields) = debug_struct_fields(*id, modes, profile, &mut HashSet::new()) else {
            continue;
        };
        let mode = modes.get(*id);
        let (line, path) = match mode.span {
            Some(span) => source_map
                .get(span.source)
                .map(|file| {
                    (
                        crate::lexer::line_col(&file.text, span.start).0,
                        file.path.display().to_string(),
                    )
                })
                .unwrap_or((0, "unknown.ch".to_owned())),
            None => (0, "unknown.ch".to_owned()),
        };
        out.push_str(&format!(
            "; z200c-struct {} {} {}|{} {}\n",
            id.0,
            mode.name,
            line,
            path,
            fields.join(",")
        ));
    }
}

fn llvm_debug_enabled() -> bool {
    std::env::var("Z200C_LLVM_DEBUG")
        .map(|value| value != "0")
        .unwrap_or(false)
}

fn debug_scalar_type(
    ty: &Type,
    profile: crate::manifest::WidthProfile,
) -> Option<(&'static str, u16, &'static str)> {
    match ty {
        Type::Int(kind) => Some((kind.name(), kind.width(profile), "signed")),
        Type::Float => Some(("FLOAT", 64, "float")),
        Type::Bool => Some(("BOOL", 8, "signed")),
        Type::Time => Some(("TIME", 64, "signed")),
        Type::Duration => Some(("DURATION", 64, "signed")),
        _ => None,
    }
}

fn debug_array_element(element: ArrayElement) -> Option<(&'static str, u16, &'static str)> {
    match element {
        ArrayElement::I1 => Some(("BOOL", 8, "signed")),
        ArrayElement::I32 => Some(("INT", 32, "signed")),
        ArrayElement::I64 => Some(("LONG_INT", 64, "signed")),
        ArrayElement::Double => Some(("FLOAT", 64, "float")),
        _ => None,
    }
}

fn debug_opaque_type(ty: &LlvmType) -> Option<&'static str> {
    match ty {
        LlvmType::Text { .. } => Some("TEXT"),
        LlvmType::PowerSet => Some("POWERSET"),
        LlvmType::Association => Some("ASSOCIATION"),
        LlvmType::Access { .. } => Some("ACCESS"),
        LlvmType::Event => Some("EVENT"),
        LlvmType::Buffer => Some("BUFFER"),
        LlvmType::Bits => Some("BITS"),
        LlvmType::Slice(_) => Some("SLICE"),
        LlvmType::Moreta(_) => Some("MORETA"),
        _ => None,
    }
}

fn debug_element_descriptor(element: ArrayElement) -> Option<String> {
    if let ArrayElement::Struct(id) = element {
        return Some(format!("s:{}", id.0));
    }
    debug_array_element(element).map(|(name, size, encoding)| format!("b:{name}:{size}:{encoding}"))
}

fn debug_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn debug_split_path(path: &str) -> (String, String) {
    match path.rsplit_once('/') {
        Some((directory, filename)) => (directory.to_owned(), filename.to_owned()),
        None => (String::new(), path.to_owned()),
    }
}

fn debug_function_name(line: &str) -> String {
    let Some(start) = line.find('@') else {
        return "z200c".to_owned();
    };
    let rest = &line[start + 1..];
    let end = rest.find('(').unwrap_or(rest.len());
    let symbol = &rest[..end];
    if let Some(value) = symbol.strip_prefix("run_module_") {
        return format!("module_{value}");
    }
    if let Some(value) = symbol.strip_prefix("process_") {
        return value.to_owned();
    }
    if let Some(value) = symbol.strip_prefix("moreta_") {
        return value.to_owned();
    }
    if let Some(value) = symbol.strip_prefix("task_") {
        return format!("task_{value}");
    }
    if let Some((_, value)) = symbol.rsplit_once("_p_") {
        return value.to_owned();
    }
    symbol.to_owned()
}

fn debug_location_use(line: &str, strings: &HashMap<&str, &str>) -> Option<(String, i64, i64)> {
    let inner = line.trim().strip_prefix("call void @z_set_location(ptr ")?;
    let (pointer, rest) = inner.split_once(", i64 ")?;
    let (line_number, rest) = rest.split_once(", i64 ")?;
    let path = strings.get(pointer.trim())?;
    Some((
        (*path).to_owned(),
        line_number.parse().ok()?,
        rest.trim_end_matches(')').trim().parse().ok()?,
    ))
}

fn debug_global_marker(line: &str) -> Option<(String, String, String, u16, String, i64, String)> {
    let rest = line.trim().strip_prefix("; z200c-global ")?;
    let mut parts = rest.split_whitespace();
    let symbol = parts.next()?.to_owned();
    let name = parts.next()?.to_owned();
    let type_name = parts.next()?.to_owned();
    let size = parts.next()?.parse().ok()?;
    let encoding = parts.next()?.to_owned();
    let location = parts.next()?;
    let (line_number, path) = location.split_once('|')?;
    Some((
        symbol,
        name,
        type_name,
        size,
        encoding,
        line_number.parse().ok()?,
        path.to_owned(),
    ))
}

fn debug_var_array_marker(line: &str) -> Option<(String, String, String, u16, String, usize, i64)> {
    let rest = line.trim().strip_prefix("; z200c-var-array ")?;
    let mut parts = rest.split_whitespace();
    let symbol = parts.next()?.to_owned();
    let name = parts.next()?.to_owned();
    let type_name = parts.next()?.to_owned();
    let size = parts.next()?.parse().ok()?;
    let encoding = parts.next()?.to_owned();
    let length = parts.next()?.parse().ok()?;
    let line_number = parts.next()?.parse().ok()?;
    Some((symbol, name, type_name, size, encoding, length, line_number))
}

type GlobalArrayMarker = (String, String, String, u16, String, usize, i64, String);

fn debug_global_array_marker(line: &str) -> Option<GlobalArrayMarker> {
    let rest = line.trim().strip_prefix("; z200c-global-array ")?;
    let mut parts = rest.split_whitespace();
    let symbol = parts.next()?.to_owned();
    let name = parts.next()?.to_owned();
    let type_name = parts.next()?.to_owned();
    let size = parts.next()?.parse().ok()?;
    let encoding = parts.next()?.to_owned();
    let length = parts.next()?.parse().ok()?;
    let location = parts.next()?;
    let (line_number, path) = location.split_once('|')?;
    Some((
        symbol,
        name,
        type_name,
        size,
        encoding,
        length,
        line_number.parse().ok()?,
        path.to_owned(),
    ))
}

fn debug_basic_type(
    metadata: &mut Vec<String>,
    dbg_types: &mut HashMap<(String, u16, String), usize>,
    type_name: &str,
    size: u16,
    encoding: &str,
) -> usize {
    let key = (type_name.to_owned(), size, encoding.to_owned());
    if let Some(id) = dbg_types.get(&key) {
        return *id;
    }
    let id = metadata.len();
    metadata.push(format!(
        "!{id} = !DIBasicType(name: \"{}\", size: {}, encoding: {})",
        debug_escape(type_name),
        size,
        debug_encoding(encoding)
    ));
    dbg_types.insert(key, id);
    id
}

fn debug_array_type(
    metadata: &mut Vec<String>,
    dbg_types: &mut HashMap<(String, u16, String), usize>,
    dbg_array_types: &mut HashMap<(String, u16, String, usize), usize>,
    type_name: &str,
    size: u16,
    encoding: &str,
    length: usize,
) -> usize {
    let key = (type_name.to_owned(), size, encoding.to_owned(), length);
    if let Some(id) = dbg_array_types.get(&key) {
        return *id;
    }
    let element = debug_basic_type(metadata, dbg_types, type_name, size, encoding);
    let subrange = metadata.len();
    metadata.push(format!("!{subrange} = !DISubrange(count: {length})"));
    let elements = metadata.len();
    metadata.push(format!("!{elements} = !{{!{subrange}}}"));
    let id = metadata.len();
    metadata.push(format!(
        "!{id} = !DICompositeType(tag: DW_TAG_array_type, baseType: !{element}, size: {}, elements: !{elements})",
        usize::from(size) * length
    ));
    dbg_array_types.insert(key, id);
    id
}

enum DebugFieldType {
    Basic {
        type_name: String,
        size: u16,
        encoding: String,
    },
    Struct(usize),
}

type DebugStructField = (String, DebugFieldType);
type DebugStructDef = (String, i64, String, Vec<DebugStructField>);

fn debug_struct_marker(line: &str) -> Option<(usize, DebugStructDef)> {
    let rest = line.trim().strip_prefix("; z200c-struct ")?;
    let mut parts = rest.split_whitespace();
    let id = parts.next()?.parse().ok()?;
    let name = parts.next()?.to_owned();
    let location = parts.next()?;
    let (line_number, path) = location.split_once('|')?;
    let fields_text = parts.next()?;
    let mut fields = Vec::new();
    for field in fields_text.split(',') {
        let mut pieces = field.split(':');
        let field_name = pieces.next()?.to_owned();
        let field_type = match pieces.next()? {
            "b" => DebugFieldType::Basic {
                type_name: pieces.next()?.to_owned(),
                size: pieces.next()?.parse().ok()?,
                encoding: pieces.next()?.to_owned(),
            },
            "s" => DebugFieldType::Struct(pieces.next()?.parse().ok()?),
            _ => return None,
        };
        fields.push((field_name, field_type));
    }
    Some((
        id,
        (name, line_number.parse().ok()?, path.to_owned(), fields),
    ))
}

fn debug_field_size(
    field: &DebugFieldType,
    struct_defs: &HashMap<usize, DebugStructDef>,
    sizes: &mut HashMap<usize, (u64, u64)>,
) -> Option<(u64, u64)> {
    match field {
        DebugFieldType::Basic { size, .. } => {
            let bytes = u64::from(*size).div_ceil(8).max(1);
            Some((bytes, bytes))
        }
        DebugFieldType::Struct(id) => debug_struct_size(*id, struct_defs, sizes),
    }
}

fn debug_struct_size(
    id: usize,
    struct_defs: &HashMap<usize, DebugStructDef>,
    sizes: &mut HashMap<usize, (u64, u64)>,
) -> Option<(u64, u64)> {
    if let Some(size) = sizes.get(&id) {
        return Some(*size);
    }
    let (_, _, _, fields) = struct_defs.get(&id)?;
    let mut offset = 0u64;
    let mut max_align = 1u64;
    for (_, field) in fields {
        let (size, align) = debug_field_size(field, struct_defs, sizes)?;
        offset = offset.div_ceil(align) * align + size;
        max_align = max_align.max(align);
    }
    let total = offset.div_ceil(max_align) * max_align;
    sizes.insert(id, (total, max_align));
    Some((total, max_align))
}

fn debug_struct_layout(
    id: usize,
    struct_defs: &HashMap<usize, DebugStructDef>,
) -> Option<(u64, Vec<u64>)> {
    let (_, _, _, fields) = struct_defs.get(&id)?;
    let mut sizes = HashMap::new();
    let mut offset = 0u64;
    let mut max_align = 1u64;
    let mut offsets = Vec::with_capacity(fields.len());
    for (_, field) in fields {
        let (size, align) = debug_field_size(field, struct_defs, &mut sizes)?;
        offset = offset.div_ceil(align) * align;
        offsets.push(offset * 8);
        offset += size;
        max_align = max_align.max(align);
    }
    let total = offset.div_ceil(max_align) * max_align;
    Some((total * 8, offsets))
}

fn debug_struct_type(
    metadata: &mut Vec<String>,
    dbg_types: &mut HashMap<(String, u16, String), usize>,
    dbg_struct_types: &mut HashMap<usize, usize>,
    struct_defs: &HashMap<usize, DebugStructDef>,
    file_ids: &mut HashMap<String, usize>,
    id: usize,
) -> Option<usize> {
    if let Some(type_id) = dbg_struct_types.get(&id) {
        return Some(*type_id);
    }
    let (name, line, path, fields) = struct_defs.get(&id)?;
    let file_id = if let Some(file_id) = file_ids.get(path) {
        *file_id
    } else {
        let file_id = metadata.len();
        let (directory, filename) = debug_split_path(path);
        metadata.push(format!(
            "!{file_id} = !DIFile(filename: \"{}\", directory: \"{}\")",
            debug_escape(&filename),
            debug_escape(&directory)
        ));
        file_ids.insert(path.clone(), file_id);
        file_id
    };
    let (size, offsets) = debug_struct_layout(id, struct_defs)?;
    let mut members = Vec::with_capacity(fields.len());
    for ((field_name, field_type), offset) in fields.iter().zip(&offsets) {
        let (base, field_size) = match field_type {
            DebugFieldType::Basic {
                type_name,
                size,
                encoding,
            } => (
                debug_basic_type(metadata, dbg_types, type_name, *size, encoding),
                *size,
            ),
            DebugFieldType::Struct(nested) => {
                let base = debug_struct_type(
                    metadata,
                    dbg_types,
                    dbg_struct_types,
                    struct_defs,
                    file_ids,
                    *nested,
                )?;
                let mut sizes = HashMap::new();
                let (bytes, _) = debug_struct_size(*nested, struct_defs, &mut sizes)?;
                (base, u16::try_from(bytes * 8).unwrap_or(u16::MAX))
            }
        };
        let member = metadata.len();
        metadata.push(format!(
            "!{member} = !DIDerivedType(tag: DW_TAG_member, name: \"{}\", file: !{}, line: {}, baseType: !{}, size: {}, offset: {}, flags: DIFlagPublic)",
            debug_escape(field_name),
            file_id,
            line,
            base,
            field_size,
            offset
        ));
        members.push(member);
    }
    let elements = metadata.len();
    metadata.push(format!(
        "!{elements} = !{{{}}}",
        members
            .iter()
            .map(|id| format!("!{id}"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let type_id = metadata.len();
    metadata.push(format!(
        "!{type_id} = !DICompositeType(tag: DW_TAG_structure_type, name: \"{}\", file: !{}, line: {}, size: {}, elements: !{}, flags: DIFlagPublic)",
        debug_escape(name),
        file_id,
        line,
        size,
        elements
    ));
    dbg_struct_types.insert(id, type_id);
    Some(type_id)
}

fn debug_var_array_struct_marker(line: &str) -> Option<(String, String, usize, usize, i64)> {
    let rest = line.trim().strip_prefix("; z200c-var-array-struct ")?;
    let mut parts = rest.split_whitespace();
    Some((
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ))
}

fn debug_global_array_struct_marker(
    line: &str,
) -> Option<(String, String, usize, usize, i64, String)> {
    let rest = line.trim().strip_prefix("; z200c-global-array-struct ")?;
    let mut parts = rest.split_whitespace();
    let symbol = parts.next()?.to_owned();
    let name = parts.next()?.to_owned();
    let id = parts.next()?.parse().ok()?;
    let length = parts.next()?.parse().ok()?;
    let location = parts.next()?;
    let (line_number, path) = location.split_once('|')?;
    Some((
        symbol,
        name,
        id,
        length,
        line_number.parse().ok()?,
        path.to_owned(),
    ))
}

#[allow(clippy::too_many_arguments)]
fn debug_struct_array_type(
    metadata: &mut Vec<String>,
    dbg_types: &mut HashMap<(String, u16, String), usize>,
    dbg_struct_types: &mut HashMap<usize, usize>,
    dbg_struct_array_types: &mut HashMap<(usize, usize), usize>,
    struct_defs: &HashMap<usize, DebugStructDef>,
    file_ids: &mut HashMap<String, usize>,
    id: usize,
    length: usize,
) -> Option<usize> {
    if let Some(type_id) = dbg_struct_array_types.get(&(id, length)) {
        return Some(*type_id);
    }
    let element = debug_struct_type(
        metadata,
        dbg_types,
        dbg_struct_types,
        struct_defs,
        file_ids,
        id,
    )?;
    let mut sizes = HashMap::new();
    let (bytes, _) = debug_struct_size(id, struct_defs, &mut sizes)?;
    let subrange = metadata.len();
    metadata.push(format!("!{subrange} = !DISubrange(count: {length})"));
    let elements = metadata.len();
    metadata.push(format!("!{elements} = !{{!{subrange}}}"));
    let type_id = metadata.len();
    metadata.push(format!(
        "!{type_id} = !DICompositeType(tag: DW_TAG_array_type, baseType: !{element}, size: {}, elements: !{elements})",
        bytes * 8 * length as u64
    ));
    dbg_struct_array_types.insert((id, length), type_id);
    Some(type_id)
}

fn debug_var_opaque_marker(line: &str) -> Option<(String, String, String, i64)> {
    let rest = line.trim().strip_prefix("; z200c-var-opaque ")?;
    let mut parts = rest.split_whitespace();
    Some((
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.parse().ok()?,
    ))
}

fn debug_global_opaque_marker(line: &str) -> Option<(String, String, String, i64, String)> {
    let rest = line.trim().strip_prefix("; z200c-global-opaque ")?;
    let mut parts = rest.split_whitespace();
    let symbol = parts.next()?.to_owned();
    let name = parts.next()?.to_owned();
    let type_name = parts.next()?.to_owned();
    let location = parts.next()?;
    let (line_number, path) = location.split_once('|')?;
    Some((
        symbol,
        name,
        type_name,
        line_number.parse().ok()?,
        path.to_owned(),
    ))
}

/// Byte sizes of the runtime-backed record layouts in `runtime/z200rt.h`.
/// Keep in sync with the `%Z*` type definitions emitted above.
fn debug_opaque_size(type_name: &str) -> Option<u64> {
    match type_name {
        "TEXT" => Some(88 * 8),
        "POWERSET" => Some(16 * 8),
        "ASSOCIATION" => Some(24 * 8),
        "ACCESS" => Some(48 * 8),
        "EVENT" => Some(24 * 8),
        "BUFFER" => Some(48 * 8),
        "BITS" => Some(8 * 8),
        "SLICE" => Some(24 * 8),
        _ => None,
    }
}

enum DebugMemberType {
    Basic(&'static str, u16, &'static str),
    Opaque(&'static str),
}

struct DebugMember {
    name: &'static str,
    ty: DebugMemberType,
    offset: u64,
}

fn debug_opaque_members(type_name: &str) -> Vec<DebugMember> {
    use DebugMemberType::{Basic, Opaque};
    let ptr = || Basic("PTR", 64, "address");
    match type_name {
        "POWERSET" => vec![
            DebugMember {
                name: "items",
                ty: ptr(),
                offset: 0,
            },
            DebugMember {
                name: "len",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 64,
            },
        ],
        "ACCESS" => vec![
            DebugMember {
                name: "path",
                ty: ptr(),
                offset: 0,
            },
            DebugMember {
                name: "connected",
                ty: Basic("INT", 32, "signed"),
                offset: 64,
            },
            DebugMember {
                name: "usage",
                ty: Basic("INT", 32, "signed"),
                offset: 96,
            },
            DebugMember {
                name: "indexed",
                ty: Basic("INT", 32, "signed"),
                offset: 128,
            },
            DebugMember {
                name: "position",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 192,
            },
            DebugMember {
                name: "out_of_file",
                ty: Basic("INT", 32, "signed"),
                offset: 256,
            },
            DebugMember {
                name: "association",
                ty: ptr(),
                offset: 320,
            },
        ],
        "TEXT" => vec![
            DebugMember {
                name: "record",
                ty: ptr(),
                offset: 0,
            },
            DebugMember {
                name: "record_alias",
                ty: ptr(),
                offset: 64,
            },
            DebugMember {
                name: "len",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 128,
            },
            DebugMember {
                name: "index",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 192,
            },
            DebugMember {
                name: "embedded_access",
                ty: Opaque("ACCESS"),
                offset: 256,
            },
            DebugMember {
                name: "access",
                ty: ptr(),
                offset: 640,
            },
        ],
        "ASSOCIATION" => vec![
            DebugMember {
                name: "path",
                ty: ptr(),
                offset: 0,
            },
            DebugMember {
                name: "associated",
                ty: Basic("INT", 32, "signed"),
                offset: 64,
            },
            DebugMember {
                name: "existing",
                ty: Basic("INT", 32, "signed"),
                offset: 96,
            },
            DebugMember {
                name: "indexable",
                ty: Basic("INT", 32, "signed"),
                offset: 128,
            },
        ],
        "BUFFER" => vec![
            DebugMember {
                name: "head",
                ty: ptr(),
                offset: 0,
            },
            DebugMember {
                name: "tail",
                ty: ptr(),
                offset: 64,
            },
            DebugMember {
                name: "capacity",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 128,
            },
            DebugMember {
                name: "count",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 192,
            },
            DebugMember {
                name: "receivers",
                ty: ptr(),
                offset: 256,
            },
            DebugMember {
                name: "senders",
                ty: ptr(),
                offset: 320,
            },
        ],
        "EVENT" => vec![
            DebugMember {
                name: "waiters",
                ty: ptr(),
                offset: 0,
            },
            DebugMember {
                name: "length",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 64,
            },
            DebugMember {
                name: "count",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 128,
            },
        ],
        "SLICE" => vec![
            DebugMember {
                name: "data",
                ty: ptr(),
                offset: 0,
            },
            DebugMember {
                name: "len",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 64,
            },
            DebugMember {
                name: "low",
                ty: Basic("LONG_INT", 64, "signed"),
                offset: 128,
            },
        ],
        _ => Vec::new(),
    }
}

fn debug_opaque_type_id(
    metadata: &mut Vec<String>,
    dbg_types: &mut HashMap<(String, u16, String), usize>,
    opaque_types: &mut HashMap<String, usize>,
    type_name: &str,
) -> usize {
    if let Some(type_id) = opaque_types.get(type_name) {
        return *type_id;
    }
    let mut members = Vec::new();
    for member in debug_opaque_members(type_name) {
        let (base, size) = match member.ty {
            DebugMemberType::Basic(name, size, encoding) => (
                debug_basic_type(metadata, dbg_types, name, size, encoding),
                u64::from(size),
            ),
            DebugMemberType::Opaque(name) => (
                debug_opaque_type_id(metadata, dbg_types, opaque_types, name),
                debug_opaque_size(name).unwrap_or(0),
            ),
        };
        let member_id = metadata.len();
        metadata.push(format!(
            "!{member_id} = !DIDerivedType(tag: DW_TAG_member, name: \"{}\", baseType: !{}, size: {}, offset: {}, flags: DIFlagPublic)",
            debug_escape(member.name),
            base,
            size,
            member.offset
        ));
        members.push(member_id);
    }
    let elements = if members.is_empty() {
        String::new()
    } else {
        let elements_id = metadata.len();
        metadata.push(format!(
            "!{elements_id} = !{{{}}}",
            members
                .iter()
                .map(|id| format!("!{id}"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        format!("elements: !{elements_id}, ")
    };
    let type_id = metadata.len();
    let size = debug_opaque_size(type_name)
        .map(|size| format!("size: {size}, "))
        .unwrap_or_default();
    metadata.push(format!(
        "!{type_id} = !DICompositeType(tag: DW_TAG_structure_type, name: \"{}\", {size}{elements}flags: DIFlagPublic)",
        debug_escape(type_name)
    ));
    opaque_types.insert(type_name.to_owned(), type_id);
    type_id
}

fn debug_var_multiarray_marker(line: &str) -> Option<(String, String, String, String, i64)> {
    let rest = line.trim().strip_prefix("; z200c-var-multiarray ")?;
    let mut parts = rest.split_whitespace();
    Some((
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.parse().ok()?,
    ))
}

fn debug_global_multiarray_marker(
    line: &str,
) -> Option<(String, String, String, String, i64, String)> {
    let rest = line.trim().strip_prefix("; z200c-global-multiarray ")?;
    let mut parts = rest.split_whitespace();
    let symbol = parts.next()?.to_owned();
    let name = parts.next()?.to_owned();
    let dims = parts.next()?.to_owned();
    let descriptor = parts.next()?.to_owned();
    let location = parts.next()?;
    let (line_number, path) = location.split_once('|')?;
    Some((
        symbol,
        name,
        dims,
        descriptor,
        line_number.parse().ok()?,
        path.to_owned(),
    ))
}

#[allow(clippy::too_many_arguments)]
fn debug_multi_array_type(
    metadata: &mut Vec<String>,
    dbg_types: &mut HashMap<(String, u16, String), usize>,
    dbg_struct_types: &mut HashMap<usize, usize>,
    multi_array_types: &mut HashMap<String, usize>,
    struct_defs: &HashMap<usize, DebugStructDef>,
    file_ids: &mut HashMap<String, usize>,
    dims: &[usize],
    descriptor: &str,
) -> Option<usize> {
    let key = format!("{dims:?}:{descriptor}");
    if let Some(type_id) = multi_array_types.get(&key) {
        return Some(*type_id);
    }
    let (element, element_bits) = if let Some(rest) = descriptor.strip_prefix("b:") {
        let mut pieces = rest.split(':');
        let type_name = pieces.next()?;
        let size: u16 = pieces.next()?.parse().ok()?;
        let encoding = pieces.next()?;
        (
            debug_basic_type(metadata, dbg_types, type_name, size, encoding),
            u64::from(size),
        )
    } else {
        let rest = descriptor.strip_prefix("s:")?;
        let id: usize = rest.parse().ok()?;
        let element = debug_struct_type(
            metadata,
            dbg_types,
            dbg_struct_types,
            struct_defs,
            file_ids,
            id,
        )?;
        let mut sizes = HashMap::new();
        let (bytes, _) = debug_struct_size(id, struct_defs, &mut sizes)?;
        (element, bytes * 8)
    };
    let mut subranges = Vec::with_capacity(dims.len());
    for length in dims {
        let subrange = metadata.len();
        metadata.push(format!("!{subrange} = !DISubrange(count: {length})"));
        subranges.push(subrange);
    }
    let elements = metadata.len();
    metadata.push(format!(
        "!{elements} = !{{{}}}",
        subranges
            .iter()
            .map(|id| format!("!{id}"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    let type_id = metadata.len();
    let total: u64 = element_bits * dims.iter().map(|length| *length as u64).product::<u64>();
    metadata.push(format!(
        "!{type_id} = !DICompositeType(tag: DW_TAG_array_type, baseType: !{element}, size: {total}, elements: !{elements})"
    ));
    multi_array_types.insert(key, type_id);
    Some(type_id)
}

fn debug_var_struct_marker(line: &str) -> Option<(String, String, usize, i64)> {
    let rest = line.trim().strip_prefix("; z200c-var-struct ")?;
    let mut parts = rest.split_whitespace();
    Some((
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ))
}

fn debug_global_struct_marker(line: &str) -> Option<(String, String, usize, i64, String)> {
    let rest = line.trim().strip_prefix("; z200c-global-struct ")?;
    let mut parts = rest.split_whitespace();
    let symbol = parts.next()?.to_owned();
    let name = parts.next()?.to_owned();
    let id = parts.next()?.parse().ok()?;
    let location = parts.next()?;
    let (line_number, path) = location.split_once('|')?;
    Some((symbol, name, id, line_number.parse().ok()?, path.to_owned()))
}

fn debug_var_marker(line: &str) -> Option<(String, String, String, u16, String, i64)> {
    let rest = line.trim().strip_prefix("; z200c-var ")?;
    let mut parts = rest.split_whitespace();
    Some((
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.to_owned(),
        parts.next()?.parse().ok()?,
        parts.next()?.to_owned(),
        parts.next()?.parse().ok()?,
    ))
}

fn debug_encoding(encoding: &str) -> &'static str {
    match encoding {
        "float" => "DW_ATE_float",
        "unsigned" => "DW_ATE_unsigned",
        "address" => "DW_ATE_address",
        _ => "DW_ATE_signed",
    }
}

fn add_debug_metadata(out: &str, strings: &[(String, String)]) -> String {
    let string_values = strings
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect::<HashMap<_, _>>();
    let lines = out.lines().map(str::to_owned).collect::<Vec<_>>();
    let mut functions = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !lines[index].starts_with("define ") {
            index += 1;
            continue;
        }
        let start = index;
        while index < lines.len() && lines[index] != "}" {
            index += 1;
        }
        if index >= lines.len() {
            break;
        }
        functions.push((start, index));
        index += 1;
    }
    if functions.is_empty() {
        return out.to_owned();
    }

    let mut struct_defs: HashMap<usize, DebugStructDef> = HashMap::new();
    for line in &lines {
        if let Some((id, definition)) = debug_struct_marker(line) {
            struct_defs.insert(id, definition);
        }
    }
    let mut all_paths = Vec::new();
    for (start, end) in &functions {
        for line in &lines[*start..=*end] {
            if let Some((path, _, _)) = debug_location_use(line, &string_values) {
                if !all_paths.iter().any(|existing| existing == &path) {
                    all_paths.push(path);
                }
            }
        }
    }
    for (_, _, path, _) in struct_defs.values() {
        if !all_paths.iter().any(|existing| existing == path) {
            all_paths.push(path.clone());
        }
    }
    if all_paths.is_empty() {
        all_paths.push("unknown.ch".to_owned());
    }
    let primary = all_paths[0].clone();
    let (primary_dir, primary_file) = debug_split_path(&primary);
    let mut metadata = vec![
        "!0 = distinct !DICompileUnit(language: DW_LANG_C99, file: !1, producer: \"z200c\", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug)".to_owned(),
        format!(
            "!1 = !DIFile(filename: \"{}\", directory: \"{}\")",
            debug_escape(&primary_file),
            debug_escape(&primary_dir)
        ),
        "!2 = !{i32 7, !\"Dwarf Version\", i32 5}".to_owned(),
        "!3 = !{i32 2, !\"Debug Info Version\", i32 3}".to_owned(),
        "!4 = !{!\"z200c\"}".to_owned(),
        "!5 = !DISubroutineType(types: !6)".to_owned(),
        "!6 = !{null}".to_owned(),
    ];
    let globals_id = metadata.len();
    metadata.push(format!("!{globals_id} = !{{}}"));
    metadata[0] = format!(
        "!0 = distinct !DICompileUnit(language: DW_LANG_C99, file: !1, producer: \"z200c\", isOptimized: false, runtimeVersion: 0, emissionKind: FullDebug, globals: !{globals_id})"
    );
    let mut file_ids = HashMap::new();
    file_ids.insert(primary.clone(), 1usize);
    for path in &all_paths {
        if path == &primary {
            continue;
        }
        let id = metadata.len();
        let (directory, filename) = debug_split_path(path);
        metadata.push(format!(
            "!{id} = !DIFile(filename: \"{}\", directory: \"{}\")",
            debug_escape(&filename),
            debug_escape(&directory)
        ));
        file_ids.insert(path.clone(), id);
    }

    struct FunctionDebug {
        start: usize,
        end: usize,
        subprogram: usize,
        current_location: usize,
        file: String,
        scopes: HashMap<String, usize>,
    }
    let mut function_debug = Vec::new();
    for (start, end) in functions {
        let mut file = primary.clone();
        let mut first_line = 1i64;
        for line in &lines[start..=end] {
            if let Some((path, line_number, _)) = debug_location_use(line, &string_values) {
                file = path;
                first_line = line_number;
                break;
            }
        }
        let function_name = debug_function_name(&lines[start]);
        let linkage_name = lines[start]
            .split('@')
            .nth(1)
            .and_then(|value| value.split('(').next())
            .unwrap_or("z200c");
        let subprogram = metadata.len();
        metadata.push(format!(
            "!{subprogram} = distinct !DISubprogram(name: \"{}\", linkageName: \"{}\", scope: !{}, file: !{}, line: {}, type: !5, scopeLine: {}, spFlags: DISPFlagDefinition, unit: !0)",
            debug_escape(&function_name),
            debug_escape(linkage_name),
            file_ids[&file],
            file_ids[&file],
            first_line,
            first_line
        ));
        let default_location = metadata.len();
        metadata.push(format!(
            "!{default_location} = !DILocation(line: 1, column: 1, scope: !{subprogram})"
        ));
        let mut scopes = HashMap::new();
        scopes.insert(file.clone(), subprogram);
        function_debug.push(FunctionDebug {
            start,
            end,
            subprogram,
            current_location: default_location,
            file,
            scopes,
        });
    }

    let mut dbg_types: HashMap<(String, u16, String), usize> = HashMap::new();
    let mut dbg_array_types: HashMap<(String, u16, String, usize), usize> = HashMap::new();
    let mut dbg_struct_types: HashMap<usize, usize> = HashMap::new();
    let mut dbg_struct_array_types: HashMap<(usize, usize), usize> = HashMap::new();
    let mut dbg_opaque_types: HashMap<String, usize> = HashMap::new();
    let mut dbg_multi_array_types: HashMap<String, usize> = HashMap::new();
    let mut global_expressions = Vec::new();
    let mut output_lines: Vec<String> = Vec::with_capacity(lines.len());
    for (line_index, line) in lines.iter().enumerate() {
        if debug_struct_marker(line).is_some() {
            continue;
        }
        if let Some((symbol, name, dims, descriptor, line_number, path)) =
            debug_global_multiarray_marker(line)
        {
            let dimensions = dims
                .split(',')
                .filter_map(|value| value.parse::<usize>().ok())
                .collect::<Vec<_>>();
            let Some(type_id) = debug_multi_array_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_struct_types,
                &mut dbg_multi_array_types,
                &struct_defs,
                &mut file_ids,
                &dimensions,
                &descriptor,
            ) else {
                continue;
            };
            let file_id = if let Some(file_id) = file_ids.get(&path) {
                *file_id
            } else {
                let file_id = metadata.len();
                let (directory, filename) = debug_split_path(&path);
                metadata.push(format!(
                    "!{file_id} = !DIFile(filename: \"{}\", directory: \"{}\")",
                    debug_escape(&filename),
                    debug_escape(&directory)
                ));
                file_ids.insert(path.clone(), file_id);
                file_id
            };
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = distinct !DIGlobalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{}, isLocal: false, isDefinition: true)",
                debug_escape(&name),
                file_id,
                file_id,
                type_id
            ));
            let expression = metadata.len();
            metadata.push(format!(
                "!{expression} = !DIGlobalVariableExpression(var: !{variable}, expr: !DIExpression())"
            ));
            global_expressions.push(expression);
            let needle = format!("{symbol} = ");
            if let Some(global_line) = output_lines
                .iter_mut()
                .rev()
                .find(|line| line.starts_with(&needle))
            {
                global_line.push_str(&format!(", !dbg !{expression}"));
            }
            continue;
        }
        if let Some((symbol, name, type_name, line_number, path)) = debug_global_opaque_marker(line)
        {
            let type_id = debug_opaque_type_id(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_opaque_types,
                &type_name,
            );
            let file_id = if let Some(file_id) = file_ids.get(&path) {
                *file_id
            } else {
                let file_id = metadata.len();
                let (directory, filename) = debug_split_path(&path);
                metadata.push(format!(
                    "!{file_id} = !DIFile(filename: \"{}\", directory: \"{}\")",
                    debug_escape(&filename),
                    debug_escape(&directory)
                ));
                file_ids.insert(path.clone(), file_id);
                file_id
            };
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = distinct !DIGlobalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{}, isLocal: false, isDefinition: true)",
                debug_escape(&name),
                file_id,
                file_id,
                type_id
            ));
            let expression = metadata.len();
            metadata.push(format!(
                "!{expression} = !DIGlobalVariableExpression(var: !{variable}, expr: !DIExpression())"
            ));
            global_expressions.push(expression);
            let needle = format!("{symbol} = ");
            if let Some(global_line) = output_lines
                .iter_mut()
                .rev()
                .find(|line| line.starts_with(&needle))
            {
                global_line.push_str(&format!(", !dbg !{expression}"));
            }
            continue;
        }
        if let Some((symbol, name, id, length, line_number, path)) =
            debug_global_array_struct_marker(line)
        {
            let Some(type_id) = debug_struct_array_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_struct_types,
                &mut dbg_struct_array_types,
                &struct_defs,
                &mut file_ids,
                id,
                length,
            ) else {
                continue;
            };
            let file_id = if let Some(file_id) = file_ids.get(&path) {
                *file_id
            } else {
                let file_id = metadata.len();
                let (directory, filename) = debug_split_path(&path);
                metadata.push(format!(
                    "!{file_id} = !DIFile(filename: \"{}\", directory: \"{}\")",
                    debug_escape(&filename),
                    debug_escape(&directory)
                ));
                file_ids.insert(path.clone(), file_id);
                file_id
            };
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = distinct !DIGlobalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{}, isLocal: false, isDefinition: true)",
                debug_escape(&name),
                file_id,
                file_id,
                type_id
            ));
            let expression = metadata.len();
            metadata.push(format!(
                "!{expression} = !DIGlobalVariableExpression(var: !{variable}, expr: !DIExpression())"
            ));
            global_expressions.push(expression);
            let needle = format!("{symbol} = ");
            if let Some(global_line) = output_lines
                .iter_mut()
                .rev()
                .find(|line| line.starts_with(&needle))
            {
                global_line.push_str(&format!(", !dbg !{expression}"));
            }
            continue;
        }
        if let Some((symbol, name, id, line_number, path)) = debug_global_struct_marker(line) {
            let Some(type_id) = debug_struct_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_struct_types,
                &struct_defs,
                &mut file_ids,
                id,
            ) else {
                continue;
            };
            let file_id = if let Some(file_id) = file_ids.get(&path) {
                *file_id
            } else {
                let file_id = metadata.len();
                let (directory, filename) = debug_split_path(&path);
                metadata.push(format!(
                    "!{file_id} = !DIFile(filename: \"{}\", directory: \"{}\")",
                    debug_escape(&filename),
                    debug_escape(&directory)
                ));
                file_ids.insert(path.clone(), file_id);
                file_id
            };
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = distinct !DIGlobalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{}, isLocal: false, isDefinition: true)",
                debug_escape(&name),
                file_id,
                file_id,
                type_id
            ));
            let expression = metadata.len();
            metadata.push(format!(
                "!{expression} = !DIGlobalVariableExpression(var: !{variable}, expr: !DIExpression())"
            ));
            global_expressions.push(expression);
            let needle = format!("{symbol} = ");
            if let Some(global_line) = output_lines
                .iter_mut()
                .rev()
                .find(|line| line.starts_with(&needle))
            {
                global_line.push_str(&format!(", !dbg !{expression}"));
            }
            continue;
        }
        if let Some((symbol, name, type_name, size, encoding, length, line_number, path)) =
            debug_global_array_marker(line)
        {
            let file_id = if let Some(id) = file_ids.get(&path) {
                *id
            } else {
                let id = metadata.len();
                let (directory, filename) = debug_split_path(&path);
                metadata.push(format!(
                    "!{id} = !DIFile(filename: \"{}\", directory: \"{}\")",
                    debug_escape(&filename),
                    debug_escape(&directory)
                ));
                file_ids.insert(path.clone(), id);
                id
            };
            let type_id = debug_array_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_array_types,
                &type_name,
                size,
                &encoding,
                length,
            );
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = distinct !DIGlobalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{}, isLocal: false, isDefinition: true)",
                debug_escape(&name),
                file_id,
                file_id,
                type_id
            ));
            let expression = metadata.len();
            metadata.push(format!(
                "!{expression} = !DIGlobalVariableExpression(var: !{variable}, expr: !DIExpression())"
            ));
            global_expressions.push(expression);
            let needle = format!("{symbol} = ");
            if let Some(global_line) = output_lines
                .iter_mut()
                .rev()
                .find(|line| line.starts_with(&needle))
            {
                global_line.push_str(&format!(", !dbg !{expression}"));
            }
            continue;
        }
        if let Some((symbol, name, type_name, size, encoding, line_number, path)) =
            debug_global_marker(line)
        {
            let file_id = if let Some(id) = file_ids.get(&path) {
                *id
            } else {
                let id = metadata.len();
                let (directory, filename) = debug_split_path(&path);
                metadata.push(format!(
                    "!{id} = !DIFile(filename: \"{}\", directory: \"{}\")",
                    debug_escape(&filename),
                    debug_escape(&directory)
                ));
                file_ids.insert(path.clone(), id);
                id
            };
            let type_id =
                debug_basic_type(&mut metadata, &mut dbg_types, &type_name, size, &encoding);
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = distinct !DIGlobalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{}, isLocal: false, isDefinition: true)",
                debug_escape(&name),
                file_id,
                file_id,
                type_id
            ));
            let expression = metadata.len();
            metadata.push(format!(
                "!{expression} = !DIGlobalVariableExpression(var: !{variable}, expr: !DIExpression())"
            ));
            global_expressions.push(expression);
            let needle = format!("{symbol} = ");
            if let Some(global_line) = output_lines
                .iter_mut()
                .rev()
                .find(|line| line.starts_with(&needle))
            {
                global_line.push_str(&format!(", !dbg !{expression}"));
            }
            continue;
        }
        let function = function_debug
            .iter_mut()
            .find(|function| line_index >= function.start && line_index <= function.end);
        let Some(function) = function else {
            output_lines.push(line.clone());
            continue;
        };
        if line_index == function.start {
            output_lines.push(line.replacen(
                " {",
                &format!(" !dbg !{} {{", function.subprogram),
                1,
            ));
            continue;
        }
        if line_index == function.end {
            output_lines.push(line.clone());
            continue;
        }
        if let Some((symbol, name, dims, descriptor, line_number)) =
            debug_var_multiarray_marker(line)
        {
            let dimensions = dims
                .split(',')
                .filter_map(|value| value.parse::<usize>().ok())
                .collect::<Vec<_>>();
            if let Some(type_id) = debug_multi_array_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_struct_types,
                &mut dbg_multi_array_types,
                &struct_defs,
                &mut file_ids,
                &dimensions,
                &descriptor,
            ) {
                let variable = metadata.len();
                metadata.push(format!(
                    "!{variable} = !DILocalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{type_id})",
                    debug_escape(&name),
                    function.subprogram,
                    file_ids[&function.file]
                ));
                output_lines.push(format!(
                    "  call void @llvm.dbg.declare(metadata ptr {symbol}, metadata !{variable}, metadata !DIExpression()), !dbg !{}",
                    function.current_location
                ));
            }
            continue;
        }
        if let Some((symbol, name, type_name, line_number)) = debug_var_opaque_marker(line) {
            let type_id = debug_opaque_type_id(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_opaque_types,
                &type_name,
            );
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = !DILocalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{type_id})",
                debug_escape(&name),
                function.subprogram,
                file_ids[&function.file]
            ));
            output_lines.push(format!(
                "  call void @llvm.dbg.declare(metadata ptr {symbol}, metadata !{variable}, metadata !DIExpression()), !dbg !{}",
                function.current_location
            ));
            continue;
        }
        if let Some((symbol, name, id, length, line_number)) = debug_var_array_struct_marker(line) {
            if let Some(type_id) = debug_struct_array_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_struct_types,
                &mut dbg_struct_array_types,
                &struct_defs,
                &mut file_ids,
                id,
                length,
            ) {
                let variable = metadata.len();
                metadata.push(format!(
                    "!{variable} = !DILocalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{type_id})",
                    debug_escape(&name),
                    function.subprogram,
                    file_ids[&function.file]
                ));
                output_lines.push(format!(
                    "  call void @llvm.dbg.declare(metadata ptr {symbol}, metadata !{variable}, metadata !DIExpression()), !dbg !{}",
                    function.current_location
                ));
            }
            continue;
        }
        if let Some((symbol, name, id, line_number)) = debug_var_struct_marker(line) {
            if let Some(type_id) = debug_struct_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_struct_types,
                &struct_defs,
                &mut file_ids,
                id,
            ) {
                let variable = metadata.len();
                metadata.push(format!(
                    "!{variable} = !DILocalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{type_id})",
                    debug_escape(&name),
                    function.subprogram,
                    file_ids[&function.file]
                ));
                output_lines.push(format!(
                    "  call void @llvm.dbg.declare(metadata ptr {symbol}, metadata !{variable}, metadata !DIExpression()), !dbg !{}",
                    function.current_location
                ));
            }
            continue;
        }
        if let Some((symbol, name, type_name, size, encoding, length, line_number)) =
            debug_var_array_marker(line)
        {
            let type_id = debug_array_type(
                &mut metadata,
                &mut dbg_types,
                &mut dbg_array_types,
                &type_name,
                size,
                &encoding,
                length,
            );
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = !DILocalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{type_id})",
                debug_escape(&name),
                function.subprogram,
                file_ids[&function.file]
            ));
            output_lines.push(format!(
                "  call void @llvm.dbg.declare(metadata ptr {symbol}, metadata !{variable}, metadata !DIExpression()), !dbg !{}",
                function.current_location
            ));
            continue;
        }
        if let Some((symbol, name, type_name, size, encoding, line_number)) = debug_var_marker(line)
        {
            let type_id =
                debug_basic_type(&mut metadata, &mut dbg_types, &type_name, size, &encoding);
            let variable = metadata.len();
            metadata.push(format!(
                "!{variable} = !DILocalVariable(name: \"{}\", scope: !{}, file: !{}, line: {line_number}, type: !{type_id})",
                debug_escape(&name),
                function.subprogram,
                file_ids[&function.file]
            ));
            output_lines.push(format!(
                "  call void @llvm.dbg.declare(metadata ptr {symbol}, metadata !{variable}, metadata !DIExpression()), !dbg !{}",
                function.current_location
            ));
            continue;
        }
        if let Some((path, line_number, column)) = debug_location_use(line, &string_values) {
            let scope = if path == function.file {
                function.subprogram
            } else if let Some(scope) = function.scopes.get(&path) {
                *scope
            } else {
                let scope = metadata.len();
                metadata.push(format!(
                    "!{scope} = distinct !DILexicalBlockFile(scope: !{}, file: !{}, discriminator: 0)",
                    function.subprogram, file_ids[&path]
                ));
                function.scopes.insert(path, scope);
                scope
            };
            let location = metadata.len();
            metadata.push(format!(
                "!{location} = !DILocation(line: {line_number}, column: {column}, scope: !{scope})"
            ));
            function.current_location = location;
            output_lines.push(format!("{line}, !dbg !{location}"));
            continue;
        }
        let trimmed = line.trim();
        let is_instruction = !trimmed.is_empty()
            && !trimmed.starts_with(';')
            && !trimmed.ends_with(':')
            && trimmed != "}";
        if is_instruction && !trimmed.contains("!dbg") {
            output_lines.push(format!("{line}, !dbg !{}", function.current_location));
        } else {
            output_lines.push(line.clone());
        }
    }

    metadata[globals_id] = format!(
        "!{globals_id} = !{{{}}}",
        global_expressions
            .iter()
            .map(|id| format!("!{id}"))
            .collect::<Vec<_>>()
            .join(", ")
    );

    let mut final_out = output_lines.join("\n");
    final_out.push('\n');
    for entry in metadata {
        final_out.push_str(&entry);
        final_out.push('\n');
    }
    final_out.push_str("!llvm.dbg.cu = !{!0}\n");
    final_out.push_str("!llvm.module.flags = !{!2, !3}\n");
    final_out.push_str("!llvm.ident = !{!4}\n");
    final_out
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
        self.in_process = true;
        self.prepare_goto_labels(body.as_slice(), Vec::new())?;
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
                } else if is_owned_string(global.ty) {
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
            self.handled(module.span, body.as_slice(), false)?;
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
        self.inst("ret void");
        let module = self.module;
        let body = self.take_body();
        Ok(format!(
            "define internal void @run_module_{module}() {{\n{body}}}\n"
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
            let debug_type = self
                .check
                .types
                .get(&param.span)
                .copied()
                .unwrap_or_else(|| {
                    resolve_mode(&param.mode, self.module_modes, module).unwrap_or(Type::IntLiteral)
                });
            self.debug_local(&symbol, &param.name, &debug_type, ty, param.span);
            if *passing == Passing::Loc {
                let pointer = self.temp("process_loc_ptr");
                self.inst(&format!("{} = load ptr, ptr {}", pointer, field));
                let loaded = self.temp("process_loc_value");
                self.inst(&format!("{} = load {}, ptr {}", loaded, ty.text(), pointer));
                self.inst(&format!("store {} {}, ptr {}", ty.text(), loaded, symbol));
                loc_writebacks.push((symbol.clone(), pointer, *ty));
                self.scopes
                    .last_mut()
                    .expect("scope")
                    .insert(param.name.clone(), Local::new(symbol, *ty));
                continue;
            }
            if is_owned_string(*ty) {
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
            self.scopes
                .last_mut()
                .expect("scope")
                .insert(param.name.clone(), Local::new(symbol, *ty));
        }
        self.locals(&process.declarations)?;
        self.prepare_goto_labels(body.as_slice(), Vec::new())?;
        if process.handler.is_some() {
            self.handled(process.span, body.as_slice(), false)?;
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
            sig.symbol,
            self.take_body()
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
                self.scopes
                    .last_mut()
                    .expect("scope")
                    .insert(param.name.clone(), Local::new(symbol, *ty));
                continue;
            }
            let symbol = self.temp(&format!("{}_addr", ident(&param.name)));
            self.inst(&format!("{} = alloca {}", symbol, ty.text()));
            let debug_type = self
                .check
                .types
                .get(&param.span)
                .copied()
                .unwrap_or_else(|| {
                    resolve_mode(&param.mode, self.module_modes, self.module)
                        .unwrap_or(Type::IntLiteral)
                });
            self.debug_local(&symbol, &param.name, &debug_type, ty, param.span);
            if is_owned_string(*ty) {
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
            self.scopes
                .last_mut()
                .expect("scope")
                .insert(param.name.clone(), Local::new(symbol, *ty));
        }
        self.locals(&proc_def.declarations)?;
        let conditions = self.lowered.proc_conditions.get(&proc_def.span).cloned();
        if let Some(pre) = conditions
            .as_ref()
            .and_then(|conditions| conditions.pre.clone())
        {
            self.check_condition(&pre, "PREFAIL", "precondition failed")?;
        }
        self.procedure_post = conditions.and_then(|conditions| conditions.post);
        self.prepare_goto_labels(body.as_slice(), Vec::new())?;
        if proc_def.handler.is_some() {
            self.handled(proc_def.span, body.as_slice(), false)?;
        } else {
            self.stmts(body.as_slice())?;
        }
        if !self.terminated {
            self.check_procedure_post()?;
            self.cleanup_run(&cleanup);
            self.br(&self.return_label.clone());
        }
        self.procedure_post = None;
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
            return_text,
            sig.symbol,
            params,
            self.take_body()
        ))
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
                self.debug_local(&symbol, &var.name, &resolved, &ty, var.span);
                self.inst(&format!("store {} {}, ptr {}", ty.text(), zero(ty), symbol));
                if is_owned_string(ty) {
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
                let needs_defined_flag = var.init.is_none()
                    && matches!(
                        ty,
                        LlvmType::I1
                            | LlvmType::I32
                            | LlvmType::I64
                            | LlvmType::Double
                            | LlvmType::Range { .. }
                            | LlvmType::Struct(_)
                            | LlvmType::Bits
                    );
                if needs_defined_flag {
                    let flag = self.temp("defined");
                    self.inst(&format!("{} = alloca i1", flag));
                    self.inst(&format!("store i1 false, ptr {}", flag));
                    self.defined_flags.insert(symbol.clone(), flag);
                    if let LlvmType::Struct(id) = ty {
                        let mut paths = Vec::new();
                        collect_struct_leaf_paths(id, self.modes, Vec::new(), &mut paths);
                        for path in paths {
                            let field_flag = self.temp("field_defined");
                            self.inst(&format!("{} = alloca i1", field_flag));
                            self.inst(&format!("store i1 false, ptr {}", field_flag));
                            self.field_defined_flags
                                .insert((symbol.clone(), path), field_flag);
                        }
                    }
                }
                self.scopes.last_mut().expect("scope").insert(
                    var.name.clone(),
                    Local::bounded(symbol.clone(), ty, bound_info(&resolved)),
                );
                if let Some(init) = &var.init {
                    let expr = self.lowered.exprs.get(init.value.span()).ok_or_else(|| {
                        "llvm backend: missing local initializer expression".to_owned()
                    })?;
                    if ty.is_array() {
                        self.store_array(&symbol, ty, &expr)?;
                    } else if is_owned_string(ty) {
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

    fn handled(
        &mut self,
        key: crate::lexer::Span,
        body: &[Stmt],
        nested: bool,
    ) -> Result<(), String> {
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
        let mut begin_span = None;
        let begin_block = if body.len() == 1 {
            if let Stmt::Begin {
                declarations,
                actions,
                span,
            } = &body[0]
            {
                begin_span = Some(*span);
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
        self.inst(&format!("{} = call i32 @_setjmp(ptr {})", setjmp, env));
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
        let scope = if nested {
            let mut ops = vec![
                GotoExitOp::HandlerLeave(state.clone()),
                GotoExitOp::Cleanup(mark.clone()),
            ];
            if let Some((_, decl_mark)) = &begin_block {
                ops.push(GotoExitOp::Cleanup(decl_mark.clone()));
            }
            Some(self.goto_scope(Self::format_goto_key("handled", key, None), ops))
        } else if let Some(span) = begin_span {
            let decl_mark = begin_block
                .as_ref()
                .map(|(_, mark)| mark.clone())
                .expect("begin block mark");
            Some(self.goto_scope(
                Self::format_goto_key("begin", span, None),
                vec![GotoExitOp::Cleanup(decl_mark)],
            ))
        } else {
            None
        };
        let result = if let Some(scope) = scope {
            self.in_goto_scope(scope, |this| {
                if let Some((actions, _)) = &begin_block {
                    this.stmts(actions)
                } else {
                    this.stmts(body)
                }
            })
        } else if let Some((actions, _)) = &begin_block {
            self.stmts(actions)
        } else {
            self.stmts(body)
        };
        result?;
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
            .position(|alternative| alternative.exceptions.is_empty());
        if let Some(index) = catch_all {
            let alternative = &handler.alternatives[index];
            let key = Self::format_goto_key("handled_alt", key, Some(index));
            let scope = self.goto_scope(key, Vec::new());
            let result = self.in_goto_scope(scope, |this| this.stmts(&alternative.actions));
            result?;
            if !self.terminated {
                self.br(&end);
            }
        } else {
            for (index, alternative) in handler.alternatives.iter().enumerate() {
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
                let key = Self::format_goto_key("handled_alt", key, Some(index));
                let scope = self.goto_scope(key, Vec::new());
                let result = self.in_goto_scope(scope, |this| this.stmts(&alternative.actions));
                result?;
                if !self.terminated {
                    self.br(&end);
                }
                self.start_block(&next);
            }
            if let Some(actions) = &handler.else_actions {
                let key = Self::format_goto_key("handled_else", key, None);
                let scope = self.goto_scope(key, Vec::new());
                let result = self.in_goto_scope(scope, |this| this.stmts(actions));
                result?;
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

    fn stmts(&mut self, stmts: &[Stmt]) -> Result<(), String> {
        let mut first = true;
        for stmt in stmts {
            let labelled = matches!(stmt, Stmt::Labelled { .. });
            let was_terminated = self.terminated;
            if was_terminated && !labelled {
                continue;
            }
            if first {
                first = false;
            } else if !was_terminated && self.in_process {
                self.inst("call void @z_process_yield()");
            }
            let mark = if labelled {
                None
            } else {
                Some(self.cleanup_mark())
            };
            self.stmt(stmt)?;
            if !self.terminated {
                if let Some(mark) = mark {
                    self.cleanup_run(&mark);
                }
            }
        }
        Ok(())
    }

    fn timing_stmt(
        &mut self,
        span: crate::lexer::Span,
        duration: &Node,
        absolute: bool,
        delay: bool,
        body: &[Stmt],
        timeout: &[Stmt],
    ) -> Result<(), String> {
        let duration = self.expr(duration)?;
        let duration = self.convert(duration, LlvmType::I64)?.repr;
        let supervision = self.temp("timeout_id");
        if delay {
            self.inst(&format!(
                "{} = call i64 @z_timeout_push_pending(i64 {})",
                supervision, duration
            ));
        } else {
            let deadline = if absolute {
                duration
            } else {
                let now = self.temp("now");
                self.inst(&format!("{} = call i64 @z_runtime_now()", now));
                let deadline = self.temp("deadline");
                self.inst(&format!("{} = add i64 {}, {}", deadline, now, duration));
                deadline
            };
            self.inst(&format!(
                "{} = call i64 @z_timeout_push(i64 {})",
                supervision, deadline
            ));
        }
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
        self.inst(&format!("{} = call i32 @_setjmp(ptr {})", setjmp, env));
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
        let action_key = Self::format_goto_key("timing_body", span, None);
        let action_scope = self.goto_scope(
            action_key,
            vec![
                GotoExitOp::HandlerLeave(state.clone()),
                GotoExitOp::DeadlinePop(supervision.clone()),
                GotoExitOp::Cleanup(mark.clone()),
            ],
        );
        let result = self.in_goto_scope(action_scope, |this| this.stmts(body));
        result?;
        if !self.terminated {
            self.inst(&format!("call void @z_handler_leave(ptr {})", state));
            self.inst(&format!("call void @z_timeout_pop(i64 {})", supervision));
            self.cleanup_run(&mark);
            self.br(&end);
        }

        self.start_block(&caught);
        self.inst(&format!("call void @z_handler_leave(ptr {})", state));
        self.inst(&format!("call void @z_timeout_pop(i64 {})", supervision));
        let exception = self.temp("timing_exception");
        self.inst(&format!("{} = call ptr @z_exception_current()", exception));
        let timeout_name = self.string_constant("Z200_TIMEOUT");
        let comparison = self.temp("timing_exception_cmp");
        self.inst(&format!(
            "{} = call i32 @strcmp(ptr {}, ptr {})",
            comparison, exception, timeout_name
        ));
        let is_timeout_name = self.temp("timing_is_timeout_name");
        self.inst(&format!(
            "{} = icmp eq i32 {}, 0",
            is_timeout_name, comparison
        ));
        let last_timeout = self.temp("timing_last_timeout");
        self.inst(&format!("{} = call i64 @z_last_timeout_id()", last_timeout));
        let is_timeout_id = self.temp("timing_is_timeout_id");
        self.inst(&format!(
            "{} = icmp eq i64 {}, {}",
            is_timeout_id, last_timeout, supervision
        ));
        let is_timeout = self.temp("timing_is_timeout");
        self.inst(&format!(
            "{} = and i1 {}, {}",
            is_timeout, is_timeout_name, is_timeout_id
        ));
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
        let timeout_mark = self.cleanup_mark();
        let timeout_key = Self::format_goto_key("timing_timeout", span, None);
        let timeout_scope =
            self.goto_scope(timeout_key, vec![GotoExitOp::Cleanup(timeout_mark.clone())]);
        let result = self.in_goto_scope(timeout_scope, |this| this.stmts(timeout));
        result?;
        if !self.terminated {
            self.cleanup_run(&timeout_mark);
            self.br(&end);
        }
        self.start_block(&end);
        Ok(())
    }

    fn case_stmt(
        &mut self,
        span: crate::lexer::Span,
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
        for (index, alternative) in alternatives.iter().enumerate() {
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
            let key = Self::format_goto_key("case_alt", alternative.span, Some(index));
            let scope = self.goto_scope(key, Vec::new());
            let result = self.in_goto_scope(scope, |this| this.stmts(&alternative.body));
            self.scopes.pop();
            result?;
            if !self.terminated {
                self.br(&end);
            }
            self.start_block(&next);
        }
        if let Some(actions) = else_actions {
            self.scopes.push(HashMap::new());
            let key = Self::format_goto_key("case_else", span, None);
            let scope = self.goto_scope(key, Vec::new());
            let result = self.in_goto_scope(scope, |this| this.stmts(actions));
            self.scopes.pop();
            result?;
        }
        if !self.terminated {
            self.br(&end);
        }
        self.start_block(&end);
        Ok(())
    }

    fn variant_label_condition(
        &mut self,
        label: &crate::ast::CaseLabel,
        selector: &Value,
    ) -> Result<Option<String>, String> {
        if matches!(label, crate::ast::CaseLabel::Else) {
            Ok(Some("true".to_owned()))
        } else {
            self.label_condition(label, selector, None)
        }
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
            .map(Local::from_global)
    }

    fn location(&self, name: &str) -> Result<Local, String> {
        self.find_local(name)
            .or_else(|| {
                self.globals
                    .get(&(self.module, name.to_owned()))
                    .map(Local::from_global)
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
        let defined_path = expr_field_path(base).map(|(root, mut path)| {
            path.push(field.to_owned());
            (root, path)
        });
        let (pointer, ty) = match base {
            ir::Expr::Name { name, .. } => {
                self.check_defined_name(name)?;
                let location = self.location(name)?;
                self.check_local_defined(&location.symbol);
                self.field_pointer_checked(location.symbol, location.ty, field)?
            }
            ir::Expr::Field {
                base,
                field: parent,
                ..
            } => {
                let (pointer, ty) = self.field_pointer(base, parent)?;
                self.field_pointer_checked(pointer, ty, field)?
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
                self.field_pointer_checked(pointer, ty, field)?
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
                self.field_pointer_checked(checked, ty, field)?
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
                self.field_pointer_checked(pointer, ty, field)?
            }
            _ => return Err("llvm backend: field base is not supported yet".to_owned()),
        };
        if let Some((root, path)) = defined_path {
            if self
                .undefined_global_fields
                .contains(&(root.clone(), path.clone()))
            {
                let code = self.string_constant("UNDEFINED");
                let message = self.string_constant("undefined value");
                self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
            }
            self.check_field_defined(&root, &path);
        }
        Ok((pointer, ty))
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

    fn do_loop(
        &mut self,
        span: crate::lexer::Span,
        control: &DoControlIr,
        body: &[Stmt],
    ) -> Result<(), String> {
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
                let key = Self::format_goto_key("do", span, None);
                let scope = self.goto_scope(key, vec![GotoExitOp::Cleanup(loop_mark.clone())]);
                let result = self.in_goto_scope(scope, |this| this.stmts(body));
                self.scopes.pop();
                result?;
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
                let key = Self::format_goto_key("do", span, None);
                let scope = self.goto_scope(key, vec![GotoExitOp::Cleanup(loop_mark.clone())]);
                let result = self.in_goto_scope(scope, |this| this.stmts(body));
                self.scopes.pop();
                result?;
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
                let previous = self
                    .scopes
                    .last_mut()
                    .expect("scope")
                    .insert(counter.clone(), Local::new(symbol.clone(), LlvmType::I64));
                self.scopes.push(HashMap::new());
                let key = Self::format_goto_key("do", span, None);
                let scope = self.goto_scope(key, vec![GotoExitOp::Cleanup(loop_mark.clone())]);
                let result = self.in_goto_scope(scope, |this| this.stmts(body));
                self.scopes.pop();
                result?;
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
            LlvmType::Ptr | LlvmType::Bits => {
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
            ArrayElement::Ptr | ArrayElement::Bits => {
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
                        "{} = call i32 @{}(ptr {}, ptr {})",
                        comparison, function, left.repr, right.repr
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
                "{} = call ptr @{}(ptr {}, ptr {})",
                tmp, function, left.repr, right.repr
            ));
            return Ok(self.own_bits(tmp));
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
        if is_owned_string(ty) {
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

    fn dynamic_mode_bound(
        &mut self,
        origin: Type,
        bound: &Node,
        span: crate::lexer::Span,
    ) -> Result<Value, String> {
        let raw = self.expr(bound)?;
        let value = self.convert(raw, LlvmType::I64)?;
        let (low, high) = match origin {
            Type::Array(array) => (
                i64::try_from(array.low).map_err(|_| {
                    "llvm backend: array mode lower bound does not fit i64".to_owned()
                })?,
                i64::try_from(array.high).map_err(|_| {
                    "llvm backend: array mode upper bound does not fit i64".to_owned()
                })?,
            ),
            Type::BoundedString { length, .. } | Type::WBoundedString { length, .. } => (
                0,
                i64::try_from(length)
                    .map_err(|_| "llvm backend: string mode length does not fit i64".to_owned())?,
            ),
            Type::BoundedBits { length, .. } => (
                0,
                i64::try_from(length).map_err(|_| {
                    "llvm backend: bit string mode length does not fit i64".to_owned()
                })?,
            ),
            Type::String | Type::WString | Type::Bits => (0, i64::MAX),
            other => {
                return Err(format!(
                    "llvm backend: mode `{}` is not parameterizable",
                    other.describe()
                ))
            }
        };
        let _ = span;
        let checked = self.temp("mode_bound");
        self.inst(&format!(
            "{} = call i64 @z_check_range(i64 {}, i64 {}, i64 {})",
            checked, value.repr, low, high
        ));
        Ok(Value {
            repr: checked,
            ty: LlvmType::I64,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_variant_size_items(
        &mut self,
        variant: &crate::modes::VariantMode,
        item_index: usize,
        selected: &mut Vec<Type>,
        tag_values: &[Value],
        parameter_cursor: usize,
        result: &str,
        end: &str,
    ) -> Result<(), String> {
        let mut index = item_index;
        while index < variant.items.len() {
            match &variant.items[index] {
                crate::modes::VariantItem::Fixed(info) => {
                    selected.push(info.ty);
                    index += 1;
                }
                crate::modes::VariantItem::Variant(occurrence_index) => {
                    let occurrence = &variant.occurrences[*occurrence_index];
                    let tagless = occurrence.tags.is_empty();
                    let class_count = if tagless {
                        occurrence
                            .alternatives
                            .first()
                            .map(|alternative| alternative.labels.len())
                            .unwrap_or(0)
                    } else {
                        0
                    };
                    let next_cursor = if tagless {
                        parameter_cursor + class_count
                    } else {
                        parameter_cursor
                    };
                    let mut alt_index = 0;
                    while alt_index < occurrence.alternatives.len() {
                        let alternative = &occurrence.alternatives[alt_index];
                        let mut groups = Vec::new();
                        if tagless {
                            for position in 0..class_count {
                                let selector = tag_values
                                    .get(parameter_cursor + position)
                                    .ok_or_else(|| {
                                        "llvm backend: missing tag-less mode argument value"
                                            .to_owned()
                                    })?;
                                let labels = alternative.labels.get(position).ok_or_else(|| {
                                    "llvm backend: variant alternative has too few label lists"
                                        .to_owned()
                                })?;
                                let mut conditions = Vec::new();
                                for label in labels {
                                    if let Some(condition) =
                                        self.variant_label_condition(label, selector)?
                                    {
                                        conditions.push(condition);
                                    }
                                }
                                if conditions.is_empty() {
                                    groups.push("false".to_owned());
                                } else {
                                    groups.push(self.or_conditions(conditions));
                                }
                            }
                        } else {
                            for (position, tag_name) in occurrence.tags.iter().enumerate() {
                                let Some(tag_index) = variant
                                    .tag_fields
                                    .iter()
                                    .position(|field| &field.name == tag_name)
                                else {
                                    return Err(format!(
                                        "llvm backend: unknown variant tag `{tag_name}`"
                                    ));
                                };
                                let selector = &tag_values[tag_index];
                                let labels = alternative.labels.get(position).ok_or_else(|| {
                                    "llvm backend: variant alternative has too few label lists"
                                        .to_owned()
                                })?;
                                let mut conditions = Vec::new();
                                for label in labels {
                                    if let Some(condition) =
                                        self.variant_label_condition(label, selector)?
                                    {
                                        conditions.push(condition);
                                    }
                                }
                                if conditions.is_empty() {
                                    groups.push("false".to_owned());
                                } else {
                                    groups.push(self.or_conditions(conditions));
                                }
                            }
                        }
                        let condition = if groups.is_empty() {
                            "false".to_owned()
                        } else {
                            self.and_conditions(groups)
                        };
                        let body = self.new_label("variant_size_alt");
                        let next = self.new_label("variant_size_next");
                        self.inst(&format!(
                            "br i1 {}, label %{}, label %{}",
                            condition, body, next
                        ));
                        self.terminated = true;
                        self.start_block(&body);
                        let mut branch_selected = selected.clone();
                        branch_selected.extend(alternative.fields.iter().map(|field| field.ty));
                        self.emit_variant_size_items(
                            variant,
                            index + 1,
                            &mut branch_selected,
                            tag_values,
                            next_cursor,
                            result,
                            end,
                        )?;
                        self.start_block(&next);
                        alt_index += 1;
                    }
                    if occurrence.else_present {
                        let mut branch_selected = selected.clone();
                        branch_selected.extend(occurrence.else_fields.iter().map(|field| field.ty));
                        return self.emit_variant_size_items(
                            variant,
                            index + 1,
                            &mut branch_selected,
                            tag_values,
                            next_cursor,
                            result,
                            end,
                        );
                    }
                    let code = self.string_constant("TAGFAIL");
                    let message = self.string_constant("no variant alternative matches");
                    self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
                    self.inst("unreachable");
                    self.terminated = true;
                    return Ok(());
                }
            }
        }
        let (size, _) = crate::modes::layout_struct_size(selected.iter().copied(), self.modes)
            .ok_or_else(|| "llvm backend: cannot compute variant structure layout".to_owned())?;
        self.inst(&format!("store i64 {size}, ptr {result}"));
        self.br(end);
        Ok(())
    }

    fn dynamic_variant_struct_size(
        &mut self,
        id: crate::types::ModeId,
        bounds: &[Node],
        _span: crate::lexer::Span,
    ) -> Result<Value, String> {
        let variant = self
            .modes
            .get(id)
            .variant
            .clone()
            .ok_or_else(|| "llvm backend: missing variant mode".to_owned())?;
        let expected_count = variant.parameter_count().ok_or_else(|| {
            "llvm backend: variant structure mode is not parameterizable".to_owned()
        })?;
        if expected_count != bounds.len() {
            return Err(format!(
                "llvm backend: variant structure mode expects {expected_count} value(s), found {}",
                bounds.len()
            ));
        }
        let mut tag_values = Vec::with_capacity(bounds.len());
        if variant.tag_fields.is_empty() {
            for bound in bounds {
                tag_values.push(self.expr(bound)?);
            }
        } else {
            for (bound, tag) in bounds.iter().zip(&variant.tag_fields) {
                let value = self.expr(bound)?;
                let target_ty = match tag.ty {
                    Type::Bool => LlvmType::I1,
                    Type::Char | Type::WChar => LlvmType::I32,
                    _ => LlvmType::I64,
                };
                let value = self.convert(value, target_ty)?;
                let value = self.check_int_type(&tag.ty, value)?;
                tag_values.push(value);
            }
        }
        let result = self.temp("variant_size");
        self.inst(&format!("{} = alloca i64", result));
        let end = self.new_label("variant_size_end");
        let mut selected = Vec::new();
        self.emit_variant_size_items(&variant, 0, &mut selected, &tag_values, 0, &result, &end)?;
        self.start_block(&end);
        let size = self.temp("variant_size_value");
        self.inst(&format!("{} = load i64, ptr {}", size, result));
        Ok(Value {
            repr: size,
            ty: LlvmType::I64,
        })
    }

    fn variant_field_present_condition(
        &mut self,
        pointer: &str,
        ty: LlvmType,
        field: &str,
    ) -> Result<Option<String>, String> {
        let LlvmType::Struct(id) = ty else {
            return Ok(None);
        };
        let mode = self.modes.get(id);
        let Some(variant) = mode.variant.clone() else {
            return Ok(None);
        };
        let Some(requirement) = variant.field_requirement(field) else {
            return Ok(None);
        };
        let mode_fields = mode.fields.clone();
        let mut tag_values = Vec::with_capacity(variant.tag_fields.len());
        for tag in &variant.tag_fields {
            let Some((index, info)) = mode_fields
                .iter()
                .enumerate()
                .find(|(_, field)| field.name == tag.name)
            else {
                return Err(format!("llvm backend: missing tag field `{}`", tag.name));
            };
            let field_ty = llvm_type(&info.ty, self.modes)?;
            let field_ptr = self.temp("variant_tag_ptr");
            self.inst(&format!(
                "{} = getelementptr %struct.{}, ptr {}, i32 0, i32 {}",
                field_ptr, id.0, pointer, index
            ));
            let loaded = self.temp("variant_tag_value");
            self.inst(&format!(
                "{} = load {}, ptr {}",
                loaded,
                field_ty.text(),
                field_ptr
            ));
            let value_ty = match info.ty {
                Type::Bool => LlvmType::I1,
                Type::Char | Type::WChar => LlvmType::I32,
                _ => LlvmType::I64,
            };
            tag_values.push(Value {
                repr: loaded,
                ty: value_ty,
            });
        }
        let occurrence = &variant.occurrences[requirement.occurrence];
        if occurrence.tags.is_empty() {
            return Ok(None);
        }
        let mut alternative_conditions = Vec::new();
        for alternative in &occurrence.alternatives {
            let mut groups = Vec::new();
            if occurrence.tags.len() != alternative.labels.len() {
                alternative_conditions.push("false".to_owned());
                continue;
            }
            for (position, tag_name) in occurrence.tags.iter().enumerate() {
                let Some(tag_index) = variant
                    .tag_fields
                    .iter()
                    .position(|tag| &tag.name == tag_name)
                else {
                    groups.push("false".to_owned());
                    continue;
                };
                let selector = &tag_values[tag_index];
                let labels = &alternative.labels[position];
                let mut conditions = Vec::new();
                for label in labels {
                    if let Some(condition) = self.variant_label_condition(label, selector)? {
                        conditions.push(condition);
                    }
                }
                if conditions.is_empty() {
                    groups.push("false".to_owned());
                } else {
                    groups.push(self.or_conditions(conditions));
                }
            }
            if groups.is_empty() {
                alternative_conditions.push("false".to_owned());
            } else {
                alternative_conditions.push(self.and_conditions(groups));
            }
        }
        let any_alternative = if alternative_conditions.is_empty() {
            "false".to_owned()
        } else {
            self.or_conditions(alternative_conditions.clone())
        };
        let present = if requirement.is_else {
            if !occurrence.else_present {
                "false".to_owned()
            } else {
                let negated = self.temp("variant_else");
                self.inst(&format!("{} = xor i1 {}, true", negated, any_alternative));
                negated
            }
        } else {
            let index = requirement
                .alternative
                .ok_or_else(|| "llvm backend: missing variant alternative".to_owned())?;
            alternative_conditions
                .get(index)
                .cloned()
                .ok_or_else(|| "llvm backend: variant alternative index out of range".to_owned())?
        };
        Ok(Some(present))
    }

    fn check_variant_field_access(
        &mut self,
        pointer: &str,
        ty: LlvmType,
        field: &str,
    ) -> Result<(), String> {
        let Some(present) = self.variant_field_present_condition(pointer, ty, field)? else {
            return Ok(());
        };
        let ok = self.new_label("variant_field_ok");
        let fail = self.new_label("variant_field_fail");
        self.inst(&format!(
            "br i1 {}, label %{}, label %{}",
            present, ok, fail
        ));
        self.terminated = true;
        self.start_block(&fail);
        let code = self.string_constant("TAGFAIL");
        let message = self.string_constant("variant field is not active");
        self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
        self.inst("unreachable");
        self.terminated = true;
        self.start_block(&ok);
        Ok(())
    }

    fn field_pointer_checked(
        &mut self,
        pointer: String,
        ty: LlvmType,
        field: &str,
    ) -> Result<(String, LlvmType), String> {
        self.check_variant_field_access(&pointer, ty, field)?;
        self.field_pointer_from(pointer, ty, field)
    }

    fn llvm_size_of_type(&mut self, ty: LlvmType) -> Value {
        let pointer = self.temp("size_ptr");
        self.inst(&format!(
            "{} = getelementptr [1 x {}], ptr null, i64 1",
            pointer,
            ty.text()
        ));
        let size = self.temp("size");
        self.inst(&format!("{} = ptrtoint ptr {} to i64", size, pointer));
        Value {
            repr: size,
            ty: LlvmType::I64,
        }
    }

    fn builtin(
        &mut self,
        builtin: crate::builtins::Builtin,
        args: &[Node],
        result_ty: Option<Type>,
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
            Builtin::Abs => {
                let value = self.expr(
                    args.first()
                        .ok_or_else(|| "llvm backend: ABS requires an argument".to_owned())?,
                )?;
                match value.ty {
                    LlvmType::I64 => {
                        let negative = self.temp("abs_negative");
                        self.inst(&format!("{} = icmp slt i64 {}, 0", negative, value.repr));
                        let negated = self.temp("abs_negated");
                        self.inst(&format!("{} = sub i64 0, {}", negated, value.repr));
                        let absolute = self.temp("abs_value");
                        self.inst(&format!(
                            "{} = select i1 {}, i64 {}, i64 {}",
                            absolute, negative, negated, value.repr
                        ));
                        let value = Value {
                            repr: absolute,
                            ty: LlvmType::I64,
                        };
                        match result_ty {
                            Some(Type::Int(kind)) => self.check_int_kind(value, kind),
                            _ => Ok(value),
                        }
                    }
                    LlvmType::Double => {
                        let absolute = self.temp("abs_value");
                        self.inst(&format!(
                            "{} = call double @llvm.fabs.f64(double {})",
                            absolute, value.repr
                        ));
                        Ok(Value {
                            repr: absolute,
                            ty: LlvmType::Double,
                        })
                    }
                    _ => Err("llvm backend: ABS requires a numeric value".to_owned()),
                }
            }
            Builtin::Pred | Builtin::Succ => {
                let value = self
                    .expr(args.first().ok_or_else(|| {
                        "llvm backend: PRED/SUCC require an argument".to_owned()
                    })?)?;
                let delta = if builtin == Builtin::Pred { -1 } else { 1 };
                match value.ty {
                    LlvmType::I64 => {
                        let next = self.temp("pred_succ");
                        self.inst(&format!("{} = add i64 {}, {}", next, value.repr, delta));
                        let value = Value {
                            repr: next,
                            ty: LlvmType::I64,
                        };
                        match result_ty {
                            Some(Type::Int(kind)) => self.check_int_kind(value, kind),
                            _ => Ok(value),
                        }
                    }
                    LlvmType::I32 => {
                        let next = self.temp("pred_succ");
                        self.inst(&format!("{} = add i32 {}, {}", next, value.repr, delta));
                        let widened = self.temp("pred_succ_wide");
                        self.inst(&format!("{} = sext i32 {} to i64", widened, next));
                        let checked = self.temp("pred_succ_checked");
                        self.inst(&format!(
                            "{} = call i64 @z_check_int(i64 {}, i64 0, i64 1114111)",
                            checked, widened
                        ));
                        let narrowed = self.temp("pred_succ_char");
                        self.inst(&format!("{} = trunc i64 {} to i32", narrowed, checked));
                        Ok(Value {
                            repr: narrowed,
                            ty: LlvmType::I32,
                        })
                    }
                    _ => Err("llvm backend: PRED/SUCC require a discrete value".to_owned()),
                }
            }
            Builtin::Num => {
                let value = self.expr(
                    args.first()
                        .ok_or_else(|| "llvm backend: NUM requires an argument".to_owned())?,
                )?;
                match value.ty {
                    LlvmType::I64 => Ok(value),
                    LlvmType::I32 => {
                        let widened = self.temp("num");
                        self.inst(&format!("{} = zext i32 {} to i64", widened, value.repr));
                        Ok(Value {
                            repr: widened,
                            ty: LlvmType::I64,
                        })
                    }
                    LlvmType::I1 => {
                        let widened = self.temp("num");
                        self.inst(&format!("{} = zext i1 {} to i64", widened, value.repr));
                        Ok(Value {
                            repr: widened,
                            ty: LlvmType::I64,
                        })
                    }
                    _ => Err("llvm backend: NUM requires a discrete value".to_owned()),
                }
            }
            Builtin::Card | Builtin::Max | Builtin::Min => {
                let value = self.expr(args.first().ok_or_else(|| {
                    "llvm backend: CARD/MAX/MIN require an argument".to_owned()
                })?)?;
                if value.ty != LlvmType::PowerSet {
                    return Err("llvm backend: CARD/MAX/MIN require a powerset value".to_owned());
                }
                let loaded = self.temp("powerset_value");
                self.inst(&format!("{} = load %ZPowerSet, ptr {}", loaded, value.repr));
                let length = self.temp("powerset_length");
                self.inst(&format!(
                    "{} = extractvalue %ZPowerSet {}, 1",
                    length, loaded
                ));
                if builtin == Builtin::Card {
                    return match result_ty {
                        Some(Type::Int(_)) => {
                            let narrowed = self.temp("powerset_card");
                            self.inst(&format!("{} = trunc i64 {} to i32", narrowed, length));
                            Ok(Value {
                                repr: narrowed,
                                ty: LlvmType::I32,
                            })
                        }
                        _ => Ok(Value {
                            repr: length,
                            ty: LlvmType::I64,
                        }),
                    };
                }
                let empty = self.temp("powerset_empty");
                self.inst(&format!("{} = icmp eq i64 {}, 0", empty, length));
                let fail = self.new_label("powerset_fail");
                let ok = self.new_label("powerset_ok");
                self.inst(&format!("br i1 {}, label %{}, label %{}", empty, fail, ok));
                self.terminated = true;
                self.start_block(&fail);
                let code = self.string_constant("EMPTY");
                let message = self.string_constant("empty powerset");
                self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
                self.inst("unreachable");
                self.terminated = true;
                self.start_block(&ok);
                let items = self.temp("powerset_items");
                self.inst(&format!(
                    "{} = extractvalue %ZPowerSet {}, 0",
                    items, loaded
                ));
                let index = if builtin == Builtin::Max {
                    let index = self.temp("powerset_index");
                    self.inst(&format!("{} = sub i64 {}, 1", index, length));
                    index
                } else {
                    "0".to_owned()
                };
                let pointer = self.temp("powerset_item_ptr");
                self.inst(&format!(
                    "{} = getelementptr i64, ptr {}, i64 {}",
                    pointer, items, index
                ));
                let raw = self.temp("powerset_item");
                self.inst(&format!("{} = load i64, ptr {}", raw, pointer));
                let value = match result_ty {
                    Some(Type::Bool) => {
                        let narrowed = self.temp("powerset_bool");
                        self.inst(&format!("{} = trunc i64 {} to i1", narrowed, raw));
                        Value {
                            repr: narrowed,
                            ty: LlvmType::I1,
                        }
                    }
                    Some(Type::Char | Type::WChar) => {
                        let narrowed = self.temp("powerset_char");
                        self.inst(&format!("{} = trunc i64 {} to i32", narrowed, raw));
                        Value {
                            repr: narrowed,
                            ty: LlvmType::I32,
                        }
                    }
                    _ => Value {
                        repr: raw,
                        ty: LlvmType::I64,
                    },
                };
                Ok(value)
            }
            Builtin::Length => {
                let arg = args
                    .first()
                    .ok_or_else(|| "llvm backend: LENGTH requires an argument".to_owned())?;
                if let ir::Expr::ModeArgument {
                    origin,
                    bounds,
                    span: arg_span,
                } = arg.as_ref()
                {
                    let bound = bounds
                        .first()
                        .ok_or_else(|| "llvm backend: mode argument has no bound".to_owned())?;
                    let checked = self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                    return match origin {
                        Type::String
                        | Type::WString
                        | Type::Bits
                        | Type::BoundedString { .. }
                        | Type::WBoundedString { .. }
                        | Type::BoundedBits { .. } => Ok(checked),
                        other => Err(format!(
                            "llvm backend: LENGTH does not support parameterized {}",
                            other.describe()
                        )),
                    };
                }
                let arg_ty = arg
                    .ty()
                    .ok_or_else(|| "llvm backend: LENGTH argument has no mode".to_owned())?;
                let is_mode = matches!(arg.as_ref(), ir::Expr::ModeValue { .. });
                match arg_ty {
                    Type::Event { length } => {
                        return Ok(Value {
                            repr: length.unwrap_or(0).to_string(),
                            ty: LlvmType::I64,
                        });
                    }
                    Type::Buffer { length, .. } => {
                        return Ok(Value {
                            repr: length.unwrap_or(1).to_string(),
                            ty: LlvmType::I64,
                        });
                    }
                    Type::BoundedString { length, .. }
                    | Type::WBoundedString { length, .. }
                    | Type::BoundedBits { length, .. }
                        if is_mode =>
                    {
                        return Ok(Value {
                            repr: length.to_string(),
                            ty: LlvmType::I64,
                        });
                    }
                    Type::Text { length, .. } if is_mode => {
                        return Ok(Value {
                            repr: length.to_string(),
                            ty: LlvmType::I64,
                        });
                    }
                    _ if is_mode => {
                        return Err("llvm backend: mode has no static LENGTH".to_owned());
                    }
                    _ => {}
                }
                let value = self.expr(arg)?;
                match value.ty {
                    LlvmType::Ptr => {
                        let length = self.temp("length");
                        self.inst(&format!(
                            "{} = call i64 @strlen(ptr {})",
                            length, value.repr
                        ));
                        Ok(Value {
                            repr: length,
                            ty: LlvmType::I64,
                        })
                    }
                    LlvmType::Text { .. } => {
                        let text = self.temp("length_text");
                        self.inst(&format!("{} = load %ZText, ptr {}", text, value.repr));
                        let length = self.temp("length");
                        self.inst(&format!("{} = extractvalue %ZText {}, 2", length, text));
                        Ok(Value {
                            repr: length,
                            ty: LlvmType::I64,
                        })
                    }
                    _ => Err("llvm backend: LENGTH requires a string or text value".to_owned()),
                }
            }
            Builtin::Math(op) => {
                let value = self.expr(args.first().ok_or_else(|| {
                    "llvm backend: math built-in requires an argument".to_owned()
                })?)?;
                if value.ty != LlvmType::Double {
                    return Err(
                        "llvm backend: math built-in requires a floating-point value".to_owned(),
                    );
                }
                let name = match op {
                    crate::builtins::MathFn::Sin => "sin",
                    crate::builtins::MathFn::Cos => "cos",
                    crate::builtins::MathFn::Tan => "tan",
                    crate::builtins::MathFn::ArcSin => "asin",
                    crate::builtins::MathFn::ArcCos => "acos",
                    crate::builtins::MathFn::ArcTan => "atan",
                    crate::builtins::MathFn::Exp => "exp",
                    crate::builtins::MathFn::Ln => "log",
                    crate::builtins::MathFn::Log => "log10",
                    crate::builtins::MathFn::Sqrt => "sqrt",
                };
                let result = self.temp("math");
                self.inst(&format!(
                    "{} = call double @{}(double {})",
                    result, name, value.repr
                ));
                Ok(Value {
                    repr: result,
                    ty: LlvmType::Double,
                })
            }
            Builtin::Size => {
                let arg = args
                    .first()
                    .ok_or_else(|| "llvm backend: SIZE requires an argument".to_owned())?;
                if let ir::Expr::ModeArgument {
                    origin,
                    bounds,
                    span: arg_span,
                } = arg.as_ref()
                {
                    let size = match origin {
                        Type::Array(array) => {
                            let bound = bounds.first().ok_or_else(|| {
                                "llvm backend: mode argument has no bound".to_owned()
                            })?;
                            let checked = self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                            let element_ty = llvm_type(&array.element.ty(), self.modes)?;
                            let element_size = self.llvm_size_of_type(element_ty).repr;
                            let low = i64::try_from(array.low).map_err(|_| {
                                "llvm backend: array mode lower bound does not fit i64".to_owned()
                            })?;
                            let offset = self.temp("mode_count_offset");
                            self.inst(&format!("{} = sub i64 {}, {}", offset, checked.repr, low));
                            let count = self.temp("mode_count");
                            self.inst(&format!("{} = add i64 {}, 1", count, offset));
                            let size = self.temp("mode_array_size");
                            self.inst(&format!("{} = mul i64 {}, {}", size, count, element_size));
                            Value {
                                repr: size,
                                ty: LlvmType::I64,
                            }
                        }
                        Type::String
                        | Type::WString
                        | Type::Bits
                        | Type::BoundedString { .. }
                        | Type::WBoundedString { .. }
                        | Type::BoundedBits { .. } => {
                            let bound = bounds.first().ok_or_else(|| {
                                "llvm backend: mode argument has no bound".to_owned()
                            })?;
                            let _ = self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                            let llvm_ty = llvm_type(origin, self.modes)?;
                            self.llvm_size_of_type(llvm_ty)
                        }
                        Type::Struct(id) => {
                            self.dynamic_variant_struct_size(*id, bounds, *arg_span)?
                        }
                        other => {
                            return Err(format!(
                                "llvm backend: SIZE does not support parameterized {}",
                                other.describe()
                            ))
                        }
                    };
                    return Ok(size);
                }
                let ty = arg
                    .ty()
                    .ok_or_else(|| "llvm backend: SIZE argument has no mode".to_owned())?;
                if matches!(ty, Type::Struct(id) if self.modes.get(id).variant.is_some()) {
                    let size = crate::modes::layout_type_size(ty, self.modes)
                        .ok_or_else(|| "llvm backend: cannot size variant structure".to_owned())?;
                    return Ok(Value {
                        repr: size.to_string(),
                        ty: LlvmType::I64,
                    });
                }
                let llvm_ty = llvm_type(&ty, self.modes)?;
                Ok(self.llvm_size_of_type(llvm_ty))
            }
            Builtin::Upper | Builtin::Lower => {
                let arg = args
                    .first()
                    .ok_or_else(|| "llvm backend: UPPER/LOWER requires an argument".to_owned())?;
                if let ir::Expr::ModeArgument {
                    origin,
                    bounds,
                    span: arg_span,
                } = arg.as_ref()
                {
                    let bound = bounds
                        .first()
                        .ok_or_else(|| "llvm backend: mode argument has no bound".to_owned())?;
                    let checked = self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                    let upper = builtin == Builtin::Upper;
                    let repr = match origin {
                        Type::Array(array) => {
                            if upper {
                                checked.repr
                            } else {
                                array.low.to_string()
                            }
                        }
                        Type::String
                        | Type::WString
                        | Type::Bits
                        | Type::BoundedString { .. }
                        | Type::WBoundedString { .. }
                        | Type::BoundedBits { .. } => {
                            if upper {
                                checked.repr
                            } else {
                                "1".to_owned()
                            }
                        }
                        other => {
                            return Err(format!(
                                "llvm backend: UPPER/LOWER does not support parameterized {}",
                                other.describe()
                            ))
                        }
                    };
                    return Ok(Value {
                        repr,
                        ty: LlvmType::I64,
                    });
                }
                let ty = arg
                    .ty()
                    .ok_or_else(|| "llvm backend: UPPER/LOWER argument has no mode".to_owned())?;
                let upper = builtin == Builtin::Upper;
                let (repr, result_ty) = match ty {
                    Type::Int(kind) => {
                        let (low, high) = self
                            .int_kind_bounds(kind)
                            .ok_or_else(|| "llvm backend: missing integer bounds".to_owned())?;
                        ((if upper { high } else { low }).to_string(), LlvmType::I64)
                    }
                    Type::Range { low, high } => {
                        let value = if upper { high } else { low };
                        let value = i64::try_from(value)
                            .map_err(|_| "llvm backend: range bound does not fit i64".to_owned())?;
                        (value.to_string(), LlvmType::I64)
                    }
                    Type::IntLiteral => {
                        let (low, high) = self
                            .int_kind_bounds(crate::types::IntKind::Long)
                            .ok_or_else(|| "llvm backend: missing integer bounds".to_owned())?;
                        ((if upper { high } else { low }).to_string(), LlvmType::I64)
                    }
                    Type::Float => (
                        format!("{:.17e}", if upper { f64::MAX } else { f64::MIN }),
                        LlvmType::Double,
                    ),
                    Type::Char => (
                        (if upper { 1_114_111 } else { 0 }).to_string(),
                        LlvmType::I32,
                    ),
                    Type::WChar => ((if upper { 65_535 } else { 0 }).to_string(), LlvmType::I32),
                    Type::BoundedString { length, .. }
                    | Type::WBoundedString { length, .. }
                    | Type::BoundedBits { length, .. } => {
                        ((if upper { length } else { 1 }).to_string(), LlvmType::I64)
                    }
                    Type::Array(array) => (
                        (if upper { array.high } else { array.low }).to_string(),
                        LlvmType::I64,
                    ),
                    Type::MultiArray(array) => {
                        let dim = array.dimensions()[0];
                        (
                            (if upper { dim.high } else { dim.low }).to_string(),
                            LlvmType::I64,
                        )
                    }
                    Type::Text {
                        indexed: true,
                        index: Some(dim),
                        ..
                    } => (
                        (if upper { dim.high } else { dim.low }).to_string(),
                        LlvmType::I64,
                    ),
                    Type::Access(crate::types::AccessType {
                        indexed: true,
                        index: Some(dim),
                        ..
                    }) => (
                        (if upper { dim.high } else { dim.low }).to_string(),
                        LlvmType::I64,
                    ),
                    other => {
                        return Err(format!(
                            "llvm backend: UPPER/LOWER does not support {}",
                            other.describe()
                        ))
                    }
                };
                Ok(Value {
                    repr,
                    ty: result_ty,
                })
            }
            Builtin::Eoln => {
                let arg = args
                    .first()
                    .ok_or_else(|| "llvm backend: EOLN requires an argument".to_owned())?;
                let value = self.expr(arg)?;
                if !matches!(value.ty, LlvmType::Text { .. }) {
                    return Err("llvm backend: EOLN requires a text location".to_owned());
                }
                let text = self.temp("eoln_text");
                self.inst(&format!("{} = load %ZText, ptr {}", text, value.repr));
                let length = self.temp("eoln_length");
                self.inst(&format!("{} = extractvalue %ZText {}, 2", length, text));
                let index = self.temp("eoln_index");
                self.inst(&format!("{} = extractvalue %ZText {}, 3", index, text));
                let at_end = self.temp("eoln");
                self.inst(&format!("{} = icmp eq i64 {}, {}", at_end, index, length));
                Ok(Value {
                    repr: at_end,
                    ty: LlvmType::I1,
                })
            }
            Builtin::Wait => {
                self.inst("call void @z_wait_deadline()");
                Ok(Value {
                    repr: "0".to_owned(),
                    ty: LlvmType::I64,
                })
            }
            Builtin::Expired => {
                self.inst("call void @z_expired()");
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

    fn debug_local(
        &mut self,
        symbol: &str,
        name: &str,
        ty: &Type,
        llvm_ty: &LlvmType,
        span: crate::lexer::Span,
    ) {
        if !llvm_debug_enabled() {
            return;
        }
        let line = self
            .source_map
            .get(span.source)
            .map(|file| crate::lexer::line_col(&file.text, span.start).0)
            .unwrap_or(1);
        if let Type::MultiArray(array) = ty {
            if let LlvmType::Array(element, _) = llvm_ty {
                if let Some(descriptor) = debug_element_descriptor(*element) {
                    let dims = array
                        .dimensions()
                        .iter()
                        .map(|dim| dim.length().max(0) as usize)
                        .map(|length| length.to_string())
                        .collect::<Vec<_>>()
                        .join(",");
                    self.entry_allocas.push_str(&format!(
                        "  ; z200c-var-multiarray {} {} {} {} {}\n",
                        symbol, name, dims, descriptor, line
                    ));
                    return;
                }
            }
        }
        if let Some((type_name, size, encoding)) = debug_scalar_type(ty, self.profile) {
            self.entry_allocas.push_str(&format!(
                "  ; z200c-var {} {} {} {} {} {}\n",
                symbol, name, type_name, size, encoding, line
            ));
            return;
        }
        if let LlvmType::Array(element, length) = llvm_ty {
            if let ArrayElement::Struct(id) = element {
                self.entry_allocas.push_str(&format!(
                    "  ; z200c-var-array-struct {} {} {} {} {}\n",
                    symbol, name, id.0, length, line
                ));
            } else if let Some((type_name, size, encoding)) = debug_array_element(*element) {
                self.entry_allocas.push_str(&format!(
                    "  ; z200c-var-array {} {} {} {} {} {} {}\n",
                    symbol, name, type_name, size, encoding, length, line
                ));
            }
        } else if let LlvmType::Struct(id) = llvm_ty {
            self.entry_allocas.push_str(&format!(
                "  ; z200c-var-struct {} {} {} {}\n",
                symbol, name, id.0, line
            ));
        } else if let LlvmType::Moreta(id) = llvm_ty {
            if debug_moreta_fields(*id, self.modes, self.profile).is_some() {
                self.entry_allocas.push_str(&format!(
                    "  ; z200c-var-struct {} {} {} {}\n",
                    symbol,
                    name,
                    debug_moreta_id(*id),
                    line
                ));
            } else if let Some(type_name) = debug_opaque_type(llvm_ty) {
                self.entry_allocas.push_str(&format!(
                    "  ; z200c-var-opaque {} {} {} {}\n",
                    symbol, name, type_name, line
                ));
            }
        } else if let Some(type_name) = debug_opaque_type(llvm_ty) {
            self.entry_allocas.push_str(&format!(
                "  ; z200c-var-opaque {} {} {} {}\n",
                symbol, name, type_name, line
            ));
        }
    }

    fn emit_location(&mut self, span: crate::lexer::Span) {
        let Some(file) = self.source_map.get(span.source) else {
            return;
        };
        let file_symbol = if let Some(symbol) = self.source_files.get(&span.source) {
            symbol.clone()
        } else {
            let symbol = self.string_constant(&file.path.display().to_string());
            self.source_files.insert(span.source, symbol.clone());
            symbol
        };
        let (line, column) = crate::lexer::line_col(&file.text, span.start);
        self.inst(&format!(
            "call void @z_set_location(ptr {}, i64 {}, i64 {})",
            file_symbol, line, column
        ));
    }

    fn mark_defined_name(&mut self, name: &str) {
        let Some(local) = self.find_local(name) else {
            if let Some(flag) = self
                .global_defined_flags
                .get(&(self.module, name.to_owned()))
                .cloned()
            {
                self.inst(&format!("store i1 true, ptr {}", flag));
            }
            let flags = self
                .global_field_defined_flags
                .iter()
                .filter(|((module, root, _), _)| *module == self.module && root == name)
                .map(|(_, flag)| flag.clone())
                .collect::<Vec<_>>();
            for flag in flags {
                self.inst(&format!("store i1 true, ptr {}", flag));
            }
            return;
        };
        let symbol = local.symbol.clone();
        if let Some(flag) = self.defined_flags.get(&symbol).cloned() {
            self.inst(&format!("store i1 true, ptr {}", flag));
        }
        let flags = self
            .field_defined_flags
            .iter()
            .filter(|((root, _), _)| root == &symbol)
            .map(|(_, flag)| flag.clone())
            .collect::<Vec<_>>();
        for flag in flags {
            self.inst(&format!("store i1 true, ptr {}", flag));
        }
    }

    fn mark_field_defined(&mut self, name: &str, path: &[String]) {
        let Some(local) = self.find_local(name) else {
            if let Some(flag) = self
                .global_defined_flags
                .get(&(self.module, name.to_owned()))
                .cloned()
            {
                self.inst(&format!("store i1 true, ptr {}", flag));
            }
            let flags = self
                .global_field_defined_flags
                .iter()
                .filter(|((module, root, field_path), _)| {
                    *module == self.module && root == name && field_path.starts_with(path)
                })
                .map(|(_, flag)| flag.clone())
                .collect::<Vec<_>>();
            for flag in flags {
                self.inst(&format!("store i1 true, ptr {}", flag));
            }
            return;
        };
        let symbol = local.symbol.clone();
        if let Some(flag) = self.defined_flags.get(&symbol).cloned() {
            self.inst(&format!("store i1 true, ptr {}", flag));
        }
        let flags = self
            .field_defined_flags
            .iter()
            .filter(|((root, field_path), _)| root == &symbol && field_path.starts_with(path))
            .map(|(_, flag)| flag.clone())
            .collect::<Vec<_>>();
        for flag in flags {
            self.inst(&format!("store i1 true, ptr {}", flag));
        }
    }

    fn check_flag(&mut self, flag: String) {
        let value = self.temp("defined_check");
        self.inst(&format!("{} = load i1, ptr {}", value, flag));
        let ok = self.new_label("defined_ok");
        let fail = self.new_label("defined_fail");
        self.inst(&format!("br i1 {}, label %{}, label %{}", value, ok, fail));
        self.terminated = true;
        self.start_block(&fail);
        let code = self.string_constant("UNDEFINED");
        let message = self.string_constant("undefined value");
        self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
        self.inst("unreachable");
        self.start_block(&ok);
        self.terminated = false;
    }

    fn check_local_defined(&mut self, symbol: &str) {
        if let Some(flag) = self.defined_flags.get(symbol).cloned() {
            self.check_flag(flag);
        }
    }

    fn check_field_defined(&mut self, name: &str, path: &[String]) {
        if let Some(local) = self.find_local(name) {
            if let Some(flag) = self
                .field_defined_flags
                .get(&(local.symbol.clone(), path.to_vec()))
                .cloned()
            {
                self.check_flag(flag);
                return;
            }
        }
        if let Some(flag) = self
            .global_field_defined_flags
            .get(&(self.module, name.to_owned(), path.to_vec()))
            .cloned()
        {
            self.check_flag(flag);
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
                .map(Local::from_global)
        });
        if let Some(local) = local {
            self.check_defined_name(name)?;
            if !matches!(local.ty, LlvmType::Struct(_)) {
                self.check_local_defined(&local.symbol);
            }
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
                    .map(Local::from_global)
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
                self.inst(&format!(
                    "call void @z_check_bounded_bits(ptr {}, i64 {}, i32 {})",
                    value.repr,
                    bound.length,
                    i32::from(bound.varying)
                ));
            }
        }
        Ok(())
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
        llvm_type_owns(ty, self.modes)
    }

    fn array_element_owns(&self, element: ArrayElement) -> Result<bool, String> {
        array_element_owns(element, self.modes)
    }

    fn struct_value_pointer(&mut self, value: Value, ty: LlvmType) -> Result<String, String> {
        let slot = self.temp("struct_value");
        self.inst(&format!("{} = alloca {}", slot, ty.text()));
        self.inst(&format!("store {} {}, ptr {}", ty.text(), value.repr, slot));
        Ok(slot)
    }

    fn record_extended_encode(
        &mut self,
        value_ptr: &str,
        _llvm_ty: LlvmType,
        ty: Type,
        buffer: &str,
    ) -> Result<(), String> {
        match ty {
            Type::Int(_) | Type::IntLiteral | Type::Range { .. } | Type::Set(_) => {
                let value = self.temp("record_i64");
                self.inst(&format!("{} = load i64, ptr {}", value, value_ptr));
                self.inst(&format!(
                    "call void @z_record_buffer_i64(ptr {}, i64 {})",
                    buffer, value
                ));
            }
            Type::Float => {
                let value = self.temp("record_f64");
                self.inst(&format!("{} = load double, ptr {}", value, value_ptr));
                self.inst(&format!(
                    "call void @z_record_buffer_f64(ptr {}, double {})",
                    buffer, value
                ));
            }
            Type::Bool => {
                let value = self.temp("record_bool");
                let extended = self.temp("record_bool_i32");
                self.inst(&format!("{} = load i1, ptr {}", value, value_ptr));
                self.inst(&format!("{} = zext i1 {} to i32", extended, value));
                self.inst(&format!(
                    "call void @z_record_buffer_u8(ptr {}, i32 {})",
                    buffer, extended
                ));
            }
            Type::Char | Type::WChar => {
                let value = self.temp("record_char");
                self.inst(&format!("{} = load i32, ptr {}", value, value_ptr));
                self.inst(&format!(
                    "call void @z_record_buffer_i32(ptr {}, i32 {})",
                    buffer, value
                ));
            }
            Type::String
            | Type::BoundedString { .. }
            | Type::WString
            | Type::WBoundedString { .. }
            | Type::Bits
            | Type::BoundedBits { .. } => {
                let value = self.temp("record_string");
                self.inst(&format!("{} = load ptr, ptr {}", value, value_ptr));
                self.inst(&format!(
                    "call void @z_record_buffer_string(ptr {}, ptr {})",
                    buffer, value
                ));
            }
            Type::PowerSet(_) => {
                self.inst(&format!(
                    "call void @z_record_buffer_powerset(ptr {}, ptr {})",
                    buffer, value_ptr
                ));
            }
            Type::Ptr => {
                let value = self.temp("record_ptr");
                self.inst(&format!("{} = load ptr, ptr {}", value, value_ptr));
                self.inst(&format!(
                    "call void @z_record_buffer_ptr(ptr {}, ptr {})",
                    buffer, value
                ));
            }
            Type::Ref(target) | Type::Row(target) => {
                let value = self.temp("record_ref");
                self.inst(&format!("{} = load ptr, ptr {}", value, value_ptr));
                let is_null = self.temp("record_ref_null");
                self.inst(&format!("{} = icmp eq ptr {}, null", is_null, value));
                let some_label = self.new_label("record_ref_some");
                let end_label = self.new_label("record_ref_end");
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    is_null, end_label, some_label
                ));
                self.inst(&format!(
                    "call void @z_record_buffer_u8(ptr {}, i32 0)",
                    buffer
                ));
                self.inst(&format!("br label %{}", end_label));
                self.start_block(&some_label);
                self.inst(&format!(
                    "call void @z_record_buffer_u8(ptr {}, i32 1)",
                    buffer
                ));
                let target_ty = llvm_type(&target.ty(), self.modes)?;
                self.record_extended_encode(&value, target_ty, target.ty(), buffer)?;
                self.inst(&format!("br label %{}", end_label));
                self.start_block(&end_label);
            }
            Type::Moreta(id) => {
                let components = moreta_var_components(id, self.modes);
                for (name, component_ty) in components {
                    let (component_ptr, component_llvm) =
                        self.field_pointer_from(value_ptr.to_owned(), LlvmType::Moreta(id), &name)?;
                    self.record_extended_encode(
                        &component_ptr,
                        component_llvm,
                        component_ty,
                        buffer,
                    )?;
                }
            }
            Type::Struct(id) => {
                let fields = self
                    .modes
                    .get(id)
                    .fields
                    .iter()
                    .map(|field| field.name.clone())
                    .collect::<Vec<_>>();
                for name in fields {
                    let (field_ptr, field_ty) =
                        self.field_pointer_from(value_ptr.to_owned(), LlvmType::Struct(id), &name)?;
                    let field = self
                        .modes
                        .get(id)
                        .fields
                        .iter()
                        .find(|field| field.name == name)
                        .ok_or_else(|| format!("llvm backend: unknown field `{name}`"))?
                        .ty;
                    self.record_extended_encode(&field_ptr, field_ty, field, buffer)?;
                }
            }
            Type::Array(array) => {
                let len = (array.high - array.low + 1).max(0) as usize;
                let element_ty = array.element.ty();
                let element_llvm = llvm_type(&element_ty, self.modes)?;
                for index in 0..len {
                    let element_ptr = self.temp("record_array_element");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        element_ptr,
                        len,
                        element_llvm.text(),
                        value_ptr,
                        index
                    ));
                    self.record_extended_encode(&element_ptr, element_llvm, element_ty, buffer)?;
                }
            }
            Type::MultiArray(array) => {
                let len = array.total_len().max(0) as usize;
                let element_ty = array.element.ty();
                let element_llvm = llvm_type(&element_ty, self.modes)?;
                for index in 0..len {
                    let element_ptr = self.temp("record_array_element");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        element_ptr,
                        len,
                        element_llvm.text(),
                        value_ptr,
                        index
                    ));
                    self.record_extended_encode(&element_ptr, element_llvm, element_ty, buffer)?;
                }
            }
            other => {
                return Err(format!(
                    "llvm backend: unsupported record mode `{}`",
                    other.describe()
                ))
            }
        }
        Ok(())
    }

    fn record_extended_decode(
        &mut self,
        reader: &str,
        destination: &str,
        _llvm_ty: LlvmType,
        ty: Type,
    ) -> Result<(), String> {
        match ty {
            Type::Int(_) | Type::IntLiteral | Type::Range { .. } | Type::Set(_) => {
                let value = self.temp("record_i64");
                self.inst(&format!(
                    "{} = call i64 @z_record_reader_i64(ptr {})",
                    value, reader
                ));
                self.inst(&format!("store i64 {}, ptr {}", value, destination));
            }
            Type::Float => {
                let value = self.temp("record_f64");
                self.inst(&format!(
                    "{} = call double @z_record_reader_f64(ptr {})",
                    value, reader
                ));
                self.inst(&format!("store double {}, ptr {}", value, destination));
            }
            Type::Bool => {
                let raw = self.temp("record_bool_raw");
                let value = self.temp("record_bool");
                self.inst(&format!(
                    "{} = call i32 @z_record_reader_u8(ptr {})",
                    raw, reader
                ));
                self.inst(&format!("{} = trunc i32 {} to i1", value, raw));
                self.inst(&format!("store i1 {}, ptr {}", value, destination));
            }
            Type::Char | Type::WChar => {
                let value = self.temp("record_char");
                self.inst(&format!(
                    "{} = call i32 @z_record_reader_i32(ptr {})",
                    value, reader
                ));
                self.inst(&format!("store i32 {}, ptr {}", value, destination));
            }
            Type::String
            | Type::BoundedString { .. }
            | Type::WString
            | Type::WBoundedString { .. }
            | Type::Bits
            | Type::BoundedBits { .. } => {
                self.inst(&format!(
                    "call void @z_record_reader_string(ptr {}, ptr {})",
                    reader, destination
                ));
                match ty {
                    Type::BoundedString { length, varying }
                    | Type::WBoundedString { length, varying } => {
                        let value = self.temp("record_string_value");
                        self.inst(&format!("{} = load ptr, ptr {}", value, destination));
                        let wide = matches!(ty, Type::WBoundedString { .. });
                        self.inst(&format!(
                            "call void @z_check_bounded_string(ptr {}, i64 {}, i32 {}, i32 {})",
                            value,
                            length,
                            i32::from(wide),
                            i32::from(varying)
                        ));
                    }
                    Type::BoundedBits { length, varying } => {
                        let value = self.temp("record_bits_value");
                        self.inst(&format!("{} = load ptr, ptr {}", value, destination));
                        self.inst(&format!(
                            "call void @z_check_bounded_bits(ptr {}, i64 {}, i32 {})",
                            value,
                            length,
                            i32::from(varying)
                        ));
                    }
                    _ => {}
                }
            }
            Type::PowerSet(_) => {
                self.inst(&format!(
                    "call void @z_record_reader_powerset(ptr {}, ptr {})",
                    reader, destination
                ));
            }
            Type::Ptr => {
                let value = self.temp("record_ptr");
                self.inst(&format!(
                    "{} = call ptr @z_record_reader_ptr(ptr {})",
                    value, reader
                ));
                self.inst(&format!("store ptr {}, ptr {}", value, destination));
            }
            Type::Ref(target) | Type::Row(target) => {
                let tag = self.temp("record_ref_tag");
                self.inst(&format!(
                    "{} = call i32 @z_record_reader_u8(ptr {})",
                    tag, reader
                ));
                let is_null = self.temp("record_ref_is_null");
                self.inst(&format!("{} = icmp eq i32 {}, 0", is_null, tag));
                let result_slot = self.temp("record_ref_result");
                self.inst(&format!("{} = alloca ptr", result_slot));
                self.inst(&format!("store ptr null, ptr {}", result_slot));
                let some_label = self.new_label("record_ref_some");
                let end_label = self.new_label("record_ref_end");
                self.inst(&format!(
                    "br i1 {}, label %{}, label %{}",
                    is_null, end_label, some_label
                ));
                self.start_block(&some_label);
                let target_ty = llvm_type(&target.ty(), self.modes)?;
                let size_ptr = self.temp("record_ref_size_ptr");
                self.inst(&format!(
                    "{} = getelementptr [1 x {}], ptr null, i64 1",
                    size_ptr,
                    target_ty.text()
                ));
                let size = self.temp("record_ref_size");
                self.inst(&format!("{} = ptrtoint ptr {} to i64", size, size_ptr));
                let object = self.temp("record_ref_object");
                self.inst(&format!(
                    "{} = call ptr @calloc(i64 1, i64 {})",
                    object, size
                ));
                self.check_allocation(&object, "allocation failed");
                self.record_extended_decode(reader, &object, target_ty, target.ty())?;
                self.inst(&format!("store ptr {}, ptr {}", object, result_slot));
                self.inst(&format!("br label %{}", end_label));
                self.start_block(&end_label);
                let result = self.temp("record_ref_value");
                self.inst(&format!("{} = load ptr, ptr {}", result, result_slot));
                self.inst(&format!("store ptr {}, ptr {}", result, destination));
            }
            Type::Moreta(id) => {
                let components = moreta_var_components(id, self.modes);
                for (name, component_ty) in components {
                    let (component_ptr, component_llvm) = self.field_pointer_from(
                        destination.to_owned(),
                        LlvmType::Moreta(id),
                        &name,
                    )?;
                    self.record_extended_decode(
                        reader,
                        &component_ptr,
                        component_llvm,
                        component_ty,
                    )?;
                }
            }
            Type::Struct(id) => {
                let fields = self
                    .modes
                    .get(id)
                    .fields
                    .iter()
                    .map(|field| (field.name.clone(), field.ty))
                    .collect::<Vec<_>>();
                for (name, field) in fields {
                    let (field_ptr, field_ty) = self.field_pointer_from(
                        destination.to_owned(),
                        LlvmType::Struct(id),
                        &name,
                    )?;
                    self.record_extended_decode(reader, &field_ptr, field_ty, field)?;
                }
            }
            Type::Array(array) => {
                let len = (array.high - array.low + 1).max(0) as usize;
                let element_ty = array.element.ty();
                let element_llvm = llvm_type(&element_ty, self.modes)?;
                for index in 0..len {
                    let element_ptr = self.temp("record_array_element");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        element_ptr,
                        len,
                        element_llvm.text(),
                        destination,
                        index
                    ));
                    self.record_extended_decode(reader, &element_ptr, element_llvm, element_ty)?;
                }
            }
            Type::MultiArray(array) => {
                let len = array.total_len().max(0) as usize;
                let element_ty = array.element.ty();
                let element_llvm = llvm_type(&element_ty, self.modes)?;
                for index in 0..len {
                    let element_ptr = self.temp("record_array_element");
                    self.inst(&format!(
                        "{} = getelementptr [{} x {}], ptr {}, i64 0, i64 {}",
                        element_ptr,
                        len,
                        element_llvm.text(),
                        destination,
                        index
                    ));
                    self.record_extended_decode(reader, &element_ptr, element_llvm, element_ty)?;
                }
            }
            other => {
                return Err(format!(
                    "llvm backend: unsupported record mode `{}`",
                    other.describe()
                ))
            }
        }
        Ok(())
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

    fn copy_moreta(
        &mut self,
        target: &str,
        source: &str,
        id: crate::types::MoretaId,
    ) -> Result<(), String> {
        let components = moreta_var_components(id, self.modes);
        for (name, _) in components {
            let (target_ptr, target_ty) =
                self.field_pointer_from(target.to_owned(), LlvmType::Moreta(id), &name)?;
            let (source_ptr, _) =
                self.field_pointer_from(source.to_owned(), LlvmType::Moreta(id), &name)?;
            self.copy_value_at(&target_ptr, &source_ptr, target_ty)?;
        }
        Ok(())
    }

    fn copy_value_at(&mut self, target: &str, source: &str, ty: LlvmType) -> Result<(), String> {
        match ty {
            LlvmType::Ptr | LlvmType::Bits => {
                let value = self.temp("copy_string");
                self.inst(&format!("{} = load ptr, ptr {}", value, source));
                self.string_assign(target, &value);
            }
            LlvmType::Struct(_) => self.copy_struct(target, source, ty)?,
            LlvmType::Moreta(id) => self.copy_moreta(target, source, id)?,
            LlvmType::PowerSet => {
                self.inst(&format!(
                    "call void @z_ps_assign_slot(ptr {}, ptr {})",
                    target, source
                ));
            }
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
            ArrayElement::Ptr | ArrayElement::Bits => {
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
            LlvmType::Ptr | LlvmType::Bits => self.string_assign(target, &value.repr),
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

    fn check_allocation(&mut self, pointer: &str, message: &str) {
        let failed = self.temp("alloc_failed");
        self.inst(&format!("{} = icmp eq ptr {}, null", failed, pointer));
        let fail = self.new_label("alloc_fail");
        let ok = self.new_label("alloc_ok");
        self.inst(&format!("br i1 {}, label %{}, label %{}", failed, fail, ok));
        self.terminated = true;
        self.start_block(&fail);
        let code = self.string_constant("ALLOCATEFAIL");
        let message = self.string_constant(message);
        self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
        self.inst("unreachable");
        self.terminated = true;
        self.start_block(&ok);
    }

    fn format_goto_key(role: &str, span: crate::lexer::Span, index: Option<usize>) -> String {
        match index {
            Some(index) => format!(
                "{role}:{}:{}:{}:{index}",
                span.source.0, span.start, span.end
            ),
            None => format!("{role}:{}:{}:{}", span.source.0, span.start, span.end),
        }
    }

    fn collect_goto_labels(
        &self,
        stmts: &[Stmt],
        path: &mut Vec<String>,
        labels: &mut HashMap<String, Vec<String>>,
    ) -> Result<(), String> {
        for stmt in stmts {
            match stmt {
                Stmt::Labelled {
                    label,
                    action,
                    span,
                } => {
                    if labels.insert(label.clone(), path.clone()).is_some() {
                        return Err(format!("llvm backend: duplicate GOTO label `{label}`"));
                    }
                    path.push(Self::format_goto_key("labelled_body", *span, None));
                    let result = self.collect_goto_labels(
                        std::slice::from_ref(action.as_ref()),
                        path,
                        labels,
                    );
                    path.pop();
                    result?;
                }
                Stmt::Begin { actions, span, .. } => {
                    path.push(Self::format_goto_key("begin", *span, None));
                    let result = self.collect_goto_labels(actions, path, labels);
                    path.pop();
                    result?;
                }
                Stmt::Module { actions, span, .. } => {
                    path.push(Self::format_goto_key("module", *span, None));
                    let result = self.collect_goto_labels(actions, path, labels);
                    path.pop();
                    result?;
                }
                Stmt::Do { body, span, .. } => {
                    path.push(Self::format_goto_key("do", *span, None));
                    let result = self.collect_goto_labels(body, path, labels);
                    path.pop();
                    result?;
                }
                Stmt::Cycle { body, span, .. } => {
                    path.push(Self::format_goto_key("cycle", *span, None));
                    let result = self.collect_goto_labels(body, path, labels);
                    path.pop();
                    result?;
                }
                Stmt::Timing {
                    body,
                    timeout,
                    span,
                    ..
                } => {
                    path.push(Self::format_goto_key("timing_body", *span, None));
                    let result = self.collect_goto_labels(body, path, labels);
                    path.pop();
                    result?;
                    path.push(Self::format_goto_key("timing_timeout", *span, None));
                    let result = self.collect_goto_labels(timeout, path, labels);
                    path.pop();
                    result?;
                }
                Stmt::If {
                    branches,
                    else_actions,
                    span,
                    ..
                } => {
                    for (index, branch) in branches.iter().enumerate() {
                        path.push(Self::format_goto_key("if_branch", *span, Some(index)));
                        let result = self.collect_goto_labels(&branch.body, path, labels);
                        path.pop();
                        result?;
                    }
                    if let Some(actions) = else_actions {
                        path.push(Self::format_goto_key("if_else", *span, None));
                        let result = self.collect_goto_labels(actions, path, labels);
                        path.pop();
                        result?;
                    }
                }
                Stmt::Case {
                    alternatives,
                    else_actions,
                    span,
                    ..
                } => {
                    for (index, alternative) in alternatives.iter().enumerate() {
                        path.push(Self::format_goto_key(
                            "case_alt",
                            alternative.span,
                            Some(index),
                        ));
                        let result = self.collect_goto_labels(&alternative.body, path, labels);
                        path.pop();
                        result?;
                    }
                    if let Some(actions) = else_actions {
                        path.push(Self::format_goto_key("case_else", *span, None));
                        let result = self.collect_goto_labels(actions, path, labels);
                        path.pop();
                        result?;
                    }
                }
                Stmt::ReceiveCase {
                    alternatives,
                    else_actions,
                    span,
                    ..
                } => {
                    for (index, alternative) in alternatives.iter().enumerate() {
                        path.push(Self::format_goto_key(
                            "receive_alt",
                            alternative.span,
                            Some(index),
                        ));
                        let result = self.collect_goto_labels(&alternative.actions, path, labels);
                        path.pop();
                        result?;
                    }
                    if let Some(actions) = else_actions {
                        path.push(Self::format_goto_key("receive_else", *span, None));
                        let result = self.collect_goto_labels(actions, path, labels);
                        path.pop();
                        result?;
                    }
                }
                Stmt::DelayCase { alternatives, .. } => {
                    for (index, alternative) in alternatives.iter().enumerate() {
                        path.push(Self::format_goto_key(
                            "delay_alt",
                            alternative.span,
                            Some(index),
                        ));
                        let result = self.collect_goto_labels(&alternative.actions, path, labels);
                        path.pop();
                        result?;
                    }
                }
                Stmt::Handled { action, span } => {
                    let key = handler_key(action, *span);
                    let handled_key = Self::format_goto_key("handled", key, None);
                    path.push(handled_key);
                    let result = match action.as_ref() {
                        Stmt::Begin { actions, .. } => {
                            self.collect_goto_labels(actions, path, labels)
                        }
                        other => {
                            self.collect_goto_labels(std::slice::from_ref(other), path, labels)
                        }
                    };
                    path.pop();
                    result?;
                    if let Some(handler) = self.lowered.bodies.handler(key) {
                        for (index, alternative) in handler.alternatives.iter().enumerate() {
                            path.push(Self::format_goto_key("handled_alt", key, Some(index)));
                            let result =
                                self.collect_goto_labels(&alternative.actions, path, labels);
                            path.pop();
                            result?;
                        }
                        if let Some(actions) = &handler.else_actions {
                            path.push(Self::format_goto_key("handled_else", key, None));
                            let result = self.collect_goto_labels(actions, path, labels);
                            path.pop();
                            result?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn prepare_goto_labels(&mut self, body: &[Stmt], base_path: Vec<String>) -> Result<(), String> {
        let mut labels = HashMap::new();
        let mut path = base_path;
        self.collect_goto_labels(body, &mut path, &mut labels)?;
        self.goto_labels = labels;
        self.goto_scopes.clear();
        Ok(())
    }

    fn in_goto_scope<F>(&mut self, scope: GotoScope, body: F) -> Result<(), String>
    where
        F: FnOnce(&mut Self) -> Result<(), String>,
    {
        self.goto_scopes.push(scope);
        let result = body(self);
        self.goto_scopes.pop();
        result
    }

    fn goto_scope(&self, key: String, ops: Vec<GotoExitOp>) -> GotoScope {
        GotoScope { key, ops }
    }

    fn emit_goto_exit(&mut self, op: &GotoExitOp) {
        match op {
            GotoExitOp::Cleanup(mark) => self.cleanup_run(mark),
            GotoExitOp::HandlerLeave(state) => {
                self.inst(&format!("call void @z_handler_leave(ptr {})", state));
            }
            GotoExitOp::DeadlinePop(id) => {
                self.inst(&format!("call void @z_timeout_pop(i64 {})", id))
            }
        }
    }

    fn goto_branch(&mut self, label: &str) -> Result<(), String> {
        let target_path = self
            .goto_labels
            .get(label)
            .cloned()
            .ok_or_else(|| format!("llvm backend: unknown GOTO label `{label}`"))?;
        let current_len = self.goto_scopes.len();
        if target_path.len() > current_len
            || self
                .goto_scopes
                .iter()
                .zip(&target_path)
                .any(|(scope, key)| &scope.key != key)
        {
            return Err(format!(
                "llvm backend: GOTO `{label}` jumps into a nested or sibling action scope, which is not supported"
            ));
        }
        let exit_ops = self.goto_scopes[target_path.len()..]
            .iter()
            .rev()
            .flat_map(|scope| scope.ops.iter().cloned())
            .collect::<Vec<_>>();
        for op in exit_ops {
            self.emit_goto_exit(&op);
        }
        let target = Self::goto_block_name(label);
        self.br(&target);
        Ok(())
    }

    fn goto_block_name(label: &str) -> String {
        let safe = label
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    ch
                } else {
                    '_'
                }
            })
            .collect::<String>();
        format!("goto_label_{safe}")
    }

    fn check_condition(
        &mut self,
        condition: &Node,
        code: &str,
        message: &str,
    ) -> Result<(), String> {
        let value = self.expr(condition)?;
        let ok = self.new_label("cond_ok");
        let fail = self.new_label("cond_fail");
        self.inst(&format!(
            "br i1 {}, label %{}, label %{}",
            value.repr, ok, fail
        ));
        self.terminated = true;
        self.start_block(&fail);
        let code = self.string_constant(code);
        let message = self.string_constant(message);
        self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
        self.inst("unreachable");
        self.terminated = true;
        self.start_block(&ok);
        Ok(())
    }

    fn check_procedure_post(&mut self) -> Result<(), String> {
        if let Some(post) = self.procedure_post.clone() {
            self.check_condition(&post, "POSTFAIL", "postcondition failed")?;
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
            LlvmType::Ptr | LlvmType::Bits => {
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
                        LlvmType::Ptr | LlvmType::Bits => {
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
        if self.checked_ints.contains(&(value.repr.clone(), low, high)) {
            return Ok(value);
        }
        let checked = self.temp("int_check");
        self.inst(&format!(
            "{} = call i64 @z_check_int(i64 {}, i64 {}, i64 {})",
            checked, value.repr, low, high
        ));
        self.checked_ints.insert((value.repr, low, high));
        self.checked_ints.insert((checked.clone(), low, high));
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
                record: access.record,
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
            LlvmType::Ptr | LlvmType::Bits => {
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

    fn own_bits(&mut self, value: String) -> Value {
        let slot = self.temp("owned_bits");
        self.inst(&format!("{} = alloca ptr", slot));
        self.inst(&format!("store ptr {}, ptr {}", value, slot));
        self.string_slot_push(&slot);
        Value {
            repr: value,
            ty: LlvmType::Bits,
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
        if text.contains(" = alloca ") && !text.contains(", i64 %") {
            self.entry_allocas.push_str("  ");
            self.entry_allocas.push_str(text);
            self.entry_allocas.push('\n');
            return;
        }
        self.body.push_str("  ");
        self.body.push_str(text);
        self.body.push('\n');
    }

    fn take_body(&mut self) -> String {
        let body = if self.entry_allocas.is_empty() {
            std::mem::take(&mut self.body)
        } else {
            let allocas = std::mem::take(&mut self.entry_allocas);
            let body = std::mem::take(&mut self.body);
            if let Some(position) = body.find("entry:\n") {
                let split = position + "entry:\n".len();
                format!("{}{}{}", &body[..split], allocas, &body[split..])
            } else {
                body
            }
        };
        self.strip_unused_bookkeeping(body)
    }

    /// Drop bookkeeping that cannot have an effect in this function.
    ///
    /// Cleanup fences are only needed when the function pushes cleanup entries
    /// or installs a handler (whose cleanup mark is passed to
    /// `z_handler_init`). Handler save/restore is only needed when the function
    /// installs a handler; a function that never changes the handler stack
    /// leaves it exactly as it found it.
    fn strip_unused_bookkeeping(&self, body: String) -> String {
        let has_cleanups = body.contains("z_cleanup_push");
        let has_handler = body.contains("z_handler_init");
        if has_cleanups && has_handler {
            return body;
        }
        let strip_cleanups = !has_cleanups && !has_handler;
        let mut out = String::with_capacity(body.len());
        for line in body.lines() {
            if strip_cleanups
                && (line.contains("@z_cleanup_mark()") || line.contains("@z_cleanup_run(ptr "))
            {
                continue;
            }
            if !has_handler
                && (line.contains("call ptr @z_handler_current()")
                    || line.contains("call void @z_handler_set(ptr "))
            {
                continue;
            }
            out.push_str(line);
            out.push('\n');
        }
        out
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
        ir::Expr::ModeValue { .. } => "mode name",
        ir::Expr::ModeArgument { .. } => "parameterized mode argument",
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
