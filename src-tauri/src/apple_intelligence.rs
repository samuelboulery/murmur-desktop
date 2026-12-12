use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int};

// Define the response structure from Swift
#[repr(C)]
pub struct AppleLLMResponse {
    pub response: *mut c_char,
    pub success: c_int,
    pub error_message: *mut c_char,
}

// Link to the Swift functions
extern "C" {
    pub fn is_apple_intelligence_available() -> c_int;
    pub fn free_apple_llm_response(response: *mut AppleLLMResponse);
}

// Safe wrapper functions
pub fn check_apple_intelligence_availability() -> bool {
    unsafe { is_apple_intelligence_available() == 1 }
}

// Link to the Swift function for system prompt support
extern "C" {
    pub fn process_text_with_system_prompt_apple(
        system_prompt: *const c_char,
        user_content: *const c_char,
        max_tokens: i32,
    ) -> *mut AppleLLMResponse;
}

/// Process text with Apple Intelligence using separate system prompt and user content
pub fn process_text_with_system_prompt(
    system_prompt: &str,
    user_content: &str,
    max_tokens: i32,
) -> Result<String, String> {
    let system_cstr = CString::new(system_prompt).map_err(|e| e.to_string())?;
    let user_cstr = CString::new(user_content).map_err(|e| e.to_string())?;

    let response_ptr = unsafe {
        process_text_with_system_prompt_apple(system_cstr.as_ptr(), user_cstr.as_ptr(), max_tokens)
    };

    if response_ptr.is_null() {
        return Err("Null response from Apple LLM".to_string());
    }

    let response = unsafe { &*response_ptr };

    let result = if response.success == 1 {
        if response.response.is_null() {
            Ok(String::new())
        } else {
            let c_str = unsafe { CStr::from_ptr(response.response) };
            let rust_str = c_str.to_string_lossy().into_owned();
            Ok(rust_str)
        }
    } else {
        let error_c_str = if !response.error_message.is_null() {
            unsafe { CStr::from_ptr(response.error_message) }
        } else {
            c"Unknown error"
        };
        let error_msg = error_c_str.to_string_lossy().into_owned();
        Err(error_msg)
    };

    // Clean up the response
    unsafe { free_apple_llm_response(response_ptr) };

    result
}

// klythi: the native models of macOS (`native_models` is their face to the
// rest of the app).
extern "C" {
    fn apple_intelligence_status() -> c_int;
    fn apple_text_respond(
        instructions: *const c_char,
        text: *const c_char,
    ) -> *mut AppleLLMResponse;
    fn apple_speech_engine() -> c_int;
    fn apple_speech_request_authorization() -> c_int;
    fn apple_speech_transcribe(
        samples: *const f32,
        count: isize,
        language: *const c_char,
    ) -> *mut AppleLLMResponse;
}

/// Reads and frees an answer of the bridge.
fn take_response(response_ptr: *mut AppleLLMResponse) -> Result<String, String> {
    if response_ptr.is_null() {
        return Err("Null response from the Swift bridge".to_string());
    }
    // SAFETY: the bridge hands over a pointer it allocated and initialized,
    // read here once, then given back to `free_apple_llm_response`, which
    // frees it and its strings; nothing reads it afterwards.
    let response = unsafe { &*response_ptr };
    let read = |text: *mut c_char| {
        if text.is_null() {
            String::new()
        } else {
            // SAFETY: a non-null string of the bridge is a NUL-terminated
            // copy made by `strdup`, alive until the free below.
            unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned()
        }
    };
    let result = if response.success == 1 {
        Ok(read(response.response))
    } else {
        let message = read(response.error_message);
        Err(if message.is_empty() {
            "Unknown error".to_string()
        } else {
            message
        })
    };
    // SAFETY: see above; the pointer is not used after this call.
    unsafe { free_apple_llm_response(response_ptr) };
    result
}

/// `apple_intelligence_status` of the bridge: 0 available, 1 macOS older
/// than 26, 2 Mac not eligible, 3 turned off, 4 model not ready, 5 other.
pub fn text_status() -> i32 {
    // SAFETY: takes nothing, returns a plain integer.
    unsafe { apple_intelligence_status() }
}

/// One answer of Apple Intelligence; blocks until it comes.
pub fn text_respond(instructions: &str, text: &str) -> Result<String, String> {
    let instructions = CString::new(instructions).map_err(|e| e.to_string())?;
    let text = CString::new(text).map_err(|e| e.to_string())?;
    // SAFETY: both strings are NUL-terminated and outlive the call, which
    // copies them before returning.
    take_response(unsafe { apple_text_respond(instructions.as_ptr(), text.as_ptr()) })
}

/// `apple_speech_engine` of the bridge: 2 SpeechAnalyzer, 1 SFSpeechRecognizer
/// on the device, 0 none.
pub fn speech_engine() -> i32 {
    // SAFETY: takes nothing, returns a plain integer.
    unsafe { apple_speech_engine() }
}

/// Asks for the speech recognition permission if it was never asked; blocks
/// until answered. 0 not asked, 1 denied, 2 restricted, 3 granted.
pub fn request_speech_authorization() -> i32 {
    // SAFETY: takes nothing, returns a plain integer; the bridge waits for
    // the answer on its own.
    unsafe { apple_speech_request_authorization() }
}

/// Transcribes 16 kHz mono samples on the device; blocks until done.
pub fn speech_transcribe(samples: &[f32], language: &str) -> Result<String, String> {
    let language = CString::new(language).map_err(|e| e.to_string())?;
    // SAFETY: `samples` is valid for `samples.len()` floats and `language` is
    // NUL-terminated; both outlive the call, which copies them.
    take_response(unsafe {
        apple_speech_transcribe(samples.as_ptr(), samples.len() as isize, language.as_ptr())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_availability() {
        let available = check_apple_intelligence_availability();
        println!("Apple Intelligence available: {}", available);
    }
}
