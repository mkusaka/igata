//! Compile the shared GC and fiber modules without a hosted guest runtime.
#![no_std]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trap {
    NullReference,
    InvalidReference,
    ResourceLimitExceeded,
    ArrayOutOfBounds,
    MemoryOutOfBounds,
    TableOutOfBounds,
    StackOverflow,
    UncaughtException(u32),
    UnhandledSuspension(u32),
}

#[path = "../../src/fibers.rs"]
pub mod fibers;
#[path = "../../src/gc.rs"]
pub mod gc;
