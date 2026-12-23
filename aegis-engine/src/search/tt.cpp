#include "search/tt.hpp"

#include <cstring>

namespace aegis {

void TTEntry::save(Key key, Value v, Bound b, int d, Move m, Value ev, std::uint8_t gen) {
  const std::uint16_t k16 = static_cast<std::uint16_t>(key >> 48);
  if (m != MOVE_NONE || k16 != key16) move = m.d;
  const int age = (gen - (genBound & 0xFC)) & 0xFC;
  if (b == BOUND_EXACT || k16 != key16 || d + 4 > depth || age != 0) {
    key16 = k16;
    depth = static_cast<std::uint8_t>(std::clamp(d, 0, 255));
    genBound = static_cast<std::uint8_t>((gen & 0xFC) | b);
    score = static_cast<std::int16_t>(v);
    eval = static_cast<std::int16_t>(ev);
  }
}

void TranspositionTable::resize(std::size_t megabytes) {
  if (megabytes < 1) megabytes = 1;
  std::size_t n = (megabytes << 20) / sizeof(Cluster);
  std::size_t p = 1;
  while (p * 2 <= n) p *= 2;
  clusters_.assign(p, Cluster{});
  mask_ = p - 1;
  clear();
}

void TranspositionTable::clear() {
  std::memset(clusters_.data(), 0, clusters_.size() * sizeof(Cluster));
  generation_ = 0;
}

TTEntry* TranspositionTable::probe(Key key, bool& found) {
  Cluster& c = clusters_[key & mask_];
  const std::uint16_t k16 = static_cast<std::uint16_t>(key >> 48);
  for (TTEntry& e : c.e) {
    if (e.key16 == k16 && e.bound() != BOUND_NONE) {
      found = true;
      return &e;
    }
  }
  TTEntry* replace = &c.e[0];
  auto value = [&](const TTEntry& e) { return int(e.depth) - ((generation_ - (e.genBound & 0xFC)) & 0xFC); };
  for (int i = 1; i < 3; ++i)
    if (value(*replace) > value(c.e[i])) replace = &c.e[i];
  found = false;
  return replace;
}

int TranspositionTable::hashfull() const {
  const std::size_t sample = std::min<std::size_t>(1000, clusters_.size());
  int used = 0;
  for (std::size_t i = 0; i < sample; ++i)
    for (const TTEntry& e : clusters_[i].e)
      if (e.bound() != BOUND_NONE && (e.genBound & 0xFC) == (generation_ & 0xFC)) ++used;
  return static_cast<int>(used * 1000 / (sample * 3));
}

}  // namespace aegis
