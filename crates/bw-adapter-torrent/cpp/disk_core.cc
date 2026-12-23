// Where the Rust worker's completions come back: each is posted to the
// network thread, which hands it to the handler libtorrent gave.

#include "bw-adapter-torrent/cpp/state.h"

#include <algorithm>
#include <cstring>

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
    default:
      return lt::storage_error(errc::make_error_code(errc::io_error), op);
  }
}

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

}  // namespace bitwire
