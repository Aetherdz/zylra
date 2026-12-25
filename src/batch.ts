/**
 * Pure batch URL pattern expansion, mirroring `src-tauri/src/batch.rs`.
 *
 * A batch entry may contain `[start-end]` numeric ranges in its path or query
 * (never in the host/authority or the fragment). Each range expands ascending
 * and inclusive, preserving the leading-zero width of its start token, and
 * multiple ranges produce a deterministic Cartesian product with the leftmost
 * range varying slowest. The expansion is capped at 200 URLs.
 *
 * The UI only uses this preview; raw lines are still sent to the backend.
 */

export const MAX_BATCH_URLS = 200;

/** Maximum accepted digit width of either end of a range token. */
const MAX_DIGIT_WIDTH = 18;

export type BatchErrorCode = "url.pattern_invalid" | "url.too_many";

export interface BatchExpansion {
  urls: string[];
  error: BatchErrorCode | null;
  detail: string;
  /** Whether the line contains at least one well-formed range group. */
  pattern: boolean;
}

export interface BatchSummary {
  /** Non-empty, non-comment raw input lines. */
  lines: number;
  /** Total URLs after expansion, capped per line by `MAX_BATCH_URLS`. */
  expanded: number;
  /** True when a line has an invalid range or expands past the cap. */
  invalid: boolean;
  tooMany: boolean;
  hasPattern: boolean;
  error: BatchErrorCode | null;
}

type Part =
  | { kind: "literal"; text: string }
  | { kind: "group"; start: bigint; end: bigint; width: number };

type GroupParse =
  | { kind: "notGroup" }
  | { kind: "invalid"; detail: string }
  | { kind: "group"; close: number; start: bigint; end: bigint; width: number };

function isDigit(code: number): boolean {
  return code >= 48 && code <= 57;
}

/** Byte range scanned for ranges: after the authority when a scheme is
 * present, and never including the fragment. */
function scanBounds(input: string): { start: number; end: number } {
  const scheme = input.indexOf("://");
  let start = 0;
  if (scheme !== -1) {
    start = scheme + 3;
    while (
      start < input.length &&
      input[start] !== "/" &&
      input[start] !== "?" &&
      input[start] !== "#"
    ) {
      start += 1;
    }
  }
  const hash = input.indexOf("#", start);
  const end = hash === -1 ? input.length : hash;
  return { start, end };
}

/** Attempts to read a `[digits-digits]` group starting at `open`. */
function parseGroup(input: string, open: number, limit: number): GroupParse {
  let index = open + 1;

  const startDigits = index;
  while (index < limit && isDigit(input.charCodeAt(index))) index += 1;
  const startWidth = index - startDigits;
  if (startWidth === 0 || index >= limit || input[index] !== "-") {
    return { kind: "notGroup" };
  }
  const startText = input.slice(startDigits, index);
  index += 1;

  const endDigits = index;
  while (index < limit && isDigit(input.charCodeAt(index))) index += 1;
  const endWidth = index - endDigits;
  if (endWidth === 0 || index >= limit || input[index] !== "]") {
    return { kind: "notGroup" };
  }
  const endText = input.slice(endDigits, index);
  const close = index;

  if (startWidth > MAX_DIGIT_WIDTH || endWidth > MAX_DIGIT_WIDTH) {
    return {
      kind: "invalid",
      detail: `batch range digits are too wide: ${input.slice(open, close + 1)}`,
    };
  }

  let start: bigint;
  let end: bigint;
  try {
    start = BigInt(startText);
    end = BigInt(endText);
  } catch {
    return {
      kind: "invalid",
      detail: `batch range number is out of range: ${input.slice(open, close + 1)}`,
    };
  }

  return { kind: "group", close, start, end, width: startWidth };
}

function failure(code: BatchErrorCode, detail: string, pattern: boolean): BatchExpansion {
  return { urls: [], error: code, detail, pattern };
}

/** Expands one raw batch line into URLs, mirroring the Rust rules. */
export function expandBatchPattern(raw: string): BatchExpansion {
  const input = raw.trim();
  const { start: scanStart, end: scanEnd } = scanBounds(input);
  const parts: Part[] = [];
  let pattern = false;

  if (scanStart > 0) {
    parts.push({ kind: "literal", text: input.slice(0, scanStart) });
  }

  let segmentStart = scanStart;
  let index = scanStart;
  while (index < scanEnd) {
    if (input[index] === "[") {
      const parsed = parseGroup(input, index, scanEnd);
      if (parsed.kind === "notGroup") {
        index += 1;
      } else if (parsed.kind === "invalid") {
        return failure("url.pattern_invalid", parsed.detail, true);
      } else {
        pattern = true;
        if (parsed.start > parsed.end) {
          return failure(
            "url.pattern_invalid",
            `batch range start ${parsed.start} is greater than end ${parsed.end}: ${input.slice(index, parsed.close + 1)}`,
            true,
          );
        }
        if (index > segmentStart) {
          parts.push({ kind: "literal", text: input.slice(segmentStart, index) });
        }
        parts.push({
          kind: "group",
          start: parsed.start,
          end: parsed.end,
          width: parsed.width,
        });
        index = parsed.close + 1;
        segmentStart = index;
      }
    } else {
      index += 1;
    }
  }
  if (segmentStart < scanEnd) {
    parts.push({ kind: "literal", text: input.slice(segmentStart, scanEnd) });
  }
  if (scanEnd < input.length) {
    parts.push({ kind: "literal", text: input.slice(scanEnd) });
  }

  // Collect range sizes and cap the Cartesian product before allocating.
  const counts: bigint[] = [];
  let total = 1n;
  for (const part of parts) {
    if (part.kind !== "group") continue;
    const count = part.end - part.start + 1n;
    counts.push(count);
    total *= count;
    if (total > BigInt(MAX_BATCH_URLS)) {
      return failure(
        "url.too_many",
        `batch pattern expands to more than ${MAX_BATCH_URLS} URLs`,
        pattern,
      );
    }
  }

  // Suffix products: leftmost range varies slowest, rightmost fastest.
  const multipliers: bigint[] = counts.map(() => 1n);
  for (let slot = counts.length - 2; slot >= 0; slot -= 1) {
    multipliers[slot] = multipliers[slot + 1] * counts[slot + 1];
  }

  const urls: string[] = [];
  for (let combination = 0n; combination < total; combination += 1n) {
    let url = "";
    let groupIndex = 0;
    for (const part of parts) {
      if (part.kind === "literal") {
        url += part.text;
      } else {
        const count = part.end - part.start + 1n;
        const offset = (combination / multipliers[groupIndex]) % count;
        const value = part.start + offset;
        url += value.toString().padStart(part.width, "0");
        groupIndex += 1;
      }
    }
    urls.push(url);
  }
  return { urls, error: null, detail: "", pattern };
}

/** Non-empty raw lines that are not comments. */
export function batchLines(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"));
}

/** Counts lines and expanded URLs for the composer hint. */
export function batchSummary(text: string): BatchSummary {
  const lines = batchLines(text);
  let expanded = 0;
  let hasPattern = false;
  let error: BatchErrorCode | null = null;
  for (const line of lines) {
    const expansion = expandBatchPattern(line);
    if (expansion.pattern) hasPattern = true;
    if (expansion.error) {
      error = error ?? expansion.error;
      continue;
    }
    expanded += expansion.urls.length;
  }
  return {
    lines: lines.length,
    expanded,
    invalid: error !== null,
    tooMany: error === "url.too_many",
    hasPattern,
    error,
  };
}

/** Whether any input line contains a batch range group. */
export function hasBatchPattern(text: string): boolean {
  return batchLines(text).some((line) => expandBatchPattern(line).pattern);
}
