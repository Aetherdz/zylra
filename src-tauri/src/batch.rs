//! Batch URL pattern expansion.
//!
//! A batch entry may contain `[start-end]` numeric ranges in its path or query
//! (never in the host/authority or the fragment). Each range expands ascending
//! and inclusive, preserving the leading-zero width of its start token, and
//! multiple ranges produce a deterministic Cartesian product with the leftmost
//! range varying slowest.

use crate::errors::raise;
use crate::validate::validate_url;

/// Maximum number of URLs one batch pattern may expand to.
pub const MAX_BATCH_URLS: usize = 200;

/// Maximum accepted digit width of either end of a range token. Wider tokens
/// are rejected as malformed instead of silently allocating huge strings.
const MAX_DIGIT_WIDTH: usize = 18;

#[derive(Debug, Clone)]
enum Part {
    Literal(String),
    Group { start: u64, end: u64, width: usize },
}

enum GroupParse {
    NotGroup,
    Invalid(String),
    Group {
        close: usize,
        start: u64,
        end: u64,
        width: usize,
    },
}

/// Expands a batch URL pattern into validated URLs.
pub fn expand_url_pattern(raw: &str) -> Result<Vec<String>, String> {
    let input = raw.trim();
    let bytes = input.as_bytes();
    let (scan_start, scan_end) = scan_bounds(input);

    let mut parts: Vec<Part> = Vec::new();
    if scan_start > 0 {
        parts.push(Part::Literal(input[..scan_start].to_string()));
    }

    let mut segment_start = scan_start;
    let mut index = scan_start;
    while index < scan_end {
        if bytes[index] == b'[' {
            match parse_group(bytes, index, scan_end) {
                GroupParse::NotGroup => {
                    index += 1;
                }
                GroupParse::Invalid(detail) => {
                    return Err(raise("url.pattern_invalid", detail));
                }
                GroupParse::Group {
                    close,
                    start,
                    end,
                    width,
                } => {
                    if start > end {
                        return Err(raise(
                            "url.pattern_invalid",
                            format!(
                                "batch range start {start} is greater than end {end}: {}",
                                &input[index..=close]
                            ),
                        ));
                    }
                    if index > segment_start {
                        parts.push(Part::Literal(input[segment_start..index].to_string()));
                    }
                    parts.push(Part::Group { start, end, width });
                    index = close + 1;
                    segment_start = index;
                }
            }
        } else {
            index += 1;
        }
    }
    if segment_start < scan_end {
        parts.push(Part::Literal(input[segment_start..scan_end].to_string()));
    }
    if scan_end < input.len() {
        parts.push(Part::Literal(input[scan_end..].to_string()));
    }

    // Collect ranges and cap the Cartesian product before allocating outputs.
    let mut counts: Vec<u64> = Vec::new();
    let mut total: u64 = 1;
    for part in &parts {
        if let Part::Group { start, end, .. } = part {
            let count = end - start + 1;
            counts.push(count);
            total = match total.checked_mul(count) {
                Some(product) if product <= MAX_BATCH_URLS as u64 => product,
                _ => {
                    return Err(raise(
                        "url.too_many",
                        format!("batch pattern expands to more than {MAX_BATCH_URLS} URLs"),
                    ));
                }
            };
        }
    }

    // Suffix products: leftmost range varies slowest, rightmost fastest.
    let mut multipliers = vec![1u64; counts.len()];
    for slot in (0..counts.len().saturating_sub(1)).rev() {
        multipliers[slot] = multipliers[slot + 1] * counts[slot + 1];
    }

    let mut outputs = Vec::with_capacity(total as usize);
    for combination in 0..total {
        let mut url = String::with_capacity(input.len() + 8);
        let mut group_index = 0usize;
        for part in &parts {
            match part {
                Part::Literal(text) => url.push_str(text),
                Part::Group { start, end, width } => {
                    let count = end - start + 1;
                    let offset = (combination / multipliers[group_index]) % count;
                    let value = start + offset;
                    let formatted = format!("{:0width$}", value, width = *width);
                    url.push_str(&formatted);
                    group_index += 1;
                }
            }
        }
        validate_url(&url).map_err(crate::errors::tag)?;
        outputs.push(url);
    }
    Ok(outputs)
}

/// Returns the byte range scanned for ranges: after the authority when a
/// scheme is present, and never including the fragment.
fn scan_bounds(input: &str) -> (usize, usize) {
    let bytes = input.as_bytes();
    let scan_start = match input.find("://") {
        Some(scheme_separator) => {
            let mut index = scheme_separator + 3;
            while index < bytes.len() && !matches!(bytes[index], b'/' | b'?' | b'#') {
                index += 1;
            }
            index
        }
        None => 0,
    };
    let scan_end = input[scan_start..]
        .find('#')
        .map(|offset| scan_start + offset)
        .unwrap_or(input.len());
    (scan_start, scan_end)
}

/// Attempts to read a `[digits-digits]` group starting at `open`.
fn parse_group(bytes: &[u8], open: usize, limit: usize) -> GroupParse {
    debug_assert_eq!(bytes[open], b'[');
    let mut index = open + 1;

    let start_digits = index;
    while index < limit && bytes[index].is_ascii_digit() {
        index += 1;
    }
    let start_width = index - start_digits;
    if start_width == 0 || index >= limit || bytes[index] != b'-' {
        return GroupParse::NotGroup;
    }
    let start_text = &bytes[start_digits..index];
    index += 1;

    let end_digits = index;
    while index < limit && bytes[index].is_ascii_digit() {
        index += 1;
    }
    let end_width = index - end_digits;
    if end_width == 0 || index >= limit || bytes[index] != b']' {
        return GroupParse::NotGroup;
    }
    let end_text = &bytes[end_digits..index];
    let close = index;

    if start_width > MAX_DIGIT_WIDTH || end_width > MAX_DIGIT_WIDTH {
        return GroupParse::Invalid(format!(
            "batch range digits are too wide: {}",
            String::from_utf8_lossy(&bytes[open..=close])
        ));
    }

    let parse_token = |text: &[u8]| -> Result<u64, GroupParse> {
        let text = std::str::from_utf8(text).map_err(|_| GroupParse::NotGroup)?;
        text.parse::<u64>().map_err(|_| {
            GroupParse::Invalid(format!(
                "batch range number is out of range: {}",
                String::from_utf8_lossy(&bytes[open..=close])
            ))
        })
    };
    let start = match parse_token(start_text) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };
    let end = match parse_token(end_text) {
        Ok(value) => value,
        Err(outcome) => return outcome,
    };

    GroupParse::Group {
        close,
        start,
        end,
        width: start_width,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error_code(raw: &str) -> String {
        crate::errors::parse(raw)
            .map(|(code, _)| code.to_string())
            .unwrap_or_else(|| panic!("untagged error: {raw}"))
    }

    #[test]
    fn plain_url_is_unchanged() {
        let url = "https://example.com/video.mp4";
        assert_eq!(expand_url_pattern(url).unwrap(), vec![url.to_string()]);
    }

    #[test]
    fn input_is_trimmed() {
        assert_eq!(
            expand_url_pattern("  https://example.com/f[1-2].bin  ").unwrap(),
            vec![
                "https://example.com/f1.bin".to_string(),
                "https://example.com/f2.bin".to_string(),
            ]
        );
    }

    #[test]
    fn path_pattern_expands_ascending() {
        assert_eq!(
            expand_url_pattern("https://example.com/img[1-4].png").unwrap(),
            vec![
                "https://example.com/img1.png".to_string(),
                "https://example.com/img2.png".to_string(),
                "https://example.com/img3.png".to_string(),
                "https://example.com/img4.png".to_string(),
            ]
        );
    }

    #[test]
    fn query_pattern_expands() {
        assert_eq!(
            expand_url_pattern("https://example.com/file?part=[1-3]").unwrap(),
            vec![
                "https://example.com/file?part=1".to_string(),
                "https://example.com/file?part=2".to_string(),
                "https://example.com/file?part=3".to_string(),
            ]
        );
    }

    #[test]
    fn zero_padding_is_preserved() {
        assert_eq!(
            expand_url_pattern("https://example.com/f[001-003].bin").unwrap(),
            vec![
                "https://example.com/f001.bin".to_string(),
                "https://example.com/f002.bin".to_string(),
                "https://example.com/f003.bin".to_string(),
            ]
        );
        let wide = expand_url_pattern("https://example.com/[001-100].bin").unwrap();
        assert_eq!(wide.len(), 100);
        assert_eq!(wide.first().unwrap(), "https://example.com/001.bin");
        assert_eq!(wide.last().unwrap(), "https://example.com/100.bin");
    }

    #[test]
    fn leading_zero_width_uses_start_token() {
        assert_eq!(
            expand_url_pattern("https://example.com/[01-03]").unwrap(),
            vec![
                "https://example.com/01".to_string(),
                "https://example.com/02".to_string(),
                "https://example.com/03".to_string(),
            ]
        );
        assert_eq!(
            expand_url_pattern("https://example.com/[0001-0002]").unwrap(),
            vec![
                "https://example.com/0001".to_string(),
                "https://example.com/0002".to_string(),
            ]
        );
    }

    #[test]
    fn start_equal_end_yields_one_url() {
        assert_eq!(
            expand_url_pattern("https://example.com/[5-5].txt").unwrap(),
            vec!["https://example.com/5.txt".to_string()]
        );
        assert_eq!(
            expand_url_pattern("https://example.com/[005-005].txt").unwrap(),
            vec!["https://example.com/005.txt".to_string()]
        );
    }

    #[test]
    fn multiple_groups_use_leftmost_slowest_order() {
        assert_eq!(
            expand_url_pattern("https://example.com/[1-2]/[1-3].bin").unwrap(),
            vec![
                "https://example.com/1/1.bin".to_string(),
                "https://example.com/1/2.bin".to_string(),
                "https://example.com/1/3.bin".to_string(),
                "https://example.com/2/1.bin".to_string(),
                "https://example.com/2/2.bin".to_string(),
                "https://example.com/2/3.bin".to_string(),
            ]
        );
    }

    #[test]
    fn max_batch_urls_cap_passes_at_200() {
        let urls = expand_url_pattern("https://example.com/[1-200].bin").unwrap();
        assert_eq!(urls.len(), MAX_BATCH_URLS);
        assert_eq!(urls.first().unwrap(), "https://example.com/1.bin");
        assert_eq!(urls.last().unwrap(), "https://example.com/200.bin");
    }

    #[test]
    fn more_than_max_batch_urls_fails() {
        let error = expand_url_pattern("https://example.com/[1-201].bin").unwrap_err();
        assert_eq!(error_code(&error), "url.too_many");
    }

    #[test]
    fn cartesian_product_over_cap_fails() {
        let error = expand_url_pattern("https://example.com/[1-15]/[1-15].bin").unwrap_err();
        assert_eq!(error_code(&error), "url.too_many");
        // 10 * 20 = 200 is still allowed.
        let urls = expand_url_pattern("https://example.com/[1-10]/[1-20].bin").unwrap();
        assert_eq!(urls.len(), MAX_BATCH_URLS);
    }

    #[test]
    fn start_greater_than_end_is_invalid() {
        let error = expand_url_pattern("https://example.com/[3-2].bin").unwrap_err();
        assert_eq!(error_code(&error), "url.pattern_invalid");
    }

    #[test]
    fn malformed_groups_stay_literal() {
        for url in [
            "https://example.com/[abc]",
            "https://example.com/[1-]",
            "https://example.com/[-2]",
            "https://example.com/[1-2-3]",
            "https://example.com/[]",
        ] {
            assert_eq!(expand_url_pattern(url).unwrap(), vec![url.to_string()]);
        }
    }

    #[test]
    fn absurd_digit_widths_are_invalid() {
        let error =
            expand_url_pattern("https://example.com/[00000000000000000001-2].bin").unwrap_err();
        assert_eq!(error_code(&error), "url.pattern_invalid");
    }

    #[test]
    fn numeric_overflow_is_invalid() {
        let error =
            expand_url_pattern("https://example.com/[1-99999999999999999999].bin").unwrap_err();
        assert_eq!(error_code(&error), "url.pattern_invalid");
    }

    #[test]
    fn ipv6_host_brackets_stay_untouched_while_path_expands() {
        assert_eq!(
            expand_url_pattern("http://[::1]/f[001-002].bin").unwrap(),
            vec![
                "http://[::1]/f001.bin".to_string(),
                "http://[::1]/f002.bin".to_string(),
            ]
        );
    }

    #[test]
    fn fragment_groups_are_not_expanded() {
        assert_eq!(
            expand_url_pattern("https://example.com/f[1-2]#part[3-4]").unwrap(),
            vec![
                "https://example.com/f1#part[3-4]".to_string(),
                "https://example.com/f2#part[3-4]".to_string(),
            ]
        );
    }

    #[test]
    fn host_only_authority_is_not_scanned() {
        // A range-shaped sequence in the authority is not expanded; the URL is
        // then rejected by normal URL validation.
        let error = expand_url_pattern("https://[1-2]/path").unwrap_err();
        assert_eq!(error_code(&error), "url.invalid");
    }

    #[test]
    fn invalid_expanded_url_is_rejected() {
        let error = expand_url_pattern("not-a-url/[1-2]").unwrap_err();
        assert_eq!(error_code(&error), "url.invalid");

        let error = expand_url_pattern("ftp://example.com/[1-2]").unwrap_err();
        assert_eq!(error_code(&error), "url.invalid");
    }

    #[test]
    fn empty_input_is_rejected_consistently() {
        let error = expand_url_pattern("   ").unwrap_err();
        assert_eq!(error_code(&error), "url.invalid");
    }
}
