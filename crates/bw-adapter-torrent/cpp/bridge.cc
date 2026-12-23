#include "bw-adapter-torrent/cpp/bridge.h"

#include <libtorrent/version.hpp>

namespace bitwire {

rust::String libtorrent_version() noexcept {
  // ASCII by construction, so building the string cannot throw.
  return rust::String(libtorrent::version());
}

}  // namespace bitwire
