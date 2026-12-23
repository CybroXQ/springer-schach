#pragma once
#include <cstdint>

namespace aegis {

// xorshift64*; deterministic, tiny, good enough for hashing keys and move choice.
class PRNG {
 public:
  explicit PRNG(std::uint64_t seed) : s_(seed ? seed : 0x9E3779B97F4A7C15ULL) {}
  std::uint64_t rand64() {
    s_ ^= s_ >> 12;
    s_ ^= s_ << 25;
    s_ ^= s_ >> 27;
    return s_ * 2685821657736338717ULL;
  }
  std::uint64_t sparse() { return rand64() & rand64() & rand64(); }
  // Uniform value in [0, n).
  std::uint64_t below(std::uint64_t n) { return n ? rand64() % n : 0; }
  double unit() { return (rand64() >> 11) * (1.0 / 9007199254740992.0); }

 private:
  std::uint64_t s_;
};

}  // namespace aegis
