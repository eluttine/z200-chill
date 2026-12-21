use super::*;

impl<'a> Generator<'a> {
    pub(super) fn expr(&mut self, expr: &ir::Expr) -> Result<Value, String> {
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
                    "{} = call ptr @z_bits_literal(i64 {}, ptr {})",
                    tmp,
                    value.len(),
                    name
                ));
                Ok(self.own_bits(tmp))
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
                        let tmp = self.temp("bits_not");
                        self.inst(&format!(
                            "{} = call ptr @z_bits_not(ptr {})",
                            tmp, operand.repr
                        ));
                        Ok(self.own_bits(tmp))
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
                if let Some((root, path)) = assign_target_path(target) {
                    if path.is_empty() {
                        self.mark_defined_name(&root);
                    } else {
                        self.mark_field_defined(&root, &path);
                    }
                }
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
                let slot = self.temp("struct_literal");
                self.inst(&format!("{} = alloca {}", slot, struct_ty.text()));
                self.inst(&format!(
                    "store {} zeroinitializer, ptr {}",
                    struct_ty.text(),
                    slot
                ));
                for (names, value) in values {
                    let Some(first) = names.first() else {
                        return Err("llvm backend: structure literal entry has no field".to_owned());
                    };
                    let field = fields
                        .iter()
                        .find(|field| &field.name == first)
                        .ok_or_else(|| {
                            format!("llvm backend: unknown field `{first}` in structure literal")
                        })?;
                    let value = self.expr(value)?;
                    let value = self.convert(value, llvm_type(&field.ty, self.modes)?)?;
                    for name in names {
                        let (pointer, field_ty) =
                            self.field_pointer_from(slot.clone(), struct_ty, name)?;
                        match field_ty {
                            LlvmType::Ptr | LlvmType::Bits => {
                                self.string_assign(&pointer, &value.repr);
                            }
                            LlvmType::Struct(_) => {
                                let source = self.struct_value_pointer(value.clone(), field_ty)?;
                                self.copy_struct(&pointer, &source, field_ty)?;
                            }
                            LlvmType::PowerSet => {
                                self.ps_assign(&pointer, &value)?;
                            }
                            _ => {
                                self.inst(&format!(
                                    "store {} {}, ptr {}",
                                    field_ty.text(),
                                    value.repr,
                                    pointer
                                ));
                            }
                        }
                    }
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
            ir::Expr::Builtin {
                builtin, args, ty, ..
            } => self.builtin(*builtin, args, *ty),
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
                priority,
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
                    let priority = match priority {
                        Some(priority) => {
                            let value = self.expr(priority)?;
                            let value = self.convert(value, LlvmType::I64)?;
                            value.repr
                        }
                        None => "0".to_owned(),
                    };
                    let task = self.temp("task_worker");
                    self.inst(&format!(
                        "{} = call ptr @z_task_for(ptr {})",
                        task, object_pointer
                    ));
                    self.inst(&format!(
                        "call void @z_task_enqueue_priority(ptr {}, ptr {}, ptr {}, i64 {}, i64 {})",
                        task, sig.symbol, env, size, priority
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
                self.inst(&format!("{} = call ptr @z_this_process()", current));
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
                    self.check_allocation(&object, "allocation failed");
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
                self.check_allocation(&object, "allocation failed");
                if let Some(value) = value {
                    match target {
                        LlvmType::Ptr | LlvmType::Bits => {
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
                modify_params,
                ..
            } => {
                use crate::builtins::AssociationOp;
                let (target, target_ty) = self.association_target(first, first_ref)?;
                let wants_text = matches!(target_ty, LlvmType::Text { .. });
                let (low, high, indexed, record) = match target_ty {
                    LlvmType::Access {
                        low,
                        high,
                        indexed,
                        record,
                    } => (low, high, indexed, record),
                    LlvmType::Text {
                        low, high, indexed, ..
                    } => (
                        low,
                        high,
                        indexed,
                        crate::types::AccessRecord::Scalar(crate::types::Scalar::String),
                    ),
                    _ => (
                        0,
                        0,
                        false,
                        crate::types::AccessRecord::Scalar(crate::types::Scalar::String),
                    ),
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
                        let explicit_usage = if usage.is_some() { 1 } else { 0 };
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
                            "z_connect_text_ex"
                        } else {
                            "z_connect_access_ex"
                        };
                        self.inst(&format!(
                            "call void @{}(ptr {}, ptr {}, i32 {}, i32 {}, i32 {}, i32 {}, i64 {}, i64 {}, i64 {}, i32 {})",
                            function,
                            target,
                            association.symbol,
                            usage,
                            where_value,
                            if indexed { 1 } else { 0 },
                            has_index,
                            index_value,
                            low,
                            high,
                            explicit_usage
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
                        if record.is_line_string() {
                            let result = self.temp("record");
                            self.inst(&format!(
                                "{} = call ptr @z_read_record(ptr {}, i32 {}, i64 {}, i64 {}, i64 {})",
                                result, target, has_index, index_value, low, high
                            ));
                            if let Some(destination) = second {
                                self.mark_defined_name(destination);
                                let destination = self.location(destination)?;
                                self.string_assign(&destination.symbol, &result);
                            } else {
                                return Ok(Value {
                                    repr: result,
                                    ty: LlvmType::Ptr,
                                });
                            }
                        } else if crate::modes::access_record_byte_copyable(record, self.modes) {
                            let record_ty = record.to_type();
                            let llvm_ty = llvm_type(&record_ty, self.modes)?;
                            let size = crate::modes::layout_type_size(record_ty, self.modes)
                                .ok_or_else(|| {
                                    "llvm backend: unsupported record mode size".to_owned()
                                })?;
                            let buffer = self.temp("record_buffer");
                            self.inst(&format!("{} = alloca [{} x i8], align 8", buffer, size));
                            self.inst(&format!(
                                "store [{} x i8] zeroinitializer, ptr {}",
                                size, buffer
                            ));
                            let read = self.temp("record_read");
                            self.inst(&format!(
                                "{} = call i32 @z_read_record_hex(ptr {}, i32 {}, i64 {}, i64 {}, i64 {}, ptr {}, i64 {})",
                                read, target, has_index, index_value, low, high, buffer, size
                            ));
                            let loaded = self.temp("record_value");
                            self.inst(&format!(
                                "{} = load {}, ptr {}",
                                loaded,
                                llvm_ty.text(),
                                buffer
                            ));
                            if let Some(destination) = second {
                                self.mark_defined_name(destination);
                                let destination = self.location(destination)?;
                                let value = Value {
                                    repr: loaded,
                                    ty: llvm_ty,
                                };
                                let value = if destination.ty == llvm_ty {
                                    value
                                } else {
                                    self.convert(value, destination.ty)?
                                };
                                match destination.ty {
                                    LlvmType::Ptr | LlvmType::Bits => {
                                        self.string_assign(&destination.symbol, &value.repr);
                                    }
                                    LlvmType::PowerSet => {
                                        self.ps_assign(&destination.symbol, &value)?;
                                    }
                                    LlvmType::Struct(_) if self.type_owns(destination.ty)? => {
                                        let source =
                                            self.struct_value_pointer(value, destination.ty)?;
                                        self.copy_struct(
                                            &destination.symbol,
                                            &source,
                                            destination.ty,
                                        )?;
                                    }
                                    LlvmType::Array(element, _)
                                        if self.array_element_owns(element)? =>
                                    {
                                        let source = self.temp("record_array_value");
                                        self.inst(&format!(
                                            "{} = alloca {}",
                                            source,
                                            destination.ty.text()
                                        ));
                                        self.inst(&format!(
                                            "store {} {}, ptr {}",
                                            destination.ty.text(),
                                            value.repr,
                                            source
                                        ));
                                        self.copy_value_at(
                                            &destination.symbol,
                                            &source,
                                            destination.ty,
                                        )?;
                                    }
                                    _ => {
                                        self.inst(&format!(
                                            "store {} {}, ptr {}",
                                            destination.ty.text(),
                                            value.repr,
                                            destination.symbol
                                        ));
                                    }
                                }
                            } else if llvm_ty.is_array() {
                                let temp = self.temp("record_array_value");
                                self.inst(&format!("{} = alloca {}", temp, llvm_ty.text()));
                                self.inst(&format!(
                                    "store {} {}, ptr {}",
                                    llvm_ty.text(),
                                    loaded,
                                    temp
                                ));
                                return Ok(Value {
                                    repr: temp,
                                    ty: llvm_ty,
                                });
                            } else {
                                return Ok(Value {
                                    repr: loaded,
                                    ty: llvm_ty,
                                });
                            }
                        } else {
                            let record_ty = record.to_type();
                            let llvm_ty = llvm_type(&record_ty, self.modes)?;
                            let len_slot = self.temp("record_len");
                            self.inst(&format!("{} = alloca i64", len_slot));
                            let bytes = self.temp("record_bytes");
                            self.inst(&format!(
                                "{} = call ptr @z_read_record_bytes(ptr {}, i32 {}, i64 {}, i64 {}, i64 {}, ptr {})",
                                bytes, target, has_index, index_value, low, high, len_slot
                            ));
                            let len = self.temp("record_bytes_len");
                            self.inst(&format!("{} = load i64, ptr {}", len, len_slot));
                            let reader = self.temp("record_reader");
                            self.inst(&format!("{} = alloca %ZRecordReader, align 8", reader));
                            self.inst(&format!(
                                "call void @z_record_reader_init(ptr {}, ptr {}, i64 {})",
                                reader, bytes, len
                            ));
                            if let Some(destination) = second {
                                self.mark_defined_name(destination);
                                let destination = self.location(destination)?;
                                self.record_extended_decode(
                                    &reader,
                                    &destination.symbol,
                                    destination.ty,
                                    record_ty,
                                )?;
                                self.inst(&format!(
                                    "call void @z_record_bytes_release(ptr {})",
                                    bytes
                                ));
                            } else {
                                let temp = self.temp("record_value_slot");
                                self.inst(&format!("{} = alloca {}", temp, llvm_ty.text()));
                                self.inst(&format!(
                                    "store {} zeroinitializer, ptr {}",
                                    llvm_ty.text(),
                                    temp
                                ));
                                self.record_extended_decode(&reader, &temp, llvm_ty, record_ty)?;
                                self.inst(&format!(
                                    "call void @z_record_bytes_release(ptr {})",
                                    bytes
                                ));
                                if llvm_ty.is_array() || llvm_ty == LlvmType::PowerSet {
                                    return Ok(Value {
                                        repr: temp,
                                        ty: llvm_ty,
                                    });
                                }
                                let loaded = self.temp("record_value");
                                self.inst(&format!(
                                    "{} = load {}, ptr {}",
                                    loaded,
                                    llvm_ty.text(),
                                    temp
                                ));
                                return Ok(Value {
                                    repr: loaded,
                                    ty: llvm_ty,
                                });
                            }
                        }
                    }
                    AssociationOp::WriteRecord => {
                        let record_expr = value.as_ref().ok_or_else(|| {
                            "llvm backend: WRITERECORD requires a record".to_owned()
                        })?;
                        if record.is_line_string() {
                            let record = self.expr(record_expr)?;
                            self.inst(&format!(
                                "call void @z_write_record(ptr {}, i32 {}, i64 {}, ptr {}, i64 {}, i64 {})",
                                target, has_index, index_value, record.repr, low, high
                            ));
                        } else if crate::modes::access_record_byte_copyable(record, self.modes) {
                            let record_ty = record.to_type();
                            let llvm_ty = llvm_type(&record_ty, self.modes)?;
                            let size = crate::modes::layout_type_size(record_ty, self.modes)
                                .ok_or_else(|| {
                                    "llvm backend: unsupported record mode size".to_owned()
                                })?;
                            let value = self.expr(record_expr)?;
                            let value = self.convert(value, llvm_ty)?;
                            let slot = if llvm_ty.is_array() {
                                value.repr
                            } else {
                                let slot = self.temp("record_slot");
                                self.inst(&format!("{} = alloca {}", slot, llvm_ty.text()));
                                self.inst(&format!(
                                    "store {} {}, ptr {}",
                                    llvm_ty.text(),
                                    value.repr,
                                    slot
                                ));
                                slot
                            };
                            self.inst(&format!(
                                "call void @z_write_record_hex(ptr {}, i32 {}, i64 {}, ptr {}, i64 {}, i64 {}, i64 {})",
                                target, has_index, index_value, slot, size, low, high
                            ));
                        } else {
                            let record_ty = record.to_type();
                            let llvm_ty = llvm_type(&record_ty, self.modes)?;
                            let buffer = self.temp("record_write_buffer");
                            self.inst(&format!("{} = alloca %ZRecordBuffer, align 8", buffer));
                            self.inst(&format!("call void @z_record_buffer_init(ptr {})", buffer));
                            let value = self.expr(record_expr)?;
                            let value = self.convert(value, llvm_ty)?;
                            let slot = if llvm_ty.is_array() || llvm_ty == LlvmType::PowerSet {
                                value.repr
                            } else {
                                let slot = self.temp("record_slot");
                                self.inst(&format!("{} = alloca {}", slot, llvm_ty.text()));
                                self.inst(&format!(
                                    "store {} {}, ptr {}",
                                    llvm_ty.text(),
                                    value.repr,
                                    slot
                                ));
                                slot
                            };
                            self.record_extended_encode(&slot, llvm_ty, record_ty, &buffer)?;
                            self.inst(&format!(
                                "call void @z_write_record_buffer(ptr {}, i32 {}, i64 {}, ptr {}, i64 {}, i64 {})",
                                target, has_index, index_value, buffer, low, high
                            ));
                            self.inst(&format!("call void @z_record_buffer_free(ptr {})", buffer));
                        }
                    }
                    AssociationOp::Modify => {
                        let mut invalid = false;
                        for parameter in modify_params {
                            match parameter.ty() {
                                Some(Type::Set(_)) => {
                                    let value = self.expr(parameter)?;
                                    let value = self.convert(value, LlvmType::I64)?;
                                    self.inst(&format!(
                                        "call void @z_modify_association_usage(ptr {}, i64 {})",
                                        target, value.repr
                                    ));
                                }
                                Some(
                                    Type::String
                                    | Type::BoundedString { .. }
                                    | Type::WString
                                    | Type::WBoundedString { .. },
                                ) => {
                                    let value = self.expr(parameter)?;
                                    self.inst(&format!(
                                        "call void @z_modify_association_chars(ptr {}, ptr {})",
                                        target, value.repr
                                    ));
                                }
                                _ => {
                                    invalid = true;
                                    break;
                                }
                            }
                        }
                        if invalid {
                            let code = self.string_constant("MODIFYFAIL");
                            let message =
                                self.string_constant("association properties cannot be modified");
                            self.inst(&format!("call void @z_fail(ptr {}, ptr {})", code, message));
                            self.inst("unreachable");
                            let after = self.new_label("modify_after");
                            self.start_block(&after);
                        }
                    }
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
                                LlvmType::Ptr | LlvmType::Bits => {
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
}
