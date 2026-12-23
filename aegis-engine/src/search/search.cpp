#include "search/search.hpp"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <thread>

namespace aegis {

namespace {

Value value_to_tt(Value v, int ply) {
  if (v >= VALUE_MATE_IN_MAX_PLY) return v + ply;
  if (v <= -VALUE_MATE_IN_MAX_PLY) return v - ply;
  return v;
}
Value value_from_tt(Value v, int ply) {
  if (v >= VALUE_MATE_IN_MAX_PLY) return v - ply;
  if (v <= -VALUE_MATE_IN_MAX_PLY) return v + ply;
  return v;
}

constexpr int ScoreTT = 1 << 24;
constexpr int ScoreGoodCapture = 1 << 22;
constexpr int ScoreKiller1 = 900000;
constexpr int ScoreKiller2 = 800000;
constexpr int ScoreCounter = 700000;

}  // namespace

Searcher::Searcher(TranspositionTable& tt, const Coordinator& coordinator) : tt_(tt), coord_(coordinator) {
  for (int d = 0; d < 64; ++d)
    for (int m = 0; m < 64; ++m)
      lmr_[d][m] = (d == 0 || m == 0) ? 0 : static_cast<int>(0.75 + std::log(double(d)) * std::log(double(m)) / 2.25);
  clear();
}

void Searcher::clear() {
  std::memset(history_, 0, sizeof(history_));
  for (auto& row : counter_)
    for (Move& m : row) m = MOVE_NONE;
  for (Stack& s : stack_) {
    s.killers[0] = s.killers[1] = MOVE_NONE;
    s.currentMove = MOVE_NONE;
    s.staticEval = VALUE_NONE;
  }
}

std::int64_t Searcher::elapsed_ms() const {
  return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - start_).count();
}

void Searcher::setup_time(const SearchLimits& lim, Color us) {
  optimum_ = maximum_ = 0;
  clockBased_ = false;
  if (lim.infinite) return;
  if (lim.movetime > 0) {
    optimum_ = maximum_ = std::max<std::int64_t>(1, lim.movetime - overhead_);
    return;
  }
  if (lim.time[us] > 0) {
    clockBased_ = true;
    const std::int64_t t = std::max<std::int64_t>(1, lim.time[us] - overhead_);
    const int mtg = lim.movestogo > 0 ? std::min(lim.movestogo, 50) : 40;
    optimum_ = std::min<std::int64_t>(t * 9 / 10, t / mtg + lim.inc[us] * 3 / 4);
    maximum_ = std::min<std::int64_t>(t * 8 / 10, optimum_ * 4);
    optimum_ = std::max<std::int64_t>(optimum_, 1);
    maximum_ = std::max<std::int64_t>(maximum_, optimum_);
  }
}

void Searcher::check_limits() {
  if (rootDepth_ <= 1) return;  // always finish the first iteration so a move exists
  if ((nodes_ & 1023) != 0) return;
  if (limits_.nodes && nodes_ >= limits_.nodes) stop_.store(true, std::memory_order_relaxed);
  if (maximum_ && elapsed_ms() >= maximum_) stop_.store(true, std::memory_order_relaxed);
}

void Searcher::update_pv(int ply, Move m) {
  pvTable_[ply][ply] = m;
  for (int j = ply + 1; j < pvLen_[ply + 1]; ++j) pvTable_[ply][j] = pvTable_[ply + 1][j];
  pvLen_[ply] = std::max(pvLen_[ply + 1], ply + 1);
}

void Searcher::update_history(Color us, Move m, int bonus) {
  int& h = history_[us][m.from()][m.to()];
  h += bonus - h * std::abs(bonus) / 16384;
}

void Searcher::score_moves(MoveList& ml, Move ttMove, int ply, int depth) {
  const Position& pos = pos_;
  const Color us = pos.side_to_move();
  const Move prev = ply > 0 ? stack_[ply - 1].currentMove : MOVE_NONE;
  const Move counter = (prev != MOVE_NONE) ? counter_[prev.from()][prev.to()] : MOVE_NONE;
  for (ExtMove& em : ml) {
    const Move m = em.move;
    if (m == ttMove) {
      em.score = ScoreTT;
    } else if (pos.is_capture(m) || m.type() == PROMOTION) {
      const PieceType victim = m.type() == EN_PASSANT ? PAWN : type_of(pos.piece_on(m.to()));
      const PieceType attacker = type_of(pos.piece_on(m.from()));
      int s = SeeValue[victim] * 8 - attacker;
      if (m.type() == PROMOTION) s += SeeValue[m.promo()] * 4;
      em.score = (pos.see_ge(m, 0) ? ScoreGoodCapture : -ScoreGoodCapture) + s;
    } else if (m == stack_[ply].killers[0]) {
      em.score = ScoreKiller1;
    } else if (m == stack_[ply].killers[1]) {
      em.score = ScoreKiller2;
    } else if (m == counter) {
      em.score = ScoreCounter;
    } else {
      int s = history_[us][m.from()][m.to()];
      if (depth >= 3) s += coord_.move_bonus(pos, m, false);
      em.score = s;
    }
  }
}

Value Searcher::qsearch(Value alpha, Value beta, int ply, bool pvNode) {
  Position& pos = pos_;
  pvLen_[ply] = ply;
  if (stop_.load(std::memory_order_relaxed)) return VALUE_ZERO;
  ++nodes_;
  selDepth_ = std::max(selDepth_, ply);
  check_limits();

  if (pos.is_draw(ply)) return draw_score(ply);
  const bool inCheck = pos.in_check();
  if (ply >= MAX_PLY - 1) return inCheck ? draw_score(ply) : coord_.evaluate(pos);

  const Key key = pos.key();
  bool ttHit;
  TTEntry* tte = tt_.probe(key, ttHit);
  const Value ttValue = ttHit ? value_from_tt(tte->score, ply) : VALUE_NONE;
  Move ttMove = ttHit ? Move(tte->move) : MOVE_NONE;
  if (!pvNode && ttHit && ttValue != VALUE_NONE &&
      (tte->bound() == BOUND_EXACT || (tte->bound() == BOUND_LOWER && ttValue >= beta) ||
       (tte->bound() == BOUND_UPPER && ttValue <= alpha)))
    return ttValue;

  const Value origAlpha = alpha;
  Value best, staticEval;
  if (inCheck) {
    best = -VALUE_INFINITE;
    staticEval = VALUE_NONE;
  } else {
    staticEval = (ttHit && tte->eval != VALUE_NONE) ? Value(tte->eval) : coord_.evaluate(pos);
    best = staticEval;
    if (best >= beta) {
      if (!ttHit) tte->save(key, value_to_tt(best, ply), BOUND_LOWER, 0, MOVE_NONE, staticEval, tt_.generation());
      return best;
    }
    if (best > alpha) alpha = best;
  }

  MoveList ml;
  if (inCheck) generate_moves(pos, ml);
  else generate_captures(pos, ml);
  if (ttMove != MOVE_NONE && !ml.contains(ttMove)) ttMove = MOVE_NONE;
  for (ExtMove& em : ml) {
    const Move m = em.move;
    if (m == ttMove) {
      em.score = ScoreTT;
    } else if (pos.is_capture(m) || m.type() == PROMOTION) {
      const PieceType victim = m.type() == EN_PASSANT ? PAWN : type_of(pos.piece_on(m.to()));
      em.score = SeeValue[victim] * 8 - type_of(pos.piece_on(m.from())) + (m.type() == PROMOTION ? 4000 : 0);
    } else {
      em.score = 0;
    }
  }

  Move bestMove = MOVE_NONE;
  int moveCount = 0;
  for (int i = 0; i < ml.count; ++i) {
    int bi = i;
    for (int j = i + 1; j < ml.count; ++j)
      if (ml.moves[j].score > ml.moves[bi].score) bi = j;
    std::swap(ml.moves[i], ml.moves[bi]);
    const Move m = ml.moves[i].move;

    if (!inCheck && m.type() != PROMOTION) {
      const PieceType victim = m.type() == EN_PASSANT ? PAWN : type_of(pos.piece_on(m.to()));
      if (staticEval + SeeValue[victim] + 200 <= alpha) continue;  // delta pruning
      if (!pos.see_ge(m, 0)) continue;
    }

    pos.do_move(m);
    if (pos.illegal()) {
      pos.undo_move(m);
      continue;
    }
    ++moveCount;
    stack_[ply].currentMove = m;
    const Value v = -qsearch(-beta, -alpha, ply + 1, pvNode);
    pos.undo_move(m);
    if (stop_.load(std::memory_order_relaxed)) return VALUE_ZERO;

    if (v > best) {
      best = v;
      if (v > alpha) {
        bestMove = m;
        if (pvNode) update_pv(ply, m);
        if (v >= beta) break;
        alpha = v;
      }
    }
  }

  if (inCheck && moveCount == 0) return mated_in(ply);

  const Bound bound = best >= beta ? BOUND_LOWER : (pvNode && best > origAlpha ? BOUND_EXACT : BOUND_UPPER);
  tte->save(key, value_to_tt(best, ply), bound, 0, bestMove, staticEval, tt_.generation());
  return best;
}

Value Searcher::search_node(int depth, Value alpha, Value beta, int ply, bool pvNode, bool allowNull) {
  Position& pos = pos_;
  pvLen_[ply] = ply;
  if (depth <= 0) return qsearch(alpha, beta, ply, pvNode);
  if (stop_.load(std::memory_order_relaxed)) return VALUE_ZERO;
  ++nodes_;
  selDepth_ = std::max(selDepth_, ply);
  check_limits();

  if (pos.is_draw(ply)) return draw_score(ply);
  const bool inCheck = pos.in_check();
  if (ply >= MAX_PLY - 1) return inCheck ? draw_score(ply) : coord_.evaluate(pos);

  // Mate distance pruning
  alpha = std::max(alpha, mated_in(ply));
  beta = std::min(beta, mate_in(ply + 1));
  if (alpha >= beta) return alpha;

  const Color us = pos.side_to_move();
  const Key key = pos.key();
  bool ttHit;
  TTEntry* tte = tt_.probe(key, ttHit);
  const Value ttValue = ttHit ? value_from_tt(tte->score, ply) : VALUE_NONE;
  Move ttMove = ttHit ? Move(tte->move) : MOVE_NONE;
  if (!pvNode && ttHit && tte->depth >= depth && ttValue != VALUE_NONE &&
      (tte->bound() == BOUND_EXACT || (tte->bound() == BOUND_LOWER && ttValue >= beta) ||
       (tte->bound() == BOUND_UPPER && ttValue <= alpha)))
    return ttValue;

  Value staticEval = VALUE_NONE;
  if (!inCheck) staticEval = (ttHit && tte->eval != VALUE_NONE) ? Value(tte->eval) : coord_.evaluate(pos);
  stack_[ply].staticEval = staticEval;
  stack_[ply + 1].killers[0] = stack_[ply + 1].killers[1] = MOVE_NONE;
  stack_[ply + 2].killers[0] = stack_[ply + 2].killers[1] = MOVE_NONE;
  const bool improving = !inCheck && ply >= 2 && stack_[ply - 2].staticEval != VALUE_NONE &&
                         staticEval > stack_[ply - 2].staticEval;
  const bool haveMaterial = pos.non_pawn_material(us) > 0;

  if (!pvNode && !inCheck) {
    // Reverse futility pruning
    if (depth <= 6 && staticEval - 85 * depth >= beta && staticEval < VALUE_MATE_IN_MAX_PLY) return staticEval;
    // Null move pruning
    if (allowNull && depth >= 3 && staticEval >= beta && haveMaterial && beta > -VALUE_MATE_IN_MAX_PLY) {
      const int R = 3 + depth / 4 + std::min((staticEval - beta) / 200, 3);
      stack_[ply].currentMove = MOVE_NONE;
      pos.do_null_move();
      const Value v = -search_node(depth - R, -beta, -beta + 1, ply + 1, false, false);
      pos.undo_null_move();
      if (stop_.load(std::memory_order_relaxed)) return VALUE_ZERO;
      if (v >= beta) return v >= VALUE_MATE_IN_MAX_PLY ? beta : v;
    }
  }

  // Internal iterative reduction: no hash move on a deep node means the ordering is poor
  if (depth >= 4 && ttMove == MOVE_NONE) --depth;

  MoveList ml;
  generate_moves(pos, ml);
  if (ttMove != MOVE_NONE && !ml.contains(ttMove)) ttMove = MOVE_NONE;
  score_moves(ml, ttMove, ply, depth);

  const Value origAlpha = alpha;
  Value best = -VALUE_INFINITE;
  Move bestMove = MOVE_NONE;
  int moveCount = 0;
  Move quiets[64];
  int quietCount = 0;
  const Move prev = ply > 0 ? stack_[ply - 1].currentMove : MOVE_NONE;
  const bool tacticalAgentOn = coord_.weight(TACTICAL) > 0;

  for (int i = 0; i < ml.count; ++i) {
    int bi = i;
    for (int j = i + 1; j < ml.count; ++j)
      if (ml.moves[j].score > ml.moves[bi].score) bi = j;
    std::swap(ml.moves[i], ml.moves[bi]);
    const Move m = ml.moves[i].move;

    const bool capture = pos.is_capture(m);
    const bool promo = m.type() == PROMOTION;
    const bool quiet = !capture && !promo;

    // Static exchange check before the move changes the position
    bool seeFail = false;
    if (!pvNode && !inCheck && depth <= 6 && best > -VALUE_MATE_IN_MAX_PLY && haveMaterial && !promo)
      seeFail = !pos.see_ge(m, capture ? -90 * depth : -60 * depth);

    pos.do_move(m);
    if (pos.illegal()) {
      pos.undo_move(m);
      continue;
    }
    ++moveCount;
    const bool givesCheck = pos.in_check();
    const bool sacrificeWithCheck = tacticalAgentOn && givesCheck && seeFail;

    if (!pvNode && !inCheck && best > -VALUE_MATE_IN_MAX_PLY && haveMaterial && !givesCheck) {
      if (seeFail) {
        pos.undo_move(m);
        continue;
      }
      if (quiet) {
        if ((depth <= 5 && moveCount > 3 + depth * depth) ||
            (depth <= 6 && staticEval + 100 + 110 * depth <= alpha)) {
          pos.undo_move(m);
          continue;
        }
      }
    }
    (void)sacrificeWithCheck;  // checks that sacrifice material are never pruned or reduced below

    stack_[ply].currentMove = m;
    const int ext = (givesCheck && ply < MAX_PLY / 2) ? 1 : 0;
    const int newDepth = depth - 1 + ext;
    Value value;

    if (pvNode && moveCount == 1) {
      value = -search_node(newDepth, -beta, -alpha, ply + 1, true, true);
    } else {
      if (depth >= 3 && moveCount > 2 && (quiet || seeFail) && !sacrificeWithCheck) {
        int r = lmr_[std::min(depth, 63)][std::min(moveCount, 63)];
        if (!pvNode) ++r;
        if (!improving) ++r;
        if (givesCheck || inCheck) --r;
        if (m == stack_[ply].killers[0] || m == stack_[ply].killers[1]) --r;
        r -= std::clamp(history_[us][m.from()][m.to()] / 6000, -2, 2);
        r = std::clamp(r, 0, newDepth - 1);
        value = -search_node(newDepth - r, -alpha - 1, -alpha, ply + 1, false, true);
        if (value > alpha && r > 0) value = -search_node(newDepth, -alpha - 1, -alpha, ply + 1, false, true);
      } else {
        value = -search_node(newDepth, -alpha - 1, -alpha, ply + 1, false, true);
      }
      if (pvNode && value > alpha && value < beta) value = -search_node(newDepth, -beta, -alpha, ply + 1, true, true);
    }
    pos.undo_move(m);
    if (stop_.load(std::memory_order_relaxed)) return VALUE_ZERO;

    if (value > best) {
      best = value;
      if (value > alpha) {
        bestMove = m;
        if (pvNode) update_pv(ply, m);
        if (value >= beta) {
          if (quiet) {
            if (stack_[ply].killers[0] != m) {
              stack_[ply].killers[1] = stack_[ply].killers[0];
              stack_[ply].killers[0] = m;
            }
            if (prev != MOVE_NONE) counter_[prev.from()][prev.to()] = m;
            const int bonus = std::min(depth * depth * 16, 1600);
            update_history(us, m, bonus);
            for (int q = 0; q < quietCount; ++q) update_history(us, quiets[q], -bonus);
          }
          break;
        }
        alpha = value;
      }
    }
    if (quiet && quietCount < 64) quiets[quietCount++] = m;
  }

  if (moveCount == 0) return inCheck ? mated_in(ply) : draw_score(ply);

  const Bound bound = best >= beta ? BOUND_LOWER : (pvNode && bestMove != MOVE_NONE ? BOUND_EXACT : BOUND_UPPER);
  (void)origAlpha;
  tte->save(key, value_to_tt(best, ply), bound, depth, bestMove, staticEval, tt_.generation());
  return best;
}

Value Searcher::search_root(int depth, Value alpha, Value beta, size_t pvIdx) {
  Position& pos = pos_;
  pvLen_[0] = 0;
  Value best = -VALUE_INFINITE;
  for (size_t i = pvIdx; i < rootMoves_.size(); ++i) {
    RootMove& rm = rootMoves_[i];
    const Move m = rm.move;
    pos.do_move(m);
    stack_[0].currentMove = m;
    const int newDepth = depth - 1 + (pos.in_check() ? 1 : 0);
    Value v;
    if (i == pvIdx) {
      v = -search_node(newDepth, -beta, -alpha, 1, true, true);
    } else {
      v = -search_node(newDepth, -alpha - 1, -alpha, 1, false, true);
      if (v > alpha && v < beta) v = -search_node(newDepth, -beta, -alpha, 1, true, true);
    }
    pos.undo_move(m);
    if (stop_.load(std::memory_order_relaxed)) return best;

    if (i == pvIdx || v > alpha) {
      rm.score = v;
      rm.selDepth = selDepth_;
      rm.pv.assign(1, m);
      for (int j = 1; j < pvLen_[1]; ++j) rm.pv.push_back(pvTable_[1][j]);
    } else {
      rm.score = -VALUE_INFINITE;
    }
    if (v > best) best = v;
    if (v > alpha) alpha = v;
    if (alpha >= beta) break;
  }
  return best;
}

void Searcher::emit(const InfoFn& info, const RootMove& rm, int multipv, int depth, bool lower, bool upper) {
  if (!info) return;
  SearchInfo si;
  si.depth = depth;
  si.seldepth = rm.selDepth;
  si.multipv = multipv;
  si.score = rm.score;
  si.lowerbound = lower;
  si.upperbound = upper;
  si.nodes = nodes_;
  si.timeMs = elapsed_ms();
  si.hashfull = tt_.hashfull();
  si.pv = rm.pv;
  info(si);
}

Move Searcher::pick_with_strength(int lines) {
  const RootMove& top = rootMoves_[0];
  if (!strength_.limited || lines <= 1 || strength_.temperature <= 0) return top.move;
  if (top.score >= VALUE_MATE_IN_MAX_PLY && strength_.elo >= 1200) return top.move;
  std::vector<std::pair<Move, double>> cand;
  double total = 0;
  for (int i = 0; i < lines && i < static_cast<int>(rootMoves_.size()); ++i) {
    const RootMove& rm = rootMoves_[i];
    if (rm.score <= -VALUE_INFINITE + 1) continue;
    const int loss = top.score - rm.score;
    if (loss > strength_.maxLoss) continue;
    const double w = std::exp(-double(loss) / double(strength_.temperature));
    cand.emplace_back(rm.move, w);
    total += w;
  }
  if (cand.empty()) return top.move;
  double r = rng_.unit() * total;
  for (auto& [m, w] : cand) {
    if (r < w) return m;
    r -= w;
  }
  return cand.back().first;
}

SearchResult Searcher::search(const Position& root, const SearchLimits& limits, InfoFn info) {
  pos_ = root;
  limits_ = limits;
  nodes_ = 0;
  selDepth_ = 0;
  rootDepth_ = 0;
  start_ = std::chrono::steady_clock::now();
  tt_.new_search();
  for (Stack& s : stack_) {
    s.killers[0] = s.killers[1] = MOVE_NONE;
    s.currentMove = MOVE_NONE;
    s.staticEval = VALUE_NONE;
  }
  setup_time(limits, pos_.side_to_move());

  // Root moves
  rootMoves_.clear();
  MoveList legal;
  generate_legal(pos_, legal);
  for (const ExtMove& em : legal) {
    if (!limits.searchmoves.empty() &&
        std::find(limits.searchmoves.begin(), limits.searchmoves.end(), em.move) == limits.searchmoves.end())
      continue;
    RootMove rm;
    rm.move = em.move;
    rm.pv.assign(1, em.move);
    rootMoves_.push_back(rm);
  }

  SearchResult result;
  if (rootMoves_.empty()) return result;

  int maxDepth = limits.depth > 0 ? std::min(limits.depth, MAX_PLY - 2) : MAX_PLY - 2;
  if (strength_.limited && strength_.maxDepth > 0) maxDepth = std::min(maxDepth, strength_.maxDepth);
  const int userLines = std::min<int>(multiPV_, static_cast<int>(rootMoves_.size()));
  const int searchLines = std::min<int>(std::max({userLines, strength_.limited ? strength_.multiPV : 1, extraLines_}),
                                        static_cast<int>(rootMoves_.size()));

  auto order = [](const RootMove& a, const RootMove& b) {
    return a.score != b.score ? a.score > b.score : a.prevScore > b.prevScore;
  };

  int completedDepth = 0;
  for (rootDepth_ = 1; rootDepth_ <= maxDepth; ++rootDepth_) {
    for (RootMove& rm : rootMoves_) {
      rm.prevScore = rm.score;
      rm.score = -VALUE_INFINITE;
    }
    int pvIdx = 0;
    for (; pvIdx < searchLines && !stop_.load(); ++pvIdx) {
      selDepth_ = 0;
      const Value prev = rootMoves_[pvIdx].prevScore;
      Value delta = 17;
      Value alpha = -VALUE_INFINITE, beta = VALUE_INFINITE;
      if (rootDepth_ >= 5 && prev > -VALUE_INFINITE + 1 && std::abs(prev) < VALUE_MATE_IN_MAX_PLY) {
        alpha = std::max(prev - delta, -VALUE_INFINITE);
        beta = std::min(prev + delta, +VALUE_INFINITE);
      }
      while (true) {
        const Value v = search_root(rootDepth_, alpha, beta, static_cast<size_t>(pvIdx));
        std::stable_sort(rootMoves_.begin() + pvIdx, rootMoves_.end(), order);
        if (stop_.load()) break;
        if (v <= alpha) {
          emit(info, rootMoves_[pvIdx], pvIdx + 1, rootDepth_, false, true);
          beta = (alpha + beta) / 2;
          alpha = std::max(v - delta, -VALUE_INFINITE);
        } else if (v >= beta) {
          emit(info, rootMoves_[pvIdx], pvIdx + 1, rootDepth_, true, false);
          beta = std::min(v + delta, +VALUE_INFINITE);
        } else {
          break;
        }
        delta += delta / 2 + 5;
        if (alpha <= -VALUE_MATE_IN_MAX_PLY) alpha = -VALUE_INFINITE;
        if (beta >= VALUE_MATE_IN_MAX_PLY) beta = VALUE_INFINITE;
      }
      std::stable_sort(rootMoves_.begin(), rootMoves_.begin() + pvIdx + 1, order);
      if (!stop_.load() && pvIdx < userLines) emit(info, rootMoves_[pvIdx], pvIdx + 1, rootDepth_, false, false);
    }
    if (stop_.load()) break;
    completedDepth = rootDepth_;

    // Stop conditions between iterations
    const std::int64_t el = elapsed_ms();
    const Value sc = rootMoves_[0].score;
    if (limits_.infinite) continue;
    if (clockBased_ && el * 100 >= optimum_ * 60) break;
    if (rootMoves_.size() == 1 && (clockBased_ || limits_.movetime > 0) && rootDepth_ >= 2) break;
    if (sc >= VALUE_MATE_IN_MAX_PLY && rootDepth_ >= (VALUE_MATE - sc) && limits_.depth == 0 && !limits_.nodes) break;
  }

  // "go infinite" must not return before an explicit stop, even when the depth limit is reached.
  if (limits_.infinite && !stop_.load()) {
#ifndef __wasm__  // the browser build never searches endlessly and has no threads
    while (!stop_.load()) std::this_thread::sleep_for(std::chrono::milliseconds(1));
#endif
  }

  candidates_.clear();
  for (int i = 0; i < searchLines && i < static_cast<int>(rootMoves_.size()); ++i)
    if (rootMoves_[i].score > -VALUE_INFINITE + 1) candidates_.push_back({rootMoves_[i].move, rootMoves_[i].score});
  const int lines = strength_.limited ? strength_.multiPV : 1;
  const Move best = rootMoves_.empty() ? MOVE_NONE : pick_with_strength(lines);
  result.best = best;
  result.score = rootMoves_[0].score;
  result.depth = completedDepth;
  result.nodes = nodes_;
  result.timeMs = elapsed_ms();
  for (const RootMove& rm : rootMoves_)
    if (rm.move == best) {
      result.pv = rm.pv;
      if (rm.pv.size() > 1) result.ponder = rm.pv[1];
    }
  return result;
}

}  // namespace aegis
