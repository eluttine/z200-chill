use crate::ast::{
    Action, CaseLabel, Declaration, DoControl, Expr as AstExpr, Module, Passing, Program, UnaryOp,
};
use crate::lexer::Span;
use crate::sema::{ApplyResolution, CheckResult};
use crate::types::{IntKind, Type};
use std::collections::HashMap;
use std::rc::Rc;

pub type Node = Rc<Expr>;

#[derive(Debug)]
pub enum TextIoArg {
    Value(Node),
    Location(String),
}

#[derive(Debug)]
pub enum Expr {
    Integer {
        value: i128,
        base: u32,
        ty: Type,
        span: Span,
    },
    Float {
        value: f64,
        ty: Type,
        span: Span,
    },
    FloatConversion {
        arg: Node,
        ty: Type,
        span: Span,
    },
    Bool {
        value: bool,
        ty: Type,
        span: Span,
    },
    Char {
        value: char,
        ty: Type,
        span: Span,
    },
    String {
        value: String,
        ty: Type,
        span: Span,
    },
    Bits {
        value: String,
        ty: Type,
        span: Span,
    },
    Null {
        ty: Type,
        span: Span,
    },
    This {
        ty: Type,
        span: Span,
    },
    Start {
        process: String,
        args: Vec<Node>,
        passing: Vec<Passing>,
        targets: Vec<Option<AssignTarget>>,
        ty: Type,
        span: Span,
    },
    SelfValue {
        ty: Type,
        span: Span,
    },
    SelfField {
        component: String,
        path: Vec<String>,
        ty: Type,
        span: Span,
    },
    AddressOf {
        target: Box<AssignTarget>,
        ty: Type,
        span: Span,
    },
    Deref {
        base: Node,
        ty: Type,
        span: Span,
    },
    DerefIndex {
        reference: Node,
        indices: Vec<Node>,
        array: Type,
        ty: Type,
        span: Span,
    },
    Allocate {
        mode: Type,
        value: Option<Node>,
        constructor_args: Option<Vec<Node>>,
        ty: Type,
        span: Span,
    },
    Name {
        name: String,
        ty: Type,
        span: Span,
    },
    SetValue {
        value: i128,
        ty: Type,
        span: Span,
    },
    Conversion {
        kind: IntKind,
        arg: Node,
        ty: Type,
        span: Span,
    },
    Call {
        name: String,
        args: Vec<Node>,
        passing: Vec<Passing>,
        targets: Vec<Option<AssignTarget>>,
        ty: Option<Type>,
        span: Span,
    },
    BaseCall {
        mode: Type,
        name: String,
        args: Vec<Node>,
        passing: Vec<Passing>,
        targets: Vec<Option<AssignTarget>>,
        ty: Option<Type>,
        span: Span,
    },
    Unary {
        op: UnaryOp,
        operand: Node,
        ty: Type,
        span: Span,
    },
    Binary {
        op: crate::ast::BinaryOp,
        left: Node,
        right: Node,
        ty: Type,
        span: Span,
    },
    Field {
        base: Node,
        field: String,
        ty: Type,
        span: Span,
    },
    Index {
        name: String,
        indices: Vec<Node>,
        array: Type,
        ty: Type,
        span: Span,
    },
    Builtin {
        builtin: crate::builtins::Builtin,
        args: Vec<Node>,
        ty: Option<Type>,
        span: Span,
    },
    ModeValue {
        ty: Type,
        span: Span,
    },
    ModeArgument {
        origin: Type,
        bounds: Vec<Node>,
        span: Span,
    },
    TextIo {
        kind: crate::builtins::TextIo,
        target: String,
        index: Option<Node>,
        ops: Vec<crate::builtins::FormatOp>,
        io: Vec<TextIoArg>,
        span: Span,
    },
    TextIndex {
        get: bool,
        target: String,
        value: Option<Node>,
        ty: Option<Type>,
        span: Span,
    },
    TextSub {
        op: crate::builtins::TextSubOp,
        target: String,
        source: Option<String>,
        source_ref: Option<Node>,
        ty: Option<Type>,
        span: Span,
    },
    StructLiteral {
        values: Vec<(Vec<String>, Node)>,
        ty: Type,
        span: Span,
    },
    ArrayLiteral {
        values: Vec<Node>,
        array: crate::types::ArrayType,
        span: Span,
    },
    MultiArrayLiteral {
        values: Vec<Node>,
        array: crate::types::MultiArrayType,
        span: Span,
    },
    ArraySlice {
        name: String,
        offset: i128,
        count: i128,
        array: crate::types::ArrayType,
        span: Span,
    },
    ArraySliceDynamic {
        name: String,
        first: Node,
        last: Node,
        up: bool,
        low: i128,
        element: crate::types::ArrayElement,
        span: Span,
    },
    MultiArraySlice {
        name: String,
        source: crate::types::MultiArrayType,
        result: crate::types::MultiArrayType,
        span: Span,
    },
    LabelledArrayLiteral {
        entries: Vec<(Vec<i128>, Node)>,
        array: crate::types::ArrayType,
        span: Span,
    },
    PowerSetLiteral {
        entries: Vec<(Node, Option<Node>)>,
        ty: Type,
        span: Span,
    },
    MethodCall {
        object: String,
        deref: Option<Node>,
        proc_span: Span,
        args: Vec<Node>,
        passing: Vec<Passing>,
        targets: Vec<Option<AssignTarget>>,
        priority: Option<Node>,
        ty: Option<Type>,
        span: Span,
    },
    Association {
        op: crate::builtins::AssociationOp,
        first: String,
        first_ref: Option<Node>,
        second: Option<String>,
        index: Option<Node>,
        usage: Option<Node>,
        where_expr: Option<Node>,
        value: Option<Node>,
        modify_params: Vec<Node>,
        ty: Option<Type>,
        span: Span,
    },
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Self::Integer { span, .. }
            | Self::Float { span, .. }
            | Self::FloatConversion { span, .. }
            | Self::Bool { span, .. }
            | Self::Char { span, .. }
            | Self::String { span, .. }
            | Self::Bits { span, .. }
            | Self::Null { span, .. }
            | Self::This { span, .. }
            | Self::Start { span, .. }
            | Self::SelfValue { span, .. }
            | Self::SelfField { span, .. }
            | Self::AddressOf { span, .. }
            | Self::Deref { span, .. }
            | Self::DerefIndex { span, .. }
            | Self::Allocate { span, .. }
            | Self::Name { span, .. }
            | Self::SetValue { span, .. }
            | Self::Conversion { span, .. }
            | Self::Call { span, .. }
            | Self::BaseCall { span, .. }
            | Self::Unary { span, .. }
            | Self::Binary { span, .. }
            | Self::Field { span, .. }
            | Self::Index { span, .. }
            | Self::Builtin { span, .. }
            | Self::ModeValue { span, .. }
            | Self::ModeArgument { span, .. }
            | Self::TextIo { span, .. }
            | Self::TextIndex { span, .. }
            | Self::TextSub { span, .. }
            | Self::StructLiteral { span, .. }
            | Self::ArrayLiteral { span, .. }
            | Self::MultiArrayLiteral { span, .. }
            | Self::ArraySlice { span, .. }
            | Self::ArraySliceDynamic { span, .. }
            | Self::MultiArraySlice { span, .. }
            | Self::LabelledArrayLiteral { span, .. }
            | Self::PowerSetLiteral { span, .. }
            | Self::MethodCall { span, .. }
            | Self::Association { span, .. } => *span,
        }
    }

    pub fn ty(&self) -> Option<Type> {
        match self {
            Self::Integer { ty, .. }
            | Self::Float { ty, .. }
            | Self::FloatConversion { ty, .. }
            | Self::Bool { ty, .. }
            | Self::Char { ty, .. }
            | Self::String { ty, .. }
            | Self::Bits { ty, .. }
            | Self::Null { ty, .. }
            | Self::This { ty, .. }
            | Self::Start { ty, .. }
            | Self::SelfValue { ty, .. }
            | Self::SelfField { ty, .. }
            | Self::AddressOf { ty, .. }
            | Self::Deref { ty, .. }
            | Self::DerefIndex { ty, .. }
            | Self::Allocate { ty, .. }
            | Self::Name { ty, .. }
            | Self::SetValue { ty, .. }
            | Self::Conversion { ty, .. }
            | Self::Unary { ty, .. }
            | Self::Binary { ty, .. }
            | Self::Field { ty, .. }
            | Self::Index { ty, .. } => Some(*ty),
            Self::MultiArrayLiteral { array, .. } => Some(Type::MultiArray(*array)),
            Self::StructLiteral { ty, .. } => Some(*ty),
            Self::ArrayLiteral { array, .. }
            | Self::ArraySlice { array, .. }
            | Self::LabelledArrayLiteral { array, .. } => Some(Type::Array(*array)),
            Self::ArraySliceDynamic { low, element, .. } => Some(Type::DynamicArray {
                low: *low,
                element: *element,
            }),
            Self::MultiArraySlice { result, .. } => Some(Type::MultiArray(*result)),
            Self::PowerSetLiteral { ty, .. } => Some(*ty),
            Self::MethodCall { ty, .. } => *ty,
            Self::Call { ty, .. }
            | Self::BaseCall { ty, .. }
            | Self::Builtin { ty, .. }
            | Self::Association { ty, .. }
            | Self::TextIndex { ty, .. }
            | Self::TextSub { ty, .. } => *ty,
            Self::ModeValue { ty, .. } => Some(*ty),
            Self::ModeArgument { origin, .. } => Some(*origin),
            Self::TextIo { .. } => None,
        }
    }
}

/// An assignment location: a variable, or a field path rooted at a variable.
#[derive(Debug, Clone)]
pub enum AssignTarget {
    Var(String),
    Field {
        root: String,
        /// Array indices selecting the element that owns the field path.
        indices: Vec<Node>,
        array: Option<Type>,
        path: Vec<String>,
        ty: Type,
    },
    Index {
        name: String,
        indices: Vec<Node>,
        array: Type,
        ty: Type,
    },
    Slice {
        name: String,
        offset: i128,
        count: i128,
        ty: Type,
    },
    SliceDynamic {
        name: String,
        first: Node,
        last: Node,
        up: bool,
        low: i128,
        ty: Type,
    },
    MultiSlice {
        name: String,
        source: crate::types::MultiArrayType,
        result: crate::types::MultiArrayType,
        span: Span,
    },
    Deref {
        reference: Node,
        ty: Type,
    },
    DerefField {
        reference: Node,
        path: Vec<String>,
        ty: Type,
    },
    DerefIndex {
        reference: Node,
        indices: Vec<Node>,
        array: Type,
        ty: Type,
    },
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Stmt {
    Assign {
        target: AssignTarget,
        op: crate::ast::AssignOp,
        value: Node,
        span: Span,
    },
    AssignMany {
        targets: Vec<AssignTarget>,
        value: Node,
        ty: Type,
        span: Span,
    },
    Assert {
        condition: Node,
        span: Span,
    },
    Call {
        call: Node,
        span: Span,
    },
    Start {
        process: String,
        args: Vec<Node>,
        passing: Vec<Passing>,
        targets: Vec<Option<AssignTarget>>,
        span: Span,
    },
    Stop {
        span: Span,
    },
    Delay {
        event: String,
        priority: Option<Node>,
        span: Span,
    },
    Continue {
        event: String,
        span: Span,
    },
    Send {
        signal: String,
        values: Vec<Node>,
        target: Option<Node>,
        priority: Option<Node>,
        span: Span,
    },
    ReceiveCase {
        set: Option<AssignTarget>,
        alternatives: Vec<ReceiveAlternativeIr>,
        else_actions: Option<Vec<Stmt>>,
        span: Span,
    },
    DelayCase {
        alternatives: Vec<DelayAlternativeIr>,
        priority: Option<Node>,
        span: Span,
    },
    Timing {
        duration: Node,
        absolute: bool,
        delay: bool,
        body: Vec<Stmt>,
        timeout: Vec<Stmt>,
        span: Span,
    },
    Cycle {
        duration: Node,
        body: Vec<Stmt>,
        span: Span,
    },
    IntTime {
        time: Node,
        outputs: Vec<AssignTarget>,
        span: Span,
    },
    Return {
        value: Option<Node>,
        span: Span,
    },
    Result {
        value: Node,
        span: Span,
    },
    If {
        branches: Vec<BranchIr>,
        else_actions: Option<Vec<Stmt>>,
        else_span: Option<Span>,
        span: Span,
    },
    Do {
        control: DoControlIr,
        body: Vec<Stmt>,
        span: Span,
    },
    Exit {
        label: Option<String>,
        span: Span,
    },
    Goto {
        label: String,
        span: Span,
    },
    Case {
        selectors: Vec<Node>,
        alternatives: Vec<CaseAlternativeIr>,
        else_actions: Option<Vec<Stmt>>,
        else_span: Option<Span>,
        span: Span,
    },
    Labelled {
        label: String,
        action: Box<Stmt>,
        span: Span,
    },
    Begin {
        declarations: Vec<Declaration>,
        actions: Vec<Stmt>,
        span: Span,
    },
    Empty {
        span: Span,
    },
    Cause {
        name: String,
        span: Span,
    },
    Module {
        label: Option<String>,
        declarations: Vec<Declaration>,
        actions: Vec<Stmt>,
        span: Span,
    },
    /// An action together with its exception handler, keyed by `span` in the
    /// body table. BEGIN blocks keep their handler keyed by the block span so the
    /// handler runs in the block's reach.
    Handled {
        action: Box<Stmt>,
        span: Span,
    },
}

impl Stmt {
    pub fn span(&self) -> Span {
        match self {
            Self::Assign { span, .. }
            | Self::AssignMany { span, .. }
            | Self::Assert { span, .. }
            | Self::Call { span, .. }
            | Self::Start { span, .. }
            | Self::Stop { span }
            | Self::Delay { span, .. }
            | Self::Continue { span, .. }
            | Self::Send { span, .. }
            | Self::ReceiveCase { span, .. }
            | Self::DelayCase { span, .. }
            | Self::Timing { span, .. }
            | Self::Cycle { span, .. }
            | Self::IntTime { span, .. }
            | Self::Return { span, .. }
            | Self::Result { span, .. }
            | Self::If { span, .. }
            | Self::Do { span, .. }
            | Self::Exit { span, .. }
            | Self::Goto { span, .. }
            | Self::Case { span, .. }
            | Self::Labelled { span, .. }
            | Self::Begin { span, .. }
            | Self::Empty { span }
            | Self::Cause { span, .. }
            | Self::Module { span, .. }
            | Self::Handled { span, .. } => *span,
        }
    }
}

pub trait StmtVisitor {
    fn visit_stmt(&mut self, _stmt: &Stmt) {}
}

pub fn walk_stmts<V: StmtVisitor>(stmts: &[Stmt], visitor: &mut V) {
    for stmt in stmts {
        visitor.visit_stmt(stmt);
        walk_children(stmt, visitor);
    }
}

fn walk_children<V: StmtVisitor>(stmt: &Stmt, visitor: &mut V) {
    match stmt {
        Stmt::Timing { body, timeout, .. } => {
            walk_stmts(body, visitor);
            walk_stmts(timeout, visitor);
        }
        Stmt::Cycle { body, .. } | Stmt::Do { body, .. } => walk_stmts(body, visitor),
        Stmt::IntTime { .. } => {}
        Stmt::Begin { actions, .. } | Stmt::Module { actions, .. } => walk_stmts(actions, visitor),
        Stmt::If {
            branches,
            else_actions,
            ..
        } => {
            for branch in branches {
                walk_stmts(&branch.body, visitor);
            }
            if let Some(actions) = else_actions {
                walk_stmts(actions, visitor);
            }
        }
        Stmt::Case {
            alternatives,
            else_actions,
            ..
        } => {
            for alternative in alternatives {
                walk_stmts(&alternative.body, visitor);
            }
            if let Some(actions) = else_actions {
                walk_stmts(actions, visitor);
            }
        }
        Stmt::Labelled { action, .. } | Stmt::Handled { action, .. } => {
            walk_stmts(std::slice::from_ref(action.as_ref()), visitor)
        }
        Stmt::ReceiveCase {
            alternatives,
            else_actions,
            ..
        } => {
            for alternative in alternatives {
                walk_stmts(&alternative.actions, visitor);
            }
            if let Some(actions) = else_actions {
                walk_stmts(actions, visitor);
            }
        }
        Stmt::DelayCase { alternatives, .. } => {
            for alternative in alternatives {
                walk_stmts(&alternative.actions, visitor);
            }
        }
        _ => {}
    }
}

#[derive(Debug)]
pub struct BranchIr {
    pub condition: Node,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug)]
pub struct CaseAlternativeIr {
    pub labels: Vec<Vec<CaseLabel>>,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug)]
pub struct DelayAlternativeIr {
    pub events: Vec<String>,
    pub actions: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug)]
pub struct ReceiveAlternativeIr {
    pub signal: String,
    pub bindings: Vec<String>,
    pub actions: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug)]
pub enum DoControlIr {
    None,
    While(Node),
    ForEver,
    For {
        counter: String,
        start: Node,
        end: Node,
        step: Option<Node>,
        down: bool,
    },
}

#[derive(Debug)]
pub struct HandlerAlternativeIr {
    pub exceptions: Vec<String>,
    pub actions: Vec<Stmt>,
}

#[derive(Debug)]
pub struct HandlerIr {
    pub alternatives: Vec<HandlerAlternativeIr>,
    pub else_actions: Option<Vec<Stmt>>,
}

#[derive(Debug, Default, Clone)]
pub struct BodyTable {
    bodies: HashMap<Span, Rc<Vec<Stmt>>>,
    handlers: HashMap<Span, Rc<HandlerIr>>,
}

impl BodyTable {
    pub fn get(&self, span: Span) -> Option<Rc<Vec<Stmt>>> {
        self.bodies.get(&span).cloned()
    }

    pub fn values(&self) -> impl Iterator<Item = &Rc<Vec<Stmt>>> {
        self.bodies.values()
    }

    fn insert(&mut self, span: Span, body: Vec<Stmt>) {
        self.bodies.insert(span, Rc::new(body));
    }

    pub fn handler(&self, span: Span) -> Option<Rc<HandlerIr>> {
        self.handlers.get(&span).cloned()
    }

    fn insert_handler(&mut self, span: Span, handler: HandlerIr) {
        self.handlers.insert(span, Rc::new(handler));
    }
}

#[derive(Debug)]
pub struct Lowered {
    pub exprs: ExprTable,
    pub bodies: BodyTable,
    pub proc_conditions: HashMap<Span, ProcConditions>,
}

#[derive(Debug, Clone)]
pub struct ProcConditions {
    pub pre: Option<Node>,
    pub post: Option<Node>,
}

#[derive(Debug, Default, Clone)]
pub struct ExprTable {
    exprs: HashMap<Span, Node>,
}

impl ExprTable {
    pub fn get(&self, span: Span) -> Option<Node> {
        self.exprs.get(&span).cloned()
    }

    pub fn values(&self) -> impl Iterator<Item = &Node> {
        self.exprs.values()
    }

    fn insert(&mut self, expr: &Node) {
        self.exprs.insert(expr.span(), expr.clone());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub span: Span,
    pub message: String,
}

impl Error {
    fn new(span: Span, message: impl Into<String>) -> Self {
        Self {
            span,
            message: message.into(),
        }
    }
}

pub fn lower(program: &Program, check: &CheckResult) -> Result<Lowered, Error> {
    let mut lowerer = Lowerer {
        check,
        exprs: ExprTable::default(),
        bodies: BodyTable::default(),
        proc_conditions: HashMap::new(),
    };

    for module in &program.modules {
        lowerer.lower_module(module)?;
    }
    for mode_def in &program.mode_declarations {
        if let crate::ast::ModeDefinitionBody::Moreta {
            declarations,
            invariant,
            ..
        } = &mode_def.body
        {
            lowerer.lower_declarations(declarations)?;
            if let Some(invariant) = invariant {
                lowerer.lower_expr(invariant)?;
            }
        }
    }

    Ok(Lowered {
        exprs: lowerer.exprs,
        bodies: lowerer.bodies,
        proc_conditions: lowerer.proc_conditions,
    })
}

struct Lowerer<'a> {
    check: &'a CheckResult,
    exprs: ExprTable,
    bodies: BodyTable,
    proc_conditions: HashMap<Span, ProcConditions>,
}

impl Lowerer<'_> {
    fn lower_module(&mut self, module: &Module) -> Result<(), Error> {
        self.lower_declarations(&module.declarations)?;
        let actions = self.lower_actions(&module.actions)?;
        self.bodies.insert(module.span, actions);
        if let Some(handler) = &module.handler {
            let handler = self.lower_handler(handler)?;
            self.bodies.insert_handler(module.span, handler);
        }
        Ok(())
    }

    fn lower_declarations(&mut self, declarations: &[Declaration]) -> Result<(), Error> {
        for declaration in declarations {
            match declaration {
                Declaration::Synonym(_) => {}
                Declaration::Var(vars) => {
                    for var in vars {
                        if let Some(init) = &var.init {
                            self.lower_expr(&init.value)?;
                        }
                        if let Some(args) = &var.constructor_args {
                            for arg in args {
                                self.lower_expr(arg)?;
                            }
                        }
                    }
                }
                Declaration::Signal(_)
                | Declaration::GenericProcess(_)
                | Declaration::GenericProcessInstance(_) => {}
                Declaration::Process(process_def) => {
                    self.lower_declarations(&process_def.declarations)?;
                    let actions = self.lower_actions(&process_def.actions)?;
                    self.bodies.insert(process_def.span, actions);
                    if let Some(handler) = &process_def.handler {
                        let handler = self.lower_handler(handler)?;
                        self.bodies.insert_handler(process_def.span, handler);
                    }
                }
                Declaration::Proc(proc_def) => {
                    self.lower_declarations(&proc_def.declarations)?;
                    let actions = self.lower_actions(&proc_def.actions)?;
                    self.bodies.insert(proc_def.span, actions);
                    let pre = proc_def
                        .pre
                        .as_ref()
                        .map(|condition| self.lower_expr(condition))
                        .transpose()?;
                    let post = proc_def
                        .post
                        .as_ref()
                        .map(|condition| self.lower_expr(condition))
                        .transpose()?;
                    self.proc_conditions
                        .insert(proc_def.span, ProcConditions { pre, post });
                    if let Some(handler) = &proc_def.handler {
                        let handler = self.lower_handler(handler)?;
                        self.bodies.insert_handler(proc_def.span, handler);
                    }
                }
                Declaration::Mode(mode_def) => {
                    if let crate::ast::ModeDefinitionBody::Moreta {
                        declarations,
                        invariant,
                        ..
                    } = &mode_def.body
                    {
                        self.lower_declarations(declarations)?;
                        if let Some(invariant) = invariant {
                            self.lower_expr(invariant)?;
                        }
                    }
                }
                Declaration::ProcSignature(_)
                | Declaration::Visibility(_)
                | Declaration::SpecModule(_)
                | Declaration::GenericProc(_)
                | Declaration::GenericProcInstance(_) => {}
            }
        }
        Ok(())
    }

    fn lower_actions(&mut self, actions: &[Action]) -> Result<Vec<Stmt>, Error> {
        let mut lowered = Vec::with_capacity(actions.len());
        for action in actions {
            lowered.push(self.lower_action(action)?);
        }
        Ok(lowered)
    }

    fn lower_action(&mut self, action: &Action) -> Result<Stmt, Error> {
        match action {
            Action::Assign {
                target,
                op,
                value,
                span,
            } => Ok(Stmt::Assign {
                target: self.lower_target(target)?,
                op: *op,
                value: self.lower_expr(value)?,
                span: *span,
            }),
            Action::AssignMany {
                targets,
                value,
                span,
            } => {
                let ty = self
                    .check
                    .types
                    .get(&targets[0].span())
                    .copied()
                    .ok_or_else(|| {
                        Error::new(*span, "internal: multiple assignment target has no mode")
                    })?;
                let targets = targets
                    .iter()
                    .map(|target| self.lower_target(target))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Stmt::AssignMany {
                    targets,
                    value: self.lower_expr(value)?,
                    ty,
                    span: *span,
                })
            }
            Action::Assert { condition, span } => Ok(Stmt::Assert {
                condition: self.lower_expr(condition)?,
                span: *span,
            }),
            Action::Call { callee, span } => Ok(Stmt::Call {
                call: self.lower_expr(callee)?,
                span: *span,
            }),
            Action::Start {
                process,
                args,
                span,
            } => {
                let Some(ApplyResolution::Start(signature)) = self.check.resolutions.get(span)
                else {
                    return Err(Error::new(*span, "internal: START has no resolution"));
                };
                let passing = signature.passing.clone();
                let targets = passing
                    .iter()
                    .zip(args)
                    .map(|(passing, arg)| {
                        if *passing == Passing::In {
                            Ok(None)
                        } else {
                            Ok(Some(self.lower_target(arg)?))
                        }
                    })
                    .collect::<Result<Vec<_>, Error>>()?;
                Ok(Stmt::Start {
                    process: process.clone(),
                    args: args
                        .iter()
                        .map(|arg| self.lower_expr(arg))
                        .collect::<Result<Vec<_>, _>>()?,
                    passing,
                    targets,
                    span: *span,
                })
            }
            Action::Stop { span } => Ok(Stmt::Stop { span: *span }),
            Action::Delay {
                event,
                priority,
                span,
            } => Ok(Stmt::Delay {
                event: event.clone(),
                priority: priority
                    .as_ref()
                    .map(|value| self.lower_expr(value))
                    .transpose()?,
                span: *span,
            }),
            Action::Continue { event, span } => Ok(Stmt::Continue {
                event: event.clone(),
                span: *span,
            }),
            Action::Send {
                signal,
                values,
                target,
                priority,
                span,
            } => Ok(Stmt::Send {
                signal: signal.clone(),
                values: values
                    .iter()
                    .map(|value| self.lower_expr(value))
                    .collect::<Result<Vec<_>, _>>()?,
                target: target
                    .as_ref()
                    .map(|target| self.lower_expr(target))
                    .transpose()?,
                priority: priority
                    .as_ref()
                    .map(|priority| self.lower_expr(priority))
                    .transpose()?,
                span: *span,
            }),
            Action::DelayCase {
                alternatives,
                priority,
                span,
            } => Ok(Stmt::DelayCase {
                alternatives: alternatives
                    .iter()
                    .map(|alternative| {
                        Ok(DelayAlternativeIr {
                            events: alternative.events.clone(),
                            actions: self.lower_actions(&alternative.actions)?,
                            span: alternative.span,
                        })
                    })
                    .collect::<Result<Vec<_>, Error>>()?,
                priority: priority
                    .as_ref()
                    .map(|value| self.lower_expr(value))
                    .transpose()?,
                span: *span,
            }),
            Action::Timing {
                duration,
                absolute,
                delay,
                body,
                timeout,
                span,
            } => Ok(Stmt::Timing {
                duration: self.lower_expr(duration)?,
                absolute: *absolute,
                delay: *delay,
                body: self.lower_actions(body)?,
                timeout: self.lower_actions(timeout)?,
                span: *span,
            }),
            Action::IntTime {
                time,
                outputs,
                span,
            } => {
                let time = self.lower_expr(time)?;
                let outputs = outputs
                    .iter()
                    .map(|output| self.lower_target(output))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Stmt::IntTime {
                    time,
                    outputs,
                    span: *span,
                })
            }
            Action::Cycle {
                duration,
                body,
                span,
            } => Ok(Stmt::Cycle {
                duration: self.lower_expr(duration)?,
                body: self.lower_actions(body)?,
                span: *span,
            }),
            Action::ReceiveCase {
                set,
                alternatives,
                else_actions,
                span,
            } => Ok(Stmt::ReceiveCase {
                set: set.as_ref().map(|set| self.lower_target(set)).transpose()?,
                alternatives: alternatives
                    .iter()
                    .map(|alternative| {
                        Ok(ReceiveAlternativeIr {
                            signal: alternative.signal.clone(),
                            bindings: alternative.bindings.clone(),
                            actions: self.lower_actions(&alternative.actions)?,
                            span: alternative.span,
                        })
                    })
                    .collect::<Result<Vec<_>, Error>>()?,
                else_actions: else_actions
                    .as_ref()
                    .map(|actions| self.lower_actions(actions))
                    .transpose()?,
                span: *span,
            }),
            Action::Return { value, span } => Ok(Stmt::Return {
                value: match value {
                    Some(value) => Some(self.lower_expr(value)?),
                    None => None,
                },
                span: *span,
            }),
            Action::Result { value, span } => Ok(Stmt::Result {
                value: self.lower_expr(value)?,
                span: *span,
            }),
            Action::If {
                branches,
                else_actions,
                else_span,
                span,
            } => {
                let mut lowered_branches = Vec::with_capacity(branches.len());
                for branch in branches {
                    lowered_branches.push(BranchIr {
                        condition: self.lower_expr(&branch.condition)?,
                        body: self.lower_actions(&branch.body)?,
                        span: branch.span,
                    });
                }
                let else_actions = match else_actions {
                    Some(actions) => Some(self.lower_actions(actions)?),
                    None => None,
                };
                Ok(Stmt::If {
                    branches: lowered_branches,
                    else_actions,
                    else_span: *else_span,
                    span: *span,
                })
            }
            Action::Do {
                control,
                body,
                span,
            } => {
                let control = match control {
                    DoControl::None => DoControlIr::None,
                    DoControl::ForEver => DoControlIr::ForEver,
                    DoControl::While(condition) => DoControlIr::While(self.lower_expr(condition)?),
                    DoControl::For {
                        counter,
                        start,
                        end,
                        step,
                        down,
                    } => DoControlIr::For {
                        counter: counter.clone(),
                        start: self.lower_expr(start)?,
                        end: self.lower_expr(end)?,
                        step: match step {
                            Some(step) => Some(self.lower_expr(step)?),
                            None => None,
                        },
                        down: *down,
                    },
                };
                Ok(Stmt::Do {
                    control,
                    body: self.lower_actions(body)?,
                    span: *span,
                })
            }
            Action::Exit { label, span } => Ok(Stmt::Exit {
                label: label.clone(),
                span: *span,
            }),
            Action::Goto { label, span } => Ok(Stmt::Goto {
                label: label.clone(),
                span: *span,
            }),
            Action::Case {
                selectors,
                alternatives,
                else_actions,
                else_span,
                span,
            } => {
                let selectors = selectors
                    .iter()
                    .map(|selector| self.lower_expr(selector))
                    .collect::<Result<Vec<_>, _>>()?;
                let mut lowered_alternatives = Vec::with_capacity(alternatives.len());
                for alternative in alternatives {
                    lowered_alternatives.push(CaseAlternativeIr {
                        labels: alternative.labels.clone(),
                        body: self.lower_actions(&alternative.body)?,
                        span: alternative.span,
                    });
                }
                let else_actions = match else_actions {
                    Some(actions) => Some(self.lower_actions(actions)?),
                    None => None,
                };
                Ok(Stmt::Case {
                    selectors,
                    alternatives: lowered_alternatives,
                    else_actions,
                    else_span: *else_span,
                    span: *span,
                })
            }
            Action::Labelled {
                label,
                action,
                span,
            } => Ok(Stmt::Labelled {
                label: label.clone(),
                action: Box::new(self.lower_action(action)?),
                span: *span,
            }),
            Action::Begin {
                declarations,
                actions,
                span,
            } => {
                self.lower_declarations(declarations)?;
                Ok(Stmt::Begin {
                    declarations: declarations.clone(),
                    actions: self.lower_actions(actions)?,
                    span: *span,
                })
            }
            Action::Empty { span } => Ok(Stmt::Empty { span: *span }),
            Action::Cause { name, span } => Ok(Stmt::Cause {
                name: name.clone(),
                span: *span,
            }),
            Action::Module(module) => {
                self.lower_declarations(&module.declarations)?;
                if let Some(handler) = &module.handler {
                    let handler = self.lower_handler(handler)?;
                    self.bodies.insert_handler(module.span, handler);
                }
                Ok(Stmt::Module {
                    label: module.name.clone(),
                    declarations: module.declarations.clone(),
                    actions: self.lower_actions(&module.actions)?,
                    span: module.span,
                })
            }
            Action::Handled {
                action,
                handler,
                span,
            } => {
                let handler_ir = self.lower_handler(handler)?;
                let inner = self.lower_action(action)?;
                let handler_key = match &inner {
                    Stmt::Begin { span, .. } => *span,
                    _ => *span,
                };
                self.bodies.insert_handler(handler_key, handler_ir);
                Ok(Stmt::Handled {
                    action: Box::new(inner),
                    span: *span,
                })
            }
        }
    }

    fn lower_handler(&mut self, handler: &crate::ast::Handler) -> Result<HandlerIr, Error> {
        let mut alternatives = Vec::with_capacity(handler.alternatives.len());
        for alternative in &handler.alternatives {
            alternatives.push(HandlerAlternativeIr {
                exceptions: alternative.exceptions.clone(),
                actions: self.lower_actions(&alternative.actions)?,
            });
        }
        let else_actions = match &handler.else_actions {
            Some(actions) => Some(self.lower_actions(actions)?),
            None => None,
        };
        Ok(HandlerIr {
            alternatives,
            else_actions,
        })
    }

    fn lower_target(&mut self, target: &AstExpr) -> Result<AssignTarget, Error> {
        match target {
            AstExpr::Name { name, .. } => Ok(AssignTarget::Var(name.clone())),
            AstExpr::Apply { name, args, span } => {
                let Some(ApplyResolution::ArrayIndex(array)) = self.check.resolutions.get(span)
                else {
                    return Err(Error::new(
                        *span,
                        "assignment target must be a variable, field, or array element",
                    ));
                };
                let ty = self.check.types.get(span).copied().ok_or_else(|| {
                    Error::new(*span, "internal: array element has no checked mode")
                })?;
                let indices = args
                    .iter()
                    .map(|index| self.lower_expr(index))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(AssignTarget::Index {
                    name: name.clone(),
                    indices,
                    array: *array,
                    ty,
                })
            }
            AstExpr::Field { .. } => {
                let ty = self
                    .check
                    .types
                    .get(&target.span())
                    .copied()
                    .ok_or_else(|| {
                        Error::new(target.span(), "internal: field has no checked mode")
                    })?;
                if let Some((component, path, _)) = self_field_parts(target) {
                    return Ok(if path.is_empty() {
                        AssignTarget::Var(component)
                    } else {
                        AssignTarget::Field {
                            root: component,
                            indices: Vec::new(),
                            array: None,
                            path,
                            ty,
                        }
                    });
                }
                if let Some((reference, path)) = flatten_deref_field(target) {
                    return Ok(AssignTarget::DerefField {
                        reference: self.lower_expr(reference)?,
                        path,
                        ty,
                    });
                }
                let (root, array_span, index_exprs, path) = flatten_field_location(target)
                    .ok_or_else(|| {
                        Error::new(
                            target.span(),
                            "assignment target must be a variable, array element, or field of one",
                        )
                    })?;
                let indices = index_exprs
                    .into_iter()
                    .map(|expr| self.lower_expr(expr))
                    .collect::<Result<Vec<_>, _>>()?;
                let array = match array_span {
                    Some(span) => match self.check.resolutions.get(&span) {
                        Some(ApplyResolution::ArrayIndex(array)) => Some(*array),
                        _ => None,
                    },
                    None => None,
                };
                Ok(AssignTarget::Field {
                    root,
                    indices,
                    array,
                    path,
                    ty,
                })
            }
            AstExpr::Deref { base, span, .. } => {
                let ty = self.check.types.get(span).copied().ok_or_else(|| {
                    Error::new(*span, "internal: dereference has no checked mode")
                })?;
                Ok(AssignTarget::Deref {
                    reference: self.lower_expr(base)?,
                    ty,
                })
            }
            AstExpr::DerefIndex {
                base,
                indices,
                span,
            } => {
                let ty = self.check.types.get(span).copied().ok_or_else(|| {
                    Error::new(*span, "internal: dereferenced index has no checked mode")
                })?;
                let AstExpr::Deref {
                    base: reference, ..
                } = base.as_ref()
                else {
                    return Err(Error::new(
                        *span,
                        "internal: dereferenced index has no reference",
                    ));
                };
                let Some(ApplyResolution::ArrayIndex(array)) = self.check.resolutions.get(span)
                else {
                    return Err(Error::new(
                        *span,
                        "internal: dereferenced index has no array mode",
                    ));
                };
                let indices = indices
                    .iter()
                    .map(|index| self.lower_expr(index))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(AssignTarget::DerefIndex {
                    reference: self.lower_expr(reference)?,
                    indices,
                    array: *array,
                    ty,
                })
            }
            AstExpr::MultiSlice { name, span, .. } => {
                let Some(ApplyResolution::MultiSlice { source, result }) =
                    self.check.resolutions.get(span)
                else {
                    return Err(Error::new(
                        *span,
                        "internal: multidimensional slice has no resolution",
                    ));
                };
                Ok(AssignTarget::MultiSlice {
                    name: name.clone(),
                    source: *source,
                    result: *result,
                    span: *span,
                })
            }
            AstExpr::ArraySlice {
                name,
                first,
                last,
                up,
                span,
            } => {
                let ty = self
                    .check
                    .types
                    .get(span)
                    .copied()
                    .ok_or_else(|| Error::new(*span, "internal: slice has no checked mode"))?;
                match ty {
                    Type::Array(array) => {
                        let first_value = crate::sema::constant_int(first).ok_or_else(|| {
                            Error::new(first.span(), "array slice bounds must be constant")
                        })?;
                        let last_value = crate::sema::constant_int(last).ok_or_else(|| {
                            Error::new(last.span(), "array slice bounds must be constant")
                        })?;
                        let upper = if *up {
                            first_value
                                .checked_add(last_value - 1)
                                .ok_or_else(|| Error::new(*span, "array slice bounds overflow"))?
                        } else {
                            last_value
                        };
                        Ok(AssignTarget::Slice {
                            name: name.clone(),
                            offset: first_value - array.low,
                            count: upper - first_value + 1,
                            ty,
                        })
                    }
                    Type::DynamicArray { low, .. } => Ok(AssignTarget::SliceDynamic {
                        name: name.clone(),
                        first: self.lower_expr(first)?,
                        last: self.lower_expr(last)?,
                        up: *up,
                        low,
                        ty,
                    }),
                    _ => Err(Error::new(*span, "internal: slice is not an array")),
                }
            }
            _ => Err(Error::new(
                target.span(),
                "assignment target must be a variable or a field of a variable",
            )),
        }
    }

    fn lower_expr(&mut self, expr: &AstExpr) -> Result<Node, Error> {
        let span = expr.span();

        if matches!(expr, AstExpr::ModeLiteral { .. }) {
            if let Some(ApplyResolution::Mode(ty)) = self.check.resolutions.get(&span) {
                return Ok(Rc::new(Expr::ModeValue { ty: *ty, span }));
            }
            return Err(Error::new(span, "a mode name cannot be used as a value"));
        }

        if let AstExpr::Apply {
            name,
            args: ast_args,
            ..
        } = expr
        {
            let args = ast_args
                .iter()
                .map(|arg| self.lower_expr(arg))
                .collect::<Result<Vec<_>, _>>()?;
            let ty = self.check.types.get(&span).copied();

            let lowered = match self.check.resolutions.get(&span) {
                Some(ApplyResolution::ModeArgument(origin)) => Rc::new(Expr::ModeArgument {
                    origin: *origin,
                    bounds: args,
                    span,
                }),
                Some(ApplyResolution::Conversion(kind)) => {
                    let ty = ty.ok_or_else(|| {
                        Error::new(span, "internal: conversion has no checked mode")
                    })?;
                    Rc::new(Expr::Conversion {
                        kind: *kind,
                        arg: args
                            .into_iter()
                            .next()
                            .ok_or_else(|| Error::new(span, "conversion has no argument"))?,
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::FloatConversion) => {
                    let ty = ty.ok_or_else(|| {
                        Error::new(span, "internal: FLOAT conversion has no checked mode")
                    })?;
                    Rc::new(Expr::FloatConversion {
                        arg: args
                            .into_iter()
                            .next()
                            .ok_or_else(|| Error::new(span, "FLOAT conversion has no argument"))?,
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::Start(_)) => {
                    return Err(Error::new(span, "internal: START used as an apply"));
                }
                Some(ApplyResolution::Procedure(signature)) => {
                    let targets = signature
                        .passing
                        .iter()
                        .zip(ast_args)
                        .map(|(passing, arg)| {
                            if *passing == Passing::In {
                                Ok(None)
                            } else {
                                Ok(Some(self.lower_target(arg)?))
                            }
                        })
                        .collect::<Result<Vec<_>, Error>>()?;
                    Rc::new(Expr::Call {
                        name: name.clone(),
                        args,
                        passing: signature.passing.clone(),
                        targets,
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::BaseProcedure {
                    mode,
                    name: component,
                    signature,
                }) => {
                    let targets = signature
                        .passing
                        .iter()
                        .zip(ast_args)
                        .map(|(passing, arg)| {
                            if *passing == Passing::In {
                                Ok(None)
                            } else {
                                Ok(Some(self.lower_target(arg)?))
                            }
                        })
                        .collect::<Result<Vec<_>, Error>>()?;
                    Rc::new(Expr::BaseCall {
                        mode: *mode,
                        name: component.clone(),
                        args,
                        passing: signature.passing.clone(),
                        targets,
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::TextIo {
                    kind,
                    format,
                    indexed,
                }) => {
                    let AstExpr::Name {
                        name: target_name, ..
                    } = &ast_args[0]
                    else {
                        return Err(Error::new(
                            ast_args[0].span(),
                            "internal: text argument is not a location",
                        ));
                    };
                    let mut lowered = args.into_iter();
                    let _target = lowered.next();
                    let index = if *indexed { lowered.next() } else { None };
                    let _format = lowered.next();
                    let io_values: Vec<Node> = lowered.collect();
                    let io = match kind {
                        crate::builtins::TextIo::Read => {
                            let io_start = if *indexed { 3 } else { 2 };
                            let items = crate::builtins::format_items(format);
                            items
                                .iter()
                                .zip(io_values)
                                .enumerate()
                                .map(|(offset, (item, node))| match item {
                                    crate::builtins::FormatItem::Width => {
                                        Ok(TextIoArg::Value(node))
                                    }
                                    crate::builtins::FormatItem::Conversion(_) => {
                                        let AstExpr::Name { name, .. } =
                                            &ast_args[io_start + offset]
                                        else {
                                            return Err(Error::new(
                                                ast_args[io_start + offset].span(),
                                                "internal: READTEXT conversion argument is not a location",
                                            ));
                                        };
                                        Ok(TextIoArg::Location(name.clone()))
                                    }
                                })
                                .collect::<Result<Vec<_>, _>>()?
                        }
                        crate::builtins::TextIo::Write => {
                            io_values.into_iter().map(TextIoArg::Value).collect()
                        }
                    };
                    Rc::new(Expr::TextIo {
                        kind: *kind,
                        target: target_name.clone(),
                        index,
                        ops: format.clone(),
                        io,
                        span,
                    })
                }
                Some(ApplyResolution::TextIndex { get }) => {
                    let AstExpr::Name {
                        name: target_name, ..
                    } = &ast_args[0]
                    else {
                        return Err(Error::new(
                            ast_args[0].span(),
                            "internal: text index argument is not a location",
                        ));
                    };
                    let value = if *get { None } else { args.into_iter().nth(1) };
                    Rc::new(Expr::TextIndex {
                        get: *get,
                        target: target_name.clone(),
                        value,
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::MultiSlice { result, .. }) => {
                    return Err(Error::new(
                        span,
                        format!(
                            "internal: multidimensional slice result `{}` used as a call",
                            result.rank()
                        ),
                    ));
                }
                Some(ApplyResolution::TextSub { op }) => {
                    use crate::builtins::TextSubOp;
                    let AstExpr::Name {
                        name: target_name, ..
                    } = &ast_args[0]
                    else {
                        return Err(Error::new(
                            ast_args[0].span(),
                            "internal: text sub-location argument is not a location",
                        ));
                    };
                    let (source, source_ref) = match op {
                        TextSubOp::SetAccess | TextSubOp::SetRecord => match &ast_args[1] {
                            AstExpr::Name { name, .. } => (Some(name.clone()), None),
                            AstExpr::Deref { base, .. } => (None, Some(self.lower_expr(base)?)),
                            _ => {
                                return Err(Error::new(
                                    ast_args[1].span(),
                                    "internal: text sub-location source is not a location",
                                ))
                            }
                        },
                        TextSubOp::GetAccess | TextSubOp::GetRecord => (None, None),
                    };
                    Rc::new(Expr::TextSub {
                        op: *op,
                        target: target_name.clone(),
                        source,
                        source_ref,
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::Association {
                    op,
                    index,
                    target,
                    usage,
                    where_expr,
                }) => {
                    use crate::builtins::AssociationOp;
                    let (first, first_ref) = match &ast_args[0] {
                        AstExpr::Name { name, .. } => (name.clone(), None),
                        AstExpr::Deref { base, .. } => {
                            (String::new(), Some(self.lower_expr(base)?))
                        }
                        _ => {
                            return Err(Error::new(
                                ast_args[0].span(),
                                "internal: association argument is not a location",
                            ))
                        }
                    };
                    let mut lowered = args.into_iter();
                    let _first = lowered.next();
                    let rest: Vec<Node> = lowered.collect();
                    let target_name = |position: usize| -> Result<String, Error> {
                        let AstExpr::Name { name, .. } = &ast_args[position] else {
                            return Err(Error::new(
                                ast_args[position].span(),
                                "internal: association argument is not a location",
                            ));
                        };
                        Ok(name.clone())
                    };
                    let (second, index_node, usage_node, where_node, value) = match op {
                        AssociationOp::Associate => (None, None, None, None, rest.first().cloned()),
                        AssociationOp::Connect => {
                            let mut cursor = 1;
                            let usage_node = if *usage {
                                let node = rest.get(cursor).cloned();
                                cursor += 1;
                                node
                            } else {
                                None
                            };
                            let where_node = if *where_expr {
                                let node = rest.get(cursor).cloned();
                                cursor += 1;
                                node
                            } else {
                                None
                            };
                            (
                                Some(target_name(1)?),
                                if *index {
                                    rest.get(cursor).cloned()
                                } else {
                                    None
                                },
                                usage_node,
                                where_node,
                                None,
                            )
                        }
                        AssociationOp::ReadRecord => {
                            let target_position = if *index { 2 } else { 1 };
                            (
                                if *target {
                                    Some(target_name(target_position)?)
                                } else {
                                    None
                                },
                                if *index { rest.first().cloned() } else { None },
                                None,
                                None,
                                None,
                            )
                        }
                        AssociationOp::WriteRecord => (
                            None,
                            if *index { rest.first().cloned() } else { None },
                            None,
                            None,
                            rest.last().cloned(),
                        ),
                        _ => (None, None, None, None, None),
                    };
                    Rc::new(Expr::Association {
                        op: *op,
                        first,
                        first_ref,
                        second,
                        index: index_node,
                        usage: usage_node,
                        where_expr: where_node,
                        value,
                        modify_params: if *op == AssociationOp::Modify {
                            rest.clone()
                        } else {
                            Vec::new()
                        },
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::Mode(_)) => {
                    return Err(Error::new(
                        span,
                        "internal: mode resolution attached to a call",
                    ));
                }
                Some(ApplyResolution::Builtin(builtin)) => Rc::new(Expr::Builtin {
                    builtin: *builtin,
                    args,
                    ty,
                    span,
                }),
                Some(ApplyResolution::ArrayIndex(array)) => {
                    let ty = ty.ok_or_else(|| {
                        Error::new(span, "internal: array index has no checked mode")
                    })?;
                    Rc::new(Expr::Index {
                        name: name.clone(),
                        indices: args,
                        array: *array,
                        ty,
                        span,
                    })
                }
                Some(ApplyResolution::SetElement { .. }) => {
                    return Err(Error::new(span, "internal: set element used as a call"));
                }
                Some(ApplyResolution::Synonym { .. }) => {
                    return Err(Error::new(span, "internal: synonym used as a call"));
                }
                Some(ApplyResolution::Method { .. }) => {
                    return Err(Error::new(span, "internal: method call used as an apply"));
                }
                None => {
                    return Err(Error::new(span, "internal: call/apply has no resolution"));
                }
            };

            self.exprs.insert(&lowered);
            return Ok(lowered);
        }

        let ty = self
            .check
            .types
            .get(&span)
            .copied()
            .ok_or_else(|| Error::new(span, "internal: expression has no checked mode"))?;

        let lowered: Node = match expr {
            AstExpr::ModeLiteral { span, .. } => {
                return Err(Error::new(*span, "a mode name cannot be used as a value"))
            }
            AstExpr::Integer { value, base, .. } => Rc::new(Expr::Integer {
                value: *value,
                base: *base,
                ty,
                span,
            }),
            AstExpr::Float { value, .. } => Rc::new(Expr::Float {
                value: *value,
                ty,
                span,
            }),
            AstExpr::Bool { value, .. } => Rc::new(Expr::Bool {
                value: *value,
                ty,
                span,
            }),
            AstExpr::Char { value, .. } => Rc::new(Expr::Char {
                value: *value,
                ty,
                span,
            }),
            AstExpr::String { value, .. } => Rc::new(Expr::String {
                value: value.clone(),
                ty,
                span,
            }),
            AstExpr::WideChar { value, .. } => Rc::new(Expr::Char {
                value: *value,
                ty,
                span,
            }),
            AstExpr::WideString { value, .. } => Rc::new(Expr::String {
                value: value.clone(),
                ty,
                span,
            }),
            AstExpr::Bits { value, .. } => Rc::new(Expr::Bits {
                value: value.clone(),
                ty,
                span,
            }),
            AstExpr::Null { .. } => Rc::new(Expr::Null { ty, span }),
            AstExpr::This { .. } => Rc::new(Expr::This { ty, span }),
            AstExpr::Start {
                process,
                args,
                span,
                ..
            } => {
                let Some(ApplyResolution::Start(signature)) = self.check.resolutions.get(span)
                else {
                    return Err(Error::new(*span, "internal: START has no resolution"));
                };
                let passing = signature.passing.clone();
                let targets = passing
                    .iter()
                    .zip(args)
                    .map(|(passing, arg)| {
                        if *passing == Passing::In {
                            Ok(None)
                        } else {
                            Ok(Some(self.lower_target(arg)?))
                        }
                    })
                    .collect::<Result<Vec<_>, Error>>()?;
                Rc::new(Expr::Start {
                    process: process.clone(),
                    args: args
                        .iter()
                        .map(|arg| self.lower_expr(arg))
                        .collect::<Result<Vec<_>, _>>()?,
                    passing,
                    targets,
                    ty,
                    span: *span,
                })
            }
            AstExpr::SelfRef { .. } => Rc::new(Expr::SelfValue { ty, span }),
            AstExpr::AddressOf { target, span } => {
                let target = self.lower_target(target)?;
                Rc::new(Expr::AddressOf {
                    target: Box::new(target),
                    ty,
                    span: *span,
                })
            }
            AstExpr::Deref { base, span, .. } => Rc::new(Expr::Deref {
                base: self.lower_expr(base)?,
                ty,
                span: *span,
            }),
            AstExpr::DerefIndex {
                base,
                indices,
                span,
            } => {
                let AstExpr::Deref {
                    base: reference, ..
                } = base.as_ref()
                else {
                    return Err(Error::new(
                        *span,
                        "internal: dereferenced index has no reference",
                    ));
                };
                let Some(ApplyResolution::ArrayIndex(array)) = self.check.resolutions.get(span)
                else {
                    return Err(Error::new(
                        *span,
                        "internal: dereferenced index has no array mode",
                    ));
                };
                let indices = indices
                    .iter()
                    .map(|index| self.lower_expr(index))
                    .collect::<Result<Vec<_>, _>>()?;
                Rc::new(Expr::DerefIndex {
                    reference: self.lower_expr(reference)?,
                    indices,
                    array: *array,
                    ty,
                    span: *span,
                })
            }
            AstExpr::Allocate {
                value,
                constructor_args,
                span,
                ..
            } => {
                let Type::Ref(target) = ty else {
                    return Err(Error::new(
                        *span,
                        "internal: ALLOCATE has no reference type",
                    ));
                };
                Rc::new(Expr::Allocate {
                    mode: target.ty(),
                    value: value
                        .as_ref()
                        .map(|value| self.lower_expr(value))
                        .transpose()?,
                    constructor_args: constructor_args
                        .as_ref()
                        .map(|args| {
                            args.iter()
                                .map(|arg| self.lower_expr(arg))
                                .collect::<Result<Vec<_>, _>>()
                        })
                        .transpose()?,
                    ty,
                    span: *span,
                })
            }
            AstExpr::Name { name, .. } => {
                if let Some(ApplyResolution::SetElement { ty, value }) =
                    self.check.resolutions.get(&span)
                {
                    Rc::new(Expr::SetValue {
                        value: *value,
                        ty: *ty,
                        span,
                    })
                } else if let Some(ApplyResolution::Synonym { ty, value }) =
                    self.check.resolutions.get(&span)
                {
                    Rc::new(Expr::Integer {
                        value: *value,
                        base: 10,
                        ty: *ty,
                        span,
                    })
                } else if let Some(ApplyResolution::Mode(ty)) = self.check.resolutions.get(&span) {
                    Rc::new(Expr::ModeValue { ty: *ty, span })
                } else {
                    Rc::new(Expr::Name {
                        name: name.clone(),
                        ty,
                        span,
                    })
                }
            }
            AstExpr::Unary { op, operand, .. } => {
                let operand = self.lower_expr(operand)?;
                Rc::new(Expr::Unary {
                    op: *op,
                    operand,
                    ty,
                    span,
                })
            }
            AstExpr::Binary {
                op, left, right, ..
            } => {
                let left = self.lower_expr(left)?;
                let right = self.lower_expr(right)?;
                Rc::new(Expr::Binary {
                    op: *op,
                    left,
                    right,
                    ty,
                    span,
                })
            }
            AstExpr::Apply { .. } => unreachable!("handled above"),
            AstExpr::MultiSlice { name, span, .. } => {
                let Some(ApplyResolution::MultiSlice { source, result }) =
                    self.check.resolutions.get(span)
                else {
                    return Err(Error::new(
                        *span,
                        "internal: multidimensional slice has no resolution",
                    ));
                };
                Rc::new(Expr::MultiArraySlice {
                    name: name.clone(),
                    source: *source,
                    result: *result,
                    span: *span,
                })
            }
            AstExpr::ArraySlice {
                name,
                first,
                last,
                up,
                span: slice_span,
            } => {
                let checked = self.check.types.get(slice_span).copied().ok_or_else(|| {
                    Error::new(*slice_span, "internal: slice has no checked mode")
                })?;
                match checked {
                    Type::Array(array) => {
                        let first_value = crate::sema::constant_int(first).ok_or_else(|| {
                            Error::new(first.span(), "array slice bounds must be constant")
                        })?;
                        let last_value = crate::sema::constant_int(last).ok_or_else(|| {
                            Error::new(last.span(), "array slice bounds must be constant")
                        })?;
                        let upper = if *up {
                            first_value.checked_add(last_value - 1).ok_or_else(|| {
                                Error::new(*slice_span, "array slice bounds overflow")
                            })?
                        } else {
                            last_value
                        };
                        Rc::new(Expr::ArraySlice {
                            name: name.clone(),
                            offset: first_value - array.low,
                            count: upper - first_value + 1,
                            array,
                            span: *slice_span,
                        })
                    }
                    Type::DynamicArray { low, element } => {
                        let first = self.lower_expr(first)?;
                        let last = self.lower_expr(last)?;
                        Rc::new(Expr::ArraySliceDynamic {
                            name: name.clone(),
                            first,
                            last,
                            up: *up,
                            low,
                            element,
                            span: *slice_span,
                        })
                    }
                    _ => {
                        return Err(Error::new(*slice_span, "internal: slice is not an array"));
                    }
                }
            }
            AstExpr::MethodCall {
                base,
                args,
                priority,
                span: call_span,
                ..
            } => {
                let (object, deref) = match base.as_ref() {
                    AstExpr::Name { name, .. } => (name.clone(), None),
                    AstExpr::SelfRef { .. } => ("<self>".to_owned(), None),
                    AstExpr::Deref { base, .. } => {
                        ("<deref>".to_owned(), Some(self.lower_expr(base)?))
                    }
                    _ => {
                        return Err(Error::new(
                            base.span(),
                            "internal: method call object is not a name, SELF, or dereference",
                        ));
                    }
                };
                let Some(ApplyResolution::Method {
                    proc_span,
                    result,
                    passing,
                }) = self.check.resolutions.get(call_span)
                else {
                    return Err(Error::new(
                        *call_span,
                        "internal: method call has no resolution",
                    ));
                };
                let targets = passing
                    .iter()
                    .zip(args)
                    .map(|(passing, arg)| {
                        if *passing == Passing::In {
                            Ok(None)
                        } else {
                            Ok(Some(self.lower_target(arg)?))
                        }
                    })
                    .collect::<Result<Vec<_>, Error>>()?;
                let args = args
                    .iter()
                    .map(|arg| self.lower_expr(arg))
                    .collect::<Result<Vec<_>, _>>()?;
                let priority = match priority {
                    Some(priority) => Some(self.lower_expr(priority)?),
                    None => None,
                };
                Rc::new(Expr::MethodCall {
                    object,
                    deref,
                    proc_span: *proc_span,
                    args,
                    passing: passing.clone(),
                    targets,
                    priority,
                    ty: *result,
                    span: *call_span,
                })
            }
            AstExpr::Field { base, field, .. } => {
                if let Some((component, path, component_span)) = self_field_parts(expr) {
                    let component_ty = self.check.types.get(&component_span).copied().unwrap_or(ty);
                    let mut node = Rc::new(Expr::SelfField {
                        component,
                        path: Vec::new(),
                        ty: component_ty,
                        span: component_span,
                    });
                    for field in path {
                        let field_span = span;
                        node = Rc::new(Expr::Field {
                            base: node,
                            field,
                            ty,
                            span: field_span,
                        });
                    }
                    node
                } else {
                    Rc::new(Expr::Field {
                        base: self.lower_expr(base)?,
                        field: field.clone(),
                        ty,
                        span,
                    })
                }
            }
            AstExpr::ArrayTuple { elements, .. } => {
                let checked = self
                    .check
                    .types
                    .get(&span)
                    .copied()
                    .unwrap_or(Type::ArrayTuple);
                if matches!(checked, Type::PowerSet(_)) {
                    let entries = elements
                        .iter()
                        .map(|element| {
                            Ok((
                                self.lower_expr(&element.value)?,
                                match &element.range_end {
                                    Some(end) => Some(self.lower_expr(end)?),
                                    None => None,
                                },
                            ))
                        })
                        .collect::<Result<Vec<_>, Error>>()?;
                    return Ok(Rc::new(Expr::PowerSetLiteral {
                        entries,
                        ty: checked,
                        span,
                    }));
                }
                if let Type::MultiArray(array) = checked {
                    let mut values = Vec::new();
                    self.lower_multidim_values(elements, array.rank(), 0, &mut values)?;
                    return Ok(Rc::new(Expr::MultiArrayLiteral {
                        values,
                        array,
                        span,
                    }));
                }
                if matches!(checked, Type::Struct(_)) {
                    let mapping =
                        self.check
                            .struct_tuples
                            .get(&span)
                            .cloned()
                            .ok_or_else(|| {
                                Error::new(span, "internal: structure tuple has no field mapping")
                            })?;
                    if mapping.len() != elements.len() {
                        return Err(Error::new(
                            span,
                            "internal: structure tuple field mapping length mismatch",
                        ));
                    }
                    let values = elements
                        .iter()
                        .zip(mapping)
                        .map(|(element, fields)| Ok((fields, self.lower_expr(&element.value)?)))
                        .collect::<Result<Vec<_>, Error>>()?;
                    let lowered = Rc::new(Expr::StructLiteral {
                        values,
                        ty: checked,
                        span,
                    });
                    self.exprs.insert(&lowered);
                    return Ok(lowered);
                }
                let Type::Array(array) = checked else {
                    return Err(Error::new(
                        span,
                        "array literal requires an array target mode",
                    ));
                };
                if let Some(indices) = self.check.labelled_tuples.get(&span) {
                    let entries = elements
                        .iter()
                        .zip(indices)
                        .map(|(element, indices)| {
                            Ok((indices.clone(), self.lower_expr(&element.value)?))
                        })
                        .collect::<Result<Vec<_>, Error>>()?;
                    Rc::new(Expr::LabelledArrayLiteral {
                        entries,
                        array,
                        span,
                    })
                } else {
                    let values = elements
                        .iter()
                        .map(|element| self.lower_expr(&element.value))
                        .collect::<Result<Vec<_>, _>>()?;
                    Rc::new(Expr::ArrayLiteral {
                        values,
                        array,
                        span,
                    })
                }
            }
        };

        self.exprs.insert(&lowered);
        Ok(lowered)
    }

    fn lower_multidim_values(
        &mut self,
        elements: &[crate::ast::ArrayTupleElement],
        rank: usize,
        level: usize,
        out: &mut Vec<Node>,
    ) -> Result<(), Error> {
        for element in elements {
            if level + 1 < rank {
                let AstExpr::ArrayTuple {
                    elements: nested, ..
                } = &element.value
                else {
                    return Err(Error::new(element.span, "nested array literal expected"));
                };
                self.lower_multidim_values(nested, rank, level + 1, out)?;
            } else {
                out.push(self.lower_expr(&element.value)?);
            }
        }
        Ok(())
    }
}

/// Flatten `a.b.c` or `a(i).b.c` into the root name, optional array index, and
/// field path.
fn self_field_parts(expr: &AstExpr) -> Option<(String, Vec<String>, Span)> {
    match expr {
        AstExpr::Field { base, field, span } => match base.as_ref() {
            AstExpr::SelfRef { .. } => Some((field.clone(), Vec::new(), *span)),
            AstExpr::Field { .. } => {
                let (component, mut path, component_span) = self_field_parts(base)?;
                path.push(field.clone());
                Some((component, path, component_span))
            }
            _ => None,
        },
        _ => None,
    }
}

fn flatten_deref_field(expr: &AstExpr) -> Option<(&AstExpr, Vec<String>)> {
    match expr {
        AstExpr::Field { base, field, .. } => match base.as_ref() {
            AstExpr::Deref { base, .. } => Some((base.as_ref(), vec![field.clone()])),
            _ => {
                let (reference, mut path) = flatten_deref_field(base)?;
                path.push(field.clone());
                Some((reference, path))
            }
        },
        _ => None,
    }
}

type FieldLocation<'a> = (String, Option<Span>, Vec<&'a AstExpr>, Vec<String>);

fn flatten_field_location(expr: &AstExpr) -> Option<FieldLocation<'_>> {
    match expr {
        AstExpr::Name { name, .. } => Some((name.clone(), None, Vec::new(), Vec::new())),
        AstExpr::Apply { name, args, span } if !args.is_empty() => {
            Some((name.clone(), Some(*span), args.iter().collect(), Vec::new()))
        }
        AstExpr::Field { base, field, .. } => {
            let (root, array_span, indices, mut path) = flatten_field_location(base)?;
            path.push(field.clone());
            Some((root, array_span, indices, path))
        }
        _ => None,
    }
}
