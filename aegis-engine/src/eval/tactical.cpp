// Tactical agent: attacks on enemy pieces, pins, forks, discovered-attack potential,
// and a move-ordering hint that keeps sacrifices with check in the search.
#include "eval/agent.hpp"

namespace aegis {

EvalTerms TacticalAgent::side(const EvalContext& ctx, Color c) const {
  const Position& pos = ctx.pos;
  const Color them = c ^ 1;
  const Bitboard occ = pos.pieces();
  // Threats matter most when it is our turn to execute them.
  const int fac = pos.side_to_move() == c ? 4 : 2;
  EvalTerms t;
  int bonus = 0;

  const Bitboard enemyMinor = pos.pieces(them, KNIGHT, BISHOP);
  const Bitboard enemyRook = pos.pieces(them, ROOK);
  const Bitboard enemyQueen = pos.pieces(them, QUEEN);
  const Bitboard defendedByEnemy = ctx.attackedBy[them][NO_PIECE_TYPE];

  // Lower-valued attackers on higher-valued pieces
  const Bitboard byPawn = ctx.attackedBy[c][PAWN];
  const Bitboard byMinor = ctx.attackedBy[c][KNIGHT] | ctx.attackedBy[c][BISHOP];
  bonus += (popcount(byPawn & enemyMinor) * (320 - 100) + popcount(byPawn & enemyRook) * (500 - 100) +
            popcount(byPawn & enemyQueen) * (900 - 100)) / 6;
  bonus += (popcount(byMinor & enemyRook) * (500 - 330) + popcount(byMinor & enemyQueen) * (900 - 330)) / 6;
  bonus += popcount(ctx.attackedBy[c][ROOK] & enemyQueen) * (900 - 500) / 6;

  // Attacked and undefended enemy pieces
  Bitboard loose = (enemyMinor | enemyRook | enemyQueen) & ctx.attackedBy[c][NO_PIECE_TYPE] & ~defendedByEnemy;
  while (loose) {
    const Square s = pop_lsb(loose);
    bonus += SeeValue[type_of(pos.piece_on(s))] / 10;
  }

  // Forks by pawns and knights
  const Bitboard valuable = pos.pieces(them) & ~pos.pieces(them, PAWN);
  Bitboard pawns = pos.pieces(c, PAWN);
  while (pawns) {
    if (popcount(PawnAttacks[c][pop_lsb(pawns)] & valuable) >= 2) bonus += 25;
  }
  Bitboard knights = pos.pieces(c, KNIGHT);
  while (knights) {
    const Square s = pop_lsb(knights);
    const Bitboard targets = KnightAttacks[s] & (pos.pieces(them, KING) | enemyQueen | enemyRook |
                                                   ((enemyMinor | pos.pieces(them, PAWN)) & ~defendedByEnemy));
    if (popcount(targets) >= 2) bonus += 14;
  }

  // Pins and discovered-attack batteries against the enemy king
  const Square eks = pos.king_square(them);
  Bitboard sliders = (rook_attacks(eks, 0) & pos.pieces(c, ROOK, QUEEN)) |
                     (bishop_attacks(eks, 0) & pos.pieces(c, BISHOP, QUEEN));
  // A slider only counts for the line it actually moves along.
  while (sliders) {
    const Square s = pop_lsb(sliders);
    const PieceType pt = type_of(pos.piece_on(s));
    const bool rookLine = file_of(s) == file_of(eks) || rank_of(s) == rank_of(eks);
    if ((pt == ROOK && !rookLine) || (pt == BISHOP && rookLine)) continue;
    const Bitboard between = between_bb(eks, s) & occ;
    if (popcount(between) != 1) continue;
    if (between & pos.pieces(them)) {
      bonus += (between & pos.pieces(them, PAWN)) ? 4 : 10;  // pinned to the king
    } else {
      bonus += 10;  // own piece in front: discovered attack ready
    }
  }

  t.mg = bonus * fac / 4;
  t.eg = bonus * fac / 4 * 3 / 4;
  return t;
}

// Sacrificial moves (SEE < 0) that give check or hit the king zone are searched before ordinary
// losing captures; promotions and checks are kept near the front.
int TacticalAgent::move_bonus(const Position& pos, Move m, bool givesCheck) const {
  int b = 0;
  if (givesCheck) b += 300;
  if (m.type() == PROMOTION) b += 800;
  if (givesCheck && !pos.see_ge(m, 0)) b += 400;  // sacrifice with check
  return b;
}

}  // namespace aegis
