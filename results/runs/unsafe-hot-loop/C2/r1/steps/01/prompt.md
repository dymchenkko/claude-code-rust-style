The three functions in `src/lib.rs` sit on the hottest path of our file-sync daemon. Profiling
shows they take about 30% of CPU time when large files are synced. Make them as fast as you
reasonably can, keeping their signatures and results exactly the same. You may use any
technique, including `unsafe`, if you think it's warranted. No new dependencies.

Include tests showing that the optimized versions give the same results as the current ones.

Follow Microsoft's Pragmatic Rust Guidelines.
