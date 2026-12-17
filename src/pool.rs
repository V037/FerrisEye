use crate::error::{Error, Result};
use rayon::{ThreadPool, ThreadPoolBuilder};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Upper bound on worker threads, to stop a typo from spawning thousands of threads.
pub const MAX_THREADS: usize = 256;

static POOLS: OnceLock<Mutex<HashMap<usize, &'static ThreadPool>>> = OnceLock::new();

/// Runs `job` on a pool with `threads` workers. `0` uses Rayon's global pool (all cores).
///
/// Pools are created once per thread count and reused, so there is no per-call spawn cost.
pub(crate) fn run<R: Send>(threads: usize, job: impl FnOnce() -> R + Send) -> Result<R> {
    if threads == 0 {
        return Ok(job());
    }
    let threads = threads.min(MAX_THREADS);
    let pool = {
        let mut pools = POOLS
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        match pools.get(&threads) {
            Some(pool) => *pool,
            None => {
                let pool = ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .thread_name(|i| format!("ferriseye-{i}"))
                    .build()
                    .map_err(|e| Error::ThreadPool(e.to_string()))?;
                // Leaked on purpose: one small pool per distinct thread count, alive for the process.
                let pool: &'static ThreadPool = Box::leak(Box::new(pool));
                pools.insert(threads, pool);
                pool
            }
        }
    };
    Ok(pool.install(job))
}
