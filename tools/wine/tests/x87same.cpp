/* The x87 functions of FEX that calculate with integers (X87Fast.h) must give every bit and every flag that the
 * 128-bit ones (Cephes) give. This runs both in one macOS program, without Wine, on random and awkward arguments in
 * all four rounding modes. It also measures the distance between the two values before they are rounded, which has to
 * stay below the 2^-80 that X87Fast.h states: random arguments hardly ever show a value just outside its margin.
 *
 * x87same [seconds for each instruction] [threads] [seed]
 *
 * test-x87.sh builds it, also with mistakes that it has to find.
 */
#define X87FAST_TEST_VALUES
#include "Common/SoftFloat.h"
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cmath>
#include <algorithm>
#include <time.h>
#include <vector>
#include <thread>
#include <mutex>
#include <atomic>
#include <bit>
using u128 = unsigned __int128;
struct Reg { uint64_t Sig; uint16_t Se; };

static X80SoftFloat In(const Reg& r) { X80SoftFloat x; x.Significand = r.Sig; x.Top.Raw = r.Se; return x; }
static bool Infinite(const Reg& r) { return (r.Se & 0x7FFF) == 0x7FFF && r.Sig == 1ULL << 63; }

__attribute__((noinline)) static void Run(bool fast, int op, int rounding, const Reg& a, const Reg& b, Reg* out, unsigned* flags) {
  softfloat_state s {};
  s.detectTininess = softfloat_tininess_afterRounding;
  s.roundingMode = rounding;
  s.roundingPrecision = 80;
  X80SoftFloat x = In(a), y = In(b), r;
  if (op < 3 && Infinite(a)) fast = true; // an invalid operation, answered before either calculation
  switch (op) {
  case 0: r = fast ? X80SoftFloat::FSIN(&s, x) : X80SoftFloat::FSINExact(&s, x); break;
  case 1: r = fast ? X80SoftFloat::FCOS(&s, x) : X80SoftFloat::FCOSExact(&s, x); break;
  case 2: r = fast ? X80SoftFloat::FTAN(&s, x) : X80SoftFloat::FTANExact(&s, x); break;
  case 3: r = fast ? X80SoftFloat::FATAN(&s, x, y) : X80SoftFloat::FATANExact(&s, x, y); break;
  case 4: r = fast ? X80SoftFloat::F2XM1(&s, x) : X80SoftFloat::F2XM1Exact(&s, x); break;
  case 6: x = extF80_add(&s, x, X80SoftFloat(0, 0x3FFF, 1ULL << 63)); [[fallthrough]];
  case 5: r = fast ? X80SoftFloat::FYL2X(&s, x, y) : X80SoftFloat::FYL2XExact(&s, x, y); break;
  case 7: r = fast ? X80SoftFloat::FSCALE(&s, x, y) : X80SoftFloat::FSCALEExact(&s, x, y); break;
  }
#ifdef WRONG_BIT
  if (fast && (a.Sig * 0x9E3779B97F4A7C15ULL) >> 46 == 1) r.Significand ^= 1;
#endif
  out->Sig = r.Significand; out->Se = r.Top.Raw; *flags = s.exceptionFlags;
}
static void Old(int op, int rc, const Reg& a, const Reg& b, Reg* o, unsigned* f) { Run(false, op, rc, a, b, o, f); }
static void New(int op, int rc, const Reg& a, const Reg& b, Reg* o, unsigned* f) { Run(true, op, rc, a, b, o, f); }

// The values before they are rounded: of X87Fast.h with and without its margin, and of Cephes.
static bool Fast(int op, const Reg& a, const Reg& b, bool margin, uint64_t v[2]) {
  using namespace FEXCore::X87Fast;
  float128_t f; bool ok = false;
  IgnoreMargin = !margin;
  switch (op) {
  case 0: ok = Sin(a.Sig, a.Se, &f); break;
  case 1: ok = Cos(a.Sig, a.Se, &f); break;
  case 2: ok = Tan(a.Sig, a.Se, &f); break;
  case 3: ok = Atan2(a.Sig, a.Se, b.Sig, b.Se, &f); break;
  case 4: ok = Exp2Minus1(a.Sig, a.Se, &f); break;
  case 5: ok = YLog2X(a.Sig, a.Se, b.Sig, b.Se, &f); break;
  }
  IgnoreMargin = false;
  if (ok) { v[0] = f.v[0]; v[1] = f.v[1]; }
  return ok;
}
static bool Raw(int op, const Reg& a, const Reg& b, uint64_t v[2]) { return Fast(op, a, b, false, v); }
static bool Accepts(int op, const Reg& a, const Reg& b) { uint64_t v[2]; return Fast(op, a, b, true, v); }
static bool Cephes(int op, const Reg& a, const Reg& b, uint64_t v[2]) {
  softfloat_state s {}; float128_t r; const float128_t x = In(a).ToFMax(&s), y = In(b).ToFMax(&s);
  using namespace FEXCore::cephes_128bit;
  switch (op) {
  case 0: r = sinl(x); break;
  case 1: r = cosl(x); break;
  case 2: r = tanl(x); break;
  case 3: r = atan2l(x, y); break;
  case 4: r = f128_sub(&s, exp2l(x), float128_t {{0, 0x3fff000000000000ULL}}); break;
  default: r = f128_mul(&s, y, log2l(x)); break;
  }
  v[0] = r.v[0]; v[1] = r.v[1]; return true;
}

static const char* Names[8] = {"fsin", "fcos", "fptan", "fpatan", "f2xm1", "fyl2x", "fyl2xp1", "fscale"};
struct Rng { uint64_t s; uint64_t operator()() { s += 0x9E3779B97F4A7C15ULL; uint64_t z = s; z = (z ^ z >> 30) * 0xBF58476D1CE4E5B9ULL; z = (z ^ z >> 27) * 0x94D049BB133111EBULL; return z ^ z >> 31; } };
static double Now() { timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec * 1e-9; }
static Reg FromDouble(double d) {
  uint64_t b = std::bit_cast<uint64_t>(d); int e = b >> 52 & 0x7FF; uint64_t f = b << 12 >> 1;
  if (!e) return {0, uint16_t(b >> 63 << 15)};
  return {f | 1ULL << 63, uint16_t(b >> 63 << 15 | (e - 1023 + 16383))};
}
static uint64_t Mantissa(Rng& r) {
  uint64_t m = r();
  switch (r() % 8) {
  case 0: m &= ~0ULL << (r() % 64); break;            // few bits
  case 1: m |= ~0ULL >> (r() % 64); break;            // many ones at the end
  case 2: m = r() % 16; break;                        // just above a power of two
  case 3: m = ~(r() % 16); break;                     // just below one
  case 4: m &= ~0ULL << 11; break;                    // a double
  case 5: m &= ~0ULL << 40; break;                    // a float
  }
  return m | 1ULL << 63;
}
static Reg Value(Rng& r, int lo, int hi, bool sign = true) {
  int e = lo + int(r() % unsigned(hi - lo + 1));
  return {Mantissa(r), uint16_t((sign ? (r() & 1) << 15 : 0) | (e + 16383))};
}
static Reg Special(Rng& r) {
  static const Reg s[] = {{0, 0}, {1ULL << 63, 0x3FFF}, {1ULL << 63, 0x7FFF}, {3ULL << 62, 0x7FFF}, {(2ULL << 62) | 5, 0x7FFF}, {1, 0}, {~0ULL, 0x7FFE}, {1ULL << 63, 1},
    {1ULL << 63, 0}, {5, 0x4000}, {~0ULL, 0x3FFE}, {1ULL << 63, 0x3FFE}, {1ULL << 63, 0x4000}, {0xC90FDAA22168C235ULL, 0x3FFF}, {0xC90FDAA22168C235ULL, 0x3FFE}, {0xC90FDAA22168C235ULL, 0x4000}};
  Reg x = s[r() % (sizeof s / sizeof *s)]; x.Se ^= (r() & 1) << 15; return x;
}
// The usual range of each instruction three times out of four, else everything.
static void Input(int op, Rng& r, Reg* a, Reg* b) {
  unsigned k = r() % 64; bool wide = k >= 48;
  *b = {0, 0};
  switch (op) {
  case 0: case 1: case 2:
    *a = wide ? Value(r, -70, 63) : Value(r, -8, 12);
    if (k < 8) { // close to a multiple of pi/2
      double n = double(r() % (k < 4 ? 64 : 1u << 30));
      unsigned __int128 pi = (unsigned __int128)0xC90FDAA22168C234ULL << 64 | 0xC4C6628B80DC1CD1ULL; uint64_t N = uint64_t(n) + 1;
      u128 p = (pi >> 32) * N; int z = 0; while (!(p >> 127)) { p <<= 1; ++z; }
      *a = {uint64_t(p >> 64) + (r() % 9) - 4, uint16_t((r() & 1) << 15 | (16383 + 32 - z))}; if (!(a->Sig >> 63)) a->Sig = 1ULL << 63;
    }
    break;
  case 3: { *a = wide ? Value(r, -16382, 16383) : Value(r, -20, 20); *b = wide ? Value(r, -16382, 16383) : Value(r, -20, 20);
    if (k < 16) { *b = *a; b->Sig = Mantissa(r); b->Se += (r() % 9) - 4; } } break;
  case 4: *a = wide ? Value(r, -70, 1) : Value(r, -8, -1); break;
  case 5: *a = wide ? Value(r, -16382, 16383) : Value(r, -20, 20, false); *b = wide ? Value(r, -16382, 16383) : Value(r, -20, 20);
    if (k < 8) { *a = {1ULL << 63 | r() >> (r() % 60 + 4), 0x3FFF}; } else if (k < 16) { *a = {~(r() >> (r() % 60 + 4)), 0x3FFE}; } break;
  case 6: *a = wide ? Value(r, -70, 2) : Value(r, -10, -2); *b = Value(r, -20, 20); break;
  case 7: *a = Value(r, -16382, 16383); *b = wide ? Value(r, -5, 20) : Value(r, -2, 14); break;
  }
  if (r() % 256 == 0) *a = Special(r);
  if ((op == 3 || op >= 5) && r() % 256 == 0) *b = Special(r);
}
int main(int argc, char** argv) {
  double seconds = argc > 1 ? atof(argv[1]) : 10; int threads = argc > 2 ? atoi(argv[2]) : 6; uint64_t seed = argc > 3 ? strtoull(argv[3], 0, 0) : 1;
  std::mutex lock; std::atomic<int> bad {0}; int failed = 0;
  for (int op = 0; op < 8; ++op) {
    std::atomic<uint64_t> count {0}, wrong {0}, refused {0}, asked {0}; double worst = -1e9; Reg wa {}, wb {};
    std::vector<std::thread> t;
    for (int i = 0; i < threads; ++i) t.emplace_back([&, i] {
      Rng r {seed * 1000003 + op * 101 + i * 7919}; double end = Now() + seconds; double w = -1e9; Reg la {}, lb {}; uint64_t n = 0, f = 0, q = 0, m = 0;
      do for (int j = 0; j < 2000; ++j) {
        Reg a, b; Input(op, r, &a, &b); ++n;
        for (int rc = 0; rc < 4; ++rc) {
          Reg x, y; unsigned fx, fy; Old(op, rc, a, b, &x, &fx); New(op, rc, a, b, &y, &fy);
          if (x.Sig != y.Sig || x.Se != y.Se || fx != fy) { ++m; if (bad++ < 12) { std::lock_guard g(lock);
            printf("  wrong: %s rc %d of %04x_%016llx, %04x_%016llx: %04x_%016llx flags %x, should be %04x_%016llx flags %x\n", Names[op], rc, a.Se, a.Sig, b.Se, b.Sig, y.Se, y.Sig, fy, x.Se, x.Sig, fx); } }
        }
        if (op < 6) {
          uint64_t v[2], c[2];
          if (Raw(op, a, b, v)) { ++q; f += !Accepts(op, a, b);
            if (Cephes(op, a, b, c) && (c[1] << 1 >> 49) != 0) {
              u128 p = (u128)v[1] << 64 | v[0], o = (u128)c[1] << 64 | c[0]; u128 d = p > o ? p - o : o - p;
              double l = d ? std::log2(double(d)) - 112 : -200; if (l > w) { w = l; la = a; lb = b; } } } }
      } while (Now() < end);
      std::lock_guard g(lock); count += n; wrong += m; refused += f; asked += q; if (w > worst) { worst = w; wa = la; wb = lb; }
    });
    for (auto& x : t) x.join();
    printf("%-8s %11llu inputs in 4 rounding modes, %llu wrong", Names[op], (unsigned long long)count, (unsigned long long)wrong);
    if (op < 6) printf("; largest relative difference 2^%.1f (at %04x_%016llx, %04x_%016llx); refused by the margin 1 in %.0f", worst, wa.Se, wa.Sig, wb.Se, wb.Sig, double(asked) / double(refused ? refused.load() : 1));
    printf("\n"); fflush(stdout); failed |= wrong != 0;
    if (op < 6 && worst > -80) { printf("%s: the difference is above the stated bound\n", Names[op]); failed = 1; }
  }
  // Time, with the usual arguments of programs.
  for (int op = 0; op < 8; ++op) {
    Rng r {42}; std::vector<Reg> a, b;
    for (int i = 0; i < 4096; ++i) { double u = double(r() >> 11) / 9007199254740992.0, w = double(r() >> 11) / 9007199254740992.0;
      double x, y = 0; switch (op) { case 0: case 1: case 2: x = u * 12.6 - 6.3; break; case 3: x = u * 2 - 1; y = w * 2 - 1; break; case 4: x = u * 2 - 1; break; case 5: x = u * 100 + .001; y = w * 10; break; case 6: x = u * .5 - .25; y = w * 10; break; default: x = u; y = std::floor(w * 40 - 20); }
      a.push_back(FromDouble(x)); b.push_back(FromDouble(y)); }
    double ns[2]; for (int side = 0; side < 2; ++side) { double best = 1e9; for (int k = 0; k < 7; ++k) { double s = Now(); for (int i = 0; i < 4096; ++i) { Reg o; unsigned f; (side ? New : Old)(op, 0, a[i], b[i], &o, &f); } best = std::min(best, Now() - s); } ns[side] = best / 4096 * 1e9; }
    printf("%-8s %7.1f ns before, %6.1f ns now\n", Names[op], ns[0], ns[1]);
  }
  puts(failed ? "FAILED" : "all equal"); return failed;
}
