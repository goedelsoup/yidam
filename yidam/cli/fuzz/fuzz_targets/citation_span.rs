#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| yidam::fuzz::citation_span(data));
