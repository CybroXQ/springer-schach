#pragma once
#include <cstddef>
#include <cstdint>
#include <vector>

#include "core/types.hpp"

namespace aegis {

enum Bound : std::uint8_t { BOUND_NONE = 0, BOUND_UPPER = 1, BOUND_LOWER = 2, BOUND_EXACT = 3 };

struct TTEntry {
  std::uint16_t key16;
  std::uint16_t move;
  std::int16_t score;
  std::int16_t eval;
  std::uint8_t depth;
  std::uint8_t genBound;  // generation (upper 6 bits) | bound (lower 2 bits)

  Bound bound() const { return Bound(genBound & 3); }
  void save(Key key, Value v, Bound b, int d, Move m, Value ev, std::uint8_t gen);
};

// Clustered hash table: 3 entries per 32 bytes, always-replace-oldest-or-shallowest policy.
class TranspositionTable {
 public:
  TranspositionTable() { resize(16); }
  void resize(std::size_t megabytes);
  void clear();
  void new_search() { generation_ = static_cast<std::uint8_t>(generation_ + 4); }
  TTEntry* probe(Key key, bool& found);
  std::uint8_t generation() const { return generation_; }
  int hashfull() const;  // permille of entries used by the current search
  std::size_t size_mb() const { return clusters_.size() * sizeof(Cluster) >> 20; }

 private:
  struct Cluster {
    TTEntry e[3];
    char pad[2];
  };
  std::vector<Cluster> clusters_;
  std::size_t mask_ = 0;
  std::uint8_t generation_ = 0;
};

}  // namespace aegis
