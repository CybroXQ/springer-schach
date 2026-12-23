#pragma once
// Play controls that sit on top of the search. Nothing in here changes how the engine searches or
// evaluates: it only configures it (agent weights, depth/time caps, draw contempt) and, for offline
// training, may replace the finished search's move by another LEGAL candidate that the search itself
// produced. Every replaced move is logged so a test can see exactly what happened.
#include <cstdint>
#include <string>
#include <vector>

#include "core/position.hpp"
#include "core/prng.hpp"
#include "eval/agent.hpp"
#include "search/search.hpp"
#include "search/strength.hpp"

namespace aegis {

enum PhaseBit { PHASE_OPENING = 1, PHASE_MIDDLEGAME = 2, PHASE_ENDGAME = 4, PHASE_ALL = 7 };

// 0 opening, 1 middlegame, 2 endgame (by move number and remaining non-pawn material).
int game_phase(const Position& pos);

struct MistakeConfig {
  bool enabled = false;
  int budget = 3;        // deliberate inaccuracies allowed per game; 0 = unlimited
  int minLoss = 20;      // a deliberate inaccuracy costs at least this many centipawns ...
  int maxLoss = 120;     // ... and at most this many (relative to the best line)
  int frequency = 25;    // percent chance at an eligible position
  int phases = PHASE_ALL;
  int minPly = 10;       // never inside the first plies of the game
  int evalWindow = 300;  // only when the best line is within +-this (do not throw away won or lost games)
  bool allowInCheck = false;
};

struct MistakeRecord {
  int ply = 0;
  Move best, played;
  int loss = 0;
  int phase = 0;
};

class MistakePolicy {
 public:
  void configure(const MistakeConfig& c) { cfg_ = c; }
  const MistakeConfig& config() const { return cfg_; }
  void new_game(std::uint64_t seed);
  // `best` is what the search wants to play; `cands` are its root lines, best first. Returns `best`
  // or a deliberately weaker legal candidate.
  Move choose(const Position& pos, Move best, const std::vector<Candidate>& cands);
  int used() const { return static_cast<int>(log_.size()); }
  const std::vector<MistakeRecord>& log() const { return log_; }

 private:
  MistakeConfig cfg_;
  PRNG rng_{0xABCDEFULL};
  std::vector<MistakeRecord> log_;
};

struct PlayConfig {
  std::string style = "Strong";
  int minElo = ELO_MIN;
  int maxElo = ELO_MAX;
  int targetElo = ELO_MAX;
  bool limitStrength = false;
  int tacticalAccuracy = 100;    // percent: scales the Tactical and Defensive agents
  int positionalAccuracy = 100;  // percent: scales the Positional and Strategic agents
  int depthLimit = 0;            // 0 = none; caps every non-infinite search
  int thinkTimeMs = 0;           // 0 = use the clock / go parameters; else per-move cap
  int risk = 0;                  // -100 (take draws) .. +100 (avoid draws, complicate)
  MistakeConfig mistakes;

  int effective_elo() const;
};

const std::vector<std::string>& style_names();
// Applies a named preset ("Strong", "Balanced", "Casual", "Experimental", "Reduced"). False if unknown.
bool apply_style(PlayConfig& cfg, const std::string& name);
int contempt_for_risk(int risk);
// Final agent weight in percent: the user's own weight scaled by the accuracy knobs.
int effective_weight(const PlayConfig& cfg, int agent, int userWeight);

}  // namespace aegis
