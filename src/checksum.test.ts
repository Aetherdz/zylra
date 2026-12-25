import { describe, expect, it } from "vitest";
import { inferChecksumAlgorithm, validateChecksumInput } from "./checksum";

const SHA256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const SHA1 = "da39a3ee5e6b4b0d3255bfef95601890afd80709";
const MD5 = "d41d8cd98f00b204e9800998ecf8427e";

describe("checksum input validation", () => {
  it("infers the algorithm from digest length", () => {
    expect(inferChecksumAlgorithm(SHA256)).toBe("sha256");
    expect(inferChecksumAlgorithm(` ${SHA1} `)).toBe("sha1");
    expect(inferChecksumAlgorithm(MD5)).toBe("md5");
    expect(inferChecksumAlgorithm("abcd")).toBeNull();
  });

  it("accepts empty and valid digests", () => {
    expect(validateChecksumInput("  ", "sha256")).toEqual({
      valid: true,
      key: "checksumFormatHint",
    });
    expect(validateChecksumInput(SHA256.toUpperCase(), "auto")).toEqual({
      valid: true,
      key: "checksumReady",
    });
    expect(validateChecksumInput(SHA1, "sha1")).toEqual({
      valid: true,
      key: "checksumReady",
    });
  });

  it("reports invalid hex, wrong length and algorithm mismatch", () => {
    expect(validateChecksumInput("xyz", "auto")).toEqual({
      valid: false,
      key: "checksumInvalidHex",
    });
    expect(validateChecksumInput("abcd", "auto")).toEqual({
      valid: false,
      key: "checksumInvalidLength",
    });
    expect(validateChecksumInput(SHA1, "sha256")).toEqual({
      valid: false,
      key: "checksumAlgorithmMismatch",
    });
  });
});
