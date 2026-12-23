#include "bitboard.hpp"

#include <mutex>

#include "prng.hpp"

namespace aegis {

Bitboard PawnAttacks[COLOR_NB][64];
Bitboard KnightAttacks[64];
Bitboard KingAttacks[64];
Bitboard BetweenBB[64][64];
Bitboard LineBB[64][64];
Magic RookMagics[64];
Magic BishopMagics[64];
Bitboard AdjacentFilesBB[8];
Bitboard ForwardRanksBB[COLOR_NB][8];
Bitboard ForwardFileBB[COLOR_NB][64];
Bitboard PawnAttackSpan[COLOR_NB][64];
Bitboard PassedPawnMask[COLOR_NB][64];

namespace {

Bitboard RookTable[0x19000];
Bitboard BishopTable[0x1480];

bool on_board(int f, int r) { return f >= 0 && f < 8 && r >= 0 && r < 8; }

void init_magics(PieceType pt, Bitboard table[], Magic magics[]) {
  static const int seeds[8] = {728, 10316, 55013, 32803, 12281, 15100, 16645, 255};
  Bitboard occupancy[4096], reference[4096];
  int epoch[4096] = {}, cnt = 0, size = 0;

  for (Square s = A1; s <= H8; ++s) {
    Bitboard edges = ((Rank1BB | Rank8BB) & ~rank_bb(rank_of(s))) | ((FileABB | FileHBB) & ~file_bb(file_of(s)));
    Magic& m = magics[s];
    m.mask = sliding_attack_slow(pt, s, 0) & ~edges;
    m.shift = 64 - popcount(m.mask);
    m.attacks = s == A1 ? table : magics[s - 1].attacks + size;

    Bitboard b = 0;
    size = 0;
    do {
      occupancy[size] = b;
      reference[size] = sliding_attack_slow(pt, s, b);
      ++size;
      b = (b - m.mask) & m.mask;
    } while (b);

    PRNG rng(seeds[rank_of(s)]);
    for (int i = 0; i < size;) {
      for (m.magic = 0; popcount((m.magic * m.mask) >> 56) < 6;) m.magic = rng.sparse();
      for (++cnt, i = 0; i < size; ++i) {
        unsigned idx = m.index(occupancy[i]);
        if (epoch[idx] < cnt) {
          epoch[idx] = cnt;
          m.attacks[idx] = reference[i];
        } else if (m.attacks[idx] != reference[i]) {
          break;
        }
      }
    }
  }
}

}  // namespace

Bitboard sliding_attack_slow(PieceType pt, Square s, Bitboard occupied) {
  static const int rookDirs[4][2] = {{1, 0}, {-1, 0}, {0, 1}, {0, -1}};
  static const int bishopDirs[4][2] = {{1, 1}, {1, -1}, {-1, 1}, {-1, -1}};
  const auto& dirs = pt == ROOK ? rookDirs : bishopDirs;
  Bitboard attacks = 0;
  for (const auto& d : dirs) {
    int f = file_of(s) + d[0], r = rank_of(s) + d[1];
    while (on_board(f, r)) {
      Bitboard b = sq_bb(make_square(f, r));
      attacks |= b;
      if (occupied & b) break;
      f += d[0];
      r += d[1];
    }
  }
  return attacks;
}

void init_bitboards() {
  static std::once_flag flag;
  std::call_once(flag, [] {
    for (int f = 0; f < 8; ++f)
      AdjacentFilesBB[f] = (f > 0 ? file_bb(f - 1) : 0) | (f < 7 ? file_bb(f + 1) : 0);
    for (int r = 0; r < 8; ++r) {
      ForwardRanksBB[WHITE][r] = r == 7 ? 0 : (~0ULL << (8 * (r + 1)));
      ForwardRanksBB[BLACK][r] = r == 0 ? 0 : ((1ULL << (8 * r)) - 1);
    }

    init_magics(ROOK, RookTable, RookMagics);
    init_magics(BISHOP, BishopTable, BishopMagics);

    for (Square s = A1; s <= H8; ++s) {
      Bitboard b = sq_bb(s);
      PawnAttacks[WHITE][s] = pawn_attacks_bb(WHITE, b);
      PawnAttacks[BLACK][s] = pawn_attacks_bb(BLACK, b);

      static const int kn[8][2] = {{1, 2}, {2, 1}, {2, -1}, {1, -2}, {-1, -2}, {-2, -1}, {-2, 1}, {-1, 2}};
      Bitboard k = 0;
      for (const auto& d : kn) {
        int f = file_of(s) + d[0], r = rank_of(s) + d[1];
        if (on_board(f, r)) k |= sq_bb(make_square(f, r));
      }
      KnightAttacks[s] = k;

      Bitboard kg = 0;
      for (int df = -1; df <= 1; ++df)
        for (int dr = -1; dr <= 1; ++dr) {
          if (!df && !dr) continue;
          int f = file_of(s) + df, r = rank_of(s) + dr;
          if (on_board(f, r)) kg |= sq_bb(make_square(f, r));
        }
      KingAttacks[s] = kg;

      for (Color c : {WHITE, BLACK}) {
        ForwardFileBB[c][s] = file_bb(file_of(s)) & ForwardRanksBB[c][rank_of(s)];
        PawnAttackSpan[c][s] = AdjacentFilesBB[file_of(s)] & ForwardRanksBB[c][rank_of(s)];
        PassedPawnMask[c][s] = ForwardFileBB[c][s] | PawnAttackSpan[c][s];
      }
    }

    for (Square a = A1; a <= H8; ++a)
      for (Square b = A1; b <= H8; ++b) {
        BetweenBB[a][b] = 0;
        LineBB[a][b] = 0;
        for (PieceType pt : {BISHOP, ROOK}) {
          if (sliding_attack_slow(pt, a, 0) & sq_bb(b)) {
            LineBB[a][b] = (sliding_attack_slow(pt, a, 0) & sliding_attack_slow(pt, b, 0)) | sq_bb(a) | sq_bb(b);
            BetweenBB[a][b] = sliding_attack_slow(pt, a, sq_bb(b)) & sliding_attack_slow(pt, b, sq_bb(a));
          }
        }
      }
  });
}

}  // namespace aegis
