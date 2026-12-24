//! Process-wide memory tuning: allocator limits and the bounded Tokio runtime.
//!
//! The app runs a small Tauri UI next to a download engine, so every extra
//! worker thread costs a stack mapping and allocator arena. These knobs keep
//! both the glibc heap and Tauri's async runtime bounded.

use std::time::Duration;

/// Tauri's default multi-thread runtime sizes its worker pool from the host
/// CPU count and keeps up to 512 blocking threads alive for five minutes.
/// Two workers are plenty for the event loops and timers this app runs, and
/// the blocking pool is capped so a burst of `spawn_blocking` work does not
/// leave dozens of idle threads behind.
pub const RUNTIME_WORKER_THREADS: usize = 2;
pub const RUNTIME_MAX_BLOCKING_THREADS: usize = 32;
pub const RUNTIME_BLOCKING_KEEP_ALIVE: Duration = Duration::from_secs(30);

/// Builds the bounded Tokio runtime shared with Tauri through
/// `tauri::async_runtime::set`.
pub fn runtime_builder() -> tokio::runtime::Builder {
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    builder
        .worker_threads(RUNTIME_WORKER_THREADS)
        .max_blocking_threads(RUNTIME_MAX_BLOCKING_THREADS)
        .thread_keep_alive(RUNTIME_BLOCKING_KEEP_ALIVE)
        .thread_name("zylra-async")
        .enable_all();
    builder
}

/// Caps glibc's per-thread malloc arenas at two before any worker thread
/// starts. Each arena reserves a 64 MiB heap region; without the cap every
/// thread group can create another one. No-op outside glibc Linux.
pub fn tune_allocator() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: `mallopt` is safe to call before threads are created and
        // `M_ARENA_MAX` takes a positive arena count.
        unsafe {
            libc::mallopt(libc::M_ARENA_MAX, 2);
        }
    }
}

/// Returns free heap pages to the OS after a memory-heavy step (archive
/// compression, a finished download, destroying the WebView window). glibc
/// keeps freed pages mapped for reuse otherwise, which inflates RSS for the
/// rest of the session. No-op outside glibc Linux.
pub fn trim_allocator() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: `malloc_trim` only releases free pages from the heap and
        // tolerates any argument.
        unsafe {
            libc::malloc_trim(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_is_bounded_and_usable() {
        let runtime = runtime_builder().build().expect("runtime builds");
        let metrics = runtime.metrics();
        assert_eq!(metrics.num_workers(), RUNTIME_WORKER_THREADS);
        const _: () = assert!(RUNTIME_WORKER_THREADS <= 2);
        const _: () = assert!(RUNTIME_MAX_BLOCKING_THREADS <= 32);
        assert!(RUNTIME_BLOCKING_KEEP_ALIVE <= Duration::from_secs(60));
        runtime.block_on(async {
            let joined = tokio::spawn(async { 7_u32 }).await.unwrap();
            assert_eq!(joined, 7);
        });
    }

    #[test]
    fn allocator_tuning_and_trim_are_safe_to_call() {
        tune_allocator();
        let data: Vec<u8> = vec![1; 4 * 1024 * 1024];
        drop(data);
        trim_allocator();
    }
}
