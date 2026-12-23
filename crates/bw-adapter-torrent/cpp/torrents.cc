// A session's torrents: adding and removing them, and what the engine
// changes or asks of each.

#include "bw-adapter-torrent/cpp/state.h"

#include <algorithm>
#include <exception>

#include <libtorrent/torrent_info.hpp>
#include <libtorrent/torrent_status.hpp>

namespace bitwire {

lt::tcp::endpoint endpoint_of(Endpoint const& e) {
  if (e.is_v4) {
    lt::address_v4::bytes_type b;
    std::copy(e.address.begin(), e.address.begin() + 4, b.begin());
    return lt::tcp::endpoint(lt::address_v4(b), e.port);
  }
  lt::address_v6::bytes_type b;
  std::copy(e.address.begin(), e.address.end(), b.begin());
  return lt::tcp::endpoint(lt::address_v6(b), e.port);
}

namespace {

// What a torrent uses to find peers beyond its trackers and the engine's.
constexpr auto kDiscovery =
    lt::torrent_flags::disable_dht | lt::torrent_flags::disable_lsd | lt::torrent_flags::disable_pex;

std::vector<std::uint8_t> bitfield_bytes(lt::typed_bitfield<lt::piece_index_t> const& have) {
  std::vector<std::uint8_t> out(static_cast<std::size_t>((have.size() + 7) / 8), 0);
  for (int i = 0; i < have.size(); ++i) {
    if (have.get_bit(lt::piece_index_t(i))) out[static_cast<std::size_t>(i / 8)] |= std::uint8_t(0x80u >> (i % 8));
  }
  return out;
}

rust::Vec<std::uint8_t> to_vec(char const* data, std::size_t len) {
  rust::Vec<std::uint8_t> out;
  out.reserve(len);
  for (std::size_t i = 0; i < len; ++i) out.push_back(static_cast<std::uint8_t>(data[i]));
  return out;
}

std::vector<lt::file_index_t> real_files(lt::file_storage const& files) {
  std::vector<lt::file_index_t> out;
  for (auto const f : files.file_range()) {
    if (!files.pad_file_at(f)) out.push_back(f);
  }
  return out;
}

// libtorrent's priority of each of its files: `priorities` gives the real
// ones, in order, and padding is never fetched.
std::vector<lt::download_priority_t> file_priorities(SessionState::Torrent const& t,
                                                     rust::Slice<std::uint8_t const> priorities) {
  std::vector<lt::download_priority_t> out(static_cast<std::size_t>(t.file_count), lt::dont_download);
  auto const count = std::min(t.files.size(), priorities.size());
  for (std::size_t i = 0; i < count; ++i) {
    out[static_cast<std::size_t>(static_cast<int>(t.files[i]))] = lt::download_priority_t(priorities[i]);
  }
  return out;
}

// Whether libtorrent reads the torrent as the core did: the same pieces,
// and every file but padding of the same size at the same place. Priorities
// and the disk's layout are the core's, so any difference would put bytes
// in the wrong files.
bool is_same_shape(lt::torrent_info const& ti, TorrentShape const& shape) {
  bool const is_same_pieces = static_cast<std::uint64_t>(ti.piece_length()) == shape.piece_length &&
                              static_cast<std::uint64_t>(ti.num_pieces()) == shape.piece_count;
  if (!is_same_pieces) return false;
  auto const& files = ti.files();
  std::size_t next = 0;
  for (auto const f : files.file_range()) {
    if (files.pad_file_at(f)) continue;
    if (next == shape.files.size()) return false;
    auto const& file = shape.files[next++];
    auto const size = static_cast<std::uint64_t>(files.file_size(f));
    auto const offset = static_cast<std::uint64_t>(files.file_offset(f));
    if (size != file.size || offset != file.offset) return false;
  }
  return next == shape.files.size();
}

}  // namespace

AddResult Session::add_torrent(AddTorrent const& t) const noexcept {
  try {
    lt::add_torrent_params p;
    SessionState::Torrent torrent;
    if (!t.torrent.empty()) {
      lt::load_torrent_limits limits;
      // The core's bounds, which it checked already.
      limits.max_buffer_size = state->max_torrent_bytes;
      limits.max_pieces = state->max_pieces;
      limits.max_decode_depth = state->max_decode_depth;
      limits.max_decode_tokens = state->max_decode_tokens;
      auto ti = std::make_shared<lt::torrent_info>(
          lt::span<char const>(reinterpret_cast<char const*>(t.torrent.data()),
                               static_cast<std::ptrdiff_t>(t.torrent.size())),
          limits, lt::from_span);
      if (!is_same_shape(*ti, t.shape)) {
        return AddResult{0, rust::String("libtorrent reads the torrent otherwise than the core")};
      }
      ti->clear_trackers();
      ti->set_web_seeds({});
      torrent.files = real_files(ti->files());
      torrent.file_count = ti->files().num_files();
      p.file_priorities = file_priorities(torrent, rust::Slice<std::uint8_t const>(t.priorities.data(), t.priorities.size()));
      int const pieces = ti->num_pieces();
      p.have_pieces.resize(pieces, false);
      for (int i = 0; i < pieces; ++i) {
        auto const byte = static_cast<std::size_t>(i / 8);
        if (byte < t.have.size() && (t.have[byte] & (0x80u >> (i % 8)))) p.have_pieces.set_bit(lt::piece_index_t(i));
      }
      p.ti = std::move(ti);
    } else {
      if (t.v1.size() == lt::sha1_hash::size()) {
        p.info_hashes.v1 = lt::sha1_hash(reinterpret_cast<char const*>(t.v1.data()));
      }
      if (t.v2.size() == lt::sha256_hash::size()) {
        p.info_hashes.v2 = lt::sha256_hash(reinterpret_cast<char const*>(t.v2.data()));
      }
      // Only the metadata is wanted: no piece is requested, and the torrent
      // pauses once it has it (`Session::alerts` in Rust). Not
      // `stop_when_ready`, which pauses it as soon as it starts fetching
      // the metadata.
      p.flags |= lt::torrent_flags::upload_mode;
    }
    p.save_path = ".";
    p.trackers.clear();
    p.url_seeds.clear();
    p.flags |= lt::torrent_flags::override_trackers | lt::torrent_flags::override_web_seeds;
    p.flags &= ~(lt::torrent_flags::auto_managed | lt::torrent_flags::paused);
    // A second add of one torrent is refused, never merged into the first.
    p.flags |= lt::torrent_flags::duplicate_is_error;
    torrent.is_private = t.is_private;
    if (t.is_private || !t.is_discovery_allowed) p.flags |= kDiscovery;
    for (auto const& e : t.peers) p.peers.push_back(endpoint_of(e));
    lt::error_code ec;
    auto handle = state->session->add_torrent(std::move(p), ec);
    if (ec) return AddResult{0, text(ec.message())};
    auto const id = handle.id();
    torrent.handle = handle;
    {
      std::lock_guard<std::mutex> lock(state->mutex);
      state->torrents[id] = std::move(torrent);
    }
    return AddResult{id, rust::String()};
  } catch (std::exception const& e) {
    return AddResult{0, text(e.what())};
  } catch (...) {
    return AddResult{0, rust::String("the torrent could not be added")};
  }
}

void Session::remove_torrent(std::uint32_t id) const noexcept {
  try {
    lt::torrent_handle handle;
    {
      std::lock_guard<std::mutex> lock(state->mutex);
      auto it = state->torrents.find(id);
      if (it == state->torrents.end()) return;
      handle = it->second.handle;
      state->torrents.erase(it);
    }
    state->session->remove_torrent(handle);
  } catch (...) {
  }
}

void Session::set_limits(std::uint32_t id, Limits const& limits) const noexcept {
  try {
    auto const torrent = state->torrent(id);
    auto const& handle = torrent.handle;
    if (!handle.is_valid()) return;
    handle.set_download_limit(limits.download);
    handle.set_upload_limit(limits.upload);
    // A torrent of info hashes only stays in upload mode: it fetches its
    // metadata and nothing else.
    if (limits.is_download_off) {
      handle.set_flags(lt::torrent_flags::upload_mode);
    } else if (torrent.file_count > 0) {
      handle.unset_flags(lt::torrent_flags::upload_mode);
    }
  } catch (...) {
  }
}

void Session::set_priorities(std::uint32_t id, rust::Slice<std::uint8_t const> priorities) const noexcept {
  try {
    auto const torrent = state->torrent(id);
    if (!torrent.handle.is_valid() || torrent.file_count == 0) return;
    torrent.handle.prioritize_files(file_priorities(torrent, priorities));
  } catch (...) {
  }
}

void Session::set_local_peers(std::uint32_t id, bool is_allowed) const noexcept {
  try {
    auto handle = state->find(id);
    if (!handle.is_valid()) return;
    if (is_allowed) {
      handle.unset_flags(lt::torrent_flags::apply_ip_filter);
    } else {
      handle.set_flags(lt::torrent_flags::apply_ip_filter);
    }
  } catch (...) {
  }
}

bool Session::allow_discovery(std::uint32_t id) const noexcept {
  try {
    auto const torrent = state->torrent(id);
    if (torrent.handle.is_valid() && !torrent.is_private) torrent.handle.unset_flags(kDiscovery);
    return true;
  } catch (...) {
    // `unset_flags` only posts, so only allocation fails.
    return false;
  }
}

bool Session::pause_torrent(std::uint32_t id) const noexcept {
  try {
    auto handle = state->find(id);
    if (handle.is_valid()) handle.pause();
    return true;
  } catch (...) {
    // `pause` only posts to the network thread, so only allocation fails;
    // the caller asks again.
    return false;
  }
}

void Session::connect_peers(std::uint32_t id, rust::Slice<Endpoint const> peers) const noexcept {
  try {
    auto handle = state->find(id);
    if (!handle.is_valid()) return;
    for (auto const& e : peers) handle.connect_peer(endpoint_of(e));
  } catch (...) {
  }
}

rust::Vec<std::uint8_t> Session::have_pieces(std::uint32_t id) const noexcept {
  try {
    auto handle = state->find(id);
    if (!handle.is_valid()) return {};
    auto const st = handle.status(lt::torrent_handle::query_pieces);
    auto const bytes = bitfield_bytes(st.pieces);
    rust::Vec<std::uint8_t> out;
    out.reserve(bytes.size());
    for (auto b : bytes) out.push_back(b);
    return out;
  } catch (...) {
    return {};
  }
}

rust::Vec<std::uint8_t> Session::metadata(std::uint32_t id) const noexcept {
  try {
    auto handle = state->find(id);
    auto ti = handle.is_valid() ? handle.torrent_file() : nullptr;
    if (!ti) return {};
    auto const info = ti->info_section();
    return to_vec(info.data(), static_cast<std::size_t>(info.size()));
  } catch (...) {
    return {};
  }
}

}  // namespace bitwire
