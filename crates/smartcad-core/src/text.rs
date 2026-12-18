// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 Manuel Finessi. See LICENSE.
//! Handling of AutoCAD text special codes.

/// Decodes the `%%` codes of TEXT (`%%c` Ø, `%%d` °, `%%p` ±, `%%u`/`%%o` ignored).
pub fn decode_percent_codes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && i + 2 < chars.len() && chars[i + 1] == '%' {
            let c = chars[i + 2].to_ascii_lowercase();
            match c {
                'c' => out.push('Ø'),
                'd' => out.push('°'),
                'p' => out.push('±'),
                '%' => out.push('%'),
                'u' | 'o' | 'k' => {}
                d if d.is_ascii_digit() => {
                    // %%nnn = ASCII character
                    let mut j = i + 2;
                    let mut num = String::new();
                    while j < chars.len() && j < i + 5 && chars[j].is_ascii_digit() {
                        num.push(chars[j]);
                        j += 1;
                    }
                    if let Some(ch) = num.parse::<u32>().ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                    i = j;
                    continue;
                }
                other => {
                    out.push('%');
                    out.push('%');
                    out.push(other);
                }
            }
            i += 3;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Converts MTEXT content to plain text (`\n` as line separator).
pub fn mtext_to_plain(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '{' | '}' => i += 1,
            '\\' if i + 1 < chars.len() => {
                let code = chars[i + 1];
                match code {
                    'P' | 'X' => {
                        out.push('\n');
                        i += 2;
                    }
                    '~' => {
                        out.push(' ');
                        i += 2;
                    }
                    '\\' | '{' | '}' => {
                        out.push(code);
                        i += 2;
                    }
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => i += 2,
                    'U' if i + 2 < chars.len() && chars[i + 2] == '+' => {
                        // \U+XXXX
                        let hex: String = chars.iter().skip(i + 3).take(4).collect();
                        if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                        {
                            out.push(ch);
                        }
                        i += 7;
                    }
                    'S' => {
                        // \Snum^den; or \Snum/den;
                        let mut j = i + 2;
                        while j < chars.len() && chars[j] != ';' {
                            let ch = chars[j];
                            out.push(if ch == '^' || ch == '#' { '/' } else { ch });
                            j += 1;
                        }
                        i = j + 1;
                    }
                    // Codes with an argument terminated by ';' (\f \F \H \C \c \Q \W \T \A \p)
                    _ => {
                        let mut j = i + 2;
                        while j < chars.len() && chars[j] != ';' {
                            j += 1;
                        }
                        i = j + 1;
                    }
                }
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    decode_percent_codes(&out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_codes() {
        assert_eq!(decode_percent_codes("%%c50 %%p0.1 90%%d"), "Ø50 ±0.1 90°");
    }

    #[test]
    fn mtext_formatting() {
        let s = r"{\fArial|b1|i0|c0|p34;Title}\PLine\~two \H2.5;x\S1/2;";
        assert_eq!(mtext_to_plain(s), "Title\nLine two x1/2");
    }
}
