#![no_main]

use libfuzzer_sys::fuzz_target;
use pikr::config::Config;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    // Invalid TOML is an expected answer; a panic is not.
    let _ = Config::from_toml(text);
});
