#pragma once
#include <iosfwd>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#include "core/notation.hpp"
#include "eval/coordinator.hpp"
#include "search/controls.hpp"
#include "search/search.hpp"
#include "search/tt.hpp"

namespace aegis {

// UCI front end. It talks to any GUI and is the only place that knows about text protocols;
// the engine itself (Position, Searcher, Coordinator) has no I/O.
class Uci {
 public:
  Uci(std::istream& in, std::ostream& out);
  ~Uci();

  void loop();                           // read commands until "quit" or end of input
  bool execute(const std::string& line);  // returns false after "quit"
  void wait_for_search();                // block until a running search has finished

 private:
  void cmd_uci();
  void cmd_setoption(const std::vector<std::string>& tokens);
  void cmd_position(const std::vector<std::string>& tokens);
  void cmd_go(const std::vector<std::string>& tokens);
  void cmd_perft(int depth);
  void cmd_bench(int depth);
  void cmd_pgn(const std::string& path);
  void start_search(const SearchLimits& limits);
  void stop_search();
  void apply_config();
  void cmd_pgnscan(const std::string& path, int maxPlies, int maxGames);
  void cmd_json_info(const std::string& what);
  void print(const std::string& s);
  std::string pv_string(const Position& root, const std::vector<Move>& pv) const;
  std::string score_string(const SearchInfo& si) const;

  std::istream& in_;
  std::ostream& out_;
  std::mutex outMutex_;

  Position pos_;
  Position searchRoot_;
  TranspositionTable tt_;
  Coordinator coord_;
  Searcher searcher_;
  std::thread worker_;
  PRNG bookRng_;

  bool searchInfinite_ = false;
  bool chess960_ = false;
  bool ownBook_ = true;
  int multiPV_ = 1;
  PlayConfig cfg_;
  MistakePolicy policy_;
  int userWeights_[AGENT_NB];
  std::uint64_t seed_ = 0;
};

}  // namespace aegis
