#include "search/controls.hpp"

#include <algorithm>
#include <cmath>
#include <cctype>

namespace aegis {

int game_phase(const Position& pos) {
  int material = 0;
  for (int c = WHITE; c <= BLACK; ++c)
    for (PieceType pt : {KNIGHT, BISHOP, ROOK, QUEEN}) material += pos.count(Color(c), pt) * SeeValue[pt];
  // The start position holds 6400 of non-pawn material.
  if (material <= 2800) return 2;
  if (pos.fullmove() <= 10 && material >= 5600) return 0;
  return 1;
}

void MistakePolicy::new_game(std::uint64_t seed) {
  rng_ = PRNG(seed ? seed : 0xABCDEFULL);
  log_.clear();
}

Move MistakePolicy::choose(const Position& pos, Move best, const std::vector<Candidate>& cands) {
  if (!cfg_.enabled || best == MOVE_NONE || cands.size() < 2) return best;
  if (cfg_.budget > 0 && used() >= cfg_.budget) return best;
  if (pos.in_check() && !cfg_.allowInCheck) return best;
  if (pos.game_ply() < cfg_.minPly) return best;
  const int phase = game_phase(pos);
  if (!(cfg_.phases & (1 << phase))) return best;
  const Value top = cands[0].score;
  if (std::abs(top) > cfg_.evalWindow) return best;  // also excludes any mating score
  if (rng_.unit() * 100.0 >= cfg_.frequency) return best;

  std::vector<std::pair<const Candidate*, double>> pool;
  double total = 0;
  const double scale = std::max(10, cfg_.maxLoss / 2);
  for (const Candidate& c : cands) {
    const int loss = top - c.score;
    if (loss < cfg_.minLoss || loss > cfg_.maxLoss) continue;
    if (std::abs(c.score) >= VALUE_MATE_IN_MAX_PLY) continue;
    const double w = std::exp(-double(loss) / scale);
    pool.emplace_back(&c, w);
    total += w;
  }
  if (pool.empty()) return best;
  double r = rng_.unit() * total;
  const Candidate* pick = pool.back().first;
  for (auto& [c, w] : pool) {
    if (r < w) { pick = c; break; }
    r -= w;
  }
  MistakeRecord rec;
  rec.ply = pos.game_ply();
  rec.best = best;
  rec.played = pick->move;
  rec.loss = top - pick->score;
  rec.phase = phase;
  log_.push_back(rec);
  return pick->move;
}

int PlayConfig::effective_elo() const {
  const int lo = std::min(minElo, maxElo), hi = std::max(minElo, maxElo);
  return std::clamp(targetElo, lo, hi);
}

const std::vector<std::string>& style_names() {
  static const std::vector<std::string> n = {"Strong", "Balanced", "Casual", "Experimental", "Reduced"};
  return n;
}

bool apply_style(PlayConfig& cfg, const std::string& name) {
  std::string l;
  for (char c : name) l += static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
  const int lo = cfg.minElo, hi = cfg.maxElo;
  PlayConfig p;           // defaults
  p.minElo = lo;
  p.maxElo = hi;
  if (l == "strong") {
    p.style = "Strong";
  } else if (l == "balanced") {
    p.style = "Balanced";
    p.limitStrength = true; p.targetElo = 2200; p.risk = 10;
  } else if (l == "casual") {
    p.style = "Casual";
    p.limitStrength = true; p.targetElo = 1500; p.risk = -10;
    p.mistakes.enabled = true; p.mistakes.budget = 3; p.mistakes.maxLoss = 150; p.mistakes.frequency = 30;
  } else if (l == "experimental") {
    p.style = "Experimental";
    p.targetElo = ELO_MAX; p.risk = 60; p.tacticalAccuracy = 130; p.positionalAccuracy = 80;
  } else if (l == "reduced") {
    p.style = "Reduced";
    p.limitStrength = true; p.targetElo = 1000; p.risk = 0;
    p.mistakes.enabled = true; p.mistakes.budget = 6; p.mistakes.maxLoss = 300; p.mistakes.frequency = 40;
  } else {
    return false;
  }
  p.targetElo = std::clamp(p.targetElo, std::min(lo, hi), std::max(lo, hi));
  // Keep what a preset does not own: depth and time caps stay as the user set them.
  p.depthLimit = cfg.depthLimit;
  p.thinkTimeMs = cfg.thinkTimeMs;
  cfg = p;
  return true;
}

int contempt_for_risk(int risk) { return std::clamp(risk, -100, 100) * 4 / 10; }

int effective_weight(const PlayConfig& cfg, int agent, int userWeight) {
  int acc = 100;
  if (agent == TACTICAL || agent == DEFENSIVE) acc = cfg.tacticalAccuracy;
  else if (agent == POSITIONAL || agent == STRATEGIC) acc = cfg.positionalAccuracy;
  return std::clamp(userWeight * acc / 100, 0, 300);
}

}  // namespace aegis
