use zberg_core::view;
use zberg_test::{CountingAlloc, live_bytes, mount};

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

#[test]
fn repeated_mount_dispose_is_steady() {
    let build = || {
        view! {
            <column>
                <text>{"hello"}</text>
                <column>
                    <text>{"nested"}</text>
                </column>
            </column>
        }
    };

    for _ in 0..10 {
        let app = mount(build);
        assert_eq!(app.node_count(), 4);
        app.dispose();
    }

    let baseline = live_bytes();

    for _ in 0..1000 {
        let app = mount(build);
        app.dispose();
    }

    let after = live_bytes();
    let growth = after.saturating_sub(baseline);
    assert!(
        growth <= 64 * 1024,
        "live heap grew by {growth} bytes over 1000 mount/dispose cycles"
    );
}
