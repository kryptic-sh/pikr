#![no_main]

use libfuzzer_sys::fuzz_target;
use pikr::modes::calc::{
    Rates,
    Separators,
    eval,
};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    // A parse failure is an expected answer; a panic is not.
    let _ = eval(text, Separators::default(), &Rates::default());
});
