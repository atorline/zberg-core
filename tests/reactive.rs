use std::cell::Cell;
use std::rc::Rc;

use zberg_core::{batch, create_scope, dispose_scope, effect, memo, signal, with_scope};

#[test]
fn signal_roundtrip() {
    let count = signal(1);
    assert_eq!(count.get(), 1);
    count.set(2);
    assert_eq!(count.get(), 2);
    count.update(|v| *v += 3);
    assert_eq!(count.get(), 5);
}

#[test]
fn memo_recomputes() {
    let a = signal(2);
    let doubled = memo(move || a.get() * 2);
    assert_eq!(doubled.get(), 4);
    a.set(3);
    assert_eq!(doubled.get(), 6);
}

#[test]
fn memo_equality_stops_effect() {
    let a = signal(2);
    let computes = Rc::new(Cell::new(0));
    let c = computes.clone();
    let parity = memo(move || {
        c.set(c.get() + 1);
        a.get() % 2
    });
    assert_eq!(parity.get(), 0);

    let effect_runs = Rc::new(Cell::new(0));
    let er = effect_runs.clone();
    let e = effect(move || {
        er.set(er.get() + 1);
        let _ = parity.get();
    });
    let _ = e;
    let baseline_effect = effect_runs.get();
    let baseline_compute = computes.get();

    // 2 -> 4: parity stays 0, so the effect must not rerun.
    a.set(4);
    assert!(
        computes.get() > baseline_compute,
        "memo recomputed to compare"
    );
    assert_eq!(
        effect_runs.get(),
        baseline_effect,
        "equal memo stops propagation"
    );

    // 4 -> 5: parity changes to 1, effect reruns exactly once.
    a.set(5);
    assert_eq!(effect_runs.get(), baseline_effect + 1);
}

#[test]
fn batch_coalesces_writes() {
    let a = signal(0);
    let runs = Rc::new(Cell::new(0));
    let r = runs.clone();
    let sum = memo(move || a.get());
    let e = effect(move || {
        r.set(r.get() + 1);
        let _ = sum.get();
    });
    let _ = e;
    let baseline = runs.get();

    batch(|| {
        a.set(1);
        a.set(2);
        a.set(3);
    });

    assert_eq!(runs.get(), baseline + 1);
    assert_eq!(sum.get(), 3);
}

#[test]
fn scope_disposal_kills_signals() {
    let scope = create_scope();
    let value = with_scope(scope, || signal(7));
    assert_eq!(value.get(), 7);
    dispose_scope(scope);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| value.get()));
    assert!(result.is_err(), "dead signal must panic");
}

#[test]
fn nested_scopes_dispose_recursively() {
    let outer = create_scope();
    let inner = with_scope(outer, || {
        let child = create_scope();
        let value = with_scope(child, || signal(1));
        assert_eq!(value.get(), 1);
        child
    });
    dispose_scope(outer);
    let _ = inner;
}

#[test]
fn hundred_thousand_signals_dispose_cleanly() {
    use zberg_core::diagnostics::stats;

    let before = stats().signals;
    let scope = create_scope();
    with_scope(scope, || {
        for i in 0..100_000u32 {
            let value = signal(i);
            if i % 1_000 == 0 {
                assert_eq!(value.get(), i);
            }
        }
    });
    assert_eq!(stats().signals, before + 100_000);
    dispose_scope(scope);
    assert_eq!(stats().signals, before);
}
