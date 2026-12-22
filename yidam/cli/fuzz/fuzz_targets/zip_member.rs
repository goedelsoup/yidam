#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| yidam::fuzz::zip_member(data));
