#include "position.hpp"

#include <cctype>
#include <cstring>
#include <mutex>
#include <sstream>

#include "prng.hpp"

namespace aegis {

namespace Zobrist {
Key psq[PIECE_NB][64];
Key castling[16];
Key enpassant[8];
Key side;
}  // namespace Zobrist

void init_zobrist() {
  static std::once_flag flag;
  std::call_once(flag, [] {
    PRNG rng(1070372);
    for (int p = 0; p < PIECE_NB; ++p)
      for (int s = 0; s < 64; ++s) Zobrist::psq[p][s] = rng.rand64();
    for (int i = 0; i < 16; ++i) Zobrist::castling[i] = rng.rand64();
    for (int f = 0; f < 8; ++f) Zobrist::enpassant[f] = rng.rand64();
    Zobrist::side = rng.rand64();
  });
}

namespace {
const char* PieceChars = " PNBRQK  pnbrqk";

std::string square_str(Square s) {
  std::string r;
  r += char('a' + file_of(s));
  r += char('1' + rank_of(s));
  return r;
}
}  // namespace

Position::Position() {
  init_bitboards();
  init_zobrist();
  clear();
}

void Position::clear() {
  for (auto& p : board_) p = NO_PIECE;
  for (auto& b : byType_) b = 0;
  for (auto& b : byColor_) b = 0;
  stm_ = WHITE;
  castling_ = 0;
  ep_ = SQ_NONE;
  rule50_ = 0;
  pliesFromNull_ = 0;
  gamePly_ = 0;
  key_ = 0;
  checkers_ = 0;
  chess960_ = false;
  for (auto& r : castlingRook_) r = SQ_NONE;
  for (auto& m : castlingMask_) m = 0;
  hist_.clear();
}

void Position::put_piece(Piece pc, Square s) {
  board_[s] = pc;
  Bitboard b = sq_bb(s);
  byType_[NO_PIECE_TYPE] |= b;
  byType_[type_of(pc)] |= b;
  byColor_[color_of(pc)] |= b;
  key_ ^= Zobrist::psq[pc][s];
}

void Position::remove_piece(Square s) {
  Piece pc = board_[s];
  Bitboard b = sq_bb(s);
  byType_[NO_PIECE_TYPE] &= ~b;
  byType_[type_of(pc)] &= ~b;
  byColor_[color_of(pc)] &= ~b;
  board_[s] = NO_PIECE;
  key_ ^= Zobrist::psq[pc][s];
}

void Position::move_piece(Square from, Square to) {
  Piece pc = board_[from];
  remove_piece(from);
  put_piece(pc, to);
}

Key Position::compute_key() const {
  Key k = 0;
  for (Square s = A1; s <= H8; ++s)
    if (board_[s]) k ^= Zobrist::psq[board_[s]][s];
  k ^= Zobrist::castling[castling_];
  if (ep_ != SQ_NONE) k ^= Zobrist::enpassant[file_of(ep_)];
  if (stm_ == BLACK) k ^= Zobrist::side;
  return k;
}

bool Position::set_fen(const std::string& fenStr, bool chess960) {
  clear();
  chess960_ = chess960;
  std::istringstream ss(fenStr);
  std::string placement, side, castle = "-", ep = "-";
  int halfmove = 0, fullmove = 1;
  if (!(ss >> placement >> side)) return false;
  ss >> castle >> ep;
  if (ss >> halfmove) {
    if (!(ss >> fullmove)) fullmove = 1;
  } else {
    halfmove = 0;
  }

  int f = 0, r = 7;
  for (char ch : placement) {
    if (ch == '/') {
      if (f != 8 || r == 0) return fail_clear_();
      --r;
      f = 0;
    } else if (ch >= '1' && ch <= '8') {
      f += ch - '0';
      if (f > 8) return fail_clear_();
    } else {
      const char* p = std::strchr(PieceChars, ch);
      if (!p || ch == ' ' || f >= 8) return fail_clear_();
      put_piece(Piece(p - PieceChars), make_square(f, r));
      ++f;
    }
  }
  if (r != 0 || f != 8) return fail_clear_();
  if (popcount(pieces(WHITE, KING)) != 1 || popcount(pieces(BLACK, KING)) != 1) return fail_clear_();
  if (by_type(PAWN) & (Rank1BB | Rank8BB)) return fail_clear_();

  if (side == "w") stm_ = WHITE;
  else if (side == "b") stm_ = BLACK;
  else return fail_clear_();

  for (char ch : castle) {
    if (ch == '-') continue;
    Color c = std::isupper(static_cast<unsigned char>(ch)) ? WHITE : BLACK;
    Square ksq = king_square(c);
    if (relative_rank(c, ksq) != 0) continue;
    int backRank = c == WHITE ? 0 : 7;
    Square rsq = SQ_NONE;
    char u = static_cast<char>(std::toupper(static_cast<unsigned char>(ch)));
    if (u == 'K') {
      for (int ff = 7; ff > file_of(ksq); --ff)
        if (board_[make_square(ff, backRank)] == make_piece(c, ROOK)) {
          rsq = make_square(ff, backRank);
          break;
        }
    } else if (u == 'Q') {
      for (int ff = 0; ff < file_of(ksq); ++ff)
        if (board_[make_square(ff, backRank)] == make_piece(c, ROOK)) {
          rsq = make_square(ff, backRank);
          break;
        }
    } else if (u >= 'A' && u <= 'H') {
      rsq = make_square(u - 'A', backRank);
    }
    if (rsq == SQ_NONE || board_[rsq] != make_piece(c, ROOK) || rsq == ksq) continue;
    int idx = (c == WHITE ? 0 : 2) + (rsq > ksq ? 0 : 1);
    castling_ |= 1 << idx;
    castlingRook_[idx] = rsq;
  }
  for (int idx = 0; idx < 4; ++idx)
    if (castling_ & (1 << idx)) {
      Color c = idx / 2;
      castlingMask_[king_square(c)] |= 1 << idx;
      castlingMask_[castlingRook_[idx]] |= 1 << idx;
    }

  if (ep.size() == 2 && ep[0] >= 'a' && ep[0] <= 'h' && (ep[1] == '3' || ep[1] == '6')) {
    Square e = make_square(ep[0] - 'a', ep[1] - '1');
    // Only keep it when a capture is actually possible: keeps repetition keys canonical.
    if (relative_rank(stm_, e) == 5 && (PawnAttacks[stm_ ^ 1][e] & pieces(stm_, PAWN))) ep_ = e;
  }

  rule50_ = halfmove;
  gamePly_ = std::max(0, 2 * (fullmove - 1)) + (stm_ == BLACK ? 1 : 0);
  pliesFromNull_ = 0;
  key_ = compute_key();
  if (is_attacked_by(king_square(stm_ ^ 1), stm_)) return fail_clear_();  // side not to move is in check
  checkers_ = attackers_to(king_square(stm_)) & pieces(stm_ ^ 1);
  return true;
}

bool Position::fail_clear_() {
  bool keep = chess960_;
  clear();
  chess960_ = keep;
  return false;
}

std::string Position::fen() const {
  std::ostringstream ss;
  for (int r = 7; r >= 0; --r) {
    int empty = 0;
    for (int f = 0; f < 8; ++f) {
      Piece pc = board_[make_square(f, r)];
      if (!pc) {
        ++empty;
      } else {
        if (empty) ss << empty;
        empty = 0;
        ss << PieceChars[pc];
      }
    }
    if (empty) ss << empty;
    if (r > 0) ss << '/';
  }
  ss << (stm_ == WHITE ? " w " : " b ");
  if (!castling_) {
    ss << '-';
  } else {
    // Shredder-style letters in Chess960, KQkq otherwise.
    for (int idx = 0; idx < 4; ++idx) {
      if (!(castling_ & (1 << idx))) continue;
      Color c = idx / 2;
      char ch;
      if (chess960_) ch = char('A' + file_of(castlingRook_[idx]));
      else ch = (idx % 2 == 0) ? 'K' : 'Q';
      if (c == BLACK) ch = static_cast<char>(std::tolower(static_cast<unsigned char>(ch)));
      ss << ch;
    }
  }
  ss << ' ' << (ep_ == SQ_NONE ? std::string("-") : square_str(ep_)) << ' ' << rule50_ << ' ' << fullmove();
  return ss.str();
}

std::string Position::pretty() const {
  std::ostringstream ss;
  for (int r = 7; r >= 0; --r) {
    ss << r + 1 << "  ";
    for (int f = 0; f < 8; ++f) {
      Piece pc = board_[make_square(f, r)];
      ss << (pc ? PieceChars[pc] : '.') << ' ';
    }
    ss << '\n';
  }
  ss << "\n   a b c d e f g h\nFEN: " << fen() << "\nKey: " << std::hex << key_ << std::dec << '\n';
  return ss.str();
}

int Position::non_pawn_material(Color c) const {
  return count(c, KNIGHT) * 320 + count(c, BISHOP) * 330 + count(c, ROOK) * 500 + count(c, QUEEN) * 900;
}

Bitboard Position::attackers_to(Square s, Bitboard occ) const {
  return (PawnAttacks[BLACK][s] & pieces(WHITE, PAWN)) | (PawnAttacks[WHITE][s] & pieces(BLACK, PAWN)) |
         (KnightAttacks[s] & by_type(KNIGHT)) | (KingAttacks[s] & by_type(KING)) |
         (rook_attacks(s, occ) & by_type(ROOK, QUEEN)) | (bishop_attacks(s, occ) & by_type(BISHOP, QUEEN));
}

void Position::do_move(Move m) {
  StateInfo st{key_, castling_, ep_, rule50_, pliesFromNull_, NO_PIECE, checkers_};
  const Color us = stm_, them = us ^ 1;
  const Square from = m.from(), to = m.to();
  const Piece pc = board_[from];

  ++rule50_;
  ++pliesFromNull_;
  ++gamePly_;
  if (ep_ != SQ_NONE) {
    key_ ^= Zobrist::enpassant[file_of(ep_)];
    ep_ = SQ_NONE;
  }

  if (m.type() == CASTLING) {
    const bool kingside = to > from;
    const Square kto = relative_square(us, kingside ? G1 : C1);
    const Square rto = relative_square(us, kingside ? F1 : D1);
    remove_piece(from);
    remove_piece(to);
    put_piece(make_piece(us, KING), kto);
    put_piece(make_piece(us, ROOK), rto);
  } else {
    Piece cap = board_[to];
    if (m.type() == EN_PASSANT) {
      Square capSq = us == WHITE ? to - 8 : to + 8;
      cap = board_[capSq];
      remove_piece(capSq);
    } else if (cap) {
      remove_piece(to);
    }
    if (cap) rule50_ = 0;
    st.captured = cap;
    move_piece(from, to);
    if (type_of(pc) == PAWN) {
      rule50_ = 0;
      if ((to ^ from) == 16) {
        Square epsq = (from + to) / 2;
        if (PawnAttacks[us][epsq] & pieces(them, PAWN)) {
          ep_ = epsq;
          key_ ^= Zobrist::enpassant[file_of(epsq)];
        }
      }
      if (m.type() == PROMOTION) {
        remove_piece(to);
        put_piece(make_piece(us, m.promo()), to);
      }
    }
  }

  int newRights = castling_ & ~(castlingMask_[from] | castlingMask_[to]);
  if (newRights != castling_) {
    key_ ^= Zobrist::castling[castling_] ^ Zobrist::castling[newRights];
    castling_ = newRights;
  }

  stm_ = them;
  key_ ^= Zobrist::side;
  checkers_ = attackers_to(king_square(them)) & pieces(us);
  hist_.push_back(st);
}

void Position::undo_move(Move m) {
  const StateInfo st = hist_.back();
  hist_.pop_back();
  stm_ ^= 1;
  const Color us = stm_;
  const Square from = m.from(), to = m.to();

  if (m.type() == CASTLING) {
    const bool kingside = to > from;
    const Square kto = relative_square(us, kingside ? G1 : C1);
    const Square rto = relative_square(us, kingside ? F1 : D1);
    remove_piece(kto);
    remove_piece(rto);
    put_piece(make_piece(us, KING), from);
    put_piece(make_piece(us, ROOK), to);
  } else {
    if (m.type() == PROMOTION) {
      remove_piece(to);
      put_piece(make_piece(us, PAWN), to);
    }
    move_piece(to, from);
    if (st.captured) {
      Square capSq = m.type() == EN_PASSANT ? (us == WHITE ? to - 8 : to + 8) : to;
      put_piece(st.captured, capSq);
    }
  }
  key_ = st.key;
  castling_ = st.castlingRights;
  ep_ = st.epSquare;
  rule50_ = st.rule50;
  pliesFromNull_ = st.pliesFromNull;
  checkers_ = st.checkers;
  --gamePly_;
}

void Position::do_null_move() {
  StateInfo st{key_, castling_, ep_, rule50_, pliesFromNull_, NO_PIECE, checkers_};
  if (ep_ != SQ_NONE) {
    key_ ^= Zobrist::enpassant[file_of(ep_)];
    ep_ = SQ_NONE;
  }
  stm_ ^= 1;
  key_ ^= Zobrist::side;
  ++rule50_;
  ++gamePly_;
  pliesFromNull_ = 0;
  checkers_ = 0;
  hist_.push_back(st);
}

void Position::undo_null_move() {
  const StateInfo st = hist_.back();
  hist_.pop_back();
  stm_ ^= 1;
  key_ = st.key;
  castling_ = st.castlingRights;
  ep_ = st.epSquare;
  rule50_ = st.rule50;
  pliesFromNull_ = st.pliesFromNull;
  checkers_ = st.checkers;
  --gamePly_;
}

bool Position::gives_check(Move m) {
  do_move(m);
  bool g = in_check();
  undo_move(m);
  return g;
}

// Static exchange evaluation: does the capture sequence on m.to() gain at least `threshold`?
bool Position::see_ge(Move m, int threshold) const {
  if (m.type() != NORMAL) return 0 >= threshold;
  const Square from = m.from(), to = m.to();
  int swap = SeeValue[type_of(board_[to])] - threshold;
  if (swap < 0) return false;
  swap = SeeValue[type_of(board_[from])] - swap;
  if (swap <= 0) return true;

  Bitboard occupied = pieces() ^ sq_bb(from) ^ sq_bb(to);
  Color stm = color_of(board_[from]);
  Bitboard attackers = attackers_to(to, occupied);
  Bitboard stmAttackers, bb;
  int res = 1;

  while (true) {
    stm ^= 1;
    attackers &= occupied;
    stmAttackers = attackers & pieces(stm);
    if (!stmAttackers) break;
    res ^= 1;
    if ((bb = stmAttackers & by_type(PAWN))) {
      if ((swap = SeeValue[PAWN] - swap) < res) break;
      occupied ^= sq_bb(lsb(bb));
      attackers |= bishop_attacks(to, occupied) & by_type(BISHOP, QUEEN);
    } else if ((bb = stmAttackers & by_type(KNIGHT))) {
      if ((swap = SeeValue[KNIGHT] - swap) < res) break;
      occupied ^= sq_bb(lsb(bb));
    } else if ((bb = stmAttackers & by_type(BISHOP))) {
      if ((swap = SeeValue[BISHOP] - swap) < res) break;
      occupied ^= sq_bb(lsb(bb));
      attackers |= bishop_attacks(to, occupied) & by_type(BISHOP, QUEEN);
    } else if ((bb = stmAttackers & by_type(ROOK))) {
      if ((swap = SeeValue[ROOK] - swap) < res) break;
      occupied ^= sq_bb(lsb(bb));
      attackers |= rook_attacks(to, occupied) & by_type(ROOK, QUEEN);
    } else if ((bb = stmAttackers & by_type(QUEEN))) {
      if ((swap = SeeValue[QUEEN] - swap) < res) break;
      occupied ^= sq_bb(lsb(bb));
      attackers |= (bishop_attacks(to, occupied) & by_type(BISHOP, QUEEN)) |
                   (rook_attacks(to, occupied) & by_type(ROOK, QUEEN));
    } else {
      // King: capturing is only legal if the opponent has no attackers left.
      return (attackers & ~pieces(stm)) ? res ^ 1 : res;
    }
  }
  return res != 0;
}

bool Position::insufficient_material() const {
  if (by_type(PAWN) || by_type(ROOK) || by_type(QUEEN)) return false;
  int knights = popcount(by_type(KNIGHT));
  int bishops = popcount(by_type(BISHOP));
  if (knights + bishops <= 1) return true;
  if (knights == 0) {
    Bitboard b = by_type(BISHOP);
    return !(b & DarkSquares) || !(b & LightSquares);  // all bishops on one colour
  }
  return false;
}

bool Position::has_repeated() const {
  const int n = static_cast<int>(hist_.size());
  const int end = std::min(rule50_, pliesFromNull_);
  for (int i = 4; i <= end && i <= n; i += 2)
    if (hist_[n - i].key == key_) return true;
  return false;
}

bool Position::is_draw(int ply) const {
  (void)ply;
  if (rule50_ >= 100) return true;
  if (insufficient_material()) return true;
  return has_repeated();
}

std::string Position::to_uci(Move m) const {
  if (m == MOVE_NONE) return "0000";
  Square from = m.from(), to = m.to();
  if (m.type() == CASTLING && !chess960_) to = relative_square(color_of(board_[from]), to > from ? G1 : C1);
  std::string s = square_str(from) + square_str(to);
  if (m.type() == PROMOTION) s += "  nbrq"[m.promo()];
  return s;
}

std::string chess960_start_fen(int index) {
  if (index < 0 || index > 959) index = 518;
  char row[9] = "........";
  int n = index;
  row[(n % 4) * 2 + 1] = 'B';  // light-squared bishop on b, d, f or h
  n /= 4;
  row[(n % 4) * 2] = 'B';  // dark-squared bishop on a, c, e or g
  n /= 4;
  int q = n % 6;
  n /= 6;
  auto place = [&](int nth, char piece) {
    for (int i = 0, seen = 0; i < 8; ++i)
      if (row[i] == '.') {
        if (seen == nth) {
          row[i] = piece;
          return;
        }
        ++seen;
      }
  };
  place(q, 'Q');
  static const int knights[10][2] = {{0, 1}, {0, 2}, {0, 3}, {0, 4}, {1, 2}, {1, 3}, {1, 4}, {2, 3}, {2, 4}, {3, 4}};
  // Place the second knight first so the first index stays valid.
  place(knights[n][1], 'N');
  place(knights[n][0], 'N');
  const char rkr[3] = {'R', 'K', 'R'};
  for (int i = 0, k = 0; i < 8; ++i)
    if (row[i] == '.') row[i] = rkr[k++];
  std::string white(row), black(row);
  for (char& c : black) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
  std::string castle;
  int kf = 0, rf1 = 0, rf2 = 0;
  for (int i = 0; i < 8; ++i) {
    if (row[i] == 'K') kf = i;
  }
  for (int i = 0, seen = 0; i < 8; ++i)
    if (row[i] == 'R') (seen++ == 0 ? rf1 : rf2) = i;
  (void)kf;
  castle += char('A' + rf2);
  castle += char('A' + rf1);
  castle += char('a' + rf2);
  castle += char('a' + rf1);
  return black + "/pppppppp/8/8/8/8/PPPPPPPP/" + white + " w " + castle + " - 0 1";
}

}  // namespace aegis
