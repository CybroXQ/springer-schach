// Opening agent: development, castling and centre; opening theory itself lives in book.cpp.
#include "eval/agent.hpp"

namespace aegis {

EvalTerms OpeningAgent::side(const EvalContext& ctx, Color c) const {
  const Position& pos = ctx.pos;
  EvalTerms t;  // middlegame only: the opening matters less as pieces come off

  const Bitboard homeMinors = (sq_bb(relative_square(c, B1)) | sq_bb(relative_square(c, G1))) &
                              pos.pieces(c, KNIGHT);
  const Bitboard homeBishops = (sq_bb(relative_square(c, C1)) | sq_bb(relative_square(c, F1))) &
                               pos.pieces(c, BISHOP);
  const int undeveloped = popcount(homeMinors) + popcount(homeBishops);
  t.mg -= 12 * undeveloped;

  const Square ks = pos.king_square(c);
  const Square start = relative_square(c, E1);
  if (ks == start) {
    const bool canCastle = pos.castling_rights() & (c == WHITE ? (WHITE_OO | WHITE_OOO) : (BLACK_OO | BLACK_OOO));
    if (!canCastle && pos.count(c ^ 1, QUEEN) > 0) t.mg -= 25;  // stuck in the centre
  } else if (relative_rank(c, ks) == 0) {
    const int f = file_of(ks);
    if (f <= 2 || f >= 6) t.mg += 20;  // castled
  }

  // Central pawns
  const Bitboard ourPawns = pos.pieces(c, PAWN);
  const Bitboard centre = file_bb(3) | file_bb(4);
  t.mg += 10 * popcount(ourPawns & centre & rank_bb(c == WHITE ? 3 : 4));
  t.mg += 6 * popcount(ourPawns & centre & rank_bb(c == WHITE ? 4 : 3));

  if (undeveloped >= 2) {
    // Early queen sorties and edge-pawn moves while pieces are still at home
    const Square q = c == WHITE ? D1 : D8;
    Bitboard queens = pos.pieces(c, QUEEN);
    if (queens && !(queens & sq_bb(q))) t.mg -= 6 * undeveloped;
    t.mg -= 4 * popcount(ourPawns & (file_bb(0) | file_bb(7)) & ~rank_bb(c == WHITE ? 1 : 6));
    // Pawns on d2/e2 that still block the home bishops
    const Bitboard blockers = (sq_bb(relative_square(c, D2)) | sq_bb(relative_square(c, E2))) & ourPawns;
    if (homeBishops) t.mg -= 8 * popcount(blockers);
  }
  return t;
}

int OpeningAgent::move_bonus(const Position& pos, Move m, bool) const {
  const Color us = pos.side_to_move();
  if (m.type() == CASTLING) return 500;
  const Piece pc = pos.piece_on(m.from());
  const PieceType pt = type_of(pc);
  if ((pt == KNIGHT || pt == BISHOP) && relative_rank(us, m.from()) == 0 && relative_rank(us, m.to()) > 0) return 150;
  return 0;
}

}  // namespace aegis
