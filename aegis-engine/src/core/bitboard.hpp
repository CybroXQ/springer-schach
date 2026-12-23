#pragma once
#include "types.hpp"

namespace aegis {

constexpr Bitboard FileABB = 0x0101010101010101ULL;
constexpr Bitboard FileHBB = FileABB << 7;
constexpr Bitboard Rank1BB = 0xFFULL;
constexpr Bitboard Rank8BB = Rank1BB << 56;
constexpr Bitboard DarkSquares = 0xAA55AA55AA55AA55ULL;
constexpr Bitboard LightSquares = ~DarkSquares;
constexpr Bitboard CenterSquares = (1ULL << D4) | (1ULL << E4) | (1ULL << D5) | (1ULL << E5);

constexpr Bitboard file_bb(int f) { return FileABB << f; }
constexpr Bitboard rank_bb(int r) { return Rank1BB << (8 * r); }
constexpr Bitboard sq_bb(Square s) { return 1ULL << s; }

inline int popcount(Bitboard b) { return std::popcount(b); }
inline Square lsb(Bitboard b) { return std::countr_zero(b); }
inline Square msb(Bitboard b) { return 63 - std::countl_zero(b); }
inline Square pop_lsb(Bitboard& b) {
  Square s = lsb(b);
  b &= b - 1;
  return s;
}
constexpr bool more_than_one(Bitboard b) { return (b & (b - 1)) != 0; }

// Directions are expressed as square index deltas; edge wrap is masked out.
template <int D>
constexpr Bitboard shift(Bitboard b) {
  return D == 8    ? b << 8
         : D == -8 ? b >> 8
         : D == 1  ? (b & ~FileHBB) << 1
         : D == -1 ? (b & ~FileABB) >> 1
         : D == 9  ? (b & ~FileHBB) << 9
         : D == 7  ? (b & ~FileABB) << 7
         : D == -7 ? (b & ~FileHBB) >> 7
         : D == -9 ? (b & ~FileABB) >> 9
                   : 0;
}

constexpr Bitboard pawn_attacks_bb(Color c, Bitboard pawns) {
  return c == WHITE ? shift<9>(pawns) | shift<7>(pawns) : shift<-7>(pawns) | shift<-9>(pawns);
}

struct Magic {
  Bitboard mask;
  Bitboard magic;
  Bitboard* attacks;
  unsigned shift;
  unsigned index(Bitboard occ) const { return unsigned(((occ & mask) * magic) >> shift); }
};

extern Bitboard PawnAttacks[COLOR_NB][64];
extern Bitboard KnightAttacks[64];
extern Bitboard KingAttacks[64];
extern Bitboard BetweenBB[64][64];  // squares strictly between two aligned squares
extern Bitboard LineBB[64][64];     // full line through two aligned squares (incl. both)
extern Magic RookMagics[64];
extern Magic BishopMagics[64];

extern Bitboard AdjacentFilesBB[8];
extern Bitboard ForwardRanksBB[COLOR_NB][8];  // ranks strictly ahead of rank r for colour c
extern Bitboard ForwardFileBB[COLOR_NB][64];  // same file, strictly ahead
extern Bitboard PawnAttackSpan[COLOR_NB][64];  // adjacent files, strictly ahead
extern Bitboard PassedPawnMask[COLOR_NB][64];  // forward file + attack span

inline Bitboard rook_attacks(Square s, Bitboard occ) {
  const Magic& m = RookMagics[s];
  return m.attacks[m.index(occ)];
}
inline Bitboard bishop_attacks(Square s, Bitboard occ) {
  const Magic& m = BishopMagics[s];
  return m.attacks[m.index(occ)];
}
inline Bitboard queen_attacks(Square s, Bitboard occ) { return rook_attacks(s, occ) | bishop_attacks(s, occ); }

inline Bitboard attacks_bb(PieceType pt, Square s, Bitboard occ) {
  switch (pt) {
    case KNIGHT: return KnightAttacks[s];
    case BISHOP: return bishop_attacks(s, occ);
    case ROOK: return rook_attacks(s, occ);
    case QUEEN: return queen_attacks(s, occ);
    case KING: return KingAttacks[s];
    default: return 0;
  }
}

inline Bitboard between_bb(Square a, Square b) { return BetweenBB[a][b]; }
inline Bitboard line_bb(Square a, Square b) { return LineBB[a][b]; }
inline bool aligned(Square a, Square b, Square c) { return (LineBB[a][b] & sq_bb(c)) != 0; }

inline int distance(Square a, Square b) {
  return std::max(std::abs(file_of(a) - file_of(b)), std::abs(rank_of(a) - rank_of(b)));
}
inline int manhattan(Square a, Square b) {
  return std::abs(file_of(a) - file_of(b)) + std::abs(rank_of(a) - rank_of(b));
}

// Reference (slow) sliding attack generator, exposed for tests.
Bitboard sliding_attack_slow(PieceType pt, Square s, Bitboard occupied);

void init_bitboards();

}  // namespace aegis
