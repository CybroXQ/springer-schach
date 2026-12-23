#pragma once
#include <atomic>
#include <chrono>
#include <cstdint>
#include <functional>
#include <vector>

#include "core/movegen.hpp"
#include "core/prng.hpp"
#include "eval/coordinator.hpp"
#include "search/strength.hpp"
#include "search/tt.hpp"

namespace aegis {

struct SearchLimits {
  std::int64_t time[2] = {0, 0};  // remaining clock per colour, ms
  std::int64_t inc[2] = {0, 0};   // increment per colour, ms
  int movestogo = 0;
  std::int64_t movetime = 0;      // fixed time for this move, ms
  int depth = 0;
  std::uint64_t nodes = 0;
  bool infinite = false;
  std::vector<Move> searchmoves;  // restrict the root to these moves (empty = all)

  bool uses_clock() const { return !infinite && !movetime && !depth && !nodes && (time[0] || time[1]); }
};

struct SearchInfo {
  int depth = 0;
  int seldepth = 0;
  int multipv = 1;
  Value score = 0;
  bool lowerbound = false, upperbound = false;
  std::uint64_t nodes = 0;
  std::int64_t timeMs = 0;
  int hashfull = 0;
  std::vector<Move> pv;
};

struct Candidate {
  Move move;
  Value score;
};

struct SearchResult {
  Move best = MOVE_NONE;
  Move ponder = MOVE_NONE;
  Value score = 0;
  int depth = 0;
  std::uint64_t nodes = 0;
  std::int64_t timeMs = 0;
  std::vector<Move> pv;
};

class Searcher {
 public:
  using InfoFn = std::function<void(const SearchInfo&)>;

  Searcher(TranspositionTable& tt, const Coordinator& coordinator);

  void set_multipv(int n) { multiPV_ = std::clamp(n, 1, 20); }
  void set_strength(bool limit, int elo) { strength_ = limit ? strength_for_elo(elo) : StrengthParams{}; }
  void set_move_overhead(int ms) { overhead_ = std::max(0, ms); }
  void set_seed(std::uint64_t seed) { rng_ = PRNG(seed); }
  const StrengthParams& strength() const { return strength_; }
  // Draw score from the root side's view: positive = the engine avoids draws (risk taking), negative = accepts them.
  void set_contempt(int cp) { contempt_ = std::clamp(cp, -100, 100); }
  // Ask for at least this many root lines so outside policies (see controls.hpp) have candidates to pick from.
  void set_candidate_lines(int n) { extraLines_ = std::clamp(n, 1, 20); }
  // Root moves of the last search, best first, with the score of each (only the searched lines are valid).
  const std::vector<Candidate>& candidates() const { return candidates_; }

  // Blocking search; run it on its own thread if the caller must stay responsive.
  SearchResult search(const Position& root, const SearchLimits& limits, InfoFn info = nullptr);
  // Call arm() before starting a search (from the thread that will call stop()); stop() then cannot be lost.
  void arm() { stop_.store(false); }
  void stop() { stop_.store(true, std::memory_order_relaxed); }
  void clear();  // forget history heuristics (new game)

  std::uint64_t nodes() const { return nodes_; }

 private:
  struct RootMove {
    Move move;
    Value score = -VALUE_INFINITE;
    Value prevScore = -VALUE_INFINITE;
    int selDepth = 0;
    std::vector<Move> pv;
  };
  struct Stack {
    Move killers[2];
    Move currentMove;
    Value staticEval;
  };

  Value search_node(int depth, Value alpha, Value beta, int ply, bool pvNode, bool allowNull);
  Value qsearch(Value alpha, Value beta, int ply, bool pvNode);
  Value search_root(int depth, Value alpha, Value beta, size_t pvIdx);

  void score_moves(MoveList& ml, Move ttMove, int ply, int depth);
  void update_pv(int ply, Move m);
  void update_history(Color us, Move m, int bonus);
  void check_limits();
  Value draw_score(int ply) const { return (ply & 1) ? Value(contempt_) : Value(-contempt_); }
  std::int64_t elapsed_ms() const;
  void setup_time(const SearchLimits& lim, Color us);
  Move pick_with_strength(int lines);
  void emit(const InfoFn& info, const RootMove& rm, int multipv, int depth, bool lower, bool upper);

  TranspositionTable& tt_;
  const Coordinator& coord_;
  Position pos_;
  SearchLimits limits_;
  StrengthParams strength_;
  PRNG rng_{0x1234567ULL};

  std::atomic<bool> stop_{false};
  std::uint64_t nodes_ = 0;
  int selDepth_ = 0;
  int rootDepth_ = 0;
  int multiPV_ = 1;
  int extraLines_ = 1;
  int contempt_ = 0;
  std::vector<Candidate> candidates_;
  int overhead_ = 30;
  std::chrono::steady_clock::time_point start_;
  std::int64_t optimum_ = 0, maximum_ = 0;
  bool clockBased_ = false;

  std::vector<RootMove> rootMoves_;
  Stack stack_[MAX_PLY + 8];
  Move pvTable_[MAX_PLY + 2][MAX_PLY + 2];
  int pvLen_[MAX_PLY + 2];
  int history_[COLOR_NB][64][64];
  Move counter_[64][64];
  int lmr_[64][64];
};

}  // namespace aegis
