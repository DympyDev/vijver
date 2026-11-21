// Calculator for the launcher: + - * / % ^, parentheses, sqrt/sin/cos/tan/log/ln/abs/round,
// pi and e. Accepts "," as decimal separator (Dutch keyboards). Returns null unless the
// input is clearly a calculation (contains an operator or function) and parses fully.

type Tok = { t: "num"; v: number } | { t: "op"; v: string } | { t: "id"; v: string };

function tokenize(src: string): Tok[] | null {
  const out: Tok[] = [];
  const s = src.replace(/×/g, "*").replace(/÷/g, "/").replace(/(\d),(\d)/g, "$1.$2");
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (/\s/.test(c)) { i++; continue; }
    const num = /^\d*\.?\d+(e[+-]?\d+)?/i.exec(s.slice(i));
    if (num) { out.push({ t: "num", v: parseFloat(num[0]) }); i += num[0].length; continue; }
    const id = /^[a-z]+/i.exec(s.slice(i));
    if (id) { out.push({ t: "id", v: id[0].toLowerCase() }); i += id[0].length; continue; }
    if ("+-*/%^()".includes(c)) { out.push({ t: "op", v: c }); i++; continue; }
    return null;
  }
  return out;
}

const FUNCS: Record<string, (x: number) => number> = {
  sqrt: Math.sqrt, sin: Math.sin, cos: Math.cos, tan: Math.tan, abs: Math.abs,
  log: Math.log10, ln: Math.log, round: Math.round, floor: Math.floor, ceil: Math.ceil,
};
const CONSTS: Record<string, number> = { pi: Math.PI, e: Math.E };

export function calculate(input: string): number | null {
  const parsed = tokenize(input);
  if (!parsed || parsed.length < 2) return null;
  const toks: Tok[] = parsed;
  if (!toks.some((t) => (t.t === "op" && t.v !== "(" && t.v !== ")") || (t.t === "id" && t.v in FUNCS))) return null;
  let i = 0;
  const peek = () => toks[i];
  const eat = (v: string) => (peek()?.t === "op" && peek()!.v === v ? (i++, true) : false);

  // expr := term (('+'|'-') term)*   term := power (('*'|'/'|'%') power)*
  // power := unary ('^' power)?      unary := '-' unary | primary
  function expr(): number {
    let v = term();
    for (;;) {
      if (eat("+")) v += term();
      else if (eat("-")) v -= term();
      else return v;
    }
  }
  function term(): number {
    let v = power();
    for (;;) {
      if (eat("*")) v *= power();
      else if (eat("/")) v /= power();
      else if (eat("%")) v %= power();
      else return v;
    }
  }
  function power(): number {
    const b = unary();
    return eat("^") ? Math.pow(b, power()) : b;
  }
  function unary(): number {
    if (eat("-")) return -unary();
    if (eat("+")) return unary();
    return primary();
  }
  function primary(): number {
    const t = toks[i++];
    if (!t) throw 0;
    if (t.t === "num") return t.v;
    if (t.t === "op" && t.v === "(") {
      const v = expr();
      if (!eat(")")) throw 0;
      return v;
    }
    if (t.t === "id") {
      if (t.v in CONSTS) return CONSTS[t.v];
      if (t.v in FUNCS) return FUNCS[t.v](primary());
    }
    throw 0;
  }
  try {
    const v = expr();
    return i === toks.length && Number.isFinite(v) ? v : null;
  } catch {
    return null;
  }
}

export function formatNumber(v: number): string {
  return (+v.toPrecision(12)).toLocaleString(undefined, { useGrouping: false, maximumFractionDigits: 10 });
}
