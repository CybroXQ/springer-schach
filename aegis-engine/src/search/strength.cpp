#include "search/strength.hpp"

#include <algorithm>
#include <cctype>

namespace aegis {

StrengthParams strength_for_elo(int elo) {
  StrengthParams p;
  elo = std::clamp(elo, ELO_MIN, ELO_MAX);
  p.elo = elo;
  if (elo >= 2850) return p;  // full strength
  p.limited = true;
  struct Step {
    int upTo;
    int depth;
  };
  static const Step steps[] = {{600, 1},  {800, 2},  {1000, 3}, {1200, 4},  {1400, 5},  {1600, 6},
                               {1800, 8}, {2000, 10}, {2200, 12}, {2400, 15}, {2600, 18}, {2850, 0}};
  for (const Step& s : steps)
    if (elo <= s.upTo) {
      p.maxDepth = s.depth;
      break;
    }
  p.multiPV = std::clamp((2800 - elo) / 350 + 1, 1, 6);
  p.temperature = std::clamp((2800 - elo) / 8, 0, 300);
  p.maxLoss = std::clamp((2800 - elo) / 3, 0, 800);
  return p;
}

const std::vector<Profile>& profiles() {
  static const std::vector<Profile> list = {{"Beginner", 800},  {"Casual", 1200}, {"Club", 1600},
                                            {"Advanced", 2000}, {"Master", 2400}, {"Full", ELO_MAX}};
  return list;
}

int profile_elo(const std::string& name) {
  auto lower = [](std::string s) {
    for (char& c : s) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
    return s;
  };
  for (const Profile& p : profiles())
    if (lower(p.name) == lower(name)) return p.elo;
  return -1;
}

}  // namespace aegis
