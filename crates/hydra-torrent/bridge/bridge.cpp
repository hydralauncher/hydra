#include "bridge.h"
#include <libtorrent/session.hpp>
#include <libtorrent/magnet_uri.hpp>
#include <libtorrent/torrent_info.hpp>
#include <libtorrent/torrent_status.hpp>
#include <libtorrent/announce_entry.hpp>
#include <libtorrent/read_resume_data.hpp>
#include <libtorrent/session_params.hpp>
#include <libtorrent/write_resume_data.hpp>
#include <charconv>
#include <chrono>
#include <cstring>
#include <future>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <utility>
#include <vector>

namespace lt = libtorrent;
struct ht_session { lt::session value; explicit ht_session(lt::session_params p) : value(std::move(p)) {} };
struct ht_params { lt::add_torrent_params value; };
struct ht_handle { lt::torrent_handle value; };
static thread_local std::string last_error;
static char* copy_string(std::string const& s) {
  auto p = new char[s.size() + 1];
  std::memcpy(p, s.c_str(), s.size() + 1);
  return p;
}
static void copy_bytes(std::vector<char> const& bytes, char** data, int64_t* size) {
  *data = new char[bytes.size() ? bytes.size() : 1];
  if (!bytes.empty()) std::memcpy(*data, bytes.data(), bytes.size());
  *size = int64_t(bytes.size());
}
// "name=value" lines; libtorrent's own names. Booleans are 0 or 1.
static void read_settings(std::string_view text, lt::settings_pack& pack) {
  while (!text.empty()) {
    auto const line = text.substr(0, text.find('\n'));
    text.remove_prefix(line.size() == text.size() ? line.size() : line.size() + 1);
    if (line.empty()) continue;
    auto const split = line.find('=');
    if (split == line.npos) throw std::runtime_error("invalid_setting");
    int const name = lt::setting_by_name(line.substr(0, split));
    auto const value = line.substr(split + 1);
    if (name < 0) throw std::runtime_error("unknown_setting: " + std::string(line));
    if ((name & lt::settings_pack::type_mask) == lt::settings_pack::string_type_base) {
      pack.set_str(name, std::string(value));
      continue;
    }
    int number = 0;
    auto const parsed = std::from_chars(value.data(), value.data() + value.size(), number);
    if (parsed.ec != std::errc() || parsed.ptr != value.data() + value.size())
      throw std::runtime_error("invalid_setting: " + std::string(line));
    if ((name & lt::settings_pack::type_mask) == lt::settings_pack::int_type_base) pack.set_int(name, number);
    else pack.set_bool(name, number != 0);
  }
}
static bool same_torrent(lt::info_hash_t const& a, lt::info_hash_t const& b) {
  return (a.has_v1() && b.has_v1() && a.v1 == b.v1) || (a.has_v2() && b.has_v2() && a.v2 == b.v2);
}
// Starts from what an earlier run knew: the metadata, its peers and, when the
// pieces can be trusted, what was downloaded. The magnet decides the rest.
static void merge_resume(lt::add_torrent_params& magnet, lt::span<char const> data, bool pieces) {
  lt::error_code ec;
  auto saved = lt::read_resume_data(data, ec);
  if (ec || !same_torrent(saved.info_hashes, magnet.info_hashes)) return;
  magnet.ti = saved.ti;
  magnet.info_hashes = saved.info_hashes;
  magnet.merkle_trees = std::move(saved.merkle_trees);
  magnet.merkle_tree_mask = std::move(saved.merkle_tree_mask);
  magnet.verified_leaf_hashes = std::move(saved.verified_leaf_hashes);
  magnet.peers.insert(magnet.peers.end(), saved.peers.begin(), saved.peers.end());
  for (auto& seed : saved.url_seeds) magnet.url_seeds.push_back(std::move(seed));
  if (!pieces) return;
  magnet.have_pieces = std::move(saved.have_pieces);
  magnet.verified_pieces = std::move(saved.verified_pieces);
  magnet.unfinished_pieces = std::move(saved.unfinished_pieces);
  magnet.total_uploaded = saved.total_uploaded;
  magnet.total_downloaded = saved.total_downloaded;
}
template<class F> static int protect(F f) noexcept {
  try { f(); return 0; }
  catch (std::exception const& e) { try { last_error = e.what(); } catch (...) {} }
  catch (...) { try { last_error = "internal_error"; } catch (...) {} }
  return -1;
}
static std::shared_ptr<lt::torrent_info const> info(ht_handle* h) {
  auto result = h->value.torrent_file();
  if (!result) throw std::runtime_error("metadata_incomplete");
  return result;
}
extern "C" {
char* ht_error() { try { return copy_string(last_error); } catch (...) { return nullptr; } }
void ht_string_free(char* p) { delete[] p; }
void ht_data_free(char* p) { delete[] p; }
int ht_session_new(const char* settings, const char* state, int64_t state_size, ht_session** out) { return protect([&] {
  lt::session_params params;
  if (state && state_size > 0) {
    try { params = lt::read_session_params({state, std::ptrdiff_t(state_size)}, lt::session_handle::save_dht_state); }
    catch (std::exception const&) { params = lt::session_params(); } // a damaged file: start fresh
  }
  read_settings(settings, params.settings);
  *out = new ht_session(std::move(params));
}); }
int ht_session_state(ht_session* s, char** data, int64_t* size) { return protect([&] {
  auto const flags = lt::session_handle::save_dht_state;
  copy_bytes(lt::write_session_params_buf(s->value.session_state(flags), flags), data, size);
}); }
// Stopping waits for the trackers and the disk, at most this long: what is left
// then goes on in the background until the process ends.
constexpr auto SESSION_STOP_LIMIT = std::chrono::seconds(4);
void ht_session_free(ht_session* p) { protect([&] {
  if (!p) return;
  auto proxy = p->value.abort();
  delete p;
  auto stopped = std::make_shared<std::promise<void>>();
  auto done = stopped->get_future();
  std::thread([proxy = std::move(proxy), stopped]() mutable {
    { auto last = std::move(proxy); } // only its destructor joins the session's thread
    stopped->set_value();
  }).detach();
  done.wait_for(SESSION_STOP_LIMIT);
}); }
int ht_settings(ht_session* s, const char* settings) { return protect([&] {
  lt::settings_pack pack;
  read_settings(settings, pack);
  s->value.apply_settings(pack);
}); }
int ht_dht_running(ht_session* s, int32_t* running) { return protect([&] { *running = s->value.is_dht_running(); }); }
int ht_prepare(const char* magnet, const char* path, int seed, int selective,
  const char* resume, int64_t resume_size, int resume_pieces, ht_params** out) { return protect([&] {
  auto p = std::make_unique<ht_params>();
  lt::error_code ec;
  p->value = lt::parse_magnet_uri(magnet, ec);
  if (ec) throw std::runtime_error("invalid_magnet");
  if (resume && resume_size > 0)
    merge_resume(p->value, {resume, std::ptrdiff_t(resume_size)}, resume_pieces != 0);
  p->value.save_path = path;
  p->value.flags |= lt::torrent_flags::paused | lt::torrent_flags::auto_managed;
  if (seed) p->value.flags |= lt::torrent_flags::upload_mode;
  if (selective) p->value.flags |= lt::torrent_flags::default_dont_download;
  p->value.tracker_tiers.resize(p->value.trackers.size(), 0);
  *out = p.release();
}); }
void ht_params_free(ht_params* p) { protect([&] { delete p; }); }
int ht_tracker_count(ht_params* p, int32_t* n) { return protect([&] { *n = int32_t(p->value.trackers.size()); }); }
int ht_tracker_get(ht_params* p, int32_t i, char** url, int32_t* tier) { return protect([&] {
  *tier = p->value.tracker_tiers.at(i); *url = copy_string(p->value.trackers.at(i));
}); }
int ht_tracker_append(ht_params* p, const char* url, int32_t tier) { return protect([&] {
  p->value.trackers.emplace_back(url); p->value.tracker_tiers.push_back(tier);
}); }
int ht_add(ht_session* s, ht_params* p, ht_handle** out) { return protect([&] {
  auto h = std::make_unique<ht_handle>();
  h->value = s->value.add_torrent(p->value);
  *out = h.release();
}); }
void ht_handle_free(ht_handle* h) { protect([&] { delete h; }); }
int ht_equal(ht_handle* a, ht_handle* b, int32_t* equal) { return protect([&] { *equal = a->value == b->value; }); }
int ht_remove(ht_session* s, ht_handle* h, int part) { return protect([&] {
  if (h->value.is_valid()) {
    h->value.pause();
    s->value.remove_torrent(h->value, part ? lt::session::delete_partfile : lt::remove_flags_t{});
  }
}); }
int ht_pause(ht_handle* h) { return protect([&] {
  h->value.pause(); h->value.unset_flags(lt::torrent_flags::auto_managed);
}); }
int ht_resume(ht_handle* h) { return protect([&] {
  h->value.set_flags(lt::torrent_flags::auto_managed); h->value.resume();
}); }
int ht_check(ht_handle* h) { return protect([&] {
  h->value.unset_flags(lt::torrent_flags::auto_managed); h->value.resume();
}); }
int ht_download_mode(ht_handle* h, int selective) { return protect([&] {
  h->value.unset_flags(lt::torrent_flags::upload_mode);
  if (selective) h->value.set_flags(lt::torrent_flags::default_dont_download);
  else h->value.unset_flags(lt::torrent_flags::default_dont_download);
}); }
int ht_add_tracker(ht_handle* h, const char* url) { return protect([&] {
  for (auto const& tracker : h->value.trackers()) if (tracker.url == url) return;
  h->value.add_tracker(lt::announce_entry(url));
}); }
int ht_dht_announce(ht_handle* h) { return protect([&] { h->value.force_dht_announce(); }); }
int ht_get_status(ht_handle* h, ht_status* out) { return protect([&] {
  auto s = h->value.status();
  // the payload's rates: peers always trade a few protocol bytes
  *out = {s.total_wanted, s.total_wanted_done, s.all_time_download, s.progress,
    s.download_payload_rate, s.upload_payload_rate, s.num_peers, s.num_seeds, int32_t(s.state), int32_t(s.has_metadata),
    s.connect_candidates, int32_t(bool(s.errc))};
}); }
int ht_resume_data(ht_handle* h, char** data, int64_t* size) { return protect([&] {
  copy_bytes(lt::write_resume_data_buf(h->value.get_resume_data(lt::torrent_handle::save_info_dict)), data, size);
}); }
int ht_info(ht_handle* h, char** name, int64_t* size, int32_t* count) { return protect([&] {
  auto ti = info(h); *size = ti->total_size(); *count = ti->num_files(); *name = copy_string(ti->name());
}); }
int ht_file(ht_handle* h, int32_t i, char** path, int64_t* size) { return protect([&] {
  auto ti = info(h);
  if (i < 0 || i >= ti->num_files()) throw std::runtime_error("invalid_file_indices");
  auto index = lt::file_index_t(i); *size = ti->files().file_size(index);
  *path = copy_string(ti->files().file_path(index));
}); }
int ht_priorities(ht_handle* h, const uint8_t* p, int32_t count) { return protect([&] {
  std::vector<lt::download_priority_t> priorities;
  for (int32_t i = 0; i < count; ++i) priorities.emplace_back(p[i]);
  h->value.prioritize_files(priorities);
}); }
int ht_priorities_match(ht_handle* h, const uint8_t* p, int32_t count, int32_t* matches) { return protect([&] {
  auto priorities = h->value.get_file_priorities();
  *matches = int32_t(priorities.size()) == count;
  for (int32_t i = 0; *matches && i < count; ++i) *matches = priorities[i] == lt::download_priority_t(p[i]);
}); }
}
