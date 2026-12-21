# LLVM backend: concurrency and region/task design

Status: **phases 1-3 implemented**. The runtime scheduler, process stacks,
`PROCESS`/`START`/`STOP`, events, `DELAY`, `CONTINUE`, `DELAY CASE`, timers,
signals, buffers, targeted sends, `THIS`/`INSTANCE`, `RECEIVE CASE SET`, region
mutual exclusion, and task-object calls work. `examples/pipeline` runs under
`--llvm`. Nested `START` works because process bodies do not pump
synchronously; persistent task workers are implemented, while full termination
semantics remain. This note defines the runtime and codegen model.

The interpreter is the semantic reference. The C backend intentionally stays
sequential; concurrency is an LLVM backend feature backed by the shared runtime
library.

## Goals

Support the same cooperative semantics as the interpreter:

- `PROCESS` definitions, `START`, `STOP`, `THIS`, `INSTANCE`.
- `EVENT`, `DELAY`, `DELAY CASE`, `CONTINUE`, priorities.
- `SIGNAL`/`SEND`/`RECEIVE CASE`, targeted sends, buffered sends.
- `BUFFER` capacity and FIFO ordering.
- Relative, absolute, and cyclic timing.
- Region mutual exclusion for module calls and region object modes.
- Task object workers and serialized direct access.
- Per-process exception handlers and cleanup.
- Main-process blocking and deadlock reporting.

## Runtime model choice

### Option A: OS threads per process

Generated code calls a pthread-backed runtime:

- one OS thread per process,
- mutex/condition variables for events, buffers, regions, tasks,
- real parallelism and real time.

Problems:

- nondeterministic interleavings, making tests flaky,
- shared object access needs locking far beyond current semantics,
- exception `setjmp` state is per thread but region commit/reload rules must be
  reimplemented,
- large overhead per process,
- diverges substantially from the interpreter's round-robin model.

Rejected for the first implementation.

### Option B: cooperative stackful coroutines in the runtime

Use `ucontext_t` / `makecontext` / `swapcontext` on Linux:

- a scheduler with a FIFO ready queue,
- one stack per process,
- blocking operations swap back to the scheduler,
- timers wake sleepers when their deadline is reached,
- exceptions keep using `setjmp`/`longjmp` on the process stack.

This matches the interpreter closely, is deterministic, and needs no locks
inside generated code. Chosen.

`ucontext` is obsolescent but available on Linux/glibc, which is the supported
target. If it becomes unavailable, a small assembly or `corosensei`-style C
fallback can replace the context switch without changing the runtime ABI.

## Runtime API

Add a concurrency section to `runtime/z200rt.h`:

```c
typedef struct ZProcess ZProcess;
typedef struct ZEvent ZEvent;
typedef struct ZBuffer ZBuffer;
typedef struct ZInstance { ZProcess *process; } ZInstance;

void z_runtime_init(void);
void z_runtime_shutdown(void);
int64_t z_runtime_now(void);                 /* monotonic microseconds */

ZProcess *z_process_start(void (*entry)(void *), void *env, int64_t priority);
void z_process_yield(void);
void z_process_stop(void);
ZInstance z_process_this(void);
ZInstance z_process_instance(ZProcess *process);

void z_event_wait(ZEvent *event, int64_t priority, int64_t deadline);
void z_event_signal(ZEvent *event, int64_t priority_limit);
void z_event_continue(ZEvent *event);

void z_delay_until(int64_t deadline);
void z_delay_case(...);

void z_signal_send(...);
void z_receive_case(...);
void z_buffer_send(...);
void z_buffer_receive(...);

void z_region_enter(void *object);
void z_region_leave(void *object);
void z_task_enqueue(...);
```

The exact payload shapes are finalized during implementation; the important
property is that generated code only calls runtime functions, never manipulates
scheduler state directly.

### Process stacks

- Default stack size: 256 KiB, configurable with `Z200C_PROCESS_STACK`.
- `Z_PROCESS_STACK_OVERFLOW` guard page where possible.
- Repo tests can lower the size to exercise deep calls.

### Scheduler

- FIFO ready queue, round-robin (fair: yielded/woken processes go to the tail).
- Sleepers in a deadline-ordered binary heap.
- When no process is ready:
  - advance to the next deadline if one exists,
  - otherwise report deadlock if blocked waiters remain.
- `Z200C_MAX_PROCESS_STEPS` for bounded infinite programs, matching the
  interpreter. **Implemented**: process bodies yield between statements and loop
  iterations. `Z200C_STEP_REPORT=1` reports the step count and remaining
  ready/blocked/timer counts on stderr.
- Optional virtual-time mode for deterministic timer tests:
  `Z200C_VIRTUAL_TIME=1` advances to the next deadline without sleeping.
- Time supervision uses a per-process stack with earliest-expiry selection and
  timeout-id matching across nested timing handlers; `AFTER ... DELAY` pushes a
  pending supervision activated at the next timeoutable runtime wait.
- Priority guarantees: event wake-ups and delayed buffer senders select highest
  priority with FIFO ties; pending signals and mixed `RECEIVE CASE` alternatives
  select highest priority; task workers process jobs by priority and yield
  between jobs.

## Generated code

### Process definitions

Each `PROCESS` compiles to:

```llvm
define internal void @process_<module>_<name>(ptr %env)
```

`%env` is a generated structure holding `IN`/`LOC` start parameters and any
captured module context needed by the body.

`START P(args)`:

1. allocate `%env`,
2. store arguments,
3. call `z_process_start(@process_..., ptr %env, priority)`.

Process `ON` handlers wrap the body exactly like the existing function-level
exception handlers; handler state is per process because the runtime gives each
process its own stack.

### Events

An `EVENT` declaration becomes a zero-initialized runtime object in the
module's storage:

```llvm
@m0_ready = internal global %ZEvent zeroinitializer
```

`DELAY event PRIORITY p` calls `z_event_wait(ptr @m0_ready, p, deadline)`.
`CONTINUE` calls `z_event_continue`.

`DELAY CASE` passes a descriptor array of event pointers, priorities, and
deadlines. The runtime picks the winning alternative and returns an index that
generated code switches on.

### Signals and receives

Signal declarations get stable runtime ids (or a descriptor pointer). A `SEND`
passes:

- signal id,
- payload pointer and payload size,
- optional target instance,
- priority.

`RECEIVE CASE` passes a descriptor of alternatives; the runtime blocks the
process and writes the received payload into the destination locations.
Payload copying is byte-wise using generated sizes and mode-aware copy where
ownership is involved.

### Buffers

A `BUFFER` declaration allocates a runtime buffer descriptor with:

- element size,
- capacity,
- FIFO ring of payload bytes,
- sender and receiver wait queues.

`SEND buffer(values)` copies the payload into the ring or blocks. `RECEIVE CASE`
copies out and wakes the oldest blocked sender.

### Region locks

Region module calls and region-object method calls acquire a runtime lock keyed
by the module/region object identity:

```llvm
call void @z_region_enter(ptr <lock>)
call void @<method>(...)
call void @z_region_leave(ptr <lock>)
```

For cooperative `DELAY` inside a region/object method, the method wrapper must:

1. commit component state to the object,
2. release the lock,
3. wait,
4. reacquire the lock,
5. reload component state.

This mirrors the interpreter's region/object delay handling. Event and buffer
components are always referenced through the object storage rather than copied
into method locals, so waits remain visible across method calls. Region/task
lock waits honor the active `AFTER`/`AT` deadline and raise `Z200_TIMEOUT` when
the deadline expires, so region-call timeout supervision works.

### Task objects

A task object owns:

- a worker process,
- a FIFO of queued method calls,
- a lock for direct field access.

Method calls enqueue a descriptor and return immediately; the worker executes
them serially. Direct component reads/writes acquire the same lock. `TERMINATE`
and scope-exit destruction cancel queued calls and stop the worker after any
in-flight call finishes.

Task support depends on the process/event runtime and lands after regions.

### Main process

`main` becomes:

1. `z_runtime_init()`,
2. initialize globals and declared objects,
3. start the main module body as process 0,
4. run the scheduler until it is empty or deadlocked,
5. run static destructors,
6. `z_runtime_shutdown()`,
7. return the exit status.

`STOP` from the main process terminates the program: the runtime marks the main
process terminated, abandons queued processes, skips subsequent module bodies,
and skips the shutdown deadlock check. At normal shutdown the scheduler drains
ready and timed processes, then reports a deadlock if any process is still
blocked on an event, signal, buffer, region, or task lock. The message includes
counts of blocked processes and blocked receivers.

## Exceptions and cleanup

- Exceptions remain `setjmp`/`longjmp` based. Each process has its own handler
  stack because stacks are separate.
- Blocking operations must not run cleanup marks until the process resumes.
- Process exit runs the process's cleanup stack.
- Region/task locks held at process exit are released by the runtime before the
  process is reaped.
- `z_fail` inside a process uses that process's handler stack, not the main
  thread's.

## Phasing

### Phase 1: scheduler, processes, events, timers

- runtime scheduler and process stacks. **Implemented** with `ucontext`.
- `PROCESS`/`START`/`STOP`. **Implemented**; `THIS`/`INSTANCE` remain.
- Module-body execution with pump-at-`START`.
- `EVENT`, `DELAY`, `DELAY CASE`, `CONTINUE`. **Implemented**, including event
  lengths, priorities, and multi-event waits.
- `AFTER`/`AT`/`CYCLE` timing. **Implemented** with a per-process deadline
  stack and a private `Z200_TIMEOUT` exception for timeout handlers.
- Main-process `DELAY`/`DELAY CASE` blocking. **Implemented**; deadlock
  reporting remains generic.
- Starting a process from inside another process is supported: `START` only
  enqueues, and the scheduler is pumped from the main process/blocking points.

Target fixtures: `processes`, `events`, `timers`, `delay_case`,
`main_process_delay`, `main_process_interleaving`, `absolute_cycle`.

### Phase 2: signals and buffers

- `SIGNAL`, non-targeted `SEND`, and `RECEIVE CASE`. **Implemented** for scalar
  payloads, pending queues, priorities stored, and `ELSE`.
- Targeted sends, `RECEIVE CASE SET`, `THIS`/`INSTANCE`, and buffers.
  **Implemented** with FIFO/priority ordering and capacity blocking.

Target fixtures: `signals`, `send_to`, `send_priorities`, `receive_set`,
`signal_to_process`, `fifo_order`, `buffers`, `main_process_receive`.

### Phase 3: regions and task objects

- region module/object locks. **Implemented** with cooperative per-object locks
  and reentrant acquisition.
- task workers and direct-access serialization. **Implemented** with one
  long-lived worker process per task object, a FIFO job queue, idle queue
  blocking on the cooperative scheduler, and serialized direct access.

Target fixtures: `region_mutual_exclusion`, `region_object_modes`,
`region_repeated_calls`, task fixtures, `examples/pipeline`, and the external
region stack examples.

### Phase 4: generics/concurrency polish

- generic processes/regions beyond existing expansion,
- process stack overflow diagnostics,
- virtual time for deterministic tests.

## Test plan

- Port the interpreter concurrency fixtures as LLVM CLI tests.
- Run `examples/pipeline` under `--llvm` with several yield/step settings.
- Bounded external region workloads with `Z200C_MAX_PROCESS_STEPS`.
- Deadlock tests (`run_fail/receive_deadlock`) should produce a clear diagnostic.
- Exception inside a process should be caught by that process's handler.
- Region delay should release and reacquire locks (handshake regression).
- A region call waiting on a lock should run its enclosing `TIMEOUT` actions.

## Risks

- `ucontext` availability and portability.
- Stack size and overflow handling.
- Interaction between stack switching and `setjmp` handler state.
- Payload copying for owned modes in signals/buffers.
- Determinism versus real timers.
- Region/task semantics are the most intricate part; do not land them before the
  scheduler and blocking primitives are stable.
