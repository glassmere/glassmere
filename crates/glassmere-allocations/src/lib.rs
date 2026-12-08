//! Holds only `tests/allocations.rs`, which installs a counting global
//! allocator: the kernel crates forbid the unsafe that takes. It counts the
//! `alloc` and `realloc` calls of the calling thread, not bytes, frees or what
//! other threads allocate. Run it with `cargo test -p glassmere-allocations`.
#![forbid(unsafe_code)]
