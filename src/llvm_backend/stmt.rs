use super::*;

impl<'a> Generator<'a> {
    pub(super) fn stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        let labelled = matches!(stmt, Stmt::Labelled { .. });
        if !labelled {
            self.emit_location(stmt.span());
        }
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
                if is_owned_string(target) || self.type_owns(target)? {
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
                if is_owned_string(current) || self.type_owns(current)? {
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
                    let (next, field_ty) = self.field_pointer_checked(pointer, current, field)?;
                    pointer = next;
                    current = field_ty;
                }
                self.mark_field_defined(root, path);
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
                } else if is_owned_string(expected) || self.type_owns(expected)? {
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
                } else if is_owned_string(element_ty) || self.type_owns(element_ty)? {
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
                self.mark_defined_name(name);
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
                if is_owned_string(local.ty) {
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
                            crate::ast::AssignOp::Or => BinaryOp::Or,
                            crate::ast::AssignOp::Xor => BinaryOp::Xor,
                            crate::ast::AssignOp::And => BinaryOp::And,
                            crate::ast::AssignOp::Mod => BinaryOp::Mod,
                            crate::ast::AssignOp::Rem => BinaryOp::Rem,
                            crate::ast::AssignOp::Pow => BinaryOp::Pow,
                            crate::ast::AssignOp::Concat => {
                                if !is_owned_string(local.ty) {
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
            Stmt::AssignMany {
                targets,
                value,
                ty,
                span,
            } => {
                let value = self.expr(value)?;
                let target_ty = llvm_type(ty, self.modes)?;
                if target_ty.is_array() {
                    for target in targets {
                        if let ir::AssignTarget::Var(name) = target {
                            self.mark_defined_name(name);
                        }
                        let pointer = self.target_pointer(target)?;
                        self.copy_array_into(&pointer, target_ty, &value)?;
                    }
                    return Ok(());
                }
                if matches!(target_ty, LlvmType::Struct(_)) {
                    let value = self.convert(value, target_ty)?;
                    let source = self.struct_value_pointer(value, target_ty)?;
                    for target in targets {
                        if let ir::AssignTarget::Var(name) = target {
                            self.mark_defined_name(name);
                        }
                        let pointer = self.target_pointer(target)?;
                        self.copy_struct(&pointer, &source, target_ty)?;
                    }
                    return Ok(());
                }
                for target in targets {
                    if let ir::AssignTarget::Var(name) = target {
                        self.mark_defined_name(name);
                    }
                    let pointer = self.target_pointer(target)?;
                    match target_ty {
                        LlvmType::Ptr => {
                            self.check_bound(&value, bound_info(ty))?;
                            self.string_assign(&pointer, &value.repr);
                        }
                        LlvmType::Text { length, .. } => {
                            self.check_bound(&value, bound_info(ty))?;
                            self.text_assign(&pointer, length, &value)?;
                        }
                        LlvmType::PowerSet => {
                            self.ps_assign(&pointer, &value)?;
                        }
                        LlvmType::Association => {
                            self.assoc_assign(&pointer, &value)?;
                        }
                        LlvmType::Access { .. } => {
                            self.access_assign(&pointer, &value)?;
                        }
                        LlvmType::I1
                        | LlvmType::I32
                        | LlvmType::I64
                        | LlvmType::Double
                        | LlvmType::Range { .. }
                        | LlvmType::Ref => {
                            let converted = self.convert(
                                Value {
                                    repr: value.repr.clone(),
                                    ty: value.ty,
                                },
                                target_ty,
                            )?;
                            let converted = self.check_int_type(ty, converted)?;
                            self.inst(&format!(
                                "store {} {}, ptr {}",
                                target_ty.text(),
                                converted.repr,
                                pointer
                            ));
                        }
                        other => {
                            return Err(format!(
                                "llvm backend: multiple assignment for {} is not supported yet",
                                other.text()
                            ))
                        }
                    }
                }
                let _ = span;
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
                        if is_owned_string(ty) {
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
                self.check_procedure_post()?;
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
                span,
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
                    let key = Self::format_goto_key("if_branch", *span, Some(index));
                    let result = self.in_goto_scope(self.goto_scope(key, Vec::new()), |this| {
                        this.stmts(&branch.body)
                    });
                    self.scopes.pop();
                    result?;
                    if !self.terminated {
                        self.br(&end);
                    }
                    self.start_block(&next);
                }
                if let Some(actions) = else_actions {
                    self.scopes.push(HashMap::new());
                    let key = Self::format_goto_key("if_else", *span, None);
                    let result = self.in_goto_scope(self.goto_scope(key, Vec::new()), |this| {
                        this.stmts(actions)
                    });
                    self.scopes.pop();
                    result?;
                }
                if !self.terminated {
                    self.br(&end);
                }
                self.start_block(&end);
            }
            Stmt::Do {
                control,
                body,
                span,
            } => {
                self.do_loop(*span, control, body)?;
            }
            Stmt::Case {
                selectors,
                alternatives,
                else_actions,
                span,
                ..
            } => self.case_stmt(*span, selectors, alternatives, else_actions.as_deref())?,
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
            Stmt::Goto { label, .. } => {
                self.goto_branch(label)?;
            }
            Stmt::Labelled {
                label,
                action,
                span,
            } => {
                let goto_label = Self::goto_block_name(label);
                if !self.terminated {
                    self.br(&goto_label);
                }
                self.start_block(&goto_label);
                self.emit_location(stmt.span());
                let end = self.new_label("label_end");
                let mark = self.cleanup_mark();
                self.labels.push((label.clone(), end.clone(), mark.clone()));
                let key = Self::format_goto_key("labelled_body", *span, None);
                let scope = self.goto_scope(key, vec![GotoExitOp::Cleanup(mark.clone())]);
                let result = self.in_goto_scope(scope, |this| this.stmt(action));
                if !self.terminated {
                    self.cleanup_run(&mark);
                    self.br(&end);
                }
                self.start_block(&end);
                self.labels.pop();
                result?;
            }
            Stmt::Begin {
                declarations,
                actions,
                span,
            } => {
                let mark = self.cleanup_mark();
                self.scopes.push(HashMap::new());
                let key = Self::format_goto_key("begin", *span, None);
                let scope = self.goto_scope(key, vec![GotoExitOp::Cleanup(mark.clone())]);
                let result = self.in_goto_scope(scope, |this| {
                    this.locals(declarations)?;
                    this.stmts(actions)
                });
                if !self.terminated {
                    self.cleanup_run(&mark);
                }
                self.scopes.pop();
                result?;
            }
            Stmt::Empty { .. } => {}
            Stmt::Module {
                declarations,
                actions,
                span,
                ..
            } => {
                // Nested modules export their declarations into the enclosing
                // reach. Keep them in the current scope so sibling SEIZEs and
                // later actions can resolve them.
                self.locals(declarations)?;
                let key = Self::format_goto_key("module", *span, None);
                let result = self
                    .in_goto_scope(self.goto_scope(key, Vec::new()), |this| this.stmts(actions));
                result?;
            }
            Stmt::Timing {
                duration,
                absolute,
                delay,
                body,
                timeout,
                span,
            } => {
                self.timing_stmt(*span, duration, *absolute, *delay, body, timeout)?;
            }
            Stmt::IntTime { time, outputs, .. } => {
                let value = self.expr(time)?;
                let value = self.convert(value, LlvmType::I64)?.repr;
                let start = 6usize.saturating_sub(outputs.len());
                for (offset, target) in outputs.iter().enumerate() {
                    let pointer = self.target_pointer(target)?;
                    let component = self.temp("inttime_component");
                    self.inst(&format!(
                        "{} = call i64 @z_inttime_component(i64 {}, i64 {})",
                        component,
                        value,
                        start + offset
                    ));
                    self.inst(&format!("store i64 {}, ptr {}", component, pointer));
                }
            }
            Stmt::Cycle {
                duration,
                body,
                span,
            } => {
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
                let key = Self::format_goto_key("cycle", *span, None);
                let scope = self.goto_scope(key, vec![GotoExitOp::Cleanup(mark.clone())]);
                let result = self.in_goto_scope(scope, |this| this.stmts(body));
                if !self.terminated {
                    self.inst(&format!("call void @z_sleep_ms(i64 {})", duration));
                    self.cleanup_run(&mark);
                    self.br(&start);
                }
                self.break_labels.pop();
                self.start_block(&end);
                result?;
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
                span,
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
                    self.inst("call i64 @z_timeout_expire()");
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
                    let key = Self::format_goto_key("receive_else", *span, None);
                    let actions = else_actions.as_ref().expect("else actions");
                    let result = self.in_goto_scope(self.goto_scope(key, Vec::new()), |this| {
                        this.stmts(actions)
                    });
                    result?;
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
                            LlvmType::Ptr | LlvmType::Bits => {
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
                        self.scopes
                            .last_mut()
                            .expect("scope")
                            .insert(binding.clone(), Local::new(local, ty));
                    }
                    let key = Self::format_goto_key("receive_alt", alternative.span, Some(index));
                    let result = self.in_goto_scope(self.goto_scope(key, Vec::new()), |this| {
                        this.stmts(&alternative.actions)
                    });
                    self.scopes.pop();
                    result?;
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
                self.inst("call i64 @z_timeout_expire()");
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
                self.inst("call i64 @z_timeout_expire()");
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
                    let key = Self::format_goto_key("delay_alt", alternative.span, Some(index));
                    let result = self.in_goto_scope(self.goto_scope(key, Vec::new()), |this| {
                        this.stmts(&alternative.actions)
                    });
                    result?;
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
                self.handled(key, std::slice::from_ref(action.as_ref()), true)?;
            }
        }
        Ok(())
    }
}
