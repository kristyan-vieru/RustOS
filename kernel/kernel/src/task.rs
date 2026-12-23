#![allow(dead_code)]

use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::pic;

/// Callee-saved register frame saved/restored by `switch_context`.
/// Field order matches the push/pop sequence in `switch_context`:
/// [rsp] rbp, [rsp+8] rbx, [rsp+16] r12, [rsp+24] r13, [rsp+32] r14,
/// [rsp+40] r15, [rsp+48] return address slot.
#[repr(C)]
pub struct Context {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub rbx: u64,
    pub rbp: u64,
    pub rsp: u64,
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Running,
    Done,
}

pub struct Task {
    pub id: u64,
    pub name: &'static [u8],
    pub state: TaskState,
    pub ctx: Context,
    pub stack: Vec<u8>,
}

const STACK_SIZE: usize = 16 * 1024;
const STACK_ALIGN: u64 = 16;
const FRAME_SIZE: u64 = 56; // 6 callee-saved regs + return address slot
const SLICE_TICKS: u64 = 5; // preemption time slice, in PIT ticks

/// Preemptive scheduling: off by default until `init()` runs and the shell
/// explicitly enables it with `preempt on`.
static PREEMPT_ENABLED: AtomicBool = AtomicBool::new(false);

/// Remaining ticks in the current time slice.
static SLICE_REMAINING: AtomicU64 = AtomicU64::new(SLICE_TICKS);

/// Guards scheduler queue mutations against re-entrancy (e.g. a PIT tick
/// landing while `yield_now` is mid-mutation). Held only around the
/// mutation, never across `switch_context`, so a suspended task can never
/// hold it while switched out.
static SCHED_LOCK: AtomicBool = AtomicBool::new(false);

static mut TASKS: Vec<Task> = Vec::new();
static mut CURRENT: usize = 0;
static mut NEXT_ID: u64 = 1;

static DEMO_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Increment the shared demo counter (used by the shell `spawn` demo task).
pub fn demo_tick() -> u64 {
    DEMO_COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}

/// Switch from the task at `old` to the task at `new`.
///
/// Saves the outgoing task's callee-saved registers, loads the incoming
/// task's stack pointer, restores its registers, and returns to wherever
/// the incoming task last suspended. For a freshly spawned task the return
/// target is its entry function, set up by `spawn`.
#[unsafe(naked)]
pub extern "C" fn switch_context(old: *mut Context, new: *const Context) {
    core::arch::naked_asm!(
        "push r15",
        "push r14",
        "push r13",
        "push r12",
        "push rbx",
        "push rbp",
        "mov [rdi + 48], rsp",
        "mov rsp, [rsi + 48]",
        "pop rbp",
        "pop rbx",
        "pop r12",
        "pop r13",
        "pop r14",
        "pop r15",
        "ret"
    );
}

/// Initialize the scheduler, wrapping the current boot flow as Task 0
/// (`"shell"`). Must be called once, after the heap allocator is ready.
pub fn init() {
    PREEMPT_ENABLED.store(false, Ordering::Release);
    SLICE_REMAINING.store(SLICE_TICKS, Ordering::Relaxed);
    unsafe {
        let mut saved_rsp: u64 = 0;
        core::arch::asm!("mov {}, rsp", out(reg) saved_rsp);
        TASKS.push(Task {
            id: 0,
            name: b"shell",
            state: TaskState::Running,
            ctx: Context {
                r15: 0,
                r14: 0,
                r13: 0,
                r12: 0,
                rbx: 0,
                rbp: 0,
                rsp: saved_rsp,
            },
            stack: Vec::new(),
        });
        NEXT_ID = 1;
    }
}

/// Spawn a new task with the given name and entry point. The task begins in
/// the `Ready` state with a 16 KiB, 16-byte aligned stack and runs when the
/// scheduler next switches to it.
pub fn spawn(name: &'static [u8], entry: fn()) {
    unsafe {
        let mut stack = Vec::with_capacity(STACK_SIZE + (STACK_ALIGN as usize));
        stack.resize(STACK_SIZE + (STACK_ALIGN as usize), 0);
        let ptr = stack.as_mut_ptr() as u64;
        let aligned = (ptr + (STACK_ALIGN - 1)) & !(STACK_ALIGN - 1);
        let stack_top = aligned + STACK_SIZE as u64;
        let sp = stack_top - FRAME_SIZE;

        // Build the initial register frame so the first `switch_context` into
        // this task pops these values and `ret`s straight into `entry`.
        // [sp]     = rbp   [sp+8]  = rbx   [sp+16] = r12   [sp+24] = r13
        // [sp+32]  = r14   [sp+40] = r15   [sp+48] = entry (ret target)
        let frame: [u64; 7] = [0, 0, 0, 0, 0, 0, entry as u64];
        core::ptr::copy_nonoverlapping(frame.as_ptr(), sp as *mut u64, 7);

        let id = NEXT_ID;
        NEXT_ID += 1;
        TASKS.push(Task {
            id,
            name,
            state: TaskState::Ready,
            ctx: Context {
                r15: 0,
                r14: 0,
                r13: 0,
                r12: 0,
                rbx: 0,
                rbp: 0,
                rsp: sp,
            },
            stack,
        });
    }
}

/// Pick the next `Ready` task round-robin, skipping `cur`. Falls back to `cur`.
fn pick_next_ready(cur: usize) -> usize {
    unsafe {
        let n = TASKS.len();
        if n <= 1 {
            return cur;
        }
        let mut i = (cur + 1) % n;
        while i != cur {
            if TASKS[i].state == TaskState::Ready {
                return i;
            }
            i = (i + 1) % n;
        }
        cur
    }
}

/// Yield the processor to the next `Ready` task (round-robin). No-op if none.
///
/// Queue mutations are guarded by `SCHED_LOCK` so the PIT tick handler
/// cannot preempt them mid-mutation. The lock is released before
/// `switch_context` so a task switched out never holds it while suspended.
pub fn yield_now() {
    if SCHED_LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return; // scheduler busy: skip, do not corrupt the queue
    }
    unsafe {
        let cur = CURRENT;
        let next = pick_next_ready(cur);
        if next == cur {
            SCHED_LOCK.store(false, Ordering::Release);
            return;
        }
        TASKS[cur].state = TaskState::Ready;
        TASKS[next].state = TaskState::Running;
        CURRENT = next;
        SCHED_LOCK.store(false, Ordering::Release);
        switch_context(
            &mut TASKS[cur].ctx as *mut Context,
            &TASKS[next].ctx as *const Context,
        );
    }
}

/// Called from the PIT `IRQ 0` handler once per tick. Decrements the
/// time-slice counter and, when it expires, preempts the current task in
/// favor of the next `Ready` task (only when preemption is enabled).
///
/// Sends PIC EOI first, then yields via `switch_context`. Interrupts stay
/// enabled across the switch (we mask nothing) and the interrupted task's
/// full register frame — including the IRQ handler's pushed registers — is
/// captured in its `Context`, so `iretq` completes correctly when it
/// resumes.
pub fn preempt_tick() {
    let mut remaining = SLICE_REMAINING.load(Ordering::Relaxed);
    if remaining == 0 {
        remaining = SLICE_TICKS;
    }
    remaining -= 1;
    SLICE_REMAINING.store(remaining, Ordering::Relaxed);
    if remaining != 0 || !is_preempt_enabled() {
        return;
    }
    if SCHED_LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return; // scheduler busy: skip this preemption, nothing mutated
    }
    unsafe {
        let cur = CURRENT;
        let next = pick_next_ready(cur);
        if next == cur {
            SCHED_LOCK.store(false, Ordering::Release);
            return;
        }
        SLICE_REMAINING.store(SLICE_TICKS, Ordering::Relaxed);
        TASKS[cur].state = TaskState::Ready;
        TASKS[next].state = TaskState::Running;
        CURRENT = next;
        SCHED_LOCK.store(false, Ordering::Release);
        // EOI first so the PIC can signal the next tick while we switch,
        // then switch away without leaving interrupts masked.
        pic::end_of_interrupt(0);
        switch_context(
            &mut TASKS[cur].ctx as *mut Context,
            &TASKS[next].ctx as *const Context,
        );
    }
}

/// Enable or disable preemptive scheduling. Refills the time slice when
/// turning it on so the first slice starts fresh.
pub fn set_preempt(enabled: bool) {
    PREEMPT_ENABLED.store(enabled, Ordering::Release);
    if enabled {
        SLICE_REMAINING.store(SLICE_TICKS, Ordering::Relaxed);
    }
}

/// Returns true if preemptive scheduling is currently enabled.
pub fn is_preempt_enabled() -> bool {
    PREEMPT_ENABLED.load(Ordering::Acquire)
}

/// Snapshot of the shared demo counter incremented by the demo task.
pub fn demo_ticks() -> u64 {
    DEMO_COUNTER.load(Ordering::Relaxed)
}

/// Snapshot of all tasks: `(id, name, state)` — for the shell `ps` command.
pub fn tasks() -> Vec<(u64, &'static [u8], &'static str)> {
    unsafe {
        let mut out = Vec::new();
        for t in TASKS.iter() {
            let state = match t.state {
                TaskState::Running => "Running",
                TaskState::Ready => "Ready",
                TaskState::Done => "Done",
            };
            out.push((t.id, t.name, state));
        }
        out
    }
}
