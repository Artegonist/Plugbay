# Plugbay changes to btleplug 0.11.8

Source: the crates.io release selected by the previous Cargo.lock. Upstream
licenses and source are included with these changes:

- `src/corebluetooth/peripheral.rs`: notification broadcast capacity is 2048
  instead of 16, allowing the receiver task to drain a burst while a command
  is being written. This bounds retained notifications, not reply attempts.
- `src/common/util.rs`: the notification stream ends on broadcast lag instead
  of hiding the missing notifications. Plugbay treats this as a lost link,
  discards buffered frames and requires a new connection.
- `src/common/adapter_manager.rs`: returned guard lifetimes are explicit to
  satisfy the current Rust compiler's lifetime-syntax lint.
- `src/corebluetooth/central_delegate.rs`: redundant cast parentheses are
  removed. Both lint-only edits preserve upstream behavior.
- `Cargo.toml`: the homepage entry, identical to the repository URL, is removed
  to avoid Cargo's redundant-metadata warning. `Cargo.toml.orig` stays intact.
- Text files use LF line endings; trailing whitespace and extra blank lines at
  end of file are removed. The upstream Gradle wrapper JAR is unchanged.

Regression tests in `src/common/util.rs` exercise the stream changes with the real
broadcast receiver. Run `cargo test --manifest-path vendor/btleplug/Cargo.toml
--lib`. Keeping this exact release avoids changing
the platform API during the backend audit. Remove the patch when the selected
upstream release provides both adequate buffering and observable stream loss.
