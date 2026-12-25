import { describe, expect, it } from "vitest";
import { renderFilenamePreview, sampleFilename } from "./filename";

const CHUNKS = [
  "..",
  "...",
  "/",
  "\\",
  "%",
  "%2F",
  "%5c",
  "%00",
  "''",
  "'",
  ";",
  "=",
  '"',
  "filename=",
  "filename*=",
  "UTF-8''",
  "CON",
  "nul.txt",
  "COM1",
  "LPT9",
  "con ",
  "CON.",
  "\0",
  "\r",
  "\n",
  "\t",
  "\u0007",
  "\u007f",
  "\u0085",
  "\u202e",
  "\u2066",
  "é",
  "文件",
  "😀",
  " ",
  "  ",
  "\u00a0",
  "\u3000",
  "\u200b",
  ".",
  "a",
  "Z",
  "0",
  ":",
  "?",
  "<",
  ">",
  "|",
  "*",
  "\"quoted\"",
  "a;b",
  "-",
  "_",
  "%(title)s",
];

function mulberry32(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let value = state;
    value = Math.imul(value ^ (value >>> 15), value | 1);
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
    return ((value ^ (value >>> 14)) >>> 0) / 4294967296;
  };
}

function randomInput(next: () => number): string {
  const mode = Math.floor(next() * 10);
  if (mode === 0) {
    let text = "";
    for (let index = 0; index < 400; index += 1) {
      text += CHUNKS[Math.floor(next() * CHUNKS.length)];
    }
    return text;
  }
  if (mode === 1) {
    const length = Math.floor(next() * 240);
    let text = "";
    for (let index = 0; index < length; index += 1) {
      const pick = Math.floor(next() * 6);
      let code = 0x20 + Math.floor(next() * 0x5f);
      if (pick === 1) code = 0x80 + Math.floor(next() * 0x800);
      else if (pick === 2) code = 0x800 + Math.floor(next() * 0xf800);
      else if (pick === 3) code = 0x1f300 + Math.floor(next() * 0x100);
      else if (pick === 4) code = 0xe000 + Math.floor(next() * 0x1000);
      if (code >= 0xd800 && code <= 0xdfff) continue;
      text += String.fromCodePoint(code);
    }
    return text;
  }
  const length = Math.floor(next() * 24);
  let text = "";
  for (let index = 0; index < length; index += 1) {
    text += CHUNKS[Math.floor(next() * CHUNKS.length)];
  }
  return text;
}

function expectSafe(input: string, output: string) {
  const context = `input=${JSON.stringify(input)} output=${JSON.stringify(output)}`;
  expect(output.length, context).toBeGreaterThan(0);
  expect(Array.from(output).length, context).toBeLessThanOrEqual(180);
  expect(/[\u0000-\u001f\u007f-\u009f]/.test(output), context).toBe(false);
  expect(output.includes("/"), context).toBe(false);
  expect(output.includes("\\"), context).toBe(false);
  expect(output.includes(".."), context).toBe(false);
  expect(output, context).toBe(output.trim());
  expect(output.startsWith("."), context).toBe(false);
  expect(output.endsWith(".") || output.endsWith(" "), context).toBe(false);
  const stem = (output.split(".")[0] ?? "").replace(/[. ]+$/u, "").toUpperCase();
  expect(/^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/.test(stem), context).toBe(false);
}

describe("renderFilenamePreview fuzzing", () => {
  it("keeps every generated name a safe single file name", () => {
    const next = mulberry32(0x5a594c52);
    for (let iteration = 0; iteration < 4000; iteration += 1) {
      const input = randomInput(next);
      expectSafe(input, renderFilenamePreview(input, {}));
      expectSafe(input, renderFilenamePreview("%(title)s.%(ext)s", { title: input, ext: "mp4" }));
    }
  });

  it("is idempotent on its own output", () => {
    const next = mulberry32(0x41000001);
    for (let iteration = 0; iteration < 1500; iteration += 1) {
      const input = randomInput(next);
      const once = renderFilenamePreview(input, {});
      expect(renderFilenamePreview(once, {}), `input=${JSON.stringify(input)}`).toBe(once);
    }
  });

  it("prefixes Windows reserved device names like the Rust sanitizer", () => {
    expect(renderFilenamePreview("CON", {})).toBe("_CON");
    expect(renderFilenamePreview("nul.txt", {})).toBe("_nul.txt");
    expect(renderFilenamePreview("COM1", {})).toBe("_COM1");
    expect(renderFilenamePreview("LPT9.log", {})).toBe("_LPT9.log");
    expect(renderFilenamePreview("COM0.txt", {})).toBe("COM0.txt");
    expect(renderFilenamePreview("console.txt", {})).toBe("console.txt");
    expect(renderFilenamePreview("%(title)s.%(ext)s", { title: "CON", ext: "mp4" })).toBe(
      "_CON.mp4",
    );
    expect(renderFilenamePreview(`CON.${"x".repeat(300)}`, {})).toHaveLength(180);
  });

  it("strips mixed trailing dots and whitespace", () => {
    expect(renderFilenamePreview("report. .", {})).toBe("report");
    expect(renderFilenamePreview("report . .", {})).toBe("report");
    expect(renderFilenamePreview("report.\u00a0", {})).toBe("report");
    expect(renderFilenamePreview("report.\u00a0.", {})).toBe("report");
    expect(renderFilenamePreview(`report.${"x".repeat(300)}. .`, {})).toHaveLength(180);
  });

  it("falls back to download when nothing usable remains", () => {
    expect(renderFilenamePreview("", {})).toBe("download");
    expect(renderFilenamePreview("\u0000\u0007", {})).toBe("download");
    expect(renderFilenamePreview("\u0000\u0007\u007f", {})).toBe("download");
  });
});

describe("sampleFilename fuzzing", () => {
  it("never emits traversal or reserved names through preview fields", () => {
    const next = mulberry32(0x5a594c53);
    for (let iteration = 0; iteration < 500; iteration += 1) {
      const title = randomInput(next);
      const fileName = randomInput(next);
      const output = sampleFilename({
        template: "%(title)s [%(id)s].%(ext)s",
        preview: {
          kind: "media",
          url: "https://example.test/v",
          engine: "yt-dlp",
          title,
          extractor: "youtube",
          thumbnailUrl: "",
          fileName,
          contentType: "video/mp4",
          duration: "0:10",
          sizeBytes: 1,
          acceptsRanges: true,
          requiresHttps: true,
          formats: [],
        },
        mode: "auto",
        videoFormatId: "best",
        audioFormatId: "audio_only",
        container: "auto",
        sampleTitle: "Sample",
        sampleUploader: "Uploader",
      });
      expectSafe(title, output);
    }
  });
});
