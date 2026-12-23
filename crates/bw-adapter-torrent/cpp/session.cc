// A session's life: its settings, start and shutdown, and what it tells
// the engine through alerts.

#include "bw-adapter-torrent/cpp/state.h"

#include <exception>

#include <libtorrent/address.hpp>
#include <libtorrent/alert_types.hpp>
#include <libtorrent/ip_filter.hpp>
#include <libtorrent/session_params.hpp>
#include <libtorrent/settings_pack.hpp>
#include <libtorrent/torrent_status.hpp>
#include <libtorrent/version.hpp>

namespace bitwire {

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
  pack.set_str(sp::handshake_client_version, std::string(c.client_name));
  pack.set_bool(sp::enable_dht, c.is_dht);
  pack.set_bool(sp::enable_lsd, c.is_lsd);
  pack.set_bool(sp::enable_upnp, false);
  pack.set_bool(sp::enable_natpmp, false);
  pack.set_str(sp::dht_bootstrap_nodes, c.is_dht ? std::string(c.dht_bootstrap_nodes) : std::string());
  // A DHT node for strangers' torrents' peers, but no store for their
  // data: one BEP 44 item of each kind at most (F-2.10 "DHT").
  pack.set_int(sp::dht_max_dht_items, 1);
  // No peer on a privileged port, wherever its address came from.
  pack.set_bool(sp::no_connect_privileged_ports, true);
  // A torrent with every piece it wants keeps its seeds: the core may
  // select more files at any time, and a closed peer is not dialled again
  // for a minute.
  pack.set_bool(sp::close_redundant_connections, false);
  // Local peers often share one address (this machine, or one NAT); public
  // ones may not, so that no host takes many connection slots.
  pack.set_bool(sp::allow_multiple_connections_per_ip, c.is_local_peers);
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
                                   lt::alert_category::storage | lt::alert_category::piece_progress |
                                   lt::alert_category::ip_block)));
  // Trackers and web seeds are the engine's; none is ever given to a
  // torrent, and these stop libtorrent asking anything of one regardless.
  pack.set_bool(sp::announce_to_all_tiers, false);
  pack.set_int(sp::stop_tracker_timeout, 0);
  return pack;
}

// The IPv4 addresses that are not public (F-2.10 "Peer addresses"):
// this network, private, shared, loopback, link-local, documentation,
// benchmarking, multicast, and reserved.
constexpr char const* kLocalV4[][2] = {
    {"0.0.0.0", "0.255.255.255"},       {"10.0.0.0", "10.255.255.255"},     {"100.64.0.0", "100.127.255.255"},
    {"127.0.0.0", "127.255.255.255"},   {"169.254.0.0", "169.254.255.255"}, {"172.16.0.0", "172.31.255.255"},
    {"192.0.2.0", "192.0.2.255"},       {"192.168.0.0", "192.168.255.255"}, {"198.18.0.0", "198.19.255.255"},
    {"198.51.100.0", "198.51.100.255"}, {"203.0.113.0", "203.0.113.255"},   {"224.0.0.0", "255.255.255.255"},
};

// The IPv6 addresses that are not public: IPv4-compatible (with the
// unspecified and loopback addresses), local-use NAT64, documentation,
// unique local, link-local, site-local, and multicast.
constexpr char const* kLocalV6[][2] = {
    {"::", "::ffff:ffff"},
    {"64:ff9b:1::", "64:ff9b:1:ffff:ffff:ffff:ffff:ffff"},
    {"2001:db8::", "2001:db8:ffff:ffff:ffff:ffff:ffff:ffff"},
    {"fc00::", "fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"},
    {"fe80::", "feff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"},
    {"ff00::", "ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"},
};

// Refuses every address that is not public. libtorrent filters IPv4 and
// IPv6 apart, so each IPv4 range is refused in its IPv4-mapped IPv6 form
// (`::ffff:a.b.c.d`) too, which reaches the same host.
lt::ip_filter public_only() {
  lt::ip_filter filter;
  auto block = [&filter](lt::address const& first, lt::address const& last) {
    filter.add_rule(first, last, lt::ip_filter::blocked);
  };
  auto mapped = [](lt::address const& v4) {
    return lt::address(boost::asio::ip::make_address_v6(boost::asio::ip::v4_mapped, v4.to_v4()));
  };
  for (auto const& range : kLocalV4) {
    auto const first = lt::make_address(range[0]);
    auto const last = lt::make_address(range[1]);
    block(first, last);
    block(mapped(first), mapped(last));
  }
  for (auto const& range : kLocalV6) block(lt::make_address(range[0]), lt::make_address(range[1]));
  return filter;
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
      return disk_io(io, s, h);
    };
    // The session announces nothing itself, so the DHT starts empty too.
    params.dht_state = lt::dht::dht_state();
    state->session = std::make_unique<lt::session>(std::move(params));
    if (!config.is_local_peers) state->session->set_ip_filter(public_only());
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
        // A job never run (a refused read, or one at the end) is no error.
        if (fe->error == boost::asio::error::operation_aborted) continue;
        r.kind = AlertKind::TorrentError;
        r.message = text(fe->error.message());
      } else if (lt::alert_cast<lt::torrent_removed_alert>(a)) {
        r.kind = AlertKind::Removed;
      } else if (lt::alert_cast<lt::peer_blocked_alert>(a)) {
        r.kind = AlertKind::PeerBlocked;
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
    // Alerts were lost; say so, which the caller recovers from. If even
    // that cannot be allocated, the records so far are returned and the
    // next pop reports the loss.
    try {
      out.push_back(AlertRecord{AlertKind::Dropped, 0, -1, {}, TorrentStats{0, 0, 0, 0, 0, 0}});
    } catch (...) {
    }
  }
  return out;
}

std::uint16_t Session::listen_port() const noexcept {
  try {
    return state->session->listen_port();
  } catch (...) {
    return 0;
  }
}

}  // namespace bitwire
