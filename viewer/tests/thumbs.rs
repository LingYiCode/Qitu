// SPDX-License-Identifier: AGPL-3.0-only
#[path = "../src/thumbs.rs"]
mod thumbs;
use std::collections::HashMap;
use thumbs::Thumbnails;

#[test]
fn dense_windows_keep_every_visible_slot_and_a_separate_measurement_row() {
    let mut budget = Thumbnails::default();
    let mut slots = HashMap::new();
    let mut tick = 0;
    for first in [0, 32, 600, 300, 0] {
        let mut visible: Vec<usize> = (first..first + 250).collect();
        visible.push(first); // A visible selection can also be in the details pane.
        budget.update(&visible);
        assert!(budget.visible(first));
        for pass in 0..3 {
            for id in (1000..1010).chain(visible.iter().copied()) {
                tick += 1;
                if pass != 0 {
                    assert!(
                        slots.contains_key(&id),
                        "evicted {id} within the active frame"
                    );
                }
                slots.insert(id, tick);
                for (_, victim) in
                    budget.evict(slots.len() + 1, slots.iter().map(|(&id, &time)| (time, id)))
                {
                    assert!(slots.remove(&victim).is_some());
                }
            }
            assert!(slots.len() <= 274);
        }
    }
}

#[test]
fn narrowing_the_gallery_drops_old_slots_even_on_cache_hits() {
    let mut budget = Thumbnails::default();
    budget.update(&[2, 3, 4]);
    let evicted = budget.evict(220, (0..220).rev().map(|id| (id as u64, id)));
    assert_eq!(evicted.len(), 180);
    assert!(
        evicted
            .iter()
            .all(|&(_, id)| !budget.visible(id) && id < 183)
    );
    assert!(budget.evict(48, std::iter::empty()).is_empty());
}
