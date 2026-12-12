#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    // Any text is a valid ssh config to walk; a panic is not.
    let _ = pikr::modes::ssh::parse_text(text);
});
