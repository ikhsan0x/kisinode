//! What the browser may load and run for the page, see the header
//! `Content-Security-Policy`.

/// The only other servers that the page asks.
const CONNECT: &str = "'self' https://kisiscan.kevincode.space https://kisinode.kevincode.space";

/// Allows exactly the scripts and styles that are inside `page`.
pub fn security_policy(page: &str) -> String {
    // Browsers hash the text after making all line ends the same
    let page = page.replace("\r\n", "\n");
    let scripts = sources(contents(&page, "script"));
    let lower = page.to_ascii_lowercase();
    // Hashes cannot allow styles that are written as attributes
    let styles = if lower.contains("style=\"") || lower.contains("style='") {
        "'unsafe-inline'".to_owned()
    } else {
        sources(contents(&page, "style"))
    };
    format!(
        "default-src 'none'; script-src {scripts}; style-src {styles}; \
         connect-src {CONNECT}; img-src data:; font-src data:; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'"
    )
}

fn sources(contents: Vec<&str>) -> String {
    let hashes = contents
        .iter()
        .map(|content| format!("'sha256-{}'", base64(&sha256(content.as_bytes()))));
    let hashes = hashes.collect::<Vec<_>>().join(" ");
    if hashes.is_empty() {
        "'none'".into()
    } else {
        hashes
    }
}

/// The text of all elements named `wanted`, read the way a browser does: inside a
/// script or a style, nothing but its own end counts.
fn contents<'a>(page: &'a str, wanted: &str) -> Vec<&'a str> {
    let lower = page.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = lower[at..].find('<') {
        let start = at + next;
        let rest = &lower[start..];
        at = start + 1;
        if rest.starts_with("<!--") {
            at = rest.find("-->").map_or(lower.len(), |end| start + end + 3);
            continue;
        }
        let name = ["script", "style"].into_iter().find(|name| {
            let after = rest[1..].strip_prefix(name);
            after.is_some_and(|after| after.starts_with([' ', '\n', '\t', '/', '>']))
        });
        let Some(name) = name else {
            continue;
        };
        let Some(tag) = rest.find('>') else {
            break;
        };
        let inside = start + tag + 1;
        let end = lower[inside..].find(&format!("</{name}"));
        let end = end.map_or(lower.len(), |end| inside + end);
        // A script from elsewhere has no text to allow
        let attributes = &rest[..tag];
        let is_loaded = attributes.split_whitespace().any(|a| a.starts_with("src="));
        if name == wanted && !is_loaded {
            found.push(&page[inside..end]);
        }
        at = end;
    }
    found
}

/// From the TLS library, which has it anyway.
pub fn sha256(bytes: &[u8]) -> Vec<u8> {
    let suite = rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256;
    let suite = suite.tls13().expect("a suite of TLS 1.3");
    suite.common.hash_provider.hash(bytes).as_ref().to_vec()
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let mut three = [0; 3];
        three[..group.len()].copy_from_slice(group);
        let number = u32::from_be_bytes([0, three[0], three[1], three[2]]);
        for position in 0..4 {
            if position <= group.len() {
                let six = (number >> (18 - 6 * position)) % 64;
                text.push(char::from(LETTERS[six as usize]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_the_ones_browsers_compute() {
        assert_eq!(
            base64(&sha256(b"")),
            "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU="
        );
        assert_eq!(
            base64(&sha256(b"abc")),
            "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0="
        );
    }

    #[test]
    fn only_the_inline_scripts_and_styles_are_found() {
        let page = "<!-- <script>no</script> --><style>a{}</style><script src=\"x.js\"></script>\
                    <SCRIPT type=\"module\">let a = '<style>no';</SCRIPT><scripts>no</scripts>";
        assert_eq!(contents(page, "script"), ["let a = '<style>no';"]);
        assert_eq!(contents(page, "style"), ["a{}"]);
    }

    #[test]
    fn style_attributes_need_the_looser_rule() {
        let strict = security_policy("<style>a{}</style><script>b()</script>");
        assert!(
            strict.contains("script-src 'sha256-cf242PFc/kb7xD0Qzhsmd9vvRkc+cWFmbi+k+YvtdKc=';"),
            "{strict}"
        );
        assert!(strict.contains("style-src 'sha256-"), "{strict}");
        assert!(!strict.contains("unsafe"), "{strict}");
        let loose = security_policy("<p style=\"color: red\"></p><script>b()</script>");
        assert!(loose.contains("style-src 'unsafe-inline';"), "{loose}");
        assert!(loose.contains("script-src 'sha256-"), "{loose}");
    }
}
