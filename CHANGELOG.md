# Changelog

All notable changes to this project are documented here. Format: [Keep a
Changelog](https://keepachangelog.com/): versions follow [semver](https://semver.org).

## [0.2.0] - 2026-12-05

### Added

- `JitterMode` (`None` | `Deterministic { seed }` | `Full`) and
  `RetryConfig::jitter_mode`: a per-config jitter strategy. `Deterministic`
  derives the jitter factor from `(seed, attempt)` via SplitMix64: the
  same seed with the same attempt sequence always produces the same delay
  sequence (reproducible in tests, no runtime entropy, no extra
  dependency). `JitterMode::deterministic_factor` is public so consumers
  with non-exponential schedules can reuse the same source (survey
  worklist #9, kestrel supervisor + outbox migration).
- Property tests: determinism (same seed ⇒ same sequence) and bounds
  (every jittered delay stays in
  `[capped, min(capped * 1.1, max_delay)]`) for the deterministic and
  random modes; a `jitter_mode` dead-knob sweep in the config matrix.

### Changed

- **Breaking (0.x minor):** `RetryConfig` gains a public `jitter_mode`
  field; exhaustive struct literals must add it (typically
  `jitter_mode: JitterMode::None`). The legacy `jitter: bool` is unchanged
  and now means "use `Full` unless `jitter_mode` selects a mode"
  (`jitter_mode` takes precedence). Defaults preserve 0.1.x behavior.
- Delay contract tightened: the result is clamped to `max_delay` **after**
  jittering. Previously full-random jitter could exceed `max_delay` by up
  to 10%; jittered delays now always stay within the backoff shape.

## [0.1.1] - 2026-09-12

### Added

- `tests/config_matrix.rs`: behavior-observable test for every `RetryConfig`
  knob (`max_retries`, `initial_delay`, `backoff_multiplier`, `max_delay`,
  `jitter`) measured end-to-end through `with_backoff` under a paused tokio
  clock. Dead-knob sweep found zero dead knobs.

### Changed

- Dev-only: tokio dev-dependency gains `test-util` for deterministic clock
  tests. No public API changes.

## [0.1.0] - 2026-09-05

### Added

- Initial public release.
