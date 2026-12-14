# zberg-core

Core of Zberg: arena handles, fine-grained signals, scopes, and a retained node tree. Headless and dependency-free.

Status: M1. Not published for users yet. The crates.io name is held at 0.0.1; this workspace is 0.1.0 and unpublished.

## What works

- Generational arena with 8-byte, `Copy` handles.
- `signal`, `ReadSignal`, `memo`, `effect`, `batch`, `untrack`.
- Scope ownership: disposing a scope frees its signals, memos, effects, and nodes.
- Memos stop propagation when `PartialEq` says the value is unchanged.
- Retained tree: `row`, `column`, `stack`, `text`, `spacer`.
- `view!` for intrinsic elements, string literals, and `{expr}` interpolation.
- `zberg-test`: headless mount, text queries, counting allocator.

## Example

```rust
use zberg_core::{column, signal, view};

let name = signal("Zberg".to_string());
let read = name.read_only();

let root = view! {
    <column>
        <text>{"hello"}</text>
        <text>{read}</text>
    </column>
};

name.set("Atorline".to_string());
// node_text(read node) == Some("Atorline")
```

## Rules

- Single-threaded. Handles are `!Send`.
- A handle that outlives its scope panics on access. This is intentional: silent staleness is worse.
- `memo` closures must be pure. An effect that writes signals reruns through the scheduler, bounded at 100 rounds.
- Node builders run once. Nothing is re-evaluated on signal change; text nodes bound to a signal resolve lazily.

## Not in M1

- `#[component]` with props and children. The macro is deferred until the component contract is designed.
- Attributes in `view!` (`class=...`) are rejected with a compile error.
- Layout, rendering, styling, events, and input.

## Tests

```bash
cargo test --workspace
cargo test -p zberg-core --test leak -- --test-threads=1
cargo clippy --workspace --all-targets -- -D warnings
```

The leak test mounts and disposes 1,000 trees and asserts the live heap does not grow beyond 64 KiB.

## Layout

```
src/arena.rs       generational storage
src/runtime.rs     thread-local runtime, dependency graph, flush
src/signal.rs      Signal and ReadSignal
src/memo.rs        Memo
src/effect.rs      Effect
src/scope.rs       ownership and disposal
src/tree.rs        NodeRecord, Element, builders' storage
src/view.rs        row/column/stack/text/spacer
src/diagnostics.rs live arena counts
macros/            view! proc macro
harness/           zberg-test
```
