//! Mana costs both ways: MSE writes them without braces (`2WU`, hybrids
//! `W/U` and `2/W`, Phyrexian `H/W` and `H/W/U`, colourless `C`, snow
//! `S`), as its symbol font (`magic-mana-*.mse-symbol-font`) reads them;
//! a card file has them in braces (`{2}{W}{U}`, `{W/U}`, `{W/P}`).

/// MSE's `2WU` → `{2}{W}{U}`. Digits are one generic symbol (`10` is
/// `{10}`), except the digit before a `/` (`22/W` is `{2}{2/W}`);
/// `H/W` is `{W/P}` and `H/W/U` `{W/U/P}`. Spaces are dropped; anything
/// else becomes a symbol of its own (`{∞}`).
pub fn from_mse(cost: &str) -> String {
    let chars: Vec<char> = cost.chars().filter(|c| !c.is_whitespace()).collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        // A digit run, unless its last digit starts a `2/W`.
        if chars[i].is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let slash = chars.get(i) == Some(&'/');
            let end = if slash { i - 1 } else { i };
            if end > start {
                out.push_str(&format!("{{{}}}", chars[start..end].iter().collect::<String>()));
            }
            if !slash {
                continue;
            }
            i = end;
        }
        if chars[i] == '.' && chars.get(i + 1) == Some(&'5') {
            out.push_str("{½}");
            i += 2;
            continue;
        }
        // One part, then `/part` as long as they follow.
        let mut parts = vec![chars[i].to_ascii_uppercase().to_string()];
        i += 1;
        while chars.get(i) == Some(&'/') && chars.get(i + 1).is_some_and(|c| c.is_alphanumeric()) {
            parts.push(chars[i + 1].to_ascii_uppercase().to_string());
            i += 2;
        }
        out.push_str(&braced(&parts));
    }
    out
}

/// `["H", "W"]` → `{W/P}`; other parts joined with `/`.
fn braced(parts: &[String]) -> String {
    match parts {
        [h] if h == "H" => "{P}".into(),
        [h, rest @ ..] if h == "H" => format!("{{{}/P}}", rest.join("/")),
        _ => format!("{{{}}}", parts.join("/")),
    }
}

/// `{2}{W}{U}` → `2WU`, `{W/P}` → `H/W`, `{W/U/P}` → `H/W/U`; text
/// outside braces is kept.
pub fn to_mse(cost: &str) -> String {
    let mut out = String::new();
    let mut rest = cost;
    while let Some(open) = rest.find('{') {
        out.push_str(rest[..open].trim());
        let Some(close) = rest[open..].find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        out.push_str(&symbol_to_mse(&rest[open + 1..open + close]));
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest.trim());
    out
}

/// One symbol's text between braces, as MSE writes it.
pub fn symbol_to_mse(symbol: &str) -> String {
    let parts: Vec<String> = symbol.trim().split('/').map(|part| part.trim().to_ascii_uppercase()).collect();
    if parts.len() > 1 && parts.iter().any(|part| part == "P") {
        let colors: Vec<&str> = parts.iter().filter(|part| *part != "P").map(String::as_str).collect();
        return format!("H/{}", colors.join("/"));
    }
    match parts.as_slice() {
        [p] if p == "P" => "H".into(),
        [half] if half == "½" => ".5".into(),
        _ => parts.join("/"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mse_costs() {
        assert_eq!(from_mse("2WU"), "{2}{W}{U}");
        assert_eq!(from_mse("1URW"), "{1}{U}{R}{W}");
        assert_eq!(from_mse("10GG"), "{10}{G}{G}");
        assert_eq!(from_mse("XR"), "{X}{R}");
        assert_eq!(from_mse("W/UW/U"), "{W/U}{W/U}");
        assert_eq!(from_mse("2/W2/W"), "{2/W}{2/W}");
        assert_eq!(from_mse("22/W"), "{2}{2/W}");
        assert_eq!(from_mse("1H/W"), "{1}{W/P}");
        assert_eq!(from_mse("H/G/U"), "{G/U/P}");
        assert_eq!(from_mse("3CS"), "{3}{C}{S}");
        assert_eq!(from_mse("T"), "{T}");
        assert_eq!(from_mse("Q"), "{Q}");
        assert_eq!(from_mse("C/W"), "{C/W}");
        assert_eq!(from_mse(" 1 g "), "{1}{G}");
        assert_eq!(from_mse(""), "");
    }

    #[test]
    fn writes_mse_costs() {
        assert_eq!(to_mse("{2}{W}{U}"), "2WU");
        assert_eq!(to_mse("{X}{R}"), "XR");
        assert_eq!(to_mse("{G/W}{2/W}"), "G/W2/W");
        assert_eq!(to_mse("{W/P}"), "H/W");
        assert_eq!(to_mse("{P/W}"), "H/W");
        assert_eq!(to_mse("{G/U/P}"), "H/G/U");
        assert_eq!(to_mse("{C}{S}{T}{Q}"), "CSTQ");
        assert_eq!(to_mse("{10}"), "10");
    }

    #[test]
    fn round_trips() {
        for cost in ["{3}{W}{W}", "{X}{X}{G}", "{1}{W/P}{U/B}", "{2/R}{C}", "{G/U/P}{S}", "{12}{U}"] {
            assert_eq!(from_mse(&to_mse(cost)), cost);
        }
    }
}
