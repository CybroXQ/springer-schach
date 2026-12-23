// WebAssembly entry points of Aegis for the phone web app (wasm32-wasi reactor, single threaded).
// The page only searches with a time or depth limit, so no UCI loop and no threads are needed.
#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <sstream>
#include <string>
#include <vector>

#include "core/bitboard.hpp"
#include "core/notation.hpp"
#include "core/position.hpp"
#include "eval/coordinator.hpp"
#include "search/search.hpp"
#include "search/tt.hpp"

using namespace aegis;

namespace {

struct Engine {
  TranspositionTable tt;
  Coordinator coord;
  Searcher searcher{tt, coord};
  Position pos;
};

Engine* eng = nullptr;
std::string input;   // text handed over by JavaScript
std::string output;  // JSON result of the last search

std::string score_json(Value v) {
  if (std::abs(v) >= VALUE_MATE_IN_MAX_PLY) {
    const int moves = (VALUE_MATE - std::abs(v) + 1) / 2;
    return "{\"mate\":" + std::to_string(v > 0 ? moves : -moves) + "}";
  }
  return "{\"cp\":" + std::to_string(v) + "}";
}

}  // namespace

#define EXPORT(name) extern "C" __attribute__((export_name(name)))

EXPORT("ae_input") char* ae_input(int length) {
  input.assign(static_cast<size_t>(std::max(length, 0)), '\0');
  return input.data();
}

EXPORT("ae_init") void ae_init(int hashMb) {
  if (eng) return;
  init_bitboards();
  init_zobrist();
  eng = new Engine();
  eng->tt.resize(static_cast<size_t>(std::clamp(hashMb, 1, 256)));
  eng->searcher.set_move_overhead(5);
  eng->pos.set_fen(Position::START_FEN);
}

EXPORT("ae_new_game") void ae_new_game() {
  eng->tt.clear();
  eng->searcher.clear();
}

// input = "<fen or empty>\n<uci moves separated by spaces>"
EXPORT("ae_set_position") int ae_set_position() {
  const size_t cut = input.find('\n');
  const std::string fen = input.substr(0, cut);
  const std::string moves = cut == std::string::npos ? "" : input.substr(cut + 1);
  Position p;
  if (!p.set_fen(fen.empty() ? std::string(Position::START_FEN) : fen)) return 1;
  std::istringstream ss(moves);
  std::string word;
  while (ss >> word) {
    const Move m = move_from_uci(p, word);
    if (m == MOVE_NONE) return 2;
    p.do_move(m);
  }
  eng->pos = p;
  return 0;
}

// Returns the length of the JSON result, see ae_result().
EXPORT("ae_go") int ae_go(int movetimeMs, int multipv, int depth) {
  SearchLimits lim;
  lim.movetime = std::max(movetimeMs, 1);
  lim.depth = std::max(depth, 0);
  const int want = std::clamp(multipv, 1, 10);
  eng->searcher.set_multipv(want);

  std::vector<SearchInfo> lines(static_cast<size_t>(want));
  std::vector<bool> have(static_cast<size_t>(want), false);
  eng->searcher.arm();
  const Position root = eng->pos;
  const SearchResult r = eng->searcher.search(root, lim, [&](const SearchInfo& si) {
    const int i = si.multipv - 1;
    if (i < 0 || i >= want || si.lowerbound || si.upperbound || si.pv.empty()) return;
    lines[static_cast<size_t>(i)] = si;
    have[static_cast<size_t>(i)] = true;
  });

  std::ostringstream out;
  out << "{\"depth\":" << r.depth << ",\"nodes\":" << r.nodes << ",\"ms\":" << r.timeMs << ",\"lines\":[";
  bool first = true;
  for (int i = 0; i < want; ++i) {
    if (!have[static_cast<size_t>(i)]) continue;
    const SearchInfo& si = lines[static_cast<size_t>(i)];
    out << (first ? "" : ",") << "{\"multipv\":" << si.multipv << ",\"depth\":" << si.depth
        << ",\"score\":" << score_json(si.score) << ",\"pv\":[";
    Position p = root;
    for (size_t k = 0; k < si.pv.size(); ++k) {
      out << (k ? "," : "") << '"' << p.to_uci(si.pv[k]) << '"';
      p.do_move(si.pv[k]);
    }
    out << "]}";
    first = false;
  }
  out << "]}";
  output = out.str();
  return static_cast<int>(output.size());
}

EXPORT("ae_result") const char* ae_result() { return output.data(); }
