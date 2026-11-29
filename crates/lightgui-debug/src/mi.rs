// Minimal GDB/MI value parser — direct port of the MI parsing half of
// src/debugger.cpp (mi_unescape, mi_parse_value, mi_parse_fields).
// A value is a string, a tuple {k=v,...} or a list [v,...]; the C++
// MiValue holds all three at once (str + tuple + list), and this port
// keeps that shape so callers read fields the same way.

use std::collections::BTreeMap;

/// Minimal MI value: string, tuple {k=v,...} or list [v,...].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MiValue {
    pub str_: String,
    pub tuple: BTreeMap<String, MiValue>,
    pub list: Vec<MiValue>,
    pub is_list: bool,
    pub is_tuple: bool,
}

impl MiValue {
    pub fn get(&self, key: &str) -> Option<&MiValue> {
        self.tuple.get(key)
    }

    pub fn get_str(&self, key: &str) -> &str {
        self.get(key).map(|v| v.str_.as_str()).unwrap_or("")
    }

    pub fn get_str_or(&self, key: &str, dflt: &str) -> String {
        match self.get(key) {
            Some(v) => v.str_.clone(),
            None => dflt.to_string(),
        }
    }
}

/// Decode an MI C-escaped string body (no surrounding quotes).
pub fn mi_unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            let c = b[i + 1] as char;
            i += 2;
            match c {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                // \0nnn octal etc: keep char
                _ => out.push(c),
            }
        } else {
            out.push(b[i] as char);
            i += 1;
        }
    }
    out
}

fn mi_skip_ws(s: &[u8], pos: &mut usize) {
    while *pos < s.len() && (s[*pos] == b' ' || s[*pos] == b'\t') {
        *pos += 1;
    }
}

fn mi_parse_string(s: &[u8], pos: &mut usize, out: &mut String) -> bool {
    if *pos >= s.len() || s[*pos] != b'"' {
        return false;
    }
    *pos += 1;
    let mut raw = String::new();
    while *pos < s.len() {
        let c = s[*pos];
        *pos += 1;
        if c == b'\\' && *pos < s.len() {
            raw.push('\\');
            raw.push(s[*pos] as char);
            *pos += 1;
        } else if c == b'"' {
            *out = mi_unescape(&raw);
            return true;
        } else {
            raw.push(c as char);
        }
    }
    false
}

/// Parse one MI value starting at s[pos]; advances pos.
pub fn mi_parse_value(s: &str, pos: &mut usize, out: &mut MiValue) -> bool {
    let b = s.as_bytes();
    mi_skip_ws(b, pos);
    if *pos >= b.len() {
        return false;
    }
    *out = MiValue::default();
    let c = b[*pos];
    if c == b'"' {
        return mi_parse_string(b, pos, &mut out.str_);
    }
    if c == b'{' {
        out.is_tuple = true;
        *pos += 1;
        loop {
            mi_skip_ws(b, pos);
            if *pos >= b.len() {
                return false;
            }
            if b[*pos] == b'}' {
                *pos += 1;
                return true;
            }
            let ks = *pos;
            while *pos < b.len() && b[*pos] != b'=' && b[*pos] != b',' && b[*pos] != b'}' {
                *pos += 1;
            }
            let key = s[ks..*pos].to_string();
            if *pos < b.len() && b[*pos] == b'=' {
                *pos += 1;
                let mut v = MiValue::default();
                if !mi_parse_value(s, pos, &mut v) {
                    return false;
                }
                out.tuple.insert(key, v);
            } else {
                // Bare value inside a tuple.
                let v = MiValue {
                    str_: key,
                    ..Default::default()
                };
                out.list.push(v);
            }
            mi_skip_ws(b, pos);
            if *pos < b.len() && b[*pos] == b',' {
                *pos += 1;
                continue;
            }
            if *pos < b.len() && b[*pos] == b'}' {
                *pos += 1;
                return true;
            }
            return false;
        }
    }
    if c == b'[' {
        out.is_list = true;
        *pos += 1;
        loop {
            mi_skip_ws(b, pos);
            if *pos >= b.len() {
                return false;
            }
            if b[*pos] == b']' {
                *pos += 1;
                return true;
            }
            // List element: either a value or key=value (result-record
            // style). NOTE: an element starting with '{', '[' or '"' is
            // a plain value; scanning it for '=' would mistake the
            // tuple's first key for a list-level key and corrupt the
            // parse.
            let save = *pos;
            if *pos < b.len() && (b[*pos] == b'{' || b[*pos] == b'[' || b[*pos] == b'"') {
                let mut v = MiValue::default();
                if !mi_parse_value(s, pos, &mut v) {
                    return false;
                }
                out.list.push(v);
                mi_skip_ws(b, pos);
                if *pos < b.len() && b[*pos] == b',' {
                    *pos += 1;
                    continue;
                }
                if *pos < b.len() && b[*pos] == b']' {
                    *pos += 1;
                    return true;
                }
                return false;
            }
            let ks = *pos;
            while *pos < b.len() && b[*pos] != b'=' && b[*pos] != b',' && b[*pos] != b']' {
                *pos += 1;
            }
            if *pos < b.len() && b[*pos] == b'=' {
                let key = s[ks..*pos].to_string();
                *pos += 1;
                let mut v = MiValue::default();
                if !mi_parse_value(s, pos, &mut v) {
                    return false;
                }
                let mut pair = MiValue {
                    is_tuple: true,
                    ..Default::default()
                };
                pair.tuple.insert(key, v);
                out.list.push(pair);
            } else {
                *pos = save;
                let mut v = MiValue::default();
                if !mi_parse_value(s, pos, &mut v) {
                    return false;
                }
                out.list.push(v);
            }
            mi_skip_ws(b, pos);
            if *pos < b.len() && b[*pos] == b',' {
                *pos += 1;
                continue;
            }
            if *pos < b.len() && b[*pos] == b']' {
                *pos += 1;
                return true;
            }
            return false;
        }
    }
    // Bare token up to , } ]
    let start = *pos;
    while *pos < b.len() && b[*pos] != b',' && b[*pos] != b'}' && b[*pos] != b']' {
        *pos += 1;
    }
    out.str_ = s[start..*pos].to_string();
    true
}

/// Parse the comma-separated key=value fields after a record prefix into
/// a tuple MiValue (e.g. after "*stopped," or "1^done,").
pub fn mi_parse_fields(s: &str) -> MiValue {
    let mut out = MiValue {
        is_tuple: true,
        ..Default::default()
    };
    let mut p = 0usize;
    while p < s.len() {
        let b = s.as_bytes();
        mi_skip_ws(b, &mut p);
        if p >= s.len() {
            break;
        }
        let ks = p;
        while p < s.len() && b[p] != b'=' && b[p] != b',' {
            p += 1;
        }
        let key = s[ks..p].to_string();
        if p < s.len() && b[p] == b'=' {
            p += 1;
            let mut v = MiValue::default();
            if !mi_parse_value(s, &mut p, &mut v) {
                break;
            }
            out.tuple.insert(key, v);
        } else if !key.is_empty() {
            let v = MiValue {
                str_: key,
                ..Default::default()
            };
            out.list.push(v);
        }
        if p < s.len() && b[p] == b',' {
            p += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Option<MiValue> {
        let mut v = MiValue::default();
        let mut p = 0;
        if mi_parse_value(s, &mut p, &mut v) {
            Some(v)
        } else {
            None
        }
    }

    #[test]
    fn unescape_basic() {
        assert_eq!(mi_unescape("a\\nb\\t\\\"c\\\\d"), "a\nb\t\"c\\d");
        assert_eq!(mi_unescape("plain"), "plain");
        assert_eq!(mi_unescape("\\r\\n"), "\r\n");
    }

    #[test]
    fn value_string() {
        let v = parse("\"hello \\\"x\\\"\"").unwrap();
        assert_eq!(v.str_, "hello \"x\"");
        assert!(!v.is_list && !v.is_tuple);
    }

    #[test]
    fn value_tuple() {
        let v = parse("{number=\"1\",type=\"breakpoint\",enabled=\"y\",times=\"3\"}").unwrap();
        assert!(v.is_tuple);
        assert_eq!(v.get_str("number"), "1");
        assert_eq!(v.get_str("type"), "breakpoint");
        assert_eq!(v.get_str("times"), "3");
        assert_eq!(v.get_str("missing"), "");
    }

    #[test]
    fn value_nested_list_of_tuples() {
        // -stack-list-frames shape: stack=[frame={level="0",func="main",...}]
        let v = parse(
            "[frame={level=\"0\",func=\"main\",line=\"42\"},frame={level=\"1\",func=\"helper\"}]",
        )
        .unwrap();
        assert!(v.is_list);
        assert_eq!(v.list.len(), 2);
        assert_eq!(v.list[0].get("frame").unwrap().get_str("func"), "main");
        assert_eq!(v.list[0].get("frame").unwrap().get_str("line"), "42");
        assert_eq!(v.list[1].get("frame").unwrap().get_str("func"), "helper");
    }

    #[test]
    fn value_plain_list() {
        let v = parse("[{name=\"argc\",value=\"1\"},{name=\"argv\",value=\"0x0\"}]").unwrap();
        assert!(v.is_list);
        assert_eq!(v.list.len(), 2);
        assert_eq!(v.list[0].get_str("name"), "argc");
    }

    #[test]
    fn value_bare_token() {
        let v = parse("exited-normally").unwrap();
        assert_eq!(v.str_, "exited-normally");
    }

    #[test]
    fn fields_after_stopped() {
        let f = mi_parse_fields(
            "reason=\"breakpoint-hit\",bkptno=\"2\",frame={func=\"main\",fullname=\"/tmp/console.cpp\",line=\"27\"}",
        );
        assert_eq!(f.get_str("reason"), "breakpoint-hit");
        assert_eq!(f.get_str("bkptno"), "2");
        assert_eq!(f.get("frame").unwrap().get_str("func"), "main");
        assert_eq!(f.get("frame").unwrap().get_str("line"), "27");
    }

    #[test]
    fn value_unterminated_fails() {
        assert!(parse("{number=\"1\"").is_none());
        assert!(parse("[1,2").is_none());
        assert!(parse("\"abc").is_none());
    }
}
