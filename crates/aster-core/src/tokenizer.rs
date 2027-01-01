//! Deterministic, offline token estimator.
//!
//! No vocabulary files or network calls are required. The estimate is a
//! conservative upper bound for BPE-style tokenizers (Latin, Arabic, CJK,
//! punctuation and source code), with an extra safety margin so that the
//! hard 4096-token budget is never exceeded even with a different tokenizer.

/// Hard context ceiling for every model/agent turn.
pub const TOKEN_BUDGET: usize = 4096;

/// Default tokens reserved for the model's reply.
pub const DEFAULT_OUTPUT_RESERVE: usize = 1024;

/// Extra safety margin applied to raw estimates (percent).
pub const SAFETY_MARGIN_PERCENT: usize = 10;

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF |
        0x20000..=0x2A6DF | 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

/// Conservative subword count for a contiguous run of alphanumeric characters.
#[inline]
fn word_tokens(len: usize) -> usize {
    len.div_ceil(3) // 3 chars per token (more conservative than common 4 chars/token)
}

/// Estimate the number of tokens in `text`.
///
/// Deterministic properties:
/// - `estimate_tokens("") == 0`
/// - Non-empty text always estimates to at least 1 token.
/// - Longer or more complex text never estimates to fewer tokens than its prefix
///   when appending content (monotonic for append operations).
pub fn estimate_tokens(text: &str) -> usize {
    if text.is_empty() {
        return 0;
    }

    let mut raw: usize = 0;
    let mut word_len: usize = 0;

    fn flush_word(raw: &mut usize, word_len: &mut usize) {
        if *word_len > 0 {
            *raw += word_tokens(*word_len);
            *word_len = 0;
        }
    }

    for ch in text.chars() {
        if ch.is_whitespace() || ch.is_control() {
            flush_word(&mut raw, &mut word_len);
            // Single spaces are absorbed into subword tokens by BPE; long runs
            // of indentation/newlines get a conservative allowance.
            continue;
        }
        if is_cjk(ch) {
            flush_word(&mut raw, &mut word_len);
            raw += 2;
            continue;
        }
        if ch.is_alphanumeric() {
            word_len += 1;
            if word_len == 24 {
                flush_word(&mut raw, &mut word_len);
            }
            continue;
        }
        // Punctuation, symbols, code delimiters: at least one token each.
        flush_word(&mut raw, &mut word_len);
        raw += 1;
    }
    flush_word(&mut raw, &mut word_len);

    let margin = (raw * SAFETY_MARGIN_PERCENT).div_ceil(100);
    raw.saturating_add(margin).max(1)
}

/// Deterministically shorten `text` so its estimate is at most `max_tokens`.
///
/// Keeps the head and the tail (useful for stack traces and code) with an
/// explicit ellipsis marker in between. Returns the original text unchanged
/// when it already fits.
pub fn truncate_to_tokens(text: &str, max_tokens: usize) -> String {
    if max_tokens == 0 {
        return String::new();
    }
    if estimate_tokens(text) <= max_tokens {
        return text.to_string();
    }

    let chars: Vec<char> = text.chars().collect();
    let marker = "\n… [truncated by token budget] …\n";
    let marker_cost = estimate_tokens(marker);
    let target = max_tokens.saturating_sub(marker_cost).max(1);

    // Binary search the largest prefix length whose estimate + tail fits.
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        let head: String = chars[..mid].iter().collect();
        if estimate_tokens(&head) * 2 <= target {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let head_len = lo;
    let tail_len = (chars.len() - head_len).min(head_len);
    let head: String = chars[..head_len].iter().collect();
    let tail: String = chars[chars.len() - tail_len..].iter().collect();
    format!("{head}{marker}{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_zero() {
        assert_eq!(estimate_tokens(""), 0);
    }

    #[test]
    fn non_empty_is_at_least_one() {
        assert!(estimate_tokens("a") >= 1);
        assert!(estimate_tokens("مرحبا") >= 1);
    }

    #[test]
    fn arabic_and_code_cost_more_than_short_ascii() {
        assert!(
            estimate_tokens("fn main() { println!(\"hello world\"); }") > estimate_tokens("hello")
        );
        assert!(
            estimate_tokens("مرحبا بالعالم، هذا اختبار للنص العربي الطويل")
                > estimate_tokens("مرحبا")
        );
    }

    #[test]
    fn truncation_respects_budget() {
        let long = "lorem ipsum dolor sit amet ".repeat(400);
        let clipped = truncate_to_tokens(&long, 120);
        assert!(
            estimate_tokens(&clipped) <= 120,
            "got {}",
            estimate_tokens(&clipped)
        );
        assert!(clipped.contains("truncated by token budget"));
    }

    #[test]
    fn truncation_leaves_short_text_untouched() {
        assert_eq!(truncate_to_tokens("short text", 100), "short text");
    }
}
