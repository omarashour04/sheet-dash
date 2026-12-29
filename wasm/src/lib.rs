//! `sheetdash_core::query` for the exported file: JSON in, JSON out, no wasm-bindgen.
//!
//! JavaScript asks for a buffer with `alloc`, writes UTF-8 into it and passes it to `load` or `query`,
//! which free it. `query` returns a new buffer as `pointer << 32 | length`, freed with `dealloc`.

use sheetdash_core::{Dataset, Filters, Spec};
use std::sync::Mutex;

static LOADED: Mutex<Option<(Dataset, Spec)>> = Mutex::new(None);

#[derive(serde::Deserialize)]
struct Payload {
    dataset: Dataset,
    spec: Spec,
}

#[no_mangle]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` and `len` must be a buffer this module handed out, not yet freed.
#[no_mangle]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

unsafe fn take(ptr: *mut u8, len: usize) -> Box<[u8]> {
    Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len))
}

/// Keeps the file's data and plan. Returns 1 when they were understood.
///
/// # Safety
/// `ptr` and `len` must be a buffer from `alloc`; it is freed here.
#[no_mangle]
pub unsafe extern "C" fn load(ptr: *mut u8, len: usize) -> i32 {
    let bytes = take(ptr, len);
    let Ok(payload) = serde_json::from_slice::<Payload>(&bytes) else { return 0 };
    *LOADED.lock().unwrap() = Some((payload.dataset, payload.spec));
    1
}

/// # Safety
/// `ptr` and `len` must be a buffer from `alloc`; it is freed here.
#[no_mangle]
pub unsafe extern "C" fn query(ptr: *mut u8, len: usize) -> u64 {
    let bytes = take(ptr, len);
    let filters: Filters = serde_json::from_slice(&bytes).unwrap_or_default();
    let loaded = LOADED.lock().unwrap();
    let Some((data, spec)) = loaded.as_ref() else { return 0 };
    let view = serde_json::to_vec(&sheetdash_core::query(data, spec, &filters)).unwrap_or_default().into_boxed_slice();
    let len = view.len() as u64;
    (Box::into_raw(view) as *mut u8 as u64) << 32 | len
}
