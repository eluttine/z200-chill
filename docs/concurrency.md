# Concurrency status

The interpreter is the semantic reference and the only backend that currently
executes these constructs. The LLVM concurrency plan is in
[llvm-concurrency.md](llvm-concurrency.md).

`z200c` implements a single-threaded cooperative concurrency runtime.

## Implemented

- `PROCESS (params)` definitions with `IN` and `LOC` parameters.
- `START` as both an action and an expression returning an `INSTANCE`.
- `STOP`, `THIS`, and `INSTANCE` values.
- Cooperative round-robin scheduling, yielding at action boundaries.
- FIFO fair ready queues in interpreter and LLVM runtime; task workers yield
  between queued jobs.
- Priority ordering for event wake-ups, buffer messages/delayed senders,
  pending signals across `RECEIVE CASE` alternatives, and task component calls
  (`obj.Proc(...) PRIORITY expr`); FIFO among equal priorities.
- Shared module-level locations across process activations.
- Shared reference-allocation storage, so references and allocated objects created in one
  process remain valid in another.
- Process names resolve in the active module scope, so duplicate process names in
  different modules do not shadow one another.
- Per-process locals, parameters, and interpreter state.
- Process `ON` handlers.
- `EVENT` and `EVENT(n)` modes.
- `DELAY event [PRIORITY expr];`, `DELAY CASE`, and `CONTINUE event;`.
- Delay-case alternatives can wait on multiple events; continuation wakes the
  highest-priority waiter, FIFO among ties.
- `SIGNAL name [= (modes)] [TO process-name];`.
- `SEND signal [(values)] [TO instance] [PRIORITY expr];`.
- `RECEIVE CASE [SET instance;] ... [ELSE ...] ESAC`.
- Targeted signals, pending targeted messages, sender instance capture, and
  process-name restrictions.
- `BUFFER [(length)] element-mode`.
- Buffered send/receive, capacity blocking, delayed senders, FIFO ordering among
  equal priorities, and send priorities.
- Region module mutual exclusion for calls to procedures defined in a `REGION`.
- Region object modes with per-object mutually exclusive component method calls.
- Task object modes with a per-object task worker:
  - async queued component procedure calls,
  - task procedures restricted to `IN` parameters and no result,
  - direct field access serialized against task methods,
  - `TERMINATE` stopping an allocated task worker.
- `DURATION`, `TIME`, `MILLISECS`, `SECS`, `MINUTES`, `HOURS`, `DAYS`, and `ABSTIME`.
- Relative timing: `AFTER duration [DELAY] IN actions TIMEOUT actions END`.
- Absolute timing: `AT time IN actions TIMEOUT actions END`.
- Cyclic timing: `CYCLE duration IN actions END`.
- Scheduler deadlines, timeout cancellation of blocking waits, and a non-busy-wait
  sleep path when only timed waiters remain.
- Grant encoding preserves module, region, and task object mode kinds.

## End-to-end example

`examples/pipeline` is the concurrency integration application. It combines
bounded buffers, producers/workers/collector processes, region-object statistics,
signals, targeted sends, receive `SET`, relative timing, and a watchdog, then
asserts end-to-end delivery invariants.

## Current limitations

- The main module body runs as a scheduler coroutine alongside spawned
  processes, yielding at action boundaries and blocking through the same
  wait/receive/timer paths as ordinary processes.
- Every `DO`/`DO FOR`/`DO FOR EVER` iteration yields once, so single-statement process
  loops remain cooperative.
- `Z200C_MAX_PROCESS_STEPS=N` stops the scheduler after roughly N process resumes. It is
  intended for bounded validation of otherwise infinite concurrency examples.
  Set `Z200C_STEP_REPORT=1` to print the step count and remaining scheduler state
  to stderr when the bound is reached.
- Main-process `DELAY`/timed `DELAY`, `DELAY CASE`, and `RECEIVE CASE` suspend the
  main coroutine through the cooperative scheduler until woken.
- Cooperative `DELAY` inside region-mode procedures commits the method-local object
  state, releases its region/object locks, waits, then reacquires the locks and reloads
  the object state. Component event identities are keyed by module, object name, and
  event name so signaling works across process forks.
- At program end the scheduler drains ready and timed processes, then static object
  destructors run, task workers are stopped, and remaining scheduler state is cleared.
  Pending region/object/buffer waits are reported as deadlock, with counts of
  blocked processes and blocked receivers in the diagnostic.
- Main-process `STOP` termination immediately abandons queued processes and skips
  remaining module bodies.
- Timeouts are enforced at timeoutable points (`DELAY`, `DELAY CASE`, `RECEIVE`,
  buffer sends, region/task waits, `WAIT`, `EXPIRED`, and `CYCLE` endpoints), not
  during arbitrary long-running computation. Multiple nested time supervisions are
  tracked per process; the earliest active expiry wins and is matched to its timing
  handler. `AFTER ... DELAY` initiates its supervision only at the next timeoutable
  point reachable from its single action.
- Region-call timeout supervision is implemented for region/task lock waits in
  both the interpreter and LLVM runtime.
- Task-object workers are stopped by `TERMINATE` or when a statically declared task
  object's enclosing scope ends.
- Buffer grant encoding supports referable element modes, including structure modes.
- Signal `TO process-name` matching uses the process definition name; process
  instance values do not carry separate dynamic names.
- Scheduler fairness is a deterministic FIFO round-robin guarantee: runnable
  processes are never starved, and task workers yield between jobs. Scheduling
  remains cooperative (preemption at action boundaries), not OS-thread
  parallel execution.
- Process definitions outside the module declaration list are not supported.
- Generic process and region templates are supported; template instances expand before
  semantic analysis.
## Scheduler guarantees

- **Ready queue fairness**: the ready queue is FIFO round-robin in both the
  interpreter and LLVM runtime. A process yielding at an action boundary is
  placed at the tail; newly started/woken processes are appended at the tail.
  Task workers yield after each queued job.
- **Event priorities**: `CONTINUE` wakes the highest-priority waiter on the
  event, FIFO among equal priorities.
- **Signal priorities**: pending signals are ordered highest priority first,
  FIFO among ties. `RECEIVE CASE` selects the highest-priority eligible pending
  signal across its alternatives.
- **Buffer priorities**: stored values and delayed senders are selected highest
  priority first, FIFO among ties. Receiving a stored value re-activates the
  highest-priority delayed sender when space becomes available.
- **Task call priorities**: `obj.Proc(...) PRIORITY expr` is accepted only for
  task-mode component calls, requires an integer expression, and is rejected at
  runtime if negative. The task worker selects queued jobs highest priority
  first, FIFO among ties.
- **Region/object locks**: waiters are released FIFO in the cooperative model.
- Priorities are non-negative integers; adding priority to a non-task method
  call is a static error.

## Scheduler stress testing

`Z200C_YIELD_INTERVAL=n` changes the cooperative yield cadence for testing. The default
is `1` (yield at every action). The CLI integration suite runs `examples/pipeline` with
several intervals to exercise different interleavings while asserting the same
end-to-end invariants.

The scheduler is an execution foundation for the supported subset, not yet a complete
implementation of Z.200 clause 11.
