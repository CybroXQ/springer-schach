#pragma once
// Static pattern detector: names the tactical and positional features present in a position.
// It reads the board only (no search), so every tag can be checked by looking at the position.
#include <string>
#include <vector>

#include "core/position.hpp"

namespace aegis {

struct Pattern {
  char side;             // 'w' or 'b': the side that owns / benefits from the feature
  const char* category;  // "tactical" or "positional"
  const char* name;
  std::string squares;   // e.g. "d4" or "e5>c6,g6" (attacker > targets)
};

std::vector<Pattern> detect_patterns(const Position& pos);
std::string patterns_json(const Position& pos);
std::string square_name(Square s);

}  // namespace aegis
