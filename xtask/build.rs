fn main() {
    // The triple this task was built for, which `xtask fuzz` targets.
    let host = std::env::var("TARGET").expect("cargo sets TARGET for build scripts");
    println!("cargo::rustc-env=XTASK_HOST={host}");
}
