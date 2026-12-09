# txt-rs

## Quick start

| 想做什么 | 命令 |
|---|---|
| txt-gpui | `cargo run -p txt-gpui` |
| txt-demos | `cargo run -p txt-demos --example hello` |
| 测试 | `cargo test -p txt-gpui` |
| 全量检查 | `cargo check --workspace --all-targets` |
| wasm 检查 | `cargo web-check -p txt-gpui -p txt-demos` |
| 格式化 | `cargo fmt --all` |

```shell
cd crates/txt-gpui; trunk serve                     # http://127.0.0.1:8081
cd crates/txt-demos; trunk serve --example hello   # http://127.0.0.1:8082
```
