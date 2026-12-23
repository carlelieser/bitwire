// libtorrent's disk interface: every job goes to the Rust worker of its
// storage, in the order it came. Network thread only.

#include "bw-adapter-torrent/cpp/state.h"

#include <algorithm>

namespace bitwire {

namespace {

lt::storage_error refused(lt::operation_t op) noexcept {
  return lt::storage_error(boost::asio::error::operation_not_supported, op);
}

lt::storage_error unknown_storage(lt::operation_t op) noexcept {
  return storage_error(DiskErrorCode::NotFound, op);
}

// What a job gets when the network thread cannot allocate for it: the peer
// is let go, and the torrent goes on (`torrent::handle_disk_error`).
lt::storage_error no_memory(lt::operation_t op) noexcept {
  return lt::storage_error(boost::system::errc::make_error_code(boost::system::errc::not_enough_memory), op);
}

// libtorrent's disk interface, forwarding every job to the Rust worker of
// its storage. Network thread only. No method lets an exception out: one
// would end the network thread, and the process with it. A job that cannot
// be queued for want of memory completes with `no_memory`.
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
    try {
      m_free.push_back(index);
    } catch (...) {
      // The index is never used again; nothing else is lost.
    }
  }

  void async_read(lt::storage_index_t storage, lt::peer_request const& r,
                  std::function<void(lt::disk_buffer_holder, lt::storage_error const&)> handler,
                  lt::disk_job_flags_t) override {
    auto const id = m_ids++;
    DiskRequest job{id, static_cast<std::uint32_t>(static_cast<int>(r.piece)),
                    static_cast<std::uint32_t>(r.start), static_cast<std::uint32_t>(r.length), false, false};
    DiskState::Read read{r.length, std::move(handler)};
    try {
      m_state->reads.emplace(id, std::move(read));
    } catch (...) {
      if (read.handler) post_read_error(std::move(read.handler), no_memory(lt::operation_t::file_read));
      return;
    }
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
    DiskState::Write write{r.length, std::move(handler)};
    try {
      state.writes.emplace(id, std::move(write));
    } catch (...) {
      if (write.handler) state.post([h = std::move(write.handler)] { h(no_memory(lt::operation_t::file_write)); });
      return false;
    }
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
    if (state.queued_bytes <= state.max_queued_bytes) return false;
    state.is_over = true;
    try {
      if (o) state.observers.push_back(o);
    } catch (...) {
      // This peer is not told when the disk catches up; it asks again.
    }
    return true;
  }

  void async_hash(lt::storage_index_t storage, lt::piece_index_t piece, lt::span<lt::sha256_hash> v2,
                  lt::disk_job_flags_t flags,
                  std::function<void(lt::piece_index_t, lt::sha1_hash const&, lt::storage_error const&)>
                      handler) override {
    auto const id = m_ids++;
    bool const is_v1 = static_cast<bool>(flags & lt::disk_interface::v1_hash);
    DiskRequest job{id, static_cast<std::uint32_t>(static_cast<int>(piece)), 0,
                    static_cast<std::uint32_t>(v2.size()), is_v1, false};
    DiskState::Hash hash{piece, v2, is_v1, std::move(handler)};
    try {
      m_state->hashes.emplace(id, std::move(hash));
    } catch (...) {
      if (hash.handler) {
        m_state->post([h = std::move(hash.handler), piece] { h(piece, lt::sha1_hash(), no_memory(lt::operation_t::file_read)); });
      }
      return;
    }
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
    DiskState::BlockHash hash{piece, std::move(handler)};
    try {
      m_state->block_hashes.emplace(id, std::move(hash));
    } catch (...) {
      if (hash.handler) {
        m_state->post([h = std::move(hash.handler), piece] { h(piece, lt::sha256_hash(), no_memory(lt::operation_t::file_read)); });
      }
      return;
    }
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
  // nothing is checked; done in order with the torrent's other jobs.
  void async_check_files(lt::storage_index_t storage, lt::add_torrent_params const*,
                         lt::aux::vector<std::string, lt::file_index_t>,
                         std::function<void(lt::status_t, lt::storage_error const&)> handler) override {
    fence(storage, false, [h = std::move(handler)] { h(lt::status_t::no_error, lt::storage_error()); });
  }

  // Which files are fetched is the core's choice, given per torrent; the
  // parts already exist, so there is nothing to do on disk but keep order.
  void async_set_file_priority(
      lt::storage_index_t storage, lt::aux::vector<lt::download_priority_t, lt::file_index_t> prio,
      std::function<void(lt::storage_error const&, lt::aux::vector<lt::download_priority_t, lt::file_index_t>)>
          handler) override {
    auto shared = std::make_shared<decltype(prio)>(std::move(prio));
    fence(storage, false, [h = std::move(handler), shared] { h(lt::storage_error(), std::move(*shared)); });
  }

  // Pieces are written straight to the parts, so a failed piece leaves
  // nothing cached to clear; it is done only once every job before it is,
  // so no write of the failed piece lands after libtorrent asks again.
  void async_clear_piece(lt::storage_index_t storage, lt::piece_index_t piece,
                         std::function<void(lt::piece_index_t)> handler) override {
    fence(storage, false, [h = std::move(handler), piece] { h(piece); });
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

  // `handler` runs once every job of `storage` before it is done; with
  // `is_flushing`, once its parts are flushed too.
  void fence(lt::storage_index_t storage, bool is_flushing, std::function<void()> handler) noexcept {
    auto const id = m_ids++;
    try {
      m_state->fences.emplace(id, std::move(handler));
    } catch (...) {
      // No room to wait for the jobs before: run it now rather than never.
      if (handler) m_state->post(std::move(handler));
      return;
    }
    if (!m_host.fence(index(storage), DiskRequest{id, 0, 0, 0, false, is_flushing})) {
      DiskCore(m_state).complete_fence(id);
    }
  }

  void post_read_error(std::function<void(lt::disk_buffer_holder, lt::storage_error const&)> h,
                       lt::storage_error const& error) noexcept {
    m_state->post([h = std::move(h), error] { h(lt::disk_buffer_holder(heap_buffers(), nullptr, 0), error); });
  }

  void fail_read(std::uint64_t id, lt::storage_error const& error) noexcept {
    auto node = m_state->reads.extract(id);
    if (node.empty()) return;
    post_read_error(std::move(node.mapped().handler), error);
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

std::unique_ptr<lt::disk_interface> disk_io(lt::io_context& io, lt::settings_interface const& settings,
                                            Host const& host) {
  return std::unique_ptr<lt::disk_interface>(new DiskIo(io, settings, host));
}

}  // namespace bitwire
