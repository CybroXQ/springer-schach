#include "eval/book.hpp"

#include <cctype>
#include <fstream>
#include <sstream>

#include "core/notation.hpp"

namespace aegis {

const std::vector<std::string>& Book::builtin_lines() {
  static const std::vector<std::string> lines = {
      // Open games
      "e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Be7 Re1 b5 Bb3 d6 c3 O-O h3 Nb8 d4 Nbd7",
      "e4 e5 Nf3 Nc6 Bb5 Nf6 O-O Nxe4 d4 Nd6 Bxc6 dxc6 dxe5 Nf5 Qxd8+ Kxd8",
      "e4 e5 Nf3 Nc6 Bb5 a6 Ba4 Nf6 O-O Nxe4 d4 b5 Bb3 d5 dxe5 Be6 c3 Be7",
      "e4 e5 Nf3 Nc6 Bc4 Bc5 c3 Nf6 d3 d6 O-O O-O",
      "e4 e5 Nf3 Nc6 Bc4 Nf6 Ng5 d5 exd5 Na5 Bb5+ c6 dxc6 bxc6 Be2 h6 Nf3 e4 Ne5 Bd6",
      "e4 e5 Nf3 Nc6 d4 exd4 Nxd4 Nf6 Nxc6 bxc6 e5 Qe7 Qe2 Nd5 c4 Ba6",
      "e4 e5 Nf3 Nf6 Nxe5 d6 Nf3 Nxe4 d4 d5 Bd3 Nc6 O-O Be7 c4 Nb4",
      // Sicilian
      "e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 a6 Be3 e5 Nb3 Be6 f3 Be7 Qd2 O-O O-O-O Nbd7",
      "e4 c5 Nf3 Nc6 d4 cxd4 Nxd4 g6 Nc3 Bg7 Be3 Nf6 Bc4 O-O Bb3 d6 f3",
      "e4 c5 Nf3 e6 d4 cxd4 Nxd4 a6 Bd3 Nf6 O-O Qc7 Qe2 d6 c4 g6",
      "e4 c5 c3 d5 exd5 Qxd5 d4 Nf6 Nf3 e6 Be2 Nc6 O-O cxd4 cxd4 Be7",
      // French, Caro-Kann, Scandinavian, Pirc, Modern
      "e4 e6 d4 d5 Nc3 Bb4 e5 c5 a3 Bxc3+ bxc3 Ne7 Qg4 Qc7",
      "e4 e6 d4 d5 Nd2 Nf6 e5 Nfd7 Bd3 c5 c3 Nc6 Ne2 cxd4 cxd4 f6",
      "e4 c6 d4 d5 Nc3 dxe4 Nxe4 Bf5 Ng3 Bg6 h4 h6 Nf3 Nd7 h5 Bh7 Bd3 Bxd3 Qxd3 e6",
      "e4 c6 d4 d5 e5 Bf5 Nf3 e6 Be2 c5 Be3 cxd4 Nxd4 Ne7",
      "e4 d5 exd5 Qxd5 Nc3 Qa5 d4 Nf6 Nf3 c6 Bc4 Bf5 Bd2 e6",
      "e4 d6 d4 Nf6 Nc3 g6 f4 Bg7 Nf3 O-O Bd3 Na6 O-O c5",
      "e4 g6 d4 Bg7 Nc3 d6 Be3 a6 Qd2 b5 f3 Nd7",
      // Queen's pawn
      "d4 d5 c4 e6 Nc3 Nf6 Bg5 Be7 e3 O-O Nf3 h6 Bh4 b6",
      "d4 d5 c4 c6 Nf3 Nf6 Nc3 dxc4 a4 Bf5 e3 e6 Bxc4 Bb4 O-O Nbd7",
      "d4 d5 c4 c6 Nf3 Nf6 Nc3 e6 e3 Nbd7 Bd3 dxc4 Bxc4 b5 Bd3 Bb7",
      "d4 d5 c4 dxc4 Nf3 Nf6 e3 e6 Bxc4 c5 O-O a6",
      "d4 Nf6 c4 g6 Nc3 Bg7 e4 d6 Nf3 O-O Be2 e5 O-O Nc6 d5 Ne7",
      "d4 Nf6 c4 e6 Nc3 Bb4 e3 O-O Bd3 d5 Nf3 c5 O-O Nc6 a3 Bxc3 bxc3 dxc4 Bxc4 Qc7",
      "d4 Nf6 c4 e6 Nf3 b6 g3 Ba6 b3 Bb4+ Bd2 Be7 Bg2 c6 O-O d5",
      "d4 Nf6 c4 e6 g3 d5 Bg2 Be7 Nf3 O-O O-O dxc4 Qc2 a6",
      "d4 d5 Nf3 Nf6 Bf4 e6 e3 Bd6 Bg3 O-O Nbd2 c5 c3 Nc6",
      // Flank openings
      "c4 e5 Nc3 Nf6 Nf3 Nc6 g3 d5 cxd5 Nxd5 Bg2 Nb6 O-O Be7",
      "c4 c5 Nf3 Nf6 Nc3 e6 g3 b6 Bg2 Bb7 O-O Be7 d4 cxd4 Qxd4 d6",
      "Nf3 d5 g3 Nf6 Bg2 e6 O-O Be7 d3 O-O Nbd2 c5 e4 Nc6",
      "Nf3 Nf6 c4 g6 Nc3 Bg7 e4 d6 d4 O-O Be2 e5 d5 a5",
  };
  return lines;
}

Book::Book() { load_builtin(); }

void Book::load_builtin() {
  for (const std::string& line : builtin_lines()) {
    std::istringstream ss(line);
    std::vector<std::string> moves;
    std::string m;
    while (ss >> m) moves.push_back(m);
    add_line(moves);
  }
}

int Book::add_line(const std::vector<std::string>& moves) {
  Position pos;
  pos.set_fen(Position::START_FEN);
  // Validate the whole line first so a broken line adds nothing.
  std::vector<std::pair<Key, Move>> steps;
  for (size_t i = 0; i < moves.size(); ++i) {
    Move m = san_to_move(pos, moves[i]);
    if (m == MOVE_NONE) m = move_from_uci(pos, moves[i]);
    if (m == MOVE_NONE) return static_cast<int>(i);
    steps.emplace_back(pos.key(), m);
    pos.do_move(m);
  }
  for (auto& [key, m] : steps) {
    auto& vec = map_[key];
    bool found = false;
    for (Entry& e : vec)
      if (e.move == m.d) {
        ++e.weight;
        found = true;
      }
    if (!found) vec.push_back({m.d, 1});
  }
  ++lines_;
  return -1;
}

int Book::load_file(const std::string& path, int* bad) {
#ifdef __wasm__  // no file system in the browser build
  (void)path;
  (void)bad;
  return -1;
#else
  std::ifstream in(path);
  if (!in) return -1;
  std::string line;
  int added = 0, skipped = 0;
  while (std::getline(in, line)) {
    size_t hash = line.find('#');
    if (hash != std::string::npos) line.resize(hash);
    std::istringstream ss(line);
    std::vector<std::string> moves;
    std::string tok;
    while (ss >> tok) {
      // allow move numbers like "1." or "12..."
      if (!tok.empty() && std::isdigit(static_cast<unsigned char>(tok[0])) && tok.find('.') != std::string::npos) {
        size_t k = tok.find_last_of('.');
        tok = tok.substr(k + 1);
        if (tok.empty()) continue;
      }
      moves.push_back(tok);
    }
    if (moves.empty()) continue;
    if (add_line(moves) < 0) ++added;
    else ++skipped;
  }
  if (bad) *bad = skipped;
  return added;
#endif
}

Move Book::probe(const Position& pos, PRNG& rng) const {
  auto it = map_.find(pos.key());
  if (it == map_.end()) return MOVE_NONE;
  int total = 0;
  for (const Entry& e : it->second) total += e.weight;
  if (total <= 0) return MOVE_NONE;
  int pick = static_cast<int>(rng.below(static_cast<std::uint64_t>(total)));
  for (const Entry& e : it->second) {
    if (pick < e.weight) return Move(e.move);
    pick -= e.weight;
  }
  return Move(it->second.front().move);
}

}  // namespace aegis
