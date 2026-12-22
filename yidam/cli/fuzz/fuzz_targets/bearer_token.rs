#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| yidam::fuzz::bearer_token(data));
