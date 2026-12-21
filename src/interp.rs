use crate::ast::*;
use crate::ir;
use crate::lexer::{SourceId, Span};
use crate::manifest::WidthProfile;
use crate::program::{self, ExportKind};
use crate::sema::{self, CheckResult};
use crate::types::{self, IntKind, Type};
use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, Yielder};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::VecDeque;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::time::Instant;

mod expr;
mod stmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub code: &'static str,
    pub span: Span,
    pub message: String,
    pub exception: Option<String>,
    pub timeout_id: Option<u64>,
}

impl Error {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        let message = message.into();
        let exception = if message == "ASSERTFAIL" {
            Some("ASSERTFAIL".to_owned())
        } else if message.starts_with("OVERFLOW") {
            Some("OVERFLOW".to_owned())
        } else {
            None
        };
        Self {
            code: "E0500",
            span,
            message,
            exception,
            timeout_id: None,
        }
    }

    pub fn coded(code: &'static str, span: Span, message: impl Into<String>) -> Self {
        Self {
            code,
            span,
            message: message.into(),
            exception: None,
            timeout_id: None,
        }
    }

    pub fn coded_exception(
        code: &'static str,
        name: &str,
        span: Span,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            span,
            message: message.into(),
            exception: Some(name.to_owned()),
            timeout_id: None,
        }
    }

    pub fn exception(name: &str, span: Span, message: impl Into<String>) -> Self {
        Self {
            code: "E0510",
            span,
            message: message.into(),
            exception: Some(name.to_owned()),
            timeout_id: None,
        }
    }

    pub fn timeout(span: Span, id: u64, message: impl Into<String>) -> Self {
        Self {
            code: "E0510",
            span,
            message: message.into(),
            exception: Some("Z200_TIMEOUT".to_owned()),
            timeout_id: Some(id),
        }
    }

    pub fn raised(name: &str, span: Span) -> Self {
        Self {
            code: "E0509",
            span,
            message: format!("unhandled exception `{name}`"),
            exception: Some(name.to_owned()),
            timeout_id: None,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub fn run(program: &Program, profile: WidthProfile) -> Result<(), Error> {
    let check = sema::analyze(program, profile);
    if let Some(diagnostic) = check.diagnostics.first() {
        let span = diagnostic.span.unwrap_or_else(|| {
            program
                .modules
                .first()
                .map(|module| module.span)
                .unwrap_or(Span::new(SourceId(0), 0, 0))
        });
        return Err(Error::coded(
            diagnostic.code,
            span,
            diagnostic.message.clone(),
        ));
    }
    run_checked(program, profile, &check, &[])
}

fn resume_process(
    scheduler: &Rc<RefCell<ScheduleState>>,
    mut runnable: Runnable,
) -> Result<(), Error> {
    CURRENT_YIELDER.with(|slot| slot.set(runnable.entry.yielder.get()));
    match runnable.entry.coroutine.resume(runnable.input) {
        corosensei::CoroutineResult::Yield(yielded) => match yielded {
            ProcessYield::Tick => scheduler.borrow_mut().ready.push_back(Runnable {
                input: ProcessInput::None,
                entry: runnable.entry,
            }),
            ProcessYield::Delay {
                event,
                priority,
                deadline,
            } => {
                let entry = runnable.entry;
                let waiter = EventWaiter {
                    id: entry.id,
                    priority,
                    deadline,
                    slot: Rc::new(RefCell::new(Some(entry))),
                };
                scheduler
                    .borrow_mut()
                    .event_waiters
                    .entry(event)
                    .or_default()
                    .push(waiter);
            }
            ProcessYield::DelayCase {
                events,
                priority,
                deadline,
            } => {
                let entry = runnable.entry;
                let id = entry.id;
                let slot = Rc::new(RefCell::new(Some(entry)));
                let mut state = scheduler.borrow_mut();
                for event in events {
                    state
                        .event_waiters
                        .entry(event)
                        .or_default()
                        .push(EventWaiter {
                            id,
                            priority,
                            deadline,
                            slot: Rc::clone(&slot),
                        });
                }
            }
            ProcessYield::Receive {
                signals,
                buffers,
                deadline,
            } => {
                let entry = runnable.entry;
                let id = entry.id;
                let slot = Rc::new(RefCell::new(Some(entry)));
                let mut state = scheduler.borrow_mut();
                for signal in signals {
                    state.receivers.entry(signal.name).or_default().push((
                        id,
                        Rc::clone(&slot),
                        deadline,
                    ));
                }
                for buffer in buffers {
                    state
                        .buffers
                        .entry(buffer)
                        .or_default()
                        .receivers
                        .push(BufferReceiver {
                            id,
                            deadline,
                            slot: Rc::clone(&slot),
                        });
                }
            }
            ProcessYield::SendBuffer {
                buffer,
                priority,
                values,
                deadline,
            } => {
                let entry = runnable.entry;
                let mut state = scheduler.borrow_mut();
                state
                    .buffers
                    .entry(buffer)
                    .or_default()
                    .senders
                    .push(BufferSender {
                        id: entry.id,
                        priority,
                        values,
                        deadline,
                        slot: Rc::new(RefCell::new(Some(entry))),
                    });
            }
            ProcessYield::Sleep { deadline } => {
                scheduler
                    .borrow_mut()
                    .sleepers
                    .push((deadline, runnable.entry));
            }
            ProcessYield::AcquireObject { object, deadline } => {
                scheduler
                    .borrow_mut()
                    .object_waiters
                    .entry(object)
                    .or_default()
                    .push((deadline, runnable.entry));
            }
            ProcessYield::TaskWait { object } => {
                scheduler
                    .borrow_mut()
                    .task_waiters
                    .entry(object)
                    .or_default()
                    .push(runnable.entry);
            }
            ProcessYield::AcquireRegion { region, deadline } => {
                scheduler
                    .borrow_mut()
                    .region_waiters
                    .entry(region)
                    .or_default()
                    .push((deadline, runnable.entry));
            }
        },
        corosensei::CoroutineResult::Return(result) => {
            CURRENT_YIELDER.with(|slot| slot.set(std::ptr::null()));
            scheduler
                .borrow_mut()
                .live_processes
                .remove(&runnable.entry.id);
            result?;
        }
    }
    Ok(())
}

pub fn run_checked(
    program: &Program,
    profile: WidthProfile,
    check: &CheckResult,
    external: &[program::ExternalInterface],
) -> Result<(), Error> {
    let program = program::normalize(program)
        .map_err(|error| Error::coded(error.code, error.span, error.message))?;
    let info = program::analyze(&program)
        .map_err(|error| Error::coded(error.code, error.span, error.message))?;
    let module_modes: Vec<HashMap<String, Type>> = info
        .interfaces
        .iter()
        .map(|interface| interface.modes.clone())
        .collect();
    let error_span = program
        .modules
        .first()
        .map(|module| module.span)
        .unwrap_or_else(|| Span::new(SourceId(0), 0, 0));
    let mut modes = info.modes;
    let external_modes = program::add_external_modes(&mut modes, external)
        .map_err(|message| Error::coded("E0600", error_span, message))?;
    let mut exports = info.exports;
    program::add_external_exports(&mut exports, external, &external_modes)
        .map_err(|message| Error::coded("E0600", error_span, message))?;
    let modes = Rc::new(modes);
    // A module may use a seized structure mode in its declarations, so resolve
    // mode seizes before any variable is declared.
    let mut module_modes = module_modes;
    for (index, module) in program.modules.iter().enumerate() {
        if module.kind.is_spec() {
            continue;
        }
        let package_name = module.package_name.as_deref();
        let module_name = module.name.as_deref();
        for declaration in &module.declarations {
            let Declaration::Visibility(visibility) = declaration else {
                continue;
            };
            if visibility.kind != VisibilityKind::Seize {
                continue;
            }
            if visibility.all {
                for export in exports
                    .iter()
                    .filter(|export| export.module != index)
                    .filter(|export| export.is_accessible_to(package_name, module_name))
                {
                    if let ExportKind::Mode(ty) = export.kind {
                        module_modes[index].insert(export.name.clone(), ty);
                    }
                }
            } else {
                for name in &visibility.names {
                    let Ok(export) =
                        program::resolve_export(&exports, name, package_name, module_name)
                    else {
                        continue;
                    };
                    if let ExportKind::Mode(ty) = export.kind {
                        module_modes[index].insert(name.name.clone(), ty);
                    }
                }
            }
        }
    }

    let lowered = ir::lower(&program, check)
        .map_err(|error| Error::coded("E0400", error.span, error.message))?;
    let mut moreta_decls = HashMap::new();
    let mut moreta_invariants = HashMap::new();
    for (id, source) in info.moreta_sources {
        moreta_decls.insert(id, source.declarations);
        if let Some(invariant) = source.invariant {
            moreta_invariants.insert(id, invariant);
        }
    }
    let yield_interval = std::env::var("Z200C_YIELD_INTERVAL")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(1);
    let max_process_steps = std::env::var("Z200C_MAX_PROCESS_STEPS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0);
    let mut process_steps = 0usize;
    let mut step_limit_reached = false;
    let scheduler = Rc::new(RefCell::new(ScheduleState::default()));
    let mut interpreter = Interpreter {
        profile,
        modules: Vec::new(),
        locals: Vec::new(),
        call_bases: Vec::new(),
        active_module: 0,
        active_scope_key: None,
        module_floor: 0,
        depth: 0,
        yield_interval,
        yield_counter: 0,
        exports,
        modes,
        module_modes,
        reaches: info.reaches,
        modules_by_span: collect_modules_by_span(&program),
        proc_defs: collect_proc_defs(&program),
        process_defs: collect_process_defs(&program),
        regions: program
            .modules
            .iter()
            .enumerate()
            .filter(|(_, module)| module.kind.is_region())
            .map(|(index, _)| index)
            .collect(),
        process_id: usize::MAX,
        process_name: String::new(),
        is_task_process: false,
        region_depths: HashMap::new(),
        object_depths: HashMap::new(),
        time_supervisions: Vec::new(),
        next_timeout_id: 1,
        scheduler: Rc::clone(&scheduler),
        moreta_decls,
        moreta_invariants,
        package_names: program
            .modules
            .iter()
            .map(|module| module.package_name.clone())
            .collect(),
        nested_scopes: HashMap::new(),
        exprs: lowered.exprs,
        bodies: lowered.bodies,
        proc_conditions: lowered.proc_conditions,
        refs: Rc::new(RefCell::new(Vec::new())),
        ref_allocated: Rc::new(RefCell::new(Vec::new())),
        event_cells: Rc::new(RefCell::new(HashMap::new())),
        self_cells: Vec::new(),
        self_modes: Vec::new(),
    };

    interpreter.declare_modules(&program)?;
    interpreter.apply_seizes(&program)?;

    let mut main_stopped = false;
    for (index, module) in program.modules.iter().enumerate() {
        if module.kind.is_spec() {
            continue;
        }
        interpreter.active_module = index;
        interpreter.initialize_declarations(&module.declarations)?;
        let mut child = Box::new(interpreter.fork_for_process(index, interpreter.active_scope_key));
        let main_done = Rc::new(Cell::new(false));
        let main_done_slot = Rc::clone(&main_done);
        let yielder = Rc::new(Cell::new(std::ptr::null()));
        let yielder_slot = Rc::clone(&yielder);
        let coroutine = unsafe {
            Coroutine::with_stack_unchecked(
                DefaultStack::new(8 * 1024 * 1024).expect("main coroutine stack"),
                move |current: &Yielder<ProcessInput, ProcessYield>, input: ProcessInput| {
                    let _ = input;
                    yielder_slot.set(current as *const _);
                    CURRENT_YIELDER.with(|slot| slot.set(current as *const _));
                    let result = child.run_module(module).map(|_| ());
                    main_done_slot.set(true);
                    result
                },
            )
        };
        let id = {
            let mut state = scheduler.borrow_mut();
            let id = state.next_process_id;
            state.next_process_id += 1;
            state.live_processes.insert(id);
            state.process_names.insert(id, String::new());
            state.ready.push_back(Runnable {
                input: ProcessInput::None,
                entry: ProcessEntry {
                    id,
                    coroutine,
                    yielder,
                },
            });
            id
        };
        let _ = id;
        loop {
            if scheduler.borrow().terminated {
                main_stopped = true;
                break;
            }
            if main_done.get() {
                break;
            }
            if max_process_steps.is_some_and(|limit| process_steps >= limit) {
                step_limit_reached = true;
                break;
            }
            expire_timed_waiters(&scheduler);
            if scheduler.borrow().ready.is_empty() {
                if let Some(deadline) = next_timed_deadline(&scheduler) {
                    let now = Instant::now();
                    if deadline > now {
                        std::thread::sleep(deadline - now);
                    }
                    expire_timed_waiters(&scheduler);
                }
            }
            let Some(runnable) = scheduler.borrow_mut().ready.pop_front() else {
                break;
            };
            resume_process(&scheduler, runnable)?;
            CURRENT_YIELDER.with(|slot| slot.set(std::ptr::null()));
            process_steps += 1;
        }
        CURRENT_YIELDER.with(|slot| slot.set(std::ptr::null()));
        if main_stopped || step_limit_reached {
            break;
        }
    }

    if main_stopped {
        interpreter.destroy_all_module_objects()?;
        shutdown_scheduler(&scheduler);
        drop(interpreter);
        return Ok(());
    }

    while !step_limit_reached {
        if max_process_steps.is_some_and(|limit| process_steps >= limit) {
            step_limit_reached = true;
            break;
        }
        expire_timed_waiters(&scheduler);
        if scheduler.borrow().ready.is_empty() {
            if let Some(deadline) = next_timed_deadline(&scheduler) {
                let now = Instant::now();
                if deadline > now {
                    std::thread::sleep(deadline - now);
                }
                expire_timed_waiters(&scheduler);
            }
        }
        let Some(runnable) = scheduler.borrow_mut().ready.pop_front() else {
            break;
        };
        resume_process(&scheduler, runnable)?;
        process_steps += 1;
    }
    CURRENT_YIELDER.with(|slot| slot.set(std::ptr::null()));
    if step_limit_reached && step_report_enabled() {
        let state = scheduler.borrow();
        eprintln!(
            "step limit reached: {} process steps (ready={}, delayed={})",
            process_steps,
            state.ready.len(),
            next_timed_deadline(&scheduler).is_some()
        );
    }
    let deadlocked = if step_limit_reached {
        false
    } else {
        let scheduler = scheduler.borrow();
        scheduler
            .event_waiters
            .values()
            .any(|waiting| waiting.iter().any(|waiter| waiter.slot.borrow().is_some()))
            || scheduler
                .receivers
                .values()
                .any(|receivers| receivers.iter().any(|(_, slot, _)| slot.borrow().is_some()))
            || scheduler
                .region_waiters
                .values()
                .any(|waiters| !waiters.is_empty())
            || scheduler
                .object_waiters
                .values()
                .any(|waiters| !waiters.is_empty())
            || scheduler.buffers.values().any(|buffer| {
                buffer
                    .senders
                    .iter()
                    .any(|sender| sender.slot.borrow().is_some())
                    || buffer
                        .receivers
                        .iter()
                        .any(|receiver| receiver.slot.borrow().is_some())
            })
    };
    interpreter.destroy_all_module_objects()?;
    shutdown_scheduler(&scheduler);
    drop(interpreter);
    if deadlocked {
        return Err(Error::coded(
            "E0500",
            error_span,
            "deadlock: all remaining processes are delayed",
        ));
    }

    Ok(())
}

fn step_report_enabled() -> bool {
    std::env::var("Z200C_STEP_REPORT")
        .map(|value| value != "0")
        .unwrap_or(false)
}

type CallUpdates = Vec<(Box<ir::AssignTarget>, Value)>;

#[derive(Clone)]
enum CallArgument {
    Value(Value),
    Target(Box<ir::AssignTarget>),
    InOut {
        target: Box<ir::AssignTarget>,
        value: Value,
    },
    Location(VarCell),
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Undefined,
    Int {
        value: i128,
        kind: Option<IntKind>,
    },
    Float(f64),
    Bool(bool),
    Char(char),
    String(String),
    Bits(String),
    Duration(i128),
    Instance(usize),
    Time(i128),
    Ref(Option<usize>),
    Struct(Vec<(String, Value)>),
    Moreta {
        id: usize,
        components: Vec<(String, Value)>,
    },
    Array {
        low: i128,
        values: Vec<Value>,
    },
    Set(i128),
    PowerSet(std::collections::BTreeSet<i128>),
    Association(Option<Rc<RefCell<AssociationState>>>),
    Access(Option<Rc<RefCell<AccessState>>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AssociationState {
    path: String,
    associated: bool,
    existing: bool,
    readable: bool,
    writeable: bool,
    indexable: bool,
    sequencible: bool,
    variable: bool,
    connection_token: Option<u64>,
    next_token: u64,
    position: i128,
}

#[derive(Debug, Clone)]
struct AccessState {
    association: Option<Rc<RefCell<AssociationState>>>,
    association_name: Option<String>,
    indexed: bool,
    index_range: Option<types::ArrayDimension>,
    record: types::AccessRecord,
    position: i128,
    usage: i128,
    out_of_file: bool,
    connection_token: u64,
}

impl PartialEq for AccessState {
    fn eq(&self, other: &Self) -> bool {
        let same_association = match (&self.association, &other.association) {
            (Some(left), Some(right)) => Rc::ptr_eq(left, right),
            (None, None) => true,
            _ => false,
        };
        same_association
            && self.association_name == other.association_name
            && self.indexed == other.indexed
            && self.index_range == other.index_range
            && self.position == other.position
            && self.usage == other.usage
            && self.out_of_file == other.out_of_file
    }
}

const USAGE_READONLY: i128 = 0;
const USAGE_WRITEONLY: i128 = 1;
const USAGE_READWRITE: i128 = 2;
const WHERE_FIRST: i128 = 0;
const WHERE_SAME: i128 = 1;
const WHERE_LAST: i128 = 2;

struct TextState {
    /// Text record sub-location.
    record: VarCell,
    /// Actual index, used as the default transfer cursor.
    index: i128,
    /// Access sub-location.
    access: VarCell,
}

struct Var {
    ty: Type,
    value: Value,
    /// Present for TEXT/WTEXT locations.
    text: Option<Rc<RefCell<TextState>>>,
}

impl Var {
    fn new(ty: Type, value: Value) -> Self {
        if let Type::Text { length, wide, .. } = ty {
            let record_ty = if wide {
                Type::WBoundedString {
                    length,
                    varying: true,
                }
            } else {
                Type::BoundedString {
                    length,
                    varying: true,
                }
            };
            let record = Rc::new(RefCell::new(Self::new(record_ty, value.clone())));
            let access_ty = Type::Access(types::AccessType {
                indexed: false,
                index: None,
                wide: false,
                dynamic: false,
                record: types::AccessRecord::Scalar(if wide {
                    types::Scalar::WString
                } else {
                    types::Scalar::String
                }),
            });
            let access = Rc::new(RefCell::new(Self::new(access_ty, Value::Access(None))));
            Self {
                ty,
                value,
                text: Some(Rc::new(RefCell::new(TextState {
                    record,
                    index: 0,
                    access,
                }))),
            }
        } else {
            Self {
                ty,
                value,
                text: None,
            }
        }
    }
}

type VarCell = Rc<RefCell<Var>>;
type ObjectEventKey = (usize, String);
type EventCells = Rc<RefCell<HashMap<ObjectEventKey, VarCell>>>;

#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum RefSlot {
    Cell(VarCell),
    Path {
        root: VarCell,
        offset: Option<i128>,
        path: Vec<String>,
        ty: Type,
    },
}

fn write_var_value(var: &mut Var, value: Value) {
    if let Some(text) = &var.text {
        let record = text.borrow().record.clone();
        record.borrow_mut().value = value.clone();
    }
    var.value = value;
}

#[derive(Clone, Copy)]
enum ImportKind {
    Var,
    Proc,
    Mode,
}

impl ImportKind {
    fn of(kind: &ExportKind) -> Self {
        match kind {
            ExportKind::Var(_) => Self::Var,
            ExportKind::Proc(_) => Self::Proc,
            ExportKind::Mode(_) => Self::Mode,
        }
    }
}

#[derive(Clone, Copy)]
struct ProcRef<'a> {
    def: &'a ProcDef,
    module: usize,
    scope_key: Option<Span>,
}

#[derive(Clone)]
struct ReachBinding<'a> {
    meta: crate::reach::ExportMeta,
    kind: ReachKind<'a>,
}

#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
enum ReachKind<'a> {
    Var(VarCell),
    Proc(ProcRef<'a>),
    Mode(Type),
}

#[derive(Clone, Copy)]
struct ProcessRef<'a> {
    def: &'a ProcessDef,
    module: usize,
    scope_key: Option<Span>,
}

#[derive(Clone)]
enum ProcessYield {
    Tick,
    Delay {
        event: usize,
        priority: i128,
        deadline: Option<Instant>,
    },
    Receive {
        signals: Vec<ReceiverSignal>,
        buffers: Vec<usize>,
        deadline: Option<Instant>,
    },
    SendBuffer {
        buffer: usize,
        priority: i128,
        values: Vec<Value>,
        deadline: Option<Instant>,
    },
    Sleep {
        deadline: Instant,
    },
    DelayCase {
        events: Vec<usize>,
        priority: i128,
        deadline: Option<Instant>,
    },
    AcquireRegion {
        region: usize,
        deadline: Option<Instant>,
    },
    AcquireObject {
        object: usize,
        deadline: Option<Instant>,
    },
    TaskWait {
        object: usize,
    },
}

#[derive(Clone)]
struct ReceiverSignal {
    name: String,
}

#[derive(Clone)]
enum ProcessInput {
    None,
    Timeout,
    Delay {
        event: usize,
    },
    Signal {
        name: String,
        values: Vec<Value>,
        sender: usize,
    },
    Buffer {
        name: String,
        values: Vec<Value>,
        sender: usize,
    },
    TaskReady,
}

type ProcessCoroutine = Coroutine<ProcessInput, ProcessYield, Result<(), Error>, DefaultStack>;
type ReceiverSlot = Rc<RefCell<Option<ProcessEntry>>>;

struct TaskJob {
    proc_span: Span,
    args: Vec<Value>,
    priority: i128,
}

struct EventWaiter {
    id: usize,
    priority: i128,
    deadline: Option<Instant>,
    slot: ReceiverSlot,
}

struct SignalMessage {
    target: Option<usize>,
    allowed_process: Option<String>,
    sender: usize,
    priority: i128,
    values: Vec<Value>,
}

struct BufferMessage {
    priority: i128,
    sender: usize,
    values: Vec<Value>,
}

struct BufferSender {
    id: usize,
    priority: i128,
    values: Vec<Value>,
    deadline: Option<Instant>,
    slot: ReceiverSlot,
}

struct BufferReceiver {
    id: usize,
    deadline: Option<Instant>,
    slot: ReceiverSlot,
}

#[derive(Default)]
struct BufferState {
    messages: VecDeque<BufferMessage>,
    senders: Vec<BufferSender>,
    receivers: Vec<BufferReceiver>,
}

struct ProcessEntry {
    id: usize,
    coroutine: ProcessCoroutine,
    yielder: Rc<Cell<*const Yielder<ProcessInput, ProcessYield>>>,
}

struct Runnable {
    input: ProcessInput,
    entry: ProcessEntry,
}

#[derive(Default)]
struct ScheduleState {
    next_process_id: usize,
    ready: VecDeque<Runnable>,
    live_processes: HashSet<usize>,
    process_names: HashMap<usize, String>,
    event_waiters: HashMap<usize, Vec<EventWaiter>>,
    signals: HashMap<String, VecDeque<SignalMessage>>,
    receivers: HashMap<String, Vec<(usize, ReceiverSlot, Option<Instant>)>>,
    buffers: HashMap<usize, BufferState>,
    sleepers: Vec<(Instant, ProcessEntry)>,
    task_jobs: HashMap<usize, VecDeque<TaskJob>>,
    task_waiters: HashMap<usize, Vec<ProcessEntry>>,
    task_workers: HashSet<usize>,
    task_stopped: HashSet<usize>,
    region_owner: HashMap<usize, usize>,
    region_waiters: HashMap<usize, Vec<(Option<Instant>, ProcessEntry)>>,
    object_owner: HashMap<usize, usize>,
    object_waiters: HashMap<usize, Vec<(Option<Instant>, ProcessEntry)>>,
    terminated: bool,
}

thread_local! {
    static CURRENT_YIELDER: Cell<*const Yielder<ProcessInput, ProcessYield>> = const { Cell::new(std::ptr::null()) };
}

fn cooperative_yield() {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if !ptr.is_null() {
            // The pointer is installed by the scheduler only while this process is
            // executing on the current thread.
            unsafe {
                let _: ProcessInput = (*ptr).suspend(ProcessYield::Tick);
            }
        }
    });
}

fn cooperative_delay(
    event: usize,
    priority: i128,
    deadline: Option<Instant>,
) -> Result<ProcessInput, Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "DELAY is only valid inside a process",
            ));
        }
        Ok(unsafe {
            (*ptr).suspend(ProcessYield::Delay {
                event,
                priority,
                deadline,
            })
        })
    })
}

fn cooperative_acquire_region(region: usize, deadline: Option<Instant>) -> Result<bool, Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "region call outside a process",
            ));
        }
        let input: ProcessInput =
            unsafe { (*ptr).suspend(ProcessYield::AcquireRegion { region, deadline }) };
        Ok(matches!(input, ProcessInput::Timeout))
    })
}

fn cooperative_delay_case(
    events: Vec<usize>,
    priority: i128,
    deadline: Option<Instant>,
) -> Result<ProcessInput, Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "DELAY CASE is only valid inside a process",
            ));
        }
        Ok(unsafe {
            (*ptr).suspend(ProcessYield::DelayCase {
                events,
                priority,
                deadline,
            })
        })
    })
}

fn cooperative_send_buffer(
    buffer: usize,
    priority: i128,
    values: Vec<Value>,
    deadline: Option<Instant>,
) -> Result<ProcessInput, Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "buffer send outside a process",
            ));
        }
        Ok(unsafe {
            (*ptr).suspend(ProcessYield::SendBuffer {
                buffer,
                priority,
                values,
                deadline,
            })
        })
    })
}

fn cooperative_sleep(deadline: Instant) -> Result<(), Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "CYCLE is only valid inside a process",
            ));
        }
        unsafe {
            let _: ProcessInput = (*ptr).suspend(ProcessYield::Sleep { deadline });
        }
        Ok(())
    })
}

fn cooperative_task_wait(object: usize) -> Result<ProcessInput, Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "task worker outside a process",
            ));
        }
        Ok(unsafe { (*ptr).suspend(ProcessYield::TaskWait { object }) })
    })
}

fn cooperative_acquire_object(object: usize, deadline: Option<Instant>) -> Result<bool, Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "region object call outside a process",
            ));
        }
        let input: ProcessInput =
            unsafe { (*ptr).suspend(ProcessYield::AcquireObject { object, deadline }) };
        Ok(matches!(input, ProcessInput::Timeout))
    })
}

fn cooperative_receive(
    signals: Vec<String>,
    buffers: Vec<usize>,
    deadline: Option<Instant>,
) -> Result<ProcessInput, Error> {
    CURRENT_YIELDER.with(|slot| {
        let ptr = slot.get();
        if ptr.is_null() {
            return Err(Error::coded(
                "E0500",
                Span::new(SourceId(0), 0, 0),
                "RECEIVE is only valid inside a process",
            ));
        }
        Ok(unsafe {
            (*ptr).suspend(ProcessYield::Receive {
                signals: signals
                    .into_iter()
                    .map(|name| ReceiverSignal { name })
                    .collect(),
                buffers,
                deadline,
            })
        })
    })
}

fn next_timed_deadline(scheduler: &Rc<RefCell<ScheduleState>>) -> Option<Instant> {
    let state = scheduler.borrow();
    let waiting_deadline = state
        .event_waiters
        .values()
        .flat_map(|waiting| waiting.iter().filter_map(|waiter| waiter.deadline))
        .min();
    let receiver_deadline = state
        .receivers
        .values()
        .flat_map(|receivers| receivers.iter().filter_map(|(_, _, deadline)| *deadline))
        .min();
    let sleeper_deadline = state.sleepers.iter().map(|(deadline, _)| *deadline).min();
    let buffer_deadline = state
        .buffers
        .values()
        .flat_map(|buffer| {
            buffer
                .senders
                .iter()
                .filter_map(|sender| sender.deadline)
                .chain(
                    buffer
                        .receivers
                        .iter()
                        .filter_map(|receiver| receiver.deadline),
                )
        })
        .min();
    let region_deadline = state
        .region_waiters
        .values()
        .flat_map(|waiters| waiters.iter().filter_map(|(deadline, _)| *deadline))
        .min();
    let object_deadline = state
        .object_waiters
        .values()
        .flat_map(|waiters| waiters.iter().filter_map(|(deadline, _)| *deadline))
        .min();
    [
        waiting_deadline,
        receiver_deadline,
        sleeper_deadline,
        buffer_deadline,
        region_deadline,
        object_deadline,
    ]
    .into_iter()
    .flatten()
    .min()
}

fn shutdown_scheduler(scheduler: &Rc<RefCell<ScheduleState>>) {
    let mut scheduler = scheduler.borrow_mut();
    scheduler.ready.clear();
    scheduler.live_processes.clear();
    scheduler.process_names.clear();
    scheduler.event_waiters.clear();
    scheduler.signals.clear();
    scheduler.receivers.clear();
    scheduler.buffers.clear();
    scheduler.sleepers.clear();
    scheduler.task_jobs.clear();
    scheduler.task_waiters.clear();
    scheduler.task_workers.clear();
    scheduler.task_stopped.clear();
    scheduler.region_owner.clear();
    scheduler.region_waiters.clear();
    scheduler.object_owner.clear();
    scheduler.object_waiters.clear();
    scheduler.terminated = false;
}

fn expire_timed_waiters(scheduler: &Rc<RefCell<ScheduleState>>) {
    let now = Instant::now();
    let mut expired = Vec::new();
    let mut expired_ids = Vec::new();
    let mut state = scheduler.borrow_mut();

    for waiting in state.event_waiters.values_mut() {
        let mut index = 0;
        while index < waiting.len() {
            let expired_entry = waiting[index]
                .deadline
                .is_some_and(|deadline| deadline <= now)
                && waiting[index].slot.borrow().is_some();
            if expired_entry {
                let id = waiting[index].id;
                let entry = waiting[index].slot.borrow_mut().take();
                waiting.remove(index);
                if !expired_ids.contains(&id) {
                    expired_ids.push(id);
                }
                if let Some(entry) = entry {
                    expired.push(Runnable {
                        input: ProcessInput::Timeout,
                        entry,
                    });
                }
            } else {
                index += 1;
            }
        }
    }
    for waiting in state.event_waiters.values_mut() {
        waiting
            .retain(|waiter| !expired_ids.contains(&waiter.id) || waiter.slot.borrow().is_some());
    }

    for receivers in state.receivers.values_mut() {
        let mut index = 0;
        while index < receivers.len() {
            let (id, slot, deadline) = &receivers[index];
            let expired_entry =
                deadline.is_some_and(|deadline| deadline <= now) && slot.borrow().is_some();
            if expired_entry {
                let id = *id;
                let entry = receivers[index].1.borrow_mut().take();
                receivers.remove(index);
                expired_ids.push(id);
                if let Some(entry) = entry {
                    expired.push(Runnable {
                        input: ProcessInput::Timeout,
                        entry,
                    });
                }
            } else {
                index += 1;
            }
        }
    }
    for receivers in state.receivers.values_mut() {
        receivers.retain(|(id, _, _)| !expired_ids.contains(id));
    }
    for waiters in state.region_waiters.values_mut() {
        let mut index = 0;
        while index < waiters.len() {
            if waiters[index].0.is_some_and(|deadline| deadline <= now) {
                let (_, entry) = waiters.remove(index);
                expired.push(Runnable {
                    input: ProcessInput::Timeout,
                    entry,
                });
            } else {
                index += 1;
            }
        }
    }
    state
        .region_waiters
        .retain(|_, waiters| !waiters.is_empty());
    for waiters in state.object_waiters.values_mut() {
        let mut index = 0;
        while index < waiters.len() {
            if waiters[index].0.is_some_and(|deadline| deadline <= now) {
                let (_, entry) = waiters.remove(index);
                expired.push(Runnable {
                    input: ProcessInput::Timeout,
                    entry,
                });
            } else {
                index += 1;
            }
        }
    }
    state
        .object_waiters
        .retain(|_, waiters| !waiters.is_empty());
    let mut index = 0;
    while index < state.sleepers.len() {
        if state.sleepers[index].0 <= now {
            let (_, entry) = state.sleepers.remove(index);
            expired.push(Runnable {
                input: ProcessInput::None,
                entry,
            });
        } else {
            index += 1;
        }
    }
    for buffer in state.buffers.values_mut() {
        let mut index = 0;
        while index < buffer.senders.len() {
            let expired_entry = buffer.senders[index]
                .deadline
                .is_some_and(|deadline| deadline <= now)
                && buffer.senders[index].slot.borrow().is_some();
            if expired_entry {
                let id = buffer.senders[index].id;
                let entry = buffer.senders[index].slot.borrow_mut().take();
                buffer.senders.remove(index);
                expired_ids.push(id);
                if let Some(entry) = entry {
                    expired.push(Runnable {
                        input: ProcessInput::Timeout,
                        entry,
                    });
                }
            } else {
                index += 1;
            }
        }
        let mut index = 0;
        while index < buffer.receivers.len() {
            let expired_entry = buffer.receivers[index]
                .deadline
                .is_some_and(|deadline| deadline <= now)
                && buffer.receivers[index].slot.borrow().is_some();
            if expired_entry {
                let id = buffer.receivers[index].id;
                let entry = buffer.receivers[index].slot.borrow_mut().take();
                buffer.receivers.remove(index);
                expired_ids.push(id);
                if let Some(entry) = entry {
                    expired.push(Runnable {
                        input: ProcessInput::Timeout,
                        entry,
                    });
                }
            } else {
                index += 1;
            }
        }
        buffer
            .receivers
            .retain(|receiver| !expired_ids.contains(&receiver.id));
        buffer
            .senders
            .retain(|sender| !expired_ids.contains(&sender.id));
    }
    for runnable in expired {
        state.ready.push_back(runnable);
    }
}

#[derive(Clone, Default)]
struct Scope<'a> {
    vars: HashMap<String, VarCell>,
    procs: HashMap<String, ProcRef<'a>>,
    processes: HashMap<String, ProcessRef<'a>>,
    signals: HashMap<String, Vec<Type>>,
    signal_targets: HashMap<String, Option<String>>,
    modes: HashMap<String, Type>,
    /// Names granted into this reach by directly enclosed modules.
    exports: HashMap<String, Vec<ReachBinding<'a>>>,
    /// Whether hoisted-module `SEIZE`s have been applied.
    seizes_applied: bool,
    /// Span of the nested module that owns this scope, if any.
    key: Option<Span>,
}

struct Frame {
    result_type: Option<Type>,
    result: Option<Value>,
}

#[derive(Debug)]
enum Flow {
    Normal,
    Return,
    Stop,
    Timeout,
    Exit(Option<String>),
    Goto(String),
}

#[derive(Clone, Copy)]
struct TimeSupervision {
    id: u64,
    deadline: Option<Instant>,
    pending: Option<std::time::Duration>,
}

struct Interpreter<'a> {
    profile: WidthProfile,
    /// Persistent scopes, one per module, indexed like `program.modules`.
    modules: Vec<Scope<'a>>,
    /// Call and `BEGIN` scopes, searched before the active module scope.
    locals: Vec<Scope<'a>>,
    /// Index into `locals` at each procedure-call entry.
    call_bases: Vec<usize>,
    active_module: usize,
    /// Module scope used for lookups while executing a procedure.
    active_scope_key: Option<Span>,
    /// Lowest local scope visible in the current module.
    module_floor: usize,
    depth: usize,
    yield_interval: usize,
    yield_counter: usize,
    exports: Vec<program::ExportEntry>,
    modes: Rc<crate::modes::ModeTable>,
    module_modes: Vec<HashMap<String, Type>>,
    reaches: program::ReachTree,
    modules_by_span: HashMap<Span, &'a Module>,
    proc_defs: HashMap<Span, &'a ProcDef>,
    moreta_decls: HashMap<types::MoretaId, Vec<Declaration>>,
    moreta_invariants: HashMap<types::MoretaId, Expr>,
    package_names: Vec<Option<String>>,
    /// Scopes for nested modules declared in a module body, keyed by span.
    nested_scopes: HashMap<Span, Scope<'a>>,
    process_defs: HashMap<Span, &'a ProcessDef>,
    regions: HashSet<usize>,
    process_id: usize,
    process_name: String,
    is_task_process: bool,
    region_depths: HashMap<usize, usize>,
    object_depths: HashMap<usize, usize>,
    time_supervisions: Vec<TimeSupervision>,
    next_timeout_id: u64,
    scheduler: Rc<RefCell<ScheduleState>>,
    exprs: ir::ExprTable,
    bodies: ir::BodyTable,
    proc_conditions: HashMap<Span, ir::ProcConditions>,
    refs: Rc<RefCell<Vec<Option<RefSlot>>>>,
    ref_allocated: Rc<RefCell<Vec<bool>>>,
    event_cells: EventCells,
    self_cells: Vec<VarCell>,
    self_modes: Vec<types::MoretaId>,
}

impl<'a> Interpreter<'a> {
    fn declare_modules(&mut self, program: &'a Program) -> Result<(), Error> {
        for (index, module) in program.modules.iter().enumerate() {
            let mode_names = self.module_modes[index].clone();
            let modes = Rc::clone(&self.modes);
            let mut scope = Scope {
                modes: mode_names.clone(),
                ..Scope::default()
            };
            if module.kind.is_body() {
                declare_into_scope(
                    &mut scope,
                    &module.declarations,
                    index,
                    &mode_names,
                    &modes,
                    None,
                )?;
            }
            self.modules.push(scope);
            if module.kind.is_body() {
                self.hoist_top_module(module, index)?;
            }
        }
        Ok(())
    }

    fn hoist_top_module(&mut self, module: &'a Module, index: usize) -> Result<(), Error> {
        let mut parent = std::mem::take(&mut self.modules[index]);
        let mode_names = self.module_modes[index].clone();
        self.hoist_children(module.span, &mut parent, index, &mode_names)?;
        self.modules[index] = parent;
        Ok(())
    }

    fn hoist_children(
        &mut self,
        span: Span,
        parent: &mut Scope<'a>,
        top: usize,
        mode_names: &HashMap<String, Type>,
    ) -> Result<(), Error> {
        self.hoist_reach_children(span, parent, top, mode_names, false)?;
        self.seed_reach_exports(span, parent);
        Ok(())
    }

    /// Hoist the modules that belong to `span`'s reach. Module bodies only hoist
    /// directly-enclosed modules; block reaches also hoist modules declared in the
    /// block. Names are always resolved against the live mode table.
    fn hoist_reach_children(
        &mut self,
        span: Span,
        parent: &mut Scope<'a>,
        top: usize,
        mode_names: &HashMap<String, Type>,
        include_block_children: bool,
    ) -> Result<(), Error> {
        let Some(node) = self.reaches.get(span) else {
            return Ok(());
        };
        let children: Vec<usize> = node.children.clone();
        for child_id in children {
            let Some(child_node) = self.reaches.nodes.get(child_id) else {
                continue;
            };
            if !child_node.hoisted && !include_block_children {
                continue;
            }
            let child_span = child_node.span;
            let Some(child) = self.modules_by_span.get(&child_span).copied() else {
                continue;
            };
            let child_modes = child_node.interface.modes.clone();

            let mut resolution_modes = child_modes.clone();
            resolution_modes.extend(parent.modes.clone());
            resolution_modes.extend(mode_names.clone());
            let modes = Rc::clone(&self.modes);
            let mut scope = Scope {
                modes: child_modes,
                key: Some(child_span),
                ..Scope::default()
            };
            declare_into_scope(
                &mut scope,
                &child.declarations,
                top,
                &resolution_modes,
                &modes,
                Some(child_span),
            )?;
            self.hoist_children(child_span, &mut scope, top, mode_names)?;
            self.nested_scopes.insert(child_span, scope);
        }
        Ok(())
    }

    fn seed_reach_exports(&mut self, span: Span, scope: &mut Scope<'a>) {
        let Some(node) = self.reaches.get(span) else {
            return;
        };
        let exports = node.exports.clone();
        for (name, entries) in exports {
            for entry in entries {
                let Some(owner) = self.nested_scopes.get(&entry.owner) else {
                    continue;
                };
                let binding = match entry.kind {
                    program::ReachExportKind::Var(_) => {
                        let cell = owner.vars.get(&name).cloned().or_else(|| {
                            match owner.exports.get(&name) {
                                Some(exports) => match exports.as_slice() {
                                    [ReachBinding {
                                        kind: ReachKind::Var(cell),
                                        ..
                                    }] => Some(cell.clone()),
                                    _ => None,
                                },
                                None => None,
                            }
                        });
                        let Some(cell) = cell else {
                            continue;
                        };
                        ReachBinding {
                            meta: entry.meta,
                            kind: ReachKind::Var(cell),
                        }
                    }
                    program::ReachExportKind::Proc(_) => {
                        let proc_ref = owner.procs.get(&name).copied().or_else(|| {
                            match owner.exports.get(&name) {
                                Some(exports) => match exports.as_slice() {
                                    [ReachBinding {
                                        kind: ReachKind::Proc(proc_ref),
                                        ..
                                    }] => Some(*proc_ref),
                                    _ => None,
                                },
                                None => None,
                            }
                        });
                        let Some(proc_ref) = proc_ref else {
                            continue;
                        };
                        ReachBinding {
                            meta: entry.meta,
                            kind: ReachKind::Proc(proc_ref),
                        }
                    }
                    program::ReachExportKind::Mode(ty) => ReachBinding {
                        meta: entry.meta,
                        kind: ReachKind::Mode(ty),
                    },
                };
                scope.exports.entry(name.clone()).or_default().push(binding);
            }
        }
    }

    fn apply_seizes(&mut self, program: &'a Program) -> Result<(), Error> {
        let mut imports = Vec::new();

        for (current, module) in program.modules.iter().enumerate() {
            if module.kind.is_spec() {
                continue;
            }
            let package_name = module.package_name.as_deref();
            let module_name = module.name.as_deref();

            for declaration in &module.declarations {
                let Declaration::Visibility(visibility) = declaration else {
                    continue;
                };
                if visibility.kind != VisibilityKind::Seize {
                    continue;
                }

                if visibility.all {
                    let old_prefix = program::seize_old_prefix(&visibility.prefix)
                        .map_err(|message| Error::coded("E0500", visibility.span, message))?;
                    let mut accessible: Vec<&program::ExportEntry> = self
                        .exports
                        .iter()
                        .filter(|export| export.module != current)
                        .filter(|export| export.prefix == old_prefix)
                        .filter(|export| export.is_accessible_to(package_name, module_name))
                        .collect();
                    accessible.sort_by(|left, right| {
                        left.name
                            .cmp(&right.name)
                            .then_with(|| left.package.cmp(&right.package))
                            .then_with(|| left.module.cmp(&right.module))
                    });

                    let mut names = HashSet::new();
                    for export in accessible {
                        if !names.insert(export.name.clone()) {
                            return Err(Error::coded(
                                "E0500",
                                visibility.span,
                                format!(
                                    "SEIZE ALL is ambiguous for `{}`; use a qualified SEIZE",
                                    export.name
                                ),
                            ));
                        }
                        if export.module == usize::MAX {
                            return Err(Error::coded(
                                "E0508",
                                visibility.span,
                                format!(
                                    "cannot SEIZE `{}`: external dependency is not linked",
                                    export.name
                                ),
                            ));
                        }
                        imports.push((
                            current,
                            export.name.clone(),
                            visibility.span,
                            export.module,
                            ImportKind::of(&export.kind),
                        ));
                    }
                    continue;
                }

                for name in &visibility.names {
                    let (source, local) = program::seize_name(name, &visibility.prefix)
                        .map_err(|message| Error::coded("E0500", name.span, message))?;
                    if program
                        .mode_declarations
                        .iter()
                        .any(|mode| mode.name == source.name || mode.name == local)
                    {
                        continue;
                    }
                    let export =
                        program::resolve_export(&self.exports, &source, package_name, module_name)
                            .map_err(|message| Error::coded("E0500", name.span, message))?;

                    if export.module == current {
                        return Err(Error::coded(
                            "E0508",
                            name.span,
                            format!("cannot SEIZE `{}` from the same module", name.qualified()),
                        ));
                    }
                    if export.module == usize::MAX {
                        return Err(Error::coded(
                            "E0508",
                            name.span,
                            format!(
                                "cannot SEIZE `{}`: external dependency is not linked",
                                name.qualified()
                            ),
                        ));
                    }

                    imports.push((
                        current,
                        local,
                        name.span,
                        export.module,
                        ImportKind::of(&export.kind),
                    ));
                }
            }
        }

        for (current, name, span, source, kind) in imports {
            let duplicate = match kind {
                ImportKind::Proc => {
                    let proc_ref = *self.modules[source]
                        .procs
                        .get(&name)
                        .or_else(|| match self.modules[source].exports.get(&name) {
                            Some(exports) => match exports.as_slice() {
                                [ReachBinding {
                                    kind: ReachKind::Proc(proc_ref),
                                    ..
                                }] => Some(proc_ref),
                                _ => None,
                            },
                            None => None,
                        })
                        .ok_or_else(|| {
                            Error::coded(
                                "E0508",
                                span,
                                format!("cannot SEIZE `{name}`: not a procedure"),
                            )
                        })?;
                    self.modules[current]
                        .procs
                        .insert(name.clone(), proc_ref)
                        .is_some()
                }
                ImportKind::Var => {
                    let cell = self.modules[source]
                        .vars
                        .get(&name)
                        .cloned()
                        .or_else(|| match self.modules[source].exports.get(&name) {
                            Some(exports) => match exports.as_slice() {
                                [ReachBinding {
                                    kind: ReachKind::Var(cell),
                                    ..
                                }] => Some(cell.clone()),
                                _ => None,
                            },
                            None => None,
                        })
                        .ok_or_else(|| {
                            Error::coded(
                                "E0508",
                                span,
                                format!("cannot SEIZE `{name}`: not a location"),
                            )
                        })?;
                    self.modules[current]
                        .vars
                        .insert(name.clone(), cell)
                        .is_some()
                }
                // Mode seizes are installed before declarations are collected.
                ImportKind::Mode => false,
            };
            if duplicate {
                return Err(Error::coded(
                    "E0508",
                    span,
                    format!("duplicate declaration of `{name}`"),
                ));
            }
        }

        Ok(())
    }

    fn moreta_initializer_declarations(&self, id: types::MoretaId) -> Vec<Declaration> {
        let mut declarations = Vec::new();
        for base in &self.modes.get_moreta(id).bases {
            declarations.extend(self.moreta_initializer_declarations(*base));
        }
        if let Some(own) = self.moreta_decls.get(&id) {
            declarations.extend(
                own.iter()
                    .filter(|declaration| matches!(declaration, Declaration::Var(_)))
                    .cloned(),
            );
        }
        declarations
    }

    fn create_moreta_object_with_args(
        &mut self,
        id: types::MoretaId,
        constructor_args: Vec<Value>,
        span: Span,
    ) -> Result<Value, Error> {
        if !self.moreta_decls.contains_key(&id) {
            return Err(Error::coded(
                "E0500",
                span,
                "internal: missing module mode declarations",
            ));
        }
        let initializer_declarations = self.moreta_initializer_declarations(id);
        self.locals.push(Scope::default());
        {
            let scope = self.locals.last_mut().expect("module mode scope");
            for component in &self.modes.get_moreta(id).components {
                if let crate::modes::MoretaComponent::Var { name, ty, .. } = component {
                    scope.vars.insert(
                        name.clone(),
                        Rc::new(RefCell::new(Var::new(*ty, default_value(&self.modes, *ty)))),
                    );
                }
            }
        }
        let result = (|| {
            self.initialize_declarations(&initializer_declarations)?;
            if let Some((signature, constructor_span)) = self.modes.moreta_constructor(id) {
                if signature.params.len() != constructor_args.len() {
                    return Err(Error::coded(
                        "E0500",
                        span,
                        format!(
                            "constructor expects {} argument(s), found {}",
                            signature.params.len(),
                            constructor_args.len()
                        ),
                    ));
                }
                let value = self.object_value_from_scope(id, span)?;
                let updated = self.invoke_component_on_value(
                    id,
                    constructor_span,
                    value,
                    constructor_args,
                    span,
                )?;
                self.apply_object_value_to_scope(id, updated, span)?;
            }
            self.check_moreta_invariants(id, span)
        })();
        if let Err(error) = result {
            self.locals.pop();
            return Err(error);
        }
        let scope = self.locals.pop().expect("module mode scope");
        let mut components = Vec::new();
        for component in &self.modes.get_moreta(id).components {
            if let crate::modes::MoretaComponent::Var { name, ty, .. } = component {
                let value = if let Some(cell) = scope.vars.get(name) {
                    cell.borrow().value.clone()
                } else {
                    default_value(&self.modes, *ty)
                };
                components.push((name.clone(), value));
            }
        }
        Ok(Value::Moreta {
            id: next_object_id(),
            components,
        })
    }

    fn initialize_declarations(&mut self, declarations: &[Declaration]) -> Result<(), Error> {
        for declaration in declarations {
            let Declaration::Var(vars) = declaration else {
                continue;
            };
            for var in vars {
                if let Some(init) = &var.init {
                    let value = self.eval_expr(&init.value)?;
                    self.assign_var(&var.name, value, var.span)?;
                } else if let Ok(Type::Moreta(id)) = self.resolve_mode(&var.mode) {
                    let mut args = Vec::new();
                    if let Some(actuals) = &var.constructor_args {
                        for actual in actuals {
                            args.push(self.eval_expr(actual)?);
                        }
                    }
                    let value = self.create_moreta_object_with_args(id, args, var.span)?;
                    self.assign_var(&var.name, value, var.span)?;
                }
                if let Ok(Type::Moreta(id)) = self.resolve_mode(&var.mode) {
                    if self.modes.get_moreta(id).kind == crate::ast::MoretaKind::Task {
                        if let Some(cell) = self.find_var_cell(&var.name) {
                            self.start_task_worker(cell, var.span)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn add_moreta_mode_names(&self, id: types::MoretaId, mode_names: &mut HashMap<String, Type>) {
        for component in &self.modes.get_moreta(id).components {
            if let crate::modes::MoretaComponent::Mode { name, ty, .. } = component {
                mode_names.insert(name.clone(), *ty);
            }
        }
        for base in &self.modes.get_moreta(id).bases {
            self.add_moreta_mode_names(*base, mode_names);
        }
    }

    fn declare_local(&mut self, declarations: &'a [Declaration]) -> Result<(), Error> {
        let module = self.active_module;
        let mut mode_names = self.module_modes[module].clone();
        if let Some(id) = self.self_modes.last().copied() {
            self.add_moreta_mode_names(id, &mut mode_names);
        }
        let modes = Rc::clone(&self.modes);
        let scope = self.locals.last_mut().expect("local scope");
        declare_into_scope(scope, declarations, module, &mode_names, &modes, None)
    }

    fn declare_local_vars(&mut self, declarations: &[Declaration]) -> Result<(), Error> {
        let mut mode_names = self.modules[self.active_module].modes.clone();
        let floor = self.local_floor();
        for scope in &self.locals[floor..] {
            for (name, ty) in &scope.modes {
                mode_names.insert(name.clone(), *ty);
            }
        }
        if let Some(id) = self.self_modes.last().copied() {
            self.add_moreta_mode_names(id, &mut mode_names);
        }
        let modes = Rc::clone(&self.modes);
        let scope = self.locals.last_mut().expect("local scope");
        for declaration in declarations {
            match declaration {
                Declaration::Synonym(_) => {}
                Declaration::Var(vars) => {
                    for var in vars {
                        let ty = resolve_mode_with(&var.mode, &mode_names)?;
                        if scope.vars.contains_key(&var.name) || scope.procs.contains_key(&var.name)
                        {
                            return Err(Error::coded(
                                "E0508",
                                var.span,
                                format!("duplicate declaration of `{}`", var.name),
                            ));
                        }
                        scope.vars.insert(
                            var.name.clone(),
                            Rc::new(RefCell::new(Var::new(ty, default_value(&modes, ty)))),
                        );
                    }
                }
                Declaration::Proc(proc_def) => {
                    return Err(Error::coded(
                        "E0500",
                        proc_def.span,
                        "procedure definitions inside BEGIN are not implemented",
                    ));
                }
                Declaration::ProcSignature(_)
                | Declaration::Visibility(_)
                | Declaration::Mode(_)
                | Declaration::SpecModule(_)
                | Declaration::GenericProc(_)
                | Declaration::GenericProcInstance(_)
                | Declaration::Process(_)
                | Declaration::Signal(_)
                | Declaration::GenericProcess(_)
                | Declaration::GenericProcessInstance(_) => {}
            }
        }
        Ok(())
    }

    fn run_module(&mut self, module: &'a Module) -> Result<bool, Error> {
        let body = self.bodies.get(module.span).ok_or_else(|| {
            Error::coded("E0500", module.span, "internal: missing module IR body")
        })?;
        let mut frame = Frame {
            result_type: None,
            result: None,
        };
        match self.exec_with_handler(module.span, &body, &mut frame)? {
            Flow::Stop => Ok(true),
            Flow::Normal | Flow::Return | Flow::Timeout | Flow::Exit(None) => Ok(false),
            Flow::Exit(Some(name)) => {
                if module.name.as_deref() == Some(name.as_str()) {
                    Ok(false)
                } else {
                    Err(Error::coded(
                        "E0508",
                        module.span,
                        format!("unknown EXIT label `{name}`"),
                    ))
                }
            }
            Flow::Goto(label) => Err(Error::coded(
                "E0508",
                module.span,
                format!("unknown GOTO label `{label}`"),
            )),
        }
    }

    fn exec_with_handler(
        &mut self,
        span: Span,
        stmts: &[ir::Stmt],
        frame: &mut Frame,
    ) -> Result<Flow, Error> {
        match self.exec_stmts(stmts, frame) {
            Err(error) if error.exception.is_some() => {
                let name = error.exception.as_deref().unwrap_or_default();
                if let Some(handler) = self.bodies.handler(span) {
                    if let Some(actions) = handler.alternatives.iter().find_map(|alternative| {
                        alternative
                            .exceptions
                            .iter()
                            .any(|exception| exception == name)
                            .then_some(&alternative.actions)
                    }) {
                        return self.exec_stmts(actions, frame);
                    }
                    if let Some(actions) = &handler.else_actions {
                        return self.exec_stmts(actions, frame);
                    }
                }
                Err(error)
            }
            other => other,
        }
    }

    fn resolve_text_width(
        &mut self,
        width: crate::builtins::ClauseWidth,
        io: &[ir::TextIoArg],
        io_index: &mut usize,
        span: Span,
    ) -> Result<usize, Error> {
        match width {
            crate::builtins::ClauseWidth::Fixed(width) => Ok(width),
            crate::builtins::ClauseWidth::Variable => {
                let Some(ir::TextIoArg::Value(argument)) = io.get(*io_index) else {
                    return Err(textfail(span, "missing variable width value"));
                };
                *io_index += 1;
                let value = self.eval_ir(argument)?;
                let (value, _) = self.expect_int(value, argument.span())?;
                if value < 0 {
                    return Err(textfail(span, "negative variable width"));
                }
                Ok(value as usize)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn exec_association(
        &mut self,
        op: crate::builtins::AssociationOp,
        first: &str,
        first_ref: Option<&ir::Node>,
        second: Option<&str>,
        index: Option<&ir::Node>,
        usage_node: Option<&ir::Node>,
        where_node: Option<&ir::Node>,
        value: Option<&ir::Node>,
        modify_params: &[ir::Node],
        ty: Option<Type>,
        span: Span,
    ) -> Result<Value, Error> {
        use crate::builtins::AssociationOp;
        let first_cell = self.transfer_cell(first, first_ref, span)?;
        match op {
            AssociationOp::Associate => {
                let Some(value) = value else {
                    return Err(Error::coded("E0507", span, "ASSOCIATE requires a path"));
                };
                let path = self.eval_ir(value)?;
                let Value::String(path) = path else {
                    return Err(Error::coded("E0500", span, "ASSOCIATE path must be CHARS"));
                };
                let cell = self.find_var_cell(first).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{first}`"))
                })?;
                let mut var = cell.borrow_mut();
                match &var.value {
                    Value::Association(None) => {}
                    Value::Association(Some(_)) => {
                        return Err(Error::exception(
                            "ASSOCIATEFAIL",
                            span,
                            "ASSOCIATEFAIL: association already exists",
                        ));
                    }
                    _ => {
                        return Err(Error::coded(
                            "E0507",
                            span,
                            "expected an ASSOCIATION location",
                        ))
                    }
                }
                let existing = std::path::Path::new(&path).exists();
                let readable = existing && std::fs::File::open(&path).is_ok();
                let writeable =
                    existing && std::fs::OpenOptions::new().write(true).open(&path).is_ok();
                var.value = Value::Association(Some(Rc::new(RefCell::new(AssociationState {
                    path,
                    associated: true,
                    existing,
                    readable,
                    writeable,
                    indexable: true,
                    sequencible: true,
                    variable: true,
                    connection_token: None,
                    next_token: 1,
                    position: 0,
                }))));
                Ok(Value::Undefined)
            }
            AssociationOp::IsAssociated => {
                let cell = self.find_var_cell(first).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{first}`"))
                })?;
                let var = cell.borrow();
                let Value::Association(state) = &var.value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected an ASSOCIATION location",
                    ));
                };
                Ok(Value::Bool(state.is_some()))
            }
            AssociationOp::Existing
            | AssociationOp::Readable
            | AssociationOp::Writeable
            | AssociationOp::Indexable
            | AssociationOp::Sequencible
            | AssociationOp::Variable => {
                let state = self.association_state(first, span)?;
                let state = state.borrow();
                let value = match op {
                    AssociationOp::Existing => state.existing,
                    AssociationOp::Readable => state.readable,
                    AssociationOp::Writeable => state.writeable,
                    AssociationOp::Indexable => state.indexable,
                    AssociationOp::Sequencible => state.sequencible,
                    AssociationOp::Variable => state.variable,
                    _ => unreachable!(),
                };
                Ok(Value::Bool(value))
            }
            AssociationOp::Modify => {
                let state = self.association_state(first, span)?;
                for parameter in modify_params {
                    let value = self.eval_ir(parameter)?;
                    apply_association_modify(&state, value, span)?;
                }
                Ok(Value::Undefined)
            }
            AssociationOp::Dissociate => {
                let cell = self.find_var_cell(first).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{first}`"))
                })?;
                let mut var = cell.borrow_mut();
                let Value::Association(state) = &mut var.value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected an ASSOCIATION location",
                    ));
                };
                if let Some(association) = state.take() {
                    let mut association = association.borrow_mut();
                    association.associated = false;
                    association.connection_token = None;
                    association.position = 0;
                } else {
                    return Err(Error::exception(
                        "NOTASSOCIATED",
                        span,
                        "NOTASSOCIATED: empty association",
                    ));
                }
                Ok(Value::Undefined)
            }
            AssociationOp::Create => {
                let state = self.association_state(first, span)?;
                if state.borrow().existing {
                    return Err(Error::exception(
                        "CREATEFAIL",
                        span,
                        "CREATEFAIL: file already exists",
                    ));
                }
                let path = state.borrow().path.clone();
                std::fs::write(&path, "").map_err(|error| {
                    Error::exception("CREATEFAIL", span, format!("CREATEFAIL: {error}"))
                })?;
                {
                    let mut state = state.borrow_mut();
                    state.existing = true;
                    state.readable = true;
                    state.writeable = true;
                    state.indexable = true;
                    state.sequencible = true;
                    state.variable = true;
                }
                Ok(Value::Undefined)
            }
            AssociationOp::Delete => {
                let state = self.association_state(first, span)?;
                if !state.borrow().existing {
                    return Err(Error::exception(
                        "DELETEFAIL",
                        span,
                        "DELETEFAIL: file does not exist",
                    ));
                }
                let path = state.borrow().path.clone();
                std::fs::remove_file(&path).map_err(|error| {
                    Error::exception("DELETEFAIL", span, format!("DELETEFAIL: {error}"))
                })?;
                {
                    let mut state = state.borrow_mut();
                    state.existing = false;
                    state.readable = false;
                    state.writeable = false;
                }
                Ok(Value::Undefined)
            }
            AssociationOp::Connect => {
                let Some(second) = second else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "CONNECT requires an association",
                    ));
                };
                let association = self.association_state(second, span)?;
                let usage_explicit = usage_node.is_some();
                let usage = match usage_node {
                    Some(node) => {
                        let value = self.eval_ir(node)?;
                        let Value::Set(value) = value else {
                            return Err(Error::coded(
                                "E0500",
                                span,
                                "CONNECT usage must be a USAGE value",
                            ));
                        };
                        value
                    }
                    None => USAGE_READWRITE,
                };
                let where_value = match where_node {
                    Some(node) => {
                        let value = self.eval_ir(node)?;
                        let Value::Set(value) = value else {
                            return Err(Error::coded(
                                "E0500",
                                span,
                                "CONNECT where must be a WHERE value",
                            ));
                        };
                        value
                    }
                    None => WHERE_FIRST,
                };
                let cell = first_cell.clone();
                let (indexed, index_range, is_text, record) = {
                    let var = cell.borrow();
                    match var.ty {
                        Type::Access(access) => {
                            match &var.value {
                                Value::Access(None) | Value::Access(Some(_)) => {}
                                _ => {
                                    return Err(Error::coded(
                                        "E0507",
                                        span,
                                        "expected an ACCESS location",
                                    ))
                                }
                            }
                            (access.indexed, access.index, false, access.record)
                        }
                        Type::Text {
                            indexed,
                            index,
                            wide,
                            ..
                        } => {
                            if var.text.is_none() {
                                return Err(Error::coded(
                                    "E0507",
                                    span,
                                    "text location has no access state",
                                ));
                            }
                            (
                                indexed,
                                index,
                                true,
                                types::AccessRecord::Scalar(if wide {
                                    types::Scalar::WString
                                } else {
                                    types::Scalar::String
                                }),
                            )
                        }
                        _ => {
                            return Err(Error::coded(
                                "E0507",
                                span,
                                "expected an ACCESS or TEXT location",
                            ))
                        }
                    }
                };
                let (
                    existing,
                    readable,
                    writeable,
                    indexable_attr,
                    sequencible,
                    connection_token,
                    previous_position,
                ) = {
                    let association = association.borrow();
                    (
                        association.existing,
                        association.readable,
                        association.writeable,
                        association.indexable,
                        association.sequencible,
                        association.connection_token,
                        association.position,
                    )
                };
                if !existing {
                    return Err(Error::exception(
                        "CONNECTFAIL",
                        span,
                        "CONNECTFAIL: association has no existing file",
                    ));
                }
                let usable = match usage {
                    USAGE_READONLY => readable,
                    USAGE_WRITEONLY => writeable,
                    USAGE_READWRITE => readable && writeable,
                    _ => false,
                };
                if !usable {
                    return Err(Error::exception(
                        "CONNECTFAIL",
                        span,
                        "CONNECTFAIL: association usage attributes do not allow this connection",
                    ));
                }
                if indexed && !indexable_attr {
                    return Err(Error::exception(
                        "CONNECTFAIL",
                        span,
                        "CONNECTFAIL: association is not indexable",
                    ));
                }
                if !indexed && !sequencible {
                    return Err(Error::exception(
                        "CONNECTFAIL",
                        span,
                        "CONNECTFAIL: association is not sequencible",
                    ));
                }
                if !indexed && usage_explicit && usage == USAGE_READWRITE {
                    return Err(Error::exception(
                        "CONNECTFAIL",
                        span,
                        "CONNECTFAIL: sequential access cannot be READWRITE",
                    ));
                }
                let path = association.borrow().path.clone();
                let contents = std::fs::read_to_string(&path).map_err(|error| {
                    Error::exception("READFAIL", span, format!("READFAIL: {error}"))
                })?;
                let file_len = contents.lines().count() as i128;
                let base = match where_value {
                    WHERE_FIRST => 0,
                    WHERE_SAME => {
                        if connection_token.is_none() {
                            return Err(Error::exception(
                                "CONNECTFAIL",
                                span,
                                "CONNECTFAIL: SAME requires an existing connection",
                            ));
                        }
                        previous_position
                    }
                    WHERE_LAST => file_len,
                    _ => return Err(Error::coded("E0500", span, "internal: invalid WHERE value")),
                };
                let position = match index {
                    Some(index) => {
                        let value = self.eval_ir(index)?;
                        let (value, _) = self.expect_int(value, index.span())?;
                        check_index_range(index_range, value, span)?;
                        let lower = index_range.map(|range| range.low).unwrap_or(0);
                        base + value - lower
                    }
                    None => base,
                };
                if !indexed && usage == USAGE_WRITEONLY {
                    truncate_lines(&path, position.max(0) as usize).map_err(|error| {
                        Error::exception("CONNECTFAIL", span, format!("CONNECTFAIL: {error}"))
                    })?;
                }
                let token = {
                    let mut association = association.borrow_mut();
                    association.next_token = association.next_token.wrapping_add(1);
                    association.connection_token = Some(association.next_token);
                    association.position = position;
                    association.indexable |= indexed;
                    association.next_token
                };
                let mut var = cell.borrow_mut();
                let state = Rc::new(RefCell::new(AccessState {
                    association: Some(association),
                    association_name: Some(second.to_owned()),
                    indexed,
                    index_range,
                    record,
                    position,
                    usage,
                    out_of_file: false,
                    connection_token: token,
                }));
                if is_text {
                    let text = var.text.clone().expect("text location has text state");
                    let access = text.borrow().access.clone();
                    access.borrow_mut().value = Value::Access(Some(state));
                } else {
                    var.value = Value::Access(Some(state));
                }
                Ok(Value::Undefined)
            }
            AssociationOp::Disconnect => {
                let state = self.access_state_cell(&first_cell, span)?;
                {
                    let state = state.borrow();
                    if let Some(association) = &state.association {
                        let mut association = association.borrow_mut();
                        if association.connection_token == Some(state.connection_token) {
                            association.connection_token = None;
                            association.position = state.position;
                        }
                    }
                }
                let mut var = first_cell.borrow_mut();
                let is_text = matches!(var.ty, Type::Text { .. });
                if is_text {
                    let text = var.text.clone().expect("text location has text state");
                    let access = text.borrow().access.clone();
                    let mut access = access.borrow_mut();
                    let Value::Access(connected) = &mut access.value else {
                        return Err(Error::coded(
                            "E0507",
                            span,
                            "expected an ACCESS or TEXT location",
                        ));
                    };
                    *connected = None;
                } else {
                    let Value::Access(connected) = &mut var.value else {
                        return Err(Error::coded(
                            "E0507",
                            span,
                            "expected an ACCESS or TEXT location",
                        ));
                    };
                    *connected = None;
                }
                Ok(Value::Undefined)
            }
            AssociationOp::GetAssociation => {
                let cell = first_cell.clone();
                let association_name = {
                    let var = cell.borrow();
                    match &var.value {
                        Value::Access(state) => state.as_ref().and_then(|state| {
                            let state = state.borrow();
                            if self.access_is_connected(&state) {
                                state.association_name.clone()
                            } else {
                                None
                            }
                        }),
                        _ if matches!(var.ty, Type::Text { .. }) => {
                            var.text.as_ref().and_then(|text| {
                                let access = text.borrow().access.clone();
                                let access = access.borrow();
                                match &access.value {
                                    Value::Access(Some(state)) => {
                                        let state = state.borrow();
                                        if self.access_is_connected(&state) {
                                            state.association_name.clone()
                                        } else {
                                            None
                                        }
                                    }
                                    _ => None,
                                }
                            })
                        }
                        _ => {
                            return Err(Error::coded(
                                "E0507",
                                span,
                                "expected an ACCESS or TEXT location",
                            ))
                        }
                    }
                };
                let Some(association_name) = association_name else {
                    return Ok(Value::Ref(None));
                };
                let association_cell = self.find_var_cell(&association_name).ok_or_else(|| {
                    Error::coded(
                        "E0505",
                        span,
                        format!("unknown association variable `{association_name}`"),
                    )
                })?;
                Ok(Value::Ref(Some(self.intern_ref(association_cell, false))))
            }
            AssociationOp::GetUsage => {
                let access = self.access_state_cell(&first_cell, span)?;
                let usage = access.borrow().usage;
                Ok(Value::Set(usage))
            }
            AssociationOp::OutOfFile => {
                let access = self.access_state_cell(&first_cell, span)?;
                let out_of_file = access.borrow().out_of_file;
                Ok(Value::Bool(out_of_file))
            }
            AssociationOp::ReadRecord => {
                let access = self.access_state(first, span)?;
                let (association, indexed, range, current, usage, out_of_file, record_mode) = {
                    let access = access.borrow();
                    let Some(association) = access.association.clone() else {
                        return Err(Error::exception(
                            "NOTCONNECTED",
                            span,
                            "NOTCONNECTED: access location is not connected",
                        ));
                    };
                    (
                        association,
                        access.indexed,
                        access.index_range,
                        access.position,
                        access.usage,
                        access.out_of_file,
                        access.record,
                    )
                };
                if usage == USAGE_WRITEONLY {
                    return Err(Error::exception(
                        "READFAIL",
                        span,
                        "READFAIL: access location is write-only",
                    ));
                }
                if !indexed && out_of_file {
                    return Err(Error::exception(
                        "READFAIL",
                        span,
                        "READFAIL: access location is at end of file",
                    ));
                }
                let position = match index {
                    Some(index) => {
                        let value = self.eval_ir(index)?;
                        let (value, _) = self.expect_int(value, index.span())?;
                        check_index_range(range, value, span)?;
                        value
                    }
                    None => current,
                };
                if indexed {
                    check_index_range(range, position, span)?;
                }
                if position < 0 {
                    return Err(Error::exception(
                        "RANGEFAIL",
                        span,
                        "RANGEFAIL: negative record index",
                    ));
                }
                let path = association.borrow().path.clone();
                let contents = std::fs::read_to_string(&path).map_err(|error| {
                    Error::exception("READFAIL", span, format!("READFAIL: {error}"))
                })?;
                let lines: Vec<&str> = contents.lines().collect();
                let Some(record) = lines.get(position as usize) else {
                    access.borrow_mut().out_of_file = true;
                    return Ok(Value::Undefined);
                };
                access.borrow_mut().out_of_file = false;
                self.set_access_position(&access, position + 1);
                let record_ty = record_mode.to_type();
                let record = if record_mode.is_line_string() {
                    self.convert(Value::String((*record).to_owned()), record_ty, span)?
                } else {
                    let bytes = decode_hex_record(record, span)?;
                    if crate::modes::access_record_byte_copyable(record_mode, &self.modes) {
                        let expected = self.type_size(record_ty).ok_or_else(|| {
                            Error::coded("E0500", span, "internal: unsupported record mode size")
                        })? as usize;
                        if bytes.len() != expected {
                            return Err(Error::exception(
                                "READFAIL",
                                span,
                                "READFAIL: record size does not match record mode",
                            ));
                        }
                        self.decode_record_value(record_ty, &bytes, span)?
                    } else {
                        let mut cursor = 0usize;
                        let value = self.decode_record_value_extended(
                            record_ty,
                            &bytes,
                            &mut cursor,
                            span,
                        )?;
                        if cursor != bytes.len() {
                            return Err(Error::exception(
                                "READFAIL",
                                span,
                                "READFAIL: record size does not match record mode",
                            ));
                        }
                        value
                    }
                };
                if let Some(target) = second {
                    self.assign_var(target, record, span)?;
                    Ok(Value::Undefined)
                } else {
                    let _ = ty;
                    Ok(record)
                }
            }
            AssociationOp::WriteRecord => {
                let Some(value) = value else {
                    return Err(Error::coded("E0507", span, "WRITERECORD requires a value"));
                };
                let access = self.access_state(first, span)?;
                let (association, indexed, range, current, usage, record_mode) = {
                    let access = access.borrow();
                    let Some(association) = access.association.clone() else {
                        return Err(Error::exception(
                            "NOTCONNECTED",
                            span,
                            "NOTCONNECTED: access location is not connected",
                        ));
                    };
                    (
                        association,
                        access.indexed,
                        access.index_range,
                        access.position,
                        access.usage,
                        access.record,
                    )
                };
                let record_ty = record_mode.to_type();
                let value = self.eval_ir(value)?;
                let value = self.convert(value, record_ty, span)?;
                let record = if record_mode.is_line_string() {
                    match value {
                        Value::String(record) => record,
                        _ => {
                            return Err(Error::coded(
                                "E0500",
                                span,
                                "WRITERECORD value must be a character string",
                            ))
                        }
                    }
                } else if crate::modes::access_record_byte_copyable(record_mode, &self.modes) {
                    let size = self.type_size(record_ty).ok_or_else(|| {
                        Error::coded("E0500", span, "internal: unsupported record mode size")
                    })? as usize;
                    let mut bytes = vec![0u8; size];
                    self.encode_record_value(record_ty, &value, &mut bytes, 0, span)?;
                    encode_hex_record(&bytes)
                } else {
                    let mut bytes = Vec::new();
                    self.encode_record_value_extended(record_ty, &value, &mut bytes, span)?;
                    encode_hex_record(&bytes)
                };
                if usage == USAGE_READONLY {
                    return Err(Error::exception(
                        "WRITEFAIL",
                        span,
                        "WRITEFAIL: access location is read-only",
                    ));
                }
                let path = association.borrow().path.clone();
                if indexed || index.is_some() {
                    let position = match index {
                        Some(index) => {
                            let value = self.eval_ir(index)?;
                            let (value, _) = self.expect_int(value, index.span())?;
                            value
                        }
                        None => current,
                    };
                    check_index_range(range, position, span)?;
                    if position < 0 {
                        return Err(Error::exception(
                            "RANGEFAIL",
                            span,
                            "RANGEFAIL: negative record index",
                        ));
                    }
                    write_line_at(&path, position as usize, &record).map_err(|error| {
                        Error::exception("WRITEFAIL", span, format!("WRITEFAIL: {error}"))
                    })?;
                    self.set_access_position(&access, position + 1);
                } else {
                    use std::io::Write as _;
                    let mut file = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                        .map_err(|error| {
                            Error::exception("WRITEFAIL", span, format!("WRITEFAIL: {error}"))
                        })?;
                    writeln!(file, "{record}").map_err(|error| {
                        Error::exception("WRITEFAIL", span, format!("WRITEFAIL: {error}"))
                    })?;
                    let next = access.borrow().position + 1;
                    self.set_access_position(&access, next);
                }
                Ok(Value::Undefined)
            }
        }
    }

    fn encode_record_value(
        &self,
        ty: Type,
        value: &Value,
        out: &mut [u8],
        offset: usize,
        span: Span,
    ) -> Result<(), Error> {
        match ty {
            Type::Int(_) | Type::IntLiteral | Type::Range { .. } => {
                let Value::Int { value, .. } = value else {
                    return Err(Error::coded("E0507", span, "expected integer record value"));
                };
                let value = i64::try_from(*value)
                    .map_err(|_| Error::coded("E0502", span, "record integer overflow"))?;
                out[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            }
            Type::Float => {
                let Value::Float(value) = value else {
                    return Err(Error::coded("E0507", span, "expected FLOAT record value"));
                };
                out[offset..offset + 8].copy_from_slice(&value.to_bits().to_le_bytes());
            }
            Type::Bool => {
                let Value::Bool(value) = value else {
                    return Err(Error::coded("E0507", span, "expected BOOL record value"));
                };
                out[offset] = u8::from(*value);
            }
            Type::Char | Type::WChar => {
                let Value::Char(value) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected character record value",
                    ));
                };
                out[offset..offset + 4].copy_from_slice(&(*value as u32).to_le_bytes());
            }
            Type::Struct(id) => {
                let Value::Struct(fields) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected structure record value",
                    ));
                };
                let mut cursor = offset;
                for field in &self.modes.get(id).fields {
                    let align = self.type_align(field.ty).unwrap_or(1) as usize;
                    cursor = cursor.div_ceil(align) * align;
                    let field_value = fields
                        .iter()
                        .find(|(name, _)| name == &field.name)
                        .map(|(_, value)| value)
                        .ok_or_else(|| {
                            Error::coded(
                                "E0507",
                                span,
                                format!("missing field `{}` in record value", field.name),
                            )
                        })?;
                    self.encode_record_value(field.ty, field_value, out, cursor, span)?;
                    cursor += self.type_size(field.ty).unwrap_or(0) as usize;
                }
            }
            Type::Array(array) => {
                let Value::Array { values, .. } = value else {
                    return Err(Error::coded("E0507", span, "expected array record value"));
                };
                let element_ty = array.element.ty();
                let element_size = self.type_size(element_ty).unwrap_or(0) as usize;
                for (index, item) in values.iter().enumerate() {
                    self.encode_record_value(
                        element_ty,
                        item,
                        out,
                        offset + index * element_size,
                        span,
                    )?;
                }
            }
            Type::MultiArray(array) => {
                let Value::Array { values, .. } = value else {
                    return Err(Error::coded("E0507", span, "expected array record value"));
                };
                let element_ty = array.element.ty();
                let element_size = self.type_size(element_ty).unwrap_or(0) as usize;
                for (index, item) in values.iter().enumerate() {
                    self.encode_record_value(
                        element_ty,
                        item,
                        out,
                        offset + index * element_size,
                        span,
                    )?;
                }
            }
            other => {
                return Err(Error::coded(
                    "E0507",
                    span,
                    format!("unsupported record mode {}", other.describe()),
                ))
            }
        }
        Ok(())
    }

    fn decode_record_value(&self, ty: Type, bytes: &[u8], span: Span) -> Result<Value, Error> {
        self.decode_record_value_at(ty, bytes, 0, span)
    }

    fn decode_record_value_at(
        &self,
        ty: Type,
        bytes: &[u8],
        offset: usize,
        span: Span,
    ) -> Result<Value, Error> {
        match ty {
            Type::Int(kind) => Ok(Value::Int {
                value: i64::from_le_bytes(
                    bytes[offset..offset + 8]
                        .try_into()
                        .map_err(|_| Error::coded("E0507", span, "truncated integer record"))?,
                ) as i128,
                kind: Some(kind),
            }),
            Type::IntLiteral => Ok(Value::Int {
                value: i64::from_le_bytes(
                    bytes[offset..offset + 8]
                        .try_into()
                        .map_err(|_| Error::coded("E0507", span, "truncated integer record"))?,
                ) as i128,
                kind: None,
            }),
            Type::Range { .. } => Ok(Value::Int {
                value: i64::from_le_bytes(
                    bytes[offset..offset + 8]
                        .try_into()
                        .map_err(|_| Error::coded("E0507", span, "truncated integer record"))?,
                ) as i128,
                kind: None,
            }),
            Type::Float => Ok(Value::Float(f64::from_bits(u64::from_le_bytes(
                bytes[offset..offset + 8]
                    .try_into()
                    .map_err(|_| Error::coded("E0507", span, "truncated FLOAT record"))?,
            )))),
            Type::Bool => Ok(Value::Bool(bytes[offset] != 0)),
            Type::Char => Ok(Value::Char(
                char::from_u32(u32::from_le_bytes(
                    bytes[offset..offset + 4]
                        .try_into()
                        .map_err(|_| Error::coded("E0507", span, "truncated CHAR record"))?,
                ))
                .unwrap_or('\0'),
            )),
            Type::WChar => Ok(Value::Char(
                char::from_u32(u32::from_le_bytes(
                    bytes[offset..offset + 4]
                        .try_into()
                        .map_err(|_| Error::coded("E0507", span, "truncated WCHAR record"))?,
                ))
                .unwrap_or('\0'),
            )),
            Type::Struct(id) => {
                let mut fields = Vec::new();
                let mut cursor = offset;
                for field in &self.modes.get(id).fields {
                    let align = self.type_align(field.ty).unwrap_or(1) as usize;
                    cursor = cursor.div_ceil(align) * align;
                    let value = self.decode_record_value_at(field.ty, bytes, cursor, span)?;
                    fields.push((field.name.clone(), value));
                    cursor += self.type_size(field.ty).unwrap_or(0) as usize;
                }
                Ok(Value::Struct(fields))
            }
            Type::Array(array) => {
                let element_ty = array.element.ty();
                let element_size = self.type_size(element_ty).unwrap_or(0) as usize;
                let count = (array.high - array.low + 1).max(0) as usize;
                let mut values = Vec::with_capacity(count);
                for index in 0..count {
                    values.push(self.decode_record_value_at(
                        element_ty,
                        bytes,
                        offset + index * element_size,
                        span,
                    )?);
                }
                Ok(Value::Array {
                    low: array.low,
                    values,
                })
            }
            Type::MultiArray(array) => {
                let element_ty = array.element.ty();
                let element_size = self.type_size(element_ty).unwrap_or(0) as usize;
                let count = array.total_len().max(0) as usize;
                let mut values = Vec::with_capacity(count);
                for index in 0..count {
                    values.push(self.decode_record_value_at(
                        element_ty,
                        bytes,
                        offset + index * element_size,
                        span,
                    )?);
                }
                Ok(Value::Array {
                    low: array.dimensions()[0].low,
                    values,
                })
            }
            other => Err(Error::coded(
                "E0507",
                span,
                format!("unsupported record mode {}", other.describe()),
            )),
        }
    }

    fn encode_record_value_extended(
        &mut self,
        ty: Type,
        value: &Value,
        out: &mut Vec<u8>,
        span: Span,
    ) -> Result<(), Error> {
        match ty {
            Type::Int(_) | Type::IntLiteral | Type::Range { .. } => {
                let Value::Int { value, .. } = value else {
                    return Err(Error::coded("E0507", span, "expected integer record value"));
                };
                let value = i64::try_from(*value)
                    .map_err(|_| Error::coded("E0502", span, "record integer overflow"))?;
                out.extend_from_slice(&value.to_le_bytes());
            }
            Type::Set(_) => {
                let Value::Set(value) = value else {
                    return Err(Error::coded("E0507", span, "expected set record value"));
                };
                let value = i64::try_from(*value)
                    .map_err(|_| Error::coded("E0502", span, "record set overflow"))?;
                out.extend_from_slice(&value.to_le_bytes());
            }
            Type::Float => {
                let Value::Float(value) = value else {
                    return Err(Error::coded("E0507", span, "expected FLOAT record value"));
                };
                out.extend_from_slice(&value.to_bits().to_le_bytes());
            }
            Type::Bool => {
                let Value::Bool(value) = value else {
                    return Err(Error::coded("E0507", span, "expected BOOL record value"));
                };
                out.push(u8::from(*value));
            }
            Type::Char | Type::WChar => {
                let Value::Char(value) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected character record value",
                    ));
                };
                out.extend_from_slice(&(*value as u32).to_le_bytes());
            }
            Type::String
            | Type::BoundedString { .. }
            | Type::WString
            | Type::WBoundedString { .. } => {
                let Value::String(value) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected a character string record value",
                    ));
                };
                out.extend_from_slice(&(value.len() as u64).to_le_bytes());
                out.extend_from_slice(value.as_bytes());
            }
            Type::Bits | Type::BoundedBits { .. } => {
                let Value::Bits(value) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected a bit string record value",
                    ));
                };
                out.extend_from_slice(&(value.len() as u64).to_le_bytes());
                out.extend_from_slice(value.as_bytes());
            }
            Type::PowerSet(_) => {
                let Value::PowerSet(value) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected a powerset record value",
                    ));
                };
                out.extend_from_slice(&(value.len() as u64).to_le_bytes());
                for item in value {
                    let item = i64::try_from(*item)
                        .map_err(|_| Error::coded("E0502", span, "record powerset overflow"))?;
                    out.extend_from_slice(&item.to_le_bytes());
                }
            }
            Type::Ref(target) | Type::Row(target) => {
                let Value::Ref(handle) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected a reference record value",
                    ));
                };
                let Some(handle) = handle else {
                    out.push(0);
                    return Ok(());
                };
                let slot = self
                    .refs
                    .borrow()
                    .get(*handle)
                    .cloned()
                    .flatten()
                    .ok_or_else(|| {
                        Error::exception("EMPTY", span, "EMPTY: reference lifetime has ended")
                    })?;
                out.push(1);
                let referent = self.read_slot(&slot, span)?;
                self.encode_record_value_extended(target.ty(), &referent, out, span)?;
            }
            Type::Ptr => {
                let Value::Ref(handle) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected a reference record value",
                    ));
                };
                if handle.is_some() {
                    return Err(Error::exception(
                        "WRITEFAIL",
                        span,
                        "WRITEFAIL: non-null PTR record value is not supported",
                    ));
                }
                out.push(0);
            }
            Type::Struct(id) => {
                let Value::Struct(fields) = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected structure record value",
                    ));
                };
                let mode_fields = self
                    .modes
                    .get(id)
                    .fields
                    .iter()
                    .map(|field| (field.name.clone(), field.ty))
                    .collect::<Vec<_>>();
                for (name, ty) in mode_fields {
                    let field_value = fields
                        .iter()
                        .find(|(field, _)| field == &name)
                        .map(|(_, value)| value)
                        .ok_or_else(|| {
                            Error::coded(
                                "E0507",
                                span,
                                format!("missing field `{name}` in record value"),
                            )
                        })?;
                    self.encode_record_value_extended(ty, field_value, out, span)?;
                }
            }
            Type::Moreta(id) => {
                let Value::Moreta { components, .. } = value else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "expected a module-mode record value",
                    ));
                };
                let mode_components = self
                    .modes
                    .get_moreta(id)
                    .components
                    .iter()
                    .filter_map(|component| match component {
                        crate::modes::MoretaComponent::Var { name, ty, .. } => {
                            Some((name.clone(), *ty))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                for (name, ty) in mode_components {
                    let field_value = components
                        .iter()
                        .find(|(field, _)| field == &name)
                        .map(|(_, value)| value)
                        .ok_or_else(|| {
                            Error::coded(
                                "E0507",
                                span,
                                format!("missing component `{name}` in record value"),
                            )
                        })?;
                    self.encode_record_value_extended(ty, field_value, out, span)?;
                }
            }
            Type::Array(array) => {
                let Value::Array { values, .. } = value else {
                    return Err(Error::coded("E0507", span, "expected array record value"));
                };
                let element_ty = array.element.ty();
                for item in values {
                    self.encode_record_value_extended(element_ty, item, out, span)?;
                }
            }
            Type::MultiArray(array) => {
                let Value::Array { values, .. } = value else {
                    return Err(Error::coded("E0507", span, "expected array record value"));
                };
                let element_ty = array.element.ty();
                for item in values {
                    self.encode_record_value_extended(element_ty, item, out, span)?;
                }
            }
            other => {
                return Err(Error::coded(
                    "E0507",
                    span,
                    format!("unsupported record mode {}", other.describe()),
                ))
            }
        }
        Ok(())
    }

    fn decode_record_value_extended(
        &mut self,
        ty: Type,
        bytes: &[u8],
        cursor: &mut usize,
        span: Span,
    ) -> Result<Value, Error> {
        let take = |cursor: &mut usize, count: usize| -> Result<&[u8], Error> {
            let end = cursor
                .checked_add(count)
                .ok_or_else(|| Error::exception("READFAIL", span, "READFAIL: malformed record"))?;
            let slice = bytes.get(*cursor..end).ok_or_else(|| {
                Error::exception(
                    "READFAIL",
                    span,
                    "READFAIL: record size does not match record mode",
                )
            })?;
            *cursor = end;
            Ok(slice)
        };
        let read_u64 = |cursor: &mut usize| -> Result<u64, Error> {
            let raw: [u8; 8] = take(cursor, 8)?
                .try_into()
                .map_err(|_| Error::exception("READFAIL", span, "READFAIL: malformed record"))?;
            Ok(u64::from_le_bytes(raw))
        };
        let value = match ty {
            Type::Int(_) | Type::IntLiteral | Type::Range { .. } => Value::Int {
                value: read_u64(cursor)? as i64 as i128,
                kind: None,
            },
            Type::Set(_) => Value::Set(read_u64(cursor)? as i64 as i128),
            Type::Float => {
                let raw = read_u64(cursor)?;
                Value::Float(f64::from_bits(raw))
            }
            Type::Bool => {
                let raw: [u8; 1] = take(cursor, 1)?.try_into().map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: malformed record")
                })?;
                Value::Bool(raw[0] != 0)
            }
            Type::Char | Type::WChar => {
                let raw: [u8; 4] = take(cursor, 4)?.try_into().map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: malformed record")
                })?;
                let code = u32::from_le_bytes(raw);
                Value::Char(char::from_u32(code).ok_or_else(|| {
                    Error::exception("READFAIL", span, "READFAIL: malformed character in record")
                })?)
            }
            Type::String
            | Type::BoundedString { .. }
            | Type::WString
            | Type::WBoundedString { .. } => {
                let length = read_u64(cursor)?;
                let length = usize::try_from(length).map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: record string is too long")
                })?;
                let raw = take(cursor, length)?;
                let text = std::str::from_utf8(raw).map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: malformed string in record")
                })?;
                Value::String(text.to_owned())
            }
            Type::Bits | Type::BoundedBits { .. } => {
                let length = read_u64(cursor)?;
                let length = usize::try_from(length).map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: record bit string is too long")
                })?;
                let raw = take(cursor, length)?;
                let text = std::str::from_utf8(raw).map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: malformed bit string in record")
                })?;
                if !text.bytes().all(|byte| matches!(byte, b'0' | b'1')) {
                    return Err(Error::exception(
                        "READFAIL",
                        span,
                        "READFAIL: malformed bit string in record",
                    ));
                }
                Value::Bits(text.to_owned())
            }
            Type::PowerSet(_) => {
                let count = read_u64(cursor)?;
                let count = usize::try_from(count).map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: record powerset is too large")
                })?;
                if count > bytes.len().saturating_sub(*cursor) / 8 {
                    return Err(Error::exception(
                        "READFAIL",
                        span,
                        "READFAIL: record size does not match record mode",
                    ));
                }
                let mut set = std::collections::BTreeSet::new();
                for _ in 0..count {
                    set.insert(read_u64(cursor)? as i64 as i128);
                }
                Value::PowerSet(set)
            }
            Type::Ref(target) | Type::Row(target) => {
                let tag: [u8; 1] = take(cursor, 1)?.try_into().map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: malformed record")
                })?;
                match tag[0] {
                    0 => Value::Ref(None),
                    1 => {
                        let referent =
                            self.decode_record_value_extended(target.ty(), bytes, cursor, span)?;
                        let cell = Rc::new(RefCell::new(Var::new(target.ty(), referent)));
                        let handle = self.intern_ref(cell, false);
                        Value::Ref(Some(handle))
                    }
                    _ => {
                        return Err(Error::exception(
                            "READFAIL",
                            span,
                            "READFAIL: malformed reference in record",
                        ))
                    }
                }
            }
            Type::Ptr => {
                let tag: [u8; 1] = take(cursor, 1)?.try_into().map_err(|_| {
                    Error::exception("READFAIL", span, "READFAIL: malformed record")
                })?;
                if tag[0] != 0 {
                    return Err(Error::exception(
                        "READFAIL",
                        span,
                        "READFAIL: non-null PTR in record is not supported",
                    ));
                }
                Value::Ref(None)
            }
            Type::Struct(id) => {
                let mut fields = Vec::new();
                let mode_fields = self
                    .modes
                    .get(id)
                    .fields
                    .iter()
                    .map(|field| (field.name.clone(), field.ty))
                    .collect::<Vec<_>>();
                for (name, ty) in mode_fields {
                    let value = self.decode_record_value_extended(ty, bytes, cursor, span)?;
                    fields.push((name, value));
                }
                Value::Struct(fields)
            }
            Type::Moreta(id) => {
                let mut components = Vec::new();
                let mode_components = self
                    .modes
                    .get_moreta(id)
                    .components
                    .iter()
                    .filter_map(|component| match component {
                        crate::modes::MoretaComponent::Var { name, ty, .. } => {
                            Some((name.clone(), *ty))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                for (name, ty) in mode_components {
                    let value = self.decode_record_value_extended(ty, bytes, cursor, span)?;
                    components.push((name, value));
                }
                Value::Moreta {
                    id: id.0,
                    components,
                }
            }
            Type::Array(array) => {
                let element_ty = array.element.ty();
                let count = (array.high - array.low + 1).max(0) as usize;
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    values
                        .push(self.decode_record_value_extended(element_ty, bytes, cursor, span)?);
                }
                Value::Array {
                    low: array.low,
                    values,
                }
            }
            Type::MultiArray(array) => {
                let element_ty = array.element.ty();
                let count = array.total_len().max(0) as usize;
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    values
                        .push(self.decode_record_value_extended(element_ty, bytes, cursor, span)?);
                }
                Value::Array {
                    low: array.dimensions()[0].low,
                    values,
                }
            }
            other => {
                return Err(Error::coded(
                    "E0507",
                    span,
                    format!("unsupported record mode {}", other.describe()),
                ))
            }
        };
        if matches!(
            ty,
            Type::Int(_)
                | Type::Range { .. }
                | Type::Char
                | Type::WChar
                | Type::String
                | Type::BoundedString { .. }
                | Type::WString
                | Type::WBoundedString { .. }
                | Type::Bits
                | Type::BoundedBits { .. }
        ) {
            self.convert(value, ty, span)
        } else {
            Ok(value)
        }
    }

    fn association_state(
        &self,
        name: &str,
        span: Span,
    ) -> Result<Rc<RefCell<AssociationState>>, Error> {
        let cell = self
            .find_var_cell(name)
            .ok_or_else(|| Error::coded("E0505", span, format!("unknown variable `{name}`")))?;
        let var = cell.borrow();
        let Value::Association(Some(state)) = &var.value else {
            return Err(Error::exception(
                "NOTASSOCIATED",
                span,
                "NOTASSOCIATED: empty association",
            ));
        };
        Ok(state.clone())
    }

    fn transfer_cell(
        &mut self,
        first: &str,
        first_ref: Option<&ir::Node>,
        span: Span,
    ) -> Result<VarCell, Error> {
        if let Some(reference) = first_ref {
            return match self.eval_reference(reference, span)? {
                RefSlot::Cell(cell) => Ok(cell),
                RefSlot::Path { .. } => Err(Error::coded(
                    "E0507",
                    span,
                    "transfer location must be a simple location",
                )),
            };
        }
        self.find_var_cell(first)
            .ok_or_else(|| Error::coded("E0505", span, format!("unknown variable `{first}`")))
    }

    fn ensure_access_connected(
        &self,
        state: &Rc<RefCell<AccessState>>,
        span: Span,
    ) -> Result<(), Error> {
        let state = state.borrow();
        let connected = match &state.association {
            Some(association) => {
                let association = association.borrow();
                association.associated
                    && association.connection_token == Some(state.connection_token)
            }
            None => false,
        };
        if connected {
            Ok(())
        } else {
            Err(Error::exception(
                "NOTCONNECTED",
                span,
                "NOTCONNECTED: access location is not connected",
            ))
        }
    }

    fn access_is_connected(&self, state: &AccessState) -> bool {
        match &state.association {
            Some(association) => {
                let association = association.borrow();
                association.associated
                    && association.connection_token == Some(state.connection_token)
            }
            None => false,
        }
    }

    fn set_access_position(&self, access: &Rc<RefCell<AccessState>>, position: i128) {
        let (association, token) = {
            let mut state = access.borrow_mut();
            state.position = position;
            (state.association.clone(), state.connection_token)
        };
        if let Some(association) = association {
            let mut association = association.borrow_mut();
            if association.connection_token == Some(token) {
                association.position = position;
            }
        }
    }

    fn access_state_cell(
        &self,
        cell: &VarCell,
        span: Span,
    ) -> Result<Rc<RefCell<AccessState>>, Error> {
        let var = cell.borrow();
        let state = match &var.value {
            Value::Access(state) => state.clone(),
            _ if matches!(var.ty, Type::Text { .. }) => {
                let access = var
                    .text
                    .as_ref()
                    .map(|text| text.borrow().access.clone())
                    .ok_or_else(|| {
                        Error::coded("E0507", span, "text location has no access state")
                    })?;
                let access = access.borrow();
                match &access.value {
                    Value::Access(state) => state.clone(),
                    _ => {
                        return Err(Error::coded(
                            "E0507",
                            span,
                            "expected an ACCESS or TEXT location",
                        ))
                    }
                }
            }
            _ => {
                return Err(Error::coded(
                    "E0507",
                    span,
                    "expected an ACCESS or TEXT location",
                ))
            }
        };
        let state = state.ok_or_else(|| {
            Error::exception(
                "NOTCONNECTED",
                span,
                "NOTCONNECTED: access location is not connected",
            )
        })?;
        self.ensure_access_connected(&state, span)?;
        Ok(state)
    }

    fn access_state(&self, name: &str, span: Span) -> Result<Rc<RefCell<AccessState>>, Error> {
        let cell = self
            .find_var_cell(name)
            .ok_or_else(|| Error::coded("E0505", span, format!("unknown variable `{name}`")))?;
        let var = cell.borrow();
        let state = match &var.value {
            Value::Access(state) => state.clone(),
            _ if matches!(var.ty, Type::Text { .. }) => {
                let access = var
                    .text
                    .as_ref()
                    .map(|text| text.borrow().access.clone())
                    .ok_or_else(|| {
                        Error::coded("E0507", span, "text location has no access state")
                    })?;
                let access = access.borrow();
                match &access.value {
                    Value::Access(state) => state.clone(),
                    _ => {
                        return Err(Error::coded(
                            "E0507",
                            span,
                            "expected an ACCESS or TEXT location",
                        ))
                    }
                }
            }
            _ => {
                return Err(Error::coded(
                    "E0507",
                    span,
                    "expected an ACCESS or TEXT location",
                ))
            }
        };
        let state = state.ok_or_else(|| {
            Error::exception(
                "NOTCONNECTED",
                span,
                "NOTCONNECTED: access location is not connected",
            )
        })?;
        self.ensure_access_connected(&state, span)?;
        Ok(state)
    }

    fn read_text_record(
        &mut self,
        access: &Rc<RefCell<AccessState>>,
        index: Option<i128>,
        span: Span,
    ) -> Result<Option<String>, Error> {
        self.ensure_access_connected(access, span)?;
        let (association, position, usage, out_of_file, indexed, index_range) = {
            let access = access.borrow();
            let Some(association) = access.association.clone() else {
                return Err(Error::exception(
                    "NOTCONNECTED",
                    span,
                    "NOTCONNECTED: text location is not connected",
                ));
            };
            (
                association,
                access.position,
                access.usage,
                access.out_of_file,
                access.indexed,
                access.index_range,
            )
        };
        let position = match index {
            Some(value) => {
                if !indexed {
                    return Err(textfail(span, "indexed transfer on sequential access"));
                }
                check_index_range(index_range, value, span)?;
                value
            }
            None => position,
        };
        if usage == USAGE_WRITEONLY {
            return Err(Error::exception(
                "READFAIL",
                span,
                "READFAIL: text access location is write-only",
            ));
        }
        if out_of_file && index.is_none() {
            return Err(Error::exception(
                "READFAIL",
                span,
                "READFAIL: text access location is at end of file",
            ));
        }
        if position < 0 {
            return Err(Error::exception(
                "RANGEFAIL",
                span,
                "RANGEFAIL: negative record index",
            ));
        }
        let path = association.borrow().path.clone();
        let contents = std::fs::read_to_string(&path)
            .map_err(|error| Error::exception("READFAIL", span, format!("READFAIL: {error}")))?;
        let lines: Vec<&str> = contents.lines().collect();
        let Some(record) = lines.get(position as usize) else {
            access.borrow_mut().out_of_file = true;
            return Ok(None);
        };
        access.borrow_mut().out_of_file = false;
        self.set_access_position(access, position + 1);
        Ok(Some((*record).to_owned()))
    }

    fn write_text_record(
        &mut self,
        access: &Rc<RefCell<AccessState>>,
        index: Option<i128>,
        record: &str,
        span: Span,
    ) -> Result<(), Error> {
        self.ensure_access_connected(access, span)?;
        let (association, position, usage, indexed, index_range) = {
            let access = access.borrow();
            let Some(association) = access.association.clone() else {
                return Err(Error::exception(
                    "NOTCONNECTED",
                    span,
                    "NOTCONNECTED: text location is not connected",
                ));
            };
            (
                association,
                access.position,
                access.usage,
                access.indexed,
                access.index_range,
            )
        };
        let position = match index {
            Some(value) => {
                if !indexed {
                    return Err(textfail(span, "indexed transfer on sequential access"));
                }
                check_index_range(index_range, value, span)?;
                value
            }
            None => position,
        };
        if usage == USAGE_READONLY {
            return Err(Error::exception(
                "WRITEFAIL",
                span,
                "WRITEFAIL: text access location is read-only",
            ));
        }
        if position < 0 {
            return Err(Error::exception(
                "RANGEFAIL",
                span,
                "RANGEFAIL: negative record index",
            ));
        }
        let path = association.borrow().path.clone();
        write_line_at(&path, position as usize, record)
            .map_err(|error| Error::exception("WRITEFAIL", span, format!("WRITEFAIL: {error}")))?;
        self.set_access_position(access, position + 1);
        Ok(())
    }

    fn peek_buffer_priority(&self, key: usize) -> Option<i128> {
        let scheduler = self.scheduler.borrow();
        let state = scheduler.buffers.get(&key)?;
        if !state.messages.is_empty() {
            return state.messages.iter().map(|message| message.priority).max();
        }
        state.senders.iter().map(|sender| sender.priority).max()
    }

    fn try_receive_case(
        &mut self,
        alternatives: &[ir::ReceiveAlternativeIr],
        span: Span,
    ) -> Result<Option<(String, Vec<Value>, usize)>, Error> {
        let mut selected: Option<(usize, i128)> = None;
        for (alternative_index, alternative) in alternatives.iter().enumerate() {
            let signal_priority = {
                let scheduler = self.scheduler.borrow();
                scheduler
                    .signals
                    .get(&alternative.signal)
                    .and_then(|queue| {
                        queue
                            .iter()
                            .filter(|message| {
                                (message.target.is_none()
                                    || message.target == Some(self.process_id))
                                    && message
                                        .allowed_process
                                        .as_ref()
                                        .is_none_or(|allowed| allowed == &self.process_name)
                            })
                            .map(|message| message.priority)
                            .max()
                    })
            };
            let priority = signal_priority.or_else(|| {
                self.buffer_location(&alternative.signal, span)
                    .ok()
                    .and_then(|(key, _, _)| self.peek_buffer_priority(key))
            });
            if let Some(priority) = priority {
                if selected.map(|(_, best)| priority > best).unwrap_or(true) {
                    selected = Some((alternative_index, priority));
                }
            }
        }
        let Some((alternative_index, _)) = selected else {
            return Ok(None);
        };
        let alternative = &alternatives[alternative_index];
        {
            let mut scheduler = self.scheduler.borrow_mut();
            if let Some(queue) = scheduler.signals.get_mut(&alternative.signal) {
                let mut selected: Option<usize> = None;
                for (index, message) in queue.iter().enumerate() {
                    let eligible = (message.target.is_none()
                        || message.target == Some(self.process_id))
                        && message
                            .allowed_process
                            .as_ref()
                            .is_none_or(|allowed| allowed == &self.process_name);
                    if eligible
                        && selected
                            .map(|selected| message.priority > queue[selected].priority)
                            .unwrap_or(true)
                    {
                        selected = Some(index);
                    }
                }
                if let Some(index) = selected {
                    let message = queue.remove(index).expect("signal message");
                    return Ok(Some((
                        alternative.signal.clone(),
                        message.values,
                        message.sender,
                    )));
                }
            }
        }
        if let Ok((key, _, _)) = self.buffer_location(&alternative.signal, span) {
            if let Some((values, sender)) = self.take_buffer_value(&alternative.signal, key) {
                return Ok(Some((alternative.signal.clone(), values, sender)));
            }
        }
        Ok(None)
    }

    fn destroy_scope_objects(&mut self, scope: &Scope<'_>) -> Result<(), Error> {
        let cells: Vec<VarCell> = scope.vars.values().cloned().collect();
        for cell in cells {
            self.destroy_static_object(cell)?;
        }
        Ok(())
    }

    fn destroy_all_module_objects(&mut self) -> Result<(), Error> {
        let cells: Vec<VarCell> = self
            .modules
            .iter()
            .flat_map(|scope| scope.vars.values().cloned())
            .collect();
        for cell in cells {
            self.destroy_static_object(cell)?;
        }
        Ok(())
    }

    fn destroy_static_object(&mut self, cell: VarCell) -> Result<(), Error> {
        let (ty, value) = {
            let var = cell.borrow();
            (var.ty, var.value.clone())
        };
        let Type::Moreta(id) = ty else {
            return Ok(());
        };
        if matches!(value, Value::Undefined) {
            return Ok(());
        }
        if self.modes.get_moreta(id).kind == crate::ast::MoretaKind::Task {
            self.stop_task_worker(Rc::as_ptr(&cell) as usize)?;
        }
        if let Some((_, destructor_span)) = self.modes.moreta_destructor(id) {
            self.invoke_component_on_value(
                id,
                destructor_span,
                value,
                Vec::new(),
                destructor_span,
            )?;
        }
        write_var_value(&mut cell.borrow_mut(), Value::Undefined);
        Ok(())
    }

    fn exec_block(
        &mut self,
        stmts: &[ir::Stmt],
        span: Span,
        frame: &mut Frame,
    ) -> Result<Flow, Error> {
        let mut scope = Scope::default();
        let mode_names = self.module_modes[self.active_module].clone();
        self.hoist_block_children(span, &mut scope, &mode_names)?;
        self.seed_reach_exports(span, &mut scope);
        self.locals.push(scope);
        let result = self.exec_stmts(stmts, frame);
        let scope = self.locals.pop().expect("block scope");
        let destroy = self.destroy_scope_objects(&scope);
        match result {
            Ok(flow) => {
                destroy?;
                Ok(flow)
            }
            Err(error) => Err(error),
        }
    }

    fn hoist_block_children(
        &mut self,
        span: Span,
        parent: &mut Scope<'a>,
        base_modes: &HashMap<String, Type>,
    ) -> Result<(), Error> {
        let top = self.active_module;
        self.hoist_reach_children(span, parent, top, base_modes, true)
    }

    fn exec_nested_module(
        &mut self,
        label: Option<&str>,
        declarations: &[Declaration],
        actions: &[ir::Stmt],
        span: Span,
    ) -> Result<Flow, Error> {
        if let Some(scope) = self.nested_scopes.remove(&span) {
            return self.exec_hoisted_module(label, declarations, actions, span, scope);
        }

        let parent = self.current_reach();
        self.locals.push(Scope {
            modes: self
                .reaches
                .get(span)
                .map(|node| node.interface.modes.clone())
                .unwrap_or_default(),
            key: Some(span),
            ..Scope::default()
        });
        let previous_floor = self.module_floor;
        let previous_scope = self.active_scope_key;
        self.module_floor = self.locals.len() - 1;
        self.active_scope_key = Some(span);

        let result = (|| {
            self.apply_nested_seizes(declarations, &parent)?;
            self.declare_local_vars(declarations)?;
            self.initialize_declarations(declarations)?;

            let mut frame = Frame {
                result_type: None,
                result: None,
            };
            match self.exec_with_handler(span, actions, &mut frame)? {
                Flow::Normal | Flow::Exit(None) => Ok(Flow::Normal),
                Flow::Exit(Some(name)) if label == Some(name.as_str()) => Ok(Flow::Normal),
                flow => Ok(flow),
            }
        })();

        self.module_floor = previous_floor;
        self.active_scope_key = previous_scope;
        let scope = self.locals.pop().expect("nested module scope");
        let destroy = self.destroy_scope_objects(&scope);
        match result {
            Ok(flow) => {
                destroy?;
                Ok(flow)
            }
            Err(error) => Err(error),
        }
    }

    fn exec_hoisted_module(
        &mut self,
        label: Option<&str>,
        declarations: &[Declaration],
        actions: &[ir::Stmt],
        span: Span,
        scope: Scope<'a>,
    ) -> Result<Flow, Error> {
        let parent = self.current_reach();
        self.locals.push(scope);
        let previous_floor = self.module_floor;
        let previous_scope = self.active_scope_key;
        self.module_floor = self.locals.len() - 1;
        self.active_scope_key = Some(span);

        let result = (|| {
            if !self.locals.last().expect("hoisted scope").seizes_applied {
                self.apply_nested_seizes(declarations, &parent)?;
                self.locals
                    .last_mut()
                    .expect("hoisted scope")
                    .seizes_applied = true;
            }
            self.initialize_declarations(declarations)?;

            let mut frame = Frame {
                result_type: None,
                result: None,
            };
            match self.exec_with_handler(span, actions, &mut frame)? {
                Flow::Normal | Flow::Exit(None) => Ok(Flow::Normal),
                Flow::Exit(Some(name)) if label == Some(name.as_str()) => Ok(Flow::Normal),
                flow => Ok(flow),
            }
        })();

        self.module_floor = previous_floor;
        self.active_scope_key = previous_scope;
        let scope = self.locals.pop().expect("hoisted scope");
        self.nested_scopes.insert(span, scope);
        result
    }

    fn current_reach(&self) -> Scope<'a> {
        if let Some(scope) = self.locals.last() {
            scope.clone()
        } else {
            self.modules[self.active_module].clone()
        }
    }

    fn apply_nested_seizes(
        &mut self,
        declarations: &[Declaration],
        parent: &Scope<'a>,
    ) -> Result<(), Error> {
        let package = self
            .package_names
            .get(self.active_module)
            .and_then(|name| name.clone());
        let module_name = self
            .active_scope_key
            .and_then(|key| self.modules_by_span.get(&key))
            .and_then(|module| module.name.clone());

        for declaration in declarations {
            let Declaration::Visibility(visibility) = declaration else {
                continue;
            };
            if visibility.kind != VisibilityKind::Seize {
                continue;
            }
            let old_prefix = program::seize_old_prefix(&visibility.prefix)
                .map_err(|message| Error::coded("E0500", visibility.span, message))?;

            if visibility.all {
                if old_prefix.is_empty() {
                    for (name, cell) in &parent.vars {
                        self.insert_nested_var(name, cell.clone(), visibility.span)?;
                    }
                    for (name, proc_ref) in &parent.procs {
                        self.insert_nested_proc(name, *proc_ref, visibility.span)?;
                    }
                    for (name, ty) in &parent.modes {
                        self.insert_nested_mode(name, *ty, visibility.span)?;
                    }
                }
                for (name, exports) in &parent.exports {
                    let matching: Vec<&ReachBinding<'a>> = exports
                        .iter()
                        .filter(|binding| {
                            binding.meta.matches(
                                old_prefix,
                                package.as_deref(),
                                module_name.as_deref(),
                            )
                        })
                        .collect();
                    match matching.as_slice() {
                        [] => {}
                        [export] => {
                            self.insert_reach_binding(name, (*export).clone(), visibility.span)?
                        }
                        _ => {
                            return Err(Error::coded("E0500", 
                                visibility.span,
                                format!(
                                    "SEIZE ALL is ambiguous for `{name}`; several sibling modules grant it"
                                ),
                            ));
                        }
                    }
                }
                continue;
            }

            for name in &visibility.names {
                let mut source_prefix = old_prefix.to_vec();
                source_prefix.extend(name.prefix.iter().cloned());

                if source_prefix.is_empty() {
                    if let Some(cell) = parent.vars.get(&name.name) {
                        self.insert_nested_var(&name.name, cell.clone(), name.span)?;
                        continue;
                    }
                    if let Some(proc_ref) = parent.procs.get(&name.name) {
                        self.insert_nested_proc(&name.name, *proc_ref, name.span)?;
                        continue;
                    }
                    if let Some(ty) = parent.modes.get(&name.name) {
                        self.insert_nested_mode(&name.name, *ty, name.span)?;
                        continue;
                    }
                }

                let Some(exports) = parent.exports.get(&name.name) else {
                    return Err(Error::coded(
                        "E0508",
                        name.span,
                        format!(
                            "cannot SEIZE `{}`: no such name in the enclosing reach",
                            name.qualified()
                        ),
                    ));
                };
                let selected = crate::reach::select(
                    exports.iter().map(|binding| (&binding.meta, &binding.kind)),
                    &source_prefix,
                    package.as_deref(),
                    module_name.as_deref(),
                );
                match selected {
                    Ok(kind) => {
                        let binding = ReachBinding {
                            meta: crate::reach::ExportMeta::default(),
                            kind: kind.clone(),
                        };
                        self.insert_reach_binding(&name.name, binding, name.span)?;
                    }
                    Err(crate::reach::SelectError::NotFound) => {
                        return Err(Error::coded(
                            "E0508",
                            name.span,
                            format!(
                                "cannot SEIZE `{}`: no such name in the enclosing reach",
                                name.qualified()
                            ),
                        ));
                    }
                    Err(crate::reach::SelectError::Ambiguous) => {
                        return Err(Error::coded(
                            "E0500",
                            name.span,
                            format!(
                                "SEIZE `{}` is ambiguous; several sibling modules grant it",
                                name.qualified()
                            ),
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn insert_nested_var(&mut self, name: &str, cell: VarCell, span: Span) -> Result<(), Error> {
        let scope = self.locals.last_mut().expect("nested module scope");
        if scope.vars.contains_key(name)
            || scope.procs.contains_key(name)
            || scope.modes.contains_key(name)
        {
            return Err(Error::coded(
                "E0508",
                span,
                format!("duplicate declaration of `{name}`"),
            ));
        }
        scope.vars.insert(name.to_owned(), cell);
        Ok(())
    }

    fn insert_nested_proc(
        &mut self,
        name: &str,
        proc_ref: ProcRef<'a>,
        span: Span,
    ) -> Result<(), Error> {
        let scope = self.locals.last_mut().expect("nested module scope");
        if scope.vars.contains_key(name)
            || scope.procs.contains_key(name)
            || scope.modes.contains_key(name)
        {
            return Err(Error::coded(
                "E0508",
                span,
                format!("duplicate declaration of `{name}`"),
            ));
        }
        scope.procs.insert(name.to_owned(), proc_ref);
        Ok(())
    }

    fn insert_nested_mode(&mut self, name: &str, ty: Type, span: Span) -> Result<(), Error> {
        let scope = self.locals.last_mut().expect("nested module scope");
        if scope.vars.contains_key(name)
            || scope.procs.contains_key(name)
            || scope.modes.contains_key(name)
        {
            return Err(Error::coded(
                "E0508",
                span,
                format!("duplicate declaration of `{name}`"),
            ));
        }
        scope.modes.insert(name.to_owned(), ty);
        Ok(())
    }

    fn insert_reach_binding(
        &mut self,
        name: &str,
        binding: ReachBinding<'a>,
        span: Span,
    ) -> Result<(), Error> {
        let scope = self.locals.last_mut().expect("nested module scope");
        if scope.vars.contains_key(name)
            || scope.procs.contains_key(name)
            || scope.modes.contains_key(name)
            || scope.exports.contains_key(name)
        {
            return Err(Error::coded(
                "E0508",
                span,
                format!("duplicate declaration of `{name}`"),
            ));
        }
        match binding.kind {
            ReachKind::Var(cell) => {
                scope.vars.insert(name.to_owned(), cell);
            }
            ReachKind::Proc(proc_ref) => {
                scope.procs.insert(name.to_owned(), proc_ref);
            }
            ReachKind::Mode(ty) => {
                scope.modes.insert(name.to_owned(), ty);
            }
        }
        Ok(())
    }

    fn exec_do(
        &mut self,
        control: &ir::DoControlIr,
        body: &[ir::Stmt],
        frame: &mut Frame,
        span: Span,
    ) -> Result<Flow, Error> {
        match control {
            ir::DoControlIr::None => match self.exec_block(body, span, frame)? {
                Flow::Exit(None) => Ok(Flow::Normal),
                flow => Ok(flow),
            },
            ir::DoControlIr::While(condition) => {
                loop {
                    cooperative_yield();
                    let value = self.eval_ir(condition)?;
                    if !self.as_bool(value, condition.span())? {
                        break;
                    }
                    match self.exec_block(body, span, frame)? {
                        Flow::Normal => {}
                        Flow::Exit(None) => break,
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Normal)
            }
            ir::DoControlIr::ForEver => {
                loop {
                    cooperative_yield();
                    match self.exec_block(body, span, frame)? {
                        Flow::Normal => {}
                        Flow::Exit(None) => break,
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Normal)
            }
            ir::DoControlIr::For {
                counter,
                start,
                end,
                step,
                down,
            } => {
                let start_value = self.eval_ir(start)?;
                let end_value = self.eval_ir(end)?;
                let step_value = match step {
                    Some(expr) => self.eval_ir(expr)?,
                    None => Value::Int {
                        value: 1,
                        kind: None,
                    },
                };
                let step_span = step.as_ref().map(|expr| expr.span()).unwrap_or(span);

                let (start_value, start_kind) = self.expect_int(start_value, start.span())?;
                let (end_value, end_kind) = self.expect_int(end_value, end.span())?;
                let (step_value, step_kind) = self.expect_int(step_value, step_span)?;

                let kind = combine_kinds(start_kind, end_kind, span)?;
                let kind = combine_kinds(kind, step_kind, span)?;

                if step_value <= 0 {
                    return Err(Error::coded(
                        "E0500",
                        step_span,
                        "DO FOR step must be positive",
                    ));
                }

                self.make_int(start_value, kind, start.span())?;
                self.make_int(end_value, kind, end.span())?;
                self.make_int(step_value, kind, step_span)?;

                let counter_ty = match kind {
                    Some(kind) => Type::Int(kind),
                    None => Type::IntLiteral,
                };

                self.locals.push(Scope::default());
                let result = (|| -> Result<Flow, Error> {
                    {
                        let scope = self.locals.last_mut().expect("local scope");
                        scope.vars.insert(
                            counter.clone(),
                            Rc::new(RefCell::new(Var::new(
                                counter_ty,
                                Value::Int {
                                    value: start_value,
                                    kind,
                                },
                            ))),
                        );
                    }

                    {
                        let mut scope = self.locals.pop().expect("loop counter scope");
                        let mode_names = self.module_modes[self.active_module].clone();
                        self.hoist_block_children(span, &mut scope, &mode_names)?;
                        self.seed_reach_exports(span, &mut scope);
                        self.locals.push(scope);
                    }

                    let mut current = start_value;
                    loop {
                        cooperative_yield();
                        if !*down && current > end_value {
                            break;
                        }
                        if *down && current < end_value {
                            break;
                        }

                        let cell = self
                            .locals
                            .last()
                            .and_then(|scope| scope.vars.get(counter))
                            .cloned()
                            .expect("loop counter exists");
                        cell.borrow_mut().value = Value::Int {
                            value: current,
                            kind,
                        };

                        match self.exec_stmts(body, frame)? {
                            Flow::Normal => {}
                            Flow::Exit(None) => break,
                            flow => return Ok(flow),
                        }

                        let next = if *down {
                            current.checked_sub(step_value)
                        } else {
                            current.checked_add(step_value)
                        };
                        match next {
                            Some(value) => current = value,
                            // An overflowing next value terminates the loop (§6.5.2).
                            None => break,
                        }
                    }

                    Ok(Flow::Normal)
                })();
                self.locals.pop();
                result
            }
        }
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<Value, Error> {
        let expression = self.exprs.get(expr.span()).ok_or_else(|| {
            Error::coded("E0500", expr.span(), "internal: missing typed expression")
        })?;
        self.eval_ir(&expression)
    }

    fn check_moreta_invariants(&mut self, id: types::MoretaId, span: Span) -> Result<(), Error> {
        let mut invariants = Vec::new();
        for base in &self.modes.get_moreta(id).bases {
            invariants.extend(self.collect_moreta_invariants(*base));
        }
        invariants.extend(self.collect_moreta_invariants(id));
        for invariant in invariants {
            let value = self.eval_expr(&invariant)?;
            if !self.as_bool(value, span)? {
                return Err(Error::exception(
                    "INVFAIL",
                    span,
                    "INVFAIL: module mode invariant is false",
                ));
            }
        }
        Ok(())
    }

    fn collect_moreta_invariants(&self, id: types::MoretaId) -> Vec<Expr> {
        self.moreta_invariants
            .get(&id)
            .map(|invariant| vec![invariant.clone()])
            .unwrap_or_default()
    }

    fn prepare_call_args(
        &mut self,
        args: &[ir::Node],
        passing: &[Passing],
        targets: &[Option<ir::AssignTarget>],
        span: Span,
    ) -> Result<Vec<CallArgument>, Error> {
        let mut call_args = Vec::with_capacity(args.len());
        for ((arg, passing), target) in args.iter().zip(passing).zip(targets) {
            match passing {
                Passing::In => call_args.push(CallArgument::Value(self.eval_ir(arg)?)),
                Passing::Out => {
                    let Some(target) = target else {
                        return Err(Error::coded(
                            "E0500",
                            span,
                            "internal: missing OUT argument location",
                        ));
                    };
                    call_args.push(CallArgument::Target(Box::new(target.clone())));
                }
                Passing::InOut => {
                    let Some(target) = target else {
                        return Err(Error::coded(
                            "E0500",
                            span,
                            "internal: missing INOUT argument location",
                        ));
                    };
                    let value = self.read_target(target, arg.span())?;
                    call_args.push(CallArgument::InOut {
                        target: Box::new(target.clone()),
                        value,
                    });
                }
                Passing::Loc => {
                    let Some(ir::AssignTarget::Var(name)) = target else {
                        return Err(Error::coded(
                            "E0500",
                            span,
                            "internal: LOC argument is not a variable",
                        ));
                    };
                    let Some(cell) = self.find_var_cell(name) else {
                        return Err(Error::coded(
                            "E0505",
                            span,
                            format!("unknown variable `{name}`"),
                        ));
                    };
                    call_args.push(CallArgument::Location(cell));
                }
            }
        }
        Ok(call_args)
    }

    fn moreta_proc_def(&self, id: types::MoretaId, name: &str) -> Option<&'a ProcDef> {
        if let Some(declarations) = self.moreta_decls.get(&id) {
            for declaration in declarations {
                if let Declaration::Proc(proc_def) = declaration {
                    if proc_def.name == name {
                        return self.proc_defs.get(&proc_def.span).copied();
                    }
                }
            }
        }
        for base in &self.modes.get_moreta(id).bases {
            if let Some(proc_def) = self.moreta_proc_def(*base, name) {
                return Some(proc_def);
            }
        }
        None
    }

    fn call_base_proc(
        &mut self,
        id: types::MoretaId,
        proc_def: &'a ProcDef,
        args: Vec<CallArgument>,
        span: Span,
    ) -> Result<Value, Error> {
        if self.depth >= 1024 {
            return Err(Error::coded("E0506", span, "call depth limit exceeded"));
        }
        let object_cell = self
            .self_cells
            .last()
            .cloned()
            .ok_or_else(|| Error::coded("E0508", span, "base-mode call outside a method"))?;
        let (object_id, components) = match &object_cell.borrow().value {
            Value::Moreta { id, components } => (*id, components.clone()),
            _ => {
                return Err(Error::coded(
                    "E0507",
                    span,
                    "base-mode call requires a module-mode object",
                ))
            }
        };
        self.self_cells.push(object_cell.clone());
        self.self_modes.push(id);
        self.locals.push(Scope::default());
        self.call_bases.push(self.locals.len() - 1);
        self.depth += 1;
        {
            let scope = self.locals.last_mut().expect("base method scope");
            for component in &self.modes.get_moreta(id).components {
                if let crate::modes::MoretaComponent::Var { name, ty, .. } = component {
                    let value = components
                        .iter()
                        .find(|(component, _)| component == name)
                        .map(|(_, value)| value.clone())
                        .unwrap_or_else(|| default_value(&self.modes, *ty));
                    scope
                        .vars
                        .insert(name.clone(), Rc::new(RefCell::new(Var::new(*ty, value))));
                }
            }
        }
        let outcome = self.call_proc_inner(proc_def, args, span);
        self.depth -= 1;
        self.call_bases.pop();
        let updated = if outcome.is_ok() {
            let mut updated = components;
            let scope = self.locals.last().expect("base method scope");
            for (name, value) in &mut updated {
                if let Some(cell) = scope.vars.get(name) {
                    *value = cell.borrow().value.clone();
                }
            }
            Some(Value::Moreta {
                id: object_id,
                components: updated,
            })
        } else {
            None
        };
        self.locals.pop();
        self.self_cells.pop();
        self.self_modes.pop();
        if let Some(updated) = updated {
            if let Value::Moreta { components, .. } = &updated {
                if let Some(scope_index) = self.call_bases.last().copied() {
                    let scope = &mut self.locals[scope_index];
                    for (name, value) in components {
                        if let Some(cell) = scope.vars.get(name) {
                            cell.borrow_mut().value = value.clone();
                        }
                    }
                }
            }
            object_cell.borrow_mut().value = updated;
        }
        let (result, updates) = outcome?;
        for (target, value) in updates {
            self.assign_target(&target, value, span)?;
        }
        Ok(result)
    }

    fn commit_method_object_state(&mut self) {
        let Some(cell) = self.self_cells.last().cloned() else {
            return;
        };
        let Some(scope_index) = self.call_bases.last().copied() else {
            return;
        };
        let (object_id, mut components) = match &cell.borrow().value {
            Value::Moreta { id, components } => (*id, components.clone()),
            _ => return,
        };
        let scope = &self.locals[scope_index];
        for (name, value) in &mut components {
            if let Some(local) = scope.vars.get(name) {
                *value = local.borrow().value.clone();
            }
        }
        cell.borrow_mut().value = Value::Moreta {
            id: object_id,
            components,
        };
    }

    fn release_locks_for_delay(&mut self) -> (Vec<usize>, Vec<usize>) {
        let region_context = self
            .self_modes
            .iter()
            .any(|id| self.modes.get_moreta(*id).kind == crate::ast::MoretaKind::Region);
        if !region_context {
            return (Vec::new(), Vec::new());
        }
        self.commit_method_object_state();
        let objects: Vec<usize> = self.object_depths.keys().copied().collect();
        for object in &objects {
            while self.object_depths.contains_key(object) {
                self.release_object(*object);
            }
        }
        let regions: Vec<usize> = self.region_depths.keys().copied().collect();
        for region in &regions {
            while self.region_depths.contains_key(region) {
                self.release_region(*region);
            }
        }
        (objects, regions)
    }

    fn reacquire_locks_for_delay(
        &mut self,
        objects: &[usize],
        regions: &[usize],
    ) -> Result<(), Error> {
        for region in regions {
            self.acquire_region(*region)?;
        }
        for object in objects {
            self.acquire_object(*object)?;
        }
        if let Some(cell) = self.self_cells.last().cloned() {
            if let Value::Moreta { components, .. } = &cell.borrow().value {
                if let Some(scope_index) = self.call_bases.last().copied() {
                    let scope = &mut self.locals[scope_index];
                    for (name, value) in components {
                        if let Some(local) = scope.vars.get(name) {
                            local.borrow_mut().value = value.clone();
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn call_method(
        &mut self,
        object_name: &str,
        proc_span: Span,
        args: Vec<CallArgument>,
        priority: i128,
        span: Span,
        dispatch_task: bool,
    ) -> Result<Value, Error> {
        if self.depth >= 1024 {
            return Err(Error::coded("E0506", span, "call depth limit exceeded"));
        }
        let object_ty = self
            .find_var_cell(object_name)
            .map(|cell| cell.borrow().ty)
            .ok_or_else(|| {
                Error::coded("E0505", span, format!("unknown variable `{object_name}`"))
            })?;
        let Type::Moreta(id) = object_ty else {
            return Err(Error::coded(
                "E0507",
                span,
                "method call requires a module-mode object",
            ));
        };
        let object_cell = self.find_var_cell(object_name).ok_or_else(|| {
            Error::coded("E0505", span, format!("unknown object `{object_name}`"))
        })?;
        let mode_kind = self.modes.get_moreta(id).kind;
        let region_object = mode_kind == crate::ast::MoretaKind::Region;
        let object_key = match &object_cell.borrow().value {
            Value::Moreta { id, .. } => *id,
            _ => Rc::as_ptr(&object_cell) as usize,
        };
        if mode_kind == crate::ast::MoretaKind::Task && dispatch_task {
            if self.scheduler.borrow().task_stopped.contains(&object_key) {
                return Err(Error::exception(
                    "EMPTY",
                    span,
                    "EMPTY: task object has terminated",
                ));
            }
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                let CallArgument::Value(value) = arg else {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "task procedure arguments must be IN values",
                    ));
                };
                values.push(value);
            }
            let mut scheduler = self.scheduler.borrow_mut();
            scheduler
                .task_jobs
                .entry(object_key)
                .or_default()
                .push_back(TaskJob {
                    proc_span,
                    args: values,
                    priority,
                });
            if let Some(entry) = scheduler
                .task_waiters
                .get_mut(&object_key)
                .and_then(|waiters| waiters.pop())
            {
                scheduler.ready.push_back(Runnable {
                    input: ProcessInput::TaskReady,
                    entry,
                });
            }
            return Ok(Value::Undefined);
        }
        if region_object {
            self.acquire_object(object_key)?;
        }
        let prepared = (|| {
            let object = self.read_var(object_name, span)?;
            let Value::Moreta { id, components } = object else {
                return Err(Error::coded("E0507", span, "expected a module-mode object"));
            };
            let proc_def = self.proc_defs.get(&proc_span).copied().ok_or_else(|| {
                Error::coded("E0500", proc_span, "internal: missing method definition")
            })?;
            Ok((id, components, proc_def))
        })();
        let (object_id, components, proc_def) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                if region_object {
                    self.release_object(object_key);
                }
                return Err(error);
            }
        };
        self.self_cells.push(object_cell);
        self.self_modes.push(id);

        self.locals.push(Scope::default());
        self.call_bases.push(self.locals.len() - 1);
        self.depth += 1;
        {
            let scope = self.locals.last_mut().expect("method scope");
            for component in &self.modes.get_moreta(id).components {
                if let crate::modes::MoretaComponent::Var { name, ty, .. } = component {
                    let value = components
                        .iter()
                        .find(|(component, _)| component == name)
                        .map(|(_, value)| value.clone())
                        .unwrap_or_else(|| default_value(&self.modes, *ty));
                    scope
                        .vars
                        .insert(name.clone(), Rc::new(RefCell::new(Var::new(*ty, value))));
                }
            }
        }
        let outcome = (|| {
            self.check_moreta_invariants(id, span)?;
            let outcome = self.call_proc_inner(proc_def, args, span)?;
            self.check_moreta_invariants(id, span)?;
            Ok(outcome)
        })();
        self.depth -= 1;
        self.call_bases.pop();
        let updated = if outcome.is_ok() {
            let mut updated = components;
            let scope = self.locals.last().expect("method scope");
            for (name, value) in &mut updated {
                if let Some(cell) = scope.vars.get(name) {
                    *value = cell.borrow().value.clone();
                }
            }
            Some(Value::Moreta {
                id: object_id,
                components: updated,
            })
        } else {
            None
        };
        self.locals.pop();
        self.self_cells.pop();
        self.self_modes.pop();
        let update_result = if let Some(updated) = updated {
            self.assign_var(object_name, updated, span)
        } else {
            Ok(())
        };
        if region_object {
            self.release_object(object_key);
        }
        update_result?;
        let (result, updates) = outcome?;
        for (target, value) in updates {
            self.assign_target(&target, value, span)?;
        }
        Ok(result)
    }

    fn call_proc(
        &mut self,
        proc_ref: ProcRef<'a>,
        args: Vec<CallArgument>,
        span: Span,
    ) -> Result<Value, Error> {
        if self.depth >= 1024 {
            return Err(Error::coded("E0506", span, "call depth limit exceeded"));
        }
        let region = self
            .regions
            .contains(&proc_ref.module)
            .then_some(proc_ref.module);
        if let Some(region) = region {
            self.acquire_region(region)?;
        }

        let previous_module = self.active_module;
        let previous_scope = self.active_scope_key;
        self.active_module = proc_ref.module;
        self.active_scope_key = proc_ref.scope_key;
        self.locals.push(Scope::default());
        self.call_bases.push(self.locals.len() - 1);
        self.depth += 1;

        let outcome = self.call_proc_inner(proc_ref.def, args, span);

        self.depth -= 1;
        self.call_bases.pop();
        let scope = self.locals.pop().expect("procedure scope");
        let destroy = self.destroy_scope_objects(&scope);
        self.active_module = previous_module;
        self.active_scope_key = previous_scope;
        if let Some(region) = region {
            self.release_region(region);
        }
        let (result, updates) = match outcome {
            Ok(outcome) => {
                destroy?;
                outcome
            }
            Err(error) => {
                let _ = destroy;
                return Err(error);
            }
        };
        for (target, value) in updates {
            self.assign_target(&target, value, span)?;
        }
        Ok(result)
    }

    fn call_proc_inner(
        &mut self,
        proc_def: &'a ProcDef,
        args: Vec<CallArgument>,
        span: Span,
    ) -> Result<(Value, CallUpdates), Error> {
        let mut writebacks: Vec<(String, Box<ir::AssignTarget>, bool)> = Vec::new();
        for (param, arg) in proc_def.params.iter().zip(args) {
            let ty = self.resolve_mode(&param.mode)?;
            let value = match (param.passing, arg) {
                (Passing::In, CallArgument::Value(value)) => self.convert(value, ty, param.span)?,
                (Passing::Out, CallArgument::Target(target)) => {
                    writebacks.push((param.name.clone(), target, true));
                    Value::Undefined
                }
                (Passing::InOut, CallArgument::InOut { target, value }) => {
                    writebacks.push((param.name.clone(), target, false));
                    self.convert(value, ty, param.span)?
                }
                (Passing::Loc, CallArgument::Location(cell)) => {
                    if cell.borrow().ty != ty {
                        return Err(Error::coded(
                            "E0507",
                            param.span,
                            format!("LOC argument for `{}` has the wrong mode", param.name),
                        ));
                    }
                    let scope = self.locals.last_mut().expect("local scope");
                    if scope.vars.contains_key(&param.name) || scope.procs.contains_key(&param.name)
                    {
                        return Err(Error::coded(
                            "E0508",
                            param.span,
                            format!("duplicate declaration of `{}`", param.name),
                        ));
                    }
                    scope.vars.insert(param.name.clone(), cell);
                    continue;
                }
                _ => {
                    return Err(Error::coded(
                        "E0500",
                        param.span,
                        format!(
                            "internal: wrong argument kind for parameter `{}`",
                            param.name
                        ),
                    ));
                }
            };
            let scope = self.locals.last_mut().expect("local scope");
            if scope.vars.contains_key(&param.name) || scope.procs.contains_key(&param.name) {
                return Err(Error::coded(
                    "E0508",
                    param.span,
                    format!("duplicate declaration of `{}`", param.name),
                ));
            }
            scope.vars.insert(
                param.name.clone(),
                Rc::new(RefCell::new(Var::new(ty, value))),
            );
        }

        self.declare_local(&proc_def.declarations)?;
        self.initialize_declarations(&proc_def.declarations)?;

        let result_type = match &proc_def.result {
            Some(mode) => Some(self.resolve_mode(mode)?),
            None => None,
        };

        let mut frame = Frame {
            result_type,
            result: None,
        };

        let body = self.bodies.get(proc_def.span).ok_or_else(|| {
            Error::coded(
                "E0500",
                proc_def.span,
                "internal: missing procedure IR body",
            )
        })?;

        let conditions = self.proc_conditions.get(&proc_def.span).cloned();
        if let Some(pre) = conditions
            .as_ref()
            .and_then(|conditions| conditions.pre.clone())
        {
            let value = self.eval_ir(&pre)?;
            if !self.as_bool(value, pre.span())? {
                return Err(Error::exception(
                    "PREFAIL",
                    pre.span(),
                    "PREFAIL: precondition failed",
                ));
            }
        }

        match self.exec_with_handler(proc_def.span, &body, &mut frame)? {
            Flow::Normal | Flow::Return | Flow::Stop | Flow::Timeout | Flow::Exit(None) => (),
            Flow::Exit(Some(name)) => {
                return Err(Error::coded(
                    "E0508",
                    proc_def.span,
                    format!("unknown EXIT label `{name}`"),
                ))
            }
            Flow::Goto(label) => {
                return Err(Error::coded(
                    "E0508",
                    proc_def.span,
                    format!("unknown GOTO label `{label}`"),
                ))
            }
        }
        if let Some(post) = conditions
            .as_ref()
            .and_then(|conditions| conditions.post.clone())
        {
            let value = self.eval_ir(&post)?;
            if !self.as_bool(value, post.span())? {
                return Err(Error::exception(
                    "POSTFAIL",
                    post.span(),
                    "POSTFAIL: postcondition failed",
                ));
            }
        }
        let result = match result_type {
            Some(_) => frame.result.ok_or_else(|| {
                Error::coded(
                    "E0506",
                    span,
                    format!("procedure `{}` returned no result", proc_def.name),
                )
            })?,
            None => Value::Undefined,
        };

        let mut updates = Vec::with_capacity(writebacks.len());
        {
            let scope = self.locals.last().expect("local scope");
            for (name, target, is_out) in writebacks {
                let value = scope
                    .vars
                    .get(&name)
                    .map(|cell| cell.borrow().value.clone())
                    .ok_or_else(|| {
                        Error::coded(
                            "E0500",
                            span,
                            format!("internal: missing parameter `{name}`"),
                        )
                    })?;
                if is_out && matches!(value, Value::Undefined) {
                    return Err(Error::coded(
                        "E0504",
                        span,
                        format!("OUT parameter `{name}` was not assigned"),
                    ));
                }
                updates.push((target, value));
            }
        }
        Ok((result, updates))
    }

    fn apply_binary(
        &self,
        op: BinaryOp,
        left: Value,
        right: Value,
        result_type: Option<Type>,
        span: Span,
    ) -> Result<Value, Error> {
        match op {
            BinaryOp::And | BinaryOp::AndIf => match (left, right) {
                (Value::Bits(left), Value::Bits(right)) => {
                    Ok(Value::Bits(bits_binary("and", &left, &right, span)?))
                }
                (left, right) => Ok(Value::Bool(
                    self.as_bool(left, span)? && self.as_bool(right, span)?,
                )),
            },
            BinaryOp::Or | BinaryOp::OrIf => match (left, right) {
                (Value::Bits(left), Value::Bits(right)) => {
                    Ok(Value::Bits(bits_binary("or", &left, &right, span)?))
                }
                (left, right) => Ok(Value::Bool(
                    self.as_bool(left, span)? || self.as_bool(right, span)?,
                )),
            },
            BinaryOp::Xor => match (left, right) {
                (Value::Bits(left), Value::Bits(right)) => {
                    Ok(Value::Bits(bits_binary("xor", &left, &right, span)?))
                }
                (left, right) => Ok(Value::Bool(
                    self.as_bool(left, span)? ^ self.as_bool(right, span)?,
                )),
            },
            BinaryOp::Eq => Ok(Value::Bool(self.values_equal(&left, &right, span)?)),
            BinaryOp::Ne => Ok(Value::Bool(!self.values_equal(&left, &right, span)?)),
            BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                let ordering = self.order_values(&left, &right, span)?;
                let result = match op {
                    BinaryOp::Lt => ordering == Ordering::Less,
                    BinaryOp::Le => ordering != Ordering::Greater,
                    BinaryOp::Gt => ordering == Ordering::Greater,
                    BinaryOp::Ge => ordering != Ordering::Less,
                    _ => unreachable!(),
                };
                Ok(Value::Bool(result))
            }
            BinaryOp::In => {
                let Value::PowerSet(set) = right else {
                    return Err(Error::coded(
                        "E0500",
                        span,
                        "the right operand of IN must be a powerset",
                    ));
                };
                let member = match left {
                    Value::Int { value, .. } => value,
                    Value::Char(value) => value as i128,
                    Value::Bool(value) => i128::from(value),
                    _ => return Err(Error::coded("E0500", span, "invalid powerset member value")),
                };
                Ok(Value::Bool(set.contains(&member)))
            }
            BinaryOp::Concat => match (left, right) {
                (Value::String(left), Value::String(right)) => Ok(Value::String(left + &right)),
                (Value::Bits(left), Value::Bits(right)) => Ok(Value::Bits(left + &right)),
                _ => Err(Error::coded(
                    "E0507",
                    span,
                    "`//` requires matching character or bit strings",
                )),
            },
            BinaryOp::Add
            | BinaryOp::Sub
            | BinaryOp::Mul
            | BinaryOp::Div
            | BinaryOp::Mod
            | BinaryOp::Rem
            | BinaryOp::Pow => {
                if let (Value::PowerSet(left), Value::PowerSet(right)) = (&left, &right) {
                    let result = match op {
                        BinaryOp::Add => left.union(right).copied().collect(),
                        BinaryOp::Sub => left.difference(right).copied().collect(),
                        BinaryOp::Mul => left.intersection(right).copied().collect(),
                        _ => {
                            return Err(Error::coded(
                                "E0500",
                                span,
                                "this operator does not accept powerset operands",
                            ));
                        }
                    };
                    return Ok(Value::PowerSet(result));
                }
                if let (Value::Float(left), Value::Float(right)) = (&left, &right) {
                    let value = match op {
                        BinaryOp::Add => left + right,
                        BinaryOp::Sub => left - right,
                        BinaryOp::Mul => left * right,
                        BinaryOp::Div => {
                            if *right == 0.0 {
                                return Err(Error::coded("E0503", span, "division by zero"));
                            }
                            left / right
                        }
                        _ => {
                            return Err(Error::coded(
                                "E0500",
                                span,
                                "this operator does not accept FLOAT operands",
                            ));
                        }
                    };
                    return Ok(Value::Float(value));
                }
                let (left, _) = self.expect_int(left, span)?;
                let (right, _) = self.expect_int(right, span)?;
                let kind = match result_type {
                    Some(Type::Int(kind)) => Some(kind),
                    Some(Type::Range { .. }) => Some(crate::types::IntKind::Long),
                    Some(Type::IntLiteral) | None => None,
                    Some(other) => {
                        return Err(Error::coded(
                            "E0507",
                            span,
                            format!("expected an integer result, found {}", other.describe()),
                        ));
                    }
                };

                let result = match op {
                    BinaryOp::Add => left.checked_add(right),
                    BinaryOp::Sub => left.checked_sub(right),
                    BinaryOp::Mul => left.checked_mul(right),
                    BinaryOp::Div => {
                        if right == 0 {
                            return Err(Error::coded("E0503", span, "division by zero"));
                        }
                        left.checked_div(right)
                    }
                    BinaryOp::Rem => {
                        if right == 0 {
                            return Err(Error::coded("E0503", span, "remainder by zero"));
                        }
                        left.checked_rem(right)
                    }
                    BinaryOp::Mod => {
                        if right <= 0 {
                            return Err(Error::coded(
                                "E0503",
                                span,
                                "MOD requires a positive divisor",
                            ));
                        }
                        left.checked_rem(right).and_then(|remainder| {
                            if remainder < 0 {
                                remainder.checked_add(right)
                            } else {
                                Some(remainder)
                            }
                        })
                    }
                    BinaryOp::Pow => {
                        if right < 0 {
                            return Err(Error::coded("E0503", span, "negative exponent"));
                        }
                        let exponent = u32::try_from(right)
                            .map_err(|_| Error::coded("E0503", span, "exponent is too large"))?;
                        left.checked_pow(exponent)
                    }
                    _ => unreachable!(),
                };

                match result {
                    Some(value) => self.make_int(value, kind, span),
                    None => Err(Error::coded_exception(
                        "E0502", "OVERFLOW", span, "OVERFLOW",
                    )),
                }
            }
        }
    }

    fn values_equal(&self, left: &Value, right: &Value, span: Span) -> Result<bool, Error> {
        if matches!(left, Value::Undefined) || matches!(right, Value::Undefined) {
            return Err(Error::coded("E0504", span, "use of undefined value"));
        }
        match (left, right) {
            (Value::Int { value: left, .. }, Value::Int { value: right, .. }) => Ok(left == right),
            (Value::Float(left), Value::Float(right)) => Ok(left == right),
            (Value::Bool(left), Value::Bool(right)) => Ok(left == right),
            (Value::Char(left), Value::Char(right)) => Ok(left == right),
            (Value::String(left), Value::String(right)) => Ok(left == right),
            (Value::Bits(left), Value::Bits(right)) => Ok(left == right),
            (Value::Ref(left), Value::Ref(right)) => Ok(left == right),
            (Value::Instance(left), Value::Instance(right)) => Ok(left == right),
            (Value::PowerSet(left), Value::PowerSet(right)) => Ok(left == right),
            (Value::Set(left), Value::Set(right)) => Ok(left == right),
            (
                Value::Array {
                    low: left_low,
                    values: left_values,
                },
                Value::Array {
                    low: right_low,
                    values: right_values,
                },
            ) => {
                if left_low != right_low || left_values.len() != right_values.len() {
                    return Ok(false);
                }
                for (left, right) in left_values.iter().zip(right_values) {
                    if !self.values_equal(left, right, span)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            (Value::Struct(left), Value::Struct(right)) => {
                if left.len() != right.len() {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "cannot compare structures of different modes",
                    ));
                }
                for ((left_name, left_value), (right_name, right_value)) in left.iter().zip(right) {
                    if left_name != right_name {
                        return Err(Error::coded(
                            "E0507",
                            span,
                            "cannot compare structures of different modes",
                        ));
                    }
                    if !self.values_equal(left_value, right_value, span)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            _ => Err(Error::coded("E0507", span, "cannot compare these values")),
        }
    }

    fn order_values(&self, left: &Value, right: &Value, span: Span) -> Result<Ordering, Error> {
        match (left, right) {
            (Value::Int { value: left, .. }, Value::Int { value: right, .. }) => {
                Ok(left.cmp(right))
            }
            (Value::Char(left), Value::Char(right)) => Ok(left.cmp(right)),
            (Value::Float(left), Value::Float(right)) => left
                .partial_cmp(right)
                .ok_or_else(|| Error::coded("E0507", span, "cannot order NaN values")),
            (Value::String(left), Value::String(right)) => Ok(left.cmp(right)),
            (Value::Bits(left), Value::Bits(right)) => Ok(left.cmp(right)),
            (Value::PowerSet(left), Value::PowerSet(right)) => {
                if left == right {
                    Ok(Ordering::Equal)
                } else if left.is_subset(right) {
                    Ok(Ordering::Less)
                } else if left.is_superset(right) {
                    Ok(Ordering::Greater)
                } else {
                    Err(Error::coded("E0500", span, "powersets are not ordered"))
                }
            }
            _ => Err(Error::coded("E0507", span, "cannot order these values")),
        }
    }

    fn as_bool(&self, value: Value, span: Span) -> Result<bool, Error> {
        match value {
            Value::Bool(value) => Ok(value),
            _ => Err(Error::coded("E0507", span, "expected a BOOL value")),
        }
    }

    fn type_align(&self, ty: Type) -> Option<u64> {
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
            Type::Struct(id) => crate::modes::layout_type_align(Type::Struct(id), &self.modes),
            Type::Moreta(id) => self
                .struct_layout(self.modes.get_moreta(id).components.iter().filter_map(
                    |component| match component {
                        crate::modes::MoretaComponent::Var { ty, .. } => Some(*ty),
                        _ => None,
                    },
                ))
                .map(|(_, align)| align),
            Type::Array(array) => self.type_align(array.element.ty()),
            Type::MultiArray(array) => self.type_align(array.element.ty()),
            Type::ArrayTuple => None,
        }
    }

    fn struct_layout(&self, fields: impl Iterator<Item = Type>) -> Option<(u64, u64)> {
        let mut offset = 0u64;
        let mut max_align = 1u64;
        for field in fields {
            let size = self.type_size(field)?;
            let align = self.type_align(field)?;
            offset = offset.div_ceil(align) * align;
            offset += size;
            max_align = max_align.max(align);
        }
        let total = offset.div_ceil(max_align) * max_align;
        Some((total, max_align))
    }

    fn type_size(&self, ty: Type) -> Option<u64> {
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
            Type::Struct(id) => crate::modes::layout_type_size(Type::Struct(id), &self.modes),
            Type::Moreta(id) => self
                .struct_layout(self.modes.get_moreta(id).components.iter().filter_map(
                    |component| match component {
                        crate::modes::MoretaComponent::Var { ty, .. } => Some(*ty),
                        _ => None,
                    },
                ))
                .map(|(size, _)| size),
            Type::Array(array) => {
                let element = self.type_size(array.element.ty())?;
                let length = u64::try_from(array.high - array.low + 1).ok()?;
                element.checked_mul(length)
            }
            Type::MultiArray(array) => {
                let element = self.type_size(array.element.ty())?;
                let length = u64::try_from(array.total_len()).ok()?;
                element.checked_mul(length)
            }
            Type::ArrayTuple => None,
        }
    }

    fn expect_int(&self, value: Value, span: Span) -> Result<(i128, Option<IntKind>), Error> {
        match value {
            Value::Int { value, kind } => Ok((value, kind)),
            _ => Err(Error::coded("E0507", span, "expected an integer value")),
        }
    }

    fn make_int(&self, value: i128, kind: Option<IntKind>, span: Span) -> Result<Value, Error> {
        let bounds = match kind {
            Some(kind) => types::int_bounds(kind, self.profile),
            None => types::int_bounds(IntKind::Long, self.profile),
        };

        let Some((low, high)) = bounds else {
            return Err(Error::coded(
                "E0507",
                span,
                "integer widths above 127 are not supported",
            ));
        };

        if value < low || value > high {
            let target = kind.map(IntKind::name).unwrap_or("&INT");
            return Err(Error::coded_exception(
                "E0502",
                "OVERFLOW",
                span,
                format!("OVERFLOW: `{value}` does not fit {target}"),
            ));
        }

        Ok(Value::Int { value, kind })
    }

    fn convert(&self, value: Value, ty: Type, span: Span) -> Result<Value, Error> {
        match ty {
            Type::Float => match value {
                Value::Float(value) => Ok(Value::Float(value)),
                _ => Err(Error::coded("E0507", span, "expected a FLOAT value")),
            },
            Type::Int(kind) => {
                let (value, _) = self.expect_int(value, span)?;
                self.make_int(value, Some(kind), span)
            }
            Type::Range { low, high } => {
                let (value, _) = self.expect_int(value, span)?;
                if !(low..=high).contains(&value) {
                    return Err(Error::coded(
                        "E0502",
                        span,
                        format!("RANGEFAIL: `{value}` does not fit RANGE({low}:{high})"),
                    ));
                }
                Ok(Value::Int {
                    value,
                    kind: Some(crate::types::IntKind::Long),
                })
            }
            Type::Bool => match value {
                Value::Bool(value) => Ok(Value::Bool(value)),
                _ => Err(Error::coded("E0507", span, "expected a BOOL value")),
            },
            Type::Char => match value {
                Value::Char(value) if (value as u32) <= 0xFF => Ok(Value::Char(value)),
                Value::Char(_) => Err(Error::coded(
                    "E0507",
                    span,
                    "character value is outside the CHAR range",
                )),
                _ => Err(Error::coded("E0507", span, "expected a CHAR value")),
            },
            Type::WChar => match value {
                Value::Char(value) if (value as u32) <= 0xFFFF => Ok(Value::Char(value)),
                Value::Char(_) => Err(Error::coded(
                    "E0507",
                    span,
                    "character value is outside the WCHAR range",
                )),
                _ => Err(Error::coded("E0507", span, "expected a WCHAR value")),
            },
            Type::WString => match value {
                Value::String(value) => Ok(Value::String(value)),
                _ => Err(Error::coded(
                    "E0507",
                    span,
                    "expected a wide character string value",
                )),
            },
            Type::WBoundedString { length, varying } => match value {
                Value::String(value) => {
                    let actual = value.chars().count();
                    let fits = if varying {
                        actual <= length
                    } else {
                        actual == length
                    };
                    if fits {
                        Ok(Value::String(value))
                    } else {
                        Err(Error::coded(
                            "E0507",
                            span,
                            format!(
                                "string length {actual} does not fit WCHARS({length}){}",
                                if varying { " VARYING" } else { "" }
                            ),
                        ))
                    }
                }
                _ => Err(Error::coded(
                    "E0507",
                    span,
                    "expected a wide character string value",
                )),
            },
            Type::Ref(_) | Type::Ptr | Type::Row(_) | Type::Null => match value {
                Value::Ref(_) => Ok(value),
                _ => Err(Error::coded("E0507", span, "expected a reference value")),
            },
            Type::Event { .. } | Type::Buffer { .. } => Err(Error::coded(
                "E0507",
                span,
                "synchronization locations do not have values",
            )),
            Type::Time => match value {
                Value::Time(value) => Ok(Value::Time(value)),
                _ => Err(Error::coded("E0507", span, "expected a TIME value")),
            },
            Type::Instance => match value {
                Value::Instance(value) => Ok(Value::Instance(value)),
                _ => Err(Error::coded("E0507", span, "expected an INSTANCE value")),
            },
            Type::Duration => match value {
                Value::Duration(value) => Ok(Value::Duration(value)),
                _ => Err(Error::coded("E0507", span, "expected a DURATION value")),
            },
            Type::Text { length, wide, .. } => match value {
                Value::String(value) => {
                    let actual = value.chars().count();
                    let valid = actual <= length
                        && value.chars().all(|ch| {
                            if wide {
                                (ch as u32) <= 0xFFFF
                            } else {
                                (ch as u32) <= 0xFF
                            }
                        });
                    if valid {
                        Ok(Value::String(value))
                    } else {
                        Err(Error::coded(
                            "E0507",
                            span,
                            format!(
                                "text length {actual} does not fit {}({length})",
                                if wide { "WTEXT" } else { "TEXT" }
                            ),
                        ))
                    }
                }
                _ => Err(Error::coded(
                    "E0507",
                    span,
                    if wide {
                        "expected a wide character string value"
                    } else {
                        "expected a character string value"
                    },
                )),
            },
            Type::Bits => match value {
                Value::Bits(value) => Ok(Value::Bits(value)),
                _ => Err(Error::coded("E0507", span, "expected a bit string value")),
            },
            Type::BoundedBits { length, varying } => match value {
                Value::Bits(value) => {
                    let actual = value.len();
                    let fits = if varying {
                        actual <= length
                    } else {
                        actual == length
                    };
                    if fits {
                        Ok(Value::Bits(value))
                    } else {
                        Err(Error::coded(
                            "E0507",
                            span,
                            format!(
                                "string length {actual} does not fit BOOLS({length}){}",
                                if varying { " VARYING" } else { "" }
                            ),
                        ))
                    }
                }
                _ => Err(Error::coded("E0507", span, "expected a bit string value")),
            },
            Type::String => match value {
                Value::String(value) => Ok(Value::String(value)),
                _ => Err(Error::coded(
                    "E0507",
                    span,
                    "expected a character string value",
                )),
            },
            Type::BoundedString { length, varying } => match value {
                Value::String(value) => {
                    let actual = value.chars().count();
                    let fits = if varying {
                        actual <= length
                    } else {
                        actual == length
                    };
                    if fits {
                        Ok(Value::String(value))
                    } else {
                        Err(Error::coded(
                            "E0507",
                            span,
                            format!(
                                "string length {actual} does not fit CHARS({length}){}",
                                if varying { " VARYING" } else { "" }
                            ),
                        ))
                    }
                }
                _ => Err(Error::coded(
                    "E0507",
                    span,
                    "expected a character string value",
                )),
            },
            Type::Struct(_) => match value {
                Value::Struct(_) => Ok(value),
                _ => Err(Error::coded("E0507", span, "expected a structure value")),
            },
            Type::Moreta(_) => match value {
                Value::Moreta { .. } => Ok(value),
                _ => Err(Error::coded("E0507", span, "expected a module mode value")),
            },
            Type::Set(_) => match value {
                Value::Set(_) => Ok(value),
                _ => Err(Error::coded("E0507", span, "expected a set value")),
            },
            Type::Array(array) => match value {
                Value::Array { low, values }
                    if low == array.low
                        && values.len() == (array.high - array.low + 1) as usize =>
                {
                    Ok(Value::Array { low, values })
                }
                _ => Err(Error::coded("E0507", span, "expected an array value")),
            },
            Type::MultiArray(array) => match value {
                Value::Array { low, values }
                    if low == array.dimensions()[0].low
                        && values.len() == array.total_len() as usize =>
                {
                    Ok(Value::Array { low, values })
                }
                _ => Err(Error::coded(
                    "E0507",
                    span,
                    "expected a multidimensional array value",
                )),
            },
            Type::DynamicArray { low, .. } => match value {
                Value::Array {
                    low: value_low,
                    values,
                } if value_low == low => Ok(Value::Array {
                    low: value_low,
                    values,
                }),
                _ => Err(Error::coded("E0507", span, "expected an array slice value")),
            },
            Type::Association => match value {
                Value::Association(_) => Ok(value),
                _ => Err(Error::coded("E0507", span, "expected an ASSOCIATION value")),
            },
            Type::PowerSet(_) => match value {
                Value::PowerSet(_) => Ok(value),
                _ => Err(Error::coded("E0507", span, "expected a powerset value")),
            },
            Type::Access(_) => match value {
                Value::Access(_) => Ok(value),
                _ => Err(Error::coded("E0507", span, "expected an ACCESS value")),
            },
            Type::IntLiteral => Err(Error::coded(
                "E0500",
                span,
                "internal: cannot declare a literal type",
            )),
            Type::ArrayTuple => Err(Error::coded(
                "E0500",
                span,
                "array literal has no target array mode",
            )),
        }
    }

    fn resolve_mode(&self, mode: &ModeRef) -> Result<Type, Error> {
        if let Some(id) = self.self_modes.last().copied() {
            if let Some(ty) = self.modes.moreta_mode_inherited(id, &mode.name) {
                return Ok(ty);
            }
        }
        if mode.name == "BUFFER" {
            let element = mode.buffer_element.as_deref().ok_or_else(|| {
                Error::coded("E0400", mode.span, "BUFFER requires an element mode")
            })?;
            let element = self.resolve_mode(element)?;
            let Some(element) = crate::types::RefTarget::from_type(element) else {
                return Err(Error::coded(
                    "E0400",
                    mode.span,
                    "BUFFER element must be a value mode",
                ));
            };
            return Ok(Type::Buffer {
                length: mode.string_length,
                element,
            });
        }
        if mode.name == "EVENT" {
            return Ok(Type::Event {
                length: mode.string_length,
            });
        }
        if mode.reference || mode.row {
            let mut inner = mode.clone();
            inner.reference = false;
            inner.row = false;
            let base = self.resolve_mode(&inner)?;
            let Some(target) = crate::types::RefTarget::from_type(base) else {
                return Err(Error::coded(
                    "E0400",
                    mode.span,
                    "this mode cannot be referenced",
                ));
            };
            return Ok(if mode.reference {
                Type::Ref(target)
            } else {
                Type::Row(target)
            });
        }
        if mode.powerset && mode.arrays.is_empty() {
            let member = match crate::types::resolve_mode_ref(
                &ModeRef {
                    name: mode.name.clone(),
                    arrays: Vec::new(),
                    string_length: None,
                    varying: false,
                    access: false,
                    range: None,
                    access_dynamic: false,
                    powerset: false,
                    reference: false,
                    row: false,
                    element_reference: false,
                    element_row: false,
                    buffer_element: None,
                    access_indexed: false,
                    access_index: None,
                    span: mode.span,
                },
                &self.module_modes[self.active_module],
            ) {
                Some(Type::Int(kind)) => crate::types::PowerSetMember::Int(kind),
                Some(Type::Bool) => crate::types::PowerSetMember::Bool,
                Some(Type::Char) => crate::types::PowerSetMember::Char,
                Some(Type::WChar) => crate::types::PowerSetMember::WChar,
                _ => {
                    return Err(Error::coded(
                        "E0500",
                        mode.span,
                        "invalid POWERSET member mode",
                    ))
                }
            };
            return Ok(Type::PowerSet(crate::types::PowerSetType { member }));
        }
        if mode.access && mode.arrays.is_empty() {
            let record_ref = mode
                .buffer_element
                .as_deref()
                .ok_or_else(|| Error::coded("E0400", mode.span, "ACCESS requires a record mode"))?;
            let record_ty = self.resolve_mode(record_ref)?;
            let record = crate::types::AccessRecord::from_type(record_ty).ok_or_else(|| {
                Error::coded(
                    "E0400",
                    record_ref.span,
                    format!(
                        "ACCESS record mode is not supported: {}",
                        record_ty.describe()
                    ),
                )
            })?;
            if !record.is_line_string()
                && !crate::modes::access_record_supported(record, &self.modes)
            {
                return Err(Error::coded(
                    "E0400",
                    record_ref.span,
                    format!(
                        "ACCESS record mode contains unsupported fields: {}",
                        record_ty.describe()
                    ),
                ));
            }
            if mode.access_dynamic
                && !crate::modes::access_record_variable_length(record, &self.modes)
            {
                return Err(Error::coded(
                    "E0400",
                    record_ref.span,
                    format!(
                        "DYNAMIC ACCESS record mode must be variable-length: {}",
                        record_ty.describe()
                    ),
                ));
            }
            return Ok(Type::Access(crate::types::AccessType {
                indexed: mode.access_indexed,
                index: mode
                    .access_index
                    .map(|bounds| crate::types::ArrayDimension {
                        low: bounds.low,
                        high: bounds.high,
                    }),
                wide: record.wide(),
                dynamic: mode.access_dynamic,
                record,
            }));
        }
        if !mode.arrays.is_empty() {
            let element_mode = ModeRef {
                name: mode.name.clone(),
                arrays: Vec::new(),
                string_length: mode.string_length,
                varying: mode.varying,
                access: mode.access,
                range: None,
                access_dynamic: mode.access_dynamic,
                powerset: mode.powerset,
                reference: mode.element_reference,
                row: mode.element_row,
                element_reference: false,
                element_row: false,
                buffer_element: None,
                access_indexed: mode.access_indexed,
                access_index: mode.access_index,
                span: mode.span,
            };
            let base = self.resolve_mode(&element_mode)?;
            let Some(element) = crate::types::ArrayElement::from_type(base) else {
                return Err(Error::coded(
                    "E0500",
                    mode.span,
                    format!(
                        "array elements must be scalar or structure modes, found {}",
                        base.describe()
                    ),
                ));
            };
            return crate::types::array_type_from_bounds(&mode.arrays, element)
                .ok_or_else(|| Error::coded("E0500", mode.span, "unsupported array dimensions"));
        }
        if let Some(length) = mode.string_length {
            return Ok(match mode.name.as_str() {
                "TEXT" => Type::Text {
                    length,
                    wide: false,
                    indexed: mode.access_indexed,
                    index: mode
                        .access_index
                        .map(|bounds| crate::types::ArrayDimension {
                            low: bounds.low,
                            high: bounds.high,
                        }),
                },
                "WTEXT" => Type::Text {
                    length,
                    wide: true,
                    indexed: mode.access_indexed,
                    index: mode
                        .access_index
                        .map(|bounds| crate::types::ArrayDimension {
                            low: bounds.low,
                            high: bounds.high,
                        }),
                },
                "WCHARS" => Type::WBoundedString {
                    length,
                    varying: mode.varying,
                },
                "BOOLS" => Type::BoundedBits {
                    length,
                    varying: mode.varying,
                },
                _ => Type::BoundedString {
                    length,
                    varying: mode.varying,
                },
            });
        }
        let floor = self.local_floor();
        for scope in self.locals[floor..].iter().rev() {
            if let Some(ty) = scope.modes.get(&mode.name) {
                return Ok(*ty);
            }
        }
        if let Some(scope) = self.active_module_scope() {
            if let Some(ty) = scope.modes.get(&mode.name) {
                return Ok(*ty);
            }
            if let Some(exports) = scope.exports.get(&mode.name) {
                if let [ReachBinding {
                    kind: ReachKind::Mode(ty),
                    meta,
                    ..
                }] = exports.as_slice()
                {
                    if meta.prefix.is_empty() {
                        return Ok(*ty);
                    }
                }
            }
        }
        resolve_mode_with(mode, &self.modules[self.active_module].modes)
    }

    fn active_module_scope(&self) -> Option<&Scope<'a>> {
        if let Some(key) = self.active_scope_key {
            for scope in self.locals.iter().rev() {
                if scope.key == Some(key) {
                    return Some(scope);
                }
            }
            return self.nested_scopes.get(&key);
        }
        self.modules.get(self.active_module)
    }

    fn object_value_from_scope(&mut self, id: types::MoretaId, span: Span) -> Result<Value, Error> {
        let names: Vec<String> = self
            .modes
            .get_moreta(id)
            .components
            .iter()
            .filter_map(|component| match component {
                crate::modes::MoretaComponent::Var { name, .. } => Some(name.clone()),
                crate::modes::MoretaComponent::Proc { .. }
                | crate::modes::MoretaComponent::Mode { .. } => None,
            })
            .collect();
        let mut values = Vec::with_capacity(names.len());
        for name in names {
            let value = self
                .find_var_cell(&name)
                .map(|cell| cell.borrow().value.clone())
                .unwrap_or(Value::Undefined);
            values.push((name, value));
        }
        let _ = span;
        Ok(Value::Moreta {
            id: next_object_id(),
            components: values,
        })
    }

    fn apply_object_value_to_scope(
        &mut self,
        id: types::MoretaId,
        value: Value,
        span: Span,
    ) -> Result<(), Error> {
        let Value::Moreta {
            components: values, ..
        } = value
        else {
            return Err(Error::coded("E0500", span, "expected a module-mode object"));
        };
        let names: Vec<String> = self
            .modes
            .get_moreta(id)
            .components
            .iter()
            .filter_map(|component| match component {
                crate::modes::MoretaComponent::Var { name, .. } => Some(name.clone()),
                crate::modes::MoretaComponent::Proc { .. }
                | crate::modes::MoretaComponent::Mode { .. } => None,
            })
            .collect();
        for (name, value) in values {
            if names.contains(&name) {
                for scope in self.locals.iter_mut().rev() {
                    if let Some(cell) = scope.vars.get(&name) {
                        write_var_value(&mut cell.borrow_mut(), value.clone());
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    fn invoke_component_on_value(
        &mut self,
        id: types::MoretaId,
        proc_span: Span,
        value: Value,
        args: Vec<Value>,
        span: Span,
    ) -> Result<Value, Error> {
        let temp = "\u{0}component".to_owned();
        let cell = Rc::new(RefCell::new(Var::new(Type::Moreta(id), value)));
        self.locals.push(Scope::default());
        self.locals
            .last_mut()
            .expect("component scope")
            .vars
            .insert(temp.clone(), Rc::clone(&cell));
        let call_args = args.into_iter().map(CallArgument::Value).collect();
        let result = self.call_method(&temp, proc_span, call_args, 0, span, false);
        let updated = self
            .locals
            .last_mut()
            .expect("component scope")
            .vars
            .remove(&temp)
            .map(|cell| cell.borrow().value.clone())
            .unwrap_or(Value::Undefined);
        self.locals.pop();
        result?;
        Ok(updated)
    }

    fn current_self_value(&mut self, id: types::MoretaId, span: Span) -> Result<Value, Error> {
        let names: Vec<String> = self
            .modes
            .get_moreta(id)
            .components
            .iter()
            .filter_map(|component| match component {
                crate::modes::MoretaComponent::Var { name, .. } => Some(name.clone()),
                crate::modes::MoretaComponent::Proc { .. }
                | crate::modes::MoretaComponent::Mode { .. } => None,
            })
            .collect();
        let mut values = Vec::with_capacity(names.len());
        for name in names {
            let value = self
                .find_var_cell(&name)
                .map(|cell| cell.borrow().value.clone())
                .unwrap_or(Value::Undefined);
            values.push((name, value));
        }
        let _ = span;
        let object_id = self
            .self_cells
            .last()
            .and_then(|cell| match &cell.borrow().value {
                Value::Moreta { id, .. } => Some(*id),
                _ => None,
            })
            .unwrap_or_else(next_object_id);
        Ok(Value::Moreta {
            id: object_id,
            components: values,
        })
    }

    fn refresh_self_locals(&mut self, id: types::MoretaId, span: Span) -> Result<(), Error> {
        let Some(cell) = self.self_cells.last().cloned() else {
            return Ok(());
        };
        let Value::Moreta {
            components: values, ..
        } = cell.borrow().value.clone()
        else {
            return Ok(());
        };
        let names: Vec<String> = self
            .modes
            .get_moreta(id)
            .components
            .iter()
            .filter_map(|component| match component {
                crate::modes::MoretaComponent::Var { name, .. } => Some(name.clone()),
                crate::modes::MoretaComponent::Proc { .. }
                | crate::modes::MoretaComponent::Mode { .. } => None,
            })
            .collect();
        for (name, value) in values {
            if !names.contains(&name) {
                continue;
            }
            for scope in self.locals.iter_mut().rev() {
                if let Some(cell) = scope.vars.get(&name) {
                    cell.borrow_mut().value = value.clone();
                    break;
                }
            }
        }
        let _ = span;
        Ok(())
    }

    fn intern_ref(&mut self, cell: VarCell, allocated: bool) -> usize {
        let existing = self.refs.borrow().iter().position(|slot| {
            slot.as_ref().is_some_and(
                |slot| matches!(slot, RefSlot::Cell(existing) if Rc::ptr_eq(existing, &cell)),
            )
        });
        if let Some(index) = existing {
            if allocated {
                if let Some(flag) = self.ref_allocated.borrow_mut().get_mut(index) {
                    *flag = true;
                }
            }
            return index;
        }
        let index = {
            let mut refs = self.refs.borrow_mut();
            let index = refs.len();
            refs.push(Some(RefSlot::Cell(cell)));
            index
        };
        self.ref_allocated.borrow_mut().push(allocated);
        index
    }

    fn intern_slot(&mut self, slot: RefSlot) -> usize {
        let index = {
            let mut refs = self.refs.borrow_mut();
            let index = refs.len();
            refs.push(Some(slot));
            index
        };
        self.ref_allocated.borrow_mut().push(false);
        index
    }

    fn slot_for_target(&mut self, target: &ir::AssignTarget, span: Span) -> Result<RefSlot, Error> {
        match target {
            ir::AssignTarget::Var(name) => {
                let cell = self.find_var_cell(name).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{name}`"))
                })?;
                Ok(RefSlot::Cell(cell))
            }
            ir::AssignTarget::Field {
                root,
                indices,
                array,
                path,
                ty,
            } => {
                let offset = if indices.is_empty() {
                    None
                } else {
                    let array = array.ok_or_else(|| {
                        Error::coded(
                            "E0500",
                            span,
                            "internal: indexed reference has no array mode",
                        )
                    })?;
                    let mut values = Vec::with_capacity(indices.len());
                    for index in indices {
                        let value = self.eval_ir(index)?;
                        let (value, _) = self.expect_int(value, index.span())?;
                        values.push(value);
                    }
                    Some(array_offset(array, &values, span)?)
                };
                let root = self.find_var_cell(root).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{root}`"))
                })?;
                Ok(RefSlot::Path {
                    root,
                    offset,
                    path: path.clone(),
                    ty: *ty,
                })
            }
            ir::AssignTarget::Index {
                name,
                indices,
                array,
                ty,
            } => {
                let mut values = Vec::with_capacity(indices.len());
                for index in indices {
                    let value = self.eval_ir(index)?;
                    let (value, _) = self.expect_int(value, index.span())?;
                    values.push(value);
                }
                let offset = array_offset(*array, &values, span)?;
                let root = self.find_var_cell(name).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{name}`"))
                })?;
                Ok(RefSlot::Path {
                    root,
                    offset: Some(offset),
                    path: Vec::new(),
                    ty: *ty,
                })
            }
            _ => Err(Error::coded(
                "E0507",
                span,
                "this location cannot be referenced",
            )),
        }
    }

    fn eval_reference(&mut self, reference: &ir::Node, span: Span) -> Result<RefSlot, Error> {
        match self.eval_ir(reference)? {
            Value::Ref(Some(handle)) => self
                .refs
                .borrow()
                .get(handle)
                .cloned()
                .flatten()
                .ok_or_else(|| {
                    Error::exception("EMPTY", span, "EMPTY: reference lifetime has ended")
                }),
            Value::Ref(None) => Err(Error::exception("EMPTY", span, "EMPTY: NULL reference")),
            _ => Err(Error::coded("E0507", span, "expected a reference value")),
        }
    }

    fn slot_ty(&self, slot: &RefSlot) -> Type {
        match slot {
            RefSlot::Cell(cell) => cell.borrow().ty,
            RefSlot::Path { ty, .. } => *ty,
        }
    }

    fn read_slot(&mut self, slot: &RefSlot, span: Span) -> Result<Value, Error> {
        match slot {
            RefSlot::Cell(cell) => {
                let var = cell.borrow();
                if let Some(text) = &var.text {
                    let record = text.borrow().record.clone();
                    return Ok(record.borrow().value.clone());
                }
                Ok(var.value.clone())
            }
            RefSlot::Path {
                root, offset, path, ..
            } => {
                let value = root.borrow().value.clone();
                let value = match offset {
                    Some(offset) => read_array_at(value, *offset, span)?,
                    None => value,
                };
                read_path(value, path, span)
            }
        }
    }

    fn write_slot(&mut self, slot: &RefSlot, value: Value, span: Span) -> Result<(), Error> {
        match slot {
            RefSlot::Cell(cell) => {
                write_var_value(&mut cell.borrow_mut(), value);
                Ok(())
            }
            RefSlot::Path {
                root, offset, path, ..
            } => {
                let mut var = root.borrow_mut();
                let target = match offset {
                    Some(offset) => array_at_mut(&mut var.value, *offset, span)?,
                    None => &mut var.value,
                };
                if path.is_empty() {
                    *target = value;
                    Ok(())
                } else {
                    assign_path(target, path, value, span)
                }
            }
        }
    }

    fn next_timeout_id(&mut self) -> u64 {
        let id = self.next_timeout_id;
        self.next_timeout_id += 1;
        id
    }

    fn push_time_supervision(
        &mut self,
        deadline: Option<Instant>,
        pending: Option<std::time::Duration>,
    ) -> u64 {
        let id = self.next_timeout_id();
        self.time_supervisions.push(TimeSupervision {
            id,
            deadline,
            pending,
        });
        id
    }

    fn pop_time_supervision(&mut self, id: u64) {
        if let Some(index) = self
            .time_supervisions
            .iter()
            .position(|supervision| supervision.id == id)
        {
            self.time_supervisions.remove(index);
        }
    }

    fn activate_pending_timeouts(&mut self) {
        let now = Instant::now();
        for supervision in &mut self.time_supervisions {
            if let Some(duration) = supervision.pending.take() {
                supervision.deadline = Some(now + duration);
            }
        }
    }

    fn earliest_deadline(&self) -> Option<Instant> {
        self.time_supervisions
            .iter()
            .filter_map(|supervision| supervision.deadline)
            .min()
    }

    fn timeoutable_deadline(&mut self) -> Option<Instant> {
        self.activate_pending_timeouts();
        self.earliest_deadline()
    }

    fn take_expired_supervision(&mut self, now: Instant) -> Option<u64> {
        let selected = self
            .time_supervisions
            .iter()
            .enumerate()
            .filter(|(_, supervision)| supervision.deadline.is_some_and(|deadline| deadline <= now))
            .min_by_key(|(_, supervision)| (supervision.deadline, supervision.id))
            .map(|(index, _)| index);
        selected.map(|index| self.time_supervisions.remove(index).id)
    }

    fn timeout_error(&mut self, span: Span, message: &str) -> Error {
        let now = Instant::now();
        if let Some(id) = self.take_expired_supervision(now) {
            return Error::timeout(span, id, message);
        }
        if let Some(index) = self
            .time_supervisions
            .iter()
            .enumerate()
            .min_by_key(|(_, supervision)| (supervision.deadline, supervision.id))
            .map(|(index, _)| index)
        {
            let id = self.time_supervisions.remove(index).id;
            return Error::timeout(span, id, message);
        }
        Error::exception("Z200_TIMEOUT", span, message)
    }

    fn acquire_object(&mut self, object: usize) -> Result<(), Error> {
        if let Some(depth) = self.object_depths.get_mut(&object) {
            *depth += 1;
            return Ok(());
        }
        let owner = self.scheduler.borrow().object_owner.get(&object).copied();
        match owner {
            None => {
                self.scheduler
                    .borrow_mut()
                    .object_owner
                    .insert(object, self.process_id);
            }
            Some(owner) if owner == self.process_id => {}
            Some(_) => {
                let deadline = self.timeoutable_deadline();
                if cooperative_acquire_object(object, deadline)? {
                    return Err(
                        self.timeout_error(Span::new(SourceId(0), 0, 0), "region call timed out")
                    );
                }
            }
        }
        self.object_depths.insert(object, 1);
        Ok(())
    }

    fn release_object(&mut self, object: usize) {
        let Some(depth) = self.object_depths.get_mut(&object) else {
            return;
        };
        *depth -= 1;
        if *depth > 0 {
            return;
        }
        self.object_depths.remove(&object);
        let mut scheduler = self.scheduler.borrow_mut();
        if let Some(waiters) = scheduler.object_waiters.get_mut(&object) {
            if !waiters.is_empty() {
                let (_, entry) = waiters.remove(0);
                scheduler.object_owner.insert(object, entry.id);
                scheduler.ready.push_back(Runnable {
                    input: ProcessInput::None,
                    entry,
                });
                return;
            }
        }
        scheduler.object_owner.remove(&object);
    }

    fn acquire_region(&mut self, region: usize) -> Result<(), Error> {
        if let Some(depth) = self.region_depths.get_mut(&region) {
            *depth += 1;
            return Ok(());
        }
        let owner = self.scheduler.borrow().region_owner.get(&region).copied();
        match owner {
            None => {
                self.scheduler
                    .borrow_mut()
                    .region_owner
                    .insert(region, self.process_id);
            }
            Some(owner) if owner == self.process_id => {}
            Some(_) => {
                let deadline = self.timeoutable_deadline();
                if cooperative_acquire_region(region, deadline)? {
                    return Err(
                        self.timeout_error(Span::new(SourceId(0), 0, 0), "region call timed out")
                    );
                }
            }
        }
        self.region_depths.insert(region, 1);
        Ok(())
    }

    fn release_region(&mut self, region: usize) {
        let Some(depth) = self.region_depths.get_mut(&region) else {
            return;
        };
        *depth -= 1;
        if *depth > 0 {
            return;
        }
        self.region_depths.remove(&region);
        let mut scheduler = self.scheduler.borrow_mut();
        if let Some(waiters) = scheduler.region_waiters.get_mut(&region) {
            if !waiters.is_empty() {
                let (_, entry) = waiters.remove(0);
                scheduler.region_owner.insert(region, entry.id);
                scheduler.ready.push_back(Runnable {
                    input: ProcessInput::None,
                    entry,
                });
                return;
            }
        }
        scheduler.region_owner.remove(&region);
    }

    fn buffer_location(
        &self,
        name: &str,
        span: Span,
    ) -> Result<(usize, Option<usize>, Type), Error> {
        let cell = self
            .find_var_cell(name)
            .ok_or_else(|| Error::coded("E0505", span, format!("unknown buffer `{name}`")))?;
        let ty = cell.borrow().ty;
        let Type::Buffer { length, element } = ty else {
            return Err(Error::coded(
                "E0507",
                span,
                format!("`{name}` is not a BUFFER location"),
            ));
        };
        Ok((Rc::as_ptr(&cell) as usize, length, element.ty()))
    }

    fn take_buffer_value(&mut self, name: &str, key: usize) -> Option<(Vec<Value>, usize)> {
        let mut scheduler = self.scheduler.borrow_mut();
        let state = scheduler.buffers.get_mut(&key)?;
        let message_index = {
            let mut best: Option<usize> = None;
            for (index, message) in state.messages.iter().enumerate() {
                if best
                    .map(|best| message.priority > state.messages[best].priority)
                    .unwrap_or(true)
                {
                    best = Some(index);
                }
            }
            best
        };
        let (received, sender, sender_entry) = if let Some(index) = message_index {
            let message = state.messages.remove(index)?;
            let mut sender_entry = None;
            if let Some(sender_index) = {
                let mut best: Option<usize> = None;
                for (index, sender) in state.senders.iter().enumerate() {
                    if best
                        .map(|best| sender.priority > state.senders[best].priority)
                        .unwrap_or(true)
                    {
                        best = Some(index);
                    }
                }
                best
            } {
                let sender = state.senders.remove(sender_index);
                let slot = Rc::clone(&sender.slot);
                let entry = slot.borrow_mut().take();
                if let Some(entry) = entry {
                    state.messages.push_back(BufferMessage {
                        priority: sender.priority,
                        sender: sender.id,
                        values: sender.values,
                    });
                    sender_entry = Some(entry);
                }
            }
            (message.values, message.sender, sender_entry)
        } else {
            let sender_index = {
                let mut best: Option<usize> = None;
                for (index, sender) in state.senders.iter().enumerate() {
                    if best
                        .map(|best| sender.priority > state.senders[best].priority)
                        .unwrap_or(true)
                    {
                        best = Some(index);
                    }
                }
                best
            }?;
            let sender = state.senders.remove(sender_index);
            let slot = Rc::clone(&sender.slot);
            let entry = slot.borrow_mut().take()?;
            (sender.values, sender.id, Some(entry))
        };
        if let Some(entry) = sender_entry {
            scheduler.ready.push_back(Runnable {
                input: ProcessInput::None,
                entry,
            });
        }
        let _ = name;
        Some((received, sender))
    }

    fn task_object_key(&self, name: &str) -> Option<usize> {
        let cell = self.find_var_cell(name)?;
        let Type::Moreta(id) = cell.borrow().ty else {
            return None;
        };
        if self.modes.get_moreta(id).kind != crate::ast::MoretaKind::Task {
            return None;
        }
        let value = cell.borrow().value.clone();
        match &value {
            Value::Moreta { id, .. } => Some(*id),
            _ => Some(Rc::as_ptr(&cell) as usize),
        }
    }

    fn event_location(&self, name: &str, span: Span) -> Result<(usize, Option<usize>), Error> {
        if let Some(id) = self.self_modes.last().copied() {
            if let Some(ty @ Type::Event { length }) = self.modes.moreta_var_inherited(id, name) {
                let object_id = self
                    .self_cells
                    .last()
                    .map(|cell| match &cell.borrow().value {
                        Value::Moreta { id, .. } => *id,
                        _ => Rc::as_ptr(cell) as usize,
                    })
                    .unwrap_or_default();
                let key = (object_id, name.to_owned());
                let cell = self
                    .event_cells
                    .borrow_mut()
                    .entry(key)
                    .or_insert_with(|| Rc::new(RefCell::new(Var::new(ty, Value::Undefined))))
                    .clone();
                return Ok((Rc::as_ptr(&cell) as usize, length));
            }
        }
        let cell = self
            .find_var_cell(name)
            .ok_or_else(|| Error::coded("E0505", span, format!("unknown event `{name}`")))?;
        let Type::Event { length } = cell.borrow().ty else {
            return Err(Error::coded(
                "E0507",
                span,
                format!("`{name}` is not an EVENT location"),
            ));
        };
        let key = Rc::as_ptr(&cell) as usize;
        Ok((key, length))
    }

    fn target_type(&self, target: &ir::AssignTarget, span: Span) -> Result<Type, Error> {
        match target {
            ir::AssignTarget::Var(name) => {
                let cell = self.find_var_cell(name).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{name}`"))
                })?;
                let ty = cell.borrow().ty;
                Ok(ty)
            }
            ir::AssignTarget::Field { ty, .. } => Ok(*ty),
            ir::AssignTarget::Index { ty, .. } => Ok(*ty),
            ir::AssignTarget::Slice { ty, .. }
            | ir::AssignTarget::SliceDynamic { ty, .. }
            | ir::AssignTarget::Deref { ty, .. }
            | ir::AssignTarget::DerefField { ty, .. }
            | ir::AssignTarget::DerefIndex { ty, .. } => Ok(*ty),
            ir::AssignTarget::MultiSlice { result, .. } => Ok(Type::MultiArray(*result)),
        }
    }

    fn read_target(&mut self, target: &ir::AssignTarget, span: Span) -> Result<Value, Error> {
        match target {
            ir::AssignTarget::Var(name) => self.read_var(name, span),
            ir::AssignTarget::Field {
                root,
                indices,
                array,
                path,
                ..
            } => {
                let root_ty = self
                    .find_var_cell(root)
                    .map(|cell| cell.borrow().ty)
                    .ok_or_else(|| {
                        Error::coded("E0505", span, format!("unknown variable `{root}`"))
                    })?;
                let value = self.read_var(root, span)?;
                let (value, base_ty) = if indices.is_empty() {
                    (value, root_ty)
                } else {
                    let array = array.ok_or_else(|| {
                        Error::coded("E0500", span, "internal: indexed field has no array mode")
                    })?;
                    let mut index_values = Vec::with_capacity(indices.len());
                    for index in indices {
                        let index_value = self.eval_ir(index)?;
                        let (index, _) = self.expect_int(index_value, index.span())?;
                        index_values.push(index);
                    }
                    let offset = array_offset(array, &index_values, span)?;
                    let element_ty = match array {
                        Type::Array(array) => array.element.ty(),
                        Type::MultiArray(array) => array.element.ty(),
                        _ => root_ty,
                    };
                    (read_array_at(value, offset, span)?, element_ty)
                };
                self.check_variant_path_present(&value, base_ty, path, span)?;
                read_path(value, path, span)
            }
            ir::AssignTarget::Index {
                name,
                indices,
                array,
                ..
            } => {
                let value = self.read_var(name, span)?;
                let mut index_values = Vec::with_capacity(indices.len());
                for index in indices {
                    let index_value = self.eval_ir(index)?;
                    let (index, _) = self.expect_int(index_value, index.span())?;
                    index_values.push(index);
                }
                let offset = array_offset(*array, &index_values, span)?;
                read_array_at(value, offset, span)
            }
            ir::AssignTarget::Slice {
                name,
                offset,
                count,
                ty,
            } => {
                let Type::Array(array) = ty else {
                    return Err(Error::coded(
                        "E0500",
                        span,
                        "internal: slice is not an array",
                    ));
                };
                let value = self.read_var(name, span)?;
                read_array_slice(value, *offset, *count, array.low, span)
            }
            ir::AssignTarget::SliceDynamic {
                name,
                first,
                last,
                up,
                low,
                ..
            } => {
                let value = self.read_var(name, span)?;
                let len = array_len(&value, span)?;
                let first_value = self.eval_ir(first)?;
                let (first_value, _) = self.expect_int(first_value, first.span())?;
                let last_value = self.eval_ir(last)?;
                let (last_value, _) = self.expect_int(last_value, last.span())?;
                let (offset, count) =
                    dynamic_slice_range(len, *low, first_value, last_value, *up, span)?;
                read_array_slice(value, offset, count, *low, span)
            }
            ir::AssignTarget::MultiSlice {
                name,
                source,
                result,
                ..
            } => {
                let value = self.read_var(name, span)?;
                extract_multidim_slice(value, *source, *result, span)
            }
            ir::AssignTarget::DerefIndex {
                reference,
                indices,
                array,
                ..
            } => {
                let slot = self.eval_reference(reference, span)?;
                let value = self.read_slot(&slot, span)?;
                let mut index_values = Vec::with_capacity(indices.len());
                for index in indices {
                    let index_value = self.eval_ir(index)?;
                    let (index, _) = self.expect_int(index_value, index.span())?;
                    index_values.push(index);
                }
                let offset = array_offset(*array, &index_values, span)?;
                read_array_at(value, offset, span)
            }
            ir::AssignTarget::Deref { reference, ty } => {
                let slot = self.eval_reference(reference, span)?;
                let cell_ty = self.slot_ty(&slot);
                let value = self.read_slot(&slot, span)?;
                if cell_ty != *ty {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "reference mode does not match the referenced location",
                    ));
                }
                if matches!(value, Value::Undefined) {
                    return Err(Error::coded("E0504", span, "use of undefined value"));
                }
                self.convert(value, *ty, span)
            }
            ir::AssignTarget::DerefField {
                reference, path, ..
            } => {
                let slot = self.eval_reference(reference, span)?;
                let value = self.read_slot(&slot, span)?;
                read_path(value, path, span)
            }
        }
    }

    fn assign_target(
        &mut self,
        target: &ir::AssignTarget,
        value: Value,
        span: Span,
    ) -> Result<(), Error> {
        match target {
            ir::AssignTarget::Var(name) => self.assign_var(name, value, span),
            ir::AssignTarget::Field {
                root,
                indices,
                array,
                path,
                ty,
            } => {
                let object = self.task_object_key(root);
                if let Some(object) = object {
                    self.acquire_object(object)?;
                }
                let result = (|| {
                    let value = self.convert(value, *ty, span)?;
                    let offset = if indices.is_empty() {
                        None
                    } else {
                        let array = array.ok_or_else(|| {
                            Error::coded("E0500", span, "internal: indexed field has no array mode")
                        })?;
                        let mut index_values = Vec::with_capacity(indices.len());
                        for index in indices {
                            let index_value = self.eval_ir(index)?;
                            let (index, _) = self.expect_int(index_value, index.span())?;
                            index_values.push(index);
                        }
                        Some(array_offset(array, &index_values, span)?)
                    };
                    let cell = self.find_var_cell(root).ok_or_else(|| {
                        Error::coded("E0505", span, format!("unknown variable `{root}`"))
                    })?;
                    let root_ty = cell.borrow().ty;
                    let mut var = cell.borrow_mut();
                    let target = match offset {
                        Some(offset) => array_at_mut(&mut var.value, offset, span)?,
                        None => &mut var.value,
                    };
                    let base_ty = if offset.is_some() {
                        match array {
                            Some(Type::Array(array)) => array.element.ty(),
                            Some(Type::MultiArray(array)) => array.element.ty(),
                            _ => root_ty,
                        }
                    } else {
                        root_ty
                    };
                    self.check_variant_path_present(&target.clone(), base_ty, path, span)?;
                    assign_path(target, path, value, span)
                })();
                if let Some(object) = object {
                    self.release_object(object);
                }
                result
            }
            ir::AssignTarget::Index {
                name,
                indices,
                array,
                ty,
            } => {
                let value = self.convert(value, *ty, span)?;
                let mut index_values = Vec::with_capacity(indices.len());
                for index in indices {
                    let index_value = self.eval_ir(index)?;
                    let (index, _) = self.expect_int(index_value, index.span())?;
                    index_values.push(index);
                }
                let offset = array_offset(*array, &index_values, span)?;
                let cell = self.find_var_cell(name).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{name}`"))
                })?;
                let mut cell = cell.borrow_mut();
                assign_array_at(&mut cell.value, offset, value, span)
            }
            ir::AssignTarget::Slice {
                name,
                offset,
                count,
                ty,
            } => {
                let value = self.convert(value, *ty, span)?;
                let cell = self.find_var_cell(name).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{name}`"))
                })?;
                let mut var = cell.borrow_mut();
                assign_array_slice(&mut var.value, *offset, *count, value, span)
            }
            ir::AssignTarget::SliceDynamic {
                name,
                first,
                last,
                up,
                low,
                ty,
            } => {
                let value = self.convert(value, *ty, span)?;
                let first_value = self.eval_ir(first)?;
                let (first_value, _) = self.expect_int(first_value, first.span())?;
                let last_value = self.eval_ir(last)?;
                let (last_value, _) = self.expect_int(last_value, last.span())?;
                let cell = self.find_var_cell(name).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{name}`"))
                })?;
                let mut var = cell.borrow_mut();
                let len = array_len(&var.value, span)?;
                let (offset, count) =
                    dynamic_slice_range(len, *low, first_value, last_value, *up, span)?;
                assign_array_slice(&mut var.value, offset, count, value, span)
            }
            ir::AssignTarget::MultiSlice {
                name,
                source,
                result,
                ..
            } => {
                let value = self.convert(value, Type::MultiArray(*result), span)?;
                let cell = self.find_var_cell(name).ok_or_else(|| {
                    Error::coded("E0505", span, format!("unknown variable `{name}`"))
                })?;
                let mut var = cell.borrow_mut();
                assign_multidim_slice(&mut var.value, *source, *result, value, span)
            }
            ir::AssignTarget::DerefIndex {
                reference,
                indices,
                array,
                ty,
            } => {
                let value = self.convert(value, *ty, span)?;
                let slot = self.eval_reference(reference, span)?;
                let mut object = self.read_slot(&slot, span)?;
                let mut index_values = Vec::with_capacity(indices.len());
                for index in indices {
                    let index_value = self.eval_ir(index)?;
                    let (index, _) = self.expect_int(index_value, index.span())?;
                    index_values.push(index);
                }
                let offset = array_offset(*array, &index_values, span)?;
                assign_array_at(&mut object, offset, value, span)?;
                self.write_slot(&slot, object, span)
            }
            ir::AssignTarget::Deref { reference, ty } => {
                let value = self.convert(value, *ty, span)?;
                let slot = self.eval_reference(reference, span)?;
                if self.slot_ty(&slot) != *ty {
                    return Err(Error::coded(
                        "E0507",
                        span,
                        "reference mode does not match the referenced location",
                    ));
                }
                self.write_slot(&slot, value, span)
            }
            ir::AssignTarget::DerefField {
                reference,
                path,
                ty,
            } => {
                let value = self.convert(value, *ty, span)?;
                let slot = self.eval_reference(reference, span)?;
                let mut object = self.read_slot(&slot, span)?;
                assign_path(&mut object, path, value, span)?;
                self.write_slot(&slot, object, span)
            }
        }
    }

    fn read_var(&self, name: &str, span: Span) -> Result<Value, Error> {
        let cell = self
            .find_var_cell(name)
            .ok_or_else(|| Error::coded("E0505", span, format!("unknown variable `{name}`")))?;
        let var = cell.borrow();
        if let Some(text) = &var.text {
            let record = text.borrow().record.clone();
            let value = record.borrow().value.clone();
            return match value {
                Value::Undefined => Err(Error::coded(
                    "E0504",
                    span,
                    format!("use of undefined value `{name}`"),
                )),
                value => Ok(value),
            };
        }
        match &var.value {
            Value::Undefined => Err(Error::coded(
                "E0504",
                span,
                format!("use of undefined value `{name}`"),
            )),
            value => Ok(value.clone()),
        }
    }

    fn assign_var(&mut self, name: &str, value: Value, span: Span) -> Result<(), Error> {
        let cell = self
            .find_var_cell(name)
            .ok_or_else(|| Error::coded("E0505", span, format!("unknown variable `{name}`")))?;
        let ty = cell.borrow().ty;
        let value = self.convert(value, ty, span)?;
        write_var_value(&mut cell.borrow_mut(), value);
        Ok(())
    }

    fn find_var_cell(&self, name: &str) -> Option<VarCell> {
        let floor = self.local_floor();
        for scope in self.locals[floor..].iter().rev() {
            if let Some(cell) = scope.vars.get(name) {
                return Some(cell.clone());
            }
            if let Some(exports) = scope.exports.get(name) {
                if let [ReachBinding {
                    kind: ReachKind::Var(cell),
                    meta,
                    ..
                }] = exports.as_slice()
                {
                    if meta.prefix.is_empty() {
                        return Some(cell.clone());
                    }
                }
            }
        }
        let module = self.active_module_scope()?;
        if let Some(cell) = module.vars.get(name) {
            return Some(cell.clone());
        }
        if let Some(exports) = module.exports.get(name) {
            if let [ReachBinding {
                kind: ReachKind::Var(cell),
                ..
            }] = exports.as_slice()
            {
                return Some(cell.clone());
            }
        }
        None
    }

    fn lookup_signal_modes(&self, name: &str) -> Option<Vec<Type>> {
        let floor = self.local_floor();
        for scope in self.locals[floor..].iter().rev() {
            if let Some(modes) = scope.signals.get(name) {
                return Some(modes.clone());
            }
        }
        for scope in self.modules.iter().rev() {
            if let Some(modes) = scope.signals.get(name) {
                return Some(modes.clone());
            }
        }
        None
    }

    fn lookup_signal_target(&self, name: &str) -> Option<Option<String>> {
        let floor = self.local_floor();
        for scope in self.locals[floor..].iter().rev() {
            if let Some(target) = scope.signal_targets.get(name) {
                return Some(target.clone());
            }
        }
        for scope in self.modules.iter().rev() {
            if let Some(target) = scope.signal_targets.get(name) {
                return Some(target.clone());
            }
        }
        None
    }

    fn lookup_process(&self, name: &str) -> Option<ProcessRef<'a>> {
        let floor = self.local_floor();
        for scope in self.locals[floor..].iter().rev() {
            if let Some(process_ref) = scope.processes.get(name) {
                return Some(*process_ref);
            }
        }
        let scope = self.active_module_scope()?;
        scope.processes.get(name).copied()
    }

    fn fork_for_process(&self, module: usize, scope_key: Option<Span>) -> Interpreter<'a> {
        Interpreter {
            profile: self.profile,
            modules: self.modules.clone(),
            locals: Vec::new(),
            call_bases: Vec::new(),
            active_module: module,
            active_scope_key: scope_key,
            module_floor: 0,
            depth: 0,
            yield_interval: self.yield_interval,
            yield_counter: 0,
            exports: self.exports.clone(),
            modes: Rc::clone(&self.modes),
            module_modes: self.module_modes.clone(),
            reaches: self.reaches.clone(),
            modules_by_span: self.modules_by_span.clone(),
            proc_defs: self.proc_defs.clone(),
            process_defs: self.process_defs.clone(),
            regions: self.regions.clone(),
            process_id: usize::MAX,
            process_name: String::new(),
            is_task_process: false,
            region_depths: HashMap::new(),
            object_depths: HashMap::new(),
            time_supervisions: Vec::new(),
            next_timeout_id: 1,
            scheduler: Rc::clone(&self.scheduler),
            moreta_decls: self.moreta_decls.clone(),
            moreta_invariants: self.moreta_invariants.clone(),
            package_names: self.package_names.clone(),
            nested_scopes: self.nested_scopes.clone(),
            exprs: self.exprs.clone(),
            bodies: self.bodies.clone(),
            proc_conditions: self.proc_conditions.clone(),
            refs: Rc::clone(&self.refs),
            ref_allocated: Rc::clone(&self.ref_allocated),
            event_cells: Rc::clone(&self.event_cells),
            self_cells: Vec::new(),
            self_modes: Vec::new(),
        }
    }

    fn stop_task_worker(&mut self, object_key: usize) -> Result<(), Error> {
        self.acquire_object(object_key)?;
        {
            let mut scheduler = self.scheduler.borrow_mut();
            scheduler.task_stopped.insert(object_key);
            scheduler.task_jobs.remove(&object_key);
            if let Some(entry) = scheduler
                .task_waiters
                .get_mut(&object_key)
                .and_then(|waiters| waiters.pop())
            {
                scheduler.ready.push_back(Runnable {
                    input: ProcessInput::TaskReady,
                    entry,
                });
            }
        }
        self.release_object(object_key);
        Ok(())
    }

    fn start_task_worker(&mut self, cell: VarCell, span: Span) -> Result<(), Error> {
        let object_key = match &cell.borrow().value {
            Value::Moreta { id, .. } => *id,
            _ => Rc::as_ptr(&cell) as usize,
        };
        {
            let scheduler = self.scheduler.borrow();
            if scheduler.task_workers.contains(&object_key) {
                return Ok(());
            }
        }
        let id = {
            let mut scheduler = self.scheduler.borrow_mut();
            let id = scheduler.next_process_id;
            scheduler.next_process_id += 1;
            scheduler.task_workers.insert(object_key);
            id
        };
        let mut child = Box::new(self.fork_for_process(self.active_module, self.active_scope_key));
        child.process_id = id;
        child.process_name = "task".to_owned();
        child.is_task_process = true;
        let yielder = Rc::new(Cell::new(std::ptr::null()));
        let yielder_slot = Rc::clone(&yielder);
        let cell_slot = Rc::clone(&cell);
        // Safety: the task worker is owned by the scheduler and dropped before the
        // borrowed program/check data leaves `run_checked`.
        let coroutine = unsafe {
            Coroutine::with_stack_unchecked(
                DefaultStack::new(8 * 1024 * 1024).expect("process coroutine stack"),
                move |current: &Yielder<ProcessInput, ProcessYield>, input: ProcessInput| {
                    let _ = input;
                    yielder_slot.set(current as *const _);
                    CURRENT_YIELDER.with(|slot| slot.set(current as *const _));
                    loop {
                        if child.scheduler.borrow().task_stopped.contains(&object_key) {
                            child
                                .scheduler
                                .borrow_mut()
                                .task_workers
                                .remove(&object_key);
                            return Ok(());
                        }
                        let job = {
                            let mut scheduler = child.scheduler.borrow_mut();
                            scheduler.task_jobs.get_mut(&object_key).and_then(|jobs| {
                                if jobs.is_empty() {
                                    return None;
                                }
                                let mut best = 0usize;
                                for index in 1..jobs.len() {
                                    if jobs[index].priority > jobs[best].priority {
                                        best = index;
                                    }
                                }
                                jobs.remove(best)
                            })
                        };
                        let Some(job) = job else {
                            let _ = cooperative_task_wait(object_key)?;
                            if child.scheduler.borrow().task_stopped.contains(&object_key) {
                                child
                                    .scheduler
                                    .borrow_mut()
                                    .task_workers
                                    .remove(&object_key);
                                return Ok(());
                            }
                            continue;
                        };
                        child.locals.push(Scope::default());
                        let temp = "\u{0}task-object".to_owned();
                        child
                            .locals
                            .last_mut()
                            .expect("task scope")
                            .vars
                            .insert(temp.clone(), Rc::clone(&cell_slot));
                        child.acquire_object(object_key)?;
                        let result = child.call_method(
                            &temp,
                            job.proc_span,
                            job.args.into_iter().map(CallArgument::Value).collect(),
                            0,
                            span,
                            false,
                        );
                        child.release_object(object_key);
                        child.locals.pop();
                        result?;
                        cooperative_yield();
                    }
                },
            )
        };
        let mut scheduler = self.scheduler.borrow_mut();
        scheduler.live_processes.insert(id);
        scheduler.process_names.insert(id, "task".to_owned());
        scheduler.ready.push_back(Runnable {
            input: ProcessInput::None,
            entry: ProcessEntry {
                id,
                coroutine,
                yielder,
            },
        });
        Ok(())
    }

    fn spawn_process(
        &mut self,
        process_ref: ProcessRef<'a>,
        values: Vec<CallArgument>,
        span: Span,
    ) -> Result<usize, Error> {
        if values.len() != process_ref.def.params.len() {
            return Err(Error::coded(
                "E0506",
                span,
                format!(
                    "process `{}` expects {} argument(s), found {}",
                    process_ref.def.name,
                    process_ref.def.params.len(),
                    values.len()
                ),
            ));
        }
        let id = {
            let mut scheduler = self.scheduler.borrow_mut();
            let id = scheduler.next_process_id;
            scheduler.next_process_id += 1;
            id
        };
        let mut child = Box::new(self.fork_for_process(process_ref.module, process_ref.scope_key));
        child.process_id = id;
        child.process_name = process_ref.def.name.clone();
        let yielder = Rc::new(Cell::new(std::ptr::null()));
        let yielder_slot = Rc::clone(&yielder);
        let def = process_ref.def;
        // Safety: the coroutine is owned by the scheduler and is dropped
        // before the borrowed program/check data leaves `run_checked`.
        let coroutine = unsafe {
            Coroutine::with_stack_unchecked(
                DefaultStack::new(8 * 1024 * 1024).expect("process coroutine stack"),
                move |current: &Yielder<ProcessInput, ProcessYield>, input: ProcessInput| {
                    let _ = input;
                    yielder_slot.set(current as *const _);
                    CURRENT_YIELDER.with(|slot| slot.set(current as *const _));
                    child.run_process(def, values)
                },
            )
        };
        let mut scheduler = self.scheduler.borrow_mut();
        scheduler.live_processes.insert(id);
        scheduler
            .process_names
            .insert(id, process_ref.def.name.clone());
        scheduler.ready.push_back(Runnable {
            input: ProcessInput::None,
            entry: ProcessEntry {
                id,
                coroutine,
                yielder,
            },
        });
        Ok(id)
    }

    fn run_process(&mut self, def: &'a ProcessDef, args: Vec<CallArgument>) -> Result<(), Error> {
        self.locals.push(Scope::default());
        self.call_bases.push(self.locals.len() - 1);
        self.depth += 1;
        let result = (|| {
            for (param, arg) in def.params.iter().zip(args) {
                let ty = self.resolve_mode(&param.mode)?;
                let cell = match (param.passing, arg) {
                    (Passing::In, CallArgument::Value(value)) => Rc::new(RefCell::new(Var::new(
                        ty,
                        self.convert(value, ty, param.span)?,
                    ))),
                    (Passing::Loc, CallArgument::Location(cell)) => {
                        if cell.borrow().ty != ty {
                            return Err(Error::coded(
                                "E0507",
                                param.span,
                                format!(
                                    "LOC process argument for `{}` has the wrong mode",
                                    param.name
                                ),
                            ));
                        }
                        cell
                    }
                    _ => {
                        return Err(Error::coded(
                            "E0500",
                            param.span,
                            format!(
                                "internal: wrong argument kind for process parameter `{}`",
                                param.name
                            ),
                        ))
                    }
                };
                self.locals
                    .last_mut()
                    .expect("process scope")
                    .vars
                    .insert(param.name.clone(), cell);
            }
            self.declare_local(&def.declarations)?;
            self.initialize_declarations(&def.declarations)?;
            let body = self.bodies.get(def.span).ok_or_else(|| {
                Error::coded("E0500", def.span, "internal: missing process IR body")
            })?;
            let mut frame = Frame {
                result_type: None,
                result: None,
            };
            match self.exec_with_handler(def.span, &body, &mut frame)? {
                Flow::Normal | Flow::Return | Flow::Stop | Flow::Timeout | Flow::Exit(None) => {
                    Ok(())
                }
                Flow::Exit(Some(name)) => Err(Error::coded(
                    "E0508",
                    def.span,
                    format!("unknown EXIT label `{name}` in process `{}`", def.name),
                )),
                Flow::Goto(label) => Err(Error::coded(
                    "E0508",
                    def.span,
                    format!("unknown GOTO label `{label}` in process `{}`", def.name),
                )),
            }
        })();
        self.depth -= 1;
        self.call_bases.pop();
        let scope = self.locals.pop().expect("process scope");
        let destroy = self.destroy_scope_objects(&scope);
        match result {
            Ok(()) => {
                destroy?;
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    fn lookup_proc(&self, name: &str) -> Option<ProcRef<'a>> {
        let floor = self.local_floor();
        for scope in self.locals[floor..].iter().rev() {
            if let Some(proc_ref) = scope.procs.get(name) {
                return Some(*proc_ref);
            }
        }
        let scope = self.active_module_scope()?;
        if let Some(proc_ref) = scope.procs.get(name) {
            return Some(*proc_ref);
        }
        if let Some(exports) = scope.exports.get(name) {
            if let [ReachBinding {
                kind: ReachKind::Proc(proc_ref),
                meta,
                ..
            }] = exports.as_slice()
            {
                if meta.prefix.is_empty() {
                    return Some(*proc_ref);
                }
            }
        }
        None
    }

    /// Scopes below this index belong to the caller and must not be visible
    /// to a module-level procedure body.
    fn local_floor(&self) -> usize {
        let call_floor = self.call_bases.last().copied().unwrap_or(0);
        call_floor.max(self.module_floor)
    }
}

fn collect_modules_by_span(program: &Program) -> HashMap<Span, &Module> {
    let mut map = HashMap::new();
    for module in &program.modules {
        collect_module_span(module, &mut map);
    }
    map
}

fn collect_process_defs(program: &Program) -> HashMap<Span, &ProcessDef> {
    fn collect<'a>(declarations: &'a [Declaration], map: &mut HashMap<Span, &'a ProcessDef>) {
        for declaration in declarations {
            match declaration {
                Declaration::Process(def) => {
                    map.insert(def.span, def);
                }
                Declaration::Mode(mode) => {
                    if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode.body
                    {
                        collect(declarations, map);
                    }
                }
                _ => {}
            }
        }
    }
    let mut map = HashMap::new();
    for module in &program.modules {
        collect(&module.declarations, &mut map);
    }
    map
}

fn collect_proc_defs(program: &Program) -> HashMap<Span, &ProcDef> {
    let mut map = HashMap::new();
    for module in &program.modules {
        collect_module_procs(module, &mut map);
    }
    for mode_def in &program.mode_declarations {
        if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body {
            collect_declaration_procs(declarations, &mut map);
        }
    }
    map
}

fn collect_module_procs<'a>(module: &'a Module, map: &mut HashMap<Span, &'a ProcDef>) {
    collect_declaration_procs(&module.declarations, map);
    walk_action_modules(&module.actions, &mut |child| {
        collect_module_procs(child, map);
    });
}

fn collect_declaration_procs<'a>(
    declarations: &'a [Declaration],
    map: &mut HashMap<Span, &'a ProcDef>,
) {
    for declaration in declarations {
        match declaration {
            Declaration::Proc(proc_def) => {
                map.insert(proc_def.span, proc_def);
                collect_declaration_procs(&proc_def.declarations, map);
            }
            Declaration::Mode(mode_def) => {
                if let crate::ast::ModeDefinitionBody::Moreta { declarations, .. } = &mode_def.body
                {
                    collect_declaration_procs(declarations, map);
                }
            }
            _ => {}
        }
    }
}

fn collect_module_span<'a>(module: &'a Module, map: &mut HashMap<Span, &'a Module>) {
    map.insert(module.span, module);
    walk_action_modules(&module.actions, &mut |child| {
        collect_module_span(child, map);
    });
}

fn walk_action_modules<'a>(actions: &'a [Action], visit: &mut impl FnMut(&'a Module)) {
    for action in actions {
        match action {
            Action::Module(module) => visit(module),
            Action::If {
                branches,
                else_actions,
                ..
            } => {
                for branch in branches {
                    walk_action_modules(&branch.body, visit);
                }
                if let Some(actions) = else_actions {
                    walk_action_modules(actions, visit);
                }
            }
            Action::Do { body, .. } => walk_action_modules(body, visit),
            Action::Case {
                alternatives,
                else_actions,
                ..
            } => {
                for alternative in alternatives {
                    walk_action_modules(&alternative.body, visit);
                }
                if let Some(actions) = else_actions {
                    walk_action_modules(actions, visit);
                }
            }
            Action::Labelled { action, .. } => {
                walk_action_modules(std::slice::from_ref(action), visit)
            }
            Action::Begin { actions, .. } => walk_action_modules(actions, visit),
            Action::Handled { action, .. } => {
                walk_action_modules(std::slice::from_ref(action), visit)
            }
            _ => {}
        }
    }
}

fn declare_into_scope<'a>(
    scope: &mut Scope<'a>,
    declarations: &'a [Declaration],
    module: usize,
    mode_names: &HashMap<String, Type>,
    modes: &crate::modes::ModeTable,
    scope_key: Option<Span>,
) -> Result<(), Error> {
    for declaration in declarations {
        match declaration {
            Declaration::Synonym(_) => {}
            Declaration::Var(vars) => {
                for var in vars {
                    let ty = resolve_mode_with(&var.mode, mode_names)?;
                    if scope.vars.contains_key(&var.name)
                        || scope.procs.contains_key(&var.name)
                        || scope.processes.contains_key(&var.name)
                    {
                        return Err(Error::coded(
                            "E0508",
                            var.span,
                            format!("duplicate declaration of `{}`", var.name),
                        ));
                    }
                    scope.vars.insert(
                        var.name.clone(),
                        Rc::new(RefCell::new(Var::new(ty, default_value(modes, ty)))),
                    );
                }
            }
            Declaration::Proc(proc_def) => {
                if scope.vars.contains_key(&proc_def.name)
                    || scope.procs.contains_key(&proc_def.name)
                {
                    return Err(Error::coded(
                        "E0508",
                        proc_def.span,
                        format!("duplicate declaration of `{}`", proc_def.name),
                    ));
                }
                scope.procs.insert(
                    proc_def.name.clone(),
                    ProcRef {
                        def: proc_def,
                        module,
                        scope_key,
                    },
                );
            }
            Declaration::Signal(defs) => {
                for def in defs {
                    let modes = def
                        .modes
                        .iter()
                        .map(|mode| resolve_mode_with(mode, mode_names))
                        .collect::<Result<Vec<_>, _>>()?;
                    scope.signals.insert(def.name.clone(), modes);
                    scope
                        .signal_targets
                        .insert(def.name.clone(), def.to_process.clone());
                }
            }
            Declaration::Process(process_def) => {
                if scope.vars.contains_key(&process_def.name)
                    || scope.procs.contains_key(&process_def.name)
                    || scope.processes.contains_key(&process_def.name)
                {
                    return Err(Error::coded(
                        "E0508",
                        process_def.span,
                        format!("duplicate declaration of `{}`", process_def.name),
                    ));
                }
                scope.processes.insert(
                    process_def.name.clone(),
                    ProcessRef {
                        def: process_def,
                        module,
                        scope_key,
                    },
                );
            }
            Declaration::ProcSignature(_)
            | Declaration::Visibility(_)
            | Declaration::Mode(_)
            | Declaration::SpecModule(_)
            | Declaration::GenericProc(_)
            | Declaration::GenericProcInstance(_)
            | Declaration::GenericProcess(_)
            | Declaration::GenericProcessInstance(_) => {}
        }
    }
    Ok(())
}

fn array_offset(array: Type, indices: &[i128], span: Span) -> Result<i128, Error> {
    match array {
        Type::Array(array) => {
            if indices.len() != 1 {
                return Err(Error::coded(
                    "E0507",
                    span,
                    "array element requires one index",
                ));
            }
            let index = indices[0];
            if index < array.low || index > array.high {
                return Err(Error::coded(
                    "E0500",
                    span,
                    format!("array index `{index}` is out of bounds"),
                ));
            }
            Ok(index - array.low)
        }
        Type::MultiArray(array) => {
            if indices.len() != array.rank() {
                return Err(Error::coded(
                    "E0507",
                    span,
                    format!("array element requires {} indices", array.rank()),
                ));
            }
            let mut offset = 0;
            for (index, dim) in indices.iter().zip(array.dimensions()) {
                if *index < dim.low || *index > dim.high {
                    return Err(Error::coded(
                        "E0500",
                        span,
                        format!("array index `{index}` is out of bounds"),
                    ));
                }
                offset = offset * dim.length() + (*index - dim.low);
            }
            Ok(offset)
        }
        _ => Err(Error::coded("E0507", span, "expected an array value")),
    }
}

fn array_len(value: &Value, span: Span) -> Result<usize, Error> {
    match value {
        Value::Array { values, .. } => Ok(values.len()),
        _ => Err(Error::coded("E0507", span, "expected an array value")),
    }
}

fn dynamic_slice_range(
    len: usize,
    low: i128,
    first: i128,
    last: i128,
    up: bool,
    span: Span,
) -> Result<(i128, i128), Error> {
    let upper = if up {
        if last < 1 {
            return Err(Error::coded(
                "E0500",
                span,
                "array slice size must be positive",
            ));
        }
        first
            .checked_add(last - 1)
            .ok_or_else(|| Error::coded("E0500", span, "array slice bounds overflow"))?
    } else {
        last
    };
    let high = low
        .checked_add(len as i128 - 1)
        .ok_or_else(|| Error::coded("E0500", span, "array slice bounds overflow"))?;
    if first > upper || first < low || upper > high {
        return Err(Error::coded(
            "E0500",
            span,
            "array slice range is out of bounds",
        ));
    }
    Ok((first - low, upper - first + 1))
}

fn extract_multidim_slice(
    value: Value,
    source: crate::types::MultiArrayType,
    result: crate::types::MultiArrayType,
    span: Span,
) -> Result<Value, Error> {
    let Value::Array { values, .. } = value else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    let total = result.total_len();
    let mut extracted = Vec::with_capacity(total.max(0) as usize);
    for flat in 0..total {
        let mut remainder = flat;
        let mut indices = Vec::with_capacity(result.rank());
        for dim in result.dimensions().iter().rev() {
            let length = dim.length();
            if length <= 0 {
                break;
            }
            indices.push(dim.low + remainder % length);
            remainder /= length;
        }
        indices.reverse();
        let offset = array_offset(Type::MultiArray(source), &indices, span)?;
        extracted.push(
            values
                .get(offset as usize)
                .cloned()
                .unwrap_or(Value::Undefined),
        );
    }
    Ok(Value::Array {
        low: result.dimensions()[0].low,
        values: extracted,
    })
}

fn assign_multidim_slice(
    target: &mut Value,
    source: crate::types::MultiArrayType,
    result: crate::types::MultiArrayType,
    value: Value,
    span: Span,
) -> Result<(), Error> {
    let Value::Array {
        values: replacement,
        ..
    } = value
    else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    if replacement.len() != result.total_len().max(0) as usize {
        return Err(Error::coded(
            "E0500",
            span,
            "multidimensional slice assignment shape mismatch",
        ));
    }
    for (flat, replacement) in replacement.into_iter().enumerate() {
        let mut remainder = flat as i128;
        let mut indices = Vec::with_capacity(result.rank());
        for dim in result.dimensions().iter().rev() {
            let length = dim.length();
            if length <= 0 {
                break;
            }
            indices.push(dim.low + remainder % length);
            remainder /= length;
        }
        indices.reverse();
        let offset = array_offset(Type::MultiArray(source), &indices, span)?;
        assign_array_at(target, offset, replacement, span)?;
    }
    Ok(())
}

fn read_array_slice(
    value: Value,
    offset: i128,
    count: i128,
    low: i128,
    span: Span,
) -> Result<Value, Error> {
    let Value::Array { values, .. } = value else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    if offset < 0 || count < 0 || offset + count > values.len() as i128 {
        return Err(Error::coded("E0500", span, "array slice is out of bounds"));
    }
    let start = offset as usize;
    let end = (offset + count) as usize;
    Ok(Value::Array {
        low,
        values: values[start..end].to_vec(),
    })
}

fn read_array_at(value: Value, offset: i128, span: Span) -> Result<Value, Error> {
    let Value::Array { values, .. } = value else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    if offset < 0 || offset as usize >= values.len() {
        return Err(Error::coded("E0500", span, "array index is out of bounds"));
    }
    match &values[offset as usize] {
        Value::Undefined => Err(Error::coded(
            "E0500",
            span,
            "use of undefined array element",
        )),
        value => Ok(value.clone()),
    }
}

fn assign_array_at(
    value: &mut Value,
    offset: i128,
    new_value: Value,
    span: Span,
) -> Result<(), Error> {
    let Value::Array { values, .. } = value else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    if offset < 0 || offset as usize >= values.len() {
        return Err(Error::coded("E0500", span, "array index is out of bounds"));
    }
    values[offset as usize] = new_value;
    Ok(())
}

fn array_at_mut(value: &mut Value, offset: i128, span: Span) -> Result<&mut Value, Error> {
    let Value::Array { values, .. } = value else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    if offset < 0 || offset as usize >= values.len() {
        return Err(Error::coded("E0500", span, "array index is out of bounds"));
    }
    Ok(&mut values[offset as usize])
}

fn assign_array_slice(
    value: &mut Value,
    offset: i128,
    count: i128,
    new_value: Value,
    span: Span,
) -> Result<(), Error> {
    let Value::Array { values, .. } = value else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    let Value::Array {
        values: new_values, ..
    } = new_value
    else {
        return Err(Error::coded("E0507", span, "expected an array value"));
    };
    if offset < 0
        || count < 0
        || offset + count > values.len() as i128
        || new_values.len() != count as usize
    {
        return Err(Error::coded("E0500", span, "array slice is out of bounds"));
    }
    let start = offset as usize;
    for (index, item) in new_values.into_iter().enumerate() {
        values[start + index] = item;
    }
    Ok(())
}

fn read_field(value: Value, field: &str, span: Span) -> Result<Value, Error> {
    let fields = match value {
        Value::Struct(fields) => fields,
        Value::Moreta { components, .. } => components,
        _ => {
            return Err(Error::coded(
                "E0507",
                span,
                "expected a structure or module mode value",
            ))
        }
    };
    let Some((_, value)) = fields.iter().find(|(name, _)| name == field) else {
        return Err(Error::coded(
            "E0500",
            span,
            format!("unknown field `{field}`"),
        ));
    };
    match value {
        Value::Undefined => Err(Error::coded(
            "E0504",
            span,
            format!("use of undefined value `{field}`"),
        )),
        value => Ok(value.clone()),
    }
}

fn read_path(value: Value, path: &[String], span: Span) -> Result<Value, Error> {
    let mut value = value;
    for field in path {
        value = read_field(value, field, span)?;
    }
    Ok(value)
}

fn assign_path(
    value: &mut Value,
    path: &[String],
    new_value: Value,
    span: Span,
) -> Result<(), Error> {
    let fields = match value {
        Value::Struct(fields) => fields,
        Value::Moreta { components, .. } => components,
        _ => {
            return Err(Error::coded(
                "E0507",
                span,
                "expected a structure or module mode value",
            ))
        }
    };
    let Some((_, slot)) = fields.iter_mut().find(|(name, _)| name == &path[0]) else {
        return Err(Error::coded(
            "E0500",
            span,
            format!("unknown field `{}`", path[0]),
        ));
    };
    if path.len() == 1 {
        *slot = new_value;
        Ok(())
    } else {
        assign_path(slot, &path[1..], new_value, span)
    }
}

fn resolve_mode_with(mode: &ModeRef, mode_names: &HashMap<String, Type>) -> Result<Type, Error> {
    types::resolve_mode_ref(mode, mode_names).ok_or_else(|| {
        Error::coded(
            "E0500",
            mode.span,
            format!("unknown or unsupported mode `{}`", mode.name),
        )
    })
}

fn powerset_member_rep(
    member: crate::types::PowerSetMember,
    value: Value,
    span: Span,
) -> Result<i128, Error> {
    match (member, value) {
        (crate::types::PowerSetMember::Int(_), Value::Int { value, .. }) => Ok(value),
        (
            crate::types::PowerSetMember::Char | crate::types::PowerSetMember::WChar,
            Value::Char(value),
        ) => Ok(value as i128),
        (crate::types::PowerSetMember::Bool, Value::Bool(value)) => Ok(i128::from(value)),
        _ => Err(Error::coded("E0500", span, "invalid powerset member value")),
    }
}

fn check_index_range(
    range: Option<types::ArrayDimension>,
    index: i128,
    span: Span,
) -> Result<(), Error> {
    let Some(range) = range else {
        return Ok(());
    };
    if index < range.low || index > range.high {
        return Err(Error::exception(
            "RANGEFAIL",
            span,
            format!("RANGEFAIL: record index `{index}` is out of range"),
        ));
    }
    Ok(())
}

fn write_line_at(path: &str, index: usize, record: &str) -> std::io::Result<()> {
    let contents = std::fs::read_to_string(path).unwrap_or_default();
    let mut lines: Vec<String> = contents.lines().map(str::to_owned).collect();
    while lines.len() <= index {
        lines.push(String::new());
    }
    lines[index] = record.to_owned();
    let mut text = lines.join("\n");
    text.push('\n');
    std::fs::write(path, text)
}

fn encode_hex_record(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex_record(line: &str, span: Span) -> Result<Vec<u8>, Error> {
    let bytes = line.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(Error::exception(
            "READFAIL",
            span,
            "READFAIL: malformed binary record",
        ));
    }
    let nibble = |byte: u8| -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let (pairs, _) = bytes.as_chunks::<2>();
    for pair in pairs {
        let high = nibble(pair[0]).ok_or_else(|| {
            Error::exception("READFAIL", span, "READFAIL: malformed binary record")
        })?;
        let low = nibble(pair[1]).ok_or_else(|| {
            Error::exception("READFAIL", span, "READFAIL: malformed binary record")
        })?;
        out.push((high << 4) | low);
    }
    Ok(out)
}

fn truncate_lines(path: &str, keep: usize) -> std::io::Result<()> {
    let contents = std::fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = contents.lines().collect();
    if lines.len() <= keep {
        return Ok(());
    }
    let mut text = lines[..keep].join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    std::fs::write(path, text)
}

fn apply_association_modify(
    state: &Rc<RefCell<AssociationState>>,
    value: Value,
    span: Span,
) -> Result<(), Error> {
    let modify_fail = || {
        Error::exception(
            "MODIFYFAIL",
            span,
            "MODIFYFAIL: association properties cannot be modified",
        )
    };
    let mut state = state.borrow_mut();
    match value {
        Value::Set(usage) => match usage {
            USAGE_READONLY => {
                state.readable = true;
                state.writeable = false;
            }
            USAGE_WRITEONLY => {
                state.readable = false;
                state.writeable = true;
            }
            USAGE_READWRITE => {
                state.readable = true;
                state.writeable = true;
            }
            _ => return Err(modify_fail()),
        },
        Value::String(command) => {
            let trimmed = command.trim();
            let upper = trimmed.to_ascii_uppercase();
            let (name, value) = if let Some((name, setting)) = upper.split_once('=') {
                let setting = match setting.trim() {
                    "TRUE" => true,
                    "FALSE" => false,
                    _ => return Err(modify_fail()),
                };
                (name.trim(), setting)
            } else if let Some(name) = upper.strip_prefix("NOT ") {
                (name.trim(), false)
            } else {
                (upper.as_str(), true)
            };
            match name {
                "READABLE" | "READONLY" => state.readable = value,
                "WRITEABLE" | "WRITEONLY" => state.writeable = value,
                "READWRITE" => {
                    state.readable = value;
                    state.writeable = value;
                }
                "INDEXABLE" => state.indexable = value,
                "SEQUENCIBLE" => state.sequencible = value,
                "VARIABLE" => state.variable = value,
                _ => return Err(modify_fail()),
            }
        }
        _ => return Err(modify_fail()),
    }
    Ok(())
}

fn textfail(span: Span, message: &str) -> Error {
    Error::exception("TEXTFAIL", span, format!("TEXTFAIL: {message}"))
}

fn write_text_at(
    chars: &mut Vec<char>,
    cursor: &mut i128,
    text: &str,
    span: Span,
) -> Result<(), Error> {
    if *cursor < 0 {
        return Err(textfail(span, "negative text index"));
    }
    let mut position = *cursor as usize;
    while chars.len() < position {
        chars.push(' ');
    }
    for ch in text.chars() {
        if position < chars.len() {
            chars[position] = ch;
        } else {
            chars.push(ch);
        }
        position += 1;
    }
    *cursor = position as i128;
    Ok(())
}

fn pad_to(chars: &mut Vec<char>, cursor: usize) {
    while chars.len() < cursor {
        chars.push(' ');
    }
}

fn apply_io_write(
    chars: &mut Vec<char>,
    cursor: &mut i128,
    control: crate::builtins::IoControl,
    span: Span,
) -> Result<(), Error> {
    match control {
        crate::builtins::IoControl::NextRecord | crate::builtins::IoControl::Prompt => {
            write_text_at(chars, cursor, "\n", span)
        }
        crate::builtins::IoControl::NextPage => write_text_at(chars, cursor, "\x0c", span),
        crate::builtins::IoControl::CurrentLine
        | crate::builtins::IoControl::Emit
        | crate::builtins::IoControl::EndPage => Ok(()),
    }
}

fn apply_io_read(
    chars: &[char],
    cursor: &mut i128,
    control: crate::builtins::IoControl,
    span: Span,
) -> Result<(), Error> {
    let expected = match control {
        crate::builtins::IoControl::NextRecord | crate::builtins::IoControl::Prompt => Some('\n'),
        crate::builtins::IoControl::NextPage => Some('\x0c'),
        crate::builtins::IoControl::CurrentLine
        | crate::builtins::IoControl::Emit
        | crate::builtins::IoControl::EndPage => None,
    };
    if let Some(expected) = expected {
        let position = *cursor as usize;
        if chars.get(position) != Some(&expected) {
            return Err(textfail(span, "expected a record separator"));
        }
        *cursor += 1;
    }
    Ok(())
}

fn apply_editing_write(
    chars: &mut Vec<char>,
    cursor: &mut i128,
    editing: &crate::builtins::Editing,
    width: usize,
    span: Span,
) -> Result<(), Error> {
    match editing.code {
        crate::builtins::EditingCode::Space => {
            write_text_at(chars, cursor, &" ".repeat(width), span)
        }
        crate::builtins::EditingCode::SkipRight => {
            *cursor += width as i128;
            pad_to(chars, *cursor as usize);
            Ok(())
        }
        crate::builtins::EditingCode::SkipLeft => {
            *cursor -= width as i128;
            if *cursor < 0 {
                return Err(textfail(span, "text index moved before the text"));
            }
            Ok(())
        }
        crate::builtins::EditingCode::Tab => {
            *cursor = width as i128;
            pad_to(chars, *cursor as usize);
            Ok(())
        }
    }
}

fn apply_editing_read(
    chars: &[char],
    cursor: &mut i128,
    editing: &crate::builtins::Editing,
    width: usize,
    span: Span,
) -> Result<(), Error> {
    match editing.code {
        crate::builtins::EditingCode::Space => {
            let start = *cursor as usize;
            let end = start.saturating_add(width);
            if end > chars.len() || !chars[start..end].iter().all(|ch| matches!(ch, ' ' | '\t')) {
                return Err(textfail(span, "expected space characters"));
            }
            *cursor = end as i128;
            Ok(())
        }
        crate::builtins::EditingCode::SkipRight => {
            *cursor += width as i128;
            if *cursor as usize > chars.len() {
                return Err(textfail(span, "text index moved past the text"));
            }
            Ok(())
        }
        crate::builtins::EditingCode::SkipLeft => {
            *cursor -= width as i128;
            if *cursor < 0 {
                return Err(textfail(span, "text index moved before the text"));
            }
            Ok(())
        }
        crate::builtins::EditingCode::Tab => {
            *cursor = width as i128;
            if *cursor as usize > chars.len() {
                return Err(textfail(span, "text index moved past the text"));
            }
            Ok(())
        }
    }
}

fn format_value(
    value: &Value,
    conversion: &crate::builtins::Conversion,
    width: usize,
    span: Span,
) -> Result<String, Error> {
    let representation = match (conversion.code, value) {
        (crate::builtins::ConversionCode::Default, Value::Int { value, .. }) => value.to_string(),
        (crate::builtins::ConversionCode::Binary, Value::Int { value, .. }) => {
            format_integer_base(*value, 2)
        }
        (crate::builtins::ConversionCode::Octal, Value::Int { value, .. }) => {
            format_integer_base(*value, 8)
        }
        (crate::builtins::ConversionCode::Hex, Value::Int { value, .. }) => {
            format_integer_base(*value, 16)
        }
        (crate::builtins::ConversionCode::Default, Value::Bool(value)) => {
            if *value { "TRUE" } else { "FALSE" }.to_owned()
        }
        (crate::builtins::ConversionCode::Default, Value::Char(value)) => value.to_string(),
        (crate::builtins::ConversionCode::Default, Value::String(value)) => value.clone(),
        (crate::builtins::ConversionCode::Default, Value::Float(value)) => {
            match conversion.fractional_width {
                Some(width) => format!("{value:.width$}"),
                None => value.to_string(),
            }
        }
        (crate::builtins::ConversionCode::Scientific, Value::Float(value)) => format_scientific(
            *value,
            conversion.fractional_width,
            conversion.exponent_width,
        ),
        _ => {
            return Err(Error::coded(
                "E0507",
                span,
                "format conversion is not compatible with the value",
            ));
        }
    };
    Ok(fit_width(representation, width, conversion))
}

fn format_scientific(
    value: f64,
    fractional_width: Option<usize>,
    exponent_width: Option<usize>,
) -> String {
    let formatted = match fractional_width {
        Some(width) => format!("{value:.width$e}"),
        None => format!("{value:e}"),
    };
    let Some((mantissa, exponent)) = formatted.split_once('e') else {
        return formatted;
    };
    let (sign, digits) = if let Some(digits) = exponent.strip_prefix('-') {
        ("-", digits)
    } else if let Some(digits) = exponent.strip_prefix('+') {
        ("+", digits)
    } else {
        ("", exponent)
    };
    let width = exponent_width.unwrap_or(3);
    format!("{mantissa}e{sign}{digits:0>width$}")
}

fn format_integer_base(value: i128, base: u32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let magnitude = value.unsigned_abs();
    let digits = match base {
        2 => format!("{magnitude:b}"),
        8 => format!("{magnitude:o}"),
        _ => format!("{magnitude:x}"),
    };
    format!("{sign}{digits}")
}

fn fit_width(
    mut representation: String,
    width: usize,
    conversion: &crate::builtins::Conversion,
) -> String {
    if width == 0 {
        return representation;
    }
    let length = representation.chars().count();
    if length > width {
        if conversion.overflow {
            return "*".repeat(width);
        }
        let truncated: String = if conversion.left {
            representation.chars().take(width).collect()
        } else {
            representation.chars().skip(length - width).collect()
        };
        return truncated;
    }
    let padding = width - length;
    if conversion.left {
        representation.extend(std::iter::repeat_n(conversion.pad, padding));
        representation
    } else {
        let mut result: String = std::iter::repeat_n(conversion.pad, padding).collect();
        result.push_str(&representation);
        result
    }
}

fn read_text_exact(chars: &[char], cursor: &mut i128, text: &str, span: Span) -> Result<(), Error> {
    let start = *cursor as usize;
    let expected: Vec<char> = text.chars().collect();
    if start.saturating_add(expected.len()) > chars.len()
        || chars[start..start + expected.len()] != expected[..]
    {
        return Err(textfail(span, "text does not match the format"));
    }
    *cursor += expected.len() as i128;
    Ok(())
}

fn read_conversion(
    chars: &[char],
    cursor: &mut i128,
    conversion: &crate::builtins::Conversion,
    width: usize,
    target: Type,
    span: Span,
) -> Result<Value, Error> {
    let start = *cursor as usize;
    if start > chars.len() {
        return Err(textfail(span, "text index is past the text"));
    }
    if width > 0 {
        let end = start.saturating_add(width);
        if end > chars.len() {
            return Err(textfail(span, "text slice is out of bounds"));
        }
        let field: String = chars[start..end].iter().collect();
        *cursor = end as i128;
        let value = if is_string_type_for_io(target) {
            Value::String(field)
        } else {
            let trimmed = if conversion.left {
                field.trim_end_matches(conversion.pad)
            } else {
                field.trim_start_matches(conversion.pad)
            };
            parse_external(trimmed, conversion, target, span)?
        };
        return Ok(value);
    }

    let value = match target {
        Type::Bool => {
            let available: String = chars[start..].iter().collect();
            let text = available.trim_start_matches([' ', '\t']);
            let skipped = available.len() - text.len();
            *cursor = (start + skipped) as i128;
            let upper = text.to_ascii_uppercase();
            if upper.starts_with("TRUE") {
                *cursor += 4;
                Value::Bool(true)
            } else if upper.starts_with("FALSE") {
                *cursor += 5;
                Value::Bool(false)
            } else {
                return Err(textfail(span, "expected TRUE or FALSE"));
            }
        }
        Type::Char | Type::WChar => {
            let Some(ch) = chars.get(start) else {
                return Err(textfail(span, "expected a character"));
            };
            if target == Type::Char && (*ch as u32) > 0xFF {
                return Err(textfail(span, "character is outside the CHAR range"));
            }
            *cursor = (start + 1) as i128;
            Value::Char(*ch)
        }
        Type::String | Type::BoundedString { .. } | Type::WString | Type::WBoundedString { .. } => {
            let text: String = chars[start..].iter().collect();
            *cursor = chars.len() as i128;
            Value::String(text)
        }
        Type::Float => {
            let mut end = start;
            while end < chars.len() && matches!(chars[end], ' ' | '\t') {
                end += 1;
            }
            let mut token = String::new();
            if end < chars.len() && matches!(chars[end], '+' | '-') {
                token.push(chars[end]);
                end += 1;
            }
            while end < chars.len()
                && (chars[end].is_ascii_digit()
                    || matches!(chars[end], '.' | 'e' | 'E' | '+' | '-'))
            {
                token.push(chars[end]);
                end += 1;
            }
            *cursor = end as i128;
            parse_external(&token, conversion, target, span)?
        }
        Type::Int(_) | Type::IntLiteral => {
            let mut end = start;
            while end < chars.len() && matches!(chars[end], ' ' | '\t') {
                end += 1;
            }
            let mut token = String::new();
            if end < chars.len() && matches!(chars[end], '+' | '-') {
                token.push(chars[end]);
                end += 1;
            }
            while end < chars.len() && is_digit_for(chars[end], &conversion.code) {
                token.push(chars[end]);
                end += 1;
            }
            *cursor = end as i128;
            parse_external(&token, conversion, target, span)?
        }
        _ => {
            return Err(Error::coded(
                "E0507",
                span,
                "format conversion is not compatible with the target mode",
            ));
        }
    };
    Ok(value)
}

fn is_string_type_for_io(ty: Type) -> bool {
    matches!(
        ty,
        Type::String | Type::BoundedString { .. } | Type::WString | Type::WBoundedString { .. }
    )
}

fn is_digit_for(ch: char, code: &crate::builtins::ConversionCode) -> bool {
    match code {
        crate::builtins::ConversionCode::Binary => matches!(ch, '0' | '1'),
        crate::builtins::ConversionCode::Octal => ('0'..='7').contains(&ch),
        crate::builtins::ConversionCode::Hex => ch.is_ascii_hexdigit(),
        crate::builtins::ConversionCode::Default | crate::builtins::ConversionCode::Scientific => {
            ch.is_ascii_digit()
        }
    }
}

fn parse_external(
    text: &str,
    conversion: &crate::builtins::Conversion,
    target: Type,
    span: Span,
) -> Result<Value, Error> {
    match target {
        Type::Int(kind) => {
            let (negative, digits) = if let Some(rest) = text.strip_prefix('-') {
                (true, rest)
            } else if let Some(rest) = text.strip_prefix('+') {
                (false, rest)
            } else {
                (false, text)
            };
            let base = match conversion.code {
                crate::builtins::ConversionCode::Binary => 2,
                crate::builtins::ConversionCode::Octal => 8,
                crate::builtins::ConversionCode::Hex => 16,
                crate::builtins::ConversionCode::Default
                | crate::builtins::ConversionCode::Scientific => 10,
            };
            let magnitude = i128::from_str_radix(digits, base)
                .map_err(|_| textfail(span, "invalid integer in text"))?;
            let value = if negative { -magnitude } else { magnitude };
            Ok(Value::Int {
                value,
                kind: Some(kind),
            })
        }
        Type::Float => text
            .parse::<f64>()
            .map(Value::Float)
            .map_err(|_| textfail(span, "invalid floating-point value in text")),
        Type::Bool => match text.to_ascii_uppercase().as_str() {
            "TRUE" => Ok(Value::Bool(true)),
            "FALSE" => Ok(Value::Bool(false)),
            _ => Err(textfail(span, "expected TRUE or FALSE")),
        },
        Type::Char | Type::WChar => {
            let mut chars = text.chars();
            let Some(ch) = chars.next() else {
                return Err(textfail(span, "expected a character"));
            };
            if chars.next().is_some() {
                return Err(textfail(span, "expected one character"));
            }
            if target == Type::Char && (ch as u32) > 0xFF {
                return Err(textfail(span, "character is outside the CHAR range"));
            }
            Ok(Value::Char(ch))
        }
        Type::String | Type::BoundedString { .. } | Type::WString | Type::WBoundedString { .. } => {
            Ok(Value::String(text.to_owned()))
        }
        _ => Err(Error::coded(
            "E0507",
            span,
            "unsupported text conversion target",
        )),
    }
}

fn bits_binary(op: &str, left: &str, right: &str, span: Span) -> Result<String, Error> {
    if left.len() != right.len() {
        return Err(Error::coded(
            "E0507",
            span,
            "bit strings must have the same length",
        ));
    }
    Ok(left
        .chars()
        .zip(right.chars())
        .map(|(left, right)| {
            let value = match op {
                "and" => left == '1' && right == '1',
                "or" => left == '1' || right == '1',
                "xor" => left != right,
                _ => false,
            };
            if value {
                '1'
            } else {
                '0'
            }
        })
        .collect())
}

fn unix_time_ms() -> i128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i128)
        .unwrap_or(0)
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i128 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = month as i32;
    let day = day as i32;
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    (era * 146_097 + day_of_era - 719_468) as i128
}

static NEXT_OBJECT_ID: AtomicUsize = AtomicUsize::new(1);

fn next_object_id() -> usize {
    NEXT_OBJECT_ID.fetch_add(1, AtomicOrdering::Relaxed)
}

fn default_value(modes: &crate::modes::ModeTable, ty: Type) -> Value {
    match ty {
        Type::Struct(id) => Value::Struct(
            modes
                .get(id)
                .fields
                .iter()
                .map(|field| (field.name.clone(), default_value(modes, field.ty)))
                .collect(),
        ),
        Type::Moreta(id) => Value::Moreta {
            id: next_object_id(),
            components: modes
                .get_moreta(id)
                .components
                .iter()
                .filter_map(|component| match component {
                    crate::modes::MoretaComponent::Var { name, ty, .. } => {
                        Some((name.clone(), default_value(modes, *ty)))
                    }
                    crate::modes::MoretaComponent::Proc { .. }
                    | crate::modes::MoretaComponent::Mode { .. } => None,
                })
                .collect(),
        },
        Type::Array(array) => {
            let element = array.element.ty();
            let value = if matches!(element, Type::Struct(_) | Type::Moreta(_)) {
                default_value(modes, element)
            } else {
                Value::Undefined
            };
            Value::Array {
                low: array.low,
                values: vec![value; (array.high - array.low + 1).max(0) as usize],
            }
        }
        Type::Association => Value::Association(None),
        Type::Access(_) => Value::Access(None),
        Type::PowerSet(_) => Value::PowerSet(std::collections::BTreeSet::new()),
        Type::Text { .. } => Value::String(String::new()),
        Type::Set(_) => Value::Undefined,
        Type::MultiArray(array) => {
            let element = array.element.ty();
            let value = if matches!(element, Type::Struct(_) | Type::Moreta(_)) {
                default_value(modes, element)
            } else {
                Value::Undefined
            };
            Value::Array {
                low: array.dimensions()[0].low,
                values: vec![value; array.total_len().max(0) as usize],
            }
        }
        _ => Value::Undefined,
    }
}

fn binary_for_assign(op: AssignOp) -> BinaryOp {
    match op {
        AssignOp::Assign => BinaryOp::Eq,
        AssignOp::Add => BinaryOp::Add,
        AssignOp::Sub => BinaryOp::Sub,
        AssignOp::Mul => BinaryOp::Mul,
        AssignOp::Div => BinaryOp::Div,
        AssignOp::Concat => BinaryOp::Concat,
        AssignOp::Or => BinaryOp::Or,
        AssignOp::Xor => BinaryOp::Xor,
        AssignOp::And => BinaryOp::And,
        AssignOp::Mod => BinaryOp::Mod,
        AssignOp::Rem => BinaryOp::Rem,
        AssignOp::Pow => BinaryOp::Pow,
    }
}

fn explicit_label_matches(label: CaseLabel, value: &Value) -> bool {
    match (label, value) {
        (CaseLabel::Value(label_value), Value::Int { value, .. }) => label_value == *value,
        (CaseLabel::Bool(label_value), Value::Bool(value)) => label_value == *value,
        (CaseLabel::Char(label_value), Value::Char(value)) => label_value == *value,
        (CaseLabel::Range { low, high }, Value::Int { value, .. }) => {
            low <= *value && *value <= high
        }
        (CaseLabel::CharRange { low, high }, Value::Char(value)) => low <= *value && *value <= high,
        _ => false,
    }
}

fn type_kind(ty: Type) -> Option<IntKind> {
    match ty {
        Type::Int(kind) => Some(kind),
        Type::IntLiteral => None,
        _ => None,
    }
}

fn combine_kinds(
    left: Option<IntKind>,
    right: Option<IntKind>,
    span: Span,
) -> Result<Option<IntKind>, Error> {
    match (left, right) {
        (Some(left), Some(right)) if left == right => Ok(Some(left)),
        (Some(left), Some(right)) => Err(Error::coded(
            "E0500",
            span,
            format!(
                "integer mode mismatch: {} and {}",
                left.name(),
                right.name()
            ),
        )),
        (Some(kind), None) | (None, Some(kind)) => Ok(Some(kind)),
        (None, None) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer;
    use crate::manifest::WidthProfile;
    use crate::parser;

    fn run_source(source: &str) -> Result<(), Error> {
        let tokens = lexer::tokenize(source).unwrap();
        let program = parser::parse(&tokens).unwrap();
        run(&program, WidthProfile::default())
    }

    #[test]
    fn runs_procedures_example() {
        run_source(include_str!("../examples/procedures/src/main.ch")).unwrap();
    }

    #[test]
    fn assert_failure_is_reported() {
        let error = run_source(
            r#"
M: MODULE
  ASSERT 1 = 2;
END M;
"#,
        )
        .unwrap_err();
        assert_eq!(error.code, "E0501");
        assert_eq!(error.message, "ASSERTFAIL");
    }

    #[test]
    fn integer_overflow_is_reported() {
        let error = run_source(
            r#"
M: MODULE
  DCL x SHORT_INT INIT := 32767;
  ASSERT x + 1 = 32768;
END M;
"#,
        )
        .unwrap_err();
        assert!(error.message.contains("OVERFLOW"));
    }

    #[test]
    fn procedure_result_is_returned() {
        run_source(
            r#"
M: MODULE
  Add: PROC (a INT, b INT) RETURNS (INT);
    RETURN (a + b);
  END Add;
  ASSERT Add(2, 3) = 5;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn seizes_across_modules() {
        run_source(
            r#"
A: MODULE
  GRANT x, F;
  DCL x INT INIT := 41;
  DCL secret INT INIT := 1;
  F: PROC () RETURNS (INT);
    RETURN (x + secret);
  END F;
END A;

B: MODULE
  SEIZE x, F;
  ASSERT x = 41;
  ASSERT F() = 42;
  x := x + 1;
END B;

C: MODULE
  SEIZE x;
  ASSERT x = 42;
END C;
"#,
        )
        .unwrap();
    }

    #[test]
    fn seizes_prefixed_exports() {
        run_source(
            r#"
A: MODULE
  GRANT ALL PREFIXED P;
  DCL a INT INIT := 1;
END A;

B: MODULE
  SEIZE P!a;
  ASSERT a = 1;
END B;
"#,
        )
        .unwrap();
    }

    #[test]
    fn runs_nested_modules_and_shares_seized_locations() {
        run_source(
            r#"
M: MODULE
  DCL x INT INIT := 1;
  Helper: MODULE
    SEIZE x;
    x := x + 1;
  END Helper;
  ASSERT x = 2;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_procedures_and_modes_can_be_granted_outward() {
        run_source(
            r#"
M: MODULE
  GRANT P, S;
  A: MODULE
    GRANT P, S;
    NEWMODE S = STRUCT(x INT);
    P: PROC () RETURNS (INT);
      RETURN 1;
    END P;
  END A;
END M;

N: MODULE
  SEIZE P, S;
  DCL s S;
  s.x := 1;
  ASSERT s.x = 1;
  ASSERT P() = 1;
END N;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_modules_can_define_procedures() {
        run_source(
            r#"
M: MODULE
  DCL x INT INIT := 1;
  A: MODULE
    SEIZE x;
    Add: PROC () RETURNS (INT);
      RETURN x + 1;
    END Add;
    ASSERT Add() = 2;
  END A;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn program_normalization_is_idempotent() {
        let tokens = lexer::tokenize(
            r#"
Outer: SPEC MODULE
  Inner: SPEC MODULE
    DCL x INT;
    GRANT x;
  END Inner;
END Outer;

Outer: MODULE
  Inner: MODULE
    DCL x INT INIT := 1;
  END Inner;
  ASSERT x = 1;
END Outer;
"#,
        )
        .unwrap();
        let program = parser::parse(&tokens).unwrap();
        let once = crate::program::normalize(&program).unwrap();
        let twice = crate::program::normalize(&once).unwrap();
        assert_eq!(once.modules.len(), twice.modules.len());
    }

    #[test]
    fn direct_entry_points_apply_virtual_grants() {
        run_source(
            r#"
Outer: SPEC MODULE
  Inner: SPEC MODULE
    DCL x INT;
    GRANT x;
  END Inner;
END Outer;

Outer: MODULE
  Inner: MODULE
    DCL x INT INIT := 1;
  END Inner;
  ASSERT x = 1;
END Outer;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_modules_can_define_modes() {
        run_source(
            r#"
M: MODULE
  A: MODULE
    NEWMODE S = STRUCT(x INT);
    DCL s S;
    s.x := 1;
    ASSERT s.x = 1;
  END A;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_modules_can_seize_parent_modes() {
        run_source(
            r#"
M: MODULE
  NEWMODE S = STRUCT(x INT);
  GRANT S;
  A: MODULE
    SEIZE S;
    DCL s S;
    s.x := 2;
    ASSERT s.x = 2;
  END A;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn runs_nested_modules_with_contexts() {
        run_source(
            r#"
M: MODULE
  DCL x INT INIT := 3;
  CONTEXT
    DCL x INT;
  FOR
  Helper: MODULE
    SEIZE x;
    ASSERT x = 3;
  END Helper;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn parent_regrants_a_child_grant_at_runtime() {
        run_source(
            r#"
M: MODULE
  GRANT x;
  A: MODULE
    GRANT x;
    DCL x INT INIT := 1;
  END A;
END M;

N: MODULE
  SEIZE x;
  ASSERT x = 1;
END N;
"#,
        )
        .unwrap();
    }

    #[test]
    fn parent_regrants_a_grandchild_grant_at_runtime() {
        run_source(
            r#"
M: MODULE
  GRANT x;
  A: MODULE
    GRANT x;
    B: MODULE
      GRANT x;
      DCL x INT INIT := 2;
    END B;
  END A;
END M;

N: MODULE
  SEIZE x;
  ASSERT x = 2;
END N;
"#,
        )
        .unwrap();
    }

    #[test]
    fn parent_reach_can_use_a_child_grant() {
        run_source(
            r#"
M: MODULE
  A: MODULE
    GRANT x;
    DCL x INT INIT := 1;
  END A;
  ASSERT x = 1;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_parent_can_use_a_grandchild_grant() {
        run_source(
            r#"
M: MODULE
  A: MODULE
    B: MODULE
      GRANT x;
      DCL x INT INIT := 2;
    END B;
    ASSERT x = 2;
  END A;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn modules_inside_a_begin_share_the_block_reach() {
        run_source(
            r#"
M: MODULE
  BEGIN
    A: MODULE
      GRANT x;
      DCL x INT INIT := 1;
    END A;
    B: MODULE
      SEIZE x;
      ASSERT x = 1;
    END B;
  END;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn modules_inside_a_do_loop_share_the_body_reach() {
        run_source(
            r#"
M: MODULE
  DO FOR i := 1 TO 1;
    A: MODULE
      GRANT x;
      DCL x INT INIT := 1;
    END A;
    B: MODULE
      SEIZE x;
      ASSERT x = 1;
    END B;
  OD;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn modules_inside_a_case_alternative_share_its_reach() {
        run_source(
            r#"
M: MODULE
  DCL k INT INIT := 1;
  CASE k OF
    (1):
      A: MODULE
        GRANT x;
        DCL x INT INIT := 1;
      END A;
      B: MODULE
        SEIZE x;
        ASSERT x = 1;
      END B;
    (ELSE): ;
  ESAC;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn modules_inside_an_if_branch_share_the_branch_reach() {
        run_source(
            r#"
M: MODULE
  DCL flag BOOL INIT := TRUE;
  IF flag THEN
    A: MODULE
      GRANT x;
      DCL x INT INIT := 1;
    END A;
    B: MODULE
      SEIZE x;
      ASSERT x = 1;
    END B;
  FI;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_grant_prefixes_are_seizable_at_runtime() {
        run_source(
            r#"
M: MODULE
  A: MODULE
    GRANT x PREFIXED P;
    DCL x INT INIT := 1;
  END A;
  B: MODULE
    SEIZE x PREFIXED P;
    ASSERT x = 1;
  END B;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_grant_to_friends_works_at_runtime() {
        run_source(
            r#"
M: MODULE
  A: MODULE
    GRANT x TO B;
    DCL x INT INIT := 1;
  END A;
  B: MODULE
    SEIZE x;
    ASSERT x = 1;
  END B;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_grants_are_shared_with_siblings() {
        run_source(
            r#"
M: MODULE
  A: MODULE
    GRANT x;
    DCL x INT INIT := 1;
  END A;

  B: MODULE
    SEIZE x;
    x := 2;
  END B;

  C: MODULE
    SEIZE x;
    ASSERT x = 2;
  END C;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_module_locals_are_scoped() {
        run_source(
            r#"
M: MODULE
  DCL x INT INIT := 5;
  Helper: MODULE
    DCL y INT INIT := 2;
    ASSERT y = 2;
  END Helper;
  ASSERT x = 5;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn context_visibility_has_no_runtime_effect() {
        run_source(
            r#"
A: MODULE
  GRANT x;
  DCL x INT INIT := 4;
END A;

CONTEXT
  DCL x INT;
FOR
CONTEXT
  SEIZE x;
FOR
B: MODULE
  SEIZE x;
  ASSERT x = 4;
END B;
"#,
        )
        .unwrap();
    }

    #[test]
    fn contexts_have_no_runtime_effect() {
        run_source(
            r#"
A: MODULE
  GRANT x;
  DCL x INT INIT := 4;
END A;

CONTEXT
  DCL x INT;
FOR
B: MODULE
  SEIZE x;
  ASSERT x = 4;
END B;
"#,
        )
        .unwrap();
    }

    #[test]
    fn compares_structure_values_recursively() {
        run_source(
            r#"
M: MODULE
  NEWMODE Inner = STRUCT(v INT);
  NEWMODE Outer = STRUCT(inner Inner, tag BOOL);
  DCL a Outer, b Outer;
  a.inner.v := 1;
  a.tag := TRUE;
  b := a;
  ASSERT a = b;
  ASSERT NOT (a /= b);
  b.inner.v := 2;
  ASSERT a /= b;
  ASSERT NOT (a = b);
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn comparing_undefined_structure_field_is_reported() {
        let error = run_source(
            r#"
M: MODULE
  NEWMODE S = STRUCT(x INT);
  DCL a S, b S;
  ASSERT a = b;
END M;
"#,
        )
        .unwrap_err();
        assert_eq!(error.code, "E0504");
        assert!(error.message.contains("undefined value"));
    }

    #[test]
    fn seizes_with_prefixed_clause() {
        run_source(
            r#"
A: MODULE
  GRANT a PREFIXED P;
  DCL a INT INIT := 1;
END A;

B: MODULE
  SEIZE a PREFIXED P;
  ASSERT a = 1;
END B;
"#,
        )
        .unwrap();
    }

    #[test]
    fn seizes_with_old_prefix_rename() {
        run_source(
            r#"
A: MODULE
  GRANT a PREFIXED P;
  DCL a INT INIT := 5;
END A;

B: MODULE
  SEIZE ( P -> ) ! a;
  ASSERT a = 5;
END B;
"#,
        )
        .unwrap();
    }

    #[test]
    fn seizes_all_with_prefixed_clause() {
        run_source(
            r#"
A: MODULE
  GRANT a, b PREFIXED P;
  DCL a INT INIT := 1;
  DCL b INT INIT := 2;
END A;

B: MODULE
  SEIZE ALL PREFIXED P;
  ASSERT a + b = 3;
END B;
"#,
        )
        .unwrap();
    }

    #[test]
    fn seizes_qualified_exports_and_all() {
        run_source(
            r#"
A: MODULE
  GRANT x;
  DCL x INT INIT := 1;
END A;

B: MODULE
  GRANT y;
  DCL y INT INIT := 2;
END B;

C: MODULE
  SEIZE A!x;
  ASSERT x = 1;
END C;

D: MODULE
  SEIZE ALL;
  ASSERT x = 1;
  ASSERT y = 2;
END D;
"#,
        )
        .unwrap();
    }

    #[test]
    fn runs_spec_and_body() {
        run_source(
            r#"
Lib: SPEC MODULE
  GRANT x, F;
  DCL x INT;
  F: PROC () RETURNS (INT) END;
END Lib;

Lib: MODULE
  DCL x INT INIT := 41;
  F: PROC () RETURNS (INT);
    RETURN (x + 1);
  END F;
END Lib;

Client: MODULE
  SEIZE x, F;
  ASSERT x = 41;
  ASSERT F() = 42;
END Client;
"#,
        )
        .unwrap();
    }

    #[test]
    fn runs_do_for_ascending_and_descending() {
        run_source(
            r#"
M: MODULE
  DCL sum INT INIT := 0;
  DCL count INT INIT := 0;
  DO FOR i := 1 TO 4;
    sum := sum + i;
  OD;
  ASSERT sum = 10;

  DO FOR i := 4 BY 1 DOWN TO 1;
    count := count + 1;
  OD;
  ASSERT count = 4;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn runs_case_actions() {
        run_source(
            r#"
M: MODULE
  DCL grade INT INIT := 2;
  DCL score INT INIT := 0;

  CASE grade OF
    (1): score := 10;
    (2, 3): score := 20;
    (4:6): score := 30;
    (ELSE): score := 99;
  ESAC;
  ASSERT score = 20;

  grade := 5;
  CASE grade OF
    (1): score := 10;
    (4:6): score := 30;
  ESAC;
  ASSERT score = 30;

  grade := 7;
  CASE grade OF
    (1): score := 10;
    ELSE
      score := 0;
  ESAC;
  ASSERT score = 0;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn labelled_exit_leaves_outer_loop() {
        run_source(
            r#"
M: MODULE
  DCL count INT INIT := 0;
Outer: DO FOR i := 1 TO 3;
    DO FOR j := 1 TO 3;
      count := count + 1;
      IF count = 4 THEN
        EXIT Outer;
      FI;
    OD;
  OD;
  ASSERT count = 4;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn bare_exit_leaves_begin_not_loop() {
        run_source(
            r#"
M: MODULE
  DCL x INT INIT := 0;
  DO FOR i := 1 TO 3;
    BEGIN
      x := x + 1;
      EXIT;
    END;
    x := x + 10;
  OD;
  ASSERT x = 33;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn writetext_and_readtext_on_chars_locations() {
        run_source(
            r#"
M: MODULE
  DCL s CHARS INIT := "hello";
  DCL t CHARS INIT := "";
  DCL u CHARS INIT := "abc";
  WRITETEXT(s, 1, "i");
  ASSERT s = "hillo";
  READTEXT(s, 1, "i");
  WRITETEXT(t, 2, "x");
  ASSERT t = "  x";
  WRITETEXT(u, "xy");
  ASSERT u = "xyc";
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn readtext_mismatch_raises_textfail() {
        run_source(
            r#"
M: MODULE
  DCL s CHARS INIT := "abc";
  READTEXT(s, 1, "z");
  ASSERT FALSE;
END
ON (TEXTFAIL):
  ASSERT TRUE;
END;
"#,
        )
        .unwrap();
    }

    #[test]
    fn module_handler_catches_cause() {
        run_source(
            r#"
M: MODULE
  DCL x INT INIT := 0;
  CAUSE boom;
  x := 1;
END
ON (boom):
  x := 2;
  ASSERT x = 2;
END;
"#,
        )
        .unwrap();
    }

    #[test]
    fn procedure_handler_can_deliver_a_result() {
        run_source(
            r#"
M: MODULE
  P: PROC () RETURNS (INT);
    CAUSE fail;
    RETURN 1;
  END
  ON (fail):
    RESULT 7;
  END P;
  ASSERT P() = 7;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn handler_catches_overflow() {
        run_source(
            r#"
M: MODULE
  DCL a SHORT_INT INIT := 32767;
  a +:= 1;
  ASSERT FALSE;
END
ON (OVERFLOW):
  ASSERT TRUE;
END;
"#,
        )
        .unwrap();
    }

    #[test]
    fn action_handler_runs_in_the_begin_reach() {
        run_source(
            r#"
M: MODULE
  BEGIN
    DCL outer INT INIT := 1;
    BEGIN
      DCL inner INT INIT := 2;
      CAUSE fail;
    END
    ON (fail):
      ASSERT outer + inner = 3;
    END;
  END;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn action_handler_only_handles_matching_exceptions() {
        let error = run_source(
            r#"
M: MODULE
  BEGIN
    CAUSE unexpected;
  END
  ON (handled):
    ASSERT TRUE;
  END;
END M;
"#,
        )
        .unwrap_err();
        assert_eq!(error.code, "E0509");
        assert!(error.message.contains("unexpected"));
    }

    #[test]
    fn unhandled_exception_is_reported() {
        let error = run_source(
            r#"
M: MODULE
  CAUSE boom;
END M;
"#,
        )
        .unwrap_err();
        assert_eq!(error.code, "E0509");
        assert!(error.message.contains("unhandled exception `boom`"));
    }

    #[test]
    fn nested_exception_propagates_to_the_enclosing_module_handler() {
        run_source(
            r#"
M: MODULE
  DCL x INT INIT := 0;
  A: MODULE
    CAUSE boom;
  END A;
  x := 1;
END
ON (boom):
  x := 3;
  ASSERT x = 3;
END;
"#,
        )
        .unwrap();
    }

    #[test]
    fn arrays_support_indexing_bounds_and_scalars() {
        run_source(
            r#"
M: MODULE
  DCL a ARRAY (1:3) INT;
  DCL s ARRAY (0:1) CHARS;
  DCL n ARRAY (-1:1) INT;
  a(1) := 10;
  a(2) := 20;
  a(3) := a(1) + a(2);
  ASSERT a(3) = 30;
  s(0) := "x";
  ASSERT s(0) = "x";
  n(-1) := 5;
  ASSERT n(-1) = 5;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn array_index_out_of_bounds_is_reported() {
        let error = run_source(
            r#"
M: MODULE
  DCL a ARRAY (1:2) INT;
  a(0) := 1;
END M;
"#,
        )
        .unwrap_err();
        assert!(error.message.contains("out of bounds"), "{}", error.message);
    }

    #[test]
    fn char_and_chars_modes_work() {
        run_source(
            r#"
M: MODULE
  DCL c CHAR INIT := 'A';
  DCL s CHARS INIT := "hi";
  s := s // "!";
  ASSERT s = "hi!";
  ASSERT c = 'A';
  c := 'B';
  ASSERT c = 'B';
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn structure_fields_can_be_assigned_and_read() {
        run_source(
            r#"
M: MODULE
  NEWMODE S = STRUCT(x INT, y BOOL);
  DCL s S;
  s.x := 2;
  s.y := TRUE;
  ASSERT s.x = 2;
  ASSERT s.y;
  s.x := s.x + 3;
  ASSERT s.x = 5;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn nested_structure_fields_and_whole_value_copy() {
        run_source(
            r#"
M: MODULE
  NEWMODE Inner = STRUCT(v INT);
  NEWMODE Outer = STRUCT(inner Inner, tag BOOL);
  DCL a Outer, b Outer;
  a.inner.v := 7;
  a.tag := TRUE;
  b := a;
  b.inner.v := 9;
  ASSERT a.inner.v = 7;
  ASSERT b.inner.v = 9;
  ASSERT b.tag;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn seized_structure_mode_is_usable_at_runtime() {
        run_source(
            r#"
A: MODULE
  NEWMODE S = STRUCT(x INT);
  GRANT S;
END A;

B: MODULE
  SEIZE S;
  DCL s S;
  s.x := 4;
  ASSERT s.x = 4;
END B;
"#,
        )
        .unwrap();
    }

    #[test]
    fn procedures_can_return_structures() {
        run_source(
            r#"
M: MODULE
  NEWMODE S = STRUCT(x INT);

  Make: PROC () RETURNS (S);
    DCL tmp S;
    tmp.x := 11;
    RETURN tmp;
  END Make;

  DCL s S INIT := Make();
  ASSERT s.x = 11;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn structure_field_compound_assignment() {
        run_source(
            r#"
M: MODULE
  NEWMODE S = STRUCT(x INT);
  DCL s S;
  s.x := 1;
  s.x +:= 2;
  ASSERT s.x = 3;
END M;
"#,
        )
        .unwrap();
    }

    #[test]
    fn undefined_structure_field_is_reported() {
        let error = run_source(
            r#"
M: MODULE
  NEWMODE S = STRUCT(x INT);
  DCL s S;
  ASSERT s.x = 1;
END M;
"#,
        )
        .unwrap_err();
        assert_eq!(error.code, "E0504");
        assert!(error.message.contains("undefined value `x`"));
    }
}
