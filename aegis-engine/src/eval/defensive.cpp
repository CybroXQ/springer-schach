// Defensive agent: king safety, own pieces under threat, defensive resources.
#include "eval/agent.hpp"

namespace aegis {

namespace {
constexpr int AttackWeight[PIECE_TYPE_NB] = {0, 0, 2, 2, 3, 5, 0};
}

EvalTerms DefensiveAgent::side(const EvalContext& ctx, Color c) const {
  const Position& pos = ctx.pos;
  const Color them = c ^ 1;
  const Bitboard ourPawns = pos.pieces(c, PAWN), theirPawns = pos.pieces(them, PAWN);
  const Bitboard occ = pos.pieces();
  const Square ks = pos.king_square(c);
  EvalTerms t;

  // Pawn shield and storm in front of the king
  const int kf = std::clamp(file_of(ks), 1, 6);
  const Bitboard ahead = ForwardRanksBB[c][rank_of(ks)];
  int penalty = 0;
  for (int f = kf - 1; f <= kf + 1; ++f) {
    const Bitboard mine = ourPawns & file_bb(f) & ahead;
    if (!mine) {
      penalty += f == file_of(ks) ? 20 : 14;
    } else {
      const Square p = c == WHITE ? lsb(mine) : msb(mine);
      const int d = std::abs(rank_of(p) - rank_of(ks));
      penalty += d == 1 ? 0 : d == 2 ? 5 : 12;
    }
    const Bitboard theirs = theirPawns & file_bb(f) & ahead;
    if (theirs) {
      const Square e = c == WHITE ? lsb(theirs) : msb(theirs);
      const int d = std::abs(rank_of(e) - rank_of(ks));
      penalty += d <= 2 ? 10 : d == 3 ? 5 : 0;
    }
  }
  t.mg -= penalty;

  // Attackers on the king zone
  const Bitboard zone = ctx.kingZone[c];
  int units = 0, attackers = 0;
  for (PieceType pt = KNIGHT; pt <= QUEEN; ++pt) {
    Bitboard b = pos.pieces(them, pt);
    while (b) {
      const Square s = pop_lsb(b);
      const Bitboard hit = attacks_bb(pt, s, occ) & zone;
      if (hit) {
        ++attackers;
        units += AttackWeight[pt] + popcount(hit);
      }
    }
  }
  if (attackers >= 2 || (attackers == 1 && pos.count(them, QUEEN) > 0)) {
    const int u = std::min(units, 30);
    t.mg -= u * u / 6;
    t.eg -= u * u / 48;
  }

  // Defensive resources near the king
  const Bitboard defenders = zone & (ctx.attackedBy[c][KNIGHT] | ctx.attackedBy[c][BISHOP] |
                                     ctx.attackedBy[c][ROOK] | ctx.attackedBy[c][QUEEN]);
  t.mg += 2 * std::min(popcount(defenders), 6);

  // Own pieces under threat
  const Bitboard ours = pos.pieces(c) & ~ourPawns & ~pos.pieces(c, KING);
  const Bitboard attacked = ours & ctx.attackedBy[them][NO_PIECE_TYPE];
  Bitboard hanging = attacked & ~ctx.attackedBy[c][NO_PIECE_TYPE];
  while (hanging) {
    const Square s = pop_lsb(hanging);
    const int v = PieceValueMg[type_of(pos.piece_on(s))];
    t.mg -= v / 16;
    t.eg -= v / 16;
  }
  t.mg -= 2 * popcount(ours & ~ctx.attackedBy[c][NO_PIECE_TYPE] & ~attacked);  // loose pieces
  t.mg += 2 * popcount(ours & ctx.attackedBy[c][PAWN]);
  return t;
}

}  // namespace aegis
