#!/usr/bin/env python3
"""Transpile src/indicators.h (lightgui eb0b5fc) indicator functions to Rust.

Reads /opt/lightgui/src/indicators.h, extracts every `static Lines` function
(f_* and pat_*) plus the static Series/bool/double helpers they call, and
emits crates/xframe-indicators/src/generated.rs plus defs_gen.rs (the 250
entry registry, extracted from the defs_* tables and cross-checked against
data/indicators.json).

Hand-ported (excluded here, live in hand.rs): f_frama, f_stc,
f_cyber_cycle, f_pivots (lambdas / switch), hilbert (lambda).

Usage: python3 transpile.py   (run on hot_newyork; paths are absolute)
"""
import json
import re
import sys
from collections import Counter

SRC = '/opt/lightgui/src/indicators.h'
JSON = '/opt/lightgui_rust/data/indicators.json'
OUT_GEN = '/opt/lightgui_rust/crates/xframe-indicators/src/generated.rs'
OUT_DEFS = '/opt/lightgui_rust/crates/xframe-indicators/src/defs_gen.rs'

HAND_PORTED = {'f_frama', 'f_stc', 'f_cyber_cycle', 'f_pivots', 'hilbert'}
# static helpers hand-written in helpers.rs (inline helpers + pi/pd)
SKIP = {'pi', 'pd'}

# ---------------------------------------------------------------- tokenizer

TOKEN_RE = re.compile(r"""
    (?P<ws>\s+)
  | (?P<comment>//[^\n]*)
  | (?P<str>"(?:\\.|[^"\\])*")
  | (?P<char>'(?:\\.|[^'\\])*')
  | (?P<num>\d+\.\d*(?:[eE][+-]?\d+)?|\.\d+(?:[eE][+-]?\d+)?|\d+(?:[eE][+-]?\d+)?|\d+[uUlL]+)
  | (?P<ident>[A-Za-z_][A-Za-z0-9_]*)
  | (?P<op><<|>>|->|::|\+\+|--|\+=|-=|\*=|/=|==|!=|<=|>=|&&|\|\||.)
""", re.VERBOSE)


class Tok:
    __slots__ = ('kind', 'text')

    def __init__(self, kind, text):
        self.kind = kind
        self.text = text

    def __repr__(self):
        return f'Tok({self.kind},{self.text!r})'


def tokenize(s):
    toks = []
    for m in TOKEN_RE.finditer(s):
        kind = m.lastgroup
        if kind in ('ws', 'comment'):
            continue
        toks.append(Tok(kind, m.group()))
    return toks


def toks_str(toks):
    return ' '.join(t.text for t in toks)


# ------------------------------------------------------------ brace matching

def extract_functions(src):
    """Return list of (ret, name, params_text, body_text) for `static` fns."""
    out = []
    for m in re.finditer(r'static\s+((?:[\w:<>,\s\*&]+?))\s+(\w+)\s*\(', src):
        ret = ' '.join(m.group(1).split())
        name = m.group(2)
        # params: balanced parens from m.end()-1
        i = m.end() - 1
        depth = 0
        j = i
        while j < len(src):
            if src[j] == '(':
                depth += 1
            elif src[j] == ')':
                depth -= 1
                if depth == 0:
                    break
            j += 1
        params = src[i + 1:j]
        # body: next '{' ... matching '}'
        k = src.find('{', j)
        if k < 0:
            continue
        depth = 0
        e = k
        while e < len(src):
            if src[e] == '{':
                depth += 1
            elif src[e] == '}':
                depth -= 1
                if depth == 0:
                    break
            e += 1
        out.append((ret, name, params, src[k + 1:e]))
    return out


# ------------------------------------------------------------- symbol table
# Rust types tracked per function: 'usize' | 'i32' | 'i64' | 'f64' | 'bool'
# | 'Series' | 'Lines' | 'Bar' | 'PC' | 'VecPC' | 'LinReg' | 'DiAdx' | 'Bars'

SERIES_FNS = {
    # name -> (series_arg_positions, f64_arg_positions, extra_args)
    'sma_s': ([0], []), 'ema_s': ([0], []), 'smma_s': ([0], []),
    'wma_s': ([0], []), 'rolling_max': ([0], []), 'rolling_min': ([0], []),
    'rolling_sum': ([0], []), 'stdev_s': ([0], []),
    'rsi_s': ([0], []), 'combine': ([0, 1], []),
    'scale_s': ([0], [1]), 'shift_s': ([0], []), 'diff_s': ([0], []),
    'super_smoother_s': ([0], []), 'sym_smooth': ([0], []),
    'highpass_s': ([0], []), 'instantaneous_trendline': ([0], []),
    'linreg': ([0], []), 'hilbert': ([0], []),
}
BAR_FNS = {'atr_s', 'macd_line', 'stoch_k', 'di_adx', 'swing_index_s',
           'ad_line_s', 'log_returns', 'marks', 'pcs_of'}
FN_RET = {
    'sma_s': 'Series', 'ema_s': 'Series', 'smma_s': 'Series',
    'wma_s': 'Series', 'rolling_max': 'Series', 'rolling_min': 'Series',
    'rolling_sum': 'Series', 'stdev_s': 'Series', 'atr_s': 'Series',
    'rsi_s': 'Series', 'combine': 'Series', 'scale_s': 'Series',
    'shift_s': 'Series', 'diff_s': 'Series', 'closes': 'Series',
    'highs': 'Series', 'lows': 'Series', 'opens': 'Series', 'vols': 'Series',
    'hl2': 'Series', 'hlc3': 'Series', 'ohlc4': 'Series',
    'true_range': 'Series', 'super_smoother_s': 'Series',
    'sym_smooth': 'Series', 'highpass_s': 'Series',
    'instantaneous_trendline': 'Series', 'log_returns': 'Series',
    'swing_index_s': 'Series', 'ad_line_s': 'Series', 'marks': 'Series',
    'stoch_k': 'Series', 'macd_line': 'Series',
    'linreg': 'LinReg', 'di_adx': 'DiAdx', 'hilbert': 'HilbertData',
    'pcs_of': 'VecPC', 'pi': 'usize', 'pd': 'f64',
    'is_doji': 'bool', 'long_body': 'bool', 'small_body': 'bool',
    'avg_before': 'f64',
}
# helpers taking &[PC]
PC_FNS = {'long_body': [0], 'small_body': [0], 'avg_before': [0],
          'is_doji': [0]}


def _push_arg(a, ctx):
    """push/push_back argument: C++ copies the value, Rust moves it —
    clone a bare Series/Lines variable so the source stays usable.
    (Call results and indexed Lines elements are fresh / already cloned.)"""
    s = conv(a, ctx)
    if len(a) == 1 and a[0].kind == 'ident' and \
            expr_type(a, ctx) in ('Series', 'Lines', 'VecPC'):
        return f'{s}.clone()'
    return s

# ------------------------------------------------------- expression typing
# Very small type inference over token slices, enough for f64/int coercion.

class Ctx:
    def __init__(self):
        self.vars = {}   # name -> rust type string
        self.deref = set()  # range-for &mut vars (use as *v)

    def clone(self):
        c = Ctx()
        c.vars = dict(self.vars)
        c.deref = set(self.deref)
        return c


def split_top(toks, sep):
    """Split token list on `sep` at nesting depth 0. Returns list of lists."""
    parts, cur, depth = [], [], 0
    for t in toks:
        if t.text in ('(', '[', '{'):
            depth += 1
        elif t.text in (')', ']', '}'):
            depth -= 1
        if depth == 0 and t.text == sep:
            parts.append(cur)
            cur = []
        else:
            cur.append(t)
    parts.append(cur)
    return parts


def find_top(toks, text):
    depth = 0
    for i, t in enumerate(toks):
        if t.text in ('(', '[', '{'):
            depth += 1
        elif t.text in (')', ']', '}'):
            depth -= 1
        elif depth == 0 and t.text == text:
            return i
    return -1


def match_close(toks, i):
    """Index of the token closing the bracket at position i."""
    pairs = {'(': ')', '[': ']', '{': '}'}
    open_t, close_t = toks[i].text, pairs[toks[i].text]
    depth = 0
    for j in range(i, len(toks)):
        if toks[j].text == open_t:
            depth += 1
        elif toks[j].text == close_t:
            depth -= 1
            if depth == 0:
                return j
    return -1


def strip_parens(toks):
    while len(toks) >= 2 and toks[0].text == '(' and match_close(toks, 0) == len(toks) - 1:
        toks = toks[1:-1]
    return toks


BINOP_PREC = {'||': 1, '&&': 2, '==': 3, '!=': 3, '<': 4, '>': 4,
              '<=': 4, '>=': 4, '+': 5, '-': 5, '*': 6, '/': 6, '%': 6}


def _top_binop_prec(toks):
    """Precedence of the lowest-precedence top-level binary op in toks,
    or None. Parenthesised subexpressions are unwrapped first, since
    conv() strips their parens and must re-add them when the operator
    binds looser than the surrounding one."""
    toks = strip_parens(toks)
    for group in (['||'], ['&&'], ['==', '!='], ['<', '>', '<=', '>='],
                  ['+', '-'], ['*', '/', '%']):
        depth = 0
        for k, tk in enumerate(toks):
            if tk.text in ('(', '[', '{'):
                depth += 1
            elif tk.text in (')', ']', '}'):
                depth -= 1
            elif depth == 0 and tk.text in group:
                if tk.text in ('-', '+'):
                    if k == 0:
                        continue
                    prev = toks[k - 1].text
                    if prev in ('(', '[', '{', ',', '?', ':', '=', '==',
                                '!=', '<', '>', '<=', '>=', '&&', '||',
                                '+', '-', '*', '/', '%', '!', 'return'):
                        continue
                return BINOP_PREC[tk.text]
    return None


def field_type(field):
    """Rust type of a Bar/PC/LinReg/DiAdx/HilbertData member."""
    if field in ('open', 'high', 'low', 'close', 'volume', 'body',
                 'range', 'upper', 'lower', 'o', 'h', 'l', 'c'):
        return 'f64'
    if field == 'bull':
        return 'bool'
    if field in ('slope', 'intercept', 'value', 'plus_di', 'minus_di',
                 'dx', 'adx', 'period', 'phase', 'inphase', 'quadrature'):
        return 'Series'
    return 'unknown'


def expr_type(toks, ctx):
    toks = strip_parens(toks)
    if not toks:
        return 'unknown'
    # unary operators first (before the binary-op scan below, which would
    # otherwise treat a leading '-' as binary with an empty left side)
    if toks[0].text == '!':
        return 'bool'
    if toks[0].text == '-' and len(toks) > 1:
        return expr_type(toks[1:], ctx)
    # ternary
    q = find_top(toks, '?')
    if q >= 0:
        depth = 0
        colon = -1
        for i in range(q + 1, len(toks)):
            if toks[i].text == '?':
                depth += 1
            elif toks[i].text == ':':
                if depth == 0:
                    colon = i
                    break
                depth -= 1
        if colon >= 0:
            return expr_type(toks[q + 1:colon], ctx)
        return 'unknown'
    # binary ops (lowest precedence first for type purposes: any f64 wins)
    for op in ('||', '&&', '==', '!=', '<=', '>=', '<', '>'):
        i = find_top(toks, op)
        if i >= 0:
            if op in ('||', '&&', '==', '!=', '<=', '>=', '<', '>'):
                return 'bool'
    for op in ('+', '-', '*', '/', '%'):
        i = find_top(toks, op)
        if i >= 0:
            lt = expr_type(toks[:i], ctx)
            rt = expr_type(toks[i + 1:], ctx)
            if lt == 'f64' or rt == 'f64':
                return 'f64'
            if lt in ('usize', 'i32', 'i64', 'int') and rt in ('usize', 'i32', 'i64', 'int'):
                return lt
            return 'unknown'
    if toks[0].text == '!' or (toks[0].text == '-' and len(toks) > 1):
        return expr_type(toks[1:], ctx) if toks[0].text == '-' else 'bool'
    if len(toks) == 1:
        t = toks[0]
        if t.kind == 'num':
            if re.search(r'[.eE]', t.text) and not t.text.endswith(('L', 'l')):
                return 'f64'
            return 'int'
        if t.kind == 'ident':
            if t.text in ctx.vars:
                return ctx.vars[t.text]
            if t.text == 'true' or t.text == 'false':
                return 'bool'
            if t.text == 'M_PI':
                return 'f64'
            return 'unknown'
        return 'unknown'
    # casts: (T) expr
    if toks[0].text == '(' and toks[1].kind == 'ident' and toks[1].text in (
            'int', 'size_t', 'double', 'long', 'float', 'unsigned'):
        j = match_close(toks, 0)
        if j >= 0:
            m = {'int': 'i32', 'size_t': 'usize', 'double': 'f64',
                 'long': 'i64', 'float': 'f64'}.get(toks[1].text, 'unknown')
            return m
    # calls
    if len(toks) >= 2 and toks[0].kind == 'ident' and toks[1].text == '(':
        name = toks[0].text
        # trailing .field (e.g. linreg(...).slope, di_adx(...).adx)
        j = match_close(toks, 1)
        if j >= 0 and j + 2 < len(toks) and toks[j + 1].text == '.':
            ft = field_type(toks[j + 2].text)
            if j + 3 < len(toks) and toks[j + 3].text == '[':
                return {'Series': 'f64', 'Lines': 'Series'}.get(ft, ft)
            return ft
        if name in FN_RET:
            return FN_RET[name]
        if name.startswith('f_') or name.startswith('pat_'):
            return 'Lines'
        if name in ('fin',):
            return 'bool'
        if name == 'nanv':
            return 'f64'
        if name.startswith('std::'):
            return 'f64'
        return 'unknown'
    if len(toks) >= 2 and toks[0].text == 'std' and toks[1].text == '::':
        return 'f64'
    # indexing  X[i]  -> element type (with optional trailing .field)
    if len(toks) >= 2 and toks[1].text == '[':
        base = expr_type(toks[:1], ctx)
        elem = {'Series': 'f64', 'Lines': 'Series', 'VecPC': 'PC',
                'Bars': 'Bar', 'Params': 'f64',
                'Vec<(usize, f64)>': '(usize, f64)'}.get(base, 'unknown')
        j = match_close(toks, 1)
        if j >= 0 and j + 2 < len(toks) and toks[j + 1].text == '.':
            f = toks[j + 2].text
            if elem == '(usize, f64)':
                if f in ('0', 'first'):
                    return 'usize'
                if f in ('1', 'second'):
                    return 'f64'
                return 'unknown'
            return field_type(f)
        return elem
    # member access X.field (with optional trailing [i])
    if len(toks) >= 3 and toks[1].text == '.':
        ft = field_type(toks[2].text)
        if len(toks) >= 4 and toks[3].text == '[':
            return {'Series': 'f64', 'Lines': 'Series'}.get(ft, ft)
        return ft
    # vec![...] / Series(...) constructors
    if toks[0].text == 'Series' or (len(toks) >= 2 and toks[0].text == 'vec'):
        return 'Series'
    return 'unknown'


def is_int_lit(toks):
    return len(toks) == 1 and toks[0].kind == 'num' and not re.search(r'[.eE]', toks[0].text)


# --------------------------------------------------- expression conversion

def _index_base(toks, i):
    """Token slice of the base expression of the index at position `i`
    (the `[`). Walks back over `.field` / call(...) / [..] suffixes."""
    j = i - 1
    while j >= 0:
        t = toks[j].text
        if t == '.':
            j -= 1
            continue
        if t in (')', ']'):
            open_t = '(' if t == ')' else '['
            depth = 0
            k = j
            while k >= 0:
                if toks[k].text == t:
                    depth += 1
                elif toks[k].text == open_t:
                    depth -= 1
                    if depth == 0:
                        break
                k -= 1
            j = k - 1
            continue
        if toks[j].kind in ('ident', 'num'):
            return toks[j:i]
        return toks[j + 1:i]
    return toks[0:i]


def _has_top_ternary(toks):
    """True when toks contain a top-level `?` (after unwrapping parens)."""
    return find_top(strip_parens(toks), '?') >= 0


def conv(toks, ctx):
    """Convert a C++ expression token list to a Rust expression string."""
    toks = strip_parens(toks)
    if not toks:
        return ''
    # ternary at this level: cond ? a : b
    q = find_top(toks, '?')
    if q >= 0:
        # find the ':' matching this '?', accounting for nested ternaries
        depth = 0
        colon = -1
        for i in range(q + 1, len(toks)):
            if toks[i].text == '?':
                depth += 1
            elif toks[i].text == ':':
                if depth == 0:
                    colon = i
                    break
                depth -= 1
        cond = conv(toks[:q], ctx)
        then = conv(toks[q + 1:colon], ctx) if colon >= 0 else ''
        els = conv(toks[colon + 1:], ctx) if colon >= 0 else ''
        # C++ truthiness: an int condition is `!= 0` in Rust.
        if colon >= 0 and expr_type(toks[:q], ctx) in ('int', 'usize', 'i32', 'i64'):
            cond = f'({cond}) != 0'
        # a ternary condition that is itself a ternary needs parens
        if colon >= 0 and _has_top_ternary(toks[:q]):
            cond = f'({cond})'
        # coerce the int-typed branch to f64 when the other is f64
        if colon >= 0:
            tt = expr_type(toks[q + 1:colon], ctx)
            et = expr_type(toks[colon + 1:], ctx)
            ints = ('int', 'usize', 'i32', 'i64')
            if tt == 'f64' and et in ints:
                els = f'({els}) as f64'
            elif et == 'f64' and tt in ints:
                then = f'({then}) as f64'
        # NOTE: bare `if` (no outer parens) — callers that embed it as
        # an operand add parens via _has_top_ternary; a bare `if` as a
        # whole RHS / return / argument needs none (and the parens warn).
        return f'if {cond} {{ {then} }} else {{ {els} }}'
    # (int)X - Y >= 0  ->  X >= Y  (usize comparison; C++ casts to int first)
    if (len(toks) >= 7 and toks[0].text == '(' and toks[1].text == 'int'
            and toks[3].text == '-' and toks[5].text == '>='
            and toks[6].text == '0'):
        return f'{conv(toks[2:3], ctx)} >= {conv(toks[4:5], ctx)}'
    # Binary operator at this level: split at the LAST occurrence of the
    # lowest-precedence top-level operator (left-associative, so C++
    # evaluation order is preserved), coerce int operands to f64 when the
    # other side is f64.
    def _depth0_idxs():
        depth = 0
        for k, tk in enumerate(toks):
            if tk.text in ('(', '[', '{'):
                depth += 1
            elif tk.text in (')', ']', '}'):
                depth -= 1
            elif depth == 0:
                yield k

    def _is_unary(k):
        if toks[k].text not in ('-', '+'):
            return False
        if k == 0:
            return True
        prev = toks[k - 1].text
        return prev in ('(', '[', '{', ',', '?', ':', '=', '==', '!=', '<',
                        '>', '<=', '>=', '&&', '||', '+', '-', '*', '/', '%',
                        '!', 'return')

    for group in (['||'], ['&&'], ['==', '!='], ['<', '>', '<=', '>='],
                  ['+', '-'], ['*', '/', '%']):
        hits = [k for k in _depth0_idxs()
                if toks[k].text in group and not _is_unary(k)]
        if not hits:
            continue
        k = hits[-1]
        op = toks[k].text
        left, right = toks[:k], toks[k + 1:]
        if not left or not right:
            continue
        ls, rs = conv(left, ctx), conv(right, ctx)
        lt, rt = expr_type(left, ctx), expr_type(right, ctx)
        # a ternary operand needs parens (a bare `if` cannot sit under
        # a binary operator)
        if _has_top_ternary(left):
            ls = f'({ls})'
        if _has_top_ternary(right):
            rs = f'({rs})'
        # Preserve C++ grouping: conv() strips parens, so re-add them
        # when a subexpression's top-level operator binds looser than
        # `op` (left side) or looser-or-equal (right side, since - and /
        # are not associative).
        p = BINOP_PREC[op]
        lp = _top_binop_prec(left)
        rp = _top_binop_prec(right)
        if lp is not None and lp < p:
            ls = f'({ls})'
        if rp is not None and rp <= p:
            rs = f'({rs})'
        ints = ('int', 'usize', 'i32', 'i64')
        # C++ truthiness for && / || operands.
        if op in ('&&', '||'):
            if lt in ints:
                ls = f'({ls}) != 0'
            if rt in ints:
                rs = f'({rs}) != 0'
            return f'{ls} {op} {rs}'
        # C++ usual arithmetic conversions: int/f64 mixes coerce the
        # int side to f64; usize/i32 mixes coerce the i32 side to usize.
        if op in ('+', '-', '*', '/', '%', '<', '>', '<=', '>=', '==', '!='):
            if lt == 'f64' and rt in ints:
                rs = f'({rs}) as f64'
            elif rt == 'f64' and lt in ints:
                ls = f'({ls}) as f64'
            elif lt == 'usize' and rt in ('i32', 'int'):
                rs = f'({rs}) as usize'
            elif rt == 'usize' and lt in ('i32', 'int'):
                ls = f'({ls}) as usize'
            # `X as T < Y` parses as generic args — parenthesise a
            # cast expression on the left of a comparison.
            if op in ('<', '>', '<=', '>=') and \
                    re.search(r' as (f64|usize|i32|i64)$', ls):
                ls = f'({ls})'
            # C++ unsigned arithmetic wraps (size_t): `i - n + 1` with
            # i == n - 1 wraps back to 0. Rust debug mode panics on
            # usize overflow, so emit wrapping_add/sub for usize + / -.
            # (usize here models C++ size_t; the other side has been
            # coerced to usize above when it was int/i32.)
            if op in ('+', '-') and (lt == 'usize' or rt == 'usize') and \
                    lt in ('usize', 'i32', 'int') and \
                    rt in ('usize', 'i32', 'int'):
                meth = 'wrapping_add' if op == '+' else 'wrapping_sub'
                return f'({ls}).{meth}({rs})'
            return f'{ls} {op} {rs}'
        if lt == 'f64' and rt in ints:
            rs = f'({rs}) as f64'
        elif rt == 'f64' and lt in ints:
            ls = f'({ls}) as f64'
        return f'{ls} {op} {rs}'
    out = []
    i = 0
    while i < len(toks):
        t = toks[i]
        # casts
        if t.text == '(' and i + 2 < len(toks) and toks[i + 1].kind == 'ident' \
                and toks[i + 1].text in ('int', 'size_t', 'double', 'long', 'float'):
            j = match_close(toks, i)
            cast = toks[i + 1].text
            rest = toks[j + 1:]
            # operand: next primary (ident / number / ( ... ) / call)
            operand, used = take_primary(rest, ctx)
            if cast == 'size_t':
                out.append(operand)
            elif cast == 'int':
                out.append(f'({operand}) as i32')
            elif cast in ('double', 'float'):
                out.append(f'({operand}) as f64')
            elif cast == 'long':
                out.append(f'({operand}) as i64')
            i = j + 1 + used
            continue
        # function / method calls and identifiers
        if t.kind == 'ident':
            # std::xxx(...) calls
            if t.text == 'std' and i + 2 < len(toks) and toks[i + 1].text == '::':
                fname = toks[i + 2].text
                j = match_close(toks, i + 3) if i + 3 < len(toks) and toks[i + 3].text == '(' else -1
                if j >= 0:
                    args = split_top(toks[i + 4:j], ',')
                    args = [a for a in args]
                    out.append(conv_std(fname, args, ctx))
                    i = j + 1
                    continue
                i += 3
                continue
            # fin(x) / nanv()
            if t.text == 'fin' and i + 1 < len(toks) and toks[i + 1].text == '(':
                j = match_close(toks, i + 1)
                arg = conv(toks[i + 2:j], ctx)
                out.append(f'({arg}).is_finite()')
                i = j + 1
                continue
            if t.text == 'nanv':
                out.append('f64::NAN')
                if i + 2 < len(toks) and toks[i + 1].text == '(' and toks[i + 2].text == ')':
                    i += 3  # nanv ( )
                elif i + 1 < len(toks) and toks[i + 1].text == '(':
                    j = match_close(toks, i + 1)
                    i = j + 1
                else:
                    i += 1
                continue
            # M_PI
            if t.text == 'M_PI':
                out.append('std::f64::consts::PI')
                i += 1
                continue
            # generic call NAME(...)
            if i + 1 < len(toks) and toks[i + 1].text == '(':
                j = match_close(toks, i + 1)
                args = split_top(toks[i + 2:j], ',')
                out.append(conv_call(t.text, args, ctx))
                i = j + 1
                continue
            # deref range-for vars
            if t.text in ctx.deref:
                out.append(f'*{t.text}')
                i += 1
                continue
            out.append(t.text)
            i += 1
            continue
        if t.text == '.':
            # .size() -> .len() ; .empty() -> .is_empty()
            if i + 3 < len(toks) and toks[i + 1].text == 'size':
                out.append('.len()')
                i += 4  # . size ( )
                continue
            if i + 3 < len(toks) and toks[i + 1].text == 'empty':
                out.append('.is_empty()')
                i += 4
                continue
            # std::pair fields
            if i + 1 < len(toks) and toks[i + 1].text == 'first':
                out.append('.0')
                i += 2
                continue
            if i + 1 < len(toks) and toks[i + 1].text == 'second':
                out.append('.1')
                i += 2
                continue
            if i + 3 < len(toks) and toks[i + 1].text == 'back':
                out.append('.last().copied().unwrap_or(f64::NAN)')
                i += 4  # . back ( )
                continue
            out.append('.')
            i += 1
            continue
        if t.text == '[':
            # Recurse into the index so nested ternaries / ops convert.
            j = match_close(toks, i)
            out.append('[' + conv(toks[i + 1:j], ctx) + ']')
            bracket = i
            i = j + 1
            # C++ copies a Series out of a Lines value; Rust moves it.
            # Clone when the base is Lines-typed and the element is used
            # by value (a following `.field` does not move it).
            if not (i < len(toks) and toks[i].text == '.'):
                base = _index_base(toks, bracket)
                if expr_type(base, ctx) == 'Lines':
                    out.append('.clone()')
            continue
        if t.text == '(':
            # Grouping paren (calls are consumed in the ident branch):
            # recurse so nested ternaries / ops convert.
            j = match_close(toks, i)
            out.append('(' + conv(toks[i + 1:j], ctx) + ')')
            i = j + 1
            continue
        if t.text == '{':
            # braced init list {a, b} -> vec![a, b] (or &[..] in call args,
            # handled by conv_call; here plain)
            j = match_close(toks, i)
            inner = split_top(toks[i + 1:j], ',')
            parts = [conv(a, ctx) for a in inner if a]
            out.append('vec![' + ', '.join(parts) + ']')
            i = j + 1
            continue
        if t.text == 'Series' and i + 1 < len(toks) and toks[i + 1].text == '(':
            j = match_close(toks, i + 1)
            args = split_top(toks[i + 2:j], ',')
            if len(args) == 1:
                out.append(f'vec![0.0; {conv(args[0], ctx)}]')
            elif len(args) == 2:
                out.append(f'vec![{conv(args[1], ctx)}; {conv(args[0], ctx)}]')
            else:
                out.append('vec![]')
            i = j + 1
            continue
        # numbers: 0L -> 0i64
        if t.kind == 'num' and t.text.endswith(('L', 'l')):
            out.append(t.text[:-1] + 'i64')
            i += 1
            continue
        out.append(t.text)
        i += 1
    # fix binary f64/int mixing: post-process is hard on strings; instead
    # rely on conv_call arg coercion + assignment coercion at stmt level.
    return ''.join(out) if False else ' '.join(out)


def take_primary(toks, ctx):
    """Take one primary expression (ident/number/paren-group/call/index)
    from the front of toks; return (rust_str, tokens_used)."""
    if not toks:
        return '', 0
    if toks[0].text == '(':
        j = match_close(toks, 0)
        return conv(toks[:j + 1], ctx), j + 1
    if toks[0].kind in ('ident', 'num'):
        # A std::xxx(...) or X::Y(...) call: convert the whole call.
        if len(toks) >= 4 and toks[1].text == '::' and toks[3].text == '(':
            j = match_close(toks, 3)
            return conv(toks[:j + 1], ctx), j + 1
        if len(toks) >= 2 and toks[1].text == '(':
            j = match_close(toks, 1)
            return conv(toks[:j + 1], ctx), j + 1
        # call or index chain
        used = 1
        s = conv([toks[0]], ctx)
        while used < len(toks) and toks[used].text in ('(', '[', '.'):
            if toks[used].text == '(':
                j = match_close(toks, used)
                s = conv(toks[:j + 1], ctx)
                used = j + 1
            elif toks[used].text == '[':
                j = match_close(toks, used)
                s = f'{s}[{conv(toks[used + 1:j], ctx)}]'
                used = j + 1
            else:
                # .field or .method(...)
                if used + 3 < len(toks) and toks[used + 1].text == 'size':
                    s += '.len()'
                    used += 4
                elif used + 1 < len(toks):
                    s += '.' + toks[used + 1].text
                    used += 2
                else:
                    used += 1
        return s, used
    return toks[0].text, 1


def _float_lit_f64(a):
    """If `a` is a bare float literal (or -literal), return it with an
    f64 suffix (a bare `(1.0).min(x)` receiver is ambiguous); else None."""
    a2 = strip_parens(a)
    if len(a2) == 1 and a2[0].kind == 'num' and \
            re.search(r'[.eE]', a2[0].text):
        return a2[0].text + 'f64'
    if len(a2) == 2 and a2[0].text == '-' and a2[1].kind == 'num' and \
            re.search(r'[.eE]', a2[1].text):
        return '(-' + a2[1].text + 'f64)'
    return None


def conv_std(fname, args, ctx):
    """Convert std::xxx(...) to a Rust method call. Float math fns take
    f64, so integer arguments are coerced (C++ converts implicitly)."""
    def recv(k):
        """Method receiver: coerce ints to f64, and give bare float
        literals an f64 suffix."""
        a = args[k]
        lit = _float_lit_f64(a)
        if lit is not None:
            return lit
        return coerce_f64(a, ctx)

    one = lambda k: coerce_f64(args[k], ctx) if k < len(args) else ''
    if fname in ('fabs',):
        return f'({recv(0)}).abs()'
    if fname == 'sqrt':
        return f'({recv(0)}).sqrt()'
    if fname == 'log':
        return f'({recv(0)}).ln()'
    if fname == 'log10':
        return f'({recv(0)}).log10()'
    if fname == 'exp':
        return f'({recv(0)}).exp()'
    if fname == 'sin':
        return f'({recv(0)}).sin()'
    if fname == 'cos':
        return f'({recv(0)}).cos()'
    if fname == 'tan':
        return f'({recv(0)}).tan()'
    if fname == 'atan':
        return f'({recv(0)}).atan()'
    if fname == 'floor':
        return f'({recv(0)}).floor()'
    if fname == 'ceil':
        return f'({recv(0)}).ceil()'
    if fname == 'pow':
        return f'({recv(0)}).powf({one(1)})'
    if fname in ('max', 'min'):
        # coerce only a mixed int/f64 pair; int/int stays int.
        a0, a1 = args[0], args[1]
        t0, t1 = expr_type(a0, ctx), expr_type(a1, ctx)
        s0, s1 = conv(a0, ctx), conv(a1, ctx)
        ints = ('int', 'usize', 'i32', 'i64')
        if t0 == 'f64' and t1 in ints:
            s1 = f'({s1}) as f64'
        elif t1 == 'f64' and t0 in ints:
            s0 = f'({s0}) as f64'
        lit = _float_lit_f64(a0)
        if lit is not None:
            s0 = lit
        return f'({s0}).{fname}({s1})'
    if fname == 'abs':
        return f'({recv(0)}).abs()'
    # unknown std:: call: keep verbatim-ish
    return f'std::{fname}(' + ', '.join(conv(a, ctx) for a in args) + ')'


def coerce_f64(arg_toks, ctx):
    """Convert arg tokens; wrap in `as f64` when the arg is int-typed."""
    s = conv(arg_toks, ctx)
    if expr_type(arg_toks, ctx) in ('int', 'usize', 'i32', 'i64'):
        return f'({s}) as f64'
    return s


def conv_call(name, args, ctx):
    """Convert a function call, inserting & for Series args and fixing
    default args / int->f64 literals per the known signatures."""
    args = [a for a in args]
    # braced-init args: {(double)t} -> &[t as f64]
    def conv_arg(a):
        a2 = strip_parens(a)
        if a2 and a2[0].text == '{':
            j = match_close(a2, 0)
            inner = split_top(a2[1:j], ',')
            parts = []
            for x in inner:
                if not x:
                    continue
                s = conv(x, ctx)
                if len(x) == 1 and x[0].kind == 'num' and \
                        '.' not in x[0].text and 'e' not in x[0].text.lower():
                    s = x[0].text + '.0'
                elif expr_type(x, ctx) in ('int', 'usize', 'i32', 'i64'):
                    s = f'({s}) as f64'
                parts.append(s)
            return '&[' + ', '.join(parts) + ']'
        return conv(a, ctx)

    def usize_arg(a):
        """Period/count arg: C++ `int` converts implicitly to usize."""
        s = conv_arg(a)
        if expr_type(a, ctx) == 'i32':
            return f'({s}) as usize'
        return s

    def series_arg(a):
        s = conv_arg(a)
        if s.startswith('&'):
            return s
        return '&' + s

    # Series(n, v) / Series(n) constructors (the walk's Series branch is
    # shadowed by the generic-call branch, so handle them here).
    if name == 'Series':
        if len(args) == 1:
            return f'vec![0.0; {conv_arg(args[0])}]'
        if len(args) == 2:
            return f'vec![{conv_arg(args[1])}; {conv_arg(args[0])}]'
        return 'vec![]'
    if name == 'Lines':
        if len(args) == 1:
            return f'vec![Vec::new(); {conv_arg(args[0])}]'
        return 'Vec::new()'
    if name in SERIES_FNS:
        sargs, fargs = SERIES_FNS[name]
        out = []
        for k, a in enumerate(args):
            if k in sargs:
                out.append(series_arg(a))
            elif k in fargs:
                out.append(coerce_f64(a, ctx))
            else:
                out.append(usize_arg(a))
        if name == 'diff_s' and len(args) == 1:
            out.append('1')
        if name == 'stdev_s' and len(args) == 2:
            out.append('false')
        return f'{name}(' + ', '.join(out) + ')'
    if name in BAR_FNS:
        out = []
        for k, a in enumerate(args):
            out.append(conv_arg(a) if k == 0 else usize_arg(a))
        return f'{name}(' + ', '.join(out) + ')'
    if name in PC_FNS:
        out = []
        for k, a in enumerate(args):
            if k in PC_FNS[name]:
                out.append(series_arg(a))
            else:
                out.append(usize_arg(a))
        return f'{name}(' + ', '.join(out) + ')'
    if name == 'pi':
        return f'pi(' + ', '.join(conv_arg(a) for a in args) + ')'
    if name == 'pd':
        out = []
        for k, a in enumerate(args):
            if k == 2 and is_int_lit(a):
                out.append(a[0].text + '.0')
            else:
                out.append(conv_arg(a))
        return f'pd(' + ', '.join(out) + ')'
    if name == 'scale_s':
        return f'scale_s({series_arg(args[0])}, {coerce_f64(args[1], ctx)})'
    if name.startswith('f_') or name.startswith('pat_'):
        # (bars: &[Bar], params: &[f64]) — first arg is already a slice
        return f'{name}(' + ', '.join(conv_arg(a) for a in args) + ')'
    if name == 'push_back':
        out = []
        for a in args:
            a2 = strip_parens(a)
            if a2 and a2[0].text == '{':
                # push_back({x, y}) -> push((x, y))  (std::pair)
                j = match_close(a2, 0)
                inner = split_top(a2[1:j], ',')
                out.append('(' + ', '.join(conv(x, ctx) for x in inner if x) + ')')
            else:
                out.append(_push_arg(a, ctx))
        return 'push(' + ', '.join(out) + ')'
    if name == 'push':
        # C++ push_back copies; Rust push moves — clone Series/Lines args.
        return 'push(' + ', '.join(_push_arg(a, ctx) for a in args) + ')'
    # generic: leave, with per-arg conversion
    return f'{name}(' + ', '.join(conv_arg(a) for a in args) + ')'

# ------------------------------------------------------- statement parser
# Statements are dicts: ('if', cond, then, els) | ('for', var, start, end,
# incl, body) | ('rangefor', var, expr, mut, body) | ('block', [stmts]) |
# ('return', expr|None) | ('decl', [(name, rusttype, init|None, ctor|None)])
# | ('expr', text) | ('break',) | ('continue',)

TYPE_START = {'Series', 'Lines', 'double', 'int', 'bool', 'size_t', 'long',
              'const', 'auto', 'Bar', 'PC', 'DiAdx', 'LinReg', 'HilbertData',
              'std', 'unsigned', 'float', 'char', 'std::vector'}


def parse_stmts(toks, i, ctx):
    """Parse statements until `}` or end. Returns (stmts, next_i)."""
    stmts = []
    n = len(toks)
    while i < n:
        if toks[i].text == '}':
            return stmts, i + 1
        if toks[i].text == ';':
            i += 1
            continue
        stmt, i = parse_stmt(toks, i, ctx)
        if stmt is not None:
            stmts.append(stmt)
    return stmts, i


def parse_stmt(toks, i, ctx):
    t = toks[i].text
    if t == '{':
        # NOTE: parse with the SAME ctx (not a clone) so declarations
        # inside the block register their types for later coercion.
        body, j = parse_stmts(toks, i + 1, ctx)
        return ('block', body), j
    if t == 'if':
        j = match_close(toks, i + 1)
        cond = toks[i + 2:j]
        then, k = parse_stmt(toks, j + 1, ctx)
        els = None
        if k < len(toks) and toks[k].text == 'else':
            els, k = parse_stmt(toks, k + 1, ctx)
        return ('if', cond, then, els), k
    if t == 'for':
        return parse_for(toks, i, ctx)
    if t == 'return':
        j = i + 1
        while j < len(toks) and toks[j].text != ';':
            j += 1
        return ('return', toks[i + 1:j]), j + 1
    if t == 'break':
        return ('break',), i + 2
    if t == 'continue':
        return ('continue',), i + 2
    if t == 'switch':
        raise ValueError('switch not supported (hand-port this function)')
    # declaration? starts with a type keyword
    if t in TYPE_START or (t == 'const'):
        j = i
        while j < len(toks) and toks[j].text != ';':
            j += 1
        return parse_decl(toks[i:j], ctx), j + 1
    # (void)x; — C++ unused-parameter silencer; drop the statement.
    if t == '(' and i + 1 < len(toks) and toks[i + 1].text == 'void':
        j = i
        while j < len(toks) and toks[j].text != ';':
            j += 1
        return None, j + 1
    # expression statement
    j = i
    while j < len(toks) and toks[j].text != ';':
        j += 1
    return ('expr', toks[i:j]), j + 1


def parse_for(toks, i, ctx):
    # for ( ... ) body
    j = match_close(toks, i + 1)
    head = toks[i + 2:j]
    body, k = parse_stmt(toks, j + 1, ctx)
    # range-for: T [&] var : expr — only when the head has no top-level
    # ';' (a classic for's condition may contain a ternary ':').
    if len(split_top(head, ';')) == 1:
        colon = find_top(head, ':')
        if colon >= 0:
            lhs, rhs = head[:colon], head[colon + 1:]
            mut = any(x.text == '&' for x in lhs)
            var = lhs[-1].text
            if mut:
                ctx.deref.add(var)
            return ('rangefor', var, rhs, mut, body), k
    parts = split_top(head, ';')
    init, cond, inc = parts[0], parts[1], parts[2]
    # init: [T] var = expr
    var = None
    start = None
    if init:
        eq = find_top(init, '=')
        if eq >= 0:
            var = init[eq - 1].text
            start = init[eq + 1:]
        else:
            var = init[-1].text
            start = None
    # cond: var < end | var <= end | var + K < end
    end = None
    incl = False
    if cond:
        for op in ('<=', '<'):
            o = find_top(cond, op)
            if o >= 0:
                lhs, rhs = cond[:o], cond[o + 1:]
                incl = (op == '<=')
                # lhs may be `var + K`
                plus = find_top(lhs, '+')
                if plus >= 0 and is_int_lit(lhs[plus + 1:]):
                    kk = int(lhs[plus + 1].text)
                    end = ('sub', rhs, kk)
                else:
                    end = ('plain', rhs, 0)
                break
    return ('for', var, start, end, incl, inc, body), k


def parse_decl(toks, ctx):
    """Parse `Type declarator, declarator;` -> ('decl', [...])."""
    # strip leading const
    idx = 0
    is_const = False
    if toks and toks[0].text == 'const':
        is_const = True
        idx = 1
    # type tokens up to first declarator identifier
    # find the declarator list start: after the type name(s)
    # type may be: Series | Lines | double | int | bool | size_t | long |
    #   Bar | PC | DiAdx | LinReg | std::vector<...> | auto
    t = toks[idx].text
    if t == 'std':
        # std::vector<...> — find the end of the <...> region; a `>>`
        # token counts as two closers.
        depth = 0
        gt = None
        seen_lt = False
        for k in range(idx, len(toks)):
            if toks[k].text == '<':
                depth += 1
                seen_lt = True
            elif toks[k].text == '>':
                depth -= 1
            elif toks[k].text == '>>':
                depth -= 2
            if seen_lt and depth == 0:
                gt = k
                break
        type_s = toks_str(toks[idx:gt + 1]) if gt is not None else ''
        if 'pair' in type_s:
            rusttype = 'Vec<(usize, f64)>'
        elif 'PC' in type_s:
            rusttype = 'VecPC'
        else:
            rusttype = 'Series'
        rest = toks[gt + 1:] if gt is not None else toks[idx + 1:]
    elif t in ('Series', 'Lines', 'double', 'int', 'bool', 'size_t', 'long',
              'Bar', 'PC', 'DiAdx', 'LinReg', 'HilbertData', 'float'):
        rusttype = {'Series': 'Series', 'Lines': 'Lines', 'double': 'f64',
                    'int': 'i32', 'bool': 'bool', 'size_t': 'usize',
                    'long': 'i64', 'Bar': 'Bar', 'PC': 'PC',
                    'DiAdx': 'DiAdx', 'LinReg': 'LinReg',
                    'HilbertData': 'HilbertData', 'float': 'f64'}[t]
        rest = toks[idx + 1:]
    elif t == 'auto':
        rusttype = 'auto'
        rest = toks[idx + 1:]
    else:
        raise ValueError('unknown decl type: ' + toks_str(toks))
    decls = []
    for d in split_top(rest, ','):
        if not d:
            continue
        # reference?  & name = ...  or  name = ...
        ref = False
        if d and d[0].text == '&':
            ref = True
            d = d[1:]
        name = d[0].text
        init = None
        ctor = None
        arr = None
        if len(d) >= 2 and d[1].text == '[':
            # C array: double L[4] = {0, 0, 0, 0};
            j = match_close(d, 1)
            size = d[2:j]
            elems = None
            if len(d) > j + 2 and d[j + 1].text == '=' and d[j + 2].text == '{':
                k = match_close(d, j + 2)
                elems = split_top(d[j + 3:k], ',')
            arr = (size, elems)
        elif len(d) >= 2 and d[1].text == '=':
            init = d[2:]
        elif len(d) >= 2 and d[1].text == '(':
            j = match_close(d, 1)
            ctor = d[2:j]
        decls.append((name, rusttype, init, ctor, ref, is_const, arr))
    # Resolve `int` locals: periods (from pi() or usize exprs) become
    # usize; plain counters / direction flags stay i32. `dir` is signed.
    resolved = []
    for (name, rt, init, ctor, ref, _c, arr) in decls:
        if arr is not None:
            # C array: indexable like a Series for typing purposes.
            ctx.vars[name] = 'Series'
            resolved.append((name, rt, init, ctor, ref, _c, arr))
            continue
        if rt == 'i32':
            s = toks_str(init) if init else ''
            if name == 'dir':
                rt2 = 'i32'
            elif 'pi (' in s or 'pi(' in s:
                rt2 = 'usize'
            elif init is not None and expr_type(init, ctx) == 'usize':
                rt2 = 'usize'
            elif name in ('n', 't', 'k', 's', 'm', 'r', 'lag', 'NL', 'pole'):
                rt2 = 'usize'
            else:
                rt2 = 'i32'
            ctx.vars[name] = rt2
            resolved.append((name, rt2, init, ctor, ref, _c, arr))
        elif rt == 'auto':
            ctx.vars[name] = 'unknown'
            resolved.append((name, rt, init, ctor, ref, _c, arr))
        else:
            ctx.vars[name] = rt
            resolved.append((name, rt, init, ctor, ref, _c, arr))
    return ('decl', resolved)


# ------------------------------------------------------------ Rust emitter

def needs_mut(name, rest_toks):
    """True when `name` is assigned / indexed-assigned / pushed later."""
    for i, t in enumerate(rest_toks):
        if t.kind == 'ident' and t.text == name:
            # pre-increment / pre-decrement: ++x / --x
            if i > 0 and rest_toks[i - 1].text in ('++', '--'):
                return True
            # mutably borrowed: &mut name
            if i >= 2 and rest_toks[i - 1].text == 'mut' and \
                    rest_toks[i - 2].text == '&':
                return True
            nxt = rest_toks[i + 1] if i + 1 < len(rest_toks) else None
            if nxt is None:
                continue
            if nxt.text in ('=', '+=', '-=', '*=', '/=', '++', '--'):
                return True
            if nxt.text == '[':
                # indexed write only: s[i] = ... (a read is not a
                # mutation). Find the matching ']' and require an
                # assignment op after it.
                depth = 0
                k = i + 1
                while k < len(rest_toks):
                    if rest_toks[k].text == '[':
                        depth += 1
                    elif rest_toks[k].text == ']':
                        depth -= 1
                        if depth == 0:
                            break
                    k += 1
                if k + 1 < len(rest_toks) and rest_toks[k + 1].text in \
                        ('=', '+=', '-=', '*=', '/=', '++', '--'):
                    return True
            if nxt.text == '.' and i + 2 < len(rest_toks) and \
                    rest_toks[i + 2].text in ('push', 'push_back', 'assign',
                                              'iter_mut'):
                return True
            # field write through a struct: r.slope = ... / r.slope[i] = ...
            # / r.slope.assign(...) — the token after `.field` decides.
            if nxt.text == '.' and i + 3 < len(rest_toks):
                after = rest_toks[i + 3].text
                if after in ('=', '+=', '-=', '*=', '/=', '++', '--'):
                    return True
                if after == '.' and i + 4 < len(rest_toks) and \
                        rest_toks[i + 4].text in ('push', 'push_back',
                                                  'assign', 'iter_mut'):
                    return True
                if after == '[':
                    # indexed field write: find the matching ']' and
                    # require an assignment op after it (a read is not
                    # a mutation).
                    depth = 0
                    k = i + 3
                    while k < len(rest_toks):
                        if rest_toks[k].text == '[':
                            depth += 1
                        elif rest_toks[k].text == ']':
                            depth -= 1
                            if depth == 0:
                                break
                        k += 1
                    if k + 1 < len(rest_toks) and rest_toks[k + 1].text in \
                            ('=', '+=', '-=', '*=', '/=', '++', '--'):
                        return True
    return False


def needs_mut_ref(name, rest_toks):
    """True when a field is written through the reference `name`
    (`p.field = ...`, `p.field[i] = ...`, `p.field.assign(...)`) — the
    reference itself must be `&mut`, even if its binding is never
    reassigned."""
    for i, t in enumerate(rest_toks):
        if t.kind == 'ident' and t.text == name:
            nxt = rest_toks[i + 1] if i + 1 < len(rest_toks) else None
            if nxt is None or nxt.text != '.':
                continue
            if i + 3 >= len(rest_toks):
                continue
            after = rest_toks[i + 3].text
            if after in ('=', '+=', '-=', '*=', '/=', '++', '--'):
                return True
            if after == '.' and i + 4 < len(rest_toks) and \
                    rest_toks[i + 4].text in ('push', 'push_back', 'assign',
                                              'iter_mut'):
                return True
            if after == '[':
                depth = 0
                k = i + 3
                while k < len(rest_toks):
                    if rest_toks[k].text == '[':
                        depth += 1
                    elif rest_toks[k].text == ']':
                        depth -= 1
                        if depth == 0:
                            break
                    k += 1
                if k + 1 < len(rest_toks) and rest_toks[k + 1].text in \
                        ('=', '+=', '-=', '*=', '/=', '++', '--'):
                    return True
    return False


def needs_mut_binding(name, rest_toks):
    """True when the reference binding `name` itself is reassigned
    (`p = ...`, `p += ...`, `++p`) — field writes through it do not
    count (they are needs_mut_ref's job)."""
    for i, t in enumerate(rest_toks):
        if t.kind == 'ident' and t.text == name:
            if i > 0 and rest_toks[i - 1].text in ('++', '--'):
                return True
            nxt = rest_toks[i + 1] if i + 1 < len(rest_toks) else None
            if nxt is None:
                continue
            if nxt.text in ('=', '+=', '-=', '*=', '/=', '++', '--'):
                return True
            if nxt.text == '.' and i + 2 < len(rest_toks) and \
                    rest_toks[i + 2].text in ('push', 'push_back', 'assign',
                                              'iter_mut'):
                return True
    return False


def emit_stmt(stmt, ctx, rest_toks, ind):
    kind = stmt[0]
    pad = '    ' * ind
    if kind == 'block':
        lines = [pad + '{']
        for pos, s in enumerate(stmt[1]):
            # rest of THIS block (not the enclosing one) — a variable
            # declared here is only visible to its later siblings.
            inner_rest = []
            for s2 in stmt[1][pos + 1:]:
                inner_rest += stmt_tokens(s2)
            lines += emit_stmt(s, ctx, inner_rest, ind + 1)
        lines.append(pad + '}')
        return lines
    if kind == 'if':
        _, cond, then, els = stmt
        c = conv(cond, ctx)
        if expr_type(cond, ctx) in ('int', 'usize', 'i32', 'i64'):
            c = f'({c}) != 0'
        if _has_top_ternary(cond):
            c = f'({c})'
        lines = [f'{pad}if {c} {{']
        lines += emit_stmt(then, ctx, rest_toks, ind + 1)
        if els is None:
            lines.append(pad + '}')
        else:
            lines.append(pad + '} else {')
            lines += emit_stmt(els, ctx, rest_toks, ind + 1)
            lines.append(pad + '}')
        return lines
    if kind == 'for':
        return emit_for(stmt, ctx, ind)
    if kind == 'rangefor':
        return emit_rangefor(stmt, ctx, ind)
    if kind == 'return':
        expr = stmt[1]
        if expr and expr[0].text == '{':
            j = match_close(expr, 0)
            inner = [a for a in split_top(expr[1:j], ',') if a]
            parts = []
            for idx, a in enumerate(inner):
                s = conv(a, ctx)
                # C++ copies a Series/Lines value into the returned vec;
                # Rust moves it — clone a bare variable that is also used
                # (borrowed or moved) in another element of the same vec.
                if len(a) == 1 and a[0].kind == 'ident':
                    name = a[0].text
                    if ctx.vars.get(name) in ('Series', 'Lines', 'VecPC'):
                        others = [b for j2, b in enumerate(inner)
                                  if j2 != idx]
                        if any(any(t.text == name for t in b)
                               for b in others):
                            s = f'{s}.clone()'
                parts.append(s)
            return [f'{pad}return vec![{", ".join(parts)}];']
        if not expr:
            return [pad + 'return;']
        return [f'{pad}return {conv(expr, ctx)};']
    if kind == 'break':
        return [pad + 'break;']
    if kind == 'continue':
        return [pad + 'continue;']
    if kind == 'decl':
        lines = []
        for (name, rt, init, ctor, ref, is_const, arr) in stmt[1]:
            mut = 'mut ' if needs_mut(name, rest_toks) else ''
            # A local that is never referenced again (not in later
            # statements, nor in a sibling declarator's initializer)
            # warns as unused — prefix it with an underscore.
            referenced = any(t.kind == 'ident' and t.text == name
                             for t in rest_toks)
            if not referenced:
                for (n2, _rt2, init2, ctor2, _r2, _c2, _a2) in stmt[1]:
                    if n2 == name:
                        continue
                    if any(t.kind == 'ident' and t.text == name
                           for t in (init2 or []) + (ctor2 or [])):
                        referenced = True
                        break
            if not referenced:
                name = '_' + name
            rust_ty = {'Series': 'Series', 'Lines': 'Lines', 'f64': 'f64',
                       'usize': 'usize', 'i32': 'i32', 'i64': 'i64',
                       'bool': 'bool', 'Bar': 'Bar', 'PC': 'PC',
                       'VecPC': 'Vec<PC>', 'DiAdx': 'DiAdx',
                       'LinReg': 'LinReg', 'Vec<(usize, f64)>': 'Vec<(usize, f64)>',
                       'HilbertData': 'HilbertData'}.get(rt, rt)
            if arr is not None:
                size_toks, elems = arr
                size_s = conv(size_toks, ctx)
                if elems is not None:
                    parts = []
                    for e in elems:
                        if not e:
                            continue
                        s = conv(e, ctx)
                        if rust_ty == 'f64':
                            if len(e) == 1 and e[0].kind == 'num' and \
                                    '.' not in e[0].text and 'e' not in e[0].text.lower():
                                s = e[0].text + '.0'
                            elif expr_type(e, ctx) in ('int', 'usize', 'i32', 'i64'):
                                s = f'({s}) as f64'
                        parts.append(s)
                    lines.append(f'{pad}let {mut}{name}: [{rust_ty}; {size_s}] = [{", ".join(parts)}];')
                else:
                    lines.append(f'{pad}let {mut}{name}: [{rust_ty}; {size_s}] = [0.0; {size_s}];')
                continue
            if rt == 'auto':
                rust_ty = None
            if ref:
                # const Bar& c = b[i];  /  PC& p = v[i];
                # The binding needs `mut` only when reassigned; the
                # reference needs `&mut` when a field is written through
                # it (a `let mut p = &mut ...` with no reassignment warns).
                if init:
                    bmut = 'mut ' if needs_mut_binding(name, rest_toks) else ''
                    rmut = 'mut ' if needs_mut_ref(name, rest_toks) else ''
                    lines.append(f'{pad}let {bmut}{name} = &{rmut}{conv(init, ctx)};')
                continue
            if ctor is not None:
                args = split_top(ctor, ',')
                if rust_ty == 'Vec<PC>':
                    if len(args) == 1:
                        lines.append(f'{pad}let {mut}{name}: {rust_ty} = vec![PC::default(); {conv(args[0], ctx)}];')
                    elif len(args) == 2:
                        lines.append(f'{pad}let {mut}{name}: {rust_ty} = vec![{conv(args[1], ctx)}; {conv(args[0], ctx)}];')
                    else:
                        lines.append(f'{pad}let {mut}{name}: {rust_ty} = Vec::new();')
                elif rust_ty in ('Series', 'Vec<PC>'):
                    if len(args) == 1:
                        lines.append(f'{pad}let {mut}{name}: {rust_ty} = vec![0.0; {conv(args[0], ctx)}];')
                    elif len(args) == 2:
                        lines.append(f'{pad}let {mut}{name}: {rust_ty} = vec![{conv(args[1], ctx)}; {conv(args[0], ctx)}];')
                    else:
                        lines.append(f'{pad}let {mut}{name}: {rust_ty} = Vec::new();')
                else:
                    lines.append(f'{pad}let {mut}{name} = {rust_ty}::new();')
                continue
            if init is None:
                default = {'Series': 'Vec::new()', 'Lines': 'Vec::new()',
                           'f64': '0.0', 'usize': '0', 'i32': '0',
                           'i64': '0', 'bool': 'false',
                           'Vec<PC>': 'Vec::new()'}.get(rust_ty, 'Default::default()')
                lines.append(f'{pad}let {mut}{name}: {rust_ty} = {default};')
                continue
            rhs = conv(init, ctx)
            # coerce int -> f64 when the target is f64
            if rust_ty == 'f64' and expr_type(init, ctx) in ('int', 'usize', 'i32', 'i64'):
                rhs = f'({rhs}) as f64'
            if rust_ty == 'usize' and expr_type(init, ctx) in ('int',):
                rhs = f'({rhs}) as usize'
            if rust_ty:
                lines.append(f'{pad}let {mut}{name}: {rust_ty} = {rhs};')
            else:
                lines.append(f'{pad}let {mut}{name} = {rhs};')
        return lines
    if kind == 'expr':
        return [pad + emit_expr_stmt(stmt[1], ctx) + ';']
    raise ValueError(f'unknown stmt {kind}')


def emit_expr_stmt(toks, ctx):
    """Convert an expression statement (assignment / call / inc-dec)."""
    # X.assign(n, v)  ->  X = vec![v; n]  (C++ vector assign)
    for i, t in enumerate(toks):
        if t.text == '.' and i + 2 < len(toks) and toks[i + 1].text == 'assign' \
                and toks[i + 2].text == '(':
            j = match_close(toks, i + 2)
            args = split_top(toks[i + 3:j], ',')
            if len(args) == 2:
                recv = conv(toks[:i], ctx)
                return (f'{recv} = vec![{conv(args[1], ctx)}; '
                        f'{conv(args[0], ctx)}]')
    # chained assignment: a = b = expr  ->  b = expr; a = b
    i = find_top(toks, '=')
    if i >= 0:
        rhs = toks[i + 1:]
        if find_top(rhs, '=') >= 0:
            inner = emit_expr_stmt(rhs, ctx)
            j = find_top(rhs, '=')
            inner_lhs = conv(rhs[:j], ctx)
            return f'{inner}; {conv(toks[:i], ctx)} = {inner_lhs}'
    # find top-level assignment op
    for op in ('+=', '-=', '*=', '/=', '='):
        i = find_top(toks, op)
        if i >= 0:
            lhs = conv(toks[:i], ctx)
            # never clone an assignment target (the walk appends
            # `.clone()` to Lines indexes used by value)
            if lhs.endswith('.clone()'):
                lhs = lhs[:-len('.clone()')].rstrip()
            rhs = conv(toks[i + 1:], ctx)
            ltype = expr_type(toks[:i], ctx)
            rtype = expr_type(toks[i + 1:], ctx)
            if op == '=' and ltype == 'f64' and rtype in ('int', 'usize', 'i32', 'i64'):
                rhs = f'({rhs}) as f64'
            if op in ('+=', '-=', '*=', '/=') and ltype == 'f64' and rtype in ('int', 'usize', 'i32', 'i64'):
                rhs = f'({rhs}) as f64'
            # int <-> int assignment: coerce to the target type
            if ltype in ('int', 'usize', 'i32', 'i64') and \
                    rtype in ('int', 'usize', 'i32', 'i64') and ltype != rtype:
                target = {'int': 'i32', 'usize': 'usize', 'i32': 'i32',
                          'i64': 'i64'}[ltype]
                rhs = f'({rhs}) as {target}'
            return f'{lhs} {op} {rhs}'
    # ++x / x++ / --x / x--
    if len(toks) == 2 and toks[0].text in ('++', '--'):
        return f'{conv(toks[1:], ctx)} {"+=" if toks[0].text == "++" else "-="} 1'
    if len(toks) == 2 and toks[1].text in ('++', '--'):
        return f'{conv(toks[:1], ctx)} {"+=" if toks[1].text == "++" else "-="} 1'
    # .push_back( -> .push(
    s = conv(toks, ctx)
    s = s.replace('. push_back (', '.push(').replace('.push_back (', '.push(')
    return s


def emit_stmts(stmts, ctx, ind):
    lines = []
    for pos, stmt in enumerate(stmts):
        if stmt[0] == 'for':
            lines += emit_for(stmt, ctx, ind)
        elif stmt[0] == 'rangefor':
            lines += emit_rangefor(stmt, ctx, ind)
        else:
            rest = stmts[pos + 1:]
            rest_toks = []
            for s in rest:
                rest_toks += stmt_tokens(s)
            lines += emit_stmt(stmt, ctx, rest_toks, ind)
    return lines


def stmt_tokens(stmt):
    """Flatten a statement back to tokens (approx, for mutability scan)."""
    out = []
    if stmt[0] == 'block':
        for s in stmt[1]:
            out += stmt_tokens(s)
    elif stmt[0] == 'if':
        out += stmt[2] and stmt_tokens(stmt[2]) or []
        if stmt[3]:
            out += stmt_tokens(stmt[3])
        out += stmt[1]
    elif stmt[0] == 'for':
        # ('for', var, start, end, incl, inc, body)
        out += stmt[2] or []
        if stmt[3] is not None:
            out += stmt[3][1]
        out += stmt_tokens(stmt[6])
    elif stmt[0] == 'rangefor':
        # ('rangefor', var, expr, mut, body)
        out += stmt[2]
        if stmt[3]:
            # mark the container as mutably borrowed (iter_mut)
            out += [Tok('op', '.'), Tok('ident', 'iter_mut')]
        out += stmt_tokens(stmt[4])
    elif stmt[0] == 'return':
        out += stmt[1]
    elif stmt[0] == 'decl':
        for (_n, _rt, init, ctor, _r, _c, _a) in stmt[1]:
            out += init or []
            out += ctor or []
    elif stmt[0] == 'expr':
        out += stmt[1]
    return out


def emit_for(stmt, ctx, ind):
    _, var, start, end, incl, inc = stmt[:6]
    body = stmt[6]
    pad = '    ' * ind
    start_s = conv(start, ctx) if start else '0'
    if end is None:
        raise ValueError(f'cannot convert loop cond for {var}')
    mode, rhs, k = end
    end_s = conv(rhs, ctx)
    if mode == 'sub':
        end_s = f'{end_s}.saturating_sub({k})'
    rng = f'{start_s}..={end_s}' if incl else f'{start_s}..{end_s}'
    # an unused loop variable warns — prefix it with an underscore
    var_name = var
    if var is not None and not any(
            t.kind == 'ident' and t.text == var
            for t in stmt_tokens(body)):
        var_name = '_' + var
    lines = [f'{pad}for {var_name} in {rng} {{']
    ctx2 = ctx.clone()
    ctx2.vars[var] = 'usize'
    lines += emit_stmts([body] if body[0] != 'block' else body[1], ctx2, ind + 1)
    lines.append(pad + '}')
    return lines


def emit_rangefor(stmt, ctx, ind):
    _, var, expr, mut = stmt[:4]
    body = stmt[4]
    pad = '    ' * ind
    e = conv(expr, ctx)
    it = f'{e}.iter_mut()' if mut else f'{e}.iter().copied()'
    lines = [f'{pad}for {var} in {it} {{']
    ctx2 = ctx.clone()
    ctx2.vars[var] = 'f64'
    if mut:
        ctx2.deref.add(var)
    lines += emit_stmts([body] if body[0] != 'block' else body[1], ctx2, ind + 1)
    lines.append(pad + '}')
    return lines

# ------------------------------------------------------------- driver

# Static helpers to transpile (name -> (rust params, rust return)).
# Params are parsed from the C++ signature instead; this table only lists
# which static non-Lines functions to include and their Rust return type.
STATIC_HELPERS = {
    'super_smoother_s': 'Series', 'stoch_k': 'Series', 'macd_line': 'Series',
    'sym_smooth': 'Series', 'swing_index_s': 'Series', 'ad_line_s': 'Series',
    'log_returns': 'Series', 'linreg': 'LinReg', 'di_adx': 'DiAdx',
    'instantaneous_trendline': 'Series', 'highpass_s': 'Series',
    'pcs_of': 'Vec<PC>', 'avg_before': 'f64', 'marks': 'Series',
    'is_doji': 'bool', 'long_body': 'bool', 'small_body': 'bool',
}

PARAM_TYPES = {
    'const Series&': 'Series', 'Series': 'Series',
    'const std::vector<Bar>&': 'Bars', 'std::vector<Bar>': 'Bars',
    'const std::vector<PC>&': 'VecPC', 'std::vector<PC>': 'VecPC',
    'const std::vector<double>&': 'Params',
    'int': 'usize', 'size_t': 'usize', 'long': 'i64', 'double': 'f64',
    'bool': 'bool', 'char': 'char', 'const Bar&': 'Bar', 'const PC&': 'PC',
}
RUST_PARAM = {'Series': '&Series', 'Bars': '&[Bar]', 'VecPC': '&[PC]',
              'Params': '&[f64]', 'usize': 'usize', 'i64': 'i64',
              'f64': 'f64', 'bool': 'bool', 'char': 'char', 'Bar': '&Bar',
              'PC': '&PC'}


def parse_params(params_text):
    """Parse C++ params into [(name, rust_type)]."""
    toks = tokenize(params_text)
    out = []
    for part in split_top(toks, ','):
        if not part:
            continue
        # strip default values
        eq = find_top(part, '=')
        if eq >= 0:
            part = part[:eq]
        name = part[-1].text
        type_s = toks_str(part[:-1])
        # normalise spacing: 'const std :: vector < Bar > &' -> canonical
        type_s = re.sub(r'\s*::\s*', '::', type_s)
        type_s = re.sub(r'\s*<\s*', '<', type_s)
        type_s = re.sub(r'\s*>\s*', '>', type_s)
        type_s = re.sub(r'\s*&\s*', '&', type_s)
        type_s = re.sub(r'\s+', ' ', type_s).strip()
        rust = PARAM_TYPES.get(type_s)
        if rust is None:
            raise ValueError(f'unknown param type {type_s!r} in {params_text!r}')
        out.append((name, rust))
    return out


# C++ identifiers that are Rust keywords — renamed consistently in
# emitted code (body tokens and parameter names).
KEYWORD_RENAMES = {
    'in': 'input', 'box': 'box_', 'type': 'type_', 'ref': 'ref_',
    'match': 'match_', 'loop': 'loop_', 'move': 'move_', 'mut': 'mut_',
    'mod': 'mod_', 'fn': 'fn_', 'impl': 'impl_', 'trait': 'trait_',
    'where': 'where_', 'crate': 'crate_', 'self': 'self_',
    'super': 'super_', 'use': 'use_', 'pub': 'pub_', 'struct': 'struct_',
    'enum': 'enum_', 'async': 'async_', 'await': 'await_', 'dyn': 'dyn_',
    'try': 'try_', 'gen': 'gen_', 'abstract': 'abstract_',
    'final': 'final_', 'override': 'override_', 'typeof': 'typeof_',
    'virtual': 'virtual_', 'yield': 'yield_',
}


def emit_function(ret, name, params_text, body_text):
    toks = tokenize(body_text)
    toks = [Tok(t.kind, KEYWORD_RENAMES.get(t.text, t.text)
                 if t.kind == 'ident' else t.text)
            for t in toks]
    ctx = Ctx()
    if ret == 'Lines':
        # Standard (b, p) plus any extra parameters (shared helpers such
        # as f_bull_bear(b, p, bool bull), f_moment(b, p, int power,
        # bool norm), pat_morning_star(b, p, bool doji)). The second
        # parameter is often unnamed in C++, so parse only params[2:].
        extra = []
        ptoks = tokenize(params_text)
        for part in split_top(ptoks, ',')[2:]:
            extra.extend(parse_params(' '.join(t.text for t in part)))
        for (n, t) in extra:
            ctx.vars[KEYWORD_RENAMES.get(n, n)] = t
        ctx.vars['b'] = 'Bars'
        ctx.vars['p'] = 'Params'
        stmts, _ = parse_stmts(toks, 0, ctx)
        used = set()
        for s in stmts:
            used |= {t.text for t in stmt_tokens(s) if t.kind == 'ident'}
        sig_b = 'b' if 'b' in used else '_b'
        sig_p = 'p' if 'p' in used else '_p'
        sig_parts = []
        for (n, t) in extra:
            rn = KEYWORD_RENAMES.get(n, n)
            sig_parts.append(f'{rn if rn in used else "_" + rn}: {RUST_PARAM[t]}')
        sig = ', '.join(sig_parts)
        all_sig = f'{sig_b}: &[Bar], {sig_p}: &[f64]' + (', ' + sig if sig else '')
        header = f'pub(crate) fn {name}({all_sig}) -> Lines {{'
    else:
        params = parse_params(params_text)
        params = [(KEYWORD_RENAMES.get(n, n), t) for (n, t) in params]
        rust_ret = STATIC_HELPERS[name]
        for (n, t) in params:
            ctx.vars[n] = t
        stmts, _ = parse_stmts(toks, 0, ctx)
        used = set()
        for s in stmts:
            used |= {t.text for t in stmt_tokens(s) if t.kind == 'ident'}
        sig = ', '.join(f'{n if n in used else "_" + n}: {RUST_PARAM[t]}'
                        for (n, t) in params)
        header = f'pub(crate) fn {name}({sig}) -> {rust_ret} {{'
    lines = ['#[allow(non_snake_case, unused_assignments)]', header]
    lines += emit_stmts(stmts, ctx, 1)
    # A `&mut base[...]` borrow (from a mutable `T&` reference) needs the
    # base variable to be `mut` — but the `&mut` is synthetic (the C++
    # tokens have no `mut`), so needs_mut could not see it when the
    # base was declared. Patch the base's declaration here.
    mut_bases = set()
    for ln in lines:
        for m in re.finditer(r'&mut\s+([A-Za-z_][A-Za-z0-9_]*)', ln):
            mut_bases.add(m.group(1))
    if mut_bases:
        fixed = []
        for ln in lines:
            m = re.match(r'^(\s*let )([A-Za-z_][A-Za-z0-9_]*)(\s*[:=])', ln)
            if m and m.group(2) in mut_bases:
                ln = m.group(1) + 'mut ' + m.group(2) + m.group(3) + \
                    ln[m.end():]
            fixed.append(ln)
        lines = fixed
    lines.append('}')
    return lines


def extract_defs(src):
    """Parse the defs_* tables: (name, kind, style, color, defaults, fn)."""
    kind_map = {'O': 'Overlay', 'P': 'Pane', 'M': 'Markers',
              'Overlay': 'Overlay', 'Pane': 'Pane', 'Markers': 'Markers'}
    style_map = {'L': 'Lines', 'B': 'Bars', 'Lines': 'Lines', 'Bars': 'Bars'}
    defs = []
    for m in re.finditer(r'static void (defs_\w+)\(std::vector<Def>& v\) \{(.*?)\n\}', src, re.S):
        body = m.group(2)
        aliases = {}
        for am in re.finditer(r'auto\s+(\w+)\s*=\s*(PlotKind|Style)::(\w+)\s*;', body):
            aliases[am.group(1)] = am.group(3)
        for em in re.finditer(r'v\.push_back\(\{"((?:[^"\\]|\\.)*)",\s*(\w+),\s*(\w+),\s*(\d+),\s*"([^"]*)",\s*(\w+)\}\);', body):
            name, k, s, color, defaults, fn = em.groups()
            kind = kind_map[aliases.get(k, k)]
            style = style_map[aliases.get(s, s)]
            defs.append((name, kind, style, int(color), defaults, fn))
    return defs


def main():
    src = open(SRC).read()
    funcs = extract_functions(src)
    by_name = {name: (ret, params, body) for (ret, name, params, body) in funcs}
    lines = []
    lines.append('// Generated by tools/transpile.py from src/indicators.h')
    lines.append('// (lightgui eb0b5fc). DO NOT EDIT BY HAND — regenerate.')
    lines.append('// Hand-ported functions live in hand.rs (f_frama, f_stc,')
    lines.append('// f_cyber_cycle, f_pivots, hilbert).')
    lines.append('')
    lines.append('use crate::helpers::*;')
    lines.append('use crate::{Bar, Lines, Series};')
    lines.append('use crate::hand::*;')
    lines.append('')
    done = []
    skipped = []
    failed = []
    for (ret, name, params, body) in funcs:
        if name in HAND_PORTED or name in SKIP:
            skipped.append(name)
            continue
        if ret == 'Lines':
            if name.startswith(('f_', 'pat_')):
                target = name
            else:
                continue
        elif name in STATIC_HELPERS:
            target = name
        else:
            continue  # defs_*, lower_str, trim_str, parse_params, ...
        try:
            flines = emit_function(ret, name, params, body)
        except Exception as e:
            failed.append((name, str(e)))
            continue
        lines.append('')
        lines += flines
        done.append(name)
    # extra Series helpers used as fns but defined as `static Series` with
    # a different spelling are already covered by STATIC_HELPERS.
    open(OUT_GEN, 'w').write('\n'.join(lines) + '\n')
    print(f'generated {len(done)} functions -> {OUT_GEN}')
    print(f'skipped (hand-ported/elsewhere): {sorted(skipped)}')
    if failed:
        print(f'FAILED ({len(failed)}):')
        for n, e in failed:
            print(f'  {n}: {e}')
    # ---- defs ----
    defs = extract_defs(src)
    print(f'defs extracted from C++: {len(defs)}')
    data = json.load(open(JSON))
    jdefs = {d['name']: d for d in data['indicators']}
    mism = []
    for (name, kind, style, color, defaults, fn) in defs:
        j = jdefs.get(name)
        if j is None:
            mism.append((name, 'missing from indicators.json'))
            continue
        if j['function'] != fn:
            mism.append((name, f"fn json={j['function']} cpp={fn}"))
        if j['plot_kind'] != kind:
            mism.append((name, f"kind json={j['plot_kind']} cpp={kind}"))
        if j['style'] != style:
            mism.append((name, f"style json={j['style']} cpp={style}"))
        if j['color'] != color:
            mism.append((name, f"color json={j['color']} cpp={color}"))
        want = [float(x) for x in defaults.split(',')] if defaults else []
        if j['default_params'] != want:
            mism.append((name, f"params json={j['default_params']} cpp={want}"))
    names = [d[0] for d in defs]
    if len(set(names)) != len(names):
        dupes = [n for n, c in Counter(names).items() if c > 1]
        mism.append(('__dupes__', str(dupes)))
    if mism:
        print('CROSS-CHECK MISMATCHES vs data/indicators.json:')
        for m in mism:
            print('  ', m)
    else:
        print('cross-check vs data/indicators.json: all match')
    out = []
    out.append('// Generated by tools/transpile.py from the defs_* tables in')
    out.append('// src/indicators.h (lightgui eb0b5fc). DO NOT EDIT BY HAND.')
    out.append('')
    out.append('use crate::generated::*;')
    out.append('use crate::hand::*;')
    out.append('use crate::{Def, PlotKind, Style};')
    out.append('')
    out.append('/// The 250-indicator registry, in C++ registration order.')
    out.append('pub(crate) static DEFS: &[Def] = &[')
    for (name, kind, style, color, defaults, fn) in defs:
        esc = name.replace('\\', '\\\\').replace('"', '\\"')
        out.append(f'    Def {{ name: "{esc}", kind: PlotKind::{kind}, style: Style::{style}, color: {color}, defaults: "{defaults}", func: {fn} }},')
    out.append('];')
    open(OUT_DEFS, 'w').write('\n'.join(out) + '\n')
    print(f'wrote {len(defs)} defs -> {OUT_DEFS}')
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main())
