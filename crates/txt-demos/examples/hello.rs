//! `cargo run -p txt-demos --example hello`
#![cfg_attr(target_family = "wasm", no_main)]

use txt_demos::demos::hello::Hello;

txt_demos::demo_entry!("hello", Hello);
