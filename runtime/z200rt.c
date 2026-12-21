#define _POSIX_C_SOURCE 200809L
#define _XOPEN_SOURCE 700
#include "z200rt.h"
#include <ucontext.h>
#include <time.h>
#include <signal.h>
#include <sys/mman.h>
#include <unistd.h>

static ZRcEntry *z_rc_entries = NULL;

static size_t z_rc_live = 0;

/* --- Reference-counted payloads and string helpers ---------------------- */
size_t z_rc_live_count(void) {
    return z_rc_live;
}

static void z_rc_register(void *pointer) {
    if (pointer == NULL) { return; }
    ZRcEntry *entry = (ZRcEntry *)malloc(sizeof(ZRcEntry));
    if (entry == NULL) { abort(); }
    entry->pointer = pointer;
    entry->references = 1;
    entry->next = z_rc_entries;
    z_rc_entries = entry;
    z_rc_live++;
}

static void *z_rc_alloc(size_t size) {
    void *pointer = malloc(size);
    if (pointer == NULL) { abort(); }
    z_rc_register(pointer);
    return pointer;
}

static void *z_rc_realloc(void *pointer, size_t size) {
    void *resized = realloc(pointer, size);
    if (resized == NULL) { abort(); }
    if (resized != pointer) {
        for (ZRcEntry *entry = z_rc_entries; entry != NULL; entry = entry->next) {
            if (entry->pointer == pointer) {
                entry->pointer = resized;
                break;
            }
        }
    }
    return resized;
}

static void z_rc_retain(void *pointer) {
    if (pointer == NULL) { return; }
    for (ZRcEntry *entry = z_rc_entries; entry != NULL; entry = entry->next) {
        if (entry->pointer == pointer) {
            entry->references++;
            return;
        }
    }
}

static void z_rc_release(void *pointer) {
    if (pointer == NULL) { return; }
    ZRcEntry **link = &z_rc_entries;
    while (*link != NULL) {
        ZRcEntry *entry = *link;
        if (entry->pointer == pointer) {
            if (--entry->references == 0) {
                *link = entry->next;
                free(entry);
                free(pointer);
                z_rc_live--;
            }
            return;
        }
        link = &entry->next;
    }
}

void z_string_assign(const char **target, const char *value) {
    if (*target == value) { return; }
    z_rc_retain((void *)value);
    z_rc_release((void *)*target);
    *target = value;
}

void z_string_drop(const char *value) {
    z_rc_release((void *)value);
}

void z_string_drop_slot(void *slot) {
    z_string_drop(*(const char **)slot);
}

const char *z_concat(const char *a, const char *b) {
    size_t la = strlen(a);
    size_t lb = strlen(b);
    char *out = (char *)z_rc_alloc(la + lb + 1);
    memcpy(out, a, la);
    memcpy(out + la, b, lb);
    out[la + lb] = '\0';
    return out;
}

const char *z_readline(void) {
    size_t cap = 256;
    size_t len = 0;
    char *buffer = (char *)z_rc_alloc(cap);
    int ch;
    while ((ch = getchar()) != EOF && ch != '\n') {
        if (len + 1 >= cap) {
            cap *= 2;
            buffer = (char *)z_rc_realloc(buffer, cap);
        }
        buffer[len++] = (char)ch;
    }
    if (len > 0 && buffer[len - 1] == '\r') { len--; }
    buffer[len] = '\0';
    return buffer;
}

static const char *z_exception_name = "";
static const char *z_current_file = NULL;
static int64_t z_current_line = 0;
static int64_t z_current_column = 0;

void z_set_location(const char *file, int64_t line, int64_t column) {
    z_current_file = file;
    z_current_line = line;
    z_current_column = column;
}

const char *z_exception_current(void) {
    return z_exception_name;
}

static ZCleanup *z_cleanups = NULL;

ZCleanup *z_cleanup_mark(void) {
    return z_cleanups;
}

void z_cleanup_push(ZDropFn drop, void *value) {
    ZCleanup *entry = (ZCleanup *)malloc(sizeof(ZCleanup));
    if (entry == NULL) { abort(); }
    entry->drop = drop;
    entry->value = value;
    entry->prev = z_cleanups;
    z_cleanups = entry;
}

void z_cleanup_run(ZCleanup *mark) {
    while (z_cleanups != mark) {
        ZCleanup *entry = z_cleanups;
        z_cleanups = entry->prev;
        entry->drop(entry->value);
        free(entry);
    }
}

static ZHandler *z_handlers = NULL;

ZHandler *z_handler_current(void) {
    return z_handlers;
}

void z_handler_set(ZHandler *handler) {
    z_handlers = handler;
}

size_t z_handler_size(void) {
    return sizeof(ZHandler);
}

void z_handler_init(ZHandler *handler, ZCleanup *cleanup) {
    handler->cleanup = cleanup;
    handler->prev = z_handlers;
    z_handlers = handler;
}

void z_handler_leave(ZHandler *handler) {
    z_handlers = handler->prev;
}

void *z_handler_env(ZHandler *handler) {
    return &handler->env;
}

void z_throw(const char *name) {
    z_exception_name = name;
    if (z_handlers != NULL) {
        z_cleanup_run(z_handlers->cleanup);
        longjmp(z_handlers->env, 1);
    }
    fprintf(stderr, "unhandled exception: %s\n", name);
    exit(1);
}

void z_fail(const char *code, const char *message) {
    if (z_handlers != NULL) {
        z_exception_name = code;
        z_cleanup_run(z_handlers->cleanup);
        longjmp(z_handlers->env, 1);
    }
    if (z_current_file != NULL) {
        fprintf(stderr, "%s:%lld:%lld: %s: %s\n", z_current_file, (long long)z_current_line, (long long)z_current_column, code, message);
    } else {
        fprintf(stderr, "%s: %s\n", code, message);
    }
    exit(1);
}

static void z_fail_record_index(int64_t index) {
    char message[96];
    snprintf(message, sizeof(message), "record index `%lld` is out of range", (long long)index);
    z_fail("RANGEFAIL", message);
}

typedef struct ZTimeSupervision {
    int64_t id;
    int64_t deadline;
    int64_t pending_ms;
    int pending;
} ZTimeSupervision;

typedef struct ZProcess {
    ucontext_t context;
    void *stack;
    size_t stack_size;
    void (*entry)(void *);
    void *env;
    ZHandler *handlers;
    ZCleanup *cleanups;
    ZCleanup *cleanup_base;
    ZTimeSupervision deadlines[64];
    int deadline_depth;
    int done;
    int is_task;
    int is_main;
    struct ZProcess *next;
} ZProcess;

typedef struct ZStackRegion {
    void *base;
    size_t size;
    size_t guard;
    struct ZStackRegion *next;
} ZStackRegion;

static ZStackRegion *z_stack_regions = NULL;
static char *z_alt_stack = NULL;

static void z_stack_signal_handler(int signal_number, siginfo_t *info, void *context) {
    (void)signal_number;
    (void)context;
    const char *address = (const char *)info->si_addr;
    for (ZStackRegion *region = z_stack_regions; region != NULL; region = region->next) {
        const char *guard_start = (const char *)region->base;
        const char *guard_end = guard_start + region->guard;
        if (address >= guard_start && address < guard_end) {
            const char message[] = "STACKOVERFLOW: process stack overflow\n";
            write(2, message, sizeof(message) - 1);
            _exit(1);
        }
    }
    const char message[] = "SIGNAL: segmentation fault\n";
    write(2, message, sizeof(message) - 1);
    _exit(1);
}

static void z_install_stack_signal_handler(void) {
    if (z_alt_stack != NULL) {
        return;
    }
    long stack_size = sysconf(_SC_SIGSTKSZ);
    if (stack_size < 16384) {
        stack_size = 16384;
    }
    z_alt_stack = (char *)malloc((size_t)stack_size);
    if (z_alt_stack == NULL) {
        return;
    }
    stack_t alt_stack;
    memset(&alt_stack, 0, sizeof(alt_stack));
    alt_stack.ss_sp = z_alt_stack;
    alt_stack.ss_size = (size_t)stack_size;
    sigaltstack(&alt_stack, NULL);
    struct sigaction action;
    memset(&action, 0, sizeof(action));
    action.sa_sigaction = z_stack_signal_handler;
    action.sa_flags = SA_SIGINFO | SA_ONSTACK;
    sigemptyset(&action.sa_mask);
    sigaction(SIGSEGV, &action, NULL);
    sigaction(SIGBUS, &action, NULL);
}

static void z_stack_register(void *base, size_t size, size_t guard) {
    ZStackRegion *region = (ZStackRegion *)malloc(sizeof(ZStackRegion));
    if (region == NULL) {
        z_fail("SPACEFAIL", "out of memory tracking process stack");
    }
    region->base = base;
    region->size = size;
    region->guard = guard;
    region->next = z_stack_regions;
    z_stack_regions = region;
}

static void z_stack_release(void *base) {
    ZStackRegion **link = &z_stack_regions;
    while (*link != NULL) {
        ZStackRegion *region = *link;
        if (region->base == base) {
            *link = region->next;
            free(region);
            return;
        }
        link = &region->next;
    }
}

typedef struct ZTimer {
    int64_t deadline;
    struct ZWaitGroup *group;
    struct ZTimer *next;
} ZTimer;

typedef struct ZWaitGroup {
    ZProcess *process;
    int32_t index;
    int done;
    int timed_out;
    int64_t deadline;
    ZTimer *timer;
    int64_t *values;
    int64_t max_values;
    int64_t value_count;
    ZProcess *sender;
} ZWaitGroup;

typedef struct ZSignalWaiter {
    ZWaitGroup *group;
    int32_t index;
    int32_t has_target;
    ZProcess *target;
    uint64_t sequence;
    struct ZSignalWaiter *next;
} ZSignalWaiter;

struct ZBufferMessage {
    int64_t *values;
    int64_t count;
    int64_t priority;
    uint64_t sequence;
    ZProcess *sender;
    struct ZBufferMessage *next;
};

typedef struct ZLockWaiter {
    ZProcess *process;
    struct ZLockWaiter *next;
} ZLockWaiter;

typedef struct ZLockEntry {
    void *object;
    ZLock lock;
    struct ZLockEntry *next;
} ZLockEntry;

static ZLockEntry *z_lock_entries = NULL;

typedef struct ZTaskJob {
    void (*entry)(void *);
    void *env;
    int64_t priority;
    uint64_t sequence;
    struct ZTaskJob *next;
} ZTaskJob;

struct ZTask {
    void *object;
    ZTaskJob *head;
    ZTaskJob *tail;
    ZProcess *worker;
    int stopped;
    int waiting;
    struct ZTask *next;
};

static ZTask *z_tasks = NULL;
static uint64_t z_task_sequence = 0;

struct ZBufferWaiter {
    ZWaitGroup *group;
    int32_t index;
    int32_t is_sender;
    int64_t priority;
    uint64_t sequence;
    int64_t *values;
    int64_t value_count;
    struct ZBufferWaiter *next;
};

struct ZSignalMessage {
    int64_t *values;
    int64_t count;
    int64_t priority;
    uint64_t sequence;
    ZProcess *sender;
    int32_t has_target;
    ZProcess *target;
    ZSignalMessage *next;
};

struct ZEventWaiter {
    ZWaitGroup *group;
    int32_t index;
    int64_t priority;
    uint64_t sequence;
    struct ZEventWaiter *next;
};

static ucontext_t z_scheduler_context;
static ZProcess *z_current_process = NULL;
static int z_blocked_processes = 0;
static int z_blocked_receivers = 0;
static int64_t z_max_process_steps = 0;
static int64_t z_process_steps = 0;
static int z_step_limit_reached = 0;
static ZProcess *z_ready_head = NULL;
static ZProcess *z_ready_tail = NULL;

static ZHandler *z_main_handlers = NULL;
static ZCleanup *z_main_cleanups = NULL;
static int z_runtime_initialized = 0;
static int z_runtime_terminated = 0;
static int z_main_process_done = 0;

static size_t z_process_stack_size(void) {
    const char *value = getenv("Z200C_PROCESS_STACK");
    if (value != NULL) {
        long parsed = strtol(value, NULL, 10);
        if (parsed >= 16384) {
            return (size_t)parsed;
        }
    }
    return 256 * 1024;
}

static void z_ready_push(ZProcess *process) {
    process->next = NULL;
    if (z_ready_tail == NULL) {
        z_ready_head = process;
        z_ready_tail = process;
    } else {
        z_ready_tail->next = process;
        z_ready_tail = process;
    }
}

static ZProcess *z_ready_pop(void) {
    ZProcess *process = z_ready_head;
    if (process == NULL) {
        return NULL;
    }
    z_ready_head = process->next;
    if (z_ready_head == NULL) {
        z_ready_tail = NULL;
    }
    process->next = NULL;
    return process;
}

static void z_process_trampoline(unsigned int low, unsigned int high) {
    uintptr_t address = ((uintptr_t)high << 32) | (uintptr_t)low;
    ZProcess *process = (ZProcess *)address;
    process->cleanup_base = z_cleanups;
    process->entry(process->env);
    process->done = 1;
    process->handlers = z_handlers;
    process->cleanups = z_cleanups;
    swapcontext(&process->context, &z_scheduler_context);
}

static uint64_t z_waiter_sequence = 0;
static void z_wait_process(void);
static ZTimer *z_timers = NULL;
static ZTimeSupervision z_deadline_stack[64];
static int z_deadline_depth = 0;
static ZTimeSupervision z_main_deadlines[64];
static int z_main_deadline_depth = 0;
static int64_t z_timeout_sequence = 1;
static int64_t z_last_timeout_id_value = -1;
static int z_main_woken = 0;
static ZProcess *z_last_sender_process = NULL;

static int z_virtual_time = 0;
static int64_t z_virtual_now_ms = 0;

static int64_t z_real_now_ms(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (int64_t)now.tv_sec * 1000 + now.tv_nsec / 1000000;
}

static int64_t z_now_ms(void) {
    if (z_virtual_time) {
        return z_virtual_now_ms;
    }
    return z_real_now_ms();
}

int64_t z_runtime_now(void) {
    return z_now_ms();
}

void z_deadline_push(int64_t deadline_ms) {
    (void)z_timeout_push(deadline_ms);
}

void z_deadline_pop(void) {
    if (z_deadline_depth > 0) {
        z_deadline_depth--;
    }
}

int64_t z_timeout_push(int64_t deadline_ms) {
    int64_t id = z_timeout_sequence++;
    if (z_deadline_depth < 64) {
        ZTimeSupervision *slot = &z_deadline_stack[z_deadline_depth++];
        slot->id = id;
        slot->deadline = deadline_ms;
        slot->pending_ms = 0;
        slot->pending = 0;
    }
    return id;
}

int64_t z_timeout_push_pending(int64_t duration_ms) {
    int64_t id = z_timeout_sequence++;
    if (z_deadline_depth < 64) {
        ZTimeSupervision *slot = &z_deadline_stack[z_deadline_depth++];
        slot->id = id;
        slot->deadline = INT64_MAX;
        slot->pending_ms = duration_ms > 0 ? duration_ms : 0;
        slot->pending = 1;
    }
    return id;
}

void z_timeout_pop(int64_t id) {
    for (int index = 0; index < z_deadline_depth; index++) {
        if (z_deadline_stack[index].id == id) {
            for (int next = index + 1; next < z_deadline_depth; next++) {
                z_deadline_stack[next - 1] = z_deadline_stack[next];
            }
            z_deadline_depth--;
            return;
        }
    }
}

static void z_timeout_activate_pending(void) {
    int64_t now = z_now_ms();
    for (int index = 0; index < z_deadline_depth; index++) {
        ZTimeSupervision *slot = &z_deadline_stack[index];
        if (slot->pending) {
            slot->pending = 0;
            slot->deadline = now + slot->pending_ms;
        }
    }
}

static int64_t z_current_deadline(void) {
    z_timeout_activate_pending();
    int64_t best = INT64_MAX;
    int64_t best_sequence = INT64_MAX;
    for (int index = 0; index < z_deadline_depth; index++) {
        ZTimeSupervision *slot = &z_deadline_stack[index];
        if (!slot->pending && slot->deadline < best) {
            best = slot->deadline;
            best_sequence = slot->id;
        } else if (!slot->pending && slot->deadline == best && slot->id < best_sequence) {
            best_sequence = slot->id;
        }
    }
    return best;
}

int64_t z_timeout_expire(void) {
    z_timeout_activate_pending();
    int64_t now = z_now_ms();
    int best_index = -1;
    int64_t best_deadline = INT64_MAX;
    for (int index = 0; index < z_deadline_depth; index++) {
        ZTimeSupervision *slot = &z_deadline_stack[index];
        if (slot->pending || slot->deadline > now) {
            continue;
        }
        if (best_index < 0
            || slot->deadline < best_deadline
            || (slot->deadline == best_deadline
                && slot->id < z_deadline_stack[best_index].id)) {
            best_index = index;
            best_deadline = slot->deadline;
        }
    }
    if (best_index < 0) {
        return -1;
    }
    int64_t id = z_deadline_stack[best_index].id;
    for (int next = best_index + 1; next < z_deadline_depth; next++) {
        z_deadline_stack[next - 1] = z_deadline_stack[next];
    }
    z_deadline_depth--;
    z_last_timeout_id_value = id;
    return id;
}

int64_t z_last_timeout_id(void) {
    return z_last_timeout_id_value;
}

static void z_timer_register(ZWaitGroup *group, int64_t deadline) {
    if (deadline == INT64_MAX) {
        return;
    }
    ZTimer *timer = (ZTimer *)malloc(sizeof(ZTimer));
    if (timer == NULL) {
        z_fail("ALLOCATEFAIL", "out of memory registering a timer");
    }
    timer->deadline = deadline;
    timer->group = group;
    timer->next = z_timers;
    z_timers = timer;
    group->deadline = deadline;
    group->timer = timer;
}

static void z_timer_cancel(ZWaitGroup *group) {
    ZTimer **cursor = &z_timers;
    while (*cursor != NULL) {
        ZTimer *timer = *cursor;
        if (timer == group->timer) {
            *cursor = timer->next;
            free(timer);
            group->timer = NULL;
            return;
        }
        cursor = &timer->next;
    }
    group->timer = NULL;
}

static int z_timer_next(int64_t *deadline) {
    ZTimer *timer = z_timers;
    int found = 0;
    int64_t best = INT64_MAX;
    while (timer != NULL) {
        if (!timer->group->done && timer->deadline < best) {
            best = timer->deadline;
            found = 1;
        }
        timer = timer->next;
    }
    if (found && deadline != NULL) {
        *deadline = best;
    }
    return found;
}

static void z_timer_expire(int64_t now) {
    ZTimer **cursor = &z_timers;
    while (*cursor != NULL) {
        ZTimer *timer = *cursor;
        if (timer->deadline <= now) {
            *cursor = timer->next;
            ZWaitGroup *group = timer->group;
            free(timer);
            group->timer = NULL;
            if (!group->done) {
                group->done = 1;
                group->timed_out = 1;
                group->index = -1;
                if (group->process != NULL) {
                    z_ready_push(group->process);
                } else {
                    z_main_woken = 1;
                }
            }
            continue;
        }
        cursor = &timer->next;
    }
}

static void z_advance_timers(void) {
    int64_t deadline;
    if (!z_timer_next(&deadline)) {
        return;
    }
    if (z_virtual_time) {
        if (deadline > z_virtual_now_ms) {
            z_virtual_now_ms = deadline;
        }
    } else {
        int64_t now = z_now_ms();
        if (deadline > now) {
            struct timespec sleep_for;
            sleep_for.tv_sec = (time_t)((deadline - now) / 1000);
            sleep_for.tv_nsec = (long)(((deadline - now) % 1000) * 1000000);
            nanosleep(&sleep_for, NULL);
        }
    }
    z_timer_expire(z_now_ms());
}

void z_sleep_ms(int64_t milliseconds) {
    ZProcess *process = z_current_process;
    z_timeout_activate_pending();
    int64_t now = z_now_ms();
    int64_t sleep_deadline = now + milliseconds;
    int64_t timeout_deadline = z_current_deadline();
    int64_t wake_deadline = timeout_deadline < sleep_deadline ? timeout_deadline : sleep_deadline;
    if (wake_deadline <= now) {
        if (timeout_deadline <= now && z_timeout_expire() >= 0) {
            z_fail("Z200_TIMEOUT", "time supervision expired");
        }
        if (milliseconds <= 0) {
            return;
        }
    }
    ZWaitGroup group;
    group.process = process;
    group.index = 0;
    group.done = 0;
    group.timed_out = 0;
    group.deadline = INT64_MAX;
    group.timer = NULL;
    z_timer_register(&group, wake_deadline);
    if (process == NULL) {
        while (!group.done) {
            z_runtime_pump();
            if (group.done) {
                break;
            }
            z_timer_expire(z_now_ms());
            if (!group.done) {
                struct timespec sleep_for = {0, 1000000};
                nanosleep(&sleep_for, NULL);
            }
        }
    } else {
        while (!group.done) {
            z_wait_process();
        }
    }
    z_timer_cancel(&group);
    if (timeout_deadline <= z_now_ms() && z_timeout_expire() >= 0) {
        z_fail("Z200_TIMEOUT", "time supervision expired");
    }
}

void z_expired(void) {
    z_timeout_activate_pending();
    if (z_timeout_expire() >= 0) {
        z_fail("Z200_TIMEOUT", "time supervision expired");
    }
}

void z_wait_deadline(void) {
    z_timeout_activate_pending();
    int64_t deadline = z_current_deadline();
    if (deadline == INT64_MAX) {
        z_fail("TIMERFAIL", "WAIT requires an active time supervision");
    }
    int64_t now = z_now_ms();
    if (deadline > now) {
        z_sleep_ms(deadline - now);
    }
    if (z_timeout_expire() >= 0) {
        z_fail("Z200_TIMEOUT", "time supervision expired");
    }
    z_fail("Z200_TIMEOUT", "time supervision expired");
}

int64_t z_abs_time(int64_t year, int64_t month, int64_t day, int64_t hour, int64_t minute, int64_t second) {
    int64_t y = year - (month <= 2 ? 1 : 0);
    int64_t era = (y >= 0 ? y : y - 399) / 400;
    int64_t yoe = y - era * 400;
    int64_t m = month + (month > 2 ? -3 : 9);
    int64_t doy = (153 * m + 2) / 5 + day - 1;
    int64_t doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    int64_t days = era * 146097 + doe - 719468;
    return (days * 86400 + hour * 3600 + minute * 60 + second) * 1000;
}

int64_t z_inttime_component(int64_t milliseconds, int64_t component) {
    int64_t total_seconds = milliseconds >= 0
        ? milliseconds / 1000
        : -((-milliseconds + 999) / 1000);
    int64_t days;
    int64_t seconds_of_day;
    if (total_seconds >= 0) {
        days = total_seconds / 86400;
        seconds_of_day = total_seconds % 86400;
    } else {
        days = -((-total_seconds + 86399) / 86400);
        seconds_of_day = total_seconds - days * 86400;
    }
    int64_t z = days + 719468;
    int64_t era = (z >= 0 ? z : z - 146096) / 146097;
    int64_t doe = z - era * 146097;
    int64_t yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    int64_t year = yoe + era * 400;
    int64_t doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    int64_t mp = (5 * doy + 2) / 153;
    int64_t day = doy - (153 * mp + 2) / 5 + 1;
    int64_t month = mp < 10 ? mp + 3 : mp - 9;
    if (month <= 2) {
        year += 1;
    }
    switch (component) {
        case 0:
            return year;
        case 1:
            return month;
        case 2:
            return day;
        case 3:
            return seconds_of_day / 3600;
        case 4:
            return (seconds_of_day % 3600) / 60;
        default:
            return seconds_of_day % 60;
    }
}

static void z_event_wait_begin(ZEvent *event, ZWaitGroup *group, int32_t index, int64_t priority) {
    ZEventWaiter *waiter = (ZEventWaiter *)calloc(1, sizeof(ZEventWaiter));
    if (waiter == NULL) {
        z_fail("ALLOCATEFAIL", "out of memory waiting on an event");
    }
    waiter->group = group;
    waiter->index = index;
    waiter->priority = priority;
    waiter->sequence = z_waiter_sequence++;
    if (event->length > 0 && event->count >= event->length) {
        z_fail("DELAYFAIL", "event length exceeded");
    }
    waiter->next = event->waiters;
    event->waiters = waiter;
    event->count++;
}

static void z_event_wait_remove(ZEvent *event, ZWaitGroup *group) {
    ZEventWaiter **cursor = &event->waiters;
    while (*cursor != NULL) {
        ZEventWaiter *waiter = *cursor;
        if (waiter->group == group) {
            *cursor = waiter->next;
            if (event->count > 0) {
                event->count--;
            }
            free(waiter);
            return;
        }
        cursor = &waiter->next;
    }
}

static void z_event_wake_one(ZEvent *event) {
    ZEventWaiter *best = NULL;
    ZEventWaiter **cursor = &event->waiters;
    while (*cursor != NULL) {
        ZEventWaiter *waiter = *cursor;
        if (waiter->group->done) {
            cursor = &waiter->next;
            continue;
        }
        if (best == NULL || waiter->priority > best->priority
            || (waiter->priority == best->priority && waiter->sequence < best->sequence)) {
            best = waiter;
        }
        cursor = &waiter->next;
    }
    if (best == NULL) {
        return;
    }
    ZWaitGroup *group = best->group;
    if (group->done) {
        return;
    }
    group->done = 1;
    group->index = best->index;
    if (group->process != NULL) {
        z_ready_push(group->process);
    }
}

void z_event_continue(ZEvent *event) {
    z_event_wake_one(event);
}

static void z_wait_process(void) {
    ZProcess *process = z_current_process;
    if (process == NULL) {
        return;
    }
    process->handlers = z_handlers;
    process->cleanups = z_cleanups;
    process->deadline_depth = z_deadline_depth;
    memcpy(process->deadlines, z_deadline_stack, sizeof(process->deadlines));
    z_blocked_processes++;
    swapcontext(&process->context, &z_scheduler_context);
    z_blocked_processes--;
    z_handlers = process->handlers;
    z_cleanups = process->cleanups;
    z_deadline_depth = process->deadline_depth;
    memcpy(z_deadline_stack, process->deadlines, sizeof(process->deadlines));
}

void z_event_init(ZEvent *event, int64_t length) {
    event->waiters = NULL;
    event->length = length;
    event->count = 0;
}

int32_t z_event_wait(ZEvent *event, int64_t priority) {
    z_timeout_activate_pending();
    ZProcess *process = z_current_process;
    ZWaitGroup group;
    group.process = process;
    group.index = 0;
    group.done = 0;
    group.timed_out = 0;
    group.deadline = z_current_deadline();
    group.timer = NULL;
    z_timer_register(&group, group.deadline);
    z_event_wait_begin(event, &group, 0, priority);
    if (process == NULL) {
        while (!group.done) {
            z_runtime_pump();
            z_timer_expire(z_now_ms());
            if (!group.done) {
                struct timespec sleep_for = {0, 1000000};
                nanosleep(&sleep_for, NULL);
            }
        }
    } else {
        while (!group.done) {
            z_wait_process();
        }
    }
    z_event_wait_remove(event, &group);
    z_timer_cancel(&group);
    return group.timed_out ? 1 : 0;
}

int32_t z_delay_case(ZEvent **events, int64_t count, int64_t priority) {
    z_timeout_activate_pending();
    ZProcess *process = z_current_process;
    if (process == NULL || count <= 0) {
        return -1;
    }
    ZWaitGroup group;
    group.process = process;
    group.index = -1;
    group.done = 0;
    group.timed_out = 0;
    group.deadline = z_current_deadline();
    group.timer = NULL;
    z_timer_register(&group, group.deadline);
    for (int64_t index = 0; index < count; index++) {
        ZEvent *event = events[index];
        z_event_wait_begin(event, &group, (int32_t)index, priority);
    }
    while (!group.done) {
        z_wait_process();
    }
    for (int64_t index = 0; index < count; index++) {
        z_event_wait_remove(events[index], &group);
    }
    z_timer_cancel(&group);
    return group.timed_out ? -1 : group.index;
}

static void z_signal_copy_values(ZWaitGroup *group, const int64_t *values, int64_t count) {
    int64_t limit = count < group->max_values ? count : group->max_values;
    for (int64_t index = 0; index < limit; index++) {
        group->values[index] = values[index];
    }
    group->value_count = limit;
}

/* --- Events, signals, buffers, and timing ----------------------------- */
void z_signal_send(ZSignal *signal, const int64_t *values, int64_t count, ZProcess *target, int64_t priority) {
    z_last_sender_process = z_current_process;
    ZSignalWaiter *best = NULL;
    ZSignalWaiter *cursor = signal->waiters;
    while (cursor != NULL) {
        if (!cursor->group->done
            && (target == NULL || cursor->group->process == target)
            && (!cursor->has_target || cursor->target == target)) {
            if (best == NULL || cursor->sequence < best->sequence) {
                best = cursor;
            }
        }
        cursor = cursor->next;
    }
    if (best != NULL) {
        best->group->done = 1;
        best->group->index = best->index;
        best->group->sender = z_current_process;
        z_last_sender_process = z_current_process;
        z_signal_copy_values(best->group, values, count);
        if (best->group->process != NULL) {
            z_ready_push(best->group->process);
        } else {
            z_main_woken = 1;
        }
        return;
    }
    ZSignalMessage *message = (ZSignalMessage *)calloc(1, sizeof(ZSignalMessage));
    if (message == NULL) {
        z_fail("ALLOCATEFAIL", "out of memory queuing a signal");
    }
    if (count > 0) {
        message->values = (int64_t *)malloc(sizeof(int64_t) * (size_t)count);
        if (message->values == NULL) {
            z_fail("ALLOCATEFAIL", "out of memory copying signal values");
        }
        memcpy(message->values, values, sizeof(int64_t) * (size_t)count);
    }
    message->count = count;
    message->priority = priority;
    message->sequence = z_waiter_sequence++;
    message->sender = z_current_process;
    message->has_target = target != NULL;
    message->target = target;
    ZSignalMessage **insert = &signal->pending;
    while (*insert != NULL
        && ((*insert)->priority > message->priority
            || ((*insert)->priority == message->priority
                && (*insert)->sequence < message->sequence))) {
        insert = &(*insert)->next;
    }
    message->next = *insert;
    *insert = message;
}

static void z_signal_remove_waiter(ZSignal *signal, ZWaitGroup *group) {
    ZSignalWaiter **cursor = &signal->waiters;
    while (*cursor != NULL) {
        ZSignalWaiter *waiter = *cursor;
        if (waiter->group == group) {
            *cursor = waiter->next;
            free(waiter);
            return;
        }
        cursor = &waiter->next;
    }
}

static ZSignalMessage *z_signal_best_pending(ZSignal *signal, ZProcess *process) {
    ZSignalMessage *best = NULL;
    ZSignalMessage *message = signal->pending;
    while (message != NULL) {
        if ((!message->has_target || message->target == process)
            && (best == NULL
                || message->priority > best->priority
                || (message->priority == best->priority
                    && message->sequence < best->sequence))) {
            best = message;
        }
        message = message->next;
    }
    return best;
}

static void z_signal_remove_pending(ZSignal *signal, ZSignalMessage *target) {
    ZSignalMessage **cursor = &signal->pending;
    while (*cursor != NULL) {
        if (*cursor == target) {
            *cursor = target->next;
            return;
        }
        cursor = &(*cursor)->next;
    }
}

int32_t z_receive(ZSignal **signals, int64_t count, int64_t *values, int64_t max_values, int block) {
    z_timeout_activate_pending();
    ZProcess *process = z_current_process;
    ZSignal *best_signal = NULL;
    ZSignalMessage *best = NULL;
    int64_t best_index = -1;
    for (int64_t index = 0; index < count; index++) {
        ZSignalMessage *candidate = z_signal_best_pending(signals[index], process);
        if (candidate == NULL) {
            continue;
        }
        if (best == NULL
            || candidate->priority > best->priority
            || (candidate->priority == best->priority
                && candidate->sequence < best->sequence)) {
            best = candidate;
            best_signal = signals[index];
            best_index = index;
        }
    }
    if (best != NULL) {
        z_signal_remove_pending(best_signal, best);
        int64_t limit = best->count < max_values ? best->count : max_values;
        for (int64_t value = 0; value < limit; value++) {
            values[value] = best->values[value];
        }
        free(best->values);
        free(best);
        return (int32_t)best_index;
    }
    if (!block) {
        return -1;
    }
    ZWaitGroup group;
    group.process = process;
    group.index = -1;
    group.done = 0;
    group.timed_out = 0;
    group.deadline = z_current_deadline();
    group.timer = NULL;
    group.values = values;
    group.max_values = max_values;
    group.value_count = 0;
    z_timer_register(&group, group.deadline);
    for (int64_t index = 0; index < count; index++) {
        ZSignalWaiter *waiter = (ZSignalWaiter *)calloc(1, sizeof(ZSignalWaiter));
        if (waiter == NULL) {
            z_fail("ALLOCATEFAIL", "out of memory waiting for a signal");
        }
        waiter->group = &group;
        waiter->index = (int32_t)index;
        waiter->has_target = 0;
        waiter->target = NULL;
        waiter->sequence = z_waiter_sequence++;
        waiter->next = signals[index]->waiters;
        signals[index]->waiters = waiter;
    }
    if (process == NULL) {
        while (!group.done) {
            z_runtime_pump();
            z_timer_expire(z_now_ms());
            if (!group.done) {
                struct timespec sleep_for = {0, 1000000};
                nanosleep(&sleep_for, NULL);
            }
        }
    } else {
        z_blocked_receivers++;
        while (!group.done) {
            z_wait_process();
        }
        z_blocked_receivers--;
    }
    for (int64_t index = 0; index < count; index++) {
        z_signal_remove_waiter(signals[index], &group);
    }
    z_timer_cancel(&group);
    return group.timed_out ? -1 : group.index;
}

static void z_buffer_enqueue(ZBuffer *buffer, int64_t *values, int64_t count, int64_t priority, ZProcess *sender) {
    ZBufferMessage *message = (ZBufferMessage *)calloc(1, sizeof(ZBufferMessage));
    if (message == NULL) {
        z_fail("ALLOCATEFAIL", "out of memory buffering a message");
    }
    message->values = values;
    message->count = count;
    message->priority = priority;
    message->sequence = z_waiter_sequence++;
    message->sender = sender;
    message->next = NULL;
    ZBufferMessage **cursor = &buffer->head;
    ZBufferMessage *previous = NULL;
    while (*cursor != NULL
        && ((*cursor)->priority > message->priority
            || ((*cursor)->priority == message->priority
                && (*cursor)->sequence < message->sequence))) {
        previous = *cursor;
        cursor = &(*cursor)->next;
    }
    message->next = *cursor;
    *cursor = message;
    if (*cursor == message && message->next == NULL) {
        buffer->tail = message;
    }
    if (previous == NULL) {
        buffer->head = message;
    }
    buffer->count++;
}

static void z_buffer_remove_receiver(ZBuffer *buffer, ZWaitGroup *group) {
    ZBufferWaiter **cursor = &buffer->receivers;
    while (*cursor != NULL) {
        ZBufferWaiter *waiter = *cursor;
        if (waiter->group == group) {
            *cursor = waiter->next;
            free(waiter);
            return;
        }
        cursor = &waiter->next;
    }
}

static void z_buffer_remove_sender(ZBuffer *buffer, ZWaitGroup *group) {
    ZBufferWaiter **cursor = &buffer->senders;
    while (*cursor != NULL) {
        ZBufferWaiter *waiter = *cursor;
        if (waiter->group == group) {
            *cursor = waiter->next;
            free(waiter);
            return;
        }
        cursor = &waiter->next;
    }
}

static void z_buffer_promote_sender(ZBuffer *buffer) {
    ZBufferWaiter *best = NULL;
    ZBufferWaiter *previous = NULL;
    ZBufferWaiter *best_previous = NULL;
    ZBufferWaiter *cursor = buffer->senders;
    while (cursor != NULL) {
        if (best == NULL
            || cursor->priority > best->priority
            || (cursor->priority == best->priority
                && cursor->sequence < best->sequence)) {
            best = cursor;
            best_previous = previous;
        }
        previous = cursor;
        cursor = cursor->next;
    }
    if (best == NULL) {
        return;
    }
    if (best_previous == NULL) {
        buffer->senders = best->next;
    } else {
        best_previous->next = best->next;
    }
    z_buffer_enqueue(buffer, best->values, best->value_count, best->priority, best->group->process);
    best->values = NULL;
    best->group->done = 1;
    best->group->index = (int32_t)buffer->count;
    if (best->group->process != NULL) {
        z_ready_push(best->group->process);
    } else {
        z_main_woken = 1;
    }
    free(best);
}

static ZBufferWaiter *z_buffer_choose_receiver(ZBuffer *buffer) {
    ZBufferWaiter *best = NULL;
    ZBufferWaiter *previous = NULL;
    ZBufferWaiter *best_previous = NULL;
    ZBufferWaiter *cursor = buffer->receivers;
    while (cursor != NULL) {
        if (best == NULL || cursor->sequence < best->sequence) {
            best = cursor;
            best_previous = previous;
        }
        previous = cursor;
        cursor = cursor->next;
    }
    if (best != NULL) {
        if (best_previous == NULL) {
            buffer->receivers = best->next;
        } else {
            best_previous->next = best->next;
        }
    }
    return best;
}

void z_buffer_init(ZBuffer *buffer, int64_t capacity) {
    buffer->head = NULL;
    buffer->tail = NULL;
    buffer->capacity = capacity > 0 ? capacity : 1;
    buffer->count = 0;
    buffer->receivers = NULL;
    buffer->senders = NULL;
}

void z_buffer_send(ZBuffer *buffer, const int64_t *values, int64_t count, int64_t priority) {
    z_timeout_activate_pending();
    z_last_sender_process = z_current_process;
    ZBufferWaiter *receiver = z_buffer_choose_receiver(buffer);
    if (receiver != NULL) {
        receiver->group->done = 1;
        receiver->group->index = receiver->index;
        receiver->group->sender = z_current_process;
        z_last_sender_process = z_current_process;
        z_signal_copy_values(receiver->group, values, count);
        if (receiver->group->process != NULL) {
            z_ready_push(receiver->group->process);
        } else {
            z_main_woken = 1;
        }
        free(receiver);
        return;
    }
    int64_t *copy = NULL;
    if (count > 0) {
        copy = (int64_t *)malloc(sizeof(int64_t) * (size_t)count);
        if (copy == NULL) {
            z_fail("ALLOCATEFAIL", "out of memory copying buffer values");
        }
        memcpy(copy, values, sizeof(int64_t) * (size_t)count);
    }
    if (buffer->count < buffer->capacity) {
        z_buffer_enqueue(buffer, copy, count, priority, z_current_process);
        return;
    }
    ZWaitGroup group;
    group.process = z_current_process;
    group.index = -1;
    group.done = 0;
    group.timed_out = 0;
    group.deadline = z_current_deadline();
    group.timer = NULL;
    group.values = NULL;
    group.max_values = 0;
    group.value_count = 0;
    ZBufferWaiter *waiter = (ZBufferWaiter *)calloc(1, sizeof(ZBufferWaiter));
    if (waiter == NULL) {
        z_fail("ALLOCATEFAIL", "out of memory waiting to send");
    }
    waiter->group = &group;
    waiter->index = 0;
    waiter->is_sender = 1;
    waiter->priority = priority;
    waiter->sequence = z_waiter_sequence++;
    waiter->values = copy;
    waiter->value_count = count;
    waiter->next = buffer->senders;
    buffer->senders = waiter;
    if (group.process == NULL) {
        while (!group.done) {
            z_runtime_pump();
            if (!group.done) {
                struct timespec sleep_for = {0, 1000000};
                nanosleep(&sleep_for, NULL);
            }
        }
    } else {
        while (!group.done) {
            z_wait_process();
        }
    }
    z_buffer_remove_sender(buffer, &group);
    if (group.timed_out && z_timeout_expire() >= 0) {
        z_fail("Z200_TIMEOUT", "buffer send timed out");
    }
}

static int32_t z_buffer_take(ZBuffer *buffer, int64_t *values, int64_t max_values) {
    ZBufferMessage *message = buffer->head;
    if (message == NULL) {
        return 0;
    }
    buffer->head = message->next;
    if (buffer->head == NULL) {
        buffer->tail = NULL;
    }
    buffer->count--;
    int64_t limit = message->count < max_values ? message->count : max_values;
    for (int64_t index = 0; index < limit; index++) {
        values[index] = message->values[index];
    }
    z_last_sender_process = message->sender;
    free(message->values);
    free(message);
    z_buffer_promote_sender(buffer);
    return 1;
}

int32_t z_receive_mixed(const ZReceiveEntry *entries, int64_t count, int64_t *values, int64_t max_values, int32_t block) {
    z_timeout_activate_pending();
    ZProcess *process = z_current_process;
    int64_t best_index = -1;
    int64_t best_priority = 0;
    uint64_t best_sequence = 0;
    int best_is_signal = 0;
    ZSignalMessage *best_signal_message = NULL;
    for (int64_t index = 0; index < count; index++) {
        if (entries[index].kind == 0) {
            ZSignal *signal = (ZSignal *)entries[index].location;
            ZSignalMessage *message = z_signal_best_pending(signal, process);
            if (message != NULL
                && (best_index < 0
                    || message->priority > best_priority
                    || (message->priority == best_priority
                        && message->sequence < best_sequence))) {
                best_index = index;
                best_priority = message->priority;
                best_sequence = message->sequence;
                best_is_signal = 1;
                best_signal_message = message;
            }
        } else {
            ZBuffer *buffer = (ZBuffer *)entries[index].location;
            ZBufferMessage *message = buffer->head;
            if (message != NULL
                && (best_index < 0
                    || message->priority > best_priority
                    || (message->priority == best_priority
                        && message->sequence < best_sequence))) {
                best_index = index;
                best_priority = message->priority;
                best_sequence = message->sequence;
                best_is_signal = 0;
                best_signal_message = NULL;
            }
        }
    }
    if (best_index >= 0) {
        if (best_is_signal) {
            ZSignal *signal = (ZSignal *)entries[best_index].location;
            ZSignalMessage *message = best_signal_message;
            z_signal_remove_pending(signal, message);
            z_last_sender_process = message->sender;
            int64_t limit = message->count < max_values ? message->count : max_values;
            for (int64_t value = 0; value < limit; value++) {
                values[value] = message->values[value];
            }
            free(message->values);
            free(message);
            return (int32_t)best_index;
        }
        ZBuffer *buffer = (ZBuffer *)entries[best_index].location;
        z_buffer_take(buffer, values, max_values);
        return (int32_t)best_index;
    }
    if (!block) {
        return -1;
    }
    ZWaitGroup group;
    group.process = process;
    group.index = -1;
    group.done = 0;
    group.timed_out = 0;
    group.deadline = z_current_deadline();
    group.timer = NULL;
    group.values = values;
    group.max_values = max_values;
    group.value_count = 0;
    group.sender = NULL;
    z_timer_register(&group, group.deadline);
    for (int64_t index = 0; index < count; index++) {
        if (entries[index].kind == 0) {
            ZSignal *signal = (ZSignal *)entries[index].location;
            ZSignalWaiter *waiter = (ZSignalWaiter *)calloc(1, sizeof(ZSignalWaiter));
            waiter->group = &group;
            waiter->index = (int32_t)index;
            waiter->has_target = 0;
            waiter->target = NULL;
            waiter->sequence = z_waiter_sequence++;
            waiter->next = signal->waiters;
            signal->waiters = waiter;
        } else {
            ZBuffer *buffer = (ZBuffer *)entries[index].location;
            ZBufferWaiter *waiter = (ZBufferWaiter *)calloc(1, sizeof(ZBufferWaiter));
            waiter->group = &group;
            waiter->index = (int32_t)index;
            waiter->is_sender = 0;
            waiter->sequence = z_waiter_sequence++;
            waiter->next = buffer->receivers;
            buffer->receivers = waiter;
        }
    }
    if (process == NULL) {
        while (!group.done) {
            z_runtime_pump();
            z_timer_expire(z_now_ms());
            if (!group.done) {
                struct timespec sleep_for = {0, 1000000};
                nanosleep(&sleep_for, NULL);
            }
        }
    } else {
        z_blocked_receivers++;
        while (!group.done) {
            z_wait_process();
        }
        z_blocked_receivers--;
    }
    for (int64_t index = 0; index < count; index++) {
        if (entries[index].kind == 0) {
            z_signal_remove_waiter((ZSignal *)entries[index].location, &group);
        } else {
            z_buffer_remove_receiver((ZBuffer *)entries[index].location, &group);
        }
    }
    z_timer_cancel(&group);
    if (group.sender != NULL) {
        z_last_sender_process = group.sender;
    }
    return group.timed_out ? -1 : group.index;
}

ZProcess *z_last_sender(void) {
    return z_last_sender_process;
}

ZProcess *z_process_current(void) {
    return z_current_process;
}

ZProcess *z_this_process(void) {
    if (z_current_process == NULL || z_current_process->is_task || z_current_process->is_main) {
        z_fail("THIS_FAIL", "THIS cannot be evaluated outside a process or in a task location");
    }
    return z_current_process;
}

ZLock *z_region_lock(void *object) {
    ZLockEntry *entry = z_lock_entries;
    while (entry != NULL) {
        if (entry->object == object) {
            return &entry->lock;
        }
        entry = entry->next;
    }
    entry = (ZLockEntry *)calloc(1, sizeof(ZLockEntry));
    if (entry == NULL) {
        z_fail("ALLOCATEFAIL", "out of memory creating a region lock");
    }
    entry->object = object;
    entry->next = z_lock_entries;
    z_lock_entries = entry;
    return &entry->lock;
}

static void z_task_worker(void *env) {
    if (z_current_process != NULL) {
        z_current_process->is_task = 1;
    }
    ZTask *task = *(ZTask **)env;
    for (;;) {
        task->waiting = 1;
        while (task->head == NULL && !task->stopped) {
            z_wait_process();
        }
        task->waiting = 0;
        if (task->head == NULL) {
            ZTask **link = &z_tasks;
            while (*link != NULL && *link != task) {
                link = &(*link)->next;
            }
            if (*link == task) {
                *link = task->next;
            }
            free(task);
            return;
        }
        ZTaskJob *job = task->head;
        task->head = job->next;
        if (task->head == NULL) {
            task->tail = NULL;
        }
        job->entry(job->env);
        free(job->env);
        free(job);
        z_process_yield();
    }
}

/* --- Region/task locks and task workers ------------------------------- */
ZTask *z_task_for(void *object) {
    ZTask *task = z_tasks;
    while (task != NULL) {
        if (task->object == object) {
            return task;
        }
        task = task->next;
    }
    task = (ZTask *)calloc(1, sizeof(ZTask));
    if (task == NULL) {
        z_fail("SPACEFAIL", "out of memory creating a task worker");
    }
    task->object = object;
    task->next = z_tasks;
    z_tasks = task;
    ZTask **env = (ZTask **)malloc(sizeof(ZTask *));
    if (env == NULL) {
        z_fail("SPACEFAIL", "out of memory starting a task worker");
    }
    *env = task;
    task->worker = z_process_start(z_task_worker, env, (int64_t)sizeof(ZTask *));
    free(env);
    return task;
}

void z_task_enqueue_priority(
    ZTask *task,
    void (*entry)(void *),
    const void *env,
    int64_t env_size,
    int64_t priority
) {
    if (task == NULL || task->stopped) {
        return;
    }
    if (priority < 0) {
        z_fail("RANGEFAIL", "task call priority must be non-negative");
    }
    ZTaskJob *job = (ZTaskJob *)calloc(1, sizeof(ZTaskJob));
    if (job == NULL) {
        z_fail("SPACEFAIL", "out of memory queueing a task job");
    }
    job->entry = entry;
    job->priority = priority;
    job->sequence = z_task_sequence++;
    if (env_size > 0 && env != NULL) {
        job->env = malloc((size_t)env_size);
        if (job->env == NULL) {
            z_fail("SPACEFAIL", "out of memory copying task arguments");
        }
        memcpy(job->env, env, (size_t)env_size);
    }
    ZTaskJob **insert = &task->head;
    while (*insert != NULL
        && ((*insert)->priority > job->priority
            || ((*insert)->priority == job->priority
                && (*insert)->sequence < job->sequence))) {
        insert = &(*insert)->next;
    }
    job->next = *insert;
    *insert = job;
    if (job->next == NULL) {
        task->tail = job;
    }
    if (task->waiting) {
        task->waiting = 0;
        z_ready_push(task->worker);
    }
}

void z_task_enqueue(ZTask *task, void (*entry)(void *), const void *env, int64_t env_size) {
    z_task_enqueue_priority(task, entry, env, env_size, 0);
}

void z_task_stop(void *object) {
    ZTask *task = z_tasks;
    while (task != NULL) {
        if (task->object == object) {
            task->stopped = 1;
            ZTaskJob *job = task->head;
            task->head = NULL;
            task->tail = NULL;
            while (job != NULL) {
                ZTaskJob *next = job->next;
                free(job->env);
                free(job);
                job = next;
            }
            if (task->waiting) {
                task->waiting = 0;
                z_ready_push(task->worker);
            }
            return;
        }
        task = task->next;
    }
}

void z_task_shutdown_all(void) {
    ZTask *task = z_tasks;
    while (task != NULL) {
        task->stopped = 1;
        if (task->waiting) {
            task->waiting = 0;
            z_ready_push(task->worker);
        }
        task = task->next;
    }
}

void z_lock_enter(ZLock *lock) {
    z_timeout_activate_pending();
    ZProcess *process = z_current_process;
    if (process == NULL) {
        return;
    }
    if (lock->owner == process) {
        lock->depth++;
        return;
    }
    if (lock->owner == NULL) {
        lock->owner = process;
        lock->depth = 1;
        return;
    }
    ZLockWaiter *waiter = (ZLockWaiter *)calloc(1, sizeof(ZLockWaiter));
    if (waiter == NULL) {
        z_fail("ALLOCATEFAIL", "out of memory waiting for a region lock");
    }
    waiter->process = process;
    if (lock->tail == NULL) {
        lock->head = waiter;
        lock->tail = waiter;
    } else {
        lock->tail->next = waiter;
        lock->tail = waiter;
    }
    ZWaitGroup group;
    memset(&group, 0, sizeof(group));
    group.process = process;
    group.deadline = z_current_deadline();
    int64_t deadline = z_current_deadline();
    z_timer_register(&group, deadline);
    while (lock->owner != process && !group.done) {
        z_wait_process();
    }
    z_timer_cancel(&group);
    if (lock->owner != process && group.done) {
        ZLockWaiter **cursor = &lock->head;
        while (*cursor != NULL) {
            ZLockWaiter *current = *cursor;
            if (current == waiter) {
                *cursor = current->next;
                if (lock->tail == current) {
                    lock->tail = NULL;
                }
                free(current);
                break;
            }
            cursor = &current->next;
        }
        if (z_timeout_expire() >= 0) {
            z_fail("Z200_TIMEOUT", "region call timed out");
        }
        z_fail("Z200_TIMEOUT", "region call timed out");
    }
    lock->depth = 1;
}

void z_lock_leave(ZLock *lock) {
    ZProcess *process = z_current_process;
    if (lock->owner != process) {
        return;
    }
    if (lock->depth > 1) {
        lock->depth--;
        return;
    }
    lock->depth = 0;
    ZLockWaiter *waiter = lock->head;
    if (waiter == NULL) {
        lock->owner = NULL;
        return;
    }
    lock->head = waiter->next;
    if (lock->head == NULL) {
        lock->tail = NULL;
    }
    lock->owner = waiter->process;
    z_ready_push(waiter->process);
    free(waiter);
}

/* --- Runtime lifecycle and scheduler ----------------------------------- */
int z_runtime_abi_version(void) {
    return Z200_RUNTIME_ABI_VERSION;
}

void z_runtime_init(void) {
    if (z_runtime_initialized) {
        return;
    }
    z_runtime_initialized = 1;
    z_runtime_terminated = 0;
    z_current_file = NULL;
    z_current_line = 0;
    z_current_column = 0;
    z_virtual_time = getenv("Z200C_VIRTUAL_TIME") != NULL;
    z_virtual_now_ms = z_real_now_ms();
    z_max_process_steps = 0;
    z_process_steps = 0;
    z_step_limit_reached = 0;
    z_blocked_processes = 0;
    z_blocked_receivers = 0;
    const char *step_limit = getenv("Z200C_MAX_PROCESS_STEPS");
    if (step_limit != NULL) {
        long parsed = strtol(step_limit, NULL, 10);
        if (parsed > 0) {
            z_max_process_steps = parsed;
        }
    }
    z_main_handlers = z_handlers;
    z_main_cleanups = z_cleanups;
    z_main_deadline_depth = z_deadline_depth;
    memcpy(z_main_deadlines, z_deadline_stack, sizeof(z_main_deadlines));
    z_current_process = NULL;
}

ZProcess *z_process_start(void (*entry)(void *), const void *env, int64_t env_size) {
    ZProcess *process = (ZProcess *)calloc(1, sizeof(ZProcess));
    if (process == NULL) {
        z_fail("SPACEFAIL", "out of memory creating a process");
    }
    size_t stack_size = z_process_stack_size();
    long page_size_value = sysconf(_SC_PAGESIZE);
    size_t page_size = page_size_value > 0 ? (size_t)page_size_value : 4096;
    size_t guard_size = page_size;
    size_t total_size = stack_size + guard_size;
    void *mapping = mmap(NULL, total_size, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (mapping == MAP_FAILED) {
        z_fail("SPACEFAIL", "out of memory creating a process stack");
    }
    if (mprotect(mapping, guard_size, PROT_NONE) != 0) {
        munmap(mapping, total_size);
        z_fail("SPACEFAIL", "cannot protect process stack guard page");
    }
    process->stack = mapping;
    process->stack_size = total_size;
    z_stack_register(mapping, total_size, guard_size);
    z_install_stack_signal_handler();
    if (env_size > 0 && env != NULL) {
        process->env = malloc((size_t)env_size);
        if (process->env == NULL) {
            z_fail("SPACEFAIL", "out of memory copying process arguments");
        }
        memcpy(process->env, env, (size_t)env_size);
    }
    process->entry = entry;
    process->handlers = NULL;
    process->cleanups = NULL;
    process->done = 0;
    getcontext(&process->context);
    process->context.uc_stack.ss_sp = (char *)process->stack + guard_size;
    process->context.uc_stack.ss_size = stack_size;
    process->context.uc_link = &z_scheduler_context;
    uintptr_t address = (uintptr_t)process;
    makecontext(
        &process->context,
        (void (*)(void))z_process_trampoline,
        2,
        (unsigned int)(address & 0xffffffffu),
        (unsigned int)((address >> 32) & 0xffffffffu)
    );
    z_ready_push(process);
    if (!z_runtime_initialized) {
        z_runtime_init();
    }
    return process;
}

void z_process_yield(void) {
    ZProcess *process = z_current_process;
    if (process == NULL) {
        return;
    }
    process->handlers = z_handlers;
    process->cleanups = z_cleanups;
    process->deadline_depth = z_deadline_depth;
    memcpy(process->deadlines, z_deadline_stack, sizeof(process->deadlines));
    z_ready_push(process);
    swapcontext(&process->context, &z_scheduler_context);
    z_handlers = process->handlers;
    z_cleanups = process->cleanups;
    z_deadline_depth = process->deadline_depth;
    memcpy(z_deadline_stack, process->deadlines, sizeof(process->deadlines));
}

void z_process_stop(void) {
    ZProcess *process = z_current_process;
    if (process == NULL) {
        return;
    }
    if (process->is_main) {
        z_runtime_terminate();
    }
    process->done = 1;
    process->handlers = z_handlers;
    process->cleanups = z_cleanups;
    swapcontext(&process->context, &z_scheduler_context);
    abort();
}

ZInstance z_process_this(void) {
    ZInstance instance;
    instance.process = z_current_process;
    return instance;
}

static void z_drain_ready(void) {
    ZProcess *process;
    for (;;) {
        int64_t next_deadline;
        if (z_max_process_steps > 0 && z_process_steps >= z_max_process_steps) {
            z_step_limit_reached = 1;
            break;
        }
        if (z_ready_head == NULL) {
            if (z_timer_next(&next_deadline)) {
                z_advance_timers();
                continue;
            }
            break;
        }
        process = z_ready_pop();
        if (process == NULL) {
            break;
        }
        z_current_process = process;
        z_handlers = process->handlers;
        z_cleanups = process->cleanups;
        z_deadline_depth = process->deadline_depth;
        memcpy(z_deadline_stack, process->deadlines, sizeof(process->deadlines));
        swapcontext(&z_scheduler_context, &process->context);
        process->handlers = z_handlers;
        process->cleanups = z_cleanups;
        process->deadline_depth = z_deadline_depth;
        memcpy(process->deadlines, z_deadline_stack, sizeof(process->deadlines));
        z_process_steps++;
        z_current_process = NULL;
        z_handlers = z_main_handlers;
        z_cleanups = z_main_cleanups;
        z_deadline_depth = z_main_deadline_depth;
        memcpy(z_deadline_stack, z_main_deadlines, sizeof(z_main_deadlines));
        if (process->done) {
            if (process->cleanups != process->cleanup_base) {
                z_cleanups = process->cleanups;
                z_cleanup_run(process->cleanup_base);
            }
            if (process->is_main) {
                z_main_process_done = 1;
            }
            z_handlers = z_main_handlers;
            z_cleanups = z_main_cleanups;
            free(process->env);
            z_stack_release(process->stack);
            munmap(process->stack, process->stack_size);
            free(process);
        }
    }
}

void z_runtime_pump(void) {
    if (!z_runtime_initialized) {
        return;
    }
    z_drain_ready();
}

void z_runtime_pump_one(void) {
    if (!z_runtime_initialized) {
        return;
    }
    if (z_max_process_steps > 0 && z_process_steps >= z_max_process_steps) {
        z_step_limit_reached = 1;
        return;
    }
    ZProcess *process = z_ready_pop();
    if (process == NULL) {
        if (z_timer_next(&(int64_t){0})) {
            z_advance_timers();
        }
        return;
    }
    z_current_process = process;
    z_handlers = process->handlers;
    z_cleanups = process->cleanups;
    z_deadline_depth = process->deadline_depth;
    memcpy(z_deadline_stack, process->deadlines, sizeof(process->deadlines));
    swapcontext(&z_scheduler_context, &process->context);
    process->handlers = z_handlers;
    process->cleanups = z_cleanups;
    process->deadline_depth = z_deadline_depth;
    memcpy(process->deadlines, z_deadline_stack, sizeof(process->deadlines));
    z_process_steps++;
    z_current_process = NULL;
    z_handlers = z_main_handlers;
    z_cleanups = z_main_cleanups;
    z_deadline_depth = z_main_deadline_depth;
    memcpy(z_deadline_stack, z_main_deadlines, sizeof(z_main_deadlines));
    if (process->done) {
        if (process->cleanups != process->cleanup_base) {
            z_cleanups = process->cleanups;
            z_cleanup_run(process->cleanup_base);
        }
        if (process->is_main) {
            z_main_process_done = 1;
        }
        z_handlers = z_main_handlers;
        z_cleanups = z_main_cleanups;
        free(process->env);
        z_stack_release(process->stack);
        munmap(process->stack, process->stack_size);
        free(process);
    }
}

void z_run_main_body(void (*entry)(void *)) {
    if (!z_runtime_initialized) {
        z_runtime_init();
    }
    if (z_max_process_steps > 0 && z_process_steps >= z_max_process_steps) {
        z_step_limit_reached = 1;
        return;
    }
    ZProcess *process = z_process_start(entry, NULL, 0);
    process->is_main = 1;
    z_main_process_done = 0;
    while (!z_main_process_done && !z_runtime_terminated && !z_step_limit_reached) {
        if (z_ready_head == NULL) {
            int64_t deadline;
            if (z_timer_next(&deadline)) {
                z_advance_timers();
                continue;
            }
            break;
        }
        z_runtime_pump_one();
    }
    z_current_process = NULL;
    z_handlers = z_main_handlers;
    z_cleanups = z_main_cleanups;
    z_deadline_depth = z_main_deadline_depth;
    memcpy(z_deadline_stack, z_main_deadlines, sizeof(z_main_deadlines));
}

void z_runtime_terminate(void) {
    z_runtime_terminated = 1;
    z_ready_head = NULL;
    z_ready_tail = NULL;
}

int z_runtime_terminated_flag(void) {
    return z_runtime_terminated;
}

void z_runtime_shutdown(void) {
    if (!z_runtime_initialized) {
        return;
    }
    if (!z_runtime_terminated) {
        z_drain_ready();
        z_task_shutdown_all();
        z_drain_ready();
        if ((z_blocked_processes > 0 || z_blocked_receivers > 0) && !z_step_limit_reached) {
            char message[160];
            snprintf(
                message,
                sizeof(message),
                "deadlock: no runnable process (blocked=%d, receivers=%d)",
                z_blocked_processes,
                z_blocked_receivers
            );
            z_fail("DEADLOCK", message);
        }
    } else {
        z_task_shutdown_all();
    }
    if (z_step_limit_reached) {
        const char *report = getenv("Z200C_STEP_REPORT");
        if (report != NULL && strcmp(report, "0") != 0) {
            int ready = 0;
            int timers = 0;
            ZProcess *process;
            ZTimer *timer;
            for (process = z_ready_head; process != NULL; process = process->next) {
                ready++;
            }
            for (timer = z_timers; timer != NULL; timer = timer->next) {
                timers++;
            }
            fprintf(
                stderr,
                "step limit reached: %lld process steps "
                "(ready=%d, blocked=%d, receivers=%d, timers=%d)\n",
                (long long)z_process_steps,
                ready,
                z_blocked_processes,
                z_blocked_receivers,
                timers
            );
        }
    }
    z_ready_head = NULL;
    z_ready_tail = NULL;
    while (z_tasks != NULL) {
        ZTask *task = z_tasks;
        z_tasks = task->next;
        free(task);
    }
    z_main_handlers = NULL;
    z_main_cleanups = NULL;
    z_runtime_initialized = 0;
    z_runtime_terminated = 0;
}

/* --- Arrays, slices, powersets, ranges, and integer checks ------------ */
int64_t z_check_index(int64_t index, int64_t low, int64_t high) {
    if (index < low || index > high) { z_fail("RANGEFAIL", "array index out of bounds"); }
    return index;
}

int64_t z_div(int64_t a, int64_t b) {
    if (b == 0) { z_fail("OVERFLOW", "division by zero"); }
    if (a == INT64_MIN && b == -1) { z_fail("OVERFLOW", "integer overflow"); }
    return a / b;
}

double z_fdiv(double a, double b) {
    if (b == 0.0) { z_fail("OVERFLOW", "division by zero"); }
    return a / b;
}

int64_t z_pow(int64_t a, int64_t b) {
    if (b < 0) { z_fail("OVERFLOW", "negative exponent"); }
    int64_t result = 1;
    for (int64_t i = 0; i < b; i++) {
        if (__builtin_mul_overflow(result, a, &result)) {
            z_fail("OVERFLOW", "integer overflow");
        }
    }
    return result;
}

int64_t z_mod(int64_t a, int64_t b) {
    if (b == 0) { z_fail("OVERFLOW", "division by zero"); }
    if (a == INT64_MIN && b == -1) { z_fail("OVERFLOW", "integer overflow"); }
    return a % b;
}

static size_t z_utf8_count(const char *text);

void z_check_bounded_string(const char *value, int64_t length, int wide, int varying) {
    size_t actual = z_utf8_count(value);
    int fits = varying ? actual <= (size_t)length : actual == (size_t)length;
    if (!fits) {
        char message[160];
        snprintf(
            message,
            sizeof(message),
            "string length %zu does not fit %s(%lld)%s",
            actual,
            wide ? "WCHARS" : "CHARS",
            (long long)length,
            varying ? " VARYING" : ""
        );
        z_fail("TEXTFAIL", message);
    }
}

void z_check_text_string(const char *value, int64_t length, int wide) {
    size_t actual = z_utf8_count(value);
    if (actual > (size_t)length) {
        char message[160];
        snprintf(
            message,
            sizeof(message),
            "text length %zu does not fit %s(%lld)",
            actual,
            wide ? "WTEXT" : "TEXT",
            (long long)length
        );
        z_fail("TEXTFAIL", message);
    }
}

int64_t z_add(int64_t a, int64_t b) {
    int64_t result;
    if (__builtin_add_overflow(a, b, &result)) { z_fail("OVERFLOW", "integer overflow"); }
    return result;
}

int64_t z_sub(int64_t a, int64_t b) {
    int64_t result;
    if (__builtin_sub_overflow(a, b, &result)) { z_fail("OVERFLOW", "integer overflow"); }
    return result;
}

int64_t z_mul(int64_t a, int64_t b) {
    int64_t result;
    if (__builtin_mul_overflow(a, b, &result)) { z_fail("OVERFLOW", "integer overflow"); }
    return result;
}

int64_t z_neg(int64_t a) {
    if (a == INT64_MIN) { z_fail("OVERFLOW", "integer overflow"); }
    return -a;
}

int64_t z_check_int(int64_t value, int64_t low, int64_t high) {
    if (value < low || value > high) {
        z_fail("OVERFLOW", "integer value does not fit its mode");
    }
    return value;
}

int64_t z_check_range(int64_t value, int64_t low, int64_t high) {
    if (value < low || value > high) {
        z_fail("RANGEFAIL", "integer value does not fit its RANGE mode");
    }
    return value;
}

void *z_check_ref(const void *pointer) {
    if (pointer == NULL) { z_fail("EMPTY", "NULL dereference"); }
    return (void *)pointer;
}

/* --- Bit strings ------------------------------------------------------ */

char *z_bits_literal(int64_t len, const char *text) {
    if (len < 0) {
        z_fail("RANGE", "negative bit string length");
    }
    char *value = (char *)z_rc_alloc((size_t)len + 1);
    memcpy(value, text, (size_t)len);
    value[len] = '\0';
    for (int64_t i = 0; i < len; i++) {
        if (value[i] != '0' && value[i] != '1') {
            z_rc_release(value);
            z_fail("TEXTFAIL", "invalid bit string literal");
        }
    }
    return value;
}

char *z_bits_not(const char *value) {
    size_t len = strlen(value);
    char *result = (char *)z_rc_alloc(len + 1);
    for (size_t i = 0; i < len; i++) {
        result[i] = value[i] == '1' ? '0' : '1';
    }
    result[len] = '\0';
    return result;
}

static char *z_bits_combine(int op, const char *left, const char *right) {
    size_t len = strlen(left);
    if (len != strlen(right)) {
        z_fail("RANGE", "bit strings must have the same length");
    }
    char *result = (char *)z_rc_alloc(len + 1);
    for (size_t i = 0; i < len; i++) {
        int l = left[i] == '1';
        int r = right[i] == '1';
        int bit = op == 0 ? (l && r) : op == 1 ? (l || r) : (l != r);
        result[i] = bit ? '1' : '0';
    }
    result[len] = '\0';
    return result;
}

char *z_bits_and(const char *left, const char *right) { return z_bits_combine(0, left, right); }
char *z_bits_or(const char *left, const char *right) { return z_bits_combine(1, left, right); }
char *z_bits_xor(const char *left, const char *right) { return z_bits_combine(2, left, right); }

char *z_bits_concat(const char *left, const char *right) {
    size_t left_len = strlen(left);
    size_t right_len = strlen(right);
    char *result = (char *)z_rc_alloc(left_len + right_len + 1);
    memcpy(result, left, left_len);
    memcpy(result + left_len, right, right_len);
    result[left_len + right_len] = '\0';
    return result;
}

int z_bits_equal(const char *left, const char *right) {
    return strcmp(left, right) == 0;
}

int z_bits_compare(const char *left, const char *right) {
    return strcmp(left, right);
}

void z_check_bounded_bits(const char *value, int64_t length, int varying) {
    int64_t actual = (int64_t)strlen(value);
    int fits = varying ? actual <= length : actual == length;
    if (!fits) {
        char message[160];
        snprintf(
            message,
            sizeof(message),
            "bit string length %lld does not fit BOOLS(%lld)%s",
            (long long)actual,
            (long long)length,
            varying ? " VARYING" : ""
        );
        z_fail("TEXTFAIL", message);
    }
}

ZPowerSet z_ps_empty(void) {
    ZPowerSet set = { NULL, 0 };
    return set;
}

void z_ps_assign(ZPowerSet *target, ZPowerSet value) {
    if (target->items == value.items) { return; }
    z_rc_retain(value.items);
    z_rc_release(target->items);
    *target = value;
}

void z_ps_drop(ZPowerSet *value) {
    z_rc_release(value->items);
    value->items = NULL;
    value->len = 0;
}

static int z_ps_int_compare(const void *left, const void *right) {
    int64_t a = *(const int64_t *)left;
    int64_t b = *(const int64_t *)right;
    return (a > b) - (a < b);
}

ZPowerSet z_ps_literal(size_t count, const ZPSRange *ranges) {
    if (count == 0) { return z_ps_empty(); }
    size_t cap = 16;
    size_t len = 0;
    int64_t *items = (int64_t *)z_rc_alloc(cap * sizeof(int64_t));
    for (size_t index = 0; index < count; index++) {
        int64_t low = ranges[index].low;
        int64_t high = ranges[index].high;
        if (low > high) { continue; }
        for (int64_t value = low;; value++) {
            if (len == cap) {
                cap *= 2;
                items = (int64_t *)z_rc_realloc(items, cap * sizeof(int64_t));
            }
            items[len++] = value;
            if (value == high) { break; }
        }
    }
    qsort(items, len, sizeof(int64_t), z_ps_int_compare);
    size_t unique = 0;
    for (size_t index = 0; index < len; index++) {
        if (unique == 0 || items[unique - 1] != items[index]) {
            items[unique++] = items[index];
        }
    }
    ZPowerSet set = { items, unique };
    return set;
}

int z_ps_equal(ZPowerSet left, ZPowerSet right) {
    return left.len == right.len
        && (left.len == 0 || memcmp(left.items, right.items, left.len * sizeof(int64_t)) == 0);
}

int z_ps_contains(ZPowerSet set, int64_t value) {
    size_t low = 0;
    size_t high = set.len;
    while (low < high) {
        size_t middle = low + (high - low) / 2;
        if (set.items[middle] == value) { return 1; }
        if (set.items[middle] < value) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    return 0;
}

static int z_ps_subset(ZPowerSet left, ZPowerSet right) {
    size_t i = 0;
    size_t j = 0;
    while (i < left.len && j < right.len) {
        if (left.items[i] == right.items[j]) {
            i++;
            j++;
        } else if (left.items[i] > right.items[j]) {
            j++;
        } else {
            return 0;
        }
    }
    return i == left.len;
}

static void z_ps_require_ordered(ZPowerSet left, ZPowerSet right) {
    if (!z_ps_subset(left, right) && !z_ps_subset(right, left)) {
        z_fail("E0500", "powersets are not ordered");
    }
}

int z_ps_le(ZPowerSet left, ZPowerSet right) {
    z_ps_require_ordered(left, right);
    return z_ps_subset(left, right);
}

int z_ps_ge(ZPowerSet left, ZPowerSet right) {
    z_ps_require_ordered(left, right);
    return z_ps_subset(right, left);
}

int z_ps_lt(ZPowerSet left, ZPowerSet right) {
    z_ps_require_ordered(left, right);
    return z_ps_subset(left, right) && !z_ps_equal(left, right);
}

int z_ps_gt(ZPowerSet left, ZPowerSet right) {
    z_ps_require_ordered(left, right);
    return z_ps_subset(right, left) && !z_ps_equal(left, right);
}

ZPowerSet z_ps_union(ZPowerSet left, ZPowerSet right) {
    size_t cap = left.len + right.len;
    if (cap == 0) { return z_ps_empty(); }
    int64_t *items = (int64_t *)z_rc_alloc(cap * sizeof(int64_t));
    size_t i = 0;
    size_t j = 0;
    size_t len = 0;
    while (i < left.len || j < right.len) {
        if (j == right.len || (i < left.len && left.items[i] < right.items[j])) {
            items[len++] = left.items[i++];
        } else if (i == left.len || right.items[j] < left.items[i]) {
            items[len++] = right.items[j++];
        } else {
            items[len++] = left.items[i++];
            j++;
        }
    }
    ZPowerSet set = { items, len };
    return set;
}

ZPowerSet z_ps_intersection(ZPowerSet left, ZPowerSet right) {
    size_t cap = left.len < right.len ? left.len : right.len;
    if (cap == 0) { return z_ps_empty(); }
    int64_t *items = (int64_t *)z_rc_alloc(cap * sizeof(int64_t));
    size_t i = 0;
    size_t j = 0;
    size_t len = 0;
    while (i < left.len && j < right.len) {
        if (left.items[i] == right.items[j]) {
            items[len++] = left.items[i++];
            j++;
        } else if (left.items[i] < right.items[j]) {
            i++;
        } else {
            j++;
        }
    }
    ZPowerSet set = { items, len };
    return set;
}

ZPowerSet z_ps_difference(ZPowerSet left, ZPowerSet right) {
    if (left.len == 0) { return z_ps_empty(); }
    int64_t *items = (int64_t *)z_rc_alloc(left.len * sizeof(int64_t));
    size_t i = 0;
    size_t j = 0;
    size_t len = 0;
    while (i < left.len) {
        if (j == right.len || left.items[i] < right.items[j]) {
            items[len++] = left.items[i++];
        } else if (left.items[i] == right.items[j]) {
            i++;
            j++;
        } else {
            j++;
        }
    }
    ZPowerSet set = { items, len };
    return set;
}

void z_ps_assign_slot(ZPowerSet *target, const ZPowerSet *value) {
    z_ps_assign(target, *value);
}

void z_ps_drop_slot(void *value) {
    z_ps_drop((ZPowerSet *)value);
}

int z_ps_equal_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_equal(*left, *right);
}

int z_ps_contains_slot(const ZPowerSet *set, int64_t value) {
    return z_ps_contains(*set, value);
}

int z_ps_le_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_le(*left, *right);
}

int z_ps_lt_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_lt(*left, *right);
}

int z_ps_ge_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_ge(*left, *right);
}

int z_ps_gt_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_gt(*left, *right);
}

ZPowerSet z_ps_union_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_union(*left, *right);
}

ZPowerSet z_ps_intersection_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_intersection(*left, *right);
}

ZPowerSet z_ps_difference_slot(const ZPowerSet *left, const ZPowerSet *right) {
    return z_ps_difference(*left, *right);
}

int z_ps_array_equal(ZPowerSet *left, ZPowerSet *right, size_t count) {
    for (size_t index = 0; index < count; index++) {
        if (!z_ps_equal(left[index], right[index])) { return 0; }
    }
    return 1;
}

int z_string_array_equal(const char **left, const char **right, size_t count) {
    for (size_t index = 0; index < count; index++) {
        if (strcmp(left[index], right[index]) != 0) { return 0; }
    }
    return 1;
}

ZSlice z_slice_make(
    void *data,
    int64_t low,
    int64_t high,
    int64_t first,
    int64_t last,
    int up,
    size_t element_size
) {
    int64_t upper;
    if (up) {
        if (last < 1) { z_fail("RANGEFAIL", "array slice size must be positive"); }
        if (first > INT64_MAX - (last - 1)) {
            z_fail("RANGEFAIL", "array slice bounds overflow");
        }
        upper = first + last - 1;
    } else {
        upper = last;
    }
    if (first > upper || first < low || upper > high) {
        z_fail("RANGEFAIL", "array slice range is out of bounds");
    }
    ZSlice slice;
    slice.data = (char *)data + (size_t)(first - low) * element_size;
    slice.len = upper - first + 1;
    slice.low = low;
    return slice;
}

void *z_slice_check_len(ZSlice slice, int64_t expected) {
    if (slice.len != expected) {
        z_fail("RANGEFAIL", "array slice length mismatch");
    }
    return slice.data;
}

int z_slice_equal_bytes(
    const void *left,
    int64_t left_len,
    const void *right,
    int64_t right_len,
    size_t element_size
) {
    return left_len == right_len
        && (left_len == 0
            || memcmp(left, right, (size_t)left_len * element_size) == 0);
}

int z_slice_equal_strings(
    const char **left,
    int64_t left_len,
    const char **right,
    int64_t right_len
) {
    if (left_len != right_len) { return 0; }
    for (int64_t index = 0; index < left_len; index++) {
        if (strcmp(left[index], right[index]) != 0) { return 0; }
    }
    return 1;
}

int z_slice_equal_powersets(
    ZPowerSet *left,
    int64_t left_len,
    ZPowerSet *right,
    int64_t right_len
) {
    if (left_len != right_len) { return 0; }
    for (int64_t index = 0; index < left_len; index++) {
        if (!z_ps_equal(left[index], right[index])) { return 0; }
    }
    return 1;
}

void z_association_assign(ZAssociation *target, ZAssociation value) {
    z_string_assign(&target->path, value.path);
    target->associated = value.associated;
    target->existing = value.existing;
    target->readable = value.readable;
    target->writeable = value.writeable;
    target->indexable = value.indexable;
    target->sequencible = value.sequencible;
    target->variable = value.variable;
    target->connection_token = value.connection_token;
    target->next_token = value.next_token;
    target->position = value.position;
}

void z_association_assign_slot(ZAssociation *target, const ZAssociation *value) {
    z_association_assign(target, *value);
}

void z_association_drop_slot(void *value) {
    z_association_drop((ZAssociation *)value);
}

void z_association_drop(ZAssociation *value) {
    z_string_drop(value->path);
    value->path = NULL;
    value->associated = 0;
    value->existing = 0;
    value->readable = 0;
    value->writeable = 0;
    value->indexable = 0;
    value->sequencible = 0;
    value->variable = 0;
    value->connection_token = 0;
    value->next_token = 0;
    value->position = 0;
}

void z_access_assign(ZAccess *target, ZAccess value) {
    z_string_assign(&target->path, value.path);
    target->connected = value.connected;
    target->usage = value.usage;
    target->indexed = value.indexed;
    target->position = value.position;
    target->out_of_file = value.out_of_file;
    target->association = value.association;
    target->connection_token = value.connection_token;
}

void z_access_assign_slot(ZAccess *target, const ZAccess *value) {
    z_access_assign(target, *value);
}

void z_access_drop_slot(void *value) {
    z_access_drop((ZAccess *)value);
}

void z_access_drop(ZAccess *value) {
    z_string_drop(value->path);
    value->path = NULL;
    value->connected = 0;
    value->usage = 0;
    value->indexed = 0;
    value->position = 0;
    value->out_of_file = 0;
    value->association = NULL;
    value->connection_token = 0;
}

static int z_file_exists(const char *path) {
    FILE *file = fopen(path, "rb");
    if (file == NULL) { return 0; }
    fclose(file);
    return 1;
}

static char *z_file_contents(const char *path, size_t *length) {
    FILE *file = fopen(path, "rb");
    if (file == NULL) {
        z_fail("READFAIL", "cannot open file");
    }
    if (fseek(file, 0, SEEK_END) != 0) { fclose(file); z_fail("READFAIL", "cannot seek file"); }
    long size = ftell(file);
    if (size < 0) { fclose(file); z_fail("READFAIL", "cannot size file"); }
    rewind(file);
    char *contents = (char *)malloc((size_t)size + 1);
    if (contents == NULL) { fclose(file); z_fail("ALLOCATEFAIL", "out of memory"); }
    size_t read = fread(contents, 1, (size_t)size, file);
    fclose(file);
    contents[read] = '\0';
    *length = read;
    return contents;
}

static void z_lines_push(ZLines *lines, const char *start, size_t length) {
    if (length > 0 && start[length - 1] == '\r') { length--; }
    char *line = (char *)malloc(length + 1);
    if (line == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
    memcpy(line, start, length);
    line[length] = '\0';
    if (lines->count == lines->cap) {
        lines->cap = lines->cap == 0 ? 8 : lines->cap * 2;
        lines->items = (char **)realloc(lines->items, lines->cap * sizeof(char *));
        if (lines->items == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
    }
    lines->items[lines->count++] = line;
}

static ZLines z_lines_load(const char *path, int missing_ok) {
    ZLines lines = { NULL, 0, 0 };
    if (!z_file_exists(path)) {
        if (missing_ok) { return lines; }
        z_fail("READFAIL", "cannot open file");
    }
    size_t length = 0;
    char *contents = z_file_contents(path, &length);
    size_t start = 0;
    for (size_t index = 0; index < length; index++) {
        if (contents[index] == '\n') {
            z_lines_push(&lines, contents + start, index - start);
            start = index + 1;
        }
    }
    if (start < length) {
        z_lines_push(&lines, contents + start, length - start);
    }
    free(contents);
    return lines;
}

static void z_lines_free(ZLines *lines) {
    for (size_t index = 0; index < lines->count; index++) {
        free(lines->items[index]);
    }
    free(lines->items);
    lines->items = NULL;
    lines->count = 0;
    lines->cap = 0;
}

static size_t z_file_line_count(const char *path) {
    ZLines lines = z_lines_load(path, 0);
    size_t count = lines.count;
    z_lines_free(&lines);
    return count;
}

static const char *z_file_read_line(const char *path, int64_t position) {
    if (position < 0) {
        z_fail("RANGEFAIL", "negative record index");
    }
    ZLines lines = z_lines_load(path, 0);
    if ((size_t)position >= lines.count) {
        z_lines_free(&lines);
        return NULL;
    }
    size_t length = strlen(lines.items[position]);
    char *record = (char *)z_rc_alloc(length + 1);
    memcpy(record, lines.items[position], length + 1);
    z_lines_free(&lines);
    return record;
}

static void z_file_write_line(const char *path, int64_t position, const char *record) {
    if (position < 0) {
        z_fail("RANGEFAIL", "negative record index");
    }
    ZLines lines = z_lines_load(path, 1);
    while (lines.count <= (size_t)position) {
        z_lines_push(&lines, "", 0);
    }
    free(lines.items[position]);
    size_t length = strlen(record);
    lines.items[position] = (char *)malloc(length + 1);
    if (lines.items[position] == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
    memcpy(lines.items[position], record, length + 1);
    FILE *file = fopen(path, "wb");
    if (file == NULL) { z_lines_free(&lines); z_fail("WRITEFAIL", "cannot open file"); }
    for (size_t index = 0; index < lines.count; index++) {
        fputs(lines.items[index], file);
        fputc('\n', file);
    }
    fclose(file);
    z_lines_free(&lines);
}

static void z_file_truncate_lines(const char *path, size_t keep) {
    ZLines lines = z_lines_load(path, 1);
    if (lines.count <= keep) {
        z_lines_free(&lines);
        return;
    }
    FILE *file = fopen(path, "wb");
    if (file == NULL) { z_lines_free(&lines); z_fail("CONNECTFAIL", "cannot truncate file"); }
    for (size_t index = 0; index < keep; index++) {
        fputs(lines.items[index], file);
        fputc('\n', file);
    }
    fclose(file);
    z_lines_free(&lines);
}

void z_associate(ZAssociation *association, const char *path) {
    if (association->associated) {
        z_fail("ASSOCIATEFAIL", "association already exists");
    }
    z_string_assign(&association->path, path);
    association->associated = 1;
    association->existing = z_file_exists(path);
    association->readable = association->existing && access(path, R_OK) == 0;
    association->writeable = association->existing && access(path, W_OK) == 0;
    association->indexable = 1;
    association->sequencible = 1;
    association->variable = 1;
    association->connection_token = 0;
    association->next_token = 1;
    association->position = 0;
}

void z_create_association(ZAssociation *association) {
    if (!association->associated) {
        z_fail("NOTASSOCIATED", "empty association");
    }
    if (association->existing) {
        z_fail("CREATEFAIL", "file already exists");
    }
    FILE *file = fopen(association->path, "wb");
    if (file == NULL) { z_fail("CREATEFAIL", "cannot create file"); }
    fclose(file);
    association->existing = 1;
    association->readable = 1;
    association->writeable = 1;
    association->indexable = 1;
    association->sequencible = 1;
    association->variable = 1;
}

void z_delete_association(ZAssociation *association) {
    if (!association->associated) {
        z_fail("NOTASSOCIATED", "empty association");
    }
    if (!association->existing) {
        z_fail("DELETEFAIL", "file does not exist");
    }
    if (remove(association->path) != 0) {
        z_fail("DELETEFAIL", "cannot delete file");
    }
    association->existing = 0;
    association->readable = 0;
    association->writeable = 0;
}

void z_dissociate(ZAssociation *association) {
    if (!association->associated) {
        z_fail("NOTASSOCIATED", "empty association");
    }
    z_string_drop(association->path);
    association->path = NULL;
    association->associated = 0;
    association->existing = 0;
    association->readable = 0;
    association->writeable = 0;
    association->indexable = 0;
    association->sequencible = 0;
    association->variable = 0;
    association->connection_token = 0;
    association->position = 0;
}

static int z_access_connected(const ZAccess *access) {
    if (!access->connected || access->association == NULL) { return 0; }
    if (!access->association->associated) { return 0; }
    return access->association->connection_token == access->connection_token;
}

ZAssociation *z_get_association(ZAccess *access) {
    if (!z_access_connected(access)) {
        return NULL;
    }
    return access->association;
}

int z_association_is_associated(const ZAssociation *association) {
    return association->associated;
}

/* --- Associations and access locations -------------------------------- */
int64_t z_access_usage(const ZAccess *access) {
    if (!z_access_connected(access)) {
        z_fail("NOTCONNECTED", "access location is not connected");
    }
    return access->usage;
}

int z_access_out_of_file(const ZAccess *access) {
    if (!z_access_connected(access)) {
        z_fail("NOTCONNECTED", "access location is not connected");
    }
    return access->out_of_file;
}

int z_association_attribute(const ZAssociation *association, int attribute) {
    if (!association->associated) {
        z_fail("NOTASSOCIATED", "empty association");
    }
    switch (attribute) {
        case 0: return association->existing;
        case 1: return association->readable;
        case 2: return association->writeable;
        case 3: return association->indexable;
        case 4: return association->sequencible;
        case 5: return association->variable;
        default: return 0;
    }
}

static int z_modify_text_equal(const char *left, const char *right) {
    while (*left != '\0' && *right != '\0') {
        char a = *left++;
        char b = *right++;
        if (a >= 'a' && a <= 'z') { a = (char)(a - 'a' + 'A'); }
        if (b >= 'a' && b <= 'z') { b = (char)(b - 'a' + 'A'); }
        if (a != b) { return 0; }
    }
    return *left == '\0' && *right == '\0';
}

void z_modify_association_usage(ZAssociation *association, int64_t usage) {
    if (!association->associated) {
        z_fail("NOTASSOCIATED", "empty association");
    }
    switch (usage) {
        case 0:
            association->readable = 1;
            association->writeable = 0;
            break;
        case 1:
            association->readable = 0;
            association->writeable = 1;
            break;
        case 2:
            association->readable = 1;
            association->writeable = 1;
            break;
        default:
            z_fail("MODIFYFAIL", "association properties cannot be modified");
    }
}

void z_modify_association_chars(ZAssociation *association, const char *command) {
    if (!association->associated) {
        z_fail("NOTASSOCIATED", "empty association");
    }
    char buffer[128];
    size_t length = strlen(command);
    while (length > 0 && (command[0] == ' ' || command[0] == '\t')) {
        command++;
        length--;
    }
    while (length > 0 && (command[length - 1] == ' ' || command[length - 1] == '\t')) {
        length--;
    }
    if (length >= sizeof(buffer)) {
        z_fail("MODIFYFAIL", "association properties cannot be modified");
    }
    memcpy(buffer, command, length);
    buffer[length] = '\0';
    int setting = 1;
    char *name = buffer;
    char *equals = strchr(buffer, '=');
    if (equals != NULL) {
        *equals = '\0';
        const char *value = equals + 1;
        while (*value == ' ' || *value == '\t') { value++; }
        if (z_modify_text_equal(value, "TRUE")) {
            setting = 1;
        } else if (z_modify_text_equal(value, "FALSE")) {
            setting = 0;
        } else {
            z_fail("MODIFYFAIL", "association properties cannot be modified");
        }
    } else if (length >= 4
        && (name[0] == 'N' || name[0] == 'n')
        && (name[1] == 'O' || name[1] == 'o')
        && (name[2] == 'T' || name[2] == 't')
        && name[3] == ' ') {
        name += 4;
        setting = 0;
    }
    while (*name == ' ' || *name == '\t') { name++; }
    if (z_modify_text_equal(name, "READABLE") || z_modify_text_equal(name, "READONLY")) {
        association->readable = setting;
    } else if (z_modify_text_equal(name, "WRITEABLE") || z_modify_text_equal(name, "WRITEONLY")) {
        association->writeable = setting;
    } else if (z_modify_text_equal(name, "READWRITE")) {
        association->readable = setting;
        association->writeable = setting;
    } else if (z_modify_text_equal(name, "INDEXABLE")) {
        association->indexable = setting;
    } else if (z_modify_text_equal(name, "SEQUENCIBLE")) {
        association->sequencible = setting;
    } else if (z_modify_text_equal(name, "VARIABLE")) {
        association->variable = setting;
    } else {
        z_fail("MODIFYFAIL", "association properties cannot be modified");
    }
}

void z_connect_access_ex(
    ZAccess *access,
    ZAssociation *association,
    int usage,
    int where,
    int indexed,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high,
    int explicit_usage
) {
    if (!association->associated) {
        z_fail("NOTASSOCIATED", "empty association");
    }
    if (!association->existing) {
        z_fail("CONNECTFAIL", "association has no existing file");
    }
    if ((usage == 0 && !association->readable)
        || (usage == 1 && !association->writeable)
        || (usage == 2 && (!association->readable || !association->writeable))) {
        z_fail("CONNECTFAIL", "association attributes do not allow this connection");
    }
    if (indexed && !association->indexable) {
        z_fail("CONNECTFAIL", "association is not indexable");
    }
    if (!indexed && !association->sequencible) {
        z_fail("CONNECTFAIL", "association is not sequencible");
    }
    if (!indexed && explicit_usage && usage == 2) {
        z_fail("CONNECTFAIL", "sequential access cannot be READWRITE");
    }
    size_t count = z_file_line_count(association->path);
    int64_t base;
    if (where == 0) {
        base = 0;
    } else if (where == 1) {
        if (association->connection_token == 0) {
            z_fail("CONNECTFAIL", "SAME requires an existing connection");
        }
        base = association->position;
    } else if (where == 2) {
        base = (int64_t)count;
    } else {
        z_fail("CONNECTFAIL", "invalid WHERE value");
        base = 0;
    }
    int64_t position = base;
    if (has_index) {
        if (indexed && (index < low || index > high)) {
            z_fail_record_index(index);
        }
        position = base + index - low;
    }
    if (!indexed && usage == 1) {
        z_file_truncate_lines(association->path, position > 0 ? (size_t)position : 0);
    }
    association->next_token++;
    if (association->next_token == 0) { association->next_token = 1; }
    association->connection_token = association->next_token;
    association->position = position;
    association->indexable = association->indexable || indexed;
    z_string_assign(&access->path, association->path);
    access->connected = 1;
    access->usage = usage;
    access->indexed = indexed;
    access->position = position;
    access->out_of_file = 0;
    access->association = association;
    access->connection_token = association->connection_token;
}

void z_connect_access(
    ZAccess *access,
    ZAssociation *association,
    int usage,
    int where,
    int indexed,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high
) {
    z_connect_access_ex(
        access, association, usage, where, indexed, has_index, index, low, high, 0
    );
}

void z_disconnect_access(ZAccess *access) {
    if (!z_access_connected(access)) {
        z_fail("NOTCONNECTED", "access location is not connected");
    }
    if (access->association->connection_token == access->connection_token) {
        access->association->connection_token = 0;
        access->association->position = access->position;
    }
    z_string_drop(access->path);
    access->path = NULL;
    access->connected = 0;
    access->out_of_file = 0;
    access->association = NULL;
    access->connection_token = 0;
}

const char *z_read_record(
    ZAccess *access,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high
) {
    if (!z_access_connected(access)) {
        z_fail("NOTCONNECTED", "access location is not connected");
    }
    if (access->usage == 1) {
        z_fail("READFAIL", "access location is write-only");
    }
    if (!access->indexed && access->out_of_file) {
        z_fail("READFAIL", "access location is at end of file");
    }
    int64_t position = has_index ? index : access->position;
    if (access->indexed && (position < low || position > high)) {
        z_fail_record_index(position);
    }
    if (position < 0) {
        z_fail("RANGEFAIL", "negative record index");
    }
    const char *record = z_file_read_line(access->path, position);
    if (record == NULL) {
        access->out_of_file = 1;
        char *empty = (char *)z_rc_alloc(1);
        empty[0] = '\0';
        return empty;
    }
    access->position = position + 1;
    access->out_of_file = 0;
    if (access->association->connection_token == access->connection_token) {
        access->association->position = access->position;
    }
    return record;
}

void z_write_record(
    ZAccess *access,
    int has_index,
    int64_t index,
    const char *record,
    int64_t low,
    int64_t high
) {
    if (!z_access_connected(access)) {
        z_fail("NOTCONNECTED", "access location is not connected");
    }
    if (access->usage == 0) {
        z_fail("WRITEFAIL", "access location is read-only");
    }
    int64_t position = has_index ? index : access->position;
    if (access->indexed || has_index) {
        if (position < low || position > high) {
            z_fail_record_index(position);
        }
        if (position < 0) {
            z_fail("RANGEFAIL", "negative record index");
        }
        z_file_write_line(access->path, position, record);
        access->position = position + 1;
    } else {
        FILE *file = fopen(access->path, "ab");
        if (file == NULL) { z_fail("WRITEFAIL", "cannot open file"); }
        fputs(record, file);
        fputc('\n', file);
        fclose(file);
        access->position++;
    }
    if (access->association->connection_token == access->connection_token) {
        access->association->position = access->position;
    }
}

static int z_hex_nibble(char value) {
    if (value >= '0' && value <= '9') { return value - '0'; }
    if (value >= 'a' && value <= 'f') { return value - 'a' + 10; }
    if (value >= 'A' && value <= 'F') { return value - 'A' + 10; }
    return -1;
}

int z_read_record_hex(
    ZAccess *access,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high,
    void *out,
    int64_t size
) {
    const char *line = z_read_record(access, has_index, index, low, high);
    size_t length = strlen(line);
    if (length == 0) {
        if (size > 0) { memset(out, 0, (size_t)size); }
        z_rc_release((void *)line);
        return 0;
    }
    if ((int64_t)length != size * 2) {
        z_rc_release((void *)line);
        z_fail("READFAIL", "record size does not match record mode");
    }
    unsigned char *bytes = (unsigned char *)out;
    for (int64_t index = 0; index < size; index++) {
        int high_nibble = z_hex_nibble(line[index * 2]);
        int low_nibble = z_hex_nibble(line[index * 2 + 1]);
        if (high_nibble < 0 || low_nibble < 0) {
            z_rc_release((void *)line);
            z_fail("READFAIL", "malformed binary record");
        }
        bytes[index] = (unsigned char)((high_nibble << 4) | low_nibble);
    }
    z_rc_release((void *)line);
    return 1;
}

void z_write_record_hex(
    ZAccess *access,
    int has_index,
    int64_t index,
    const void *record,
    int64_t size,
    int64_t low,
    int64_t high
) {
    z_write_record_bytes(access, has_index, index, record, size, low, high);
}

static void z_record_buffer_reserve(ZRecordBuffer *buffer, int64_t extra) {
    if (extra < 0 || buffer->len > INT64_MAX - extra) {
        z_fail("WRITEFAIL", "record is too large");
    }
    int64_t needed = buffer->len + extra;
    if (needed <= buffer->cap) { return; }
    int64_t cap = buffer->cap > 0 ? buffer->cap : 32;
    while (cap < needed) {
        if (cap > INT64_MAX / 2) { cap = needed; break; }
        cap *= 2;
    }
    unsigned char *data = (unsigned char *)realloc(buffer->data, (size_t)cap);
    if (data == NULL) { abort(); }
    buffer->data = data;
    buffer->cap = cap;
}

static void z_record_buffer_bytes(ZRecordBuffer *buffer, const void *data, int64_t len) {
    if (len == 0) { return; }
    z_record_buffer_reserve(buffer, len);
    memcpy(buffer->data + buffer->len, data, (size_t)len);
    buffer->len += len;
}

void z_record_buffer_init(ZRecordBuffer *buffer) {
    buffer->data = NULL;
    buffer->len = 0;
    buffer->cap = 0;
}

void z_record_buffer_free(ZRecordBuffer *buffer) {
    free(buffer->data);
    buffer->data = NULL;
    buffer->len = 0;
    buffer->cap = 0;
}

void z_record_buffer_u8(ZRecordBuffer *buffer, int value) {
    unsigned char byte = (unsigned char)(value & 0xff);
    z_record_buffer_bytes(buffer, &byte, 1);
}

void z_record_buffer_i32(ZRecordBuffer *buffer, int32_t value) {
    unsigned char bytes[4];
    uint32_t raw = (uint32_t)value;
    for (int index = 0; index < 4; index++) {
        bytes[index] = (unsigned char)((raw >> (index * 8)) & 0xff);
    }
    z_record_buffer_bytes(buffer, bytes, 4);
}

void z_record_buffer_i64(ZRecordBuffer *buffer, int64_t value) {
    unsigned char bytes[8];
    uint64_t raw = (uint64_t)value;
    for (int index = 0; index < 8; index++) {
        bytes[index] = (unsigned char)((raw >> (index * 8)) & 0xff);
    }
    z_record_buffer_bytes(buffer, bytes, 8);
}

void z_record_buffer_f64(ZRecordBuffer *buffer, double value) {
    uint64_t raw = 0;
    memcpy(&raw, &value, sizeof(raw));
    z_record_buffer_i64(buffer, (int64_t)raw);
}

void z_record_buffer_string(ZRecordBuffer *buffer, const char *value) {
    if (value == NULL) { value = ""; }
    int64_t length = (int64_t)strlen(value);
    z_record_buffer_i64(buffer, length);
    z_record_buffer_bytes(buffer, value, length);
}

void z_record_reader_init(ZRecordReader *reader, const void *data, int64_t len) {
    reader->data = data != NULL ? (const unsigned char *)data : (const unsigned char *)"";
    reader->len = len > 0 ? len : 0;
    reader->pos = 0;
}

static int z_record_reader_take(
    ZRecordReader *reader,
    int64_t count,
    const unsigned char **out
) {
    if (count < 0) {
        z_fail("READFAIL", "malformed binary record");
    }
    if (reader->len == 0) {
        return 0;
    }
    if (reader->pos > reader->len || count > reader->len - reader->pos) {
        z_fail("READFAIL", "record size does not match record mode");
    }
    if (out != NULL) { *out = reader->data + reader->pos; }
    reader->pos += count;
    return 1;
}

int z_record_reader_u8(ZRecordReader *reader) {
    const unsigned char *bytes = NULL;
    if (!z_record_reader_take(reader, 1, &bytes)) { return 0; }
    return (int)bytes[0];
}

int32_t z_record_reader_i32(ZRecordReader *reader) {
    const unsigned char *bytes = NULL;
    if (!z_record_reader_take(reader, 4, &bytes)) { return 0; }
    uint32_t raw = (uint32_t)bytes[0]
        | ((uint32_t)bytes[1] << 8)
        | ((uint32_t)bytes[2] << 16)
        | ((uint32_t)bytes[3] << 24);
    return (int32_t)raw;
}

int64_t z_record_reader_i64(ZRecordReader *reader) {
    const unsigned char *bytes = NULL;
    if (!z_record_reader_take(reader, 8, &bytes)) { return 0; }
    uint64_t raw = 0;
    for (int index = 0; index < 8; index++) {
        raw |= ((uint64_t)bytes[index]) << (index * 8);
    }
    return (int64_t)raw;
}

double z_record_reader_f64(ZRecordReader *reader) {
    uint64_t raw = (uint64_t)z_record_reader_i64(reader);
    double value = 0.0;
    memcpy(&value, &raw, sizeof(value));
    return value;
}

static void z_record_store_string(const char **target, char *value) {
    const char *old = *target;
    *target = value;
    z_string_drop(old);
}

void z_record_reader_string(ZRecordReader *reader, const char **target) {
    const unsigned char *length_bytes = NULL;
    if (!z_record_reader_take(reader, 8, &length_bytes)) {
        char *empty = (char *)z_rc_alloc(1);
        empty[0] = '\0';
        z_record_store_string(target, empty);
        return;
    }
    uint64_t raw = 0;
    for (int index = 0; index < 8; index++) {
        raw |= ((uint64_t)length_bytes[index]) << (index * 8);
    }
    if (raw > (uint64_t)INT64_MAX) {
        z_fail("READFAIL", "record string is too long");
    }
    int64_t length = (int64_t)raw;
    const unsigned char *bytes = NULL;
    if (length > 0 && !z_record_reader_take(reader, length, &bytes)) {
        char *empty = (char *)z_rc_alloc(1);
        empty[0] = '\0';
        z_record_store_string(target, empty);
        return;
    }
    char *text = (char *)z_rc_alloc((size_t)length + 1);
    if (length > 0) { memcpy(text, bytes, (size_t)length); }
    text[length] = '\0';
    z_record_store_string(target, text);
}

void z_record_buffer_powerset(ZRecordBuffer *buffer, const ZPowerSet *value) {
    int64_t len = value != NULL ? (int64_t)value->len : 0;
    z_record_buffer_i64(buffer, len);
    for (int64_t index = 0; index < len; index++) {
        z_record_buffer_i64(buffer, value->items[index]);
    }
}

void z_record_buffer_ptr(ZRecordBuffer *buffer, const void *value) {
    if (value != NULL) {
        z_fail("WRITEFAIL", "non-null PTR record value is not supported");
    }
    z_record_buffer_u8(buffer, 0);
}

void z_record_reader_powerset(ZRecordReader *reader, void *target_slot) {
    ZPowerSet *target = (ZPowerSet *)target_slot;
    const unsigned char *length_bytes = NULL;
    if (!z_record_reader_take(reader, 8, &length_bytes)) {
        z_ps_drop(target);
        return;
    }
    uint64_t raw = 0;
    for (int index = 0; index < 8; index++) {
        raw |= ((uint64_t)length_bytes[index]) << (index * 8);
    }
    if (raw > (uint64_t)INT64_MAX / sizeof(int64_t)) {
        z_fail("READFAIL", "record powerset is too large");
    }
    int64_t count = (int64_t)raw;
    if (count > 0 && (uint64_t)count * sizeof(int64_t) > (uint64_t)INT64_MAX) {
        z_fail("READFAIL", "record powerset is too large");
    }
    if (count > 0 && reader->len > 0
        && (uint64_t)count * sizeof(int64_t) > (uint64_t)(reader->len - reader->pos)) {
        z_fail("READFAIL", "record size does not match record mode");
    }
    int64_t *items = NULL;
    if (count > 0) {
        items = (int64_t *)z_rc_alloc((size_t)count * sizeof(int64_t));
        for (int64_t index = 0; index < count; index++) {
            items[index] = z_record_reader_i64(reader);
        }
    }
    z_ps_drop(target);
    target->items = items;
    target->len = (size_t)count;
}

const void *z_record_reader_ptr(ZRecordReader *reader) {
    int tag = z_record_reader_u8(reader);
    if (tag != 0) {
        z_fail("READFAIL", "non-null PTR in record is not supported");
    }
    return NULL;
}

void *z_read_record_bytes(
    ZAccess *access,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high,
    int64_t *out_len
) {
    const char *line = z_read_record(access, has_index, index, low, high);
    size_t length = strlen(line);
    if (length == 0) {
        if (out_len != NULL) { *out_len = 0; }
        z_rc_release((void *)line);
        return NULL;
    }
    if ((length & 1u) != 0) {
        z_rc_release((void *)line);
        z_fail("READFAIL", "malformed binary record");
    }
    size_t size = length / 2;
    unsigned char *bytes = (unsigned char *)z_rc_alloc(size + 1);
    for (size_t position = 0; position < size; position++) {
        int high_nibble = z_hex_nibble(line[position * 2]);
        int low_nibble = z_hex_nibble(line[position * 2 + 1]);
        if (high_nibble < 0 || low_nibble < 0) {
            z_rc_release((void *)line);
            z_rc_release((void *)bytes);
            z_fail("READFAIL", "malformed binary record");
        }
        bytes[position] = (unsigned char)((high_nibble << 4) | low_nibble);
    }
    bytes[size] = 0;
    if (out_len != NULL) { *out_len = (int64_t)size; }
    z_rc_release((void *)line);
    return bytes;
}

void z_write_record_bytes(
    ZAccess *access,
    int has_index,
    int64_t index,
    const void *record,
    int64_t len,
    int64_t low,
    int64_t high
) {
    static const char digits[] = "0123456789abcdef";
    if (len < 0) { z_fail("WRITEFAIL", "record is too large"); }
    const unsigned char *bytes = (const unsigned char *)record;
    char *line = (char *)z_rc_alloc((size_t)len * 2 + 1);
    for (int64_t position = 0; position < len; position++) {
        line[position * 2] = digits[(bytes[position] >> 4) & 0x0f];
        line[position * 2 + 1] = digits[bytes[position] & 0x0f];
    }
    line[len * 2] = '\0';
    z_write_record(access, has_index, index, line, low, high);
    z_rc_release((void *)line);
}

void z_write_record_buffer(
    ZAccess *access,
    int has_index,
    int64_t index,
    const ZRecordBuffer *buffer,
    int64_t low,
    int64_t high
) {
    z_write_record_bytes(
        access, has_index, index, buffer->data, buffer->len, low, high
    );
}

void z_record_bytes_release(void *bytes) {
    z_rc_release(bytes);
}

/* --- Text locations --------------------------------------------------- */
const char *z_text_view(const ZText *text) {
    const char *record = text->record_alias != NULL
        ? *text->record_alias
        : text->record;
    return record == NULL ? "" : record;
}

static size_t z_utf8_count(const char *text) {
    size_t count = 0;
    for (const unsigned char *cursor = (const unsigned char *)text; *cursor != 0; cursor++) {
        if ((*cursor & 0xC0) != 0x80) {
            count++;
        }
    }
    return count;
}

static size_t z_utf8_offset(const char *text, size_t chars) {
    const unsigned char *cursor = (const unsigned char *)text;
    while (*cursor != 0 && chars > 0) {
        cursor++;
        while ((*cursor & 0xC0) == 0x80) {
            cursor++;
        }
        chars--;
    }
    return (size_t)((const char *)cursor - text);
}

static size_t z_utf8_decode(const char *text, size_t offset, int *value) {
    const unsigned char *cursor = (const unsigned char *)text + offset;
    unsigned char first = cursor[0];
    if (first < 0x80) {
        *value = first;
        return 1;
    }
    int length;
    int result;
    if ((first & 0xE0) == 0xC0) {
        length = 2;
        result = first & 0x1F;
    } else if ((first & 0xF0) == 0xE0) {
        length = 3;
        result = first & 0x0F;
    } else if ((first & 0xF8) == 0xF0) {
        length = 4;
        result = first & 0x07;
    } else {
        *value = first;
        return 1;
    }
    for (int i = 1; i < length; i++) {
        if ((cursor[i] & 0xC0) != 0x80) {
            *value = first;
            return 1;
        }
        result = (result << 6) | (cursor[i] & 0x3F);
    }
    *value = result;
    return (size_t)length;
}

static size_t z_utf8_encode(int value, char out[5]) {
    unsigned int code = (unsigned int)value;
    if (code < 0x80) {
        out[0] = (char)code;
        out[1] = '\0';
        return 1;
    }
    if (code < 0x800) {
        out[0] = (char)(0xC0 | (code >> 6));
        out[1] = (char)(0x80 | (code & 0x3F));
        out[2] = '\0';
        return 2;
    }
    if (code < 0x10000) {
        out[0] = (char)(0xE0 | (code >> 12));
        out[1] = (char)(0x80 | ((code >> 6) & 0x3F));
        out[2] = (char)(0x80 | (code & 0x3F));
        out[3] = '\0';
        return 3;
    }
    out[0] = (char)(0xF0 | (code >> 18));
    out[1] = (char)(0x80 | ((code >> 12) & 0x3F));
    out[2] = (char)(0x80 | ((code >> 6) & 0x3F));
    out[3] = (char)(0x80 | (code & 0x3F));
    out[4] = '\0';
    return 4;
}

const char **z_text_get_record(ZText *text) {
    return text->record_alias != NULL
        ? text->record_alias
        : (const char **)&text->record;
}

void z_text_set_record(ZText *text, const char **record) {
    text->record_alias = record;
    if (record == NULL || *record == NULL) {
        text->len = 0;
    } else {
        text->len = strlen(*record);
    }
}

ZText z_text_from_string(const char *value) {
    size_t len = strlen(value);
    char *copy = (char *)z_rc_alloc(len + 1);
    memcpy(copy, value, len + 1);
    ZText text = { copy, NULL, len, 0, { NULL, 0, 0, 0, 0, 0, 0, NULL }, NULL };
    return text;
}

ZAccess *z_text_get_access(ZText *text) {
    return text->access == NULL ? &text->embedded_access : text->access;
}

void z_text_set_access(ZText *text, ZAccess *access) {
    text->access = access;
}

int64_t z_text_usage(const ZText *text) {
    if (text->access == NULL || !z_access_connected(text->access)) {
        z_fail("NOTCONNECTED", "text location is not connected");
    }
    return text->access->usage;
}

int z_text_out_of_file(const ZText *text) {
    if (text->access == NULL || !z_access_connected(text->access)) {
        z_fail("NOTCONNECTED", "text location is not connected");
    }
    return text->access->out_of_file;
}

void z_connect_text_ex(
    ZText *text,
    ZAssociation *association,
    int usage,
    int where,
    int indexed,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high,
    int explicit_usage
) {
    ZAccess *access = z_text_get_access(text);
    z_connect_access_ex(
        access,
        association,
        usage,
        where,
        indexed,
        has_index,
        index,
        low,
        high,
        explicit_usage
    );
    text->access = access;
}

void z_connect_text(
    ZText *text,
    ZAssociation *association,
    int usage,
    int where,
    int indexed,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high
) {
    z_connect_text_ex(
        text, association, usage, where, indexed, has_index, index, low, high, 0
    );
}

void z_disconnect_text(ZText *text) {
    ZAccess *access = z_text_get_access(text);
    z_disconnect_access(access);
    text->access = access;
}

int z_text_begin_read(
    ZText *text,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high,
    size_t limit
) {
    if (text->access == NULL || !z_access_connected(text->access)) {
        if (has_index) {
            if (index < 0 || (size_t)index > limit) {
                z_fail("TEXTFAIL", "text index is outside the text length");
            }
            text->index = index;
        }
        return -1;
    }
    ZAccess *access = text->access;
    if (access->usage == 1) {
        z_fail("READFAIL", "text access location is write-only");
    }
    if (!access->indexed && access->out_of_file) {
        return 0;
    }
    int64_t position = has_index ? index : access->position;
    if (access->indexed && (position < low || position > high)) {
        z_fail_record_index(position);
    }
    if (position < 0) {
        z_fail("RANGEFAIL", "negative record index");
    }
    const char *record = z_file_read_line(access->path, position);
    if (record == NULL) {
        access->out_of_file = 1;
        return 0;
    }
    z_text_assign(text, record, limit);
    z_rc_release((void *)record);
    access->position = position + 1;
    access->out_of_file = 0;
    if (access->association != NULL && access->association->connection_token == access->connection_token) {
        access->association->position = access->position;
    }
    text->index = 0;
    return 1;
}

void z_text_begin_write(
    ZText *text,
    int has_index,
    int64_t index,
    int64_t low,
    int64_t high,
    size_t limit
) {
    if (text->access == NULL || !z_access_connected(text->access)) {
        if (has_index) {
            if (index < 0 || (size_t)index > limit) {
                z_fail("TEXTFAIL", "text index is outside the text length");
            }
            text->index = index;
        }
        return;
    }
    ZAccess *access = text->access;
    if (access->usage == 0) {
        z_fail("WRITEFAIL", "text access location is read-only");
    }
    int64_t position = has_index ? index : access->position;
    if (access->indexed && (position < low || position > high)) {
        z_fail_record_index(position);
    }
    if (position < 0) {
        z_fail("RANGEFAIL", "negative record index");
    }
    access->position = position;
    text->index = 0;
}

void z_text_end_write(ZText *text) {
    if (text->access == NULL || !z_access_connected(text->access)) {
        text->index = 0;
        return;
    }
    z_file_write_line(text->access->path, text->access->position, z_text_view(text));
    text->access->position++;
    if (text->access->association != NULL && text->access->association->connection_token == text->access->connection_token) {
        text->access->association->position = text->access->position;
    }
}

void z_text_assign(ZText *text, const char *value, size_t limit) {
    size_t len = strlen(value);
    if (z_utf8_count(value) > limit) {
        z_fail("TEXTFAIL", "text record exceeds the text length");
    }
    if (text->record_alias != NULL) {
        z_string_assign(text->record_alias, value);
        text->len = len;
        return;
    }
    char *copy = (char *)z_rc_alloc(len + 1);
    memcpy(copy, value, len + 1);
    z_rc_release(text->record);
    text->record = copy;
    text->len = len;
}

void z_text_assign_slot(ZText *target, const ZText *value) {
    z_text_assign_value(target, *value);
}

void z_text_assign_value(ZText *target, ZText value) {
    z_string_assign((const char **)&target->record, z_text_view(&value));
    target->record_alias = NULL;
    target->len = value.len;
    target->index = value.index;
    if (value.access != NULL) {
        target->embedded_access = *value.access;
        target->access = &target->embedded_access;
    } else {
        target->access = NULL;
    }
}

void z_text_drop(ZText *value) {
    if (value->record_alias == NULL) {
        z_rc_release(value->record);
    }
    if (value->access == &value->embedded_access) {
        z_access_drop(&value->embedded_access);
    }
    value->record = NULL;
    value->record_alias = NULL;
    value->len = 0;
    value->index = 0;
    value->access = NULL;
}

void z_text_drop_slot(void *value) {
    z_text_drop((ZText *)value);
}

void z_text_write(ZText *text, const char *value, size_t limit) {
    if (text->index < 0) {
        z_fail("TEXTFAIL", "negative text index");
    }
    const char *old = z_text_view(text);
    size_t old_bytes = strlen(old);
    size_t old_chars = z_utf8_count(old);
    size_t at_chars = (size_t)text->index;
    size_t add_bytes = strlen(value);
    size_t add_chars = z_utf8_count(value);
    size_t end_chars = at_chars + add_chars;
    if (end_chars > limit) {
        z_fail("TEXTFAIL", "text record exceeds the text length");
    }
    size_t final_chars = old_chars > end_chars ? old_chars : end_chars;
    if (final_chars > limit) {
        z_fail("TEXTFAIL", "text record exceeds the text length");
    }
    size_t prefix_bytes = z_utf8_offset(old, at_chars);
    size_t pad_chars = at_chars > old_chars ? at_chars - old_chars : 0;
    size_t suffix_start = z_utf8_offset(old, end_chars);
    size_t suffix_bytes = old_bytes > suffix_start ? old_bytes - suffix_start : 0;
    size_t total = prefix_bytes + pad_chars + add_bytes + suffix_bytes;
    char *copy = (char *)malloc(total + 1);
    if (copy == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
    if (prefix_bytes > 0) {
        memcpy(copy, old, prefix_bytes);
    }
    if (pad_chars > 0) {
        memset(copy + prefix_bytes, ' ', pad_chars);
    }
    size_t write_at = prefix_bytes + pad_chars;
    memcpy(copy + write_at, value, add_bytes);
    if (suffix_bytes > 0) {
        memcpy(copy + write_at + add_bytes, old + suffix_start, suffix_bytes);
    }
    copy[total] = '\0';
    z_text_assign(text, copy, limit);
    free(copy);
    text->index = (int64_t)end_chars;
}

static void z_text_write_int(ZText *text, int64_t value, size_t limit) {
    char buffer[64];
    snprintf(buffer, sizeof(buffer), "%lld", (long long)value);
    z_text_write(text, buffer, limit);
}

static void z_text_write_bool(ZText *text, int value, size_t limit) {
    z_text_write(text, value ? "TRUE" : "FALSE", limit);
}

static void z_text_write_char(ZText *text, int value, size_t limit) {
    char buffer[5];
    z_utf8_encode(value, buffer);
    z_text_write(text, buffer, limit);
}

static void z_text_write_string(ZText *text, const char *value, size_t limit) {
    z_text_write(text, value, limit);
}

static void z_text_write_padded(
    ZText *text,
    const char *value,
    size_t limit,
    int64_t width,
    int left,
    char pad,
    int overflow
) {
    size_t len = z_utf8_count(value);
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    if (width == 0) {
        z_text_write(text, value, limit);
        return;
    }
    size_t target = (size_t)width;
    if (len > target) {
        if (overflow) {
            char *stars = (char *)malloc(target + 1);
            if (stars == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
            memset(stars, '*', target);
            stars[target] = '\0';
            z_text_write(text, stars, limit);
            free(stars);
        } else if (left) {
            size_t bytes = z_utf8_offset(value, target);
            char *copy = (char *)malloc(bytes + 1);
            if (copy == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
            memcpy(copy, value, bytes);
            copy[bytes] = '\0';
            z_text_write(text, copy, limit);
            free(copy);
        } else {
            size_t start = z_utf8_offset(value, len - target);
            z_text_write(text, value + start, limit);
        }
        return;
    }
    size_t pad_count = target - len;
    size_t value_bytes = strlen(value);
    char *out = (char *)malloc(pad_count + value_bytes + 1);
    if (out == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
    if (left) {
        memcpy(out, value, value_bytes);
        memset(out + value_bytes, pad, pad_count);
    } else {
        memset(out, pad, pad_count);
        memcpy(out + pad_count, value, value_bytes);
    }
    out[pad_count + value_bytes] = '\0';
    z_text_write(text, out, limit);
    free(out);
}

void z_text_write_int_format(
    ZText *text,
    int64_t value,
    size_t limit,
    int base,
    int64_t width,
    int left,
    char pad,
    int overflow
) {
    char raw[80];
    int position = 0;
    if (value < 0) {
        raw[position++] = '-';
    }
    uint64_t magnitude = value < 0
        ? (uint64_t)(-(value + 1)) + 1
        : (uint64_t)value;
    char digits[64];
    int count = 0;
    if (magnitude == 0) {
        digits[count++] = '0';
    } else {
        while (magnitude != 0) {
            unsigned digit = (unsigned)(magnitude % (uint64_t)base);
            digits[count++] = (char)(digit < 10 ? '0' + digit : 'a' + (digit - 10));
            magnitude /= (uint64_t)base;
        }
    }
    while (count > 0) {
        raw[position++] = digits[--count];
    }
    raw[position] = '\0';
    z_text_write_padded(text, raw, limit, width, left, pad, overflow);
}

void z_text_write_bool_format(
    ZText *text,
    int value,
    size_t limit,
    int64_t width,
    int left,
    char pad,
    int overflow
) {
    z_text_write_padded(text, value ? "TRUE" : "FALSE", limit, width, left, pad, overflow);
}

void z_text_write_char_format(
    ZText *text,
    int value,
    size_t limit,
    int64_t width,
    int left,
    char pad,
    int overflow
) {
    char buffer[5];
    z_utf8_encode(value, buffer);
    z_text_write_padded(text, buffer, limit, width, left, pad, overflow);
}

void z_text_write_string_format(
    ZText *text,
    const char *value,
    size_t limit,
    int64_t width,
    int left,
    char pad,
    int overflow
) {
    z_text_write_padded(text, value, limit, width, left, pad, overflow);
}

void z_text_write_float_format(
    ZText *text,
    double value,
    size_t limit,
    int scientific,
    int64_t width,
    int left,
    char pad,
    int overflow,
    int fractional_width,
    int exponent_width
) {
    char raw[256];
    if (!scientific) {
        if (fractional_width >= 0) {
            snprintf(raw, sizeof(raw), "%.*f", fractional_width, value);
        } else {
            snprintf(raw, sizeof(raw), "%.17g", value);
        }
        z_text_write_padded(text, raw, limit, width, left, pad, overflow);
        return;
    }

    char buffer[256];
    if (fractional_width >= 0) {
        snprintf(buffer, sizeof(buffer), "%.*e", fractional_width, value);
    } else {
        snprintf(buffer, sizeof(buffer), "%.17e", value);
    }
    char *exponent_marker = strchr(buffer, 'e');
    if (exponent_marker == NULL) {
        z_text_write_padded(text, buffer, limit, width, left, pad, overflow);
        return;
    }
    *exponent_marker = '\0';
    char *mantissa = buffer;
    char *exponent = exponent_marker + 1;
    if (fractional_width < 0) {
        size_t length = strlen(mantissa);
        while (length > 1 && mantissa[length - 1] == '0') {
            mantissa[--length] = '\0';
        }
        if (length > 1 && mantissa[length - 1] == '.') {
            mantissa[--length] = '\0';
        }
    }
    int negative = 0;
    if (*exponent == '+' || *exponent == '-') {
        negative = *exponent == '-';
        exponent++;
    }
    while (*exponent == '0' && exponent[1] != '\0') {
        exponent++;
    }
    int width_value = exponent_width > 0 ? exponent_width : 3;
    char result[256];
    if (negative) {
        snprintf(
            result,
            sizeof(result),
            "%se-%0*d",
            mantissa,
            width_value,
            atoi(exponent)
        );
    } else {
        snprintf(
            result,
            sizeof(result),
            "%se%0*d",
            mantissa,
            width_value,
            atoi(exponent)
        );
    }
    z_text_write_padded(text, result, limit, width, left, pad, overflow);
}

double z_text_read_float_format(
    ZText *text,
    size_t limit,
    int64_t width,
    int left,
    char pad
) {
    (void)limit;
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    const char *view = z_text_view(text);
    size_t start_chars = (size_t)text->index;
    size_t start = z_utf8_offset(view, start_chars);
    if (width == 0) {
        size_t at = start;
        while (at < text->len && (view[at] == ' ' || view[at] == '\t')) { at++; }
        size_t begin = at;
        if (at < text->len && (view[at] == '+' || view[at] == '-')) { at++; }
        while (at < text->len) {
            char ch = view[at];
            if ((ch >= '0' && ch <= '9') || ch == '.' || ch == 'e' || ch == 'E'
                || ch == '+' || ch == '-') {
                at++;
            } else {
                break;
            }
        }
        char *token = (char *)malloc(at - begin + 1);
        if (token == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
        memcpy(token, view + begin, at - begin);
        token[at - begin] = '\0';
        char *end = NULL;
        double value = strtod(token, &end);
        if (end == token) {
            free(token);
            z_fail("TEXTFAIL", "invalid floating-point value in text");
        }
        free(token);
        size_t chars = 0;
        for (size_t i = 0; i < at; i++) {
            if (((unsigned char)view[i] & 0xC0) != 0x80) {
                chars++;
            }
        }
        text->index = (int64_t)chars;
        return value;
    }
    if (start_chars + (size_t)width > z_utf8_count(view)) {
        z_fail("TEXTFAIL", "text slice is out of bounds");
    }
    size_t byte_end = z_utf8_offset(view, start_chars + (size_t)width);
    size_t count = byte_end - start;
    char *field = (char *)malloc(count + 1);
    if (field == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
    memcpy(field, view + start, count);
    field[count] = '\0';
    char *begin = field;
    char *finish = field + count;
    if (left) {
        while (finish > begin && finish[-1] == pad) { finish--; }
    } else {
        while (begin < finish && *begin == pad) { begin++; }
    }
    *finish = '\0';
    char *end = NULL;
    double value = strtod(begin, &end);
    if (end == begin || *end != '\0') {
        free(field);
        z_fail("TEXTFAIL", "invalid floating-point value in text");
    }
    free(field);
    text->index = (int64_t)(start_chars + (size_t)width);
    return value;
}

void z_text_read_literal(ZText *text, const char *expected, size_t limit) {
    (void)limit;
    if (text->index < 0) {
        z_fail("TEXTFAIL", "negative text index");
    }
    const char *view = z_text_view(text);
    size_t at_chars = (size_t)text->index;
    size_t at = z_utf8_offset(view, at_chars);
    size_t len = strlen(expected);
    if (at + len > text->len
        || memcmp(view + at, expected, len) != 0) {
        z_fail("TEXTFAIL", "text does not match the format");
    }
    text->index = (int64_t)(at_chars + z_utf8_count(expected));
}

static int64_t z_text_read_int(ZText *text, size_t limit) {
    (void)limit;
    if (text->index < 0) {
        z_fail("TEXTFAIL", "negative text index");
    }
    const char *view = z_text_view(text);
    size_t start_chars = (size_t)text->index;
    size_t at = z_utf8_offset(view, start_chars);
    if (at > text->len) {
        z_fail("TEXTFAIL", "text index is past the text");
    }
    while (at < text->len && view[at] == ' ') {
        at++;
    }
    char *end = NULL;
    long long value = strtoll(view + at, &end, 10);
    if (end == view + at) {
        z_fail("TEXTFAIL", "invalid numeric text");
    }
    size_t end_byte = (size_t)(end - view);
    size_t chars = 0;
    for (size_t i = 0; i < end_byte; i++) {
        if (((unsigned char)view[i] & 0xC0) != 0x80) {
            chars++;
        }
    }
    text->index = (int64_t)chars;
    return (int64_t)value;
}

static int64_t z_text_read_char(ZText *text, size_t limit) {
    (void)limit;
    const char *view = z_text_view(text);
    if (text->index < 0 || (size_t)text->index >= z_utf8_count(view)) {
        z_fail("TEXTFAIL", "text index is out of bounds");
    }
    size_t at = z_utf8_offset(view, (size_t)text->index);
    int value = 0;
    z_utf8_decode(view, at, &value);
    text->index++;
    return (int64_t)value;
}

static int z_text_read_bool(ZText *text, size_t limit) {
    (void)limit;
    if (text->index < 0) {
        z_fail("TEXTFAIL", "negative text index");
    }
    const char *view = z_text_view(text);
    size_t at_chars = (size_t)text->index;
    size_t at = z_utf8_offset(view, at_chars);
    if (at + 4 <= text->len && memcmp(view + at, "TRUE", 4) == 0) {
        text->index = (int64_t)(at_chars + 4);
        return 1;
    }
    if (at + 5 <= text->len && memcmp(view + at, "FALSE", 5) == 0) {
        text->index = (int64_t)(at_chars + 5);
        return 0;
    }
    z_fail("TEXTFAIL", "invalid boolean text");
    return 0;
}

static void z_text_pad_to(ZText *text, int64_t width, size_t limit) {
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    if ((size_t)width > limit) {
        z_fail("TEXTFAIL", "text record exceeds the text length");
    }
    const char *old = z_text_view(text);
    size_t old_bytes = strlen(old);
    size_t old_chars = z_utf8_count(old);
    if (old_chars < (size_t)width) {
        size_t pad_count = (size_t)width - old_chars;
        char *copy = (char *)malloc(old_bytes + pad_count + 1);
        if (copy == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
        if (old_bytes > 0) {
            memcpy(copy, old, old_bytes);
        }
        memset(copy + old_bytes, ' ', pad_count);
        copy[old_bytes + pad_count] = '\0';
        z_text_assign(text, copy, limit);
        free(copy);
    }
    text->index = width;
}

void z_text_edit_write(ZText *text, int code, int64_t width, size_t limit) {
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    switch (code) {
        case 0: {
            size_t count = (size_t)width;
            char *spaces = (char *)malloc(count + 1);
            if (spaces == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
            memset(spaces, ' ', count);
            spaces[count] = '\0';
            z_text_write(text, spaces, limit);
            free(spaces);
            break;
        }
        case 1: {
            if (width > INT64_MAX - text->index) {
                z_fail("TEXTFAIL", "text index overflow");
            }
            int64_t target = text->index + width;
            if ((size_t)target > limit) {
                z_fail("TEXTFAIL", "text record exceeds the text length");
            }
            if (z_utf8_count(z_text_view(text)) < (size_t)target) {
                z_text_pad_to(text, target, limit);
            } else {
                text->index = target;
            }
            break;
        }
        case 2:
            text->index -= width;
            if (text->index < 0) {
                z_fail("TEXTFAIL", "text index moved before the text");
            }
            break;
        case 3:
            z_text_pad_to(text, width, limit);
            break;
        default:
            z_fail("TEXTFAIL", "unknown editing clause");
    }
}

void z_text_edit_read(ZText *text, int code, int64_t width, size_t limit) {
    (void)limit;
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    size_t start = (size_t)text->index;
    size_t count = (size_t)width;
    size_t text_chars = z_utf8_count(z_text_view(text));
    switch (code) {
        case 0:
            if (start + count > text_chars) {
                z_fail("TEXTFAIL", "text slice is out of bounds");
            }
            {
                size_t begin = z_utf8_offset(z_text_view(text), start);
                size_t end = z_utf8_offset(z_text_view(text), start + count);
                for (size_t index = begin; index < end; index++) {
                    if (z_text_view(text)[index] != ' ' && z_text_view(text)[index] != '\t') {
                        z_fail("TEXTFAIL", "expected space characters");
                    }
                }
            }
            text->index = (int64_t)(start + count);
            break;
        case 1:
            text->index += width;
            if ((size_t)text->index > text_chars) {
                z_fail("TEXTFAIL", "text index moved past the text");
            }
            break;
        case 2:
            text->index -= width;
            if (text->index < 0) {
                z_fail("TEXTFAIL", "text index moved before the text");
            }
            break;
        case 3:
            if ((size_t)width > text_chars) {
                z_fail("TEXTFAIL", "text index moved past the text");
            }
            text->index = width;
            break;
        default:
            z_fail("TEXTFAIL", "unknown editing clause");
    }
}

void z_text_io_write(ZText *text, int control, size_t limit) {
    switch (control) {
        case 0:
        case 3:
            z_text_write(text, "\n", limit);
            break;
        case 1:
            z_text_write(text, "\f", limit);
            break;
        default:
            break;
    }
}

void z_text_io_read(ZText *text, int control, size_t limit) {
    (void)limit;
    char expected = '\0';
    switch (control) {
        case 0:
        case 3:
            expected = '\n';
            break;
        case 1:
            expected = '\f';
            break;
        default:
            return;
    }
    const char *view = z_text_view(text);
    size_t text_chars = z_utf8_count(view);
    if (text->index < 0 || (size_t)text->index >= text_chars
        || view[z_utf8_offset(view, (size_t)text->index)] != expected) {
        z_fail("TEXTFAIL", "expected a record separator");
    }
    text->index++;
}

static char z_text_upper(char value) {
    return value >= 'a' && value <= 'z' ? (char)(value - 'a' + 'A') : value;
}

int64_t z_text_read_int_format(
    ZText *text,
    size_t limit,
    int base,
    int64_t width,
    int left,
    char pad
) {
    (void)limit;
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    const char *view = z_text_view(text);
    size_t start_chars = (size_t)text->index;
    size_t start = z_utf8_offset(view, start_chars);
    if (width == 0) {
        size_t at = start;
        while (at < text->len && (view[at] == ' ' || view[at] == '\t')) { at++; }
        char *end = NULL;
        long long value = strtoll(view + at, &end, base);
        if (end == view + at) {
            z_fail("TEXTFAIL", "invalid numeric text");
        }
        size_t end_byte = (size_t)(end - view);
        size_t chars = 0;
        for (size_t i = 0; i < end_byte; i++) {
            if (((unsigned char)view[i] & 0xC0) != 0x80) {
                chars++;
            }
        }
        text->index = (int64_t)chars;
        return (int64_t)value;
    }
    if (start_chars + (size_t)width > z_utf8_count(view)) {
        z_fail("TEXTFAIL", "text slice is out of bounds");
    }
    size_t byte_end = z_utf8_offset(view, start_chars + (size_t)width);
    size_t count = byte_end - start;
    char *field = (char *)malloc(count + 1);
    if (field == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
    memcpy(field, view + start, count);
    field[count] = '\0';
    char *begin = field;
    char *finish = field + count;
    if (left) {
        while (finish > begin && finish[-1] == pad) { finish--; }
    } else {
        while (begin < finish && *begin == pad) { begin++; }
    }
    *finish = '\0';
    char *end = NULL;
    long long value = strtoll(begin, &end, base);
    if (end == begin || *end != '\0') {
        free(field);
        z_fail("TEXTFAIL", "invalid integer in text");
    }
    free(field);
    text->index = (int64_t)(start_chars + (size_t)width);
    return (int64_t)value;
}

int z_text_read_bool_format(
    ZText *text,
    size_t limit,
    int64_t width,
    int left,
    char pad
) {
    (void)limit;
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    const char *view = z_text_view(text);
    size_t start_chars = (size_t)text->index;
    size_t start = z_utf8_offset(view, start_chars);
    size_t count = width == 0 ? 0 : (size_t)width;
    if (count > 0 && start_chars + count > z_utf8_count(view)) {
        z_fail("TEXTFAIL", "text slice is out of bounds");
    }
    char *field = NULL;
    const char *begin;
    size_t length;
    if (count == 0) {
        begin = view + start;
        length = text->len > start ? text->len - start : 0;
    } else {
        size_t byte_end = z_utf8_offset(view, start_chars + count);
        size_t byte_count = byte_end - start;
        field = (char *)malloc(byte_count + 1);
        if (field == NULL) { z_fail("ALLOCATEFAIL", "out of memory"); }
        memcpy(field, view + start, byte_count);
        field[byte_count] = '\0';
        begin = field;
        length = byte_count;
        if (left) {
            while (length > 0 && field[length - 1] == pad) { length--; }
        } else {
            size_t skip = 0;
            while (skip < length && field[skip] == pad) { skip++; }
            begin = field + skip;
            length -= skip;
        }
    }
    while (length > 0 && (*begin == ' ' || *begin == '\t')) {
        begin++;
        length--;
    }
    int result;
    if (length >= 4 && z_text_upper(begin[0]) == 'T' && z_text_upper(begin[1]) == 'R'
        && z_text_upper(begin[2]) == 'U' && z_text_upper(begin[3]) == 'E') {
        result = 1;
        if (count == 0) {
            size_t end_byte = (size_t)(begin - view) + 4;
            size_t chars = 0;
            for (size_t i = 0; i < end_byte; i++) {
                if (((unsigned char)view[i] & 0xC0) != 0x80) {
                    chars++;
                }
            }
            text->index = (int64_t)chars;
        } else {
            text->index = (int64_t)(start_chars + count);
        }
    } else if (length >= 5 && z_text_upper(begin[0]) == 'F' && z_text_upper(begin[1]) == 'A'
        && z_text_upper(begin[2]) == 'L' && z_text_upper(begin[3]) == 'S'
        && z_text_upper(begin[4]) == 'E') {
        result = 0;
        if (count == 0) {
            size_t end_byte = (size_t)(begin - view) + 5;
            size_t chars = 0;
            for (size_t i = 0; i < end_byte; i++) {
                if (((unsigned char)view[i] & 0xC0) != 0x80) {
                    chars++;
                }
            }
            text->index = (int64_t)chars;
        } else {
            text->index = (int64_t)(start_chars + count);
        }
    } else {
        free(field);
        z_fail("TEXTFAIL", "expected TRUE or FALSE");
        result = 0;
    }
    if (field != NULL) { free(field); }
    return result;
}

int64_t z_text_read_char_format(
    ZText *text,
    size_t limit,
    int64_t width,
    int left,
    char pad
) {
    (void)limit;
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    const char *view = z_text_view(text);
    size_t start_chars = (size_t)text->index;
    size_t start = z_utf8_offset(view, start_chars);
    if (width == 0) {
        if (start >= text->len) {
            z_fail("TEXTFAIL", "expected a character");
        }
        int value = 0;
        z_utf8_decode(view, start, &value);
        text->index++;
        return (int64_t)value;
    }
    size_t count = (size_t)width;
    if (start_chars + count > z_utf8_count(view)) {
        z_fail("TEXTFAIL", "text slice is out of bounds");
    }
    size_t byte_end = z_utf8_offset(view, start_chars + count);
    size_t begin = start;
    size_t finish = byte_end;
    if (left) {
        while (finish > begin && view[finish - 1] == pad) { finish--; }
    } else {
        while (begin < finish && view[begin] == pad) { begin++; }
    }
    if (begin >= finish) {
        z_fail("TEXTFAIL", "expected one character");
    }
    {
        int value = 0;
        size_t next = z_utf8_decode(view, begin, &value);
        if (begin + next != finish) {
            z_fail("TEXTFAIL", "expected one character");
        }
        text->index = (int64_t)(start_chars + count);
        return (int64_t)value;
    }
}

const char *z_text_read_string_format(
    ZText *text,
    size_t limit,
    int64_t width
) {
    (void)limit;
    if (width < 0) {
        z_fail("TEXTFAIL", "negative variable width");
    }
    const char *view = z_text_view(text);
    size_t start_chars = (size_t)text->index;
    size_t start = z_utf8_offset(view, start_chars);
    size_t text_chars = z_utf8_count(view);
    size_t count = width == 0
        ? (text_chars > start_chars ? text_chars - start_chars : 0)
        : (size_t)width;
    if (start_chars + count > text_chars) {
        z_fail("TEXTFAIL", "text slice is out of bounds");
    }
    size_t byte_end = z_utf8_offset(view, start_chars + count);
    size_t bytes = byte_end - start;
    char *result = (char *)z_rc_alloc(bytes + 1);
    memcpy(result, view + start, bytes);
    result[bytes] = '\0';
    text->index = (int64_t)(start_chars + count);
    return result;
}

void z_text_reset_index(ZText *text) {
    text->index = 0;
}

int64_t z_text_index_slot(const ZText *text) {
    return z_text_get_index(*text);
}

int64_t z_text_get_index(ZText text) {
    return text.index;
}

void z_text_set_index(ZText *text, int64_t index, size_t limit) {
    if (index < 0 || (size_t)index > limit) {
        z_fail("TEXTFAIL", "text index is outside the text length");
    }
    text->index = index;
}

int z_text_equal_text(const ZText *left, const ZText *right) {
    return strcmp(z_text_view(left), z_text_view(right)) == 0;
}

int z_text_equal_string(const ZText *left, const char *right) {
    return strcmp(z_text_view(left), right) == 0;
}

int z_slice_equal_text(
    ZText *left,
    int64_t left_len,
    ZText *right,
    int64_t right_len
) {
    if (left_len != right_len) { return 0; }
    for (int64_t index = 0; index < left_len; index++) {
        if (!z_text_equal_text(&left[index], &right[index])) { return 0; }
    }
    return 1;
}

