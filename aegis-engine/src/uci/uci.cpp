#include "uci/uci.hpp"

#include <cctype>
#include <chrono>
#include <cstdlib>
#include <fstream>
#include <iostream>
#include <random>
#include <sstream>

namespace aegis {

namespace {

std::vector<std::string> split(const std::string& line) {
  std::istringstream ss(line);
  std::vector<std::string> t;
  std::string w;
  while (ss >> w) t.push_back(w);
  return t;
}

const char* kEngineName = "Aegis 1.0";

const char* kBenchFens[] = {
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
    "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
    "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
    "r1bq1rk1/pp2ppbp/2np1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R w KQ - 0 9",
    "2rq1rk1/pp1bppbp/3p1np1/8/3NP3/1BN1BP2/PPPQ2PP/2KR3R b - - 5 11",
    "8/8/4k3/8/2pK4/8/8/8 w - - 0 1",
    "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1",
};

}  // namespace

Uci::Uci(std::istream& in, std::ostream& out)
    : in_(in), out_(out), searcher_(tt_, coord_), bookRng_(std::random_device{}()) {
  pos_.set_fen(Position::START_FEN);
  searchRoot_ = pos_;
  searcher_.set_seed(std::random_device{}());
  for (int& w : userWeights_) w = 100;
  apply_config();
}

Uci::~Uci() { stop_search(); }

void Uci::print(const std::string& s) {
  std::lock_guard<std::mutex> lock(outMutex_);
  out_ << s << '\n';
  out_.flush();
}

void Uci::stop_search() {
  searcher_.stop();
  if (worker_.joinable()) worker_.join();
}

void Uci::wait_for_search() {
  if (worker_.joinable()) worker_.join();
}

void Uci::loop() {
  std::string line;
  while (std::getline(in_, line)) {
    if (!execute(line)) {
      stop_search();
      return;
    }
  }
  // End of input: let a finite search report its bestmove, only stop an endless one.
  if (searchInfinite_) stop_search(); else wait_for_search();
}

void Uci::apply_config() {
  searcher_.set_strength(cfg_.limitStrength, cfg_.effective_elo());
  searcher_.set_multipv(multiPV_);
  searcher_.set_contempt(contempt_for_risk(cfg_.risk));
  searcher_.set_candidate_lines(cfg_.mistakes.enabled ? 4 : 1);
  policy_.configure(cfg_.mistakes);
  for (int i = 0; i < AGENT_NB; ++i) coord_.set_weight(i, effective_weight(cfg_, i, userWeights_[i]));
}

void Uci::cmd_uci() {
  std::ostringstream ss;
  ss << "id name " << kEngineName << "\nid author Aegis developers\n";
  ss << "option name Hash type spin default 16 min 1 max 4096\n";
  ss << "option name Clear Hash type button\n";
  ss << "option name UCI_Chess960 type check default false\n";
  ss << "option name UCI_LimitStrength type check default false\n";
  ss << "option name UCI_Elo type spin default 1600 min " << ELO_MIN << " max " << ELO_MAX << "\n";
  ss << "option name Skill Level type spin default 20 min 0 max 20\n";
  ss << "option name Profile type combo default Full";
  for (const Profile& p : profiles()) ss << " var " << p.name;
  ss << "\n";
  ss << "option name MultiPV type spin default 1 min 1 max 10\n";
  ss << "option name OwnBook type check default true\n";
  ss << "option name BookFile type string default <empty>\n";
  ss << "option name Move Overhead type spin default 30 min 0 max 5000\n";
  ss << "option name Min Elo type spin default " << ELO_MIN << " min " << ELO_MIN << " max " << ELO_MAX << "\n";
  ss << "option name Max Elo type spin default " << ELO_MAX << " min " << ELO_MIN << " max " << ELO_MAX << "\n";
  ss << "option name Style type combo default Strong";
  for (const std::string& s : style_names()) ss << " var " << s;
  ss << "\n";
  ss << "option name Tactical Accuracy type spin default 100 min 0 max 150\n";
  ss << "option name Positional Accuracy type spin default 100 min 0 max 150\n";
  ss << "option name Search Depth type spin default 0 min 0 max 60\n";
  ss << "option name Think Time type spin default 0 min 0 max 600000\n";
  ss << "option name Risk type spin default 0 min -100 max 100\n";
  ss << "option name Mistakes type check default false\n";
  ss << "option name Mistake Budget type spin default 3 min 0 max 100\n";
  ss << "option name Mistake Min Loss type spin default 20 min 0 max 1000\n";
  ss << "option name Mistake Max Loss type spin default 120 min 1 max 2000\n";
  ss << "option name Mistake Frequency type spin default 25 min 0 max 100\n";
  ss << "option name Mistake Phases type combo default All var All var Opening var Middlegame var Endgame var Opening+Middlegame var Middlegame+Endgame\n";
  ss << "option name Mistake Min Ply type spin default 10 min 0 max 200\n";
  ss << "option name Mistake Eval Window type spin default 300 min 0 max 3000\n";
  ss << "option name Seed type spin default 0 min 0 max 2147483647\n";
  ss << "option name Clear Book type button\n";
  for (int i = 0; i < AGENT_NB; ++i) {
    std::string n = Coordinator::agent_name(i);
    n[0] = static_cast<char>(std::toupper(static_cast<unsigned char>(n[0])));
    ss << "option name Weight " << n << " type spin default 100 min 0 max 300\n";
  }
  ss << "uciok";
  print(ss.str());
}

void Uci::cmd_setoption(const std::vector<std::string>& t) {
  // setoption name <words...> [value <words...>]
  std::string name, value;
  size_t i = 1;
  if (i < t.size() && t[i] == "name") ++i;
  for (; i < t.size() && t[i] != "value"; ++i) name += (name.empty() ? "" : " ") + t[i];
  if (i < t.size()) ++i;
  for (; i < t.size(); ++i) value += (value.empty() ? "" : " ") + t[i];

  auto lower = [](std::string s) {
    for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return s;
  };
  const std::string n = lower(name);
  const bool on = lower(value) == "true" || value == "1";
  auto num = [&](int lo, int hi, int def) {
    char* end = nullptr;
    long v = std::strtol(value.c_str(), &end, 10);
    if (end == value.c_str()) return def;
    return static_cast<int>(std::clamp<long>(v, lo, hi));
  };

  if (n == "hash") {
    stop_search();
    tt_.resize(static_cast<size_t>(num(1, 4096, 16)));
  } else if (n == "clear hash") {
    stop_search();
    tt_.clear();
    searcher_.clear();
  } else if (n == "uci_chess960") {
    chess960_ = on;
  } else if (n == "uci_limitstrength") {
    cfg_.limitStrength = on;
    apply_config();
  } else if (n == "uci_elo") {
    cfg_.targetElo = num(ELO_MIN, ELO_MAX, cfg_.targetElo);
    apply_config();
  } else if (n == "skill level") {
    const int level = num(0, 20, 20);
    cfg_.limitStrength = level < 20;
    cfg_.targetElo = ELO_MIN + level * (ELO_MAX - ELO_MIN) / 20;
    apply_config();
  } else if (n == "profile") {
    const int e = profile_elo(value);
    if (e > 0) {
      cfg_.limitStrength = e < ELO_MAX;
      cfg_.targetElo = e;
      apply_config();
    }
  } else if (n == "min elo") {
    cfg_.minElo = num(ELO_MIN, ELO_MAX, cfg_.minElo);
    apply_config();
  } else if (n == "max elo") {
    cfg_.maxElo = num(ELO_MIN, ELO_MAX, cfg_.maxElo);
    apply_config();
  } else if (n == "style") {
    if (apply_style(cfg_, value)) apply_config();
    else print("info string unknown style " + value);
  } else if (n == "tactical accuracy") {
    cfg_.tacticalAccuracy = num(0, 150, 100);
    apply_config();
  } else if (n == "positional accuracy") {
    cfg_.positionalAccuracy = num(0, 150, 100);
    apply_config();
  } else if (n == "search depth") {
    cfg_.depthLimit = num(0, 60, 0);
  } else if (n == "think time") {
    cfg_.thinkTimeMs = num(0, 600000, 0);
  } else if (n == "risk") {
    cfg_.risk = num(-100, 100, 0);
    apply_config();
  } else if (n == "mistakes") {
    cfg_.mistakes.enabled = on;
    apply_config();
  } else if (n == "mistake budget") {
    cfg_.mistakes.budget = num(0, 100, 3);
    apply_config();
  } else if (n == "mistake min loss") {
    cfg_.mistakes.minLoss = num(0, 1000, 20);
    apply_config();
  } else if (n == "mistake max loss") {
    cfg_.mistakes.maxLoss = num(1, 2000, 120);
    apply_config();
  } else if (n == "mistake frequency") {
    cfg_.mistakes.frequency = num(0, 100, 25);
    apply_config();
  } else if (n == "mistake phases") {
    const std::string v = lower(value);
    int m = PHASE_ALL;
    if (v == "opening") m = PHASE_OPENING;
    else if (v == "middlegame") m = PHASE_MIDDLEGAME;
    else if (v == "endgame") m = PHASE_ENDGAME;
    else if (v == "opening+middlegame") m = PHASE_OPENING | PHASE_MIDDLEGAME;
    else if (v == "middlegame+endgame") m = PHASE_MIDDLEGAME | PHASE_ENDGAME;
    cfg_.mistakes.phases = m;
    apply_config();
  } else if (n == "mistake min ply") {
    cfg_.mistakes.minPly = num(0, 200, 10);
    apply_config();
  } else if (n == "mistake eval window") {
    cfg_.mistakes.evalWindow = num(0, 3000, 300);
    apply_config();
  } else if (n == "seed") {
    seed_ = static_cast<std::uint64_t>(num(0, 2147483647, 0));
    if (seed_) searcher_.set_seed(seed_);
    policy_.new_game(seed_);
  } else if (n == "clear book") {
    coord_.book().clear();
  } else if (n == "multipv") {
    multiPV_ = num(1, 10, 1);
    apply_config();
  } else if (n == "ownbook") {
    ownBook_ = on;
  } else if (n == "bookfile") {
    if (!value.empty() && value != "<empty>") {
      int bad = 0;
      const int added = coord_.book().load_file(value, &bad);
      print("info string book file " + value + ": " + (added < 0 ? "cannot open" : std::to_string(added) + " lines loaded, " + std::to_string(bad) + " skipped"));
    }
  } else if (n == "move overhead") {
    searcher_.set_move_overhead(num(0, 5000, 30));
  } else if (n.rfind("weight ", 0) == 0) {
    const std::string which = n.substr(7);
    for (int i = 0; i < AGENT_NB; ++i)
      if (which == Coordinator::agent_name(i)) {
        userWeights_[i] = num(0, 300, 100);
        apply_config();
      }
  }
}

void Uci::cmd_position(const std::vector<std::string>& t) {
  size_t i = 1;
  Position p;
  if (i < t.size() && t[i] == "startpos") {
    p.set_fen(Position::START_FEN, chess960_);
    ++i;
  } else if (i < t.size() && t[i] == "fen") {
    std::string fen;
    ++i;
    for (; i < t.size() && t[i] != "moves"; ++i) fen += (fen.empty() ? "" : " ") + t[i];
    if (!p.set_fen(fen, chess960_)) {
      print("info string invalid fen: " + fen);
      return;
    }
  } else {
    return;
  }
  if (i < t.size() && t[i] == "moves") {
    for (++i; i < t.size(); ++i) {
      const Move m = move_from_uci(p, t[i]);
      if (m == MOVE_NONE) {
        print("info string illegal move " + t[i]);
        break;
      }
      p.do_move(m);
    }
  }
  pos_ = p;
}

std::string Uci::pv_string(const Position& root, const std::vector<Move>& pv) const {
  Position p = root;
  std::string s;
  for (Move m : pv) {
    s += (s.empty() ? "" : " ") + p.to_uci(m);
    p.do_move(m);
  }
  return s;
}

std::string Uci::score_string(const SearchInfo& si) const {
  std::string s;
  if (std::abs(si.score) >= VALUE_MATE_IN_MAX_PLY) {
    const int moves = (VALUE_MATE - std::abs(si.score) + 1) / 2;
    s = "score mate " + std::to_string(si.score > 0 ? moves : -moves);
  } else {
    s = "score cp " + std::to_string(si.score);
  }
  if (si.lowerbound) s += " lowerbound";
  if (si.upperbound) s += " upperbound";
  return s;
}

void Uci::start_search(const SearchLimits& limits) {
  stop_search();
  searchRoot_ = pos_;
  searchInfinite_ = limits.infinite;
  searcher_.arm();
  worker_ = std::thread([this, limits]() {
    auto info = [this](const SearchInfo& si) {
      std::ostringstream ss;
      const std::int64_t t = std::max<std::int64_t>(si.timeMs, 1);
      ss << "info depth " << si.depth << " seldepth " << si.seldepth << " multipv " << si.multipv << ' '
         << score_string(si) << " nodes " << si.nodes << " nps " << (si.nodes * 1000 / t) << " hashfull "
         << si.hashfull << " time " << si.timeMs << " pv " << pv_string(searchRoot_, si.pv);
      print(ss.str());
    };
    const SearchResult r = searcher_.search(searchRoot_, limits, info);
    // Offline training aid: the policy may swap in a weaker LEGAL candidate from the search's own root lines.
    Move played = r.best;
    if (policy_.config().enabled && !limits.infinite) {
      played = policy_.choose(searchRoot_, r.best, searcher_.candidates());
      if (played != r.best) {
        const MistakeRecord& rec = policy_.log().back();
        print("info string deliberate inaccuracy " + std::to_string(policy_.used()) + " loss " + std::to_string(rec.loss) + " cp");
      }
    }
    std::string out = "bestmove " + searchRoot_.to_uci(played);
    if (played == r.best && r.ponder != MOVE_NONE) {
      Position p = searchRoot_;
      p.do_move(r.best);
      out += " ponder " + p.to_uci(r.ponder);
    }
    print(out);
  });
}

void Uci::cmd_go(const std::vector<std::string>& t) {
  SearchLimits lim;
  Position probe = pos_;
  for (size_t i = 1; i < t.size(); ++i) {
    const std::string& k = t[i];
    auto next = [&]() -> long long { return i + 1 < t.size() ? std::atoll(t[++i].c_str()) : 0; };
    if (k == "wtime") lim.time[WHITE] = next();
    else if (k == "btime") lim.time[BLACK] = next();
    else if (k == "winc") lim.inc[WHITE] = next();
    else if (k == "binc") lim.inc[BLACK] = next();
    else if (k == "movestogo") lim.movestogo = static_cast<int>(next());
    else if (k == "movetime") lim.movetime = next();
    else if (k == "depth") lim.depth = static_cast<int>(next());
    else if (k == "nodes") lim.nodes = static_cast<std::uint64_t>(next());
    else if (k == "infinite") lim.infinite = true;
    else if (k == "perft") {
      cmd_perft(static_cast<int>(next()));
      return;
    } else if (k == "searchmoves") {
      while (i + 1 < t.size()) {
        const Move m = move_from_uci(probe, t[i + 1]);
        if (m == MOVE_NONE) break;
        lim.searchmoves.push_back(m);
        ++i;
      }
    }
  }

  // Play controls: depth and time caps (analysis with "infinite" is never capped).
  if (!lim.infinite) {
    if (cfg_.depthLimit > 0) lim.depth = lim.depth ? std::min(lim.depth, cfg_.depthLimit) : cfg_.depthLimit;
    if (cfg_.thinkTimeMs > 0) {
      std::int64_t cap = cfg_.thinkTimeMs;
      const std::int64_t mine = lim.time[pos_.side_to_move()];
      if (mine > 0) cap = std::min<std::int64_t>(cap, std::max<std::int64_t>(mine / 2, 10));
      if (lim.movetime > 0) lim.movetime = std::min(lim.movetime, cap);
      else if (!lim.depth && !lim.nodes) lim.movetime = cap;
    }
  }

  // Opening book (only for real games, not for analysis)
  if (ownBook_ && !lim.infinite && !lim.depth && !lim.nodes && lim.searchmoves.empty() && pos_.fullmove() <= 15 &&
      !pos_.chess960()) {
    const Move bm = coord_.book().probe(pos_, bookRng_);
    if (bm != MOVE_NONE) {
      MoveList legal;
      generate_legal(pos_, legal);
      if (legal.contains(bm)) {
        stop_search();
        print("info string book move");
        print("bestmove " + pos_.to_uci(bm));
        return;
      }
    }
  }
  start_search(lim);
}

void Uci::cmd_perft(int depth) {
  Position p = pos_;
  MoveList ml;
  generate_legal(p, ml);
  std::uint64_t total = 0;
  const auto t0 = std::chrono::steady_clock::now();
  for (const ExtMove& em : ml) {
    p.do_move(em.move);
    const std::uint64_t n = depth <= 1 ? 1 : perft(p, depth - 1);
    p.undo_move(em.move);
    total += n;
    print(pos_.to_uci(em.move) + ": " + std::to_string(n));
  }
  const auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - t0).count();
  print("");
  print("Nodes searched: " + std::to_string(total) + " (" + std::to_string(ms) + " ms)");
}

void Uci::cmd_bench(int depth) {
  stop_search();
  tt_.clear();
  searcher_.clear();
  const PlayConfig saved = cfg_;
  cfg_.limitStrength = false;
  cfg_.mistakes.enabled = false;
  apply_config();
  std::uint64_t nodes = 0;
  const auto t0 = std::chrono::steady_clock::now();
  for (const char* fen : kBenchFens) {
    Position p;
    p.set_fen(fen);
    SearchLimits lim;
    lim.depth = depth;
    searcher_.arm();
    const SearchResult r = searcher_.search(p, lim);
    nodes += r.nodes;
    print(std::string("bench ") + fen + " -> " + p.to_uci(r.best) + " depth " + std::to_string(r.depth) +
          " nodes " + std::to_string(r.nodes));
  }
  const auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - t0).count();
  print("Nodes searched: " + std::to_string(nodes));
  print("Time: " + std::to_string(ms) + " ms, " + std::to_string(nodes * 1000 / std::max<long long>(ms, 1)) + " nps");
  cfg_ = saved;
  apply_config();
}

void Uci::cmd_pgn(const std::string& path) {
  std::ifstream f(path, std::ios::binary);
  if (!f) {
    print("info string cannot open " + path);
    return;
  }
  std::stringstream buf;
  buf << f.rdbuf();
  const auto games = parse_pgn(buf.str());
  int n = 0;
  for (const PgnGame& g : games) {
    Position p;
    p.set_fen(g.startFen, g.chess960);
    for (Move m : g.moves) p.do_move(m);
    print("game " + std::to_string(++n) + ": " + g.tag("White") + " - " + g.tag("Black") + " " + g.result + ", " +
          std::to_string(g.moves.size()) + " plies" + (g.error.empty() ? "" : ", ERROR: " + g.error));
    print("  final fen " + p.fen());
  }
  print("games read: " + std::to_string(games.size()));
}

bool Uci::execute(const std::string& line) {
  const std::vector<std::string> t = split(line);
  if (t.empty()) return true;
  const std::string& cmd = t[0];
  if (cmd == "uci") {
    cmd_uci();
  } else if (cmd == "isready") {
    print("readyok");
  } else if (cmd == "ucinewgame") {
    stop_search();
    tt_.clear();
    searcher_.clear();
    policy_.new_game(seed_ ? seed_ : std::random_device{}());
    pos_.set_fen(Position::START_FEN, chess960_);
  } else if (cmd == "setoption") {
    cmd_setoption(t);
  } else if (cmd == "position") {
    stop_search();
    cmd_position(t);
  } else if (cmd == "go") {
    cmd_go(t);
  } else if (cmd == "stop") {
    searcher_.stop();
  } else if (cmd == "quit") {
    stop_search();
    return false;
  } else if (cmd == "d") {
    print(pos_.pretty());
  } else if (cmd == "eval") {
    print(coord_.explain(pos_));
  } else if (cmd == "perft") {
    cmd_perft(t.size() > 1 ? std::atoi(t[1].c_str()) : 5);
  } else if (cmd == "bench") {
    cmd_bench(t.size() > 1 ? std::atoi(t[1].c_str()) : 10);
  } else if (cmd == "pgn" && t.size() > 1) {
    cmd_pgn(line.substr(line.find(t[1])));
  } else if (cmd == "pgnscan" && t.size() > 1) {
    cmd_pgnscan(t[1], t.size() > 2 ? std::atoi(t[2].c_str()) : 24, t.size() > 3 ? std::atoi(t[3].c_str()) : 0);
  } else if (cmd == "fen" || cmd == "patterns" || cmd == "evaljson" || cmd == "mistakes" || cmd == "config") {
    cmd_json_info(cmd);
  } else if (cmd == "san") {
    MoveList legal;
    Position p = pos_;
    generate_legal(p, legal);
    std::string s;
    for (const ExtMove& em : legal) s += move_to_san(p, em.move) + " ";
    print(s);
  } else {
    print("info string unknown command: " + cmd);
  }
  return true;
}

}  // namespace aegis
