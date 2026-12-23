#pragma once
#include <cstdint>
#include <string>

#include "position.hpp"

namespace aegis {

struct ExtMove {
  Move move;
  int score;
};

struct MoveList {
  ExtMove moves[MAX_MOVES];
  int count = 0;

  void add(Move m) { moves[count++] = ExtMove{m, 0}; }
  ExtMove* begin() { return moves; }
  ExtMove* end() { return moves + count; }
  const ExtMove* begin() const { return moves; }
  const ExtMove* end() const { return moves + count; }
  int size() const { return count; }
  bool contains(Move m) const {
    for (int i = 0; i < count; ++i)
      if (moves[i].move == m) return true;
    return false;
  }
};

// All pseudo-legal moves. Castling moves are fully legal; every other move may still leave
// the own king in check and must be filtered with do_move + illegal().
void generate_moves(const Position& pos, MoveList& ml);
// Captures, en passant and promotions to a queen (used by quiescence search).
void generate_captures(const Position& pos, MoveList& ml);
// Strictly legal moves (generates pseudo-legal moves and filters them).
void generate_legal(Position& pos, MoveList& ml);

std::uint64_t perft(Position& pos, int depth);
// Parse a long algebraic move ("e2e4", "e7e8q", castling as "e1g1" or "e1h1" in Chess960).
Move move_from_uci(Position& pos, const std::string& s);

}  // namespace aegis
