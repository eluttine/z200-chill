use super::*;

pub(super) fn collect_type(
    ty: &Type,
    modes: &ModeTable,
    out: &mut HashSet<ModeId>,
) -> Result<(), String> {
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

pub(super) fn collect_decl_types(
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

pub(super) fn collect_stmt_types(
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

pub(super) fn collect_timing_spans(stmts: &[Stmt], out: &mut Vec<crate::lexer::Span>) {
    struct Visitor<'a>(&'a mut Vec<crate::lexer::Span>);
    impl ir::StmtVisitor for Visitor<'_> {
        fn visit_stmt(&mut self, stmt: &Stmt) {
            if let Stmt::Timing { span, .. } = stmt {
                self.0.push(*span);
            }
        }
    }
    ir::walk_stmts(stmts, &mut Visitor(out));
}

/// The body table keys a handled `BEGIN` block by the block span, not by the
/// `Handled` wrapper span.
pub(super) fn handler_key(stmt: &Stmt, span: crate::lexer::Span) -> crate::lexer::Span {
    match stmt {
        Stmt::Begin { span, .. } => *span,
        _ => span,
    }
}

pub(super) fn collect_handler_spans(stmts: &[Stmt], out: &mut Vec<crate::lexer::Span>) {
    struct Visitor<'a>(&'a mut Vec<crate::lexer::Span>);
    impl ir::StmtVisitor for Visitor<'_> {
        fn visit_stmt(&mut self, stmt: &Stmt) {
            match stmt {
                Stmt::Handled { action, span } => self.0.push(handler_key(action, *span)),
                Stmt::Timing { span, .. } => self.0.push(*span),
                _ => {}
            }
        }
    }
    ir::walk_stmts(stmts, &mut Visitor(out));
}

pub(super) fn collect_mode_defs(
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

pub(super) fn moreta_init_expr(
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

pub(super) fn collect_mode_defs_ast<'a>(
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

pub(super) fn assign_target_name(target: &ir::AssignTarget) -> Option<&str> {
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

pub(super) fn assign_target_path(target: &ir::AssignTarget) -> Option<(String, Vec<String>)> {
    match target {
        ir::AssignTarget::Var(name) => Some((name.clone(), Vec::new())),
        ir::AssignTarget::Field { root, path, .. } => Some((root.clone(), path.clone())),
        ir::AssignTarget::Index { name, .. }
        | ir::AssignTarget::Slice { name, .. }
        | ir::AssignTarget::SliceDynamic { name, .. }
        | ir::AssignTarget::MultiSlice { name, .. } => Some((name.clone(), Vec::new())),
        _ => None,
    }
}

pub(super) fn stmts_assigned_paths(stmts: &[Stmt], name: &str) -> Vec<Vec<String>> {
    struct Visitor<'a> {
        name: &'a str,
        paths: Vec<Vec<String>>,
    }
    impl ir::StmtVisitor for Visitor<'_> {
        fn visit_stmt(&mut self, stmt: &Stmt) {
            if let Stmt::Assign { target, .. } = stmt {
                if let Some((root, path)) = assign_target_path(target) {
                    if root == self.name {
                        self.paths.push(path);
                    }
                }
            }
        }
    }
    let mut visitor = Visitor {
        name,
        paths: Vec::new(),
    };
    ir::walk_stmts(stmts, &mut visitor);
    visitor.paths
}

pub(super) fn path_defined(path: &[String], assigned: &[Vec<String>]) -> bool {
    assigned
        .iter()
        .any(|assigned| assigned.len() <= path.len() && path.starts_with(assigned))
}

pub(super) fn stmts_definitely_assign_name(stmts: &[Stmt], name: &str) -> bool {
    for stmt in stmts {
        if stmt_definitely_assigns_name(stmt, name) {
            return true;
        }
    }
    false
}

fn stmt_definitely_assigns_name(stmt: &Stmt, name: &str) -> bool {
    match stmt {
        Stmt::Assign { target, .. } => assign_target_name(target) == Some(name),
        Stmt::Begin { actions, .. } | Stmt::Module { actions, .. } => {
            stmts_definitely_assign_name(actions, name)
        }
        Stmt::If {
            branches,
            else_actions,
            ..
        } => {
            !branches.is_empty()
                && branches
                    .iter()
                    .all(|branch| stmts_definitely_assign_name(&branch.body, name))
                && else_actions
                    .as_ref()
                    .is_some_and(|actions| stmts_definitely_assign_name(actions, name))
        }
        Stmt::Case {
            alternatives,
            else_actions,
            ..
        } => {
            !alternatives.is_empty()
                && alternatives
                    .iter()
                    .all(|alternative| stmts_definitely_assign_name(&alternative.body, name))
                && else_actions
                    .as_ref()
                    .is_some_and(|actions| stmts_definitely_assign_name(actions, name))
        }
        Stmt::Labelled { action, .. } | Stmt::Handled { action, .. } => {
            stmt_definitely_assigns_name(action, name)
        }
        Stmt::Timing { body, timeout, .. } => {
            stmts_definitely_assign_name(body, name) && stmts_definitely_assign_name(timeout, name)
        }
        _ => false,
    }
}

pub(super) fn stmts_assign_name(stmts: &[Stmt], name: &str) -> bool {
    struct Visitor<'a> {
        name: &'a str,
        found: bool,
    }
    impl ir::StmtVisitor for Visitor<'_> {
        fn visit_stmt(&mut self, stmt: &Stmt) {
            if let Stmt::Assign { target, .. } = stmt {
                if assign_target_name(target) == Some(self.name) {
                    self.found = true;
                }
            }
        }
    }
    let mut visitor = Visitor { name, found: false };
    ir::walk_stmts(stmts, &mut visitor);
    visitor.found
}

pub(super) fn collect_mode_proc_types(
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

pub(super) fn collect_process_defs(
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

pub(super) fn collect_moreta_proc_defs(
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

pub(super) fn emit_struct_types(
    out: &mut String,
    modes: &ModeTable,
    ids: &[ModeId],
) -> Result<(), String> {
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

pub(super) fn expr_field_path(expr: &ir::Expr) -> Option<(String, Vec<String>)> {
    match expr {
        ir::Expr::Name { name, .. } => Some((name.clone(), Vec::new())),
        ir::Expr::Field { base, field, .. } => {
            let (root, mut path) = expr_field_path(base)?;
            path.push(field.clone());
            Some((root, path))
        }
        _ => None,
    }
}

pub(super) fn collect_struct_leaf_paths(
    id: ModeId,
    modes: &ModeTable,
    prefix: Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    for field in &modes.get(id).fields {
        let mut path = prefix.clone();
        path.push(field.name.clone());
        if let Type::Struct(nested) = field.ty {
            collect_struct_leaf_paths(nested, modes, path, out);
        } else if !matches!(
            field.ty,
            Type::Array(_) | Type::MultiArray(_) | Type::Text { .. }
        ) {
            out.push(path);
        }
    }
}

pub(super) fn llvm_type_owns(ty: LlvmType, modes: &ModeTable) -> Result<bool, String> {
    match ty {
        LlvmType::Ptr
        | LlvmType::Bits
        | LlvmType::Text { .. }
        | LlvmType::PowerSet
        | LlvmType::Association
        | LlvmType::Access { .. }
        | LlvmType::Moreta(_) => Ok(true),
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

pub(super) fn array_element_owns(element: ArrayElement, modes: &ModeTable) -> Result<bool, String> {
    match element {
        ArrayElement::Ptr | ArrayElement::Bits | ArrayElement::PowerSet => Ok(true),
        ArrayElement::Struct(id) => llvm_type_owns(LlvmType::Struct(id), modes),
        _ => Ok(false),
    }
}

pub(super) fn moreta_var_components(
    id: crate::types::MoretaId,
    modes: &ModeTable,
) -> Vec<(String, Type)> {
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

pub(super) fn emit_moreta_types(out: &mut String, modes: &ModeTable) -> Result<(), String> {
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

pub(super) fn emit_moreta_drop_functions(
    out: &mut String,
    modes: &ModeTable,
) -> Result<(), String> {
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

pub(super) fn emit_struct_drop_functions(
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

pub(super) fn emit_drop_value(
    out: &mut String,
    pointer: &str,
    ty: LlvmType,
    modes: &ModeTable,
    counter: &mut usize,
    indent: usize,
) -> Result<(), String> {
    let prefix = "  ".repeat(indent);
    match ty {
        LlvmType::Ptr | LlvmType::Bits => {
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

pub(super) fn proc_signature(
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

pub(super) fn nested_mode_type(modes: &ModeTable, name: &str) -> Option<Type> {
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

pub(super) fn resolve_mode(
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

pub(super) fn llvm_type(ty: &Type, modes: &ModeTable) -> Result<LlvmType, String> {
    match ty {
        Type::Int(_) | Type::IntLiteral | Type::Set(_) | Type::Time | Type::Duration => {
            Ok(LlvmType::I64)
        }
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
            record: access.record,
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

pub(super) fn llvm_array_element(ty: Type, _modes: &ModeTable) -> Result<ArrayElement, String> {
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

pub(super) fn array_len(low: i128, high: i128) -> usize {
    (high - low + 1).max(0) as usize
}

pub(super) fn global_name(module: usize, name: &str) -> String {
    format!("@m{module}_{}", ident(name))
}

pub(super) fn proc_name(module: usize, name: &str) -> String {
    format!("@m{module}_p_{}", ident(name))
}

pub(super) fn ident(name: &str) -> String {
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

pub(super) fn zero(ty: LlvmType) -> String {
    match ty {
        LlvmType::I1 => "false".to_owned(),
        LlvmType::I32 | LlvmType::I64 => "0".to_owned(),
        LlvmType::Double => "0.0".to_owned(),
        LlvmType::Ptr | LlvmType::Bits => "@str_empty".to_owned(),
        LlvmType::Ref => "null".to_owned(),
        LlvmType::Range { .. } => "0".to_owned(),
        LlvmType::Slice(_) => "zeroinitializer".to_owned(),
        LlvmType::Struct(_)
        | LlvmType::Text { .. }
        | LlvmType::PowerSet
        | LlvmType::Association
        | LlvmType::Access { .. }
        | LlvmType::Moreta(_)
        | LlvmType::Event => "zeroinitializer".to_owned(),
        LlvmType::Array(_, _) => "zeroinitializer".to_owned(),
        LlvmType::Buffer => "zeroinitializer".to_owned(),
    }
}
