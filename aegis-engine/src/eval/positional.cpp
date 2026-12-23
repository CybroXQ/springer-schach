// Positional agent: piece placement, pawn structure and piece activity.
#include "eval/agent.hpp"

namespace aegis {

namespace {

struct PstTables {
  int mg[PIECE_TYPE_NB][64];
  int eg[PIECE_TYPE_NB][64];
  PstTables() {
    static const int kingFileMg[8] = {6, 16, 8, -8, -10, 4, 18, 8};
    static const int pawnMg[8] = {0, 0, 1, 4, 10, 20, 35, 0};
    static const int pawnEg[8] = {0, 0, 3, 8, 16, 30, 50, 0};
    for (int pt = 0; pt < PIECE_TYPE_NB; ++pt)
      for (int s = 0; s < 64; ++s) mg[pt][s] = eg[pt][s] = 0;
    for (Square s = A1; s <= H8; ++s) {
      const int f = file_of(s), r = rank_of(s);
      const int fd = std::min(f, 7 - f), rd = std::min(r, 7 - r);
      mg[KNIGHT][s] = 9 * (fd + rd) - 24;
      eg[KNIGHT][s] = 8 * (fd + rd) - 22;
      mg[BISHOP][s] = 4 * (fd + rd) - 10;
      eg[BISHOP][s] = 3 * (fd + rd) - 8;
      mg[ROOK][s] = 2 * fd - 3;
      eg[ROOK][s] = 0;
      mg[QUEEN][s] = 2 * (fd + rd) - 6;
      eg[QUEEN][s] = 4 * (fd + rd) - 12;
      mg[KING][s] = kingFileMg[f] - 28 * r;
      eg[KING][s] = 10 * (fd + rd) - 30;
      mg[PAWN][s] = pawnMg[r] + (r >= 1 && r <= 3 && fd >= 2 ? (fd - 1) * 3 : 0) - (fd == 0 ? 4 : 0);
      eg[PAWN][s] = pawnEg[r];
    }
  }
};

const PstTables& pst() {
  static const PstTables t;
  return t;
}

constexpr int MobMg[PIECE_TYPE_NB] = {0, 0, 4, 5, 2, 1, 0};
constexpr int MobEg[PIECE_TYPE_NB] = {0, 0, 4, 5, 4, 2, 0};
constexpr int MobBase[PIECE_TYPE_NB] = {0, 0, 4, 6, 7, 13, 0};
constexpr int ConnectedBonus[8] = {0, 0, 4, 6, 10, 18, 30, 0};

}  // namespace

EvalTerms PositionalAgent::side(const EvalContext& ctx, Color c) const {
  const Position& pos = ctx.pos;
  const Color them = c ^ 1;
  const Bitboard ourPawns = pos.pieces(c, PAWN), theirPawns = pos.pieces(them, PAWN);
  const Bitboard occ = pos.pieces();
  EvalTerms t;

  // Piece-square tables
  for (PieceType pt = PAWN; pt <= KING; ++pt) {
    Bitboard b = pos.pieces(c, pt);
    while (b) {
      Square s = pop_lsb(b);
      Square idx = c == WHITE ? s : s ^ 56;
      t.mg += pst().mg[pt][idx];
      t.eg += pst().eg[pt][idx];
    }
  }

  // Pawn structure
  Bitboard b = ourPawns;
  while (b) {
    const Square s = pop_lsb(b);
    const int f = file_of(s), r = relative_rank(c, s);
    const Bitboard neighbours = AdjacentFilesBB[f] & ourPawns;
    const bool isolated = !neighbours;
    const bool doubled = (ourPawns & ForwardFileBB[c][s]) != 0;
    const bool supported = (PawnAttacks[them][s] & ourPawns) != 0;
    const bool phalanx = (neighbours & rank_bb(rank_of(s))) != 0;
    if (isolated) {
      t.mg -= 9;
      t.eg -= 14;
    }
    if (doubled) {
      t.mg -= 8;
      t.eg -= 18;
    }
    if (supported || phalanx) {
      const int bonus = ConnectedBonus[r] + (supported ? 2 : 0);
      t.mg += bonus;
      t.eg += bonus * 3 / 2;
    }
    if (!supported && !phalanx) {
      // Backward: no friendly pawn beside or behind, and the stop square is covered by an enemy pawn.
      const Bitboard behind = AdjacentFilesBB[f] & ~ForwardRanksBB[c][rank_of(s)];
      const Square stop = c == WHITE ? s + 8 : s - 8;
      if (!(ourPawns & behind) && (PawnAttacks[c][stop] & theirPawns)) {
        t.mg -= 6;
        t.eg -= 10;
      }
    }
  }

  // Mobility, outposts, rook placement
  const Bitboard area = ~(ourPawns | sq_bb(pos.king_square(c)) | ctx.attackedBy[them][PAWN]);
  for (PieceType pt = KNIGHT; pt <= QUEEN; ++pt) {
    Bitboard pcs = pos.pieces(c, pt);
    while (pcs) {
      const Square s = pop_lsb(pcs);
      const int cnt = popcount(attacks_bb(pt, s, occ) & area);
      t.mg += (cnt - MobBase[pt]) * MobMg[pt];
      t.eg += (cnt - MobBase[pt]) * MobEg[pt];

      if (pt == KNIGHT || pt == BISHOP) {
        const int rr = relative_rank(c, s);
        if (rr >= 3 && rr <= 5 && (PawnAttacks[them][s] & ourPawns) && !(PawnAttackSpan[c][s] & theirPawns)) {
          t.mg += pt == KNIGHT ? 18 : 9;
          t.eg += pt == KNIGHT ? 10 : 5;
        }
      } else if (pt == ROOK) {
        const Bitboard file = file_bb(file_of(s));
        if (!(ourPawns & file)) {
          if (!(theirPawns & file)) {
            t.mg += 18;
            t.eg += 10;
          } else {
            t.mg += 9;
            t.eg += 6;
          }
        }
        if (relative_rank(c, s) == 6 &&
            (relative_rank(c, pos.king_square(them)) == 7 || (theirPawns & rank_bb(rank_of(s))))) {
          t.mg += 16;
          t.eg += 24;
        }
      }
    }
  }

  if (pos.count(c, BISHOP) >= 2) {
    t.mg += 22;
    t.eg += 40;
  }
  return t;
}

}  // namespace aegis
