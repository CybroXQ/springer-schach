#include "eval/patterns.hpp"

namespace aegis {

std::string square_name(Square s) {
  std::string n;
  n += static_cast<char>('a' + file_of(s));
  n += static_cast<char>('1' + rank_of(s));
  return n;
}

namespace {

constexpr PieceType kPieces[] = {PAWN, KNIGHT, BISHOP, ROOK, QUEEN};

int value(PieceType pt) { return SeeValue[pt]; }

Bitboard attacks_of(const Position& pos, PieceType pt, Square s, Color c) {
  if (pt == PAWN) return PawnAttacks[c][s];
  return attacks_bb(pt, s, pos.pieces());
}

// Squares of colour c's pieces (not the king) that are attacked by `by`.
Bitboard attacked_by_side(const Position& pos, Color by) {
  Bitboard result = 0;
  for (PieceType pt : kPieces) {
    Bitboard b = pos.pieces(by, pt);
    while (b) result |= attacks_of(pos, pt, pop_lsb(b), by);
  }
  result |= KingAttacks[pos.king_square(by)];
  return result;
}

void add(std::vector<Pattern>& out, Color c, const char* cat, const char* name, std::string sq) {
  out.push_back({c == WHITE ? 'w' : 'b', cat, name, std::move(sq)});
}

void tactical(const Position& pos, Color c, std::vector<Pattern>& out) {
  const Color o = c ^ 1;
  const Bitboard ourAtt = attacked_by_side(pos, c);
  const Bitboard theirAtt = attacked_by_side(pos, o);

  // Hanging pieces of the opponent: attacked by us and not defended.
  Bitboard targets = pos.pieces(o) & ~pos.pieces(o, KING);
  Bitboard hang = targets & ourAtt & ~theirAtt;
  while (hang) add(out, c, "tactical", "hanging_piece", square_name(pop_lsb(hang)));

  // Forks: one of our pieces attacks two or more targets that are worth winning, and is itself safe.
  for (PieceType pt : kPieces) {
    Bitboard pcs = pos.pieces(c, pt);
    while (pcs) {
      const Square s = pop_lsb(pcs);
      const Bitboard att = attacks_of(pos, pt, s, c);
      std::string list;
      int n = 0;
      Bitboard hit = att & pos.pieces(o);
      while (hit) {
        const Square t = pop_lsb(hit);
        const PieceType tp = type_of(pos.piece_on(t));
        const bool worth = tp == KING || value(tp) > value(pt) || !(theirAtt & sq_bb(t));
        if (!worth || tp == PAWN) continue;   // pawns are not worth a fork on their own
        ++n;
        list += (list.empty() ? "" : ",") + square_name(t);
      }
      if (n < 2) continue;
      const bool safe = !(theirAtt & sq_bb(s)) || (ourAtt & sq_bb(s) && value(pt) <= value(KNIGHT));
      if (safe) add(out, c, "tactical", "fork", square_name(s) + ">" + list);
    }
  }

  // Absolute pins against the enemy king.
  const Square ksq = pos.king_square(o);
  for (PieceType pt : {BISHOP, ROOK, QUEEN}) {
    Bitboard sl = pos.pieces(c, pt);
    while (sl) {
      const Square s = pop_lsb(sl);
      if (!(attacks_bb(pt, s, 0) & sq_bb(ksq))) continue;
      const Bitboard between = between_bb(s, ksq) & pos.pieces();
      if (popcount(between) == 1 && (between & pos.pieces(o)))
        add(out, c, "tactical", "pin", square_name(lsb(between)) + "<" + square_name(s));
    }
  }

  // Back rank weakness: the enemy king stands on its first rank with every square in front of it occupied
  // by its own pieces (no luft) while we own a rook or queen.
  const int backRank = o == WHITE ? 0 : 7;
  if (rank_of(ksq) == backRank && pos.pieces(c, ROOK, QUEEN)) {
    const Bitboard front = KingAttacks[ksq] & rank_bb(o == WHITE ? 1 : 6);
    if (front && !(front & ~pos.pieces(o)) && !pos.in_check())
      add(out, c, "tactical", "back_rank_weakness", square_name(ksq));
  }
}

void positional(const Position& pos, Color c, std::vector<Pattern>& out) {
  const Color o = c ^ 1;
  const Bitboard ours = pos.pieces(c, PAWN), theirs = pos.pieces(o, PAWN);

  Bitboard p = ours;
  while (p) {
    const Square s = pop_lsb(p);
    const int f = file_of(s);
    if (!(AdjacentFilesBB[f] & ours)) add(out, c, "positional", "isolated_pawn", square_name(s));
    if (popcount(ours & file_bb(f)) > 1 && lsb(ours & file_bb(f)) == s)
      add(out, c, "positional", "doubled_pawn", square_name(s));
    if (!(PassedPawnMask[c][s] & theirs)) {
      const bool protectedPawn = PawnAttacks[o][s] & ours;
      add(out, c, "positional", protectedPawn ? "protected_passed_pawn" : "passed_pawn", square_name(s));
    }
  }

  if (popcount(pos.pieces(c, BISHOP)) >= 2) add(out, c, "positional", "bishop_pair", "");

  Bitboard r = pos.pieces(c, ROOK);
  while (r) {
    const Square s = pop_lsb(r);
    const Bitboard f = file_bb(file_of(s));
    if (!(f & (ours | theirs))) add(out, c, "positional", "rook_open_file", square_name(s));
    else if (!(f & ours)) add(out, c, "positional", "rook_semi_open_file", square_name(s));
    if (relative_rank(c, s) == 6) add(out, c, "positional", "rook_on_seventh", square_name(s));
  }

  Bitboard n = pos.pieces(c, KNIGHT);
  while (n) {
    const Square s = pop_lsb(n);
    const int rr = relative_rank(c, s);
    if (rr >= 3 && rr <= 5 && (PawnAttacks[o][s] & ours) && !(PawnAttackSpan[c][s] & theirs))
      add(out, c, "positional", "knight_outpost", square_name(s));
  }

  // Exposed king: still on the board with most material left but no pawn cover in front of it.
  const Square k = pos.king_square(c);
  if (pos.pieces(o, QUEEN) && relative_rank(c, k) <= 2) {
    const int f = file_of(k);
    Bitboard files = file_bb(f) | AdjacentFilesBB[f];
    Bitboard shield = ours & files & ForwardRanksBB[c][rank_of(k)];
    if (popcount(shield) < 2) add(out, c, "positional", "exposed_king", square_name(k));
  }
}

}  // namespace

std::vector<Pattern> detect_patterns(const Position& pos) {
  std::vector<Pattern> out;
  for (int c = WHITE; c <= BLACK; ++c) {
    tactical(pos, Color(c), out);
    positional(pos, Color(c), out);
  }
  // Opposite coloured bishops: one bishop each and no other minor or major piece besides rooks.
  if (pos.count(WHITE, BISHOP) == 1 && pos.count(BLACK, BISHOP) == 1 && !pos.by_type(KNIGHT, QUEEN)) {
    const bool wLight = pos.pieces(WHITE, BISHOP) & LightSquares;
    const bool bLight = pos.pieces(BLACK, BISHOP) & LightSquares;
    if (wLight != bLight) out.push_back({'w', "positional", "opposite_colored_bishops", ""});
  }
  return out;
}

std::string patterns_json(const Position& pos) {
  std::string s = "[";
  bool first = true;
  for (const Pattern& p : detect_patterns(pos)) {
    if (!first) s += ",";
    first = false;
    s += std::string("{\"side\":\"") + p.side + "\",\"cat\":\"" + p.category + "\",\"name\":\"" + p.name +
         "\",\"sq\":\"" + p.squares + "\"}";
  }
  return s + "]";
}

}  // namespace aegis
