#pragma once
// Evaluation is split into specialised "agents". Each agent is an independent, separately
// testable module that scores one aspect of a position; the Coordinator combines them.
// These are not language-model agents: they are plain C++ evaluators.

#include "core/position.hpp"

namespace aegis {

struct EvalTerms {
  int mg = 0;
  int eg = 0;
  EvalTerms& operator+=(const EvalTerms& o) {
    mg += o.mg;
    eg += o.eg;
    return *this;
  }
  EvalTerms& operator-=(const EvalTerms& o) {
    mg -= o.mg;
    eg -= o.eg;
    return *this;
  }
};

constexpr int PieceValueMg[PIECE_TYPE_NB] = {0, 82, 337, 365, 477, 1025, 0};
constexpr int PieceValueEg[PIECE_TYPE_NB] = {0, 94, 281, 297, 512, 936, 0};
constexpr int MAX_PHASE = 24;

// Data computed once per evaluation and shared by all agents.
struct EvalContext {
  explicit EvalContext(const Position& p);

  const Position& pos;
  Bitboard attackedBy[COLOR_NB][PIECE_TYPE_NB];  // index 0 = every attack of that colour
  Bitboard kingZone[COLOR_NB];
  int phase;                 // 0 = bare endgame .. 24 = full middlegame
  int nonPawnMaterial[COLOR_NB];
  int pawnCount[COLOR_NB];
};

enum AgentId { TACTICAL, POSITIONAL, DEFENSIVE, ENDGAME, OPENING, STRATEGIC, AGENT_NB };

class Agent {
 public:
  virtual ~Agent() = default;
  virtual const char* name() const = 0;

  // Score from White's point of view (white minus black).
  EvalTerms evaluate(const EvalContext& ctx) const {
    EvalTerms w = side(ctx, WHITE), b = side(ctx, BLACK);
    return {w.mg - b.mg, w.eg - b.eg};
  }

  // Optional hint for move ordering in the search (centipawn-like, only used to sort quiet moves).
  virtual int move_bonus(const Position&, Move, bool /*givesCheck*/) const { return 0; }

 protected:
  virtual EvalTerms side(const EvalContext& ctx, Color c) const = 0;
};

class TacticalAgent : public Agent {
 public:
  const char* name() const override { return "tactical"; }
  int move_bonus(const Position& pos, Move m, bool givesCheck) const override;

 protected:
  EvalTerms side(const EvalContext& ctx, Color c) const override;
};

class PositionalAgent : public Agent {
 public:
  const char* name() const override { return "positional"; }

 protected:
  EvalTerms side(const EvalContext& ctx, Color c) const override;
};

class DefensiveAgent : public Agent {
 public:
  const char* name() const override { return "defensive"; }

 protected:
  EvalTerms side(const EvalContext& ctx, Color c) const override;
};

class EndgameAgent : public Agent {
 public:
  const char* name() const override { return "endgame"; }
  int move_bonus(const Position& pos, Move m, bool givesCheck) const override;
  // Multiplier for the endgame score in 1/64: 0 = dead draw, 64 = no change.
  int scale_factor(const EvalContext& ctx, int egScore) const;

 protected:
  EvalTerms side(const EvalContext& ctx, Color c) const override;
};

class OpeningAgent : public Agent {
 public:
  const char* name() const override { return "opening"; }
  int move_bonus(const Position& pos, Move m, bool givesCheck) const override;

 protected:
  EvalTerms side(const EvalContext& ctx, Color c) const override;
};

class StrategicAgent : public Agent {
 public:
  const char* name() const override { return "strategic"; }

 protected:
  EvalTerms side(const EvalContext& ctx, Color c) const override;
};

}  // namespace aegis
