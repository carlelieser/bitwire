// Test-only reads of libtorrent's own state (A-79): what libtorrent will
// do, not the adapter's copy of it. Compiled only with the adapter's
// `test-support` feature, so no release build holds them.

#ifdef BITWIRE_TEST_SUPPORT

#include "bw-adapter-torrent/cpp/state.h"

#include <libtorrent/ip_filter.hpp>

namespace bitwire {

DiscoveryFlags Session::test_discovery(std::uint32_t id) const noexcept {
  try {
    auto handle = state->find(id);
    if (!handle.is_valid()) return DiscoveryFlags{false, false, false, false};
    auto const flags = handle.flags();
    return DiscoveryFlags{true, !(flags & lt::torrent_flags::disable_dht), !(flags & lt::torrent_flags::disable_pex),
                          !(flags & lt::torrent_flags::disable_lsd)};
  } catch (...) {
    return DiscoveryFlags{false, false, false, false};
  }
}

rust::Vec<bool> Session::test_refused(rust::Slice<Endpoint const> addresses) const noexcept {
  rust::Vec<bool> out;
  try {
    auto const filter = state->session->get_ip_filter();
    for (auto const& e : addresses) {
      auto const access = filter.access(endpoint_of(e).address());
      out.push_back((access & lt::ip_filter::blocked) != 0);
    }
  } catch (...) {
    // A short answer, which the caller reports.
  }
  return out;
}

}  // namespace bitwire

#endif
