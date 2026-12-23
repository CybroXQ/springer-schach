// Strategic agent: long-term plans (space, centre, bad pieces, pawn storms, pawn majorities).
#include "eval/agent.hpp"

namespace aegis {

EvalTerms StrategicAgent::side(const EvalContext& ctx, Color c) const {
  const Position& pos = ctx.pos;
  const Color them = c ^ 1;
  const Bitboard ourPawns = pos.pieces(c, PAWN), theirPawns = pos.pieces(them, PAWN);
  EvalTerms t;

  // Space: safe squares on the central files in our half, counted when pieces are still on the board.
  const Bitboard centralFiles = file_bb(2) | file_bb(3) | file_bb(4) | file_bb(5);
  const Bitboard ownHalf = c == WHITE ? (rank_bb(1) | rank_bb(2) | rank_bb(3)) : (rank_bb(6) | rank_bb(5) | rank_bb(4));
  const int space = popcount(centralFiles & ownHalf & ~ourPawns & ~ctx.attackedBy[them][PAWN]);
  const int pieces = pos.count(c, KNIGHT) + pos.count(c, BISHOP) + pos.count(c, ROOK) + pos.count(c, QUEEN);
  t.mg += space * std::min(pieces, 8) / 4;

  // Control of the centre
  t.mg += 3 * popcount(ctx.attackedBy[c][PAWN] & CenterSquares) +
          popcount(ctx.attackedBy[c][NO_PIECE_TYPE] & ~ctx.attackedBy[c][PAWN] & CenterSquares);

  // Bad bishops: own pawns fixed on the bishop's colour
  Bitboard bishops = pos.pieces(c, BISHOP);
  while (bishops) {
    const Square s = pop_lsb(bishops);
    const Bitboard colourSquares = (sq_bb(s) & DarkSquares) ? DarkSquares : LightSquares;
    const int bad = popcount(ourPawns & colourSquares);
    t.mg -= bad * 2;
    t.eg -= bad * 3;
    if (bad >= 5) t.mg -= 6;
  }

  // Pawn storm when the kings are on opposite wings
  const Square myKing = pos.king_square(c), theirKing = pos.king_square(them);
  if (std::abs(file_of(myKing) - file_of(theirKing)) >= 3) {
    Bitboard p = ourPawns;
    while (p) {
      const Square s = pop_lsb(p);
      if (std::abs(file_of(s) - file_of(theirKing)) <= 2) t.mg += std::max(0, relative_rank(c, s) - 2) * 4;
    }
  }

  // Pawn majority on a wing in the endgame: future passed pawn
  static const Bitboard wings[2] = {file_bb(0) | file_bb(1) | file_bb(2) | file_bb(3),
                                    file_bb(4) | file_bb(5) | file_bb(6) | file_bb(7)};
  for (Bitboard wing : wings) {
    const int diff = popcount(ourPawns & wing) - popcount(theirPawns & wing);
    if (diff > 0 && popcount(theirPawns & wing) > 0) t.eg += 6 * diff;
  }

  // Pieces protected by pawns are stable
  t.mg += 3 * popcount(pos.pieces(c) & (pos.by_type(KNIGHT, BISHOP)) & ctx.attackedBy[c][PAWN]);
  return t;
}

}  // namespace aegis
