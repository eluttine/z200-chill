use super::*;

impl<'a> Generator<'a> {
    pub(super) fn commit_moreta_components(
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
            if is_owned_string(ty) {
                self.string_assign(&field, &loaded);
            } else {
                self.inst(&format!("store {} {}, ptr {}", ty.text(), loaded, field));
            }
        }
        Ok(())
    }
    pub(super) fn reload_moreta_components(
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
            if is_owned_string(ty) {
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
    pub(super) fn moreta_method(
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
                self.scopes
                    .last_mut()
                    .expect("scope")
                    .insert(component_name.clone(), Local::new(field.clone(), ty));
                continue;
            }
            let symbol = self.temp(&format!("{}_value", ident(component_name)));
            self.inst(&format!("{} = alloca {}", symbol, ty.text()));
            if is_owned_string(ty) {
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
            self.scopes
                .last_mut()
                .expect("scope")
                .insert(component_name.clone(), Local::new(symbol, ty));
        }
        self.prepare_goto_labels(body.as_slice(), Vec::new())?;
        self.stmts(body.as_slice())?;
        if !self.terminated {
            self.check_procedure_post()?;
            self.cleanup_run(&cleanup);
            self.br(&self.return_label.clone());
        }
        self.procedure_post = None;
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
            if is_owned_string(ty) {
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
            return_text,
            symbol,
            params,
            self.take_body()
        ))
    }
    pub(super) fn call_moreta_constructor(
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
    pub(super) fn refresh_self_components(&mut self) -> Result<(), String> {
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
            if is_owned_string(ty) {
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
    pub(super) fn check_moreta_invariants(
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
                    self.scopes
                        .last_mut()
                        .expect("scope")
                        .insert(name.clone(), Local::new(field, ty));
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
    pub(super) fn call_moreta_constructor_ir(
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
    pub(super) fn initialize_moreta(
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
            self.scopes
                .last_mut()
                .expect("scope")
                .insert(name.clone(), Local::new(field.clone(), ty));
            let Some(ast_expr) = self.moreta_inits.get(&(id, name.clone())).cloned() else {
                continue;
            };
            let expr = self
                .lowered
                .exprs
                .get(ast_expr.span())
                .ok_or_else(|| "llvm backend: missing component initializer".to_owned())?;
            match ty {
                LlvmType::Ptr | LlvmType::Bits => {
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
}
