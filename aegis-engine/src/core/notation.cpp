#include "core/notation.hpp"

#include <cctype>
#include <cstring>
#include <sstream>

namespace aegis {

namespace {
std::string sq_name(Square s) {
  std::string r;
  r += char('a' + file_of(s));
  r += char('1' + rank_of(s));
  return r;
}
}  // namespace

std::string move_to_san(Position& pos, Move m) {
  std::string s;
  const PieceType pt = type_of(pos.piece_on(m.from()));
  if (m.type() == CASTLING) {
    s = m.to() > m.from() ? "O-O" : "O-O-O";
  } else {
    const bool capture = pos.is_capture(m);
    if (pt != PAWN) {
      s += "  NBRQK"[pt];
      MoveList legal;
      generate_legal(pos, legal);
      bool ambiguous = false, sameFile = false, sameRank = false;
      for (const ExtMove& o : legal) {
        if (o.move == m || o.move.type() == CASTLING) continue;
        if (type_of(pos.piece_on(o.move.from())) == pt && o.move.to() == m.to()) {
          ambiguous = true;
          if (file_of(o.move.from()) == file_of(m.from())) sameFile = true;
          if (rank_of(o.move.from()) == rank_of(m.from())) sameRank = true;
        }
      }
      if (ambiguous) {
        if (!sameFile) s += char('a' + file_of(m.from()));
        else if (!sameRank) s += char('1' + rank_of(m.from()));
        else s += sq_name(m.from());
      }
    } else if (capture) {
      s += char('a' + file_of(m.from()));
    }
    if (capture) s += 'x';
    s += sq_name(m.to());
    if (m.type() == PROMOTION) {
      s += '=';
      s += "  NBRQ"[m.promo()];
    }
  }
  pos.do_move(m);
  if (pos.in_check()) {
    MoveList replies;
    generate_legal(pos, replies);
    s += replies.count == 0 ? '#' : '+';
  }
  pos.undo_move(m);
  return s;
}

Move san_to_move(Position& pos, const std::string& input) {
  std::string san = input;
  while (!san.empty() && (san.back() == '+' || san.back() == '#' || san.back() == '!' || san.back() == '?'))
    san.pop_back();
  if (san.empty()) return MOVE_NONE;

  MoveList legal;
  generate_legal(pos, legal);

  auto castle = [&](bool kingside) {
    for (const ExtMove& em : legal)
      if (em.move.type() == CASTLING && (em.move.to() > em.move.from()) == kingside) return em.move;
    return MOVE_NONE;
  };
  if (san == "O-O" || san == "0-0") return castle(true);
  if (san == "O-O-O" || san == "0-0-0") return castle(false);

  PieceType pt = PAWN;
  size_t i = 0;
  if (std::strchr("NBRQK", san[0]) && san.size() > 2) {
    pt = san[0] == 'N' ? KNIGHT : san[0] == 'B' ? BISHOP : san[0] == 'R' ? ROOK : san[0] == 'Q' ? QUEEN : KING;
    i = 1;
  }
  std::string rest = san.substr(i);

  PieceType promo = NO_PIECE_TYPE;
  auto promo_of = [](char ch) {
    switch (std::toupper(static_cast<unsigned char>(ch))) {
      case 'N': return KNIGHT;
      case 'B': return BISHOP;
      case 'R': return ROOK;
      case 'Q': return QUEEN;
      default: return NO_PIECE_TYPE;
    }
  };
  if (rest.size() >= 2 && rest[rest.size() - 2] == '=') {
    promo = promo_of(rest.back());
    rest.resize(rest.size() - 2);
  } else if (pt == PAWN && rest.size() >= 3 && std::isdigit(static_cast<unsigned char>(rest[rest.size() - 2])) &&
             promo_of(rest.back()) != NO_PIECE_TYPE) {
    promo = promo_of(rest.back());
    rest.pop_back();
  }
  if (rest.size() < 2) return MOVE_NONE;
  const char tf = rest[rest.size() - 2], tr = rest[rest.size() - 1];
  if (tf < 'a' || tf > 'h' || tr < '1' || tr > '8') return MOVE_NONE;
  const Square to = make_square(tf - 'a', tr - '1');

  int fromFile = -1, fromRank = -1;
  for (size_t k = 0; k + 2 < rest.size(); ++k) {
    char ch = rest[k];
    if (ch >= 'a' && ch <= 'h') fromFile = ch - 'a';
    else if (ch >= '1' && ch <= '8') fromRank = ch - '1';
  }

  Move found = MOVE_NONE;
  int matches = 0;
  for (const ExtMove& em : legal) {
    const Move m = em.move;
    if (m.type() == CASTLING || m.to() != to) continue;
    if (type_of(pos.piece_on(m.from())) != pt) continue;
    if (m.type() == PROMOTION ? m.promo() != promo : promo != NO_PIECE_TYPE) continue;
    if (fromFile >= 0 && file_of(m.from()) != fromFile) continue;
    if (fromRank >= 0 && rank_of(m.from()) != fromRank) continue;
    found = m;
    ++matches;
  }
  return matches == 1 ? found : MOVE_NONE;
}

std::string PgnGame::tag(const std::string& key) const {
  for (const auto& kv : tags)
    if (kv.first == key) return kv.second;
  return "";
}

void PgnGame::set_tag(const std::string& key, const std::string& value) {
  for (auto& kv : tags)
    if (kv.first == key) {
      kv.second = value;
      return;
    }
  tags.emplace_back(key, value);
}

namespace {

bool is_result(const std::string& t) { return t == "1-0" || t == "0-1" || t == "1/2-1/2" || t == "*"; }

void finish_game(PgnGame& g, const std::vector<std::string>& tokens) {
  const std::string fen = g.tag("FEN");
  if (!fen.empty()) g.startFen = fen;
  const std::string variant = g.tag("Variant");
  g.chess960 = variant.find("960") != std::string::npos || variant.find("Fischer") != std::string::npos;
  Position pos;
  if (!pos.set_fen(g.startFen, g.chess960)) {
    g.error = "invalid FEN: " + g.startFen;
    return;
  }
  for (const std::string& tok : tokens) {
    if (is_result(tok)) {
      g.result = tok;
      break;
    }
    Move m = san_to_move(pos, tok);
    if (m == MOVE_NONE) {
      g.error = "illegal or unreadable move '" + tok + "' at ply " + std::to_string(g.moves.size() + 1);
      return;
    }
    g.moves.push_back(m);
    pos.do_move(m);
  }
  if (g.result == "*") {
    const std::string r = g.tag("Result");
    if (!r.empty()) g.result = r;
  }
}

}  // namespace

std::vector<PgnGame> parse_pgn(const std::string& text) {
  std::vector<PgnGame> games;
  PgnGame cur;
  std::vector<std::string> tokens;
  bool haveTags = false, haveMoves = false;

  auto flush = [&]() {
    if (haveTags || haveMoves) {
      finish_game(cur, tokens);
      games.push_back(cur);
    }
    cur = PgnGame();
    tokens.clear();
    haveTags = haveMoves = false;
  };

  std::istringstream in(text);
  std::string line;
  int depth = 0;       // variation nesting
  bool inBrace = false;  // inside { } comment
  while (std::getline(in, line)) {
    if (!line.empty() && line.back() == '\r') line.pop_back();
    size_t p = 0;
    while (p < line.size() && std::isspace(static_cast<unsigned char>(line[p]))) ++p;
    if (!inBrace && depth == 0 && p < line.size() && line[p] == '[') {
      if (haveMoves) flush();
      size_t q = line.find('"', p);
      size_t e = line.rfind('"');
      std::string key = line.substr(p + 1, (q == std::string::npos ? line.size() : q) - p - 1);
      while (!key.empty() && std::isspace(static_cast<unsigned char>(key.back()))) key.pop_back();
      std::string value = (q != std::string::npos && e > q) ? line.substr(q + 1, e - q - 1) : "";
      cur.tags.emplace_back(key, value);
      haveTags = true;
      continue;
    }
    if (line.find_first_not_of(" \t") == std::string::npos) continue;
    std::string tok;
    auto push_tok = [&]() {
      if (tok.empty()) return;
      haveMoves = true;
      // strip leading move number "12." or "12..." possibly glued to the move
      size_t k = 0;
      while (k < tok.size() && std::isdigit(static_cast<unsigned char>(tok[k]))) ++k;
      if (k > 0 && k < tok.size() && tok[k] == '.') {
        while (k < tok.size() && tok[k] == '.') ++k;
        tok = tok.substr(k);
      } else if (k == tok.size() && k > 0) {
        tok.clear();  // bare number
      }
      if (!tok.empty() && tok[0] != '$') tokens.push_back(tok);
      tok.clear();
    };
    for (size_t i = p; i < line.size(); ++i) {
      char ch = line[i];
      if (inBrace) {
        if (ch == '}') inBrace = false;
        continue;
      }
      if (ch == '{') {
        push_tok();
        inBrace = true;
      } else if (ch == ';') {
        break;
      } else if (ch == '(') {
        push_tok();
        ++depth;
      } else if (ch == ')') {
        if (depth > 0) --depth;
      } else if (depth > 0) {
        continue;
      } else if (std::isspace(static_cast<unsigned char>(ch))) {
        push_tok();
      } else {
        tok += ch;
      }
    }
    push_tok();
  }
  flush();
  return games;
}

std::string write_pgn(const PgnGame& game) {
  std::ostringstream out;
  static const char* roster[] = {"Event", "Site", "Date", "Round", "White", "Black", "Result"};
  PgnGame g = game;
  for (const char* k : roster) {
    if (g.tag(k).empty()) g.set_tag(k, std::string(k) == "Result" ? g.result : (std::string(k) == "Date" ? "????.??.??" : "?"));
  }
  if (g.startFen != Position::START_FEN) {
    g.set_tag("SetUp", "1");
    g.set_tag("FEN", g.startFen);
  }
  if (g.chess960) g.set_tag("Variant", "Chess960");
  // Seven tag roster first, then the rest.
  for (const char* k : roster) out << '[' << k << " \"" << g.tag(k) << "\"]\n";
  for (const auto& kv : g.tags) {
    bool isRoster = false;
    for (const char* k : roster)
      if (kv.first == k) isRoster = true;
    if (!isRoster) out << '[' << kv.first << " \"" << kv.second << "\"]\n";
  }
  out << '\n';

  Position pos;
  if (!pos.set_fen(g.startFen, g.chess960)) return out.str();
  std::string line;
  auto emit = [&](const std::string& tok) {
    if (!line.empty() && line.size() + 1 + tok.size() > 80) {
      out << line << '\n';
      line.clear();
    }
    if (!line.empty()) line += ' ';
    line += tok;
  };
  bool first = true;
  for (Move m : g.moves) {
    const int moveNo = pos.fullmove();
    if (pos.side_to_move() == WHITE) emit(std::to_string(moveNo) + ".");
    else if (first) emit(std::to_string(moveNo) + "...");
    first = false;
    emit(move_to_san(pos, m));
    pos.do_move(m);
  }
  emit(g.result);
  out << line << '\n';
  return out.str();
}

}  // namespace aegis
