#pragma once
#include <string>
#include <vector>

#include "bitboard.hpp"
#include "types.hpp"

namespace aegis {

// Piece values used by static exchange evaluation and move ordering.
constexpr int SeeValue[PIECE_TYPE_NB] = {0, 100, 320, 330, 500, 900, 0};

struct StateInfo {
  Key key;
  int castlingRights;
  Square epSquare;
  int rule50;
  int pliesFromNull;
  Piece captured;
  Bitboard checkers;
};

class Position {
 public:
  static constexpr const char* START_FEN = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

  Position();

  // Returns false (and leaves a cleared board) when the FEN is not valid.
  bool set_fen(const std::string& fen, bool chess960 = false);
  std::string fen() const;
  std::string pretty() const;

  // --- accessors
  Piece piece_on(Square s) const { return board_[s]; }
  Bitboard pieces() const { return byType_[NO_PIECE_TYPE]; }
  Bitboard by_type(PieceType pt) const { return byType_[pt]; }
  Bitboard by_type(PieceType a, PieceType b) const { return byType_[a] | byType_[b]; }
  Bitboard pieces(Color c) const { return byColor_[c]; }
  Bitboard pieces(Color c, PieceType pt) const { return byColor_[c] & byType_[pt]; }
  Bitboard pieces(Color c, PieceType a, PieceType b) const { return byColor_[c] & (byType_[a] | byType_[b]); }
  int count(Color c, PieceType pt) const { return popcount(pieces(c, pt)); }
  Square king_square(Color c) const { return lsb(pieces(c, KING)); }
  Color side_to_move() const { return stm_; }
  Square ep_square() const { return ep_; }
  int castling_rights() const { return castling_; }
  Square castling_rook(int idx) const { return castlingRook_[idx]; }
  int rule50() const { return rule50_; }
  int game_ply() const { return gamePly_; }
  int fullmove() const { return gamePly_ / 2 + 1; }
  Key key() const { return key_; }
  Bitboard checkers() const { return checkers_; }
  bool in_check() const { return checkers_ != 0; }
  bool chess960() const { return chess960_; }
  int history_size() const { return static_cast<int>(hist_.size()); }
  int non_pawn_material(Color c) const;

  // --- attacks
  Bitboard attackers_to(Square s, Bitboard occ) const;
  Bitboard attackers_to(Square s) const { return attackers_to(s, pieces()); }
  bool is_attacked_by(Square s, Color by) const { return (attackers_to(s) & pieces(by)) != 0; }

  // --- moves
  void do_move(Move m);
  void undo_move(Move m);
  void do_null_move();
  void undo_null_move();
  // True when the move just made left the mover's own king attacked.
  bool illegal() const { return is_attacked_by(king_square(stm_ ^ 1), stm_); }
  bool is_capture(Move m) const { return m.type() == EN_PASSANT || (m.type() != CASTLING && board_[m.to()] != NO_PIECE); }
  bool gives_check(Move m);
  bool see_ge(Move m, int threshold) const;

  bool is_draw(int ply) const;
  bool insufficient_material() const;
  bool has_repeated() const;

  std::string to_uci(Move m) const;
  Key compute_key() const;  // from scratch, used by tests to validate the incremental key

 private:
  void clear();
  bool fail_clear_();
  void put_piece(Piece pc, Square s);
  void remove_piece(Square s);
  void move_piece(Square from, Square to);

  Piece board_[64];
  Bitboard byType_[PIECE_TYPE_NB];
  Bitboard byColor_[COLOR_NB];
  Color stm_;
  int castling_;
  Square ep_;
  int rule50_;
  int pliesFromNull_;
  int gamePly_;
  Key key_;
  Bitboard checkers_;
  bool chess960_;
  Square castlingRook_[4];
  int castlingMask_[64];
  std::vector<StateInfo> hist_;
};

void init_zobrist();
// Chess960 start position by Scharnagl index 0..959 (518 = standard chess).
std::string chess960_start_fen(int index);

}  // namespace aegis
