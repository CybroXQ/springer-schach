#include "eval/coordinator.hpp"

#include <iomanip>
#include <sstream>

namespace aegis {

namespace {
constexpr int Tempo = 10;

struct Breakdown {
  EvalTerms material;
  EvalTerms agents[AGENT_NB];
  int phase = 0;
  int scale = 64;
  int mg = 0, eg = 0, score = 0;  // score from White's point of view
};
}  // namespace

Coordinator::Coordinator() {
  agents_[TACTICAL] = std::make_unique<TacticalAgent>();
  agents_[POSITIONAL] = std::make_unique<PositionalAgent>();
  agents_[DEFENSIVE] = std::make_unique<DefensiveAgent>();
  agents_[ENDGAME] = std::make_unique<EndgameAgent>();
  agents_[OPENING] = std::make_unique<OpeningAgent>();
  agents_[STRATEGIC] = std::make_unique<StrategicAgent>();
  endgame_ = static_cast<const EndgameAgent*>(agents_[ENDGAME].get());
  weight_.fill(100);
}

const char* Coordinator::agent_name(int id) {
  static const char* names[AGENT_NB] = {"tactical", "positional", "defensive", "endgame", "opening", "strategic"};
  return id >= 0 && id < AGENT_NB ? names[id] : "?";
}

void Coordinator::set_weight(int agent, int percent) {
  if (agent >= 0 && agent < AGENT_NB) weight_[agent] = std::clamp(percent, 0, 300);
}

static Breakdown compute(const Coordinator& co, const Position& pos, const std::array<int, AGENT_NB>& weight) {
  EvalContext ctx(pos);
  Breakdown b;
  b.phase = ctx.phase;
  for (PieceType pt = PAWN; pt <= QUEEN; ++pt) {
    const int diff = pos.count(WHITE, pt) - pos.count(BLACK, pt);
    b.material.mg += diff * PieceValueMg[pt];
    b.material.eg += diff * PieceValueEg[pt];
  }
  b.mg = b.material.mg;
  b.eg = b.material.eg;
  for (int i = 0; i < AGENT_NB; ++i) {
    b.agents[i] = co.agent(i).evaluate(ctx);
    b.mg += b.agents[i].mg * weight[i] / 100;
    b.eg += b.agents[i].eg * weight[i] / 100;
  }
  // The endgame agent also knows which endings are drawn or nearly so.
  const auto& eg = static_cast<const EndgameAgent&>(co.agent(ENDGAME));
  b.scale = eg.scale_factor(ctx, b.eg);
  const int egScaled = b.eg * b.scale / 64;
  int score = (b.mg * ctx.phase + egScaled * (MAX_PHASE - ctx.phase)) / MAX_PHASE;
  score += pos.side_to_move() == WHITE ? Tempo : -Tempo;
  score = score * (200 - std::min(pos.rule50(), 100)) / 200;  // fade towards a draw
  b.score = std::clamp(score, -(VALUE_MATE_IN_MAX_PLY - 1), VALUE_MATE_IN_MAX_PLY - 1);
  return b;
}

Value Coordinator::evaluate(const Position& pos) const {
  const Breakdown b = compute(*this, pos, weight_);
  return pos.side_to_move() == WHITE ? b.score : -b.score;
}

std::string Coordinator::explain(const Position& pos) const {
  const Breakdown b = compute(*this, pos, weight_);
  std::ostringstream ss;
  ss << "agent        weight      mg      eg   (white minus black)\n";
  auto row = [&](const char* name, int w, const EvalTerms& t) {
    ss << std::left << std::setw(12) << name << std::right << std::setw(5) << w << "%" << std::setw(8) << t.mg
       << std::setw(8) << t.eg << '\n';
  };
  row("material", 100, b.material);
  for (int i = 0; i < AGENT_NB; ++i) row(agent_name(i), weight_[i], b.agents[i]);
  ss << "phase " << b.phase << "/" << MAX_PHASE << ", endgame scale " << b.scale << "/64, total mg " << b.mg
     << ", total eg " << b.eg << '\n';
  ss << "final (side to move): " << (pos.side_to_move() == WHITE ? b.score : -b.score) << " cp\n";
  return ss.str();
}

std::string Coordinator::explain_json(const Position& pos) const {
  const Breakdown b = compute(*this, pos, weight_);
  std::ostringstream ss;
  ss << "{\"stm\":\"" << (pos.side_to_move() == WHITE ? "w" : "b") << "\",\"phase\":" << b.phase << ",\"max_phase\":" << MAX_PHASE
     << ",\"scale\":" << b.scale << ",\"final_white\":" << b.score << ",\"final_stm\":"
     << (pos.side_to_move() == WHITE ? b.score : -b.score) << ",\"agents\":[";
  ss << "{\"name\":\"material\",\"weight\":100,\"mg\":" << b.material.mg << ",\"eg\":" << b.material.eg << "}";
  for (int i = 0; i < AGENT_NB; ++i)
    ss << ",{\"name\":\"" << agent_name(i) << "\",\"weight\":" << weight_[i] << ",\"mg\":" << b.agents[i].mg
       << ",\"eg\":" << b.agents[i].eg << "}";
  ss << "]}";
  return ss.str();
}

int Coordinator::move_bonus(const Position& pos, Move m, bool givesCheck) const {
  int sum = 0;
  for (int i = 0; i < AGENT_NB; ++i)
    if (weight_[i]) sum += agents_[i]->move_bonus(pos, m, givesCheck) * weight_[i] / 100;
  return sum;
}

}  // namespace aegis
