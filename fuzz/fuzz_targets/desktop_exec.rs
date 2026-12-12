#![no_main]

use libfuzzer_sys::fuzz_target;

// `parse_exec` lives in the unix drun implementation, and the fuzz crate is
// built on Linux only; a non-unix build has no parser to exercise and must not
// report a pass for running nothing.
#[cfg(not(unix))]
compile_error!(
    "the desktop_exec fuzz target requires a unix host: drun's Exec parser is unix-only"
);

#[cfg(unix)]
fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };

    // An unparsable `Exec=` is an expected answer; a panic is not.
    let _ = pikr::modes::drun::parse_exec(text);
});
