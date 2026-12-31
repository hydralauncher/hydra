#include "bridge.h"
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <initializer_list>

constexpr int OWNERSHIP_TEST_ITERATIONS = 10;

static void require(bool ok) {
  if (!ok) { auto e = ht_error(); std::fprintf(stderr, "Bridge test failed: %s\n", e ? e : "unknown"); ht_string_free(e); std::exit(1); }
}
int main() {
  for (int iteration = 0; iteration < OWNERSHIP_TEST_ITERATIONS; ++iteration) {
    ht_session* session = nullptr;
    auto const settings = "listen_interfaces=127.0.0.1:0\nenable_dht=0\nenable_upnp=0\nenable_natpmp=0\nenable_lsd=0\nconnections_limit=50";
    require(ht_session_new("no_such_setting=1", nullptr, 0, &session) != 0);
    require(ht_session_new("connections_limit=many", nullptr, 0, &session) != 0);
    require(ht_session_new(settings, nullptr, 0, &session) == 0);
    require(ht_settings(session, "download_rate_limit=1000\nuser_agent=a=b, c") == 0);
    require(ht_settings(session, "download_rate_limit") != 0);
    int32_t dht = 1;
    require(ht_dht_running(session, &dht) == 0 && dht == 0);
    char* state = nullptr; int64_t state_size = 0;
    require(ht_session_state(session, &state, &state_size) == 0); require(state_size > 0);
    ht_session* restored = nullptr;
    require(ht_session_new(settings, state, state_size, &restored) == 0); ht_session_free(restored);
    require(ht_session_new(settings, "damaged", 7, &restored) == 0); ht_session_free(restored);
    ht_data_free(state);
    ht_params* params = nullptr;
    require(ht_prepare("invalid", ".", 0, 0, nullptr, 0, 0, &params) != 0);
    auto error = ht_error(); require(error && std::strcmp(error, "invalid_magnet") == 0); ht_string_free(error);
    require(ht_prepare("magnet:?xt=urn:btih:0000000000000000000000000000000000000001", ".", 1, 1, nullptr, 0, 0, &params) == 0);
    require(ht_tracker_append(params, "http://127.0.0.1:1/announce", 3) == 0);
    char* url = nullptr; int32_t tier = -1;
    require(ht_tracker_get(params, 0, &url, &tier) == 0);
    require(tier == 3 && std::strcmp(url, "http://127.0.0.1:1/announce") == 0); ht_string_free(url);
    ht_handle* handle = nullptr;
    require(ht_add(session, params, &handle) == 0);
    ht_params_free(params);
    ht_status status{}; require(ht_get_status(handle, &status) == 0); require(status.metadata == 0); require(status.error == 0);
    require(ht_check(handle) == 0);
    char* resume = nullptr; int64_t resume_size = 0;
    require(ht_resume_data(handle, &resume, &resume_size) == 0); require(resume_size > 0);
    for (auto magnet : {"magnet:?xt=urn:btih:0000000000000000000000000000000000000001", "magnet:?xt=urn:btih:0000000000000000000000000000000000000002"}) {
      require(ht_prepare(magnet, ".", 0, 0, resume, resume_size, 1, &params) == 0); ht_params_free(params);
    }
    require(ht_prepare("magnet:?xt=urn:btih:0000000000000000000000000000000000000001", ".", 0, 0, "damaged", 7, 1, &params) == 0); ht_params_free(params);
    ht_data_free(resume);
    require(ht_remove(session, handle, 1) == 0);
    ht_handle_free(handle); ht_session_free(session);
  }
}
