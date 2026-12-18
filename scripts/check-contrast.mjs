// Checks the light and dark theme tokens in src/styles.css (app) and
// website/src/styles.css (site) for WCAG contrast.
// Run with: npm run test:contrast
import { readFileSync } from "node:fs";

const appCss = readFileSync(new URL("../src/styles.css", import.meta.url), "utf8");
const siteCss = readFileSync(new URL("../website/src/styles.css", import.meta.url), "utf8");

function normalizeSelector(selector) {
  return selector.trim().replace(/\s+/g, " ");
}

// Collect custom properties in source order for the selectors we care about.
function parseRootRules(source) {
  const css = source.replace(/\/\*[\s\S]*?\*\//g, "");
  const parsed = [];
  let depth = 0;
  let start = 0;
  let header = "";
  for (let index = 0; index < css.length; index += 1) {
    const char = css[index];
    if (char === "{") {
      if (depth === 0) header = css.slice(start, index).trim();
      depth += 1;
    } else if (char === "}") {
      depth -= 1;
      if (depth === 0) {
        const body = css.slice(css.indexOf("{", start) + 1, index);
        for (const selector of header.split(",")) {
          const name = normalizeSelector(selector);
          if (name.includes(":root")) {
            parsed.push({ selector: name, body });
          }
        }
        start = index + 1;
      }
    }
  }
  return parsed;
}

const rules = parseRootRules(appCss);

function declarationsFor(ruleList, matcher) {
  const map = {};
  for (const rule of ruleList) {
    if (!matcher(rule.selector)) continue;
    for (const match of rule.body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) {
      map[match[1]] = match[2].trim();
    }
  }
  return map;
}

const HEX = /^#([0-9a-f]{3,8})$/i;
function parseHex(value) {
  let hex = value.slice(1);
  if (hex.length === 3 || hex.length === 4) {
    hex = hex
      .split("")
      .map((c) => c + c)
      .join("");
  }
  const r = parseInt(hex.slice(0, 2), 16);
  const g = parseInt(hex.slice(2, 4), 16);
  const b = parseInt(hex.slice(4, 6), 16);
  const a = hex.length === 8 ? parseInt(hex.slice(6, 8), 16) / 255 : 1;
  return [r, g, b, a];
}
function parseRgb(value) {
  const match = value.match(/rgba?\(([^)]+)\)/i);
  if (!match) return null;
  const parts = match[1].split(/[,\s/]+/).filter(Boolean).map(Number);
  return [parts[0], parts[1], parts[2], parts.length > 3 ? parts[3] : 1];
}
function splitTopLevel(value) {
  const parts = [];
  let current = "";
  let depth = 0;
  for (const char of value) {
    if (char === "(") depth += 1;
    if (char === ")") depth -= 1;
    if (char === "," && depth === 0) {
      parts.push(current.trim());
      current = "";
    } else {
      current += char;
    }
  }
  if (current.trim()) parts.push(current.trim());
  return parts;
}
function resolve(value, vars, depth = 0) {
  if (depth > 24) throw new Error(`color recursion too deep: ${value}`);
  const text = value.trim();
  if (HEX.test(text)) return parseHex(text);
  if (text === "transparent") return [0, 0, 0, 0];
  if (/^rgba?\(/i.test(text)) return parseRgb(text);
  const varMatch = text.match(/^var\(\s*(--[\w-]+)\s*\)$/);
  if (varMatch) {
    if (!(varMatch[1] in vars)) throw new Error(`unknown variable ${varMatch[1]}`);
    return resolve(vars[varMatch[1]], vars, depth + 1);
  }
  const mixMatch = text.match(/^color-mix\(\s*in srgb\s*,\s*([\s\S]+)\)$/i);
  if (mixMatch) {
    return mixColor(splitTopLevel(mixMatch[1]), vars, depth + 1);
  }
  throw new Error(`unsupported color: ${text}`);
}
function mixColor(parts, vars, depth) {
  const parsed = parts.map((part) => {
    const match = part.match(/^(.*?)\s+(\d+(?:\.\d+)?)%\s*$/);
    const color = resolve(match ? match[1] : part, vars, depth);
    return { color, weight: match ? Number(match[2]) : null };
  });
  if (parsed.length === 1) return parsed[0].color;
  const weights = parsed.map((entry) => entry.weight);
  const known = weights.filter((weight) => weight !== null);
  let sum = known.reduce((total, weight) => total + weight, 0);
  if (known.length < weights.length) {
    const missing = weights.length - known.length;
    const remaining = Math.max(0, 100 - sum);
    let assigned = 0;
    for (const entry of parsed) {
      if (entry.weight === null) {
        entry.weight = remaining / missing;
        assigned += entry.weight;
      }
    }
    sum += assigned;
  }
  if (sum <= 0) throw new Error("color-mix without weights");
  const result = [0, 0, 0, 0];
  for (const entry of parsed) {
    const alphaWeight = entry.weight / sum;
    const [r, g, b, a] = entry.color;
    result[0] += r * a * alphaWeight;
    result[1] += g * a * alphaWeight;
    result[2] += b * a * alphaWeight;
    result[3] += a * alphaWeight;
  }
  if (result[3] > 0) {
    result[0] /= result[3];
    result[1] /= result[3];
    result[2] /= result[3];
  }
  return result;
}
function over(foreground, background) {
  const [fr, fg, fb, fa] = foreground;
  const [br, bg, bb] = background;
  return [fr * fa + br * (1 - fa), fg * fa + bg * (1 - fa), fb * fa + bb * (1 - fa), 1];
}
function luminance(color) {
  const channel = (value) => {
    const normalized = value / 255;
    return normalized <= 0.03928
      ? normalized / 12.92
      : ((normalized + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = color;
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}
function contrast(a, b) {
  const l1 = luminance(a);
  const l2 = luminance(b);
  const [high, low] = l1 >= l2 ? [l1, l2] : [l2, l1];
  return (high + 0.05) / (low + 0.05);
}
const base = declarationsFor(rules, (selector) => selector === ":root");
const siteRules = parseRootRules(siteCss);
const siteBase = declarationsFor(siteRules, (selector) => selector === ":root");
const appAccents = ["amber", "hum", "folio", "tenth", "argot"];
const siteAccents = ["hum", "folio", "tenth", "argot"];
const failures = [];

// Every primitive ramp must carry all 11 steps and get strictly darker from
// 50 to 950 so the 50-950 light-to-deep contract cannot drift.
const SCALE_STEPS = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];
function collectRamps(vars) {
  const ramps = new Map();
  for (const [token, value] of Object.entries(vars)) {
    const match = token.match(/^--(.+)-(50|100|200|300|400|500|600|700|800|900|950)$/);
    if (!match) continue;
    if (!ramps.has(match[1])) ramps.set(match[1], {});
    ramps.get(match[1])[Number(match[2])] = value;
  }
  return ramps;
}
const rampErrors = [];
function checkRamps(label, vars) {
  const ramps = collectRamps(vars);
  for (const [name, steps] of ramps) {
    if (Object.keys(steps).length !== SCALE_STEPS.length) {
      rampErrors.push(`${label} ${name}: missing steps (${SCALE_STEPS.filter((s) => !(s in steps)).join(", ")})`);
      continue;
    }
    let previous = Infinity;
    let previousStep = null;
    for (const step of SCALE_STEPS) {
      const value = steps[step];
      if (!HEX.test(value)) {
        rampErrors.push(`${label} ${name}-${step}: expected hex, got ${value}`);
        continue;
      }
      const lum = luminance(parseHex(value));
      if (lum >= previous) {
        rampErrors.push(`${label} ${name}-${step} (${value}) is not darker than step ${previousStep}`);
      }
      previous = lum;
      previousStep = step;
    }
  }
  return ramps.size;
}
const appRampCount = checkRamps("app", base);
const siteRampCount = checkRamps("site", siteBase);
for (const [minName, minValue] of [
  ["--warning", "var(--warning-600)"],
  ["--danger", "var(--danger-600)"],
  ["--success", "var(--success-600)"],
  ["--info", "var(--info-600)"],
]) {
  if (base[minName] !== minValue) {
    rampErrors.push(`light semantic alias ${minName} should map to ${minValue}, got ${base[minName]}`);
  }
}
if (rampErrors.length) {
  console.error(`Shade scale check failed (${rampErrors.length}):`);
  for (const failure of rampErrors) console.error(`  - ${failure}`);
  process.exit(1);
}
console.log(
  `Shade scales verified: ${appRampCount} app ramps + ${siteRampCount} site ramps x ${SCALE_STEPS.length} steps (50-950).\n`,
);
const rows = [];

for (const theme of ["dark", "light"]) {
  for (const accent of appAccents) {
    const vars = { ...base };
    Object.assign(
      vars,
      declarationsFor(
        rules,
        (selector) => selector === `:root[data-theme="${theme}"]`,
      ),
    );
    Object.assign(
      vars,
      declarationsFor(rules, (selector) => selector === `:root[data-accent="${accent}"]`),
    );
    Object.assign(
      vars,
      declarationsFor(
        rules,
        (selector) =>
          selector === `:root[data-theme="${theme}"][data-accent="${accent}"]`,
      ),
    );

    const bg = resolve("var(--bg)", vars);
    const surface = resolve("var(--surface)", vars);
    const surface2 = resolve("var(--surface-2)", vars);
    const accentColor = resolve("var(--accent)", vars);
    const accentContrast = resolve("var(--accent-contrast)", vars);
    const accentSoft = over(resolve("var(--accent-soft)", vars), surface);
    const accentInk = resolve("var(--accent-ink)", vars);
    const accent3Color = resolve("var(--accent-3)", vars);
    const accent3Contrast = resolve("var(--accent-3-contrast)", vars);
    const accent3Soft = over(resolve("var(--accent-3-soft)", vars), surface2);
    const accent3Ink = resolve("var(--accent-3-ink)", vars);
    const danger = resolve("var(--danger)", vars);
    const warning = resolve("var(--warning)", vars);
    const success = resolve("var(--success)", vars);
    const info = resolve("var(--info)", vars);
    const onSoft = (color) =>
      over(resolve(`color-mix(in srgb, ${color} 14%, transparent)`, vars), surface);

    const pairs = [
      ["text/bg", resolve("var(--text)", vars), bg, 7],
      ["text/surface", resolve("var(--text)", vars), surface, 7],
      ["text-soft/surface", resolve("var(--text-soft)", vars), surface, 4.5],
      ["text-soft/surface-2", resolve("var(--text-soft)", vars), surface2, 4.5],
      ["muted/surface", resolve("var(--muted)", vars), surface, 4.5],
      ["muted/bg", resolve("var(--muted)", vars), bg, 4.5],
      ["accent-contrast/accent", accentContrast, accentColor, 4.5],
      ["accent-ink/surface", accentInk, surface, 4.5],
      ["accent-ink/accent-soft", accentInk, accentSoft, 4.5],
      ["accent-3-contrast/accent-3", accent3Contrast, accent3Color, 4.5],
      ["accent-3-ink/surface", accent3Ink, surface, 4.5],
      ["accent-3-ink/accent-3-soft", accent3Ink, accent3Soft, 3],
      ["danger/surface", danger, surface, 4.5],
      ["danger/soft-14", danger, onSoft("var(--danger)"), 4.5],
      ["warning/surface", warning, surface, 4.5],
      ["warning/soft-14", warning, onSoft("var(--warning)"), 4.5],
      ["success/surface", success, surface, 4.5],
      ["success/soft-14", success, onSoft("var(--success)"), 4.5],
      ["info/surface", info, surface, 4.5],
      ["info/soft-14", info, onSoft("var(--info)"), 4.5],
    ];
    for (const [name, fg, back, minimum] of pairs) {
      const ratio = contrast(over(fg, back), back);
      rows.push({ theme, accent, name, ratio, minimum });
      if (ratio < minimum) {
        failures.push(
          `${theme}/${accent}: ${name} = ${ratio.toFixed(2)}:1 (needs ${minimum}:1)`,
        );
      }
    }
  }
}

const worst = new Map();
for (const row of rows) {
  const key = `${row.theme}/${row.name}`;
  if (!worst.has(key) || row.ratio < worst.get(key).ratio) worst.set(key, row);
}
console.log("Lowest contrast per theme/pair (across all accents):");
for (const row of worst.values()) {
  console.log(
    `  ${row.theme.padEnd(5)} ${row.name.padEnd(24)} ${row.ratio.toFixed(2)}:1 (min ${row.minimum}) [${row.accent}]`,
  );
}
if (failures.length) {
  console.error(`\nContrast check failed (${failures.length}):`);
  for (const failure of failures) console.error(`  - ${failure}`);
  process.exit(1);
}
console.log("\nContrast check passed for dark and light themes across all accents.");

// Website tokens: neutral ground, ink text, mint primary, red download accent,
// violet extension accent, plus the dark release plate.
const siteFailures = [];
const siteRows = [];
for (const theme of ["dark", "light"]) {
  for (const accent of siteAccents) {
    const vars = { ...siteBase };
    Object.assign(
      vars,
      declarationsFor(siteRules, (selector) => selector === `:root[data-accent="${accent}"]`),
    );
    Object.assign(
      vars,
      declarationsFor(siteRules, (selector) => selector === `:root[data-theme="${theme}"]`),
    );
    Object.assign(
      vars,
      declarationsFor(
        siteRules,
        (selector) => selector === `:root[data-theme="${theme}"][data-accent="${accent}"]`,
      ),
    );

    const bg = resolve("var(--bg)", vars);
    const bgSoft = resolve("var(--bg-soft)", vars);
    const surface = resolve("var(--surface)", vars);
    const dark = resolve("var(--dark)", vars);
    const accentColor = resolve("var(--accent)", vars);
    const accentInk = resolve("var(--accent-ink)", vars);
    const accent2 = resolve("var(--accent-2)", vars);
    const accent3 = resolve("var(--accent-3)", vars);
    const versionBg = resolve("color-mix(in srgb, var(--accent-2) 3%, var(--surface))", vars);

    const pairs = [
      ["ink/bg", resolve("var(--ink)", vars), bg, 7],
      ["ink/surface", resolve("var(--ink)", vars), surface, 7],
      ["ink-2/surface", resolve("var(--ink-2)", vars), surface, 4.5],
      ["ink-2/bg-soft", resolve("var(--ink-2)", vars), bgSoft, 4.5],
      ["ink-3/surface", resolve("var(--ink-3)", vars), surface, 4.5],
      ["ink-3/bg", resolve("var(--ink-3)", vars), bg, 4.5],
      ["ink-3/bg-soft", resolve("var(--ink-3)", vars), bgSoft, 4.5],
      ["accent/bg", accentColor, bg, 4.5],
      ["accent/surface", accentColor, surface, 4.5],
      ["accent-bright/bg", resolve("var(--accent-bright)", vars), bg, 3],
      ["accent-hover/accent-soft", resolve("var(--accent-hover)", vars), resolve("var(--accent-soft)", vars), 4.5],
      ["accent-ink/accent", accentInk, accentColor, 4.5],
      ["accent-2/surface", accent2, surface, 4.5],
      ["accent-2/bg", accent2, bg, 4.5],
      ["accent-2/tag-bg", accent2, versionBg, 4.5],
      ["accent-3/surface", accent3, surface, 4.5],
      ["accent-3/bg", accent3, bg, 4.5],
      ["plate ink/dark", resolve("var(--dark-ink)", vars), dark, 7],
      ["plate ink-2/dark", resolve("var(--dark-ink-2)", vars), dark, 4.5],
      ["plate ink-3/dark", resolve("var(--dark-ink-3)", vars), dark, 4.5],
    ];
    for (const [name, fg, back, minimum] of pairs) {
      const ratio = contrast(over(fg, back), back);
      siteRows.push({ theme, accent, name, ratio, minimum });
      if (ratio < minimum) {
        siteFailures.push(
          `${theme}/${accent}: ${name} = ${ratio.toFixed(2)}:1 (needs ${minimum}:1)`,
        );
      }
    }
  }
}

const siteWorst = new Map();
for (const row of siteRows) {
  const key = `${row.theme}/${row.name}`;
  if (!siteWorst.has(key) || row.ratio < siteWorst.get(key).ratio) siteWorst.set(key, row);
}
console.log("\nWebsite lowest contrast per theme/pair (across all accents):");
for (const row of siteWorst.values()) {
  console.log(
    `  ${row.theme.padEnd(5)} ${row.name.padEnd(22)} ${row.ratio.toFixed(2)}:1 (min ${row.minimum}) [${row.accent}]`,
  );
}
if (siteFailures.length) {
  console.error(`\nWebsite contrast check failed (${siteFailures.length}):`);
  for (const failure of siteFailures) console.error(`  - ${failure}`);
  process.exit(1);
}
console.log("\nWebsite contrast check passed for dark and light themes across all accents.");
