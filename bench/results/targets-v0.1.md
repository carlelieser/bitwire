# NFR-C1 target stand-ins for v0.1

Recorded by `cargo xtask targets`. Each row is one A-145 stand-in
check attempted on the recording host; the cross-lint rows cover
the remaining NFR-C1 targets.

| Stand-in | Target | What ran | Result |
| -------- | ------ | -------- | ------ |
| macOS arm64 | aarch64-apple-darwin | cargo check --locked --all-targets (native) | fail: cargo check --all-targets exited with exit status: 101 |
| macOS x64 | x86_64-apple-darwin | arch -x86_64 /usr/bin/true (Rosetta x86_64 execution) | not run: /usr/libexec/oah/lib/libRosettaRuntime.dylib is missing |
| Linux arm64 | aarch64-unknown-linux-gnu | qemu-system-aarch64 presence (Linux arm64 guest) | pass |
| cross-lint | x86_64-unknown-linux-gnu | cargo clippy --locked --target x86_64-unknown-linux-gnu --all-targets -- -D warnings | fail: cargo clippy --locked --target x86_64-unknown-linux-gnu --all-targets -- -D warnings exited with exit status: 101 |
| cross-lint | aarch64-unknown-linux-gnu | cargo clippy --locked --target aarch64-unknown-linux-gnu --all-targets -- -D warnings | fail: cargo clippy --locked --target aarch64-unknown-linux-gnu --all-targets -- -D warnings exited with exit status: 101 |
| cross-lint | x86_64-pc-windows-msvc | cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings | fail: cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings exited with exit status: 101 |
| cross-lint | aarch64-pc-windows-msvc | cargo clippy --locked --target aarch64-pc-windows-msvc --all-targets -- -D warnings | fail: cargo clippy --locked --target aarch64-pc-windows-msvc --all-targets -- -D warnings exited with exit status: 101 |
