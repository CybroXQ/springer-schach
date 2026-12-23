// Endgame agent: passed pawns, king activity, mop-up, drawish material.
#include "eval/agent.hpp"

namespace aegis {

namespace {

constexpr int PassedMg[8] = {0, 3, 6, 12, 22, 40, 65, 0};
constexpr int PassedEg[8] = {0, 8, 15, 30, 55, 90, 140, 0};

int center_distance(Square s) {
  return std::max({3 - file_of(s), file_of(s) - 4, 0}) + std::max({3 - rank_of(s), rank_of(s) - 4, 0});
}

}  // namespace

EvalTerms EndgameAgent::side(const EvalContext& ctx, Color c) const {
  const Position& pos = ctx.pos;
  const Color them = c ^ 1;
  const Bitboard ourPawns = pos.pieces(c, PAWN), theirPawns = pos.pieces(them, PAWN);
  const Square ourKing = pos.king_square(c), theirKing = pos.king_square(them);
  const bool theyHaveOnlyPawns = ctx.nonPawnMaterial[them] == 0;
  EvalTerms t;

  Bitboard b = ourPawns;
  while (b) {
    const Square s = pop_lsb(b);
    if (theirPawns & PassedPawnMask[c][s]) continue;
    if (ourPawns & ForwardFileBB[c][s]) continue;  // the front pawn of a doubled pair carries it
    const int r = relative_rank(c, s);
    const Square stop = c == WHITE ? s + 8 : s - 8;
    int mg = PassedMg[r], eg = PassedEg[r];

    if (pos.piece_on(stop) != NO_PIECE) {
      mg = mg * 6 / 10;
      eg = eg * 6 / 10;
    } else if (!(ctx.attackedBy[them][NO_PIECE_TYPE] & sq_bb(stop))) {
      mg += r * 2;
      eg += r * 4;
    }
    if (r >= 3) {  // king distance to the stop square decides many endgames
      eg += (std::min(5, distance(theirKing, stop)) - std::min(5, distance(ourKing, stop))) * 2 * r;
    }
    if (ourPawns & PawnAttacks[them][s]) {  // protected passer
      mg += 3;
      eg += r * 3;
    }
    const Bitboard behind = ForwardFileBB[them][s] & pos.pieces(c, ROOK);
    if (behind) eg += 12;
    // Rule of the square: the enemy king cannot catch the pawn and has no pieces to help.
    if (theyHaveOnlyPawns) {
      const Square promo = make_square(file_of(s), c == WHITE ? 7 : 0);
      int steps = 7 - r - (r == 1 ? 1 : 0);
      const int kingDist = distance(theirKing, promo) - (pos.side_to_move() == them ? 1 : 0);
      if (kingDist > steps && distance(ourKing, promo) > 0 && !(pos.pieces() & ForwardFileBB[c][s]))
        eg += 450;
    }
    t.mg += mg;
    t.eg += eg;
  }

  // Mop-up: drive a lone king into a corner when far ahead
  if (!theirPawns && ctx.nonPawnMaterial[c] - ctx.nonPawnMaterial[them] >= 450) {
    t.eg += 12 * center_distance(theirKing) + 6 * (14 - manhattan(ourKing, theirKing));
  }
  return t;
}

int EndgameAgent::scale_factor(const EvalContext& ctx, int egScore) const {
  const Position& pos = ctx.pos;
  const int pawnsW = ctx.pawnCount[WHITE], pawnsB = ctx.pawnCount[BLACK];

  if (pawnsW + pawnsB == 0) {
    if (pos.insufficient_material()) return 0;
    // K+N+N versus a bare king cannot be forced
    if (!pos.by_type(BISHOP) && !pos.by_type(ROOK) && !pos.by_type(QUEEN) && popcount(pos.by_type(KNIGHT)) == 2 &&
        (ctx.nonPawnMaterial[WHITE] == 0 || ctx.nonPawnMaterial[BLACK] == 0))
      return 0;
    const Color winner = egScore > 0 ? WHITE : BLACK;
    const int adv = ctx.nonPawnMaterial[winner] - ctx.nonPawnMaterial[winner ^ 1];
    if (adv <= 330) return 16;  // a single minor piece up without pawns is a draw in practice
  }

  // Opposite-coloured bishops only
  if (popcount(pos.by_type(BISHOP)) == 2 && popcount(pos.pieces(WHITE, BISHOP)) == 1 &&
      popcount(pos.pieces(BLACK, BISHOP)) == 1 && !pos.by_type(KNIGHT) && !pos.by_type(ROOK) && !pos.by_type(QUEEN)) {
    const bool wLight = (pos.pieces(WHITE, BISHOP) & LightSquares) != 0;
    const bool bLight = (pos.pieces(BLACK, BISHOP) & LightSquares) != 0;
    if (wLight != bLight) return std::abs(pawnsW - pawnsB) >= 2 ? 44 : 32;
  }

  // The stronger side has no pawns left but only a small material edge
  const Color strong = egScore > 0 ? WHITE : BLACK;
  if (ctx.pawnCount[strong] == 0 && ctx.nonPawnMaterial[strong] - ctx.nonPawnMaterial[strong ^ 1] <= 330 &&
      ctx.pawnCount[strong ^ 1] > 0)
    return 24;
  return 64;
}

int EndgameAgent::move_bonus(const Position& pos, Move m, bool) const {
  const Color us = pos.side_to_move();
  if (type_of(pos.piece_on(m.from())) != PAWN) return 0;
  const Color them = us ^ 1;
  if (!(pos.pieces(them, PAWN) & PassedPawnMask[us][m.from()])) return 100 + 30 * relative_rank(us, m.to());
  return 0;
}

}  // namespace aegis
