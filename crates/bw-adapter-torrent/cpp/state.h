// What the bridge's files share: the state behind the opaque pointers of
// bridge.h, and the conversions more than one file needs. Threads, as in
// src/ffi.rs: libtorrent's network thread runs every `DiskIo` method and
// every handler posted to it; `Session`'s methods run on the engine's
// threads and reach the network thread only through libtorrent's
// thread-safe handles; the disk worker's completions arrive on any thread
// through `DiskCore`.
#pragma once

#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <mutex>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <boost/asio/post.hpp>
#include <libtorrent/add_torrent_params.hpp>
#include <libtorrent/disk_buffer_holder.hpp>
#include <libtorrent/disk_interface.hpp>
#include <libtorrent/disk_observer.hpp>
#include <libtorrent/error_code.hpp>
#include <libtorrent/io_context.hpp>
#include <libtorrent/session.hpp>
#include <libtorrent/storage_defs.hpp>
#include <libtorrent/torrent_handle.hpp>

#include "bw-adapter-torrent/cpp/bridge.h"
#include "bw-adapter-torrent/src/ffi.rs.h"

namespace lt = libtorrent;

namespace bitwire {

rust::String text(std::string const& s) noexcept;

// Frees the buffers of completed reads.
lt::buffer_allocator_interface& heap_buffers() noexcept;

lt::storage_error storage_error(DiskErrorCode code, lt::operation_t op) noexcept;

// The disk interface of a session, forwarding every job to `host`.
std::unique_ptr<lt::disk_interface> disk_io(lt::io_context& io, lt::settings_interface const& settings,
                                            Host const& host);

lt::tcp::endpoint endpoint_of(Endpoint const& e);

// What the disk interface and the worker's completions share. `mutex`
// guards `aborted` and `io`, so nothing is posted once the interface has
// aborted; the handler tables are touched on the network thread only.
struct DiskState {
  std::mutex mutex;
  bool aborted = false;
  lt::io_context* io = nullptr;

  struct Read {
    // What libtorrent sends from the buffer, whatever its size: the read
    // must fill exactly this many bytes.
    int length;
    std::function<void(lt::disk_buffer_holder, lt::storage_error const&)> handler;
  };
  struct Write {
    int bytes;
    std::function<void(lt::storage_error const&)> handler;
  };
  struct Hash {
    lt::piece_index_t piece;
    // libtorrent's own buffer, of one hash per v2 block it asked for.
    lt::span<lt::sha256_hash> v2;
    bool is_v1;
    std::function<void(lt::piece_index_t, lt::sha1_hash const&, lt::storage_error const&)> handler;
  };
  struct BlockHash {
    lt::piece_index_t piece;
    std::function<void(lt::piece_index_t, lt::sha256_hash const&, lt::storage_error const&)> handler;
  };

  std::unordered_map<std::uint64_t, Read> reads;
  std::unordered_map<std::uint64_t, Write> writes;
  std::unordered_map<std::uint64_t, Hash> hashes;
  std::unordered_map<std::uint64_t, BlockHash> block_hashes;
  std::unordered_map<std::uint64_t, std::function<void()>> fences;

  // Back-pressure: bytes written but not yet done, against libtorrent's
  // `max_queued_disk_bytes`; peers wait on `observers` above it.
  int queued_bytes = 0;
  int max_queued_bytes = 1024 * 1024;
  bool is_over = false;
  std::vector<std::weak_ptr<lt::disk_observer>> observers;

  // Runs `f` on the network thread, unless the interface has aborted.
  template <typename F>
  void post(F&& f) noexcept {
    try {
      std::lock_guard<std::mutex> lock(mutex);
      if (aborted || io == nullptr) return;
      boost::asio::post(*io, std::forward<F>(f));
    } catch (...) {
      // Only allocation can fail here; the job then never completes, and
      // its torrent waits as it would on a stalled disk.
    }
  }

  // Network thread.
  void wrote(int bytes) noexcept {
    queued_bytes -= bytes;
    if (is_over && queued_bytes <= max_queued_bytes / 2) {
      is_over = false;
      auto waiting = std::move(observers);
      observers.clear();
      for (auto& weak : waiting) {
        if (auto o = weak.lock()) o->on_disk();
      }
    }
  }
};

// What a session owns. Members are destroyed in reverse order: the
// session (or its proxy, which waits for the network thread) before the
// host the network thread calls.
struct SessionState {
  rust::Box<Host> host;
  std::unique_ptr<lt::session> session;
  lt::session_proxy proxy;
  mutable std::mutex mutex;
  // Held from popping libtorrent's alerts until they are copied out: the
  // next pop frees them.
  mutable std::mutex alerts_mutex;
  // What calls on a torrent need, kept here so that none of them waits on
  // the network thread, as `torrent_handle::torrent_file` would.
  struct Torrent {
    lt::torrent_handle handle;
    // libtorrent's index of each file but padding, in order; empty while
    // the torrent has only its info hashes.
    std::vector<lt::file_index_t> files;
    int file_count = 0;
    bool is_private = false;
  };
  std::map<std::uint32_t, Torrent> torrents;
  int max_torrent_bytes = 0;
  int max_pieces = 0;
  int max_decode_depth = 0;
  int max_decode_tokens = 0;

  explicit SessionState(rust::Box<Host> h) : host(std::move(h)) {}

  lt::torrent_handle find(std::uint32_t id) const {
    std::lock_guard<std::mutex> lock(mutex);
    auto it = torrents.find(id);
    return it == torrents.end() ? lt::torrent_handle() : it->second.handle;
  }

  Torrent torrent(std::uint32_t id) const {
    std::lock_guard<std::mutex> lock(mutex);
    auto it = torrents.find(id);
    return it == torrents.end() ? Torrent{} : it->second;
  }
};

}  // namespace bitwire
