/// JSONC-preserving patcher for Windows Terminal `settings.json`.
///
/// Updates or inserts the top-level `"defaultProfile"` string property while
/// leaving `//` and `/* */` comments, key ordering, and nested objects intact.
pub fn set_default_profile(raw: &str, guid: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut depth = 0usize;
    let mut root_open: Option<usize> = None;
    let mut val_span: Option<(usize, usize)> = None;

    while i < len {
        i = skip_trivia(bytes, i);
        if i >= len {
            break;
        }
        match bytes[i] {
            b'{' => {
                if depth == 0 && root_open.is_none() {
                    root_open = Some(i);
                }
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'"' => {
                let str_end = read_string_end(bytes, i)
                    .ok_or_else(|| "Unterminated string in Windows Terminal settings.json.".to_string())?;
                let token = &raw[i + 1..str_end];
                let after_key = skip_trivia(bytes, str_end + 1);
                if depth == 1 && token == "defaultProfile" && after_key < len && bytes[after_key] == b':' {
                    let after_colon = skip_trivia(bytes, after_key + 1);
                    if after_colon < len && bytes[after_colon] == b'"' {
                        let v_end = read_string_end(bytes, after_colon).ok_or_else(|| {
                            "Unterminated defaultProfile value in Windows Terminal settings.json.".to_string()
                        })?;
                        val_span = Some((after_colon, v_end + 1));
                        break;
                    } else if after_colon + 4 <= len && &bytes[after_colon..after_colon + 4] == b"null" {
                        val_span = Some((after_colon, after_colon + 4));
                        break;
                    }
                }
                i = str_end + 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    let updated = if let Some((start, end)) = val_span {
        format!("{}\"{guid}\"{}", &raw[..start], &raw[end..])
    } else if let Some(open_idx) = root_open {
        let after_brace = skip_trivia(bytes, open_idx + 1);
        let is_empty = after_brace < len && bytes[after_brace] == b'}';
        let nl = if raw.contains("\r\n") { "\r\n" } else { "\n" };
        let insertion = if is_empty {
            format!("{nl}    \"defaultProfile\": \"{guid}\"{nl}")
        } else {
            format!("{nl}    \"defaultProfile\": \"{guid}\",")
        };
        format!("{}{insertion}{}", &raw[..open_idx + 1], &raw[open_idx + 1..])
    } else {
        return Err("Windows Terminal settings.json does not contain a root JSON object.".to_string());
    };

    // Strip JSONC comments and trailing commas to verify the resulting document parses as valid JSON.
    let stripped = strip_jsonc_for_validation(&updated);
    serde_json::from_str::<serde_json::Value>(&stripped)
        .map_err(|e| format!("Patched Windows Terminal settings.json is not valid JSON: {e}"))?;

    Ok(updated)
}

fn skip_trivia(bytes: &[u8], mut pos: usize) -> usize {
    let n = bytes.len();
    while pos < n {
        let b = bytes[pos];
        if b.is_ascii_whitespace() {
            pos += 1;
            continue;
        }
        if b == b'/' && pos + 1 < n {
            if bytes[pos + 1] == b'/' {
                pos += 2;
                while pos < n && bytes[pos] != b'\n' {
                    pos += 1;
                }
                continue;
            }
            if bytes[pos + 1] == b'*' {
                pos += 2;
                while pos + 1 < n && !(bytes[pos] == b'*' && bytes[pos + 1] == b'/') {
                    pos += 1;
                }
                pos = if pos + 1 < n { pos + 2 } else { n };
                continue;
            }
        }
        break;
    }
    pos
}

fn read_string_end(bytes: &[u8], start: usize) -> Option<usize> {
    let n = bytes.len();
    let mut p = start + 1;
    let mut esc = false;
    while p < n {
        let b = bytes[p];
        if esc {
            esc = false;
            p += 1;
            continue;
        }
        if b == b'\\' {
            esc = true;
            p += 1;
            continue;
        }
        if b == b'"' {
            return Some(p);
        }
        p += 1;
    }
    None
}

fn strip_jsonc_for_validation(input: &str) -> String {
    let bytes = input.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        if bytes[i] == b'"' {
            if let Some(end) = read_string_end(bytes, i) {
                out.push_str(&input[i..=end]);
                i = end + 1;
                continue;
            }
        }
        if bytes[i] == b'/' && i + 1 < n {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < n && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < n && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = if i + 1 < n { i + 2 } else { n };
                continue;
            }
        }
        // Handle trailing comma before `}` or `]`
        if bytes[i] == b',' {
            let next = skip_trivia(bytes, i + 1);
            if next < n && (bytes[next] == b'}' || bytes[next] == b']') {
                i += 1;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GUID: &str = "{f4fcbca4-728d-4e4d-a520-45a0e623d5ff}";

    #[test]
    fn preserves_commented_default_profile() {
        let raw = "// \"defaultProfile\": \"{old}\"\n{\n    \"theme\": \"dark\"\n}";
        let out = set_default_profile(raw, GUID).unwrap();
        assert!(out.contains("// \"defaultProfile\": \"{old}\""));
        assert!(out.contains(&format!("\"defaultProfile\": \"{GUID}\"")));
    }

    #[test]
    fn handles_empty_object() {
        let out = set_default_profile("{}", GUID).unwrap();
        let val: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(val["defaultProfile"], GUID);
    }

    #[test]
    fn does_not_clobber_nested_default_profile() {
        let raw = "{\n    \"nested\": { \"defaultProfile\": \"{inner}\" },\n    \"theme\": \"dark\"\n}";
        let out = set_default_profile(raw, GUID).unwrap();
        let val: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(val["defaultProfile"], GUID);
        assert_eq!(val["nested"]["defaultProfile"], "{inner}");
    }

    #[test]
    fn replaces_existing_and_preserves_block_comment() {
        let raw = "/* header */\n{\n    \"defaultProfile\": \"{old}\",\n    \"theme\": \"dark\"\n}";
        let out = set_default_profile(raw, GUID).unwrap();
        assert!(out.contains("/* header */"));
        assert!(out.contains(&format!("\"defaultProfile\": \"{GUID}\"")));
        assert!(!out.contains("{old}"));
    }

    #[test]
    fn replaces_null_default_profile() {
        let raw = "{\n    \"defaultProfile\": null,\n    \"theme\": \"dark\"\n}";
        let out = set_default_profile(raw, GUID).unwrap();
        let val: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(val["defaultProfile"], GUID);
    }
}
