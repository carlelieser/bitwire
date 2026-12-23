// Where the Rust worker's completions come back: each is posted to the
// network thread, which hands it to the handler libtorrent gave.

#include "bw-adapter-torrent/cpp/state.h"

#include <algorithm>
#include <cstring>
#include <new>

namespace bitwire {

rust::String text(std::string const& s) noexcept {
  try {
    return rust::String::lossy(s);
  } catch (...) {
    return rust::String();
  }
}

namespace {

// Frees the buffers of completed reads. It holds nothing, so a buffer may
// outlive the disk interface that filled it.
struct HeapBuffers final : lt::buffer_allocator_interface {
  void free_disk_buffer(char* b) override { delete[] b; }
};

}  // namespace

lt::buffer_allocator_interface& heap_buffers() noexcept {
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
    case DiskErrorCode::Stopped:
      // What libtorrent itself gives a job it never ran: no torrent pauses
      // for it.
      return lt::storage_error(boost::asio::error::operation_aborted, op);
    default:
      return lt::storage_error(errc::make_error_code(errc::io_error), op);
  }
}

DiskCore::DiskCore(std::shared_ptr<DiskState> s) noexcept : state(std::move(s)) {}

namespace {

lt::storage_error bad_result(lt::operation_t op) noexcept {
  return storage_error(DiskErrorCode::Other, op);
}

// A read's result as libtorrent takes it: a buffer of exactly the length it
// asked for, since it sends that many bytes whatever the buffer holds.
void finish_read(DiskState::Read& read, lt::storage_error error, std::vector<char> const& data) {
  if (!error && data.size() != static_cast<std::size_t>(read.length)) error = bad_result(lt::operation_t::file_read);
  if (error) {
    read.handler(lt::disk_buffer_holder(heap_buffers(), nullptr, 0), error);
    return;
  }
  char* buffer = new (std::nothrow) char[std::max<std::size_t>(data.size(), 1)];
  if (buffer == nullptr) {
    auto const no_memory = boost::system::errc::make_error_code(boost::system::errc::not_enough_memory);
    read.handler(lt::disk_buffer_holder(heap_buffers(), nullptr, 0),
                 lt::storage_error(no_memory, lt::operation_t::alloc_cache_piece));
    return;
  }
  std::memcpy(buffer, data.data(), data.size());
  read.handler(lt::disk_buffer_holder(heap_buffers(), buffer, read.length), lt::storage_error());
}

// A hash's result: one SHA-1 if asked, and one SHA-256 for each v2 block
// libtorrent's buffer holds, no more and no fewer.
void finish_hash(DiskState::Hash& job, lt::storage_error error, std::vector<char> const& v1,
                 std::vector<char> const& v2) {
  auto const blocks = static_cast<std::size_t>(job.v2.size());
  bool const is_v1_whole = !job.is_v1 || v1.size() == lt::sha1_hash::size();
  if (!error && (!is_v1_whole || v2.size() != blocks * lt::sha256_hash::size())) {
    error = bad_result(lt::operation_t::file_read);
  }
  lt::sha1_hash hash;
  if (!error && job.is_v1) std::memcpy(hash.data(), v1.data(), hash.size());
  for (std::size_t i = 0; !error && i < blocks; ++i) {
    std::memcpy(job.v2[static_cast<std::ptrdiff_t>(i)].data(), v2.data() + i * lt::sha256_hash::size(),
                lt::sha256_hash::size());
  }
  job.handler(job.piece, hash, error);
}

}  // namespace

// Each completion copies its result, then hands it to the network thread.
// A handler that throws there is caught: an exception out of a posted
// handler would end the network thread.

void DiskCore::complete_read(ReadDone const& done) const noexcept {
  try {
    auto error = storage_error(done.error, lt::operation_t::file_read);
    std::vector<char> data(done.data.begin(), done.data.end());
    state->post([s = state, id = done.id, error, data = std::move(data)]() noexcept {
      try {
        auto node = s->reads.extract(id);
        if (!node.empty()) finish_read(node.mapped(), error, data);
      } catch (...) {
      }
    });
  } catch (...) {
  }
}

void DiskCore::complete_write(WriteDone const& done) const noexcept {
  auto error = storage_error(done.error, lt::operation_t::file_write);
  state->post([s = state, id = done.id, error]() noexcept {
    try {
      auto node = s->writes.extract(id);
      if (node.empty()) return;
      s->wrote(node.mapped().bytes);
      node.mapped().handler(error);
    } catch (...) {
    }
  });
}

void DiskCore::complete_hash(HashDone const& done) const noexcept {
  try {
    auto error = storage_error(done.error, lt::operation_t::file_read);
    std::vector<char> v1(done.v1.begin(), done.v1.end());
    std::vector<char> v2(done.v2.begin(), done.v2.end());
    state->post([s = state, id = done.id, error, v1 = std::move(v1), v2 = std::move(v2)]() noexcept {
      try {
        auto node = s->hashes.extract(id);
        if (!node.empty()) finish_hash(node.mapped(), error, v1, v2);
      } catch (...) {
      }
    });
  } catch (...) {
  }
}

void DiskCore::complete_block_hash(HashDone const& done) const noexcept {
  auto error = storage_error(done.error, lt::operation_t::file_read);
  if (!error && done.v2.size() != lt::sha256_hash::size()) error = bad_result(lt::operation_t::file_read);
  lt::sha256_hash hash;
  if (!error) std::memcpy(hash.data(), done.v2.data(), hash.size());
  state->post([s = state, id = done.id, error, hash]() noexcept {
    try {
      auto node = s->block_hashes.extract(id);
      if (!node.empty()) node.mapped().handler(node.mapped().piece, hash, error);
    } catch (...) {
    }
  });
}

void DiskCore::complete_fence(std::uint64_t id) const noexcept {
  state->post([s = state, id]() noexcept {
    try {
      auto node = s->fences.extract(id);
      if (!node.empty() && node.mapped()) node.mapped()();
    } catch (...) {
    }
  });
}

}  // namespace bitwire
