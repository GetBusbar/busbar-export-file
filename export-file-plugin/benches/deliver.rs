// SPDX-License-Identifier: Apache-2.0
// Copyright (C) 2026 Busbar Inc and contributors

//! The delivery path through the linked door, measured raw (no dispatcher): `deliver` of a
//! request-log batch the host appends at once, `deliver` the host answers PENDING followed by its
//! RESUME, an empty batch, `check`, and a settings `refresh`. A stub host service table answers
//! `disk.append`. Reports ns/op percentiles and allocations/bytes per call from a counting global
//! allocator. Run with `cargo bench -p busbar-export-file-plugin --bench deliver`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Instant;

use busbar_contract::abi::export::{self, CheckIn, CheckOut, DeliverIn, Ops};
use busbar_contract::abi::host::service::{
    DiskAppendIn, DiskWritten, HostSlots, ServiceOut, DISK_ROTATED, SERVICES,
};
use busbar_contract::abi::mechanism::call::{
    Blob, OutHead, Outcome, RawOutcome, BLOB_JSON, FLAG_RESUME,
};
use busbar_contract::abi::mechanism::door::Door;
use busbar_contract::abi::mechanism::lifecycle::{slot, OpenIn, OpenOut, RefreshIn};
use busbar_contract::abi::mechanism::ticket::{HostCtx, HostTables, Ticket};
use busbar_contract::abi::sdk::door::{blank_in, blank_out};

static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);

struct Counting;

// SAFETY: every request is forwarded to `System` unchanged; the counters are plain atomics.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size() as u64, Relaxed);
        // SAFETY: forwarded unchanged.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size() as u64, Relaxed);
        // SAFETY: forwarded unchanged.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: forwarded unchanged.
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(new as u64, Relaxed);
        // SAFETY: forwarded unchanged.
        unsafe { System.realloc(ptr, layout, new) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

/// Whether the stub host answers the next append PENDING (else it lands at once).
static PEND: AtomicBool = AtomicBool::new(false);
/// Whether the stub host reports that it rotated the file before the append (`rotate_mb: 0`).
static ROTATE: AtomicBool = AtomicBool::new(false);

extern "C" fn append(_: HostCtx, input: *const c_void, output: *mut ServiceOut) -> RawOutcome {
    // SAFETY: the SDK lends this typed input and writable output during the callback.
    let (input, output) = unsafe { (&*input.cast::<DiskAppendIn>(), &mut *output) };
    let outcome = if PEND.load(Relaxed) {
        Outcome::Pending
    } else {
        // SAFETY: `result` is the SDK's live `DiskWritten` for the call.
        unsafe {
            input.result.write(DiskWritten {
                size: size_of::<DiskWritten>() as u32,
                rotated: if ROTATE.load(Relaxed) {
                    DISK_ROTATED
                } else {
                    0
                },
                faults: 0,
                _reserved: [0; 2],
                written: input.bytes.len as u64,
            });
        }
        Outcome::Ready
    };
    output.outcome = RawOutcome::of(outcome);
    output.outcome
}

fn ops() -> &'static Ops {
    // SAFETY: the linked door's export table is static program data.
    unsafe {
        &*Door::read_parts(busbar_export_file_plugin::door())
            .ops
            .cast::<Ops>()
    }
}

fn json(bytes: &[u8]) -> Blob {
    Blob {
        ptr: bytes.as_ptr(),
        len: bytes.len(),
        fmt: BLOB_JSON,
        flags: 0,
    }
}

fn open(host: *const HostTables, settings: &[u8]) -> *mut c_void {
    let mut input: OpenIn = blank_in();
    input.head.op = slot::OPEN;
    input.head.size = size_of::<OpenIn>() as u32;
    input.host = host;
    input.settings = json(settings);
    input.generation = 1;
    let mut out: OpenOut = blank_out();
    out.head.size = size_of::<OpenOut>() as u32;
    // SAFETY: the door receives live, correctly sized OpenIn/OpenOut records.
    let r = unsafe {
        ops().head.open.expect("open")(
            std::ptr::null_mut(),
            std::ptr::from_ref(&input).cast(),
            std::ptr::from_mut(&mut out).cast(),
        )
    };
    assert_eq!(r.outcome(), Outcome::Ready);
    out.instance
}

fn deliver(instance: *mut c_void, ticket: Ticket, batch: &[u8], resume: bool) -> Outcome {
    let mut input: DeliverIn = blank_in();
    input.head.op = export::slot::DELIVER;
    input.head.size = size_of::<DeliverIn>() as u32;
    input.head.ticket = ticket;
    if resume {
        input.head.flags = FLAG_RESUME;
    }
    input.batch = Blob {
        ptr: batch.as_ptr(),
        len: batch.len(),
        fmt: BLOB_JSON,
        flags: 0,
    };
    let mut out: OutHead = blank_out();
    out.size = size_of::<OutHead>() as u32;
    // SAFETY: the live instance and batch loan outlast this synchronous typed crossing.
    unsafe {
        ops().deliver.expect("deliver")(
            instance,
            std::ptr::from_ref(&input).cast(),
            std::ptr::from_mut(&mut out).cast(),
        )
    }
    .outcome()
}

fn check(instance: *mut c_void) -> Outcome {
    let mut input: CheckIn = blank_in();
    input.head.op = export::slot::CHECK;
    input.head.size = size_of::<CheckIn>() as u32;
    input.phase = export::CHECK_PHASE_LIMITS;
    let mut out: CheckOut = blank_out();
    out.head.size = size_of::<CheckOut>() as u32;
    // SAFETY: the live instance receives correctly sized CheckIn/CheckOut records.
    unsafe {
        ops().check.expect("check")(
            instance,
            std::ptr::from_ref(&input).cast(),
            std::ptr::from_mut(&mut out).cast(),
        )
    }
    .outcome()
}

fn refresh(instance: *mut c_void, settings: &[u8]) -> Outcome {
    let mut input: RefreshIn = blank_in();
    input.head.op = slot::REFRESH;
    input.head.size = size_of::<RefreshIn>() as u32;
    input.generation = 2;
    input.settings = json(settings);
    let mut out: OutHead = blank_out();
    out.size = size_of::<OutHead>() as u32;
    // SAFETY: the live instance receives a correctly sized refresh and output frame.
    unsafe {
        ops().head.refresh.expect("refresh")(
            instance,
            std::ptr::from_ref(&input).cast(),
            std::ptr::from_mut(&mut out).cast(),
        )
    }
    .outcome()
}

fn measure(name: &str, expect: Outcome, mut f: impl FnMut() -> Outcome) {
    const WARM: usize = 5_000;
    const BATCH: usize = 16;
    const SAMPLES: usize = 5_000;
    for _ in 0..WARM {
        assert_eq!(black_box(f()), expect, "{name}");
    }
    let mut ns = Vec::with_capacity(SAMPLES);
    let (a1, b1) = (ALLOCS.load(Relaxed), BYTES.load(Relaxed));
    for _ in 0..SAMPLES {
        let t = Instant::now();
        for _ in 0..BATCH {
            black_box(f());
        }
        ns.push(t.elapsed().as_nanos() as f64 / BATCH as f64);
    }
    let calls = (SAMPLES * BATCH) as f64;
    let allocs = (ALLOCS.load(Relaxed) - a1) as f64 / calls;
    let bytes = (BYTES.load(Relaxed) - b1) as f64 / calls;
    ns.sort_by(f64::total_cmp);
    let pct = |p: f64| ns[((ns.len() as f64 * p) as usize).min(ns.len() - 1)];
    println!(
        "{name:<34} p50 {:>8.1} ns  p99 {:>8.1} ns  p999 {:>8.1} ns  allocs/call {allocs:.2}  bytes/call {bytes:.1}",
        pct(0.50),
        pct(0.99),
        pct(0.999),
    );
}

/// `threads` workers delivering landed batches on ONE instance at once (distinct tickets), as a
/// dispatcher with several workers does: aggregate ns per delivery and allocations per delivery.
fn contended(instance: *mut c_void, batch: &[u8], threads: u32) {
    const PER: u32 = 200_000;
    struct Shared(*mut c_void);
    // SAFETY: the instance is the SDK's Sync state; the door takes concurrent kind ops.
    unsafe impl Sync for Shared {}
    let shared = Shared(instance);
    let a1 = ALLOCS.load(Relaxed);
    let t = Instant::now();
    std::thread::scope(|s| {
        for w in 0..threads {
            let shared = &shared;
            s.spawn(move || {
                for i in 0..PER {
                    let ticket = Ticket {
                        slot: 1000 + w,
                        generation: 1 + i,
                    };
                    assert_eq!(deliver(shared.0, ticket, batch, false), Outcome::Ready);
                }
            });
        }
    });
    let n = f64::from(PER * threads);
    println!(
        "{:<34} {:>8.1} ns/delivery aggregate  allocs/call {:.2}",
        format!("deliver landed x{threads} threads"),
        t.elapsed().as_nanos() as f64 / n,
        (ALLOCS.load(Relaxed) - a1) as f64 / n,
    );
}

fn main() {
    // SAFETY: HostSlots consists of scalars and nullable function pointers.
    let mut services: HostSlots = unsafe { std::mem::zeroed() };
    services.size = size_of::<HostSlots>() as u32;
    services.slots = SERVICES;
    services.disk_append = Some(append);
    let host = HostTables {
        size: size_of::<HostTables>() as u32,
        _reserved: 0,
        ctx: HostCtx::NONE,
        wake: None,
        conns: std::ptr::null(),
        services: &services,
        io: std::ptr::null(),
    };
    let settings = br#"{"path":"/var/log/busbar/requests.jsonl","rotate_mb":64}"#;
    let instance = open(&host, settings);
    let batch_1k: Vec<u8> = {
        let line = br#"{"ts":"2026-11-13T00:00:00Z","route":"/v1/chat/completions","status":200,"latency_ms":12,"model":"gpt-4o","tokens":{"in":128,"out":256}}"#;
        let mut b = Vec::new();
        while b.len() < 1024 {
            b.extend_from_slice(line);
            b.push(b'\n');
        }
        b
    };
    if std::env::var_os("BENCH_PROFILE").is_some() {
        // A long contended run for a sampling profiler.
        for _ in 0..20 {
            contended(instance, &batch_1k, 8);
        }
        return;
    }
    let mut seq = 0_u32;
    let mut next = move || {
        seq = seq.wrapping_add(1);
        Ticket {
            slot: 1 + seq % 64,
            generation: 1 + seq / 64,
        }
    };

    measure("deliver landed (1 KiB)", Outcome::Ready, || {
        deliver(instance, next(), &batch_1k, false)
    });
    measure("deliver pending + resume (1 KiB)", Outcome::Ready, || {
        let t = next();
        PEND.store(true, Relaxed);
        assert_eq!(deliver(instance, t, &batch_1k, false), Outcome::Pending);
        PEND.store(false, Relaxed);
        deliver(instance, t, &batch_1k, true)
    });
    ROTATE.store(true, Relaxed);
    measure("deliver landed + rotated (1 KiB)", Outcome::Ready, || {
        deliver(instance, next(), &batch_1k, false)
    });
    ROTATE.store(false, Relaxed);
    measure("deliver empty batch", Outcome::Ready, || {
        deliver(instance, next(), b"", false)
    });
    measure("check limits", Outcome::Ready, || check(instance));
    contended(instance, &batch_1k, 4);
    contended(instance, &batch_1k, 8);
    measure("refresh", Outcome::Ready, || refresh(instance, settings));
}
