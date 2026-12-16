use super::*;

impl<'a> Interpreter<'a> {
    pub(super) fn exec_stmts(
        &mut self,
        stmts: &[ir::Stmt],
        frame: &mut Frame,
    ) -> Result<Flow, Error> {
        let mut first = true;
        for stmt in stmts {
            if first {
                first = false;
            } else if self.yield_interval <= 1 {
                cooperative_yield();
            } else {
                self.yield_counter += 1;
                if self.yield_counter >= self.yield_interval {
                    self.yield_counter = 0;
                    cooperative_yield();
                }
            }
            if self.process_id == usize::MAX {
                pump_one_ready_process(&self.scheduler)?;
            }
            match stmt {
                ir::Stmt::Assign {
                    target,
                    op,
                    value,
                    span,
                } => {
                    let value = if *op == AssignOp::Assign {
                        self.eval_ir(value)?
                    } else {
                        let current = self.read_target(target, *span)?;
                        let right = self.eval_ir(value)?;
                        let target_ty = self.target_type(target, *span)?;
                        self.apply_binary(
                            binary_for_assign(*op),
                            current,
                            right,
                            Some(target_ty),
                            *span,
                        )?
                    };
                    self.assign_target(target, value, *span)?;
                }
                ir::Stmt::AssignMany {
                    targets,
                    value,
                    span,
                    ..
                } => {
                    let value = self.eval_ir(value)?;
                    for target in targets {
                        self.assign_target(target, value.clone(), *span)?;
                    }
                }
                ir::Stmt::Assert { condition, span } => {
                    let value = self.eval_ir(condition)?;
                    if !self.as_bool(value, *span)? {
                        return Err(Error::coded_exception(
                            "E0501",
                            "ASSERTFAIL",
                            *span,
                            "ASSERTFAIL",
                        ));
                    }
                }
                ir::Stmt::Call { call, .. } => {
                    self.eval_ir(call)?;
                }
                ir::Stmt::DelayCase {
                    alternatives,
                    priority,
                    span,
                } => {
                    let priority = match priority {
                        Some(priority) => {
                            let value = self.eval_ir(priority)?;
                            let (priority, _) = self.expect_int(value, priority.span())?;
                            if priority < 0 {
                                return Err(Error::coded(
                                    "E0500",
                                    *span,
                                    "DELAY CASE priority must be non-negative",
                                ));
                            }
                            priority
                        }
                        None => 0,
                    };
                    let mut all_events = Vec::new();
                    let mut alternative_events = Vec::with_capacity(alternatives.len());
                    for alternative in alternatives {
                        let mut events = Vec::with_capacity(alternative.events.len());
                        for event in &alternative.events {
                            let (key, length) = self.event_location(event, *span)?;
                            let count = self
                                .scheduler
                                .borrow()
                                .event_waiters
                                .get(&key)
                                .map(|waiters| {
                                    waiters
                                        .iter()
                                        .filter(|waiter| waiter.slot.borrow().is_some())
                                        .count()
                                })
                                .unwrap_or(0);
                            if let Some(length) = length {
                                if count >= length {
                                    return Err(Error::exception(
                                        "DELAYFAIL",
                                        *span,
                                        "DELAYFAIL: event length exceeded",
                                    ));
                                }
                            }
                            events.push(key);
                            all_events.push(key);
                        }
                        alternative_events.push(events);
                    }
                    all_events.sort_unstable();
                    all_events.dedup();
                    let input = cooperative_delay_case(all_events, priority, self.deadline)?;
                    match input {
                        ProcessInput::Timeout => return Ok(Flow::Timeout),
                        ProcessInput::Delay { event } => {
                            let alternative = alternatives
                                .iter()
                                .zip(&alternative_events)
                                .find(|(_, events)| events.contains(&event))
                                .map(|(alternative, _)| alternative)
                                .ok_or_else(|| {
                                    Error::coded(
                                        "E0500",
                                        *span,
                                        "internal: DELAY CASE woke on an unknown event",
                                    )
                                })?;
                            let flow = self.exec_stmts(&alternative.actions, frame)?;
                            if !matches!(flow, Flow::Normal) {
                                return Ok(flow);
                            }
                        }
                        _ => {
                            return Err(Error::coded(
                                "E0500",
                                *span,
                                "internal: DELAY CASE resumed unexpectedly",
                            ))
                        }
                    }
                }
                ir::Stmt::Timing {
                    duration,
                    absolute,
                    body,
                    timeout,
                    span,
                } => {
                    let value = self.eval_ir(duration)?;
                    let milliseconds = if *absolute {
                        let Value::Time(target) = value else {
                            return Err(Error::coded(
                                "E0507",
                                duration.span(),
                                "AT requires a TIME value",
                            ));
                        };
                        (target - unix_time_ms()).max(0)
                    } else {
                        let Value::Duration(milliseconds) = value else {
                            return Err(Error::coded(
                                "E0507",
                                duration.span(),
                                "AFTER requires a DURATION value",
                            ));
                        };
                        milliseconds.max(0)
                    };
                    let deadline = Instant::now()
                        .checked_add(std::time::Duration::from_millis(milliseconds as u64))
                        .ok_or_else(|| Error::coded("E0502", *span, "duration is too large"))?;
                    let previous = self.deadline;
                    self.deadline = Some(deadline);
                    let flow = self.exec_stmts(body, frame);
                    self.deadline = previous;
                    let flow = match flow {
                        Ok(flow) => flow,
                        Err(error) if error.exception.as_deref() == Some("Z200_TIMEOUT") => {
                            Flow::Timeout
                        }
                        Err(error) => return Err(error),
                    };
                    match flow {
                        Flow::Timeout => {
                            let flow = self.exec_stmts(timeout, frame)?;
                            if !matches!(flow, Flow::Normal) {
                                return Ok(flow);
                            }
                        }
                        Flow::Normal => {}
                        flow => return Ok(flow),
                    }
                }
                ir::Stmt::Cycle {
                    duration,
                    body,
                    span,
                } => {
                    let value = self.eval_ir(duration)?;
                    let Value::Duration(milliseconds) = value else {
                        return Err(Error::coded(
                            "E0507",
                            duration.span(),
                            "CYCLE requires a DURATION value",
                        ));
                    };
                    loop {
                        match self.exec_stmts(body, frame)? {
                            Flow::Normal => {}
                            Flow::Exit(None) => break,
                            flow => return Ok(flow),
                        }
                        let deadline = Instant::now()
                            .checked_add(std::time::Duration::from_millis(
                                milliseconds.max(0) as u64
                            ))
                            .ok_or_else(|| {
                                Error::coded("E0502", *span, "cycle duration is too large")
                            })?;
                        cooperative_sleep(deadline)?;
                    }
                }
                ir::Stmt::Stop { .. } => return Ok(Flow::Stop),
                ir::Stmt::Delay {
                    event,
                    priority,
                    span,
                } => {
                    let (key, length) = self.event_location(event, *span)?;
                    let priority = match priority {
                        Some(priority) => {
                            let value = self.eval_ir(priority)?;
                            let (priority, _) = self.expect_int(value, priority.span())?;
                            if priority < 0 {
                                return Err(Error::coded(
                                    "E0500",
                                    *span,
                                    "DELAY priority must be non-negative",
                                ));
                            }
                            priority
                        }
                        None => 0,
                    };
                    let count = self
                        .scheduler
                        .borrow()
                        .event_waiters
                        .get(&key)
                        .map(|waiters| {
                            waiters
                                .iter()
                                .filter(|waiter| waiter.slot.borrow().is_some())
                                .count()
                        })
                        .unwrap_or(0);
                    if let Some(length) = length {
                        if count >= length {
                            return Err(Error::exception(
                                "DELAYFAIL",
                                *span,
                                "DELAYFAIL: event length exceeded",
                            ));
                        }
                    }
                    let (held_objects, held_regions) = self.release_locks_for_delay();
                    let wake_result = if self.process_id == usize::MAX {
                        self.wait_main_event(key, priority, self.deadline, *span)
                    } else {
                        cooperative_delay(key, priority, self.deadline)
                    };
                    let wake = wake_result?;
                    self.reacquire_locks_for_delay(&held_objects, &held_regions)?;
                    match wake {
                        ProcessInput::Timeout => return Ok(Flow::Timeout),
                        ProcessInput::Delay { .. } | ProcessInput::None => {}
                        ProcessInput::Signal { .. }
                        | ProcessInput::Buffer { .. }
                        | ProcessInput::TaskReady => {
                            return Err(Error::coded(
                                "E0500",
                                *span,
                                "internal: DELAY resumed with a signal",
                            ))
                        }
                    }
                }
                ir::Stmt::Continue { event, span } => {
                    let (key, _) = self.event_location(event, *span)?;
                    let mut scheduler = self.scheduler.borrow_mut();
                    if let Some(main_wait) = &scheduler.main_wait {
                        if main_wait.event == key {
                            let process_priority =
                                scheduler.event_waiters.get(&key).and_then(|waiters| {
                                    waiters
                                        .iter()
                                        .filter(|waiter| waiter.slot.borrow().is_some())
                                        .map(|waiter| waiter.priority)
                                        .max()
                                });
                            if process_priority
                                .map(|priority| main_wait.priority >= priority)
                                .unwrap_or(true)
                            {
                                scheduler.main_wake = Some(ProcessInput::Delay { event: key });
                                continue;
                            }
                        }
                    }
                    let Some(waiting) = scheduler.event_waiters.get_mut(&key) else {
                        continue;
                    };
                    let mut best = None;
                    for (index, waiter) in waiting.iter().enumerate() {
                        if waiter.slot.borrow().is_some()
                            && best
                                .map(|best: usize| waiter.priority > waiting[best].priority)
                                .unwrap_or(true)
                        {
                            best = Some(index);
                        }
                    }
                    let Some(best) = best else {
                        continue;
                    };
                    let id = waiting[best].id;
                    let entry = waiting[best].slot.borrow_mut().take();
                    let Some(entry) = entry else {
                        continue;
                    };
                    for waiters in scheduler.event_waiters.values_mut() {
                        waiters.retain(|waiter| waiter.id != id);
                    }
                    scheduler.ready.push_back(Runnable {
                        input: ProcessInput::Delay { event: key },
                        entry,
                    });
                }
                ir::Stmt::IntTime {
                    time,
                    outputs,
                    span,
                } => {
                    let value = self.eval_ir(time)?;
                    let Value::Time(milliseconds) = value else {
                        return Err(Error::coded(
                            "E0507",
                            time.span(),
                            "INTTIME requires a TIME value",
                        ));
                    };
                    let total_seconds = i64::try_from(milliseconds.div_euclid(1000))
                        .map_err(|_| Error::coded("E0502", *span, "time out of range"))?;
                    let days = total_seconds.div_euclid(86_400);
                    let seconds = total_seconds.rem_euclid(86_400);
                    let (year, month, day) = civil_from_days(days);
                    let components = [
                        i128::from(year),
                        i128::from(month),
                        i128::from(day),
                        i128::from(seconds / 3_600),
                        i128::from((seconds % 3_600) / 60),
                        i128::from(seconds % 60),
                    ];
                    let start = components.len() - outputs.len();
                    for (offset, target) in outputs.iter().enumerate() {
                        self.assign_target(
                            target,
                            Value::Int {
                                value: components[start + offset],
                                kind: None,
                            },
                            *span,
                        )?;
                    }
                }
                ir::Stmt::Send {
                    signal,
                    values,
                    target,
                    priority,
                    span,
                } => {
                    let priority = match priority {
                        Some(priority) => {
                            let value = self.eval_ir(priority)?;
                            let (priority, _) = self.expect_int(value, priority.span())?;
                            if priority < 0 {
                                return Err(Error::coded(
                                    "E0500",
                                    *span,
                                    "SEND priority must be non-negative",
                                ));
                            }
                            priority
                        }
                        None => 0,
                    };
                    if self.lookup_signal_modes(signal).is_none() {
                        let (key, length, mode) = self.buffer_location(signal, *span)?;
                        if values.len() != 1 {
                            return Err(Error::coded(
                                "E0507",
                                *span,
                                format!("buffer `{signal}` expects exactly one value"),
                            ));
                        }
                        let value = self.eval_ir(&values[0])?;
                        let value = self.convert(value, mode, *span)?;
                        let mut scheduler = self.scheduler.borrow_mut();
                        let receiver = scheduler.buffers.get(&key).and_then(|buffer| {
                            buffer
                                .receivers
                                .iter()
                                .enumerate()
                                .find_map(|(index, receiver)| {
                                    receiver
                                        .slot
                                        .borrow()
                                        .is_some()
                                        .then_some((index, receiver.id))
                                })
                        });
                        if let Some((index, id)) = receiver {
                            let state = scheduler.buffers.get_mut(&key).expect("buffer");
                            let slot = Rc::clone(&state.receivers[index].slot);
                            state.receivers.remove(index);
                            for buffer in scheduler.buffers.values_mut() {
                                buffer.receivers.retain(|receiver| receiver.id != id);
                            }
                            let entry = slot.borrow_mut().take().expect("buffer receiver");
                            scheduler.ready.push_back(Runnable {
                                input: ProcessInput::Buffer {
                                    name: signal.clone(),
                                    values: vec![value],
                                    sender: self.process_id,
                                },
                                entry,
                            });
                        } else {
                            let full = length.is_some_and(|length| {
                                scheduler
                                    .buffers
                                    .get(&key)
                                    .map(|buffer| buffer.messages.len() >= length)
                                    .unwrap_or(false)
                            });
                            if full {
                                drop(scheduler);
                                if let ProcessInput::Timeout = cooperative_send_buffer(
                                    key,
                                    priority,
                                    vec![value],
                                    self.deadline,
                                )? {
                                    return Ok(Flow::Timeout);
                                }
                            } else {
                                scheduler
                                    .buffers
                                    .entry(key)
                                    .or_default()
                                    .messages
                                    .push_back(BufferMessage {
                                        priority,
                                        sender: self.process_id,
                                        values: vec![value],
                                    });
                            }
                        }
                        continue;
                    }
                    let modes = self.lookup_signal_modes(signal).ok_or_else(|| {
                        Error::coded("E0505", *span, format!("unknown signal `{signal}`"))
                    })?;
                    if modes.len() != values.len() {
                        return Err(Error::coded(
                            "E0507",
                            *span,
                            format!(
                                "signal `{signal}` expects {} value(s), found {}",
                                modes.len(),
                                values.len()
                            ),
                        ));
                    }
                    let mut lowered = Vec::with_capacity(values.len());
                    for (value, mode) in values.iter().zip(modes) {
                        let value = self.eval_ir(value)?;
                        lowered.push(self.convert(value, mode, *span)?);
                    }
                    let target = match target {
                        Some(target) => match self.eval_ir(target)? {
                            Value::Instance(id) => Some(id),
                            _ => {
                                return Err(Error::coded(
                                    "E0507",
                                    *span,
                                    "SEND TO requires an INSTANCE value",
                                ))
                            }
                        },
                        None => None,
                    };
                    let allowed_process = self.lookup_signal_target(signal).flatten();
                    if let Some(target) = target {
                        let scheduler = self.scheduler.borrow();
                        if !scheduler.live_processes.contains(&target) {
                            return Err(Error::exception(
                                "EMPTY",
                                *span,
                                "EMPTY: SEND TO a process whose lifetime has ended",
                            ));
                        }
                        if let Some(allowed) = &allowed_process {
                            if scheduler.process_names.get(&target) != Some(allowed) {
                                return Err(Error::exception(
                                    "SENDFAIL",
                                    *span,
                                    "SENDFAIL: signal target has the wrong process name",
                                ));
                            }
                        }
                    }
                    let mut scheduler = self.scheduler.borrow_mut();
                    let receiver = scheduler.receivers.get(signal).and_then(|receivers| {
                        receivers
                            .iter()
                            .find(|(id, slot, _)| {
                                slot.borrow().is_some()
                                    && target.map(|target| target == *id).unwrap_or(true)
                                    && allowed_process.as_ref().is_none_or(|allowed| {
                                        scheduler.process_names.get(id) == Some(allowed)
                                    })
                            })
                            .map(|(id, slot, _)| (*id, Rc::clone(slot)))
                    });
                    if let Some((id, slot)) = receiver {
                        let entry = slot.borrow_mut().take().ok_or_else(|| {
                            Error::coded("E0500", *span, "internal: signal receiver disappeared")
                        })?;
                        for receivers in scheduler.receivers.values_mut() {
                            receivers.retain(|(receiver_id, _, _)| *receiver_id != id);
                        }
                        scheduler.ready.push_back(Runnable {
                            input: ProcessInput::Signal {
                                name: signal.clone(),
                                values: lowered,
                                sender: self.process_id,
                            },
                            entry,
                        });
                    } else {
                        scheduler
                            .signals
                            .entry(signal.clone())
                            .or_default()
                            .push_back(SignalMessage {
                                target,
                                allowed_process,
                                sender: self.process_id,
                                priority,
                                values: lowered,
                            });
                    }
                }
                ir::Stmt::ReceiveCase {
                    set,
                    alternatives,
                    else_actions,
                    span,
                } => {
                    let mut pending = self.try_receive_case(alternatives, *span)?;
                    let received = if let Some(received) = pending.take() {
                        received
                    } else if let Some(else_actions) = else_actions {
                        return self.exec_stmts(else_actions, frame);
                    } else if self.process_id == usize::MAX {
                        match self.wait_main_receive(alternatives, *span)? {
                            Some(received) => received,
                            None => return Ok(Flow::Timeout),
                        }
                    } else {
                        let mut signals = Vec::new();
                        let mut buffers = Vec::new();
                        for alternative in alternatives {
                            if self.lookup_signal_modes(&alternative.signal).is_some() {
                                signals.push(alternative.signal.clone());
                            } else {
                                let (key, _, _) =
                                    self.buffer_location(&alternative.signal, *span)?;
                                buffers.push(key);
                            }
                        }
                        match cooperative_receive(signals, buffers, self.deadline)? {
                            ProcessInput::Signal {
                                name,
                                values,
                                sender,
                            }
                            | ProcessInput::Buffer {
                                name,
                                values,
                                sender,
                            } => (name, values, sender),
                            ProcessInput::Timeout => return Ok(Flow::Timeout),
                            ProcessInput::Delay { .. }
                            | ProcessInput::TaskReady
                            | ProcessInput::None => {
                                return Err(Error::coded(
                                    "E0500",
                                    *span,
                                    "internal: receive resumed without a value",
                                ));
                            }
                        }
                    };
                    if let Some(set) = set {
                        self.assign_target(set, Value::Instance(received.2), *span)?;
                    }
                    let alternative = alternatives
                        .iter()
                        .find(|alternative| alternative.signal == received.0)
                        .ok_or_else(|| {
                            Error::coded("E0500", *span, "internal: received unknown alternative")
                        })?;
                    let modes = if let Some(modes) = self.lookup_signal_modes(&alternative.signal) {
                        modes
                    } else {
                        let (_, _, mode) = self.buffer_location(&alternative.signal, *span)?;
                        vec![mode]
                    };
                    self.locals.push(Scope::default());
                    let setup = (|| {
                        for ((name, mode), value) in alternative
                            .bindings
                            .iter()
                            .zip(modes.iter())
                            .zip(received.1)
                        {
                            let value = self.convert(value, *mode, *span)?;
                            self.locals.last_mut().expect("receive scope").vars.insert(
                                name.clone(),
                                Rc::new(RefCell::new(Var::new(*mode, value))),
                            );
                        }
                        self.exec_stmts(&alternative.actions, frame)
                    })();
                    self.locals.pop();
                    let flow = setup?;
                    if !matches!(flow, Flow::Normal) {
                        return Ok(flow);
                    }
                }
                ir::Stmt::Start {
                    process,
                    args,
                    passing,
                    targets,
                    span,
                } => {
                    let Some(process_ref) = self.lookup_process(process) else {
                        return Err(Error::coded(
                            "E0505",
                            *span,
                            format!("unknown process `{process}`"),
                        ));
                    };
                    let call_args = self.prepare_call_args(args, passing, targets, *span)?;
                    self.spawn_process(process_ref, call_args, *span)?;
                }
                ir::Stmt::Return { value, span } => {
                    if let Some(value) = value {
                        let result_type = frame.result_type.ok_or_else(|| {
                            Error::coded(
                                "E0508",
                                *span,
                                "RETURN with a value in a procedure that has no result",
                            )
                        })?;
                        let value = self.eval_ir(value)?;
                        frame.result = Some(self.convert(value, result_type, *span)?);
                    }
                    return Ok(Flow::Return);
                }
                ir::Stmt::Result { value, span } => {
                    let result_type = frame.result_type.ok_or_else(|| {
                        Error::coded("E0500", *span, "RESULT outside a value procedure")
                    })?;
                    let value = self.eval_ir(value)?;
                    frame.result = Some(self.convert(value, result_type, *span)?);
                }
                ir::Stmt::If {
                    branches,
                    else_actions,
                    else_span,
                    ..
                } => {
                    let flow = 'flow: {
                        for branch in branches {
                            let condition = self.eval_ir(&branch.condition)?;
                            if self.as_bool(condition, branch.condition.span())? {
                                break 'flow self.exec_block(&branch.body, branch.span, frame)?;
                            }
                        }
                        if let (Some(actions), Some(span)) = (else_actions, else_span) {
                            break 'flow self.exec_block(actions, *span, frame)?;
                        }
                        Flow::Normal
                    };
                    if !matches!(flow, Flow::Normal) {
                        return Ok(flow);
                    }
                }
                ir::Stmt::Do {
                    control,
                    body,
                    span,
                } => {
                    let flow = self.exec_do(control, body, frame, *span)?;
                    if !matches!(flow, Flow::Normal) {
                        return Ok(flow);
                    }
                }
                ir::Stmt::Exit { label, .. } => return Ok(Flow::Exit(label.clone())),
                ir::Stmt::Case {
                    selectors,
                    alternatives,
                    else_actions,
                    else_span,
                    ..
                } => {
                    let mut values = Vec::with_capacity(selectors.len());
                    for selector in selectors {
                        values.push(self.eval_ir(selector)?);
                    }

                    let explicitly_labelled = alternatives.iter().any(|alternative| {
                        alternative.labels.len() == values.len()
                            && alternative.labels.iter().zip(values.iter()).all(
                                |(labels, value)| {
                                    labels
                                        .iter()
                                        .any(|label| explicit_label_matches(*label, value))
                                },
                            )
                    });

                    let mut matched = false;
                    for alternative in alternatives {
                        if alternative.labels.len() != values.len() {
                            return Err(Error::coded(
                                "E0500",
                                alternative.span,
                                "internal: CASE alternative has the wrong number of label lists",
                            ));
                        }
                        let matches =
                            alternative
                                .labels
                                .iter()
                                .zip(values.iter())
                                .all(|(labels, value)| {
                                    labels.iter().any(|label| match label {
                                        CaseLabel::Else => !explicitly_labelled,
                                        CaseLabel::Any => true,
                                        other => explicit_label_matches(*other, value),
                                    })
                                });
                        if matches {
                            matched = true;
                            let flow =
                                self.exec_block(&alternative.body, alternative.span, frame)?;
                            if !matches!(flow, Flow::Normal) {
                                return Ok(flow);
                            }
                            break;
                        }
                    }

                    if !matched {
                        if let (Some(actions), Some(span)) = (else_actions, else_span) {
                            let flow = self.exec_block(actions, *span, frame)?;
                            if !matches!(flow, Flow::Normal) {
                                return Ok(flow);
                            }
                        }
                    }
                }
                ir::Stmt::Labelled { label, action, .. } => {
                    let flow = self.exec_stmts(std::slice::from_ref(action.as_ref()), frame)?;
                    match flow {
                        Flow::Exit(Some(name)) if &name == label => {}
                        Flow::Normal => {}
                        flow => return Ok(flow),
                    }
                }
                ir::Stmt::Begin {
                    declarations,
                    actions,
                    span,
                } => {
                    self.locals.push(Scope::default());
                    let result = (|| {
                        self.declare_local_vars(declarations)?;
                        self.initialize_declarations(declarations)?;
                        let mut scope = self.locals.pop().expect("begin scope");
                        let mode_names = self.module_modes[self.active_module].clone();
                        self.hoist_block_children(*span, &mut scope, &mode_names)?;
                        self.seed_reach_exports(*span, &mut scope);
                        self.locals.push(scope);
                        self.exec_with_handler(*span, actions, frame)
                    })();
                    let scope = self.locals.pop().expect("begin scope");
                    let destroy = self.destroy_scope_objects(&scope);
                    let flow = match result {
                        Ok(Flow::Exit(None)) => Flow::Normal,
                        Ok(flow) => flow,
                        Err(error) => return Err(error),
                    };
                    if matches!(flow, Flow::Normal) {
                        destroy?;
                    }
                    if !matches!(flow, Flow::Normal) {
                        return Ok(flow);
                    }
                }
                ir::Stmt::Empty { .. } => {}
                ir::Stmt::Cause { name, span } => {
                    return Err(Error::raised(name, *span));
                }
                ir::Stmt::Module {
                    label,
                    declarations,
                    actions,
                    span,
                } => {
                    let flow =
                        self.exec_nested_module(label.as_deref(), declarations, actions, *span)?;
                    if !matches!(flow, Flow::Normal) {
                        return Ok(flow);
                    }
                }
                ir::Stmt::Handled { action, span } => {
                    let flow = self.exec_with_handler(
                        *span,
                        std::slice::from_ref(action.as_ref()),
                        frame,
                    )?;
                    if !matches!(flow, Flow::Normal) {
                        return Ok(flow);
                    }
                }
            }
        }
        Ok(Flow::Normal)
    }
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 }.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}
