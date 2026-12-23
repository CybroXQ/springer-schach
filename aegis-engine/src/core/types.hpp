#pragma once
// Basic types shared by every module. Squares are 0..63 (A1 = 0, H8 = 63),
// colours and piece types are plain ints so they can index arrays directly.

#include <algorithm>
#include <bit>
#include <cstdint>
#include <cstdlib>
#include <string>

namespace aegis {

using Bitboard = std::uint64_t;
using Key = std::uint64_t;
using Color = int;
using PieceType = int;
using Piece = int;
using Square = int;
using Value = int;

constexpr Color WHITE = 0, BLACK = 1, COLOR_NB = 2;

// PieceType 0 doubles as "all pieces" in the occupancy tables.
constexpr PieceType NO_PIECE_TYPE = 0, PAWN = 1, KNIGHT = 2, BISHOP = 3, ROOK = 4, QUEEN = 5, KING = 6,
                    PIECE_TYPE_NB = 7;

constexpr Piece NO_PIECE = 0;
constexpr int PIECE_NB = 16;
constexpr Piece make_piece(Color c, PieceType pt) { return (c << 3) | pt; }
constexpr PieceType type_of(Piece p) { return p & 7; }
constexpr Color color_of(Piece p) { return p >> 3; }

// clang-format off
enum Sq : int {
  A1, B1, C1, D1, E1, F1, G1, H1,
  A2, B2, C2, D2, E2, F2, G2, H2,
  A3, B3, C3, D3, E3, F3, G3, H3,
  A4, B4, C4, D4, E4, F4, G4, H4,
  A5, B5, C5, D5, E5, F5, G5, H5,
  A6, B6, C6, D6, E6, F6, G6, H6,
  A7, B7, C7, D7, E7, F7, G7, H7,
  A8, B8, C8, D8, E8, F8, G8, H8
};
// clang-format on
constexpr Square SQ_NONE = 64;

constexpr int file_of(Square s) { return s & 7; }
constexpr int rank_of(Square s) { return s >> 3; }
constexpr Square make_square(int file, int rank) { return rank * 8 + file; }
constexpr int relative_rank(Color c, Square s) { return c == WHITE ? rank_of(s) : 7 - rank_of(s); }
constexpr Square relative_square(Color c, Square s) { return s ^ (c * 56); }

constexpr int MAX_PLY = 128;
constexpr int MAX_MOVES = 384;

constexpr Value VALUE_ZERO = 0;
constexpr Value VALUE_DRAW = 0;
constexpr Value VALUE_MATE = 32000;
constexpr Value VALUE_INFINITE = 32001;
constexpr Value VALUE_NONE = 32002;
constexpr Value VALUE_MATE_IN_MAX_PLY = VALUE_MATE - MAX_PLY;

constexpr Value mate_in(int ply) { return VALUE_MATE - ply; }
constexpr Value mated_in(int ply) { return -VALUE_MATE + ply; }

enum MoveType : int { NORMAL = 0, PROMOTION = 1, EN_PASSANT = 2, CASTLING = 3 };

// 16 bit move: from (6) | to (6) | type (2) | promotion piece - KNIGHT (2).
// Castling is encoded as "king takes own rook" so that Chess960 is unambiguous.
struct Move {
  std::uint16_t d;

  Move() = default;
  constexpr explicit Move(std::uint16_t v) : d(v) {}
  constexpr Move(Square from, Square to, MoveType t = NORMAL, PieceType promo = KNIGHT)
      : d(static_cast<std::uint16_t>(from | (to << 6) | (t << 12) | ((promo - KNIGHT) << 14))) {}

  constexpr Square from() const { return d & 63; }
  constexpr Square to() const { return (d >> 6) & 63; }
  constexpr MoveType type() const { return MoveType((d >> 12) & 3); }
  constexpr PieceType promo() const { return ((d >> 14) & 3) + KNIGHT; }
  constexpr bool is_none() const { return d == 0; }
  constexpr bool operator==(Move o) const { return d == o.d; }
  constexpr bool operator!=(Move o) const { return d != o.d; }
};

inline constexpr Move MOVE_NONE{std::uint16_t(0)};

// Castling rights bits. Index (0..3) = WK, WQ, BK, BQ.
constexpr int WHITE_OO = 1, WHITE_OOO = 2, BLACK_OO = 4, BLACK_OOO = 8;

}  // namespace aegis
