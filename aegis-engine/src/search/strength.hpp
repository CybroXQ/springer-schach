#pragma once
#include <string>
#include <vector>

namespace aegis {

// How the engine is weakened for a target Elo. Four independent levers are used so the play looks
// like a weaker player rather than a random one: a depth cap, a pool of candidate moves, a
// temperature that prefers better candidates, and a limit on how much worse than best a pick may be.
// The Elo numbers are nominal labels; see the strength benchmark for measured results.
struct StrengthParams {
  bool limited = false;
  int elo = 3000;
  int maxDepth = 0;      // 0 = unlimited
  int multiPV = 1;       // candidate lines considered at the root
  int temperature = 0;   // centipawns; higher = more random among the candidates
  int maxLoss = 0;       // never pick a move more than this many centipawns worse than the best
};

constexpr int ELO_MIN = 500;
constexpr int ELO_MAX = 3000;

StrengthParams strength_for_elo(int elo);

struct Profile {
  const char* name;
  int elo;  // ELO_MAX means full strength (not limited)
};
const std::vector<Profile>& profiles();
// Returns the Elo for a profile name (case-insensitive), or -1 if unknown.
int profile_elo(const std::string& name);

}  // namespace aegis
