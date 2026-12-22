#![no_main]
libfuzzer_sys::fuzz_target!(|data: &[u8]| yidam::fuzz::front_matter(data));
