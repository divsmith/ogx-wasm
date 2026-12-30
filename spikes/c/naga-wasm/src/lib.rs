use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn naga_compile(input_ptr: *const u8, input_len: usize, stage: u32) -> i32 {
    let bytes = unsafe { std::slice::from_raw_parts(input_ptr, input_len) };
    let result = std::panic::catch_unwind(|| compile(bytes, stage));
    match result {
        Ok(Ok(wgsl)) => {
            RESULT.with(|r| *r.borrow_mut() = wgsl.into_bytes());
            0
        }
        Ok(Err(msg)) => {
            RESULT.with(|r| *r.borrow_mut() = msg.into_bytes());
            1
        }
        Err(_) => {
            RESULT.with(|r| *r.borrow_mut() = b"naga panicked".to_vec());
            2
        }
    }
}

fn compile(bytes: &[u8], _stage: u32) -> Result<String, String> {
    let options = naga::front::spv::Options::default();
    let module = naga::front::spv::parse_u8_slice(bytes, &options)
        .map_err(|e| format!("spv parse: {e}"))?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    let info = validator
        .validate(&module)
        .map_err(|e| format!("validate: {e:?}"))?;
    naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())
        .map_err(|e| format!("wgsl out: {e}"))
}

#[no_mangle]
pub extern "C" fn naga_result_ptr() -> *const u8 {
    RESULT.with(|r| r.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn naga_result_len() -> usize {
    RESULT.with(|r| r.borrow().len())
}

#[no_mangle]
pub extern "C" fn naga_alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

#[no_mangle]
pub extern "C" fn naga_free(ptr: *mut u8, len: usize) {
    unsafe {
        let _ = Vec::from_raw_parts(ptr, 0, len);
    }
}
