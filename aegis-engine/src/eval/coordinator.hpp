#pragma once
// The coordinator owns the six agents and the opening book, weights their opinions by game
// phase and returns a single score. It is stateless during search (evaluate() is const).
#include <array>
#include <memory>
#include <string>

#include "eval/agent.hpp"
#include "eval/book.hpp"

namespace aegis {

class Coordinator {
 public:
  Coordinator();

  // Score in centipawns from the side to move's point of view.
  Value evaluate(const Position& pos) const;
  // Human readable breakdown, one row per agent (UCI command "eval").
  std::string explain(const Position& pos) const;
  // Same breakdown as one JSON object (UCI command "evaljson"), for tools that read it.
  std::string explain_json(const Position& pos) const;

  // Agent weights in percent (100 = default, 0 = agent switched off).
  void set_weight(int agent, int percent);
  int weight(int agent) const { return weight_[agent]; }
  const Agent& agent(int id) const { return *agents_[id]; }
  static const char* agent_name(int id);

  // Ordering hint for quiet moves: sum of what the agents think of the move.
  int move_bonus(const Position& pos, Move m, bool givesCheck) const;

  Book& book() { return book_; }
  const Book& book() const { return book_; }

 private:
  std::array<std::unique_ptr<Agent>, AGENT_NB> agents_;
  const EndgameAgent* endgame_;
  std::array<int, AGENT_NB> weight_;
  Book book_;
};

}  // namespace aegis
