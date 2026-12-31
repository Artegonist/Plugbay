# Plugbay change to block 0.1.6

Source: the crates.io release selected by the previous Cargo.lock. The package
declares the MIT license. Changes relative to that release:

- `src/lib.rs` declares `_NSConcreteStackBlock` as the runtime's array of 32
  pointers and takes its raw address. The original declaration formed a
  reference to an uninhabited opaque `Class`. No such reference is formed now.
- The implicit C calling convention is written explicitly as `extern "C"`,
  and the manifests state edition 2015. Neither changes the ABI or block layout.
- A regression test checks that native heap copies keep a captured `Arc` alive
  and release it after the last block owner is dropped.
- The upstream C test fixture, omitted from the crates.io package, is restored
  from tag 0.1.6, commit `47178790cfc9d4a8b092051d8b413b78bd31254a`. Its
  build helper uses cc 1 in place of gcc 0.3; fixture behavior is unchanged.

Public types and ownership contracts remain unchanged. `.gitignore` excludes
local test builds and their lockfiles.

Run `cargo test --manifest-path vendor/block/Cargo.toml --lib` on macOS to
exercise copy, invocation, reference counts and disposal with libSystem.

Plugbay does not construct these blocks directly. `wgpu-hal 27.0.4` copies a
completion block to the heap before handing it to Metal. Its closure owns an
`Arc<AtomicU64>` and a numeric fence value, accesses only the atomic, and does
not capture the command buffer. This gives it a valid cross-thread lifetime
and avoids a command-buffer retain cycle.

`metal 0.32.0` exposes handler arguments using `block::Block`. `block2` uses
different Rust types, so a Cargo package substitution would not compile and
pointer-casting the two APIs would not establish their safety requirements.
A full migration belongs with a compatible `wgpu`/`metal` update. Other
upstream `block` APIs are not made safe for arbitrary use by this small patch.
