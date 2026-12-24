//! The C++ build: libtorrent from the folders its CMake build compiles,
//! with the definitions below, and the bridge with the same public ones.
//! The flags set here do not follow the profile, so a debug and a release
//! build compile the same objects and sccache serves both. The `cc` crate
//! still adds the compiler and flags the environment names (`CXX`,
//! `CXXFLAGS`, `CPPFLAGS`, and their per-target forms).

use std::fs;
use std::path::{Path, PathBuf};

use crate::pins;

/// The folders whose every `.cpp` file is libtorrent: its sources, the DHT,
/// and the DHT's ed25519 signatures.
const FOLDERS: &[&str] = &["src", "src/kademlia", "src/ed25519"];
/// The signal-to-error shim libtorrent's file reads use.
const EXTRA: &[&str] = &[
    "deps/try_signal/try_signal.cpp",
    "deps/try_signal/signal_error_code.cpp",
];

type Define = (&'static str, Option<&'static str>);

/// For libtorrent and every file that includes its headers: CMake's public
/// definitions, without the parts Bitwire leaves out (deprecated calls,
/// I2P, logging alerts, torrents that share files with other torrents,
/// piece deadlines, and libtorrent's memory-mapped storage, which the
/// adapter's own storage replaces), with libtorrent's asserts off.
const PUBLIC: &[Define] = &[
    ("BOOST_ASIO_ENABLE_CANCELIO", None),
    ("BOOST_ASIO_NO_DEPRECATED", None),
    ("TORRENT_NO_DEPRECATE", None),
    ("TORRENT_USE_I2P", Some("0")),
    ("TORRENT_DISABLE_LOGGING", None),
    ("TORRENT_DISABLE_MUTABLE_TORRENTS", None),
    ("TORRENT_DISABLE_STREAMING", None),
    ("TORRENT_HAVE_MMAP", Some("0")),
    ("NDEBUG", None),
];
/// The standard library's cheap bounds checks: libc++'s fast hardening
/// mode and libstdc++'s assertions; each library ignores the other's.
const STANDARD_LIBRARY_CHECKS: &[Define] = &[
    ("_LIBCPP_HARDENING_MODE", Some("_LIBCPP_HARDENING_MODE_FAST")),
    ("_GLIBCXX_ASSERTIONS", None),
];
/// Stack canaries, and checked string and memory calls; the platform's own
/// `_FORTIFY_SOURCE`, if it sets one, is replaced, so the level is the same
/// everywhere.
const GCC_HARDENING: &[&str] = &[
    "-fstack-protector-strong",
    "-U_FORTIFY_SOURCE",
    "-D_FORTIFY_SOURCE=2",
];
/// Control-flow protection, by target architecture, where the compiler
/// takes it: Intel CET and Arm BTI with return-address signing. Not on
/// Apple targets, whose arm64 ABI has neither.
const CONTROL_FLOW: &[(&str, &str)] = &[
    ("x86_64", "-fcf-protection=full"),
    ("aarch64", "-mbranch-protection=standard"),
];
/// CMake's definitions for Windows, Windows 10 and later, and libtorrent's
/// memory-mapped storage (`MapViewOfFile`) left out, as `TORRENT_HAVE_MMAP`
/// is above.
const WINDOWS: &[Define] = &[
    ("_WIN32_WINNT", Some("0x0A00")),
    ("WIN32_LEAN_AND_MEAN", None),
    ("BOOST_ALL_NO_LIB", None),
    ("_SCL_SECURE_NO_DEPRECATE", None),
    ("_CRT_SECURE_NO_DEPRECATE", None),
    ("TORRENT_HAVE_MAP_VIEW_OF_FILE", Some("0")),
];
/// CMake's private definitions, for libtorrent's own files only.
const LIBRARY: &[Define] = &[
    ("TORRENT_BUILDING_LIBRARY", None),
    ("BOOST_EXCEPTION_DISABLE", None),
    ("BOOST_ASIO_HAS_STD_CHRONO", None),
];
/// CMake's MSVC flags, then control-flow guard and the SDL checks.
const MSVC_FLAGS: &[&str] = &[
    "/bigobj",
    "/permissive-",
    "/utf-8",
    "/Zc:__cplusplus",
    "/EHsc",
    "/guard:cf",
    "/sdl",
];
/// What libtorrent links against, by target OS, as its CMake build does.
const SYSTEM_LIBRARIES: &[(&str, &[&str])] = &[
    (
        "macos",
        &["framework=CoreFoundation", "framework=SystemConfiguration"],
    ),
    ("windows", &["bcrypt", "mswsock", "ws2_32", "iphlpapi", "crypt32"]),
];

struct Target {
    os: String,
    arch: String,
    is_msvc: bool,
}

pub fn run() {
    let manifest =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets the manifest folder"));
    let vendor = pins::vendor_folder(&manifest);
    pins::check(&pins::load(&manifest), &vendor);
    let target = Target {
        os: std::env::var("CARGO_CFG_TARGET_OS").expect("cargo sets the target OS"),
        arch: std::env::var("CARGO_CFG_TARGET_ARCH").expect("cargo sets the target architecture"),
        is_msvc: std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc"),
    };
    compile_bridge(&manifest, &target, &vendor);
    compile_libtorrent(&target, &vendor);
    let libraries = SYSTEM_LIBRARIES.iter().filter(|(os, _)| *os == target.os);
    for library in libraries.flat_map(|(_, libraries)| libraries.iter()) {
        println!("cargo::rustc-link-lib={library}");
    }
}

/// The bridge, warnings as errors: it is Bitwire's own code.
fn compile_bridge(manifest: &Path, target: &Target, vendor: &Path) {
    // Relative to the manifest, which is the build script's folder, so the
    // generated header is `bw-adapter-torrent/src/ffi.rs.h`.
    let mut build = cxx_build::bridge("src/ffi.rs");
    configure(&mut build, target, vendor);
    build
        .include(manifest.join("cpp"))
        .warnings(true)
        .warnings_into_errors(true);
    // The test-only accessors (A-79), on the C++ side of the bridge as cxx
    // keeps them on its own.
    if std::env::var_os("CARGO_FEATURE_TEST_SUPPORT").is_some() {
        build.define("BITWIRE_TEST_SUPPORT", None);
    }
    // The folder, so that a change to a header or a new file rebuilds too.
    println!("cargo::rerun-if-changed={}", manifest.join("cpp").display());
    build.files(cpp_files(&manifest.join("cpp")));
    println!(
        "cargo::rerun-if-changed={}",
        manifest.join("src/ffi.rs").display()
    );
    build.compile("bw_torrent_bridge");
}

/// libtorrent itself, with its own warnings silenced: they are upstream's.
fn compile_libtorrent(target: &Target, vendor: &Path) {
    let root = vendor.join("libtorrent");
    let mut build = cc::Build::new();
    configure(&mut build, target, vendor);
    build.include(root.join("deps/try_signal")).warnings(false);
    for (name, value) in LIBRARY {
        build.define(name, *value);
    }
    let folders = FOLDERS.iter().flat_map(|folder| cpp_files(&root.join(folder)));
    build
        .files(folders)
        .files(EXTRA.iter().map(|file| root.join(file)));
    build.compile("torrent_rasterbar");
}

fn configure(build: &mut cc::Build, target: &Target, vendor: &Path) {
    build
        .cpp(true)
        .std("c++17")
        .opt_level(2)
        .debug(false)
        .include(vendor.join("libtorrent/include"))
        .include(vendor.join("boost"));
    for (name, value) in PUBLIC {
        build.define(name, *value);
    }
    if target.os == "windows" {
        for (name, value) in WINDOWS {
            build.define(name, *value);
        }
    } else {
        build.define("_FILE_OFFSET_BITS", Some("64"));
    }
    if target.is_msvc {
        MSVC_FLAGS.iter().for_each(|flag| {
            build.flag(flag);
        });
        return;
    }
    build
        .flag("-fvisibility=hidden")
        .flag("-fvisibility-inlines-hidden");
    build.flag_if_supported(format!("-ffile-prefix-map={}=/vendor", vendor.display()));
    harden(build, target);
}

/// The hardening a GCC or Clang build gets (ADR-0007 addendum, "Hardened").
fn harden(build: &mut cc::Build, target: &Target) {
    for flag in GCC_HARDENING {
        build.flag(flag);
    }
    for (name, value) in STANDARD_LIBRARY_CHECKS {
        build.define(name, *value);
    }
    let is_apple = matches!(target.os.as_str(), "macos" | "ios");
    let control_flow = CONTROL_FLOW.iter().find(|(arch, _)| *arch == target.arch);
    if let Some((_, flag)) = control_flow.filter(|_| !is_apple) {
        build.flag_if_supported(flag);
    }
}

/// The `.cpp` and `.cc` files of `folder`, sorted, so every build lists
/// them in one order.
fn cpp_files(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap_or_else(|error| panic!("list {}: {error}", folder.display()));
    let mut files: Vec<PathBuf> = entries
        .map(|entry| {
            entry
                .unwrap_or_else(|error| panic!("list {}: {error}", folder.display()))
                .path()
        })
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "cpp" || extension == "cc")
        })
        .collect();
    files.sort();
    files
}
