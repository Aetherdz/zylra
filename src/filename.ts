import type {
  DownloadMode,
  TemplateStyle,
  UrlPreview,
  VideoContainer,
} from "./types";
import type { TranslationKey } from "./i18n";

/** Mirrors TEMPLATE_STYLES in `src-tauri/src/validate.rs`. */
export const TEMPLATE_STYLES: {
  value: TemplateStyle;
  template: string;
  key: TranslationKey;
}[] = [
  {
    value: "classic",
    template: "%(title)s [%(id)s].%(ext)s",
    key: "templateStyleClassic",
  },
  { value: "clean", template: "%(title)s.%(ext)s", key: "templateStyleClean" },
  {
    value: "creator",
    template: "%(uploader)s - %(title)s.%(ext)s",
    key: "templateStyleCreator",
  },
  {
    value: "dated",
    template: "%(upload_date)s - %(title)s.%(ext)s",
    key: "templateStyleDated",
  },
  { value: "custom", template: "", key: "templateStyleCustom" },
];

export function templateForStyle(style: TemplateStyle, custom: string): string {
  const found = TEMPLATE_STYLES.find((entry) => entry.value === style);
  return found && found.template ? found.template : custom;
}

export function isAudioTarget(value: string): boolean {
  return ["mp3", "m4a", "opus", "flac", "wav"].includes(value.trim().toLowerCase());
}

export function renderFilenamePreview(
  template: string,
  values: Record<string, string>,
): string {
  let rendered = template.replace(
    /%\(([^)]+)\)(?:[.0-9]+[A-Za-z]+)?[sBdb]?/g,
    (match, expr: string) => {
      const name = String(expr).split(/[>,]/)[0].trim();
      return values[name] ?? match;
    },
  );
  rendered = rendered.replace(/[\u0000-\u001f\u007f-\u009f]/g, "");
  rendered = rendered.replace(/[\\/]/g, "-").replace(/[<>:"|?*]/g, "_");
  while (rendered.includes("..")) {
    rendered = rendered.replace(/\.\./g, "_");
  }
  // Strip any mix of dots and Unicode whitespace from both ends; trimming
  // one class at a time can leave a trailing dot after the other is removed.
  rendered = rendered.replace(/^[.\s]+/, "").replace(/[.\s]+$/, "");
  // Mirrors `sanitize_template` in validate.rs: prefix Windows device names
  // before truncating so a long extension cannot hide them.
  const stem = (rendered.split(".")[0] ?? "")
    .replace(/[.\s]+$/u, "")
    .toUpperCase();
  if (/^(?:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$/.test(stem)) {
    rendered = `_${rendered}`;
  }
  const chars = Array.from(rendered);
  if (chars.length > 180) {
    rendered = chars.slice(0, 180).join("").replace(/[.\s]+$/, "");
  }
  return rendered || "download";
}

function todayStamp(): string {
  const now = new Date();
  const month = String(now.getMonth() + 1).padStart(2, "0");
  const day = String(now.getDate()).padStart(2, "0");
  return `${now.getFullYear()}${month}${day}`;
}

function fileNameExtension(fileName: string): string {
  const dot = fileName.lastIndexOf(".");
  if (dot <= 0) return "";
  const ext = fileName.slice(dot + 1).toLowerCase();
  return /^[a-z0-9]{1,5}$/.test(ext) ? ext : "";
}

export interface FilenamePreviewInput {
  template: string;
  preview: UrlPreview | null;
  mode: DownloadMode;
  videoFormatId: string;
  audioFormatId: string;
  container: VideoContainer;
  sampleTitle: string;
  sampleUploader: string;
}

export function sampleFilename(input: FilenamePreviewInput): string {
  const { preview, mode, videoFormatId, audioFormatId, container } = input;
  const fileName = preview?.fileName?.trim() ?? "";
  const previewTitle = preview?.title?.trim() ?? "";
  const fromFile = fileName.replace(/\.[A-Za-z0-9]{1,5}$/, "");
  const title = previewTitle || fromFile || input.sampleTitle;

  const explicitVideo =
    mode !== "audio" && videoFormatId !== "" && videoFormatId !== "audio_only";
  const audioOutput =
    mode === "audio" ||
    (mode === "auto" &&
      !explicitVideo &&
      (videoFormatId === "audio_only" || isAudioTarget(audioFormatId)));

  let ext = "mp4";
  if (audioOutput) {
    ext = isAudioTarget(audioFormatId) ? audioFormatId.toLowerCase() : "mp3";
  } else if (container !== "auto") {
    ext = container;
  } else {
    ext = fileNameExtension(fileName) || "mp4";
  }

  const extractor = preview?.extractor?.trim() || "youtube";
  const values: Record<string, string> = {
    title,
    id: "abc123XYZ01",
    ext,
    extractor,
    uploader: input.sampleUploader,
    uploader_id: "zylra-sample",
    channel: input.sampleUploader,
    upload_date: todayStamp(),
    release_date: todayStamp(),
    resolution: "1080p",
    playlist_index: "1",
  };

  return renderFilenamePreview(input.template, values);
}
