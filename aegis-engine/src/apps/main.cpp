// Aegis chess engine entry point.
//   aegis                    UCI mode (talk to a GUI on stdin/stdout)
//   aegis bench [depth]      fixed search benchmark
//   aegis perft <depth> [fen]
//   aegis eval [fen]         evaluation breakdown per agent
//   aegis pgn <file>         validate a PGN file
#include <iostream>
#include <sstream>
#include <string>

#include "uci/uci.hpp"

using namespace aegis;

int main(int argc, char** argv) {
  std::ios::sync_with_stdio(false);
  init_bitboards();
  init_zobrist();

  Uci uci(std::cin, std::cout);
  if (argc > 1) {
    const std::string cmd = argv[1];
    std::string fen;
    for (int i = 3; i < argc; ++i) fen += (fen.empty() ? "" : " ") + std::string(argv[i]);
    if (cmd == "bench") {
      uci.execute(std::string("bench ") + (argc > 2 ? argv[2] : "10"));
    } else if (cmd == "perft") {
      if (!fen.empty()) uci.execute("position fen " + fen);
      uci.execute(std::string("perft ") + (argc > 2 ? argv[2] : "5"));
    } else if (cmd == "eval") {
      std::string f = argc > 2 ? std::string(argv[2]) : "";
      for (int i = 3; i < argc; ++i) f += " " + std::string(argv[i]);
      if (!f.empty()) uci.execute("position fen " + f);
      uci.execute("eval");
    } else if (cmd == "pgn" && argc > 2) {
      uci.execute(std::string("pgn ") + argv[2]);
    } else {
      std::cerr << "usage: aegis [bench [depth] | perft depth [fen] | eval [fen] | pgn file]\n";
      return 2;
    }
    uci.wait_for_search();
    return 0;
  }
  uci.loop();
  return 0;
}
