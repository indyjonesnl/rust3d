//! Alone in this file, because a crash would take other tests down with it.

use std::thread;

use rust3d_render::list_adapters;

/// Opening NVIDIA's driver from several threads at once crashes unless guarded.
#[test]
fn drivers_can_be_opened_from_many_threads() {
    let expected = list_adapters();
    let threads: Vec<_> = (0..8)
        .map(|_| thread::spawn(|| (0..4).map(|_| list_adapters()).collect::<Vec<_>>()))
        .collect();
    for thread in threads {
        assert!(thread.join().expect("no panic").iter().all(|adapters| *adapters == expected));
    }
}
