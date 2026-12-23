#include "movegen.hpp"

namespace aegis {

namespace {

template <bool Caps>
void gen_pawn_moves(const Position& pos, MoveList& ml) {
  const Color us = pos.side_to_move(), them = us ^ 1;
  const int up = us == WHITE ? 8 : -8;
  const Bitboard pawns = pos.pieces(us, PAWN);
  const Bitboard rank7 = us == WHITE ? rank_bb(6) : rank_bb(1);
  const Bitboard rank3 = us == WHITE ? rank_bb(2) : rank_bb(5);
  const Bitboard empty = ~pos.pieces();
  const Bitboard enemies = pos.pieces(them);
  const Bitboard nonPromo = pawns & ~rank7, promo = pawns & rank7;
  auto push = [&](Bitboard b) { return us == WHITE ? (b << 8) : (b >> 8); };

  if constexpr (!Caps) {
    Bitboard single = push(nonPromo) & empty;
    Bitboard dbl = push(single & rank3) & empty;
    while (single) {
      Square to = pop_lsb(single);
      ml.add(Move(to - up, to));
    }
    while (dbl) {
      Square to = pop_lsb(dbl);
      ml.add(Move(to - 2 * up, to));
    }
  }

  Bitboard pp = push(promo) & empty;
  while (pp) {
    Square to = pop_lsb(pp), from = to - up;
    ml.add(Move(from, to, PROMOTION, QUEEN));
    if constexpr (!Caps) {
      ml.add(Move(from, to, PROMOTION, KNIGHT));
      ml.add(Move(from, to, PROMOTION, ROOK));
      ml.add(Move(from, to, PROMOTION, BISHOP));
    }
  }

  Bitboard b = nonPromo;
  while (b) {
    Square from = pop_lsb(b);
    Bitboard t = PawnAttacks[us][from] & enemies;
    while (t) ml.add(Move(from, pop_lsb(t)));
  }
  b = promo;
  while (b) {
    Square from = pop_lsb(b);
    Bitboard t = PawnAttacks[us][from] & enemies;
    while (t) {
      Square to = pop_lsb(t);
      ml.add(Move(from, to, PROMOTION, QUEEN));
      if constexpr (!Caps) {
        ml.add(Move(from, to, PROMOTION, KNIGHT));
        ml.add(Move(from, to, PROMOTION, ROOK));
        ml.add(Move(from, to, PROMOTION, BISHOP));
      }
    }
  }

  if (pos.ep_square() != SQ_NONE) {
    Bitboard a = PawnAttacks[them][pos.ep_square()] & pawns;
    while (a) ml.add(Move(pop_lsb(a), pos.ep_square(), EN_PASSANT));
  }
}

void gen_castling(const Position& pos, MoveList& ml) {
  const Color us = pos.side_to_move(), them = us ^ 1;
  const Square kfrom = pos.king_square(us);
  const Bitboard occ = pos.pieces();
  for (int side = 0; side < 2; ++side) {
    const int idx = (us == WHITE ? 0 : 2) + side;
    if (!(pos.castling_rights() & (1 << idx))) continue;
    const Square rfrom = pos.castling_rook(idx);
    if (pos.piece_on(rfrom) != make_piece(us, ROOK)) continue;
    const bool kingside = rfrom > kfrom;
    const Square kto = relative_square(us, kingside ? G1 : C1);
    const Square rto = relative_square(us, kingside ? F1 : D1);

    Bitboard path = (between_bb(kfrom, kto) | sq_bb(kto) | between_bb(rfrom, rto) | sq_bb(rto)) &
                    ~(sq_bb(kfrom) | sq_bb(rfrom));
    if (occ & path) continue;

    // The king may not cross an attacked square (the final square is checked after the move).
    bool safe = true;
    Bitboard transit = between_bb(kfrom, kto) | sq_bb(kto);
    while (transit) {
      Square s = pop_lsb(transit);
      if (pos.attackers_to(s) & pos.pieces(them)) {
        safe = false;
        break;
      }
    }
    if (!safe) continue;

    // Chess960: a rook beside the king may be pinned along the back rank, so that after it leaves,
    // the king would be exposed. do_move + illegal() catches this because it uses the new occupancy.
    ml.add(Move(kfrom, rfrom, CASTLING));
  }
}

template <bool Caps>
void gen_piece_moves(const Position& pos, MoveList& ml) {
  const Color us = pos.side_to_move(), them = us ^ 1;
  const Bitboard target = Caps ? pos.pieces(them) : ~pos.pieces(us);
  const Bitboard occ = pos.pieces();
  for (PieceType pt = KNIGHT; pt <= QUEEN; ++pt) {
    Bitboard b = pos.pieces(us, pt);
    while (b) {
      Square from = pop_lsb(b);
      Bitboard a = attacks_bb(pt, from, occ) & target;
      while (a) ml.add(Move(from, pop_lsb(a)));
    }
  }
  Square ksq = pos.king_square(us);
  Bitboard a = KingAttacks[ksq] & target;
  while (a) ml.add(Move(ksq, pop_lsb(a)));
  if constexpr (!Caps) { if (!pos.in_check()) gen_castling(pos, ml); }
}

}  // namespace

void generate_moves(const Position& pos, MoveList& ml) {
  ml.count = 0;
  gen_pawn_moves<false>(pos, ml);
  gen_piece_moves<false>(pos, ml);
}

void generate_captures(const Position& pos, MoveList& ml) {
  ml.count = 0;
  gen_pawn_moves<true>(pos, ml);
  gen_piece_moves<true>(pos, ml);
}

void generate_legal(Position& pos, MoveList& ml) {
  MoveList pseudo;
  generate_moves(pos, pseudo);
  ml.count = 0;
  for (const ExtMove& em : pseudo) {
    pos.do_move(em.move);
    bool ok = !pos.illegal();
    pos.undo_move(em.move);
    if (ok) ml.add(em.move);
  }
}

std::uint64_t perft(Position& pos, int depth) {
  if (depth == 0) return 1;
  MoveList ml;
  generate_moves(pos, ml);
  std::uint64_t nodes = 0;
  for (const ExtMove& em : ml) {
    pos.do_move(em.move);
    if (!pos.illegal()) nodes += depth == 1 ? 1 : perft(pos, depth - 1);
    pos.undo_move(em.move);
  }
  return nodes;
}

Move move_from_uci(Position& pos, const std::string& s) {
  if (s.size() < 4) return MOVE_NONE;
  MoveList ml;
  generate_legal(pos, ml);
  for (const ExtMove& em : ml)
    if (pos.to_uci(em.move) == s) return em.move;
  return MOVE_NONE;
}

}  // namespace aegis
