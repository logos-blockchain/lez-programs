//! The C ABI: every function here takes or returns raw C strings.
#![expect(
    unsafe_code,
    reason = "the C ABI boundary: exported symbols and raw C strings"
)]

use std::{
    ffi::{c_char, CStr, CString},
    panic::{catch_unwind, AssertUnwindSafe},
};

use serde::{de::DeserializeOwned, Serialize};

use crate::api::{
    self, CreateCurrentTickAccountPlanRequest, CreatePriceAccountsPlanRequest,
    FeedAddressesRequest, FeedStateRequest, OracleResult, ProgramIdRequest,
    PublishPricePlanRequest, RecordTickPlanRequest, UpdateCurrentTickPlanRequest,
};

#[derive(Serialize)]
struct Envelope {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl Envelope {
    fn success(value: serde_json::Value) -> Self {
        Self {
            ok: true,
            value: Some(value),
            error: None,
        }
    }

    fn failure(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            value: None,
            error: Some(error.into()),
        }
    }
}

/// # Safety
/// `request` must be null or point to a live NUL-terminated byte string for
/// the duration of this call.
unsafe fn call<T: DeserializeOwned>(
    request: *const c_char,
    operation: fn(T) -> OracleResult,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Forwarded from the exported C function's caller contract.
        let request = unsafe { request_text(request) }?;
        let request =
            serde_json::from_str::<T>(&request).map_err(|_| String::from("bad_request"))?;
        operation(request).map_err(|error| error.to_string())
    }));

    let envelope = match result {
        Ok(Ok(value)) => Envelope::success(value),
        Ok(Err(error)) => Envelope::failure(error),
        Err(_) => Envelope::failure("backend_error"),
    };
    encode_envelope(&envelope)
}

/// # Safety
/// `request` must be null or point to a live NUL-terminated byte string for
/// the duration of this call.
unsafe fn request_text(request: *const c_char) -> Result<String, String> {
    if request.is_null() {
        return Err(String::from("bad_request"));
    }
    // SAFETY: The caller passes a live NUL-terminated UTF-8 buffer for this call.
    let request = unsafe { CStr::from_ptr(request) };
    request
        .to_str()
        .map(String::from)
        .map_err(|_| String::from("bad_request"))
}

fn encode_envelope(envelope: &Envelope) -> *mut c_char {
    let json = serde_json::to_string(envelope)
        .unwrap_or_else(|_| String::from(r#"{"ok":false,"error":"backend_error"}"#));
    match CString::new(json) {
        Ok(value) => value.into_raw(),
        Err(_) => CString::new(r#"{"ok":false,"error":"backend_error"}"#)
            .map_or(std::ptr::null_mut(), CString::into_raw),
    }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_program_id(request_json: *const c_char) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe { call::<ProgramIdRequest>(request_json, api::program_id) }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_feed_addresses(request_json: *const c_char) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe { call::<FeedAddressesRequest>(request_json, api::feed_addresses) }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_feed_state(request_json: *const c_char) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe { call::<FeedStateRequest>(request_json, api::feed_state) }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_create_current_tick_account_plan(
    request_json: *const c_char,
) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe {
        call::<CreateCurrentTickAccountPlanRequest>(
            request_json,
            api::create_current_tick_account_plan,
        )
    }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_create_price_accounts_plan(
    request_json: *const c_char,
) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe { call::<CreatePriceAccountsPlanRequest>(request_json, api::create_price_accounts_plan) }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_update_current_tick_plan(
    request_json: *const c_char,
) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe { call::<UpdateCurrentTickPlanRequest>(request_json, api::update_current_tick_plan) }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_record_tick_plan(request_json: *const c_char) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe { call::<RecordTickPlanRequest>(request_json, api::record_tick_plan) }
}

#[unsafe(no_mangle)]
/// # Safety
/// `request_json` must be null or point to a live NUL-terminated byte string.
pub unsafe extern "C" fn oracle_publish_price_plan(request_json: *const c_char) -> *mut c_char {
    // SAFETY: Forwarded from this function's caller contract.
    unsafe { call::<PublishPricePlanRequest>(request_json, api::publish_price_plan) }
}

/// Releases a string returned by a `oracle_*` operation.
///
/// # Safety
/// `value` must be null or a pointer returned by this library that has not been freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oracle_free(value: *mut c_char) {
    if value.is_null() {
        return;
    }
    // SAFETY: The caller contract requires a pointer produced by CString::into_raw above.
    drop(unsafe { CString::from_raw(value) });
}

#[cfg(test)]
mod tests {
    use std::ffi::CString;

    use super::*;

    /// # Safety
    /// `response` must be a live pointer returned by a `oracle_*` operation.
    unsafe fn assert_failure_response(response: *mut c_char, expected: &str) {
        assert!(!response.is_null());
        // SAFETY: Forwarded from this helper's caller contract.
        let text = unsafe { CStr::from_ptr(response) };
        let text = match text.to_str() {
            Ok(value) => value,
            Err(error) => panic!("{error}"),
        };
        let value: serde_json::Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(error) => panic!("{error}"),
        };
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"], expected);
        // SAFETY: response came from this library and has not been freed.
        unsafe { oracle_free(response) };
    }

    #[test]
    fn malformed_json_uses_boundary_failure_envelope() {
        let request = match CString::new("{") {
            Ok(value) => value,
            Err(error) => panic!("{error}"),
        };
        // SAFETY: request is a live NUL-terminated CString for this call.
        let response = unsafe { oracle_program_id(request.as_ptr()) };
        // SAFETY: response was returned by oracle_program_id and remains live.
        unsafe { assert_failure_response(response, "bad_request") };
    }

    #[test]
    fn null_request_uses_boundary_failure_envelope() {
        // SAFETY: null is explicitly accepted and mapped to bad_request.
        let response = unsafe { oracle_program_id(std::ptr::null()) };
        // SAFETY: response was returned by oracle_program_id and remains live.
        unsafe { assert_failure_response(response, "bad_request") };
    }

    #[test]
    fn null_free_is_safe() {
        // SAFETY: null is explicitly allowed by the function contract.
        unsafe { oracle_free(std::ptr::null_mut()) };
    }
}
