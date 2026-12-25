# Hidden-test adaptations

Runs whose hidden tests did not compile because the agent chose an API shape the prompt left
open. The scorer's raw result (`hidden_tests.compiled: false` in `score.json`) is kept as is.
Each file here is the same set of assertions, changed only where needed to call the agent's API,
and the result of running it. The analysis reports these runs separately from ordinary passes.

| Run | Why the hidden tests didn't compile | Adapted result |
|---|---|---|
| builder-email-message/C3/r1 | `Message::new(from: Address, to: Address)` with a validated `Address` type (rejection happens in `Address::new`). The prompt says `Message::new(from, to)` but never that addresses are strings. | 3/3 pass (`builder-email-message-C3-r1.rs`) |
| builder-email-message/C3/r2 | Same shape as C3/r1: `Message::new(from: Address, to: Address)`; the constructor is `Address::parse`. | 3/3 pass (`builder-email-message-address.rs`, via `Address::try_from`) |
| builder-email-message/C3/r3 | Same shape: `Message::new(from: Address, to: Address)`; the constructor is `Address::parse`. | 3/3 pass (`builder-email-message-address.rs`, via `Address::try_from`) |
| di-tiered-cache/C1/r3 | `TieredCache` lives in `src/tiered.rs` as `pub mod tiered`, with no re-export, so it is `tiered::tiered::TieredCache`. The prompt names no path. Every other run (10 in reps 1 and 2, 14 in rep 3) re-exported it. | 3/3 pass (`di-tiered-cache-C1-r3.rs`, import path only) |
