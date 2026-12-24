// The C++ side of the bridge (src/ffi.rs). Every function and method here
// is noexcept: exceptions are caught inside and reported in the result.
// libtorrent appears only behind the opaque state pointers, so this header
// includes none of it. Which thread may call what is stated in src/ffi.rs.
#pragma once

#include <cstdint>
#include <memory>

#include "rust/cxx.h"

namespace bitwire {

struct SessionConfig;
struct Endpoint;
struct AddTorrent;
struct AddResult;
struct Limits;
struct AlertRecord;
struct ReadDone;
struct WriteDone;
struct HashDone;
struct Host;
#ifdef BITWIRE_TEST_SUPPORT
struct DiscoveryFlags;
#endif

struct SessionState;
struct DiskState;

rust::String libtorrent_version() noexcept;

// A libtorrent session with Bitwire's disk interface.
class Session {
 public:
  explicit Session(std::unique_ptr<SessionState> state) noexcept;
  ~Session();
  Session(Session const&) = delete;
  Session& operator=(Session const&) = delete;

  AddResult add_torrent(AddTorrent const& torrent) const noexcept;
  void remove_torrent(std::uint32_t id) const noexcept;
  void set_limits(std::uint32_t id, Limits const& limits) const noexcept;
  void set_priorities(std::uint32_t id, rust::Slice<std::uint8_t const> priorities) const noexcept;
  void connect_peers(std::uint32_t id, rust::Slice<Endpoint const> peers) const noexcept;
  void set_local_peers(std::uint32_t id, bool is_allowed) const noexcept;
  bool allow_discovery(std::uint32_t id) const noexcept;
  void post_updates() const noexcept;
  bool pause_torrent(std::uint32_t id) const noexcept;
  rust::Vec<AlertRecord> pop_alerts() const noexcept;
  rust::Vec<std::uint8_t> have_pieces(std::uint32_t id) const noexcept;
  rust::Vec<std::uint8_t> metadata(std::uint32_t id) const noexcept;
  std::uint16_t listen_port() const noexcept;
#ifdef BITWIRE_TEST_SUPPORT
  DiscoveryFlags test_discovery(std::uint32_t id) const noexcept;
  rust::Vec<bool> test_refused(rust::Slice<Endpoint const> addresses) const noexcept;
#endif

  std::unique_ptr<SessionState> state;
};

// A stopping session: destroying it waits for the network thread to end.
class SessionProxy {
 public:
  explicit SessionProxy(std::unique_ptr<SessionState> state) noexcept;
  ~SessionProxy();
  SessionProxy(SessionProxy const&) = delete;
  SessionProxy& operator=(SessionProxy const&) = delete;

 private:
  std::unique_ptr<SessionState> m_state;
};

std::unique_ptr<Session> start_session(SessionConfig const& config, rust::Box<Host> host,
                                       rust::String& error) noexcept;
std::unique_ptr<SessionProxy> shutdown(std::unique_ptr<Session> session) noexcept;

// Where the disk worker's completions enter libtorrent: each is posted to
// the network thread, and dropped once the disk interface has aborted.
class DiskCore {
 public:
  explicit DiskCore(std::shared_ptr<DiskState> state) noexcept;

  void complete_read(ReadDone const& done) const noexcept;
  void complete_write(WriteDone const& done) const noexcept;
  void complete_hash(HashDone const& done) const noexcept;
  void complete_block_hash(HashDone const& done) const noexcept;
  void complete_fence(std::uint64_t id) const noexcept;

  std::shared_ptr<DiskState> state;
};

}  // namespace bitwire
