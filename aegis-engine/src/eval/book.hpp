#pragma once
// Opening theory: a small built-in repertoire plus optional user books (text files with one
// line of moves per row, in SAN or long algebraic notation, '#' starts a comment).
#include <cstdint>
#include <string>
#include <unordered_map>
#include <vector>

#include "core/prng.hpp"
#include "core/position.hpp"

namespace aegis {

class Book {
 public:
  Book();  // loads the built-in repertoire

  void clear() { map_.clear(); lines_ = 0; }
  // Adds one line of moves played from the standard start position. Returns the index of the
  // first move that could not be applied, or -1 when the whole line is valid.
  int add_line(const std::vector<std::string>& moves);
  // Returns the number of lines added; unreadable lines are skipped and counted in *bad.
  int load_file(const std::string& path, int* bad = nullptr);
  void load_builtin();

  // Picks a book move for the position (weighted by how many lines use it); MOVE_NONE if unknown.
  Move probe(const Position& pos, PRNG& rng) const;
  bool contains(const Position& pos) const { return map_.count(pos.key()) != 0; }
  int lines() const { return lines_; }
  size_t positions() const { return map_.size(); }
  static const std::vector<std::string>& builtin_lines();

 private:
  struct Entry {
    std::uint16_t move;
    int weight;
  };
  std::unordered_map<Key, std::vector<Entry>> map_;
  int lines_ = 0;
};

}  // namespace aegis
