import type { DownloadOptions, Settings } from "./types";

/** Upper bound for manual range connections. 0 in settings means Auto, which
 * resolves to this ceiling and lets the engine ramp and back off per server. */
export const MAX_CONNECTIONS = 32;

/**
 * Download options used when a link is added without opening the composer
 * (for example from the global clipboard watcher). Mirrors the default state
 * of the composer in DownloadsView.
 */
export function defaultDownloadOptions(settings: Settings): DownloadOptions {
  return {
    downloadDir: settings.downloadDir,
    preset: settings.preset,
    template: settings.template,
    concurrentFragments: settings.concurrentFragments,
    sponsorblockEnabled: settings.sponsorblockEnabled,
    sponsorblockMode: settings.sponsorblockMode,
    sponsorblockCategories: settings.sponsorblockCategories,
    trimStart: "",
    trimEnd: "",
    proxy: settings.proxy,
    rateLimit: settings.rateLimit,
    engine: "auto",
    allowPlaylist: false,
    downloadSubtitles: false,
    subtitleLangs: "en",
    connections: settings.idmConnections,
    videoFormatId: "",
    audioFormatId: "",
    archive: {
      enabled: false,
      format: settings.archiveDefaultFormat,
      mode: settings.archiveDefaultMode,
      level: settings.archiveDefaultLevel,
      deleteOriginals: settings.archiveDeleteOriginals,
      nameTemplate: settings.archiveNameTemplate.trim() || "batch_%(date)s",
      password: "",
      splitSize: settings.archiveSplitSize,
      verify: settings.archiveVerify,
    },
    scheduledAt: 0,
    downloadMode: "auto",
    videoCodec: settings.videoCodec,
    videoContainer: settings.videoContainer,
    templateStyle: settings.templateStyle,
    embedMetadata: settings.embedMetadata,
    embedThumbnail: settings.embedThumbnail,
    expectedChecksum: "",
    checksumAlgorithm: "auto",
  };
}
