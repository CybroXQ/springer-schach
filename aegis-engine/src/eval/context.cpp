#include "eval/agent.hpp"

namespace aegis {

EvalContext::EvalContext(const Position& p) : pos(p) {
  const Bitboard occ = p.pieces();
  int ph = 0;
  for (Color c : {WHITE, BLACK}) {
    for (auto& b : attackedBy[c]) b = 0;
    attackedBy[c][PAWN] = pawn_attacks_bb(c, p.pieces(c, PAWN));
    for (PieceType pt = KNIGHT; pt <= QUEEN; ++pt) {
      Bitboard b = p.pieces(c, pt);
      Bitboard att = 0;
      while (b) att |= attacks_bb(pt, pop_lsb(b), occ);
      attackedBy[c][pt] = att;
    }
    Square ks = p.king_square(c);
    attackedBy[c][KING] = KingAttacks[ks];
    attackedBy[c][NO_PIECE_TYPE] = attackedBy[c][PAWN] | attackedBy[c][KNIGHT] | attackedBy[c][BISHOP] |
                                   attackedBy[c][ROOK] | attackedBy[c][QUEEN] | attackedBy[c][KING];
    kingZone[c] = KingAttacks[ks] | sq_bb(ks);
    nonPawnMaterial[c] = p.non_pawn_material(c);
    pawnCount[c] = p.count(c, PAWN);
    ph += p.count(c, KNIGHT) + p.count(c, BISHOP) + 2 * p.count(c, ROOK) + 4 * p.count(c, QUEEN);
  }
  phase = std::min(ph, MAX_PHASE);
}

}  // namespace aegis
