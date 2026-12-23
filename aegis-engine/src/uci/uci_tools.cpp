// Machine readable console commands used by the Python tools (not part of the UCI standard):
//   pgnscan <file> [maxplies]  one JSON object per game, moves validated by the engine's own move generator
//   patterns                   tactical and positional tags of the current position
//   evaljson                   per-agent evaluation of the current position
//   mistakes                   log of deliberate inaccuracies in the current game
//   config                     the effective play configuration
#include <cstdio>
#include <fstream>
#include <sstream>

#include "eval/patterns.hpp"
#include "uci/uci.hpp"

namespace aegis {

namespace {

std::string jesc(const std::string& s) {
  std::string o;
  o.reserve(s.size() + 2);
  for (unsigned char c : s) {
    switch (c) {
      case '"': o += "\\\""; break;
      case '\\': o += "\\\\"; break;
      case '\n': o += "\\n"; break;
      case '\r': o += "\\r"; break;
      case '\t': o += "\\t"; break;
      default:
        if (c < 0x20) {
          char b[8];
          snprintf(b, sizeof b, "\\u%04x", c);
          o += b;
        } else {
          o += static_cast<char>(c);
        }
    }
  }
  return o;
}

}  // namespace

void Uci::cmd_pgnscan(const std::string& path, int maxPlies, int maxGames) {
  std::stringstream buf;
  {
    std::ifstream f(path, std::ios::binary);   // closed again before any output, so callers may delete the file at once
    if (!f) {
      print("{\"error\":\"cannot open file\"}");
      return;
    }
    buf << f.rdbuf();
  }
  const std::vector<PgnGame> games = parse_pgn(buf.str());
  int emitted = 0;
  for (const PgnGame& g : games) {
    if (maxGames > 0 && emitted++ >= maxGames) break;
    Position p;
    std::ostringstream o;
    const bool ok = p.set_fen(g.startFen, g.chess960);
    o << "{\"headers\":{";
    bool first = true;
    for (const auto& kv : g.tags) {
      o << (first ? "" : ",") << "\"" << jesc(kv.first) << "\":\"" << jesc(kv.second) << "\"";
      first = false;
    }
    o << "},\"start_fen\":\"" << jesc(g.startFen) << "\",\"chess960\":" << (g.chess960 ? "true" : "false")
      << ",\"result\":\"" << jesc(g.result) << "\",\"error\":\"" << jesc(ok ? g.error : "invalid start fen") << "\"";
    std::string uci, san, fens;
    if (ok) {
      int ply = 0;
      for (Move m : g.moves) {
        san += (ply ? "," : "") + std::string("\"") + jesc(move_to_san(p, m)) + "\"";
        uci += (ply ? "," : "") + std::string("\"") + p.to_uci(m) + "\"";
        p.do_move(m);
        if (ply < maxPlies) fens += (ply ? "," : "") + std::string("\"") + p.fen() + "\"";
        ++ply;
      }
      o << ",\"final_fen\":\"" << p.fen() << "\"";
    }
    o << ",\"uci\":[" << uci << "],\"san\":[" << san << "],\"fens\":[" << fens << "]}";
    print(o.str());
  }
  print("{\"done\":true,\"games\":" + std::to_string(maxGames > 0 ? std::min<size_t>(games.size(), maxGames) : games.size()) + "}");
}

void Uci::cmd_json_info(const std::string& what) {
  if (what == "fen") {
    MoveList legal;
    generate_legal(pos_, legal);
    print("{\"fen\":\"" + pos_.fen() + "\",\"in_check\":" + (pos_.in_check() ? "true" : "false") + ",\"legal_moves\":" +
          std::to_string(legal.count) + "}");
  } else if (what == "patterns") {
    print(patterns_json(pos_));
  } else if (what == "evaljson") {
    print(coord_.explain_json(pos_));
  } else if (what == "mistakes") {
    std::ostringstream o;
    o << "{\"budget\":" << cfg_.mistakes.budget << ",\"used\":" << policy_.used() << ",\"log\":[";
    bool first = true;
    for (const MistakeRecord& r : policy_.log()) {
      o << (first ? "" : ",") << "{\"ply\":" << r.ply << ",\"loss\":" << r.loss << ",\"phase\":" << r.phase << "}";
      first = false;
    }
    o << "]}";
    print(o.str());
  } else if (what == "config") {
    const MistakeConfig& m = cfg_.mistakes;
    std::ostringstream o;
    o << "{\"style\":\"" << cfg_.style << "\",\"limit_strength\":" << (cfg_.limitStrength ? "true" : "false")
      << ",\"target_elo\":" << cfg_.targetElo << ",\"effective_elo\":" << cfg_.effective_elo() << ",\"min_elo\":" << cfg_.minElo
      << ",\"max_elo\":" << cfg_.maxElo << ",\"tactical_accuracy\":" << cfg_.tacticalAccuracy
      << ",\"positional_accuracy\":" << cfg_.positionalAccuracy << ",\"search_depth\":" << cfg_.depthLimit
      << ",\"think_time_ms\":" << cfg_.thinkTimeMs << ",\"risk\":" << cfg_.risk
      << ",\"contempt_cp\":" << contempt_for_risk(cfg_.risk) << ",\"mistakes\":{\"enabled\":"
      << (m.enabled ? "true" : "false") << ",\"budget\":" << m.budget << ",\"min_loss\":" << m.minLoss
      << ",\"max_loss\":" << m.maxLoss << ",\"frequency\":" << m.frequency << ",\"phases\":" << m.phases
      << ",\"min_ply\":" << m.minPly << ",\"eval_window\":" << m.evalWindow << "},\"weights\":{";
    for (int i = 0; i < AGENT_NB; ++i)
      o << (i ? "," : "") << "\"" << Coordinator::agent_name(i) << "\":" << coord_.weight(i);
    o << "}}";
    print(o.str());
  }
}

}  // namespace aegis
