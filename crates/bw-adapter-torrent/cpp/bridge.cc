// The session and disk interface behind src/ffi.rs. Threads, as there:
// libtorrent's network thread runs every `DiskIo` method and every handler
// posted to it; `Session`'s methods run on the engine's threads and reach
// the network thread only through libtorrent's thread-safe handles; the
// disk worker's completions arrive on any thread through `DiskCore`.

#include "bw-adapter-torrent/cpp/bridge.h"

#include <algorithm>
#include <cstring>
#include <exception>
#include <functional>
#include <map>
#include <mutex>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <boost/asio/post.hpp>
#include <libtorrent/add_torrent_params.hpp>
#include <libtorrent/alert_types.hpp>
#include <libtorrent/disk_buffer_holder.hpp>
#include <libtorrent/disk_interface.hpp>
#include <libtorrent/disk_observer.hpp>
#include <libtorrent/error_code.hpp>
#include <libtorrent/io_context.hpp>
#include <libtorrent/session.hpp>
#include <libtorrent/session_params.hpp>
#include <libtorrent/settings_pack.hpp>
#include <libtorrent/storage_defs.hpp>
#include <libtorrent/torrent_handle.hpp>
#include <libtorrent/torrent_info.hpp>
#include <libtorrent/torrent_status.hpp>
#include <libtorrent/version.hpp>

#include "bw-adapter-torrent/src/ffi.rs.h"

namespace lt = libtorrent;

namespace bitwire {

namespace {

rust::String text(std::string const& s) noexcept {
  try {
    return rust::String::lossy(s);
  } catch (...) {
    return rust::String();
  }
}

// Frees the buffers of completed reads. It holds nothing, so a buffer may
// outlive the disk interface that filled it.
struct HeapBuffers final : lt::buffer_allocator_interface {
  void free_disk_buffer(char* b) override { delete[] b; }
};

HeapBuffers& heap_buffers() noexcept {
  static HeapBuffers buffers;
  return buffers;
}

lt::storage_error storage_error(DiskErrorCode code, lt::operation_t op) noexcept {
  namespace errc = boost::system::errc;
  switch (code) {
    case DiskErrorCode::None:
      return lt::storage_error();
    case DiskErrorCode::NoSpace:
      return lt::storage_error(errc::make_error_code(errc::no_space_on_device), op);
    case DiskErrorCode::PermissionDenied:
      return lt::storage_error(errc::make_error_code(errc::permission_denied), op);
    case DiskErrorCode::NotFound:
      return lt::storage_error(errc::make_error_code(errc::no_such_file_or_directory), op);
    default:
      return lt::storage_error(errc::make_error_code(errc::io_error), op);
  }
}

lt::storage_error refused(lt::operation_t op) noexcept {
  return lt::storage_error(boost::asio::error::operation_not_supported, op);
}

lt::storage_error unknown_storage(lt::operation_t op) noexcept {
  return storage_error(DiskErrorCode::NotFound, op);
}

}  // namespace

// What the disk interface and the worker's completions share. `mutex`
// guards `aborted` and `io`, so nothing is posted once the interface has
// aborted; the handler tables are touched on the network thread only.
struct DiskState {
  std::mutex mutex;
  bool aborted = false;
  lt::io_context* io = nullptr;

  struct Read {
    std::function<void(lt::disk_buffer_holder, lt::storage_error const&)> handler;
  };
  struct Write {
    int bytes;
    std::function<void(lt::storage_error const&)> handler;
  };
  struct Hash {
    lt::piece_index_t piece;
    lt::span<lt::sha256_hash> v2;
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

namespace {

// libtorrent's disk interface, forwarding every job to the Rust worker of
// its storage. Network thread only.
class DiskIo final : public lt::disk_interface {
 public:
  DiskIo(lt::io_context& io, lt::settings_interface const& settings, Host const& host)
      : m_settings(settings), m_host(host), m_state(std::make_shared<DiskState>()) {
    m_state->io = &io;
    settings_updated();
    m_host.bind_disk(std::make_shared<DiskCore>(m_state));
  }

  ~DiskIo() override { stop(); }

  lt::storage_holder new_torrent(lt::storage_params const& p, std::shared_ptr<void> const&) override {
    std::uint32_t index;
    if (!m_free.empty()) {
      index = m_free.back();
      m_free.pop_back();
    } else {
      index = m_next++;
    }
    auto const& hash = p.info_hash;
    m_host.attach(index, rust::Slice<std::uint8_t const>(
                             reinterpret_cast<std::uint8_t const*>(hash.data()), hash.size()));
    return lt::storage_holder(lt::storage_index_t(index), *this);
  }

  void remove_torrent(lt::storage_index_t storage) override {
    auto const index = static_cast<std::uint32_t>(storage);
    m_host.detach(index);
    m_free.push_back(index);
  }

  void async_read(lt::storage_index_t storage, lt::peer_request const& r,
                  std::function<void(lt::disk_buffer_holder, lt::storage_error const&)> handler,
                  lt::disk_job_flags_t) override {
    auto const id = m_ids++;
    DiskRequest job{id, static_cast<std::uint32_t>(static_cast<int>(r.piece)),
                    static_cast<std::uint32_t>(r.start), static_cast<std::uint32_t>(r.length), false, false};
    m_state->reads.emplace(id, DiskState::Read{std::move(handler)});
    if (!m_host.read(index(storage), job)) {
      fail_read(id, unknown_storage(lt::operation_t::file_read));
    }
  }

  bool async_write(lt::storage_index_t storage, lt::peer_request const& r, char const* buf,
                   std::shared_ptr<lt::disk_observer> o,
                   std::function<void(lt::storage_error const&)> handler,
                   lt::disk_job_flags_t) override {
    auto const id = m_ids++;
    DiskRequest job{id, static_cast<std::uint32_t>(static_cast<int>(r.piece)),
                    static_cast<std::uint32_t>(r.start), static_cast<std::uint32_t>(r.length), false, false};
    auto& state = *m_state;
    state.writes.emplace(id, DiskState::Write{r.length, std::move(handler)});
    state.queued_bytes += r.length;
    auto const data = rust::Slice<std::uint8_t const>(reinterpret_cast<std::uint8_t const*>(buf),
                                                      static_cast<std::size_t>(r.length));
    if (!m_host.write(index(storage), job, data)) {
      auto done = state.writes.extract(id);
      state.wrote(done.mapped().bytes);
      auto h = std::move(done.mapped().handler);
      state.post([h = std::move(h)] { h(unknown_storage(lt::operation_t::file_write)); });
      return false;
    }
    if (state.queued_bytes > state.max_queued_bytes) {
      state.is_over = true;
      if (o) state.observers.push_back(o);
      return true;
    }
    return false;
  }

  void async_hash(lt::storage_index_t storage, lt::piece_index_t piece, lt::span<lt::sha256_hash> v2,
                  lt::disk_job_flags_t flags,
                  std::function<void(lt::piece_index_t, lt::sha1_hash const&, lt::storage_error const&)>
                      handler) override {
    auto const id = m_ids++;
    bool const is_v1 = static_cast<bool>(flags & lt::disk_interface::v1_hash);
    DiskRequest job{id, static_cast<std::uint32_t>(static_cast<int>(piece)), 0,
                    static_cast<std::uint32_t>(v2.size()), is_v1, false};
    m_state->hashes.emplace(id, DiskState::Hash{piece, v2, std::move(handler)});
    if (!m_host.hash(index(storage), job)) {
      HashDone done{id, {}, {}, DiskErrorCode::NotFound};
      DiskCore(m_state).complete_hash(done);
    }
  }

  void async_hash2(lt::storage_index_t storage, lt::piece_index_t piece, int offset,
                   lt::disk_job_flags_t,
                   std::function<void(lt::piece_index_t, lt::sha256_hash const&, lt::storage_error const&)>
                       handler) override {
    auto const id = m_ids++;
    DiskRequest job{id, static_cast<std::uint32_t>(static_cast<int>(piece)),
                    static_cast<std::uint32_t>(offset), 0, false, false};
    m_state->block_hashes.emplace(id, DiskState::BlockHash{piece, std::move(handler)});
    if (!m_host.block_hash(index(storage), job)) {
      HashDone done{id, {}, {}, DiskErrorCode::NotFound};
      DiskCore(m_state).complete_block_hash(done);
    }
  }

  // The core decides where a job's files are; libtorrent may not move,
  // rename, or delete them.
  void async_move_storage(lt::storage_index_t, std::string p, lt::move_flags_t,
                          std::function<void(lt::status_t, std::string const&, lt::storage_error const&)>
                              handler) override {
    m_state->post([h = std::move(handler), p = std::move(p)] {
      h(lt::status_t::fatal_disk_error, p, refused(lt::operation_t::file_rename));
    });
  }

  void async_rename_file(lt::storage_index_t, lt::file_index_t index, std::string name,
                         std::function<void(std::string const&, lt::file_index_t, lt::storage_error const&)>
                             handler) override {
    m_state->post([h = std::move(handler), index, name = std::move(name)] {
      lt::storage_error error = refused(lt::operation_t::file_rename);
      error.file(index);
      h(name, index, error);
    });
  }

  void async_delete_files(lt::storage_index_t, lt::remove_flags_t,
                          std::function<void(lt::storage_error const&)> handler) override {
    m_state->post([h = std::move(handler)] { h(refused(lt::operation_t::file_remove)); });
  }

  void async_release_files(lt::storage_index_t storage, std::function<void()> handler) override {
    fence(storage, true, std::move(handler));
  }

  void async_stop_torrent(lt::storage_index_t storage, std::function<void()> handler) override {
    fence(storage, true, std::move(handler));
  }

  // The pieces on disk are the core's `have`, given as resume data, so
  // nothing is checked here.
  void async_check_files(lt::storage_index_t, lt::add_torrent_params const*,
                         lt::aux::vector<std::string, lt::file_index_t>,
                         std::function<void(lt::status_t, lt::storage_error const&)> handler) override {
    m_state->post([h = std::move(handler)] { h(lt::status_t::no_error, lt::storage_error()); });
  }

  // Which files are fetched is the core's choice, given per torrent; the
  // parts already exist, so there is nothing to do on disk.
  void async_set_file_priority(
      lt::storage_index_t, lt::aux::vector<lt::download_priority_t, lt::file_index_t> prio,
      std::function<void(lt::storage_error const&, lt::aux::vector<lt::download_priority_t, lt::file_index_t>)>
          handler) override {
    m_state->post([h = std::move(handler), p = std::move(prio)]() mutable {
      h(lt::storage_error(), std::move(p));
    });
  }

  // Pieces are written straight to the parts, so a failed piece leaves
  // nothing cached to clear; its blocks are overwritten when fetched again.
  void async_clear_piece(lt::storage_index_t, lt::piece_index_t piece,
                         std::function<void(lt::piece_index_t)> handler) override {
    m_state->post([h = std::move(handler), piece] { h(piece); });
  }

  void update_stats_counters(lt::counters&) const override {}

  std::vector<lt::open_file_state> get_status(lt::storage_index_t) const override { return {}; }

  void abort(bool) override { stop(); }

  void submit_jobs() override {}

  void settings_updated() override {
    m_state->max_queued_bytes = std::max(16 * 1024, m_settings.get_int(lt::settings_pack::max_queued_disk_bytes));
  }

 private:
  static std::uint32_t index(lt::storage_index_t storage) noexcept {
    return static_cast<std::uint32_t>(storage);
  }

  void fence(lt::storage_index_t storage, bool is_flushing, std::function<void()> handler) {
    auto const id = m_ids++;
    m_state->fences.emplace(id, std::move(handler));
    if (!m_host.fence(index(storage), DiskRequest{id, 0, 0, 0, false, is_flushing})) {
      DiskCore(m_state).complete_fence(id);
    }
  }

  void fail_read(std::uint64_t id, lt::storage_error const& error) {
    auto node = m_state->reads.extract(id);
    if (node.empty()) return;
    auto h = std::move(node.mapped().handler);
    m_state->post([h = std::move(h), error] { h(lt::disk_buffer_holder(heap_buffers(), nullptr, 0), error); });
  }

  // Nothing is posted from here on, and every waiting handler is let go:
  // the session is ending.
  void stop() noexcept {
    {
      std::lock_guard<std::mutex> lock(m_state->mutex);
      m_state->aborted = true;
    }
    m_state->reads.clear();
    m_state->writes.clear();
    m_state->hashes.clear();
    m_state->block_hashes.clear();
    m_state->fences.clear();
    m_state->observers.clear();
  }

  lt::settings_interface const& m_settings;
  Host const& m_host;
  std::shared_ptr<DiskState> m_state;
  std::uint64_t m_ids = 1;
  std::uint32_t m_next = 0;
  std::vector<std::uint32_t> m_free;
};

}  // namespace

DiskCore::DiskCore(std::shared_ptr<DiskState> s) noexcept : state(std::move(s)) {}

void DiskCore::complete_read(ReadDone const& done) const noexcept {
  try {
    auto const op = lt::operation_t::file_read;
    auto error = storage_error(done.error, op);
    std::vector<char> data(done.data.begin(), done.data.end());
    state->post([s = state, id = done.id, error, data = std::move(data)] {
      auto node = s->reads.extract(id);
      if (node.empty()) return;
      if (error) {
        node.mapped().handler(lt::disk_buffer_holder(heap_buffers(), nullptr, 0), error);
        return;
      }
      char* buffer = new char[std::max<std::size_t>(data.size(), 1)];
      std::memcpy(buffer, data.data(), data.size());
      node.mapped().handler(lt::disk_buffer_holder(heap_buffers(), buffer, static_cast<int>(data.size())),
                            lt::storage_error());
    });
  } catch (...) {
  }
}

void DiskCore::complete_write(WriteDone const& done) const noexcept {
  auto error = storage_error(done.error, lt::operation_t::file_write);
  state->post([s = state, id = done.id, error] {
    auto node = s->writes.extract(id);
    if (node.empty()) return;
    s->wrote(node.mapped().bytes);
    node.mapped().handler(error);
  });
}

void DiskCore::complete_hash(HashDone const& done) const noexcept {
  try {
    auto error = storage_error(done.error, lt::operation_t::file_read);
    lt::sha1_hash v1;
    if (done.v1.size() == lt::sha1_hash::size()) std::memcpy(v1.data(), done.v1.data(), v1.size());
    std::vector<char> v2(done.v2.begin(), done.v2.end());
    state->post([s = state, id = done.id, error, v1, v2 = std::move(v2)] {
      auto node = s->hashes.extract(id);
      if (node.empty()) return;
      auto& job = node.mapped();
      auto const blocks = std::min<std::size_t>(job.v2.size(), v2.size() / lt::sha256_hash::size());
      for (std::size_t i = 0; i < blocks; ++i) {
        std::memcpy(job.v2[static_cast<std::ptrdiff_t>(i)].data(), v2.data() + i * lt::sha256_hash::size(),
                    lt::sha256_hash::size());
      }
      job.handler(job.piece, v1, error);
    });
  } catch (...) {
  }
}

void DiskCore::complete_block_hash(HashDone const& done) const noexcept {
  auto error = storage_error(done.error, lt::operation_t::file_read);
  lt::sha256_hash hash;
  if (done.v2.size() == lt::sha256_hash::size()) std::memcpy(hash.data(), done.v2.data(), hash.size());
  state->post([s = state, id = done.id, error, hash] {
    auto node = s->block_hashes.extract(id);
    if (node.empty()) return;
    node.mapped().handler(node.mapped().piece, hash, error);
  });
}

void DiskCore::complete_fence(std::uint64_t id) const noexcept {
  state->post([s = state, id] {
    auto node = s->fences.extract(id);
    if (node.empty() || !node.mapped()) return;
    node.mapped()();
  });
}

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
  std::map<std::uint32_t, lt::torrent_handle> torrents;
  int max_torrent_bytes = 0;
  int max_pieces = 0;
  int max_decode_depth = 0;
  int max_decode_tokens = 0;

  explicit SessionState(rust::Box<Host> h) : host(std::move(h)) {}

  lt::torrent_handle find(std::uint32_t id) const {
    std::lock_guard<std::mutex> lock(mutex);
    auto it = torrents.find(id);
    return it == torrents.end() ? lt::torrent_handle() : it->second;
  }
};

rust::String libtorrent_version() noexcept {
  // ASCII by construction, so building the string cannot throw.
  return rust::String(libtorrent::version());
}

namespace {

lt::settings_pack settings_of(SessionConfig const& c) {
  using sp = lt::settings_pack;
  sp pack;
  pack.set_str(sp::listen_interfaces, std::string(c.listen_interfaces));
  pack.set_str(sp::outgoing_interfaces, std::string(c.outgoing_interfaces));
  pack.set_str(sp::peer_fingerprint, std::string(c.peer_fingerprint));
  pack.set_str(sp::user_agent, std::string(c.user_agent));
  pack.set_str(sp::handshake_client_version, std::string(c.user_agent));
  pack.set_bool(sp::enable_dht, c.is_dht);
  pack.set_bool(sp::enable_lsd, c.is_lsd);
  pack.set_bool(sp::enable_upnp, false);
  pack.set_bool(sp::enable_natpmp, false);
  if (!c.is_dht) pack.set_str(sp::dht_bootstrap_nodes, "");
  pack.set_bool(sp::enable_outgoing_utp, c.is_utp);
  pack.set_bool(sp::enable_incoming_utp, c.is_utp);
  pack.set_bool(sp::enable_outgoing_tcp, c.is_tcp);
  pack.set_bool(sp::enable_incoming_tcp, c.is_tcp);
  pack.set_int(sp::out_enc_policy, sp::pe_enabled);
  pack.set_int(sp::in_enc_policy, sp::pe_enabled);
  pack.set_int(sp::allowed_enc_level, sp::pe_both);
  pack.set_bool(sp::prefer_rc4, true);
  pack.set_int(sp::connections_limit, c.connections_limit);
  pack.set_int(sp::alert_queue_size, c.alert_queue_size);
  pack.set_int(sp::max_queued_disk_bytes, c.max_queued_disk_bytes);
  pack.set_int(sp::max_metadata_size, c.max_torrent_bytes);
  pack.set_int(sp::alert_mask, static_cast<int>(static_cast<std::uint32_t>(
                                   lt::alert_category::status | lt::alert_category::error |
                                   lt::alert_category::storage | lt::alert_category::piece_progress)));
  // Trackers and web seeds are the engine's; none is ever given to a
  // torrent, and these stop libtorrent asking anything of one regardless.
  pack.set_bool(sp::announce_to_all_tiers, false);
  pack.set_int(sp::stop_tracker_timeout, 0);
  return pack;
}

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

void set_file_priorities(lt::add_torrent_params& p, lt::file_storage const& files,
                         rust::Slice<std::uint8_t const> priorities) {
  p.file_priorities.assign(static_cast<std::size_t>(files.num_files()), lt::dont_download);
  std::size_t next = 0;
  for (auto const f : files.file_range()) {
    if (files.pad_file_at(f)) continue;
    if (next < priorities.size()) p.file_priorities[static_cast<std::size_t>(static_cast<int>(f))] =
        lt::download_priority_t(priorities[next]);
    ++next;
  }
}

}  // namespace

std::unique_ptr<Session> start_session(SessionConfig const& config, rust::Box<Host> host,
                                       rust::String& error) noexcept {
  try {
    auto state = std::make_unique<SessionState>(std::move(host));
    state->max_torrent_bytes = config.max_torrent_bytes;
    state->max_pieces = config.max_pieces;
    state->max_decode_depth = config.max_decode_depth;
    state->max_decode_tokens = config.max_decode_tokens;
    lt::session_params params(settings_of(config));
    Host const& h = *state->host;
    params.disk_io_constructor = [&h](lt::io_context& io, lt::settings_interface const& s, lt::counters&) {
      return std::unique_ptr<lt::disk_interface>(new DiskIo(io, s, h));
    };
    // The session announces nothing itself, so the DHT starts empty too.
    params.dht_state = lt::dht::dht_state();
    state->session = std::make_unique<lt::session>(std::move(params));
    state->session->set_alert_notify([&h] { h.wake(); });
    return std::make_unique<Session>(std::move(state));
  } catch (std::exception const& e) {
    error = text(e.what());
  } catch (...) {
    error = "the session could not start";
  }
  return nullptr;
}

std::unique_ptr<SessionProxy> shutdown(std::unique_ptr<Session> session) noexcept {
  try {
    auto state = std::move(session->state);
    state->proxy = state->session->abort();
    state->session.reset();
    return std::make_unique<SessionProxy>(std::move(state));
  } catch (...) {
    return nullptr;
  }
}

Session::Session(std::unique_ptr<SessionState> s) noexcept : state(std::move(s)) {}
Session::~Session() = default;
SessionProxy::SessionProxy(std::unique_ptr<SessionState> s) noexcept : m_state(std::move(s)) {}
SessionProxy::~SessionProxy() = default;

AddResult Session::add_torrent(AddTorrent const& t) const noexcept {
  try {
    lt::add_torrent_params p;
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
      ti->clear_trackers();
      ti->set_web_seeds({});
      set_file_priorities(p, ti->files(), rust::Slice<std::uint8_t const>(t.priorities.data(), t.priorities.size()));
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
      // pauses once it has it.
      p.flags |= lt::torrent_flags::upload_mode | lt::torrent_flags::stop_when_ready;
    }
    p.save_path = ".";
    p.trackers.clear();
    p.url_seeds.clear();
    p.flags |= lt::torrent_flags::override_trackers | lt::torrent_flags::override_web_seeds;
    p.flags &= ~(lt::torrent_flags::auto_managed | lt::torrent_flags::paused |
                 lt::torrent_flags::duplicate_is_error);
    if (t.is_private) {
      p.flags |= lt::torrent_flags::disable_dht | lt::torrent_flags::disable_lsd | lt::torrent_flags::disable_pex;
    }
    for (auto const& e : t.peers) p.peers.push_back(endpoint_of(e));
    lt::error_code ec;
    auto handle = state->session->add_torrent(std::move(p), ec);
    if (ec) return AddResult{0, text(ec.message())};
    auto const id = handle.id();
    {
      std::lock_guard<std::mutex> lock(state->mutex);
      state->torrents[id] = handle;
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
      handle = it->second;
      state->torrents.erase(it);
    }
    state->session->remove_torrent(handle);
  } catch (...) {
  }
}

void Session::set_limits(std::uint32_t id, Limits const& limits) const noexcept {
  try {
    auto handle = state->find(id);
    if (!handle.is_valid()) return;
    handle.set_download_limit(limits.download);
    handle.set_upload_limit(limits.upload);
    if (limits.is_download_off) {
      handle.set_flags(lt::torrent_flags::upload_mode);
    } else if (handle.torrent_file()) {
      handle.unset_flags(lt::torrent_flags::upload_mode);
    }
  } catch (...) {
  }
}

void Session::set_priorities(std::uint32_t id, rust::Slice<std::uint8_t const> priorities) const noexcept {
  try {
    auto handle = state->find(id);
    auto ti = handle.is_valid() ? handle.torrent_file() : nullptr;
    if (!ti) return;
    lt::add_torrent_params p;
    set_file_priorities(p, ti->files(), priorities);
    handle.prioritize_files(p.file_priorities);
  } catch (...) {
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

void Session::post_updates() const noexcept {
  try {
    state->session->post_torrent_updates();
  } catch (...) {
  }
}

rust::Vec<AlertRecord> Session::pop_alerts() const noexcept {
  rust::Vec<AlertRecord> out;
  try {
    std::lock_guard<std::mutex> lock(state->alerts_mutex);
    std::vector<lt::alert*> alerts;
    state->session->pop_alerts(&alerts);
    for (auto const* a : alerts) {
      AlertRecord r{AlertKind::Dropped, 0, -1, {}, TorrentStats{0, 0, 0, 0, 0, 0}};
      if (auto const* t = dynamic_cast<lt::torrent_alert const*>(a)) r.torrent = t->handle.id();
      if (lt::alert_cast<lt::metadata_received_alert>(a)) {
        r.kind = AlertKind::Metadata;
      } else if (auto const* p = lt::alert_cast<lt::piece_finished_alert>(a)) {
        r.kind = AlertKind::PieceFinished;
        r.piece = static_cast<int>(p->piece_index);
      } else if (auto const* f = lt::alert_cast<lt::hash_failed_alert>(a)) {
        r.kind = AlertKind::HashFailed;
        r.piece = static_cast<int>(f->piece_index);
      } else if (auto const* e = lt::alert_cast<lt::torrent_error_alert>(a)) {
        r.kind = AlertKind::TorrentError;
        r.message = text(e->error.message());
      } else if (auto const* fe = lt::alert_cast<lt::file_error_alert>(a)) {
        r.kind = AlertKind::TorrentError;
        r.message = text(fe->error.message());
      } else if (lt::alert_cast<lt::torrent_removed_alert>(a)) {
        r.kind = AlertKind::Removed;
      } else if (lt::alert_cast<lt::alerts_dropped_alert>(a)) {
        r.kind = AlertKind::Dropped;
      } else if (auto const* s = lt::alert_cast<lt::state_update_alert>(a)) {
        for (auto const& st : s->status) {
          AlertRecord u{AlertKind::Stats, st.handle.id(), -1, {},
                        TorrentStats{st.total_payload_download, st.total_payload_upload,
                                     st.download_payload_rate, st.upload_payload_rate, st.num_peers,
                                     st.num_seeds}};
          out.push_back(std::move(u));
        }
        continue;
      } else {
        continue;
      }
      out.push_back(std::move(r));
    }
  } catch (...) {
    AlertRecord r{AlertKind::Dropped, 0, -1, {}, TorrentStats{0, 0, 0, 0, 0, 0}};
    out.push_back(std::move(r));
  }
  return out;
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

std::uint16_t Session::listen_port() const noexcept {
  try {
    return state->session->listen_port();
  } catch (...) {
    return 0;
  }
}

}  // namespace bitwire
