// SPDX-License-Identifier: AGPL-3.0-only
use super::{nearest, Visual, LIMIT};
use std::cell::RefCell;

// Each Wasm instance owns a single table. JavaScript fills the returned views
// after allocation. Queries never grow memory or accept pointers from JS.
struct Table {
    rows: Vec<Visual>,
    flags: Vec<u8>,
    result: [u32; LIMIT],
}

thread_local! {
    static TABLE: RefCell<Table> = const { RefCell::new(Table {
        rows: Vec::new(),
        flags: Vec::new(),
        result: [0; LIMIT],
    }) };
}

#[no_mangle]
pub extern "C" fn allocate(length: usize) -> *mut Visual {
    TABLE.with_borrow_mut(|table| {
        table.rows.resize(length, Visual::default());
        table.flags.resize(length, 0);
        table.rows.as_mut_ptr()
    })
}

#[no_mangle]
pub extern "C" fn flags() -> *mut u8 {
    TABLE.with_borrow_mut(|table| table.flags.as_mut_ptr())
}

#[no_mangle]
pub extern "C" fn matches() -> *const u32 {
    TABLE.with_borrow(|table| table.result.as_ptr())
}

#[no_mangle]
pub extern "C" fn rank(seed: usize, mask: u8) -> usize {
    TABLE.with_borrow_mut(|table| nearest(&table.rows, &table.flags, mask, seed, &mut table.result))
}
