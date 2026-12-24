// The C++ side of the bridge (src/ffi.rs). No exception leaves a function
// declared here, and no libtorrent type appears in a signature.
#pragma once

#include "rust/cxx.h"

namespace bitwire {

// libtorrent's version string. Any thread; never blocks.
rust::String libtorrent_version() noexcept;

}  // namespace bitwire
