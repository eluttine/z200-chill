use super::*;

impl<'a> Interpreter<'a> {
    fn dynamic_mode_bound(
        &mut self,
        origin: Type,
        bound: &ir::Node,
        span: Span,
    ) -> Result<i128, Error> {
        let raw = self.eval_ir(bound)?;
        let (value, _) = self.expect_int(raw, bound.span())?;
        match origin {
            Type::Array(array) => {
                if value < array.low || value > array.high {
                    return Err(Error::exception(
                        "RANGEFAIL",
                        span,
                        format!(
                            "RANGEFAIL: array mode bound {value} is outside {}:{}",
                            array.low, array.high
                        ),
                    ));
                }
            }
            Type::BoundedString { length, .. } | Type::WBoundedString { length, .. } => {
                if value < 0 || value > length as i128 {
                    return Err(Error::exception(
                        "RANGEFAIL",
                        span,
                        format!("RANGEFAIL: string mode length {value} is outside 0:{length}"),
                    ));
                }
            }
            Type::BoundedBits { length, .. } => {
                if value < 0 || value > length as i128 {
                    return Err(Error::exception(
                        "RANGEFAIL",
                        span,
                        format!("RANGEFAIL: string mode length {value} is outside 0:{length}"),
                    ));
                }
            }
            Type::String | Type::WString | Type::Bits => {
                if value < 0 {
                    return Err(Error::exception(
                        "RANGEFAIL",
                        span,
                        format!("RANGEFAIL: string mode length {value} is negative"),
                    ));
                }
            }
            other => {
                return Err(Error::coded(
                    "E0507",
                    span,
                    format!("mode `{}` is not parameterizable", other.describe()),
                ))
            }
        }
        Ok(value)
    }

    fn variant_selected_types(
        &mut self,
        id: crate::types::ModeId,
        bounds: &[ir::Node],
        span: Span,
    ) -> Result<Vec<Type>, Error> {
        let variant = self
            .modes
            .get(id)
            .variant
            .clone()
            .ok_or_else(|| Error::coded("E0500", span, "internal: missing variant mode"))?;
        let tagless = variant.tag_fields.is_empty();
        let expected_count = variant.parameter_count().ok_or_else(|| {
            Error::coded(
                "E0404",
                span,
                "variant structure mode is not parameterizable",
            )
        })?;
        if expected_count != bounds.len() {
            return Err(Error::coded(
                "E0404",
                span,
                format!(
                    "variant structure mode expects {expected_count} value(s), found {}",
                    bounds.len()
                ),
            ));
        }
        let mut tag_values = Vec::with_capacity(bounds.len());
        if tagless {
            for bound in bounds {
                tag_values.push(self.eval_ir(bound)?);
            }
        } else {
            for (bound, tag) in bounds.iter().zip(&variant.tag_fields) {
                let value = self.eval_ir(bound)?;
                let value = self.convert(value, tag.ty, bound.span())?;
                tag_values.push(value);
            }
        }
        let mut cursor = 0usize;
        let mut selected = Vec::new();
        for item in &variant.items {
            match item {
                crate::modes::VariantItem::Fixed(info) => selected.push(info.ty),
                crate::modes::VariantItem::Variant(index) => {
                    let occurrence = &variant.occurrences[*index];
                    let mut chosen = None;
                    if occurrence.tags.is_empty() {
                        let count = occurrence
                            .alternatives
                            .first()
                            .map(|alternative| alternative.labels.len())
                            .unwrap_or(0);
                        let values = &tag_values[cursor..cursor + count];
                        cursor += count;
                        for alternative in &occurrence.alternatives {
                            if alternative.labels.len() != count {
                                continue;
                            }
                            let matches = alternative.labels.iter().zip(values.iter()).all(
                                |(labels, value)| {
                                    labels
                                        .iter()
                                        .any(|label| variant_label_matches(*label, value))
                                },
                            );
                            if matches {
                                chosen = Some(&alternative.fields);
                                break;
                            }
                        }
                    } else {
                        for alternative in &occurrence.alternatives {
                            if alternative.labels.len() != occurrence.tags.len() {
                                continue;
                            }
                            let mut matches = true;
                            for (position, tag_name) in occurrence.tags.iter().enumerate() {
                                let Some(tag_index) = variant
                                    .tag_fields
                                    .iter()
                                    .position(|field| &field.name == tag_name)
                                else {
                                    matches = false;
                                    break;
                                };
                                let value = &tag_values[tag_index];
                                if !alternative.labels[position]
                                    .iter()
                                    .any(|label| variant_label_matches(*label, value))
                                {
                                    matches = false;
                                    break;
                                }
                            }
                            if matches {
                                chosen = Some(&alternative.fields);
                                break;
                            }
                        }
                    }
                    if chosen.is_none() && occurrence.else_present {
                        chosen = Some(&occurrence.else_fields);
                    }
                    let Some(fields) = chosen else {
                        return Err(Error::exception(
                            "TAGFAIL",
                            span,
                            format!(
                                "TAGFAIL: no variant alternative matches in `{}`",
                                self.modes.get(id).name
                            ),
                        ));
                    };
                    selected.extend(fields.iter().map(|field| field.ty));
                }
            }
        }
        Ok(selected)
    }

    fn check_variant_field_present(
        &self,
        value: &Value,
        ty: Type,
        field: &str,
        span: Span,
    ) -> Result<(), Error> {
        let Type::Struct(id) = ty else {
            return Ok(());
        };
        let Some(variant) = self.modes.get(id).variant.as_ref() else {
            return Ok(());
        };
        let Some(requirement) = variant.field_requirement(field) else {
            return Ok(());
        };
        let Value::Struct(fields) = value else {
            return Ok(());
        };
        let occurrence = &variant.occurrences[requirement.occurrence];
        if occurrence.tags.is_empty() {
            return Ok(());
        }
        let mut tag_values = Vec::with_capacity(variant.tag_fields.len());
        for tag in &variant.tag_fields {
            let Some((_, tag_value)) = fields.iter().find(|(name, _)| name == &tag.name) else {
                return Err(Error::exception(
                    "TAGFAIL",
                    span,
                    format!("TAGFAIL: tag field `{}` is missing", tag.name),
                ));
            };
            if matches!(tag_value, Value::Undefined) {
                return Err(Error::exception(
                    "TAGFAIL",
                    span,
                    format!("TAGFAIL: tag field `{}` is undefined", tag.name),
                ));
            }
            tag_values.push(tag_value);
        }
        let mut selected = None;
        for (index, alternative) in occurrence.alternatives.iter().enumerate() {
            if alternative.labels.len() != occurrence.tags.len() {
                continue;
            }
            let mut matches = true;
            for (position, tag_name) in occurrence.tags.iter().enumerate() {
                let Some(tag_index) = variant
                    .tag_fields
                    .iter()
                    .position(|field| &field.name == tag_name)
                else {
                    matches = false;
                    break;
                };
                if !alternative.labels[position]
                    .iter()
                    .any(|label| variant_label_matches(*label, tag_values[tag_index]))
                {
                    matches = false;
                    break;
                }
            }
            if matches {
                selected = Some(index);
                break;
            }
        }
        let present = if requirement.is_else {
            occurrence.else_present && selected.is_none()
        } else {
            selected == requirement.alternative
        };
        if present {
            Ok(())
        } else {
            Err(Error::exception(
                "TAGFAIL",
                span,
                format!("TAGFAIL: variant field `{field}` is not active"),
            ))
        }
    }

    pub(super) fn check_variant_path_present(
        &self,
        value: &Value,
        ty: Type,
        path: &[String],
        span: Span,
    ) -> Result<(), Error> {
        let mut current_value = value.clone();
        let mut current_ty = ty;
        for field in path {
            self.check_variant_field_present(&current_value, current_ty, field, span)?;
            let Type::Struct(id) = current_ty else {
                break;
            };
            let Some(info) = self
                .modes
                .get(id)
                .fields
                .iter()
                .find(|info| &info.name == field)
            else {
                break;
            };
            current_ty = info.ty;
            if let Value::Struct(fields) = &current_value {
                current_value = fields
                    .iter()
                    .find(|(name, _)| name == field)
                    .map(|(_, value)| value.clone())
                    .unwrap_or(Value::Undefined);
            } else {
                break;
            }
        }
        Ok(())
    }

    pub(super) fn eval_ir(&mut self, expr: &ir::Expr) -> Result<Value, Error> {
        match expr {
            ir::Expr::Integer {
                value, ty, span, ..
            } => self.make_int(*value, type_kind(*ty), *span),
            ir::Expr::Float { value, .. } => Ok(Value::Float(*value)),
            ir::Expr::SetValue { value, .. } => Ok(Value::Set(*value)),
            ir::Expr::FloatConversion { arg, span, .. } => {
                let value = self.eval_ir(arg)?;
                match value {
                    Value::Float(value) => Ok(Value::Float(value)),
                    Value::Int { value, .. } => Ok(Value::Float(value as f64)),
                    _ => Err(Error::coded(
                        "E0507",
                        *span,
                        "conversion to FLOAT requires a numeric value",
                    )),
                }
            }
            ir::Expr::Bool { value, .. } => Ok(Value::Bool(*value)),
            ir::Expr::Char { value, .. } => Ok(Value::Char(*value)),
            ir::Expr::String { value, .. } => Ok(Value::String(value.clone())),
            ir::Expr::Bits { value, .. } => Ok(Value::Bits(value.clone())),
            ir::Expr::ModeValue { span, .. } => Err(Error::coded(
                "E0507",
                *span,
                "a mode name cannot be used as a value",
            )),
            ir::Expr::ModeArgument { span, .. } => Err(Error::coded(
                "E0507",
                *span,
                "a mode argument cannot be used as a value",
            )),
            ir::Expr::Null { .. } => Ok(Value::Ref(None)),
            ir::Expr::This { span, .. } => {
                if self.process_id == usize::MAX || self.is_task_process {
                    return Err(Error::exception(
                        "THIS_FAIL",
                        *span,
                        "THIS_FAIL: THIS cannot be evaluated outside a process or in a task location",
                    ));
                }
                Ok(Value::Instance(self.process_id))
            }
            ir::Expr::Start {
                process,
                args,
                passing,
                targets,
                span,
                ..
            } => {
                let Some(process_ref) = self.lookup_process(process) else {
                    return Err(Error::coded(
                        "E0505",
                        *span,
                        format!("unknown process `{process}`"),
                    ));
                };
                let call_args = self.prepare_call_args(args, passing, targets, *span)?;
                self.spawn_process(process_ref, call_args, *span)
                    .map(Value::Instance)
            }
            ir::Expr::SelfValue { span, .. } => {
                let Some(id) = self.self_modes.last().copied() else {
                    return Err(Error::coded(
                        "E0500",
                        *span,
                        "SELF is only valid inside a module-mode component",
                    ));
                };
                self.current_self_value(id, *span)
            }
            ir::Expr::SelfField {
                component,
                path,
                span,
                ..
            } => {
                let value = self.read_var(component, *span)?;
                read_path(value, path, *span)
            }
            ir::Expr::AddressOf { target, span, .. } => {
                let slot = self.slot_for_target(target, *span)?;
                Ok(Value::Ref(Some(self.intern_slot(slot))))
            }
            ir::Expr::DerefIndex {
                reference,
                indices,
                array,
                ty,
                span,
            } => {
                let slot = self.eval_reference(reference, *span)?;
                let value = self.read_slot(&slot, *span)?;
                let mut index_values = Vec::with_capacity(indices.len());
                for index in indices {
                    let index_value = self.eval_ir(index)?;
                    let (index, _) = self.expect_int(index_value, index.span())?;
                    index_values.push(index);
                }
                let offset = array_offset(*array, &index_values, *span)?;
                let value = read_array_at(value, offset, *span)?;
                if self.slot_ty(&slot) == *ty {
                    Ok(value)
                } else {
                    self.convert(value, *ty, *span)
                }
            }
            ir::Expr::Deref { base, ty, span, .. } => {
                let slot = self.eval_reference(base, *span)?;
                let cell_ty = self.slot_ty(&slot);
                let value = self.read_slot(&slot, *span)?;
                if cell_ty != *ty {
                    return Err(Error::coded(
                        "E0507",
                        *span,
                        "reference mode does not match the referenced location",
                    ));
                }
                if matches!(value, Value::Undefined) {
                    return Err(Error::coded("E0504", *span, "use of undefined value"));
                }
                self.convert(value, *ty, *span)
            }
            ir::Expr::Allocate {
                mode,
                value,
                constructor_args,
                span,
                ..
            } => {
                let value = if let Some(args) = constructor_args {
                    let mut values = Vec::with_capacity(args.len());
                    for arg in args {
                        values.push(self.eval_ir(arg)?);
                    }
                    let Type::Moreta(id) = mode else {
                        return Err(Error::coded(
                            "E0500",
                            *span,
                            "constructor arguments require a module mode",
                        ));
                    };
                    self.create_moreta_object_with_args(*id, values, *span)?
                } else {
                    match value {
                        Some(value) => {
                            let value = self.eval_ir(value)?;
                            self.convert(value, *mode, *span)?
                        }
                        None => default_value(&self.modes, *mode),
                    }
                };
                let cell = Rc::new(RefCell::new(Var::new(*mode, value)));
                if let Type::Moreta(id) = mode {
                    if self.modes.get_moreta(*id).kind == crate::ast::MoretaKind::Task {
                        self.start_task_worker(Rc::clone(&cell), *span)?;
                    }
                }
                Ok(Value::Ref(Some(self.intern_ref(cell, true))))
            }
            ir::Expr::Name { name, span, .. } => self.read_var(name, *span),
            ir::Expr::Builtin {
                builtin,
                args,
                ty,
                span,
            } => {
                let mut values = Vec::with_capacity(args.len());
                if !matches!(
                    builtin,
                    crate::builtins::Builtin::Size
                        | crate::builtins::Builtin::Upper
                        | crate::builtins::Builtin::Lower
                        | crate::builtins::Builtin::Length
                        | crate::builtins::Builtin::Eoln
                ) {
                    for arg in args {
                        values.push(self.eval_ir(arg)?);
                    }
                }
                match builtin {
                    crate::builtins::Builtin::Write => {
                        if let Some(value) = values.first() {
                            let Value::String(text) = value else {
                                return Err(Error::coded("E0507", *span, "WRITE requires CHARS"));
                            };
                            print!("{text}");
                            use std::io::Write as _;
                            std::io::stdout()
                                .flush()
                                .map_err(|error| Error::coded("E0500", *span, error.to_string()))?;
                        }
                        Ok(Value::Undefined)
                    }
                    crate::builtins::Builtin::WriteLine => {
                        if let Some(value) = values.first() {
                            let Value::String(text) = value else {
                                return Err(Error::coded(
                                    "E0507",
                                    *span,
                                    "WRITELINE requires CHARS",
                                ));
                            };
                            println!("{text}");
                        } else {
                            println!();
                        }
                        Ok(Value::Undefined)
                    }
                    crate::builtins::Builtin::AbsoluteTime => {
                        if values.is_empty() {
                            return Ok(Value::Time(unix_time_ms()));
                        }
                        if values.len() != 6 {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "ABSTIME currently supports zero or six arguments",
                            ));
                        }
                        let mut parts = [0i128; 6];
                        for (index, value) in values.into_iter().enumerate() {
                            let (part, _) = self.expect_int(value, *span)?;
                            parts[index] = part;
                        }
                        let days =
                            days_from_civil(parts[0] as i32, parts[1] as u32, parts[2] as u32);
                        let seconds = days * 86_400 + parts[3] * 3_600 + parts[4] * 60 + parts[5];
                        Ok(Value::Time(seconds * 1_000))
                    }
                    crate::builtins::Builtin::Duration(unit) => {
                        let Some(value) = values.first() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "duration built-in requires an argument",
                            ));
                        };
                        let (value, _) = self.expect_int(value.clone(), *span)?;
                        let multiplier = match unit {
                            crate::builtins::DurationUnit::Milliseconds => 1,
                            crate::builtins::DurationUnit::Seconds => 1_000,
                            crate::builtins::DurationUnit::Minutes => 60_000,
                            crate::builtins::DurationUnit::Hours => 3_600_000,
                            crate::builtins::DurationUnit::Days => 86_400_000,
                        };
                        let milliseconds = value.checked_mul(multiplier).ok_or_else(|| {
                            Error::coded("E0502", *span, "duration value overflow")
                        })?;
                        Ok(Value::Duration(milliseconds))
                    }
                    crate::builtins::Builtin::Abs => {
                        let Some(value) = values.into_iter().next() else {
                            return Err(Error::coded("E0507", *span, "ABS requires an argument"));
                        };
                        match value {
                            Value::Int { value, kind } => {
                                let value = value.checked_abs().ok_or_else(|| {
                                    Error::exception("OVERFLOW", *span, "OVERFLOW: ABS")
                                })?;
                                Ok(Value::Int { value, kind })
                            }
                            Value::Float(value) => Ok(Value::Float(value.abs())),
                            _ => Err(Error::coded("E0507", *span, "ABS requires a numeric value")),
                        }
                    }
                    crate::builtins::Builtin::Pred | crate::builtins::Builtin::Succ => {
                        let Some(value) = values.into_iter().next() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "PRED/SUCC require an argument",
                            ));
                        };
                        let delta: i128 = if matches!(builtin, crate::builtins::Builtin::Pred) {
                            -1
                        } else {
                            1
                        };
                        match value {
                            Value::Int { value, kind } => {
                                let value = value.checked_add(delta).ok_or_else(|| {
                                    Error::exception("OVERFLOW", *span, "OVERFLOW: PRED/SUCC")
                                })?;
                                Ok(Value::Int { value, kind })
                            }
                            Value::Char(value) => {
                                let code = value as i128 + delta;
                                let value = u32::try_from(code)
                                    .ok()
                                    .and_then(char::from_u32)
                                    .ok_or_else(|| {
                                        Error::exception("RANGEFAIL", *span, "RANGEFAIL: PRED/SUCC")
                                    })?;
                                Ok(Value::Char(value))
                            }
                            _ => Err(Error::coded(
                                "E0507",
                                *span,
                                "PRED/SUCC require a discrete value",
                            )),
                        }
                    }
                    crate::builtins::Builtin::Num => {
                        let Some(value) = values.into_iter().next() else {
                            return Err(Error::coded("E0507", *span, "NUM requires an argument"));
                        };
                        let value = match value {
                            Value::Int { value, .. } => value,
                            Value::Bool(value) => i128::from(value),
                            Value::Char(value) => value as i128,
                            _ => {
                                return Err(Error::coded(
                                    "E0507",
                                    *span,
                                    "NUM requires a discrete value",
                                ))
                            }
                        };
                        Ok(Value::Int { value, kind: None })
                    }
                    crate::builtins::Builtin::Card
                    | crate::builtins::Builtin::Max
                    | crate::builtins::Builtin::Min => {
                        let Some(Value::PowerSet(set)) = values.first() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "CARD/MAX/MIN require a powerset value",
                            ));
                        };
                        if matches!(builtin, crate::builtins::Builtin::Card) {
                            return Ok(Value::Int {
                                value: set.len() as i128,
                                kind: None,
                            });
                        }
                        let element = if matches!(builtin, crate::builtins::Builtin::Max) {
                            set.iter().next_back()
                        } else {
                            set.iter().next()
                        };
                        let Some(element) = element.copied() else {
                            return Err(Error::exception(
                                "EMPTY",
                                *span,
                                "EMPTY: MAX/MIN of empty powerset",
                            ));
                        };
                        match ty {
                            Some(Type::Bool) => Ok(Value::Bool(element != 0)),
                            Some(Type::Char | Type::WChar) => char::from_u32(element as u32)
                                .map(Value::Char)
                                .ok_or_else(|| {
                                    Error::exception(
                                        "RANGEFAIL",
                                        *span,
                                        "RANGEFAIL: powerset element",
                                    )
                                }),
                            Some(Type::Int(kind)) => Ok(Value::Int {
                                value: element,
                                kind: Some(*kind),
                            }),
                            _ => Ok(Value::Int {
                                value: element,
                                kind: None,
                            }),
                        }
                    }
                    crate::builtins::Builtin::Length => {
                        let Some(arg) = args.first() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "LENGTH requires an argument",
                            ));
                        };
                        if let ir::Expr::ModeArgument {
                            origin,
                            bounds,
                            span: arg_span,
                        } = arg.as_ref()
                        {
                            let bound = bounds.first().ok_or_else(|| {
                                Error::coded("E0507", *arg_span, "mode argument has no bound")
                            })?;
                            let value = self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                            let length = match origin {
                                Type::String
                                | Type::WString
                                | Type::Bits
                                | Type::BoundedString { .. }
                                | Type::WBoundedString { .. }
                                | Type::BoundedBits { .. } => value,
                                other => {
                                    return Err(Error::coded(
                                        "E0507",
                                        *span,
                                        format!(
                                            "LENGTH does not support parameterized {}",
                                            other.describe()
                                        ),
                                    ))
                                }
                            };
                            return Ok(Value::Int {
                                value: length,
                                kind: None,
                            });
                        }
                        let ty = arg.ty().ok_or_else(|| {
                            Error::coded("E0500", *span, "LENGTH argument has no mode")
                        })?;
                        let is_mode = matches!(arg.as_ref(), ir::Expr::ModeValue { .. });
                        let value = match ty {
                            Type::Event { length } => length.unwrap_or(0) as i128,
                            Type::Buffer { length, .. } => length.unwrap_or(1) as i128,
                            Type::BoundedString { length, .. }
                            | Type::WBoundedString { length, .. }
                                if is_mode =>
                            {
                                length as i128
                            }
                            Type::Text { length, .. } if is_mode => length as i128,
                            Type::BoundedBits { length, .. } if is_mode => length as i128,
                            _ if is_mode => {
                                return Err(Error::coded(
                                    "E0507",
                                    *span,
                                    "LENGTH of this mode has no static length",
                                ))
                            }
                            _ => {
                                let value = self.eval_ir(arg)?;
                                match value {
                                    Value::String(value) => value.chars().count() as i128,
                                    Value::Bits(value) => value.chars().count() as i128,
                                    _ => {
                                        return Err(Error::coded(
                                            "E0507",
                                            *span,
                                            "LENGTH requires a string or text value",
                                        ))
                                    }
                                }
                            }
                        };
                        Ok(Value::Int { value, kind: None })
                    }
                    crate::builtins::Builtin::Math(op) => {
                        let Some(Value::Float(value)) = values.first() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "math built-in requires a floating-point value",
                            ));
                        };
                        let value = match op {
                            crate::builtins::MathFn::Sin => value.sin(),
                            crate::builtins::MathFn::Cos => value.cos(),
                            crate::builtins::MathFn::Tan => value.tan(),
                            crate::builtins::MathFn::ArcSin => value.asin(),
                            crate::builtins::MathFn::ArcCos => value.acos(),
                            crate::builtins::MathFn::ArcTan => value.atan(),
                            crate::builtins::MathFn::Exp => value.exp(),
                            crate::builtins::MathFn::Ln => value.ln(),
                            crate::builtins::MathFn::Log => value.log10(),
                            crate::builtins::MathFn::Sqrt => value.sqrt(),
                        };
                        Ok(Value::Float(value))
                    }
                    crate::builtins::Builtin::Size => {
                        let Some(arg) = args.first() else {
                            return Err(Error::coded("E0507", *span, "SIZE requires an argument"));
                        };
                        if let ir::Expr::ModeArgument {
                            origin,
                            bounds,
                            span: arg_span,
                        } = arg.as_ref()
                        {
                            let size = match origin {
                                Type::Array(array) => {
                                    let bound = bounds.first().ok_or_else(|| {
                                        Error::coded(
                                            "E0507",
                                            *arg_span,
                                            "mode argument has no bound",
                                        )
                                    })?;
                                    let value =
                                        self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                                    let element = self.type_size(array.element.ty()).ok_or_else(
                                        || {
                                            Error::coded(
                                                "E0507",
                                                *span,
                                                format!(
                                                    "SIZE does not support parameterized {} elements",
                                                    array.element.ty().describe()
                                                ),
                                            )
                                        },
                                    )?;
                                    let count = value - array.low + 1;
                                    let count = u64::try_from(count).map_err(|_| {
                                        Error::exception(
                                            "RANGEFAIL",
                                            *arg_span,
                                            "RANGEFAIL: invalid parameterized array bounds",
                                        )
                                    })?;
                                    element.checked_mul(count).ok_or_else(|| {
                                        Error::coded("E0502", *span, "SIZE overflow")
                                    })?
                                }
                                Type::String
                                | Type::WString
                                | Type::Bits
                                | Type::BoundedString { .. }
                                | Type::WBoundedString { .. }
                                | Type::BoundedBits { .. } => {
                                    let bound = bounds.first().ok_or_else(|| {
                                        Error::coded(
                                            "E0507",
                                            *arg_span,
                                            "mode argument has no bound",
                                        )
                                    })?;
                                    let _ = self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                                    self.type_size(*origin).ok_or_else(|| {
                                        Error::coded(
                                            "E0507",
                                            *span,
                                            format!("SIZE does not support {}", origin.describe()),
                                        )
                                    })?
                                }
                                Type::Struct(id) => {
                                    let fields =
                                        self.variant_selected_types(*id, bounds, *arg_span)?;
                                    self.struct_layout(fields.into_iter())
                                        .map(|(size, _)| size)
                                        .ok_or_else(|| {
                                            Error::coded(
                                                "E0507",
                                                *span,
                                                "SIZE does not support this variant structure",
                                            )
                                        })?
                                }
                                other => {
                                    return Err(Error::coded(
                                        "E0507",
                                        *span,
                                        format!(
                                            "SIZE does not support parameterized {}",
                                            other.describe()
                                        ),
                                    ))
                                }
                            };
                            return Ok(Value::Int {
                                value: i128::from(size),
                                kind: None,
                            });
                        }
                        let ty = arg.ty().ok_or_else(|| {
                            Error::coded("E0500", *span, "SIZE argument has no mode")
                        })?;
                        let size = self.type_size(ty).ok_or_else(|| {
                            Error::coded(
                                "E0507",
                                *span,
                                format!("SIZE does not support {}", ty.describe()),
                            )
                        })?;
                        Ok(Value::Int {
                            value: i128::from(size),
                            kind: None,
                        })
                    }
                    crate::builtins::Builtin::Upper | crate::builtins::Builtin::Lower => {
                        let Some(arg) = args.first() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "UPPER/LOWER require an argument",
                            ));
                        };
                        if let ir::Expr::ModeArgument {
                            origin,
                            bounds,
                            span: arg_span,
                        } = arg.as_ref()
                        {
                            let bound = bounds.first().ok_or_else(|| {
                                Error::coded("E0507", *arg_span, "mode argument has no bound")
                            })?;
                            let value = self.dynamic_mode_bound(*origin, bound, *arg_span)?;
                            let upper = matches!(builtin, crate::builtins::Builtin::Upper);
                            let result = match origin {
                                Type::Array(array) => {
                                    if upper {
                                        value
                                    } else {
                                        array.low
                                    }
                                }
                                Type::String
                                | Type::WString
                                | Type::Bits
                                | Type::BoundedString { .. }
                                | Type::WBoundedString { .. }
                                | Type::BoundedBits { .. } => {
                                    if upper {
                                        value
                                    } else {
                                        1
                                    }
                                }
                                other => {
                                    return Err(Error::coded(
                                        "E0507",
                                        *span,
                                        format!(
                                            "UPPER/LOWER does not support parameterized {}",
                                            other.describe()
                                        ),
                                    ))
                                }
                            };
                            return Ok(Value::Int {
                                value: result,
                                kind: None,
                            });
                        }
                        let ty = arg.ty().ok_or_else(|| {
                            Error::coded("E0500", *span, "UPPER/LOWER argument has no mode")
                        })?;
                        let upper = matches!(builtin, crate::builtins::Builtin::Upper);
                        let value = match ty {
                            Type::Int(kind) => {
                                let (low, high) = crate::types::int_bounds(kind, self.profile)
                                    .ok_or_else(|| {
                                        Error::coded("E0500", *span, "missing integer bounds")
                                    })?;
                                Value::Int {
                                    value: if upper { high } else { low },
                                    kind: Some(kind),
                                }
                            }
                            Type::Range { low, high } => Value::Int {
                                value: if upper { high } else { low },
                                kind: None,
                            },
                            Type::IntLiteral => {
                                let long = crate::types::IntKind::Long;
                                let (low, high) = crate::types::int_bounds(long, self.profile)
                                    .ok_or_else(|| {
                                        Error::coded("E0500", *span, "missing integer bounds")
                                    })?;
                                Value::Int {
                                    value: if upper { high } else { low },
                                    kind: Some(long),
                                }
                            }
                            Type::Float => Value::Float(if upper { f64::MAX } else { f64::MIN }),
                            Type::Char => Value::Char(if upper { '\u{10FFFF}' } else { '\0' }),
                            Type::WChar => Value::Char(if upper { '\u{FFFF}' } else { '\0' }),
                            Type::BoundedString { length, .. }
                            | Type::WBoundedString { length, .. }
                            | Type::BoundedBits { length, .. } => Value::Int {
                                value: if upper { length as i128 } else { 1 },
                                kind: None,
                            },
                            Type::Array(array) => Value::Int {
                                value: if upper { array.high } else { array.low },
                                kind: None,
                            },
                            Type::MultiArray(array) => {
                                let dim = array.dimensions()[0];
                                Value::Int {
                                    value: if upper { dim.high } else { dim.low },
                                    kind: None,
                                }
                            }
                            Type::Text {
                                indexed: true,
                                index: Some(dim),
                                ..
                            } => Value::Int {
                                value: if upper { dim.high } else { dim.low },
                                kind: None,
                            },
                            Type::Access(crate::types::AccessType {
                                indexed: true,
                                index: Some(dim),
                                ..
                            }) => Value::Int {
                                value: if upper { dim.high } else { dim.low },
                                kind: None,
                            },
                            other => {
                                return Err(Error::coded(
                                    "E0507",
                                    *span,
                                    format!("UPPER/LOWER does not support {}", other.describe()),
                                ))
                            }
                        };
                        Ok(value)
                    }
                    crate::builtins::Builtin::Eoln => {
                        let Some(arg) = args.first() else {
                            return Err(Error::coded("E0507", *span, "EOLN requires an argument"));
                        };
                        let ir::Expr::Name { name, .. } = arg.as_ref() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "EOLN requires a text variable",
                            ));
                        };
                        let cell = self.find_var_cell(name).ok_or_else(|| {
                            Error::coded("E0505", *span, format!("unknown variable `{name}`"))
                        })?;
                        let var = cell.borrow();
                        let Some(text) = &var.text else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "EOLN requires a text location",
                            ));
                        };
                        let text = text.borrow();
                        let index = text.index;
                        let record = text.record.borrow();
                        let length = match &record.value {
                            Value::String(value) => value.chars().count() as i128,
                            _ => 0,
                        };
                        Ok(Value::Bool(index == length))
                    }
                    crate::builtins::Builtin::Wait => {
                        let Some(deadline) = self.deadline else {
                            return Err(Error::exception(
                                "TIMERFAIL",
                                *span,
                                "TIMERFAIL: WAIT requires an active time supervision",
                            ));
                        };
                        let now = Instant::now();
                        if deadline > now {
                            std::thread::sleep(deadline - now);
                        }
                        Err(Error::exception(
                            "Z200_TIMEOUT",
                            *span,
                            "time supervision expired",
                        ))
                    }
                    crate::builtins::Builtin::Expired => {
                        if let Some(deadline) = self.deadline {
                            if Instant::now() >= deadline {
                                return Err(Error::exception(
                                    "Z200_TIMEOUT",
                                    *span,
                                    "time supervision expired",
                                ));
                            }
                        }
                        Ok(Value::Undefined)
                    }
                    crate::builtins::Builtin::Terminate => {
                        let Some(Value::Ref(reference)) = values.first() else {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "TERMINATE requires a reference value",
                            ));
                        };
                        let Some(handle) = reference else {
                            return Err(Error::exception(
                                "EMPTY",
                                *span,
                                "EMPTY: TERMINATE of NULL",
                            ));
                        };
                        if !self
                            .ref_allocated
                            .borrow()
                            .get(*handle)
                            .copied()
                            .unwrap_or(false)
                        {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "TERMINATE requires an allocated reference value",
                            ));
                        }
                        let slot = self.refs.borrow().get(*handle).cloned().flatten();
                        if let Some(RefSlot::Cell(cell)) = slot {
                            let (value, ty) = {
                                let var = cell.borrow();
                                (var.value.clone(), var.ty)
                            };
                            if let Type::Moreta(id) = ty {
                                if self.modes.get_moreta(id).kind == crate::ast::MoretaKind::Task {
                                    self.stop_task_worker(Rc::as_ptr(&cell) as usize)?;
                                }
                                if let Some((_, destructor_span)) = self.modes.moreta_destructor(id)
                                {
                                    self.invoke_component_on_value(
                                        id,
                                        destructor_span,
                                        value,
                                        Vec::new(),
                                        *span,
                                    )?;
                                }
                            }
                            write_var_value(&mut cell.borrow_mut(), Value::Undefined);
                        }
                        if let Some(slot) = self.refs.borrow_mut().get_mut(*handle) {
                            *slot = None;
                        }
                        Ok(Value::Undefined)
                    }
                    crate::builtins::Builtin::GetTextIndex
                    | crate::builtins::Builtin::SetTextIndex => Err(Error::coded(
                        "E0500",
                        *span,
                        "internal: text index built-in was not lowered",
                    )),
                    crate::builtins::Builtin::ReadLine => {
                        let mut line = String::new();
                        std::io::stdin()
                            .read_line(&mut line)
                            .map_err(|error| Error::coded("E0500", *span, error.to_string()))?;
                        let line = line.trim_end_matches(['\n', '\r']).to_owned();
                        Ok(Value::String(line))
                    }
                }
            }
            ir::Expr::TextIo {
                kind,
                target,
                index,
                ops,
                io,
                span,
            } => {
                let cell = self.find_var_cell(target).ok_or_else(|| {
                    Error::coded("E0505", *span, format!("unknown variable `{target}`"))
                })?;
                let (source, text_index, text_state, text_length) = {
                    let var = cell.borrow();
                    if let Some(text) = var.text.clone() {
                        let text_length = match var.ty {
                            Type::Text { length, .. } => Some(length),
                            _ => None,
                        };
                        let state = text.borrow();
                        let source = match &state.record.borrow().value {
                            Value::String(text) => text.clone(),
                            _ => {
                                return Err(Error::coded(
                                    "E0500",
                                    *span,
                                    "text record must be CHARS",
                                ))
                            }
                        };
                        (source, state.index, Some(text.clone()), text_length)
                    } else {
                        let source = match &var.value {
                            Value::String(text) => text.clone(),
                            _ => {
                                return Err(Error::coded(
                                    "E0500",
                                    *span,
                                    "text location must be CHARS",
                                ))
                            }
                        };
                        (source, 0, None, None)
                    }
                };
                let text_access = text_state.as_ref().and_then(|text| {
                    let access = text.borrow().access.clone();
                    let access = access.borrow();
                    match &access.value {
                        Value::Access(state) => state.clone(),
                        _ => None,
                    }
                });
                let transfer_index = match index {
                    Some(index) => {
                        let value = self.eval_ir(index)?;
                        let (index, _) = self.expect_int(value, index.span())?;
                        Some(index)
                    }
                    None => None,
                };
                let mut cursor = if text_access.is_some() {
                    0
                } else {
                    transfer_index.unwrap_or(text_index)
                };
                if cursor < 0 {
                    return Err(textfail(*span, "negative text index"));
                }
                let mut chars: Vec<char> = if matches!(kind, crate::builtins::TextIo::Read) {
                    if let Some(access) = &text_access {
                        match self.read_text_record(access, transfer_index, *span)? {
                            Some(record) => {
                                if let Some(length) = text_length {
                                    if record.chars().count() > length {
                                        return Err(textfail(
                                            *span,
                                            "record exceeds the text length",
                                        ));
                                    }
                                }
                                record.chars().collect()
                            }
                            None => return Ok(Value::Undefined),
                        }
                    } else {
                        source.chars().collect()
                    }
                } else {
                    source.chars().collect()
                };
                let mut io_index = 0;
                match kind {
                    crate::builtins::TextIo::Write => {
                        for op in ops {
                            match op {
                                crate::builtins::FormatOp::Text(text) => {
                                    write_text_at(&mut chars, &mut cursor, text, *span)?;
                                }
                                crate::builtins::FormatOp::Convert(conversion) => {
                                    let width = self.resolve_text_width(
                                        conversion.width,
                                        io,
                                        &mut io_index,
                                        *span,
                                    )?;
                                    let Some(crate::ir::TextIoArg::Value(argument)) =
                                        io.get(io_index)
                                    else {
                                        return Err(textfail(*span, "missing io list value"));
                                    };
                                    io_index += 1;
                                    let value = self.eval_ir(argument)?;
                                    let representation =
                                        format_value(&value, conversion, width, *span)?;
                                    write_text_at(&mut chars, &mut cursor, &representation, *span)?;
                                }
                                crate::builtins::FormatOp::Edit(editing) => {
                                    let width = self.resolve_text_width(
                                        editing.width,
                                        io,
                                        &mut io_index,
                                        *span,
                                    )?;
                                    apply_editing_write(
                                        &mut chars,
                                        &mut cursor,
                                        editing,
                                        width,
                                        *span,
                                    )?;
                                }
                                crate::builtins::FormatOp::Io(control) => {
                                    apply_io_write(&mut chars, &mut cursor, *control, *span)?;
                                }
                            }
                        }
                        let rendered: String = chars.into_iter().collect();
                        if let Some(length) = text_length {
                            if rendered.chars().count() > length {
                                return Err(textfail(*span, "text record exceeds the text length"));
                            }
                        }
                        {
                            let mut var = cell.borrow_mut();
                            if let Some(text) = &text_state {
                                let record = text.borrow().record.clone();
                                record.borrow_mut().value = Value::String(rendered.clone());
                            }
                            var.value = Value::String(rendered.clone());
                        }
                        if let Some(text) = &text_state {
                            text.borrow_mut().index = 0;
                        }
                        if let Some(access) = &text_access {
                            self.write_text_record(access, transfer_index, &rendered, *span)?;
                        }
                    }
                    crate::builtins::TextIo::Read => {
                        for op in ops {
                            match op {
                                crate::builtins::FormatOp::Text(text) => {
                                    read_text_exact(&chars, &mut cursor, text, *span)?;
                                }
                                crate::builtins::FormatOp::Convert(conversion) => {
                                    let width = self.resolve_text_width(
                                        conversion.width,
                                        io,
                                        &mut io_index,
                                        *span,
                                    )?;
                                    let Some(crate::ir::TextIoArg::Location(name)) =
                                        io.get(io_index)
                                    else {
                                        return Err(textfail(*span, "missing io list location"));
                                    };
                                    io_index += 1;
                                    let target_ty = self
                                        .find_var_cell(name)
                                        .map(|cell| cell.borrow().ty)
                                        .ok_or_else(|| {
                                            Error::coded(
                                                "E0505",
                                                *span,
                                                format!("unknown variable `{name}`"),
                                            )
                                        })?;
                                    let value = read_conversion(
                                        &chars,
                                        &mut cursor,
                                        conversion,
                                        width,
                                        target_ty,
                                        *span,
                                    )?;
                                    self.assign_var(name, value, *span)?;
                                }
                                crate::builtins::FormatOp::Edit(editing) => {
                                    let width = self.resolve_text_width(
                                        editing.width,
                                        io,
                                        &mut io_index,
                                        *span,
                                    )?;
                                    apply_editing_read(&chars, &mut cursor, editing, width, *span)?;
                                }
                                crate::builtins::FormatOp::Io(control) => {
                                    apply_io_read(&chars, &mut cursor, *control, *span)?;
                                }
                            }
                        }
                        if text_access.is_some() {
                            let record: String = chars.into_iter().collect();
                            let mut var = cell.borrow_mut();
                            if let Some(text) = &text_state {
                                let record_cell = text.borrow().record.clone();
                                record_cell.borrow_mut().value = Value::String(record.clone());
                            }
                            var.value = Value::String(record);
                        }
                    }
                }
                if let Some(text) = &text_state {
                    text.borrow_mut().index = 0;
                }
                Ok(Value::Undefined)
            }
            ir::Expr::TextIndex {
                get,
                target,
                value,
                span,
                ..
            } => {
                let cell = self.find_var_cell(target).ok_or_else(|| {
                    Error::coded("E0505", *span, format!("unknown variable `{target}`"))
                })?;
                let (text_length, text) = {
                    let var = cell.borrow();
                    let Type::Text { length, .. } = var.ty else {
                        return Err(Error::coded(
                            "E0507",
                            *span,
                            "text index requires a TEXT or WTEXT location",
                        ));
                    };
                    let text = var.text.clone().ok_or_else(|| {
                        Error::coded("E0507", *span, "text location has no text state")
                    })?;
                    (length as i128, text)
                };
                if *get {
                    let index = text.borrow().index;
                    Ok(Value::Int {
                        value: index,
                        kind: Some(IntKind::Int),
                    })
                } else {
                    let value = value.as_ref().ok_or_else(|| {
                        Error::coded("E0500", *span, "SETTEXTINDEX requires an index")
                    })?;
                    let value = self.eval_ir(value)?;
                    let (index, _) = self.expect_int(value, *span)?;
                    if index < 0 || index > text_length {
                        return Err(Error::exception(
                            "TEXTFAIL",
                            *span,
                            format!("TEXTFAIL: text index {index} is outside 0..{text_length}"),
                        ));
                    }
                    text.borrow_mut().index = index;
                    Ok(Value::Undefined)
                }
            }
            ir::Expr::TextSub {
                op,
                target,
                source,
                source_ref,
                span,
                ..
            } => {
                use crate::builtins::TextSubOp;
                let cell = self.find_var_cell(target).ok_or_else(|| {
                    Error::coded("E0505", *span, format!("unknown variable `{target}`"))
                })?;
                let text = {
                    let var = cell.borrow();
                    if !matches!(var.ty, Type::Text { .. }) {
                        return Err(Error::coded(
                            "E0507",
                            *span,
                            "text sub-location requires a TEXT or WTEXT location",
                        ));
                    }
                    var.text.clone().ok_or_else(|| {
                        Error::coded("E0500", *span, "text location has no text state")
                    })?
                };
                match op {
                    TextSubOp::GetAccess => {
                        let access = text.borrow().access.clone();
                        Ok(Value::Ref(Some(self.intern_ref(access, false))))
                    }
                    TextSubOp::GetRecord => {
                        let record = text.borrow().record.clone();
                        Ok(Value::Ref(Some(self.intern_ref(record, false))))
                    }
                    TextSubOp::SetAccess => {
                        let source_cell = self.transfer_cell(
                            source.as_deref().unwrap_or_default(),
                            source_ref.as_ref(),
                            *span,
                        )?;
                        if !matches!(source_cell.borrow().ty, Type::Access(_)) {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                "SETTEXTACCESS requires an ACCESS location",
                            ));
                        }
                        text.borrow_mut().access = source_cell;
                        Ok(Value::Undefined)
                    }
                    TextSubOp::SetRecord => {
                        let source_cell = self.transfer_cell(
                            source.as_deref().unwrap_or_default(),
                            source_ref.as_ref(),
                            *span,
                        )?;
                        let record_value = source_cell.borrow().value.clone();
                        {
                            let mut var = cell.borrow_mut();
                            var.value = record_value;
                        }
                        text.borrow_mut().record = source_cell;
                        Ok(Value::Undefined)
                    }
                }
            }
            ir::Expr::StructLiteral { values, ty, .. } => {
                let Type::Struct(id) = ty else {
                    return Err(Error::coded(
                        "E0507",
                        expr.span(),
                        "structure literal has no structure mode",
                    ));
                };
                let mode = self.modes.get(*id).clone();
                let mut fields = mode
                    .fields
                    .iter()
                    .map(|field| (field.name.clone(), Value::Undefined))
                    .collect::<Vec<_>>();
                for (names, node) in values {
                    let Some(first) = names.first() else {
                        return Err(Error::coded(
                            "E0507",
                            node.span(),
                            "structure literal entry has no field",
                        ));
                    };
                    let info = mode
                        .fields
                        .iter()
                        .find(|field| &field.name == first)
                        .ok_or_else(|| {
                            Error::coded(
                                "E0507",
                                node.span(),
                                format!("unknown field `{first}` in structure literal"),
                            )
                        })?;
                    let value = self.eval_ir(node)?;
                    let value = self.convert(value, info.ty, node.span())?;
                    for name in names {
                        if let Some((_, slot)) = fields.iter_mut().find(|(field, _)| field == name)
                        {
                            *slot = value.clone();
                        } else {
                            return Err(Error::coded(
                                "E0507",
                                node.span(),
                                format!("unknown field `{name}` in structure literal"),
                            ));
                        }
                    }
                }
                Ok(Value::Struct(fields))
            }
            ir::Expr::ArrayLiteral { values, array, .. } => {
                let element = array.element.ty();
                let mut lowered = Vec::with_capacity(values.len());
                for node in values {
                    let value = self.eval_ir(node)?;
                    lowered.push(self.convert(value, element, node.span())?);
                }
                Ok(Value::Array {
                    low: array.low,
                    values: lowered,
                })
            }
            ir::Expr::MultiArrayLiteral { values, array, .. } => {
                let element = array.element.ty();
                let mut lowered = Vec::with_capacity(values.len());
                for node in values {
                    let value = self.eval_ir(node)?;
                    lowered.push(self.convert(value, element, node.span())?);
                }
                Ok(Value::Array {
                    low: array.dimensions()[0].low,
                    values: lowered,
                })
            }
            ir::Expr::MethodCall {
                object,
                deref,
                proc_span,
                args,
                passing,
                targets,
                priority,
                span,
                ..
            } => {
                let call_args = self.prepare_call_args(args, passing, targets, *span)?;
                let priority = match priority {
                    Some(priority) => {
                        let value = self.eval_ir(priority)?;
                        let (value, _) = self.expect_int(value, priority.span())?;
                        if value < 0 {
                            return Err(Error::coded(
                                "E0500",
                                priority.span(),
                                "task call priority must be non-negative",
                            ));
                        }
                        value
                    }
                    None => 0,
                };
                if object == "<deref>" {
                    let Some(reference) = deref else {
                        return Err(Error::coded(
                            "E0500",
                            *span,
                            "internal: dereferenced method call has no reference",
                        ));
                    };
                    let slot = self.eval_reference(reference, *span)?;
                    let ty = self.slot_ty(&slot);
                    let value = self.read_slot(&slot, *span)?;
                    let temp = "\u{0}deref".to_owned();
                    self.locals.push(Scope::default());
                    self.locals
                        .last_mut()
                        .expect("deref method scope")
                        .vars
                        .insert(temp.clone(), Rc::new(RefCell::new(Var::new(ty, value))));
                    let result =
                        self.call_method(&temp, *proc_span, call_args, priority, *span, false);
                    let updated = self
                        .locals
                        .last_mut()
                        .expect("deref method scope")
                        .vars
                        .remove(&temp)
                        .map(|cell| cell.borrow().value.clone());
                    self.locals.pop();
                    if let Some(updated) = updated {
                        self.write_slot(&slot, updated, *span)?;
                    }
                    result
                } else if object == "<self>" {
                    let Some(cell) = self.self_cells.last().cloned() else {
                        return Err(Error::coded(
                            "E0500",
                            *span,
                            "SELF method call outside a module-mode component",
                        ));
                    };
                    let Some(id) = self.self_modes.last().copied() else {
                        return Err(Error::coded(
                            "E0500",
                            *span,
                            "SELF method call outside a module-mode component",
                        ));
                    };
                    let value = self.current_self_value(id, *span)?;
                    let temp = "\u{0}self".to_owned();
                    let temp_cell = Rc::new(RefCell::new(Var::new(Type::Moreta(id), value)));
                    self.locals
                        .last_mut()
                        .expect("local scope")
                        .vars
                        .insert(temp.clone(), Rc::clone(&temp_cell));
                    let result =
                        self.call_method(&temp, *proc_span, call_args, priority, *span, false);
                    let updated = self
                        .locals
                        .last_mut()
                        .expect("local scope")
                        .vars
                        .remove(&temp)
                        .map(|cell| cell.borrow().value.clone());
                    if let Some(updated) = updated {
                        cell.borrow_mut().value = updated;
                    }
                    self.refresh_self_locals(id, *span)?;
                    result
                } else {
                    self.call_method(object, *proc_span, call_args, priority, *span, true)
                }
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
                ty,
                span,
            } => self.exec_association(
                *op,
                first,
                first_ref.as_ref(),
                second.as_deref(),
                index.as_ref(),
                usage.as_ref(),
                where_expr.as_ref(),
                value.as_ref(),
                modify_params,
                *ty,
                *span,
            ),
            ir::Expr::PowerSetLiteral { entries, ty, span } => {
                let Type::PowerSet(set) = ty else {
                    return Err(Error::coded(
                        "E0500",
                        *span,
                        "internal: powerset literal has wrong mode",
                    ));
                };
                let mut values = std::collections::BTreeSet::new();
                for (value, end) in entries {
                    let value = self.eval_ir(value)?;
                    let start = powerset_member_rep(set.member, value, *span)?;
                    if let Some(end) = end {
                        let end = self.eval_ir(end)?;
                        let end = powerset_member_rep(set.member, end, *span)?;
                        if start <= end {
                            for member in start..=end {
                                values.insert(member);
                            }
                        }
                    } else {
                        values.insert(start);
                    }
                }
                Ok(Value::PowerSet(values))
            }
            ir::Expr::LabelledArrayLiteral { entries, array, .. } => {
                let element = array.element.ty();
                let mut values =
                    vec![Value::Undefined; (array.high - array.low + 1).max(0) as usize];
                for (indices, node) in entries {
                    if indices.is_empty() {
                        continue;
                    }
                    let value = self.eval_ir(node)?;
                    let value = self.convert(value, element, node.span())?;
                    for index in indices {
                        values[(index - array.low) as usize] = value.clone();
                    }
                }
                Ok(Value::Array {
                    low: array.low,
                    values,
                })
            }
            ir::Expr::ArraySlice {
                name,
                offset,
                count,
                array,
                span,
            } => {
                let value = self.read_var(name, *span)?;
                read_array_slice(value, *offset, *count, array.low, *span)
            }
            ir::Expr::MultiArraySlice {
                name,
                source,
                result,
                span,
            } => {
                let value = self.read_var(name, *span)?;
                extract_multidim_slice(value, *source, *result, *span)
            }
            ir::Expr::ArraySliceDynamic {
                name,
                first,
                last,
                up,
                low,
                span,
                ..
            } => {
                let value = self.read_var(name, *span)?;
                let len = array_len(&value, *span)?;
                let first_value = self.eval_ir(first)?;
                let (first_value, _) = self.expect_int(first_value, first.span())?;
                let last_value = self.eval_ir(last)?;
                let (last_value, _) = self.expect_int(last_value, last.span())?;
                let (offset, count) =
                    dynamic_slice_range(len, *low, first_value, last_value, *up, *span)?;
                read_array_slice(value, offset, count, *low, *span)
            }
            ir::Expr::Index {
                name,
                indices,
                array,
                span,
                ..
            } => {
                let value = self.read_var(name, *span)?;
                let mut index_values = Vec::with_capacity(indices.len());
                for index in indices {
                    let index_value = self.eval_ir(index)?;
                    let (index, _) = self.expect_int(index_value, index.span())?;
                    index_values.push(index);
                }
                let offset = array_offset(*array, &index_values, *span)?;
                read_array_at(value, offset, *span)
            }
            ir::Expr::Conversion {
                kind, arg, span, ..
            } => {
                let value = self.eval_ir(arg)?;
                let (value, _) = self.expect_int(value, *span)?;
                self.make_int(value, Some(*kind), *span)
            }
            ir::Expr::BaseCall {
                mode,
                name,
                args,
                passing,
                targets,
                ty: _,
                span,
            } => {
                let Type::Moreta(id) = mode else {
                    return Err(Error::coded(
                        "E0507",
                        *span,
                        "base call requires a module mode",
                    ));
                };
                let Some(proc_def) = self.moreta_proc_def(*id, name) else {
                    return Err(Error::coded(
                        "E0505",
                        *span,
                        format!("unknown base-mode procedure `{name}`"),
                    ));
                };
                let call_args = self.prepare_call_args(args, passing, targets, *span)?;
                self.call_base_proc(*id, proc_def, call_args, *span)
            }
            ir::Expr::Call {
                name,
                args,
                passing,
                targets,
                ty: _,
                span,
            } => {
                let Some(proc_ref) = self.lookup_proc(name) else {
                    return Err(Error::coded(
                        "E0505",
                        *span,
                        format!("unknown name `{name}`"),
                    ));
                };
                if proc_ref.def.params.len() != args.len() {
                    return Err(Error::coded(
                        "E0506",
                        *span,
                        format!(
                            "procedure `{name}` expects {} argument(s), found {}",
                            proc_ref.def.params.len(),
                            args.len()
                        ),
                    ));
                }

                let call_args = self.prepare_call_args(args, passing, targets, *span)?;
                self.call_proc(proc_ref, call_args, *span)
            }
            ir::Expr::Unary {
                op,
                operand,
                ty,
                span,
            } => {
                let value = self.eval_ir(operand)?;
                match op {
                    UnaryOp::Neg => match value {
                        Value::Float(value) => Ok(Value::Float(-value)),
                        value => {
                            let (value, _) = self.expect_int(value, *span)?;
                            let negated = value.checked_neg().ok_or_else(|| {
                                Error::coded_exception(
                                    "E0502",
                                    "OVERFLOW",
                                    *span,
                                    "OVERFLOW in unary `-`",
                                )
                            })?;
                            self.make_int(negated, type_kind(*ty), *span)
                        }
                    },
                    UnaryOp::Not => match value {
                        Value::Bool(value) => Ok(Value::Bool(!value)),
                        Value::Bits(value) => Ok(Value::Bits(
                            value
                                .chars()
                                .map(|bit| if bit == '1' { '0' } else { '1' })
                                .collect(),
                        )),
                        _ => Err(Error::coded(
                            "E0507",
                            *span,
                            "expected a BOOL or bit string value",
                        )),
                    },
                }
            }
            ir::Expr::Field {
                base, field, span, ..
            } => {
                let object = match base.as_ref() {
                    ir::Expr::Name { name, .. } => self.task_object_key(name),
                    _ => None,
                };
                if let Some(object) = object {
                    self.acquire_object(object)?;
                }
                let result = (|| {
                    let value = self.eval_ir(base)?;
                    if let Some(base_ty) = base.ty() {
                        self.check_variant_field_present(&value, base_ty, field, *span)?;
                    }
                    read_field(value, field, *span)
                })();
                if let Some(object) = object {
                    self.release_object(object);
                }
                result
            }
            ir::Expr::Binary {
                op,
                left,
                right,
                ty,
                span,
            } => match op {
                BinaryOp::AndIf => {
                    let left_value = self.eval_ir(left)?;
                    if !self.as_bool(left_value, *span)? {
                        Ok(Value::Bool(false))
                    } else {
                        let right_value = self.eval_ir(right)?;
                        Ok(Value::Bool(self.as_bool(right_value, *span)?))
                    }
                }
                BinaryOp::OrIf => {
                    let left_value = self.eval_ir(left)?;
                    if self.as_bool(left_value, *span)? {
                        Ok(Value::Bool(true))
                    } else {
                        let right_value = self.eval_ir(right)?;
                        Ok(Value::Bool(self.as_bool(right_value, *span)?))
                    }
                }
                _ => {
                    let left_value = self.eval_ir(left)?;
                    let right_value = self.eval_ir(right)?;
                    self.apply_binary(*op, left_value, right_value, Some(*ty), *span)
                }
            },
        }
    }
}

fn variant_label_matches(label: crate::ast::CaseLabel, value: &Value) -> bool {
    match label {
        crate::ast::CaseLabel::Any | crate::ast::CaseLabel::Else => true,
        other => explicit_label_matches(other, value),
    }
}
