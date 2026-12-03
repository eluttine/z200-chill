# LLVM persistent task worker design

Status: **persistent worker implemented**. This note defined the worker model;
the runtime now has long-lived per-object workers with queued jobs.

## Current behavior

- `object.TaskMethod(args)` packs the object pointer and arguments and enqueues a
  job on the object's worker.
- The first call lazily starts one worker process for the object.
- The worker executes jobs serially from a FIFO queue.
- Direct field access acquires the same per-object lock, and task methods keep
  the lock across `DELAY`, matching serialized direct-access semantics.
- Idle workers block on their queue on the cooperative scheduler.
- Program shutdown stops all workers after draining queued jobs.
- `TERMINATE` and scope-exit destruction call `z_task_stop`, which cancels queued
  jobs and wakes an idle worker so it can exit.
- A worker currently executing a job finishes that job before observing the stop
  flag.
- Exited workers remove their task entry from the runtime side table, so object
  storage can be reused.

## Target semantics

Match the interpreter:

- Each task object owns one worker process.
- Method calls enqueue a job and return immediately.
- The worker executes jobs serially.
- Direct field access is serialized against the worker.
- `TERMINATE` stops the worker after the interpreter's shutdown rules.
- Static task objects stop their worker when the enclosing scope ends.
- A blocked task method may release the object lock around `DELAY` and reacquire
  it on resume, as region methods already do.

## Runtime model

Add an opaque task object:

```c
typedef struct ZTaskJob {
    void (*entry)(void *);
    void *env;
    struct ZTaskJob *next;
} ZTaskJob;

typedef struct ZTask {
    ZTaskJob *head;
    ZTaskJob *tail;
    ZProcess *worker;
    int stopped;
    int running;
} ZTask;
```

Runtime API:

```c
ZTask *z_task_for(void *object);
void   z_task_enqueue(ZTask *task, void (*entry)(void *), const void *env, int64_t env_size);
void   z_task_stop(ZTask *task);
void   z_task_shutdown_all(void);
```

- `z_task_for` uses a side table keyed by object pointer, like
  `z_region_lock`.
- The first enqueue lazily starts a generic worker process.
- Enqueue copies the environment into runtime-owned memory; the worker frees it
  after the job entry returns.
- The worker blocks on an empty queue. Queue state must integrate with the
  scheduler so an empty worker does not spin.
- `z_task_shutdown_all` stops workers after queued jobs drain.
- `z_runtime_shutdown` calls it before the deadlock check.

## Generated code

For each task method, emit a job entry:

```llvm
define internal void @task_job_<mode>_<proc>(ptr %env)
```

The environment layout is:

```llvm
%task_env.<mode>.<proc> = type { ptr, <params...> }
```

The job entry:

1. loads `self` from field 0,
2. loads parameters,
3. calls `@moreta_<mode>_<proc>(ptr %self, <params...>)`,
4. returns.

`MethodCall` for a task object becomes:

1. evaluate arguments,
2. allocate the environment on the stack,
3. call `z_task_enqueue(z_task_for(object), @task_job_..., env, size)`,
4. return immediately.

The runtime copies the environment, so the caller stack can go away.

## Worker process

A generic runtime worker loop:

1. wait for a job,
2. call `job->entry(job->env)`,
3. free `job->env` and `job`,
4. repeat until stopped and the queue is empty.

The worker must run on the cooperative scheduler. Add a task-queue wait
primitive that blocks the worker process until a job is enqueued. This wait must
not be reported as a deadlock while the owning object is alive.

## Locking

- The worker acquires the per-object lock before each job and releases it after.
- Direct field access to a task object must acquire the same lock. This requires
  extending field read/write lowering for `LlvmType::Moreta(Task)` to bracket the
  access with `z_region_lock`/`z_lock_enter`/`z_lock_leave`.
- Method bodies keep the existing delay release/reacquire behavior.

## Shutdown and TERMINATE

- `TERMINATE(taskRef)`:
  - signals the worker to stop and cancels queued jobs,
  - lets an in-flight job finish,
  - drops object fields and frees storage.
- Scope exit for a statically declared task object:
  - requests worker shutdown and cancels queued jobs,
  - does not free static storage.
- Program shutdown:
  - stops all task workers,
  - then runs the existing deadlock check.

## Tests

- `task_object_modes.ch`: counters and completion signals.
- `task_direct_access.ch`: direct access while a task method is suspended.
- `static_task_shutdown.ch`: scope-exit worker shutdown.
- New tests:
  - queued calls execute in order,
  - direct access waits for the current job,
  - `TERMINATE` stops pending work and frees fields,
  - no deadlock false positive for idle workers,
  - `Z200C_RC_STATS=1` reports zero live payloads after shutdown.

## Risks

- Scheduler integration for a blocked worker queue.
- Worker lifetime versus static object destructors.
- Queue ownership on TERMINATE and program shutdown.
- Direct-field locking across moreta methods and task workers.
