# loop-retry

[![docs.rs](https://docs.rs/loop-retry/badge.svg)](https://docs.rs/loop-retry)
[![crates.io](https://img.shields.io/crates/v/loop-retry.svg)](https://crates.io/crates/loop-retry)
[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE)

Generic async retry with exponential backoff and jitter.

## Usage

```rust
use retry_backoff::{with_backoff, RetryConfig};

async fn fetch_data() -> Result<String, std::io::Error> {
    let config = RetryConfig::default();
    with_backoff(&config, || async {
        // Your fallible async operation here
        Ok("data".to_string())
    }).await.map_err(|e| e.into_inner())
}
```

## Configuration

```rust
use retry_backoff::{JitterMode, RetryConfig};
use std::time::Duration;

let config = RetryConfig {
    max_retries: 5,
    initial_delay: Duration::from_millis(200),
    max_delay: Duration::from_secs(10),
    backoff_multiplier: 2.0,
    jitter: true,
    jitter_mode: JitterMode::None,
};
```

## Jitter Modes

`RetryConfig::jitter_mode` selects how jitter is applied on top of the
capped exponential backoff. In every mode the jitter adds `[0, 10%)` of the
capped delay and the result is clamped to `max_delay` after jittering —
so a jittered delay always stays within the backoff shape.

- `JitterMode::None` — no jitter (or defer to the legacy `jitter: bool`
  toggle, which means `Full` when set).
- `JitterMode::Deterministic { seed }` — same seed + same attempt sequence
  always produce the same delay sequence (SplitMix64, no runtime entropy).
  Reproducible in tests; also ideal for multi-instance fleets where you
  want *stable* per-instance delay sequences instead of timer alignment.
- `JitterMode::Full` — random jitter from the crate's `rand` dependency
  (classic thundering-herd avoidance).

`JitterMode::deterministic_factor(seed, attempt)` is public, so consumers
with non-exponential schedules (fixed ladders, wrapping tables) can apply
the same deterministic jitter source to their own base delays.

```rust
use retry_backoff::{JitterMode, RetryConfig};
use std::time::Duration;

let reproducible = RetryConfig {
    max_retries: 5,
    initial_delay: Duration::from_millis(200),
    max_delay: Duration::from_secs(10),
    backoff_multiplier: 2.0,
    jitter: false,
    jitter_mode: JitterMode::Deterministic { seed: 0xDECAFBAD },
};
```

## Error Classification

Implement `IsRetryable` on your error type to control which errors trigger retries:

```rust
use retry_backoff::IsRetryable;

#[derive(Debug)]
enum MyError {
    Transient,
    Permanent,
}

impl std::fmt::Display for MyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MyError::Transient => write!(f, "transient error"),
            MyError::Permanent => write!(f, "permanent error"),
        }
    }
}

impl IsRetryable for MyError {
    fn is_retryable(&self) -> bool {
        matches!(self, MyError::Transient)
    }
}
```

## Where the truth lives

| Concern | File |
|---|---|
| Retry policy semantics, usage (normative) | `README.md` |
| Requirements REQ-RB-001..200 + traceability | `REQUIREMENTS.md` |
| Threat model | `THREAT-MODEL.md` |
| Security policy | `SECURITY.md` |
| Release history | `CHANGELOG.md` |

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
