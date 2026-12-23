#pragma once
// SAN, PGN and FEN helpers.
#include <string>
#include <utility>
#include <vector>

#include "core/movegen.hpp"

namespace aegis {

// Standard algebraic notation for a legal move in the given position, including +/# suffix.
std::string move_to_san(Position& pos, Move m);
// Parses SAN (tolerates x, =, annotations, 0-0, e8Q). Returns MOVE_NONE when no unique legal move matches.
Move san_to_move(Position& pos, const std::string& san);

struct PgnGame {
  std::vector<std::pair<std::string, std::string>> tags;
  std::string startFen = Position::START_FEN;
  bool chess960 = false;
  std::vector<Move> moves;
  std::string result = "*";
  std::string error;  // set when a move in the text could not be applied

  std::string tag(const std::string& key) const;
  void set_tag(const std::string& key, const std::string& value);
};

// Parses all games in a PGN text. Comments, variations, NAGs and move numbers are skipped.
std::vector<PgnGame> parse_pgn(const std::string& text);
std::string write_pgn(const PgnGame& game);

}  // namespace aegis
