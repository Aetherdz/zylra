import { useEffect, useState } from "react";
import {
  api,
  listenAppUpdateProgress,
  listenAppUpdateStage,
  type AppUpdateStage,
} from "../api";
import { errorMessage } from "../errors";
import { formatBytes } from "../format";
import type { TFunction } from "../i18n";
import type { AppUpdateInfo } from "../types";
import { Modal } from "./Dialog";

export function UpdateModal({
  t,
  info,
  onClose,
  notify,
}: {
  t: TFunction;
  info: AppUpdateInfo;
  onClose: () => void;
  notify: (kind: "info" | "error" | "success", text: string) => void;
}) {
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<{ downloaded: number; total: number } | null>(null);
  const [stage, setStage] = useState<AppUpdateStage | null>(null);

  useEffect(() => {
    let unlistenProgress: (() => void) | undefined;
    let unlistenStage: (() => void) | undefined;
    let disposed = false;
    void listenAppUpdateProgress((payload) => setProgress(payload)).then((fn) => {
      if (disposed) fn();
      else unlistenProgress = fn;
    });
    void listenAppUpdateStage((payload) => setStage(payload.stage)).then((fn) => {
      if (disposed) fn();
      else unlistenStage = fn;
    });
    return () => {
      disposed = true;
      unlistenProgress?.();
      unlistenStage?.();
    };
  }, []);

  const install = async () => {
    if (!info.canAutoInstall) {
      await api.openExternalUrl(info.releaseUrl).catch(() => undefined);
      onClose();
      return;
    }
    setInstalling(true);
    setStage(null);
    setProgress(null);
    try {
      const result = await api.installAppUpdate();
      notify("success", result.message || t("updateInstalled"));
      onClose();
    } catch (error) {
      notify("error", errorMessage(t, error));
      setInstalling(false);
      setStage(null);
    }
  };

  const percent =
    progress && progress.total > 0
      ? Math.min(100, (progress.downloaded / progress.total) * 100)
      : 0;
  const stageText =
    stage === "authorizing"
      ? t("updateStageAuthorizing")
      : stage === "installing"
        ? t("updateStageInstalling")
        : stage === "restarting"
          ? t("updateStageRestarting")
          : null;

  return (
    <Modal title={t("updateModalTitle")} onClose={onClose} closeLabel={t("close")}>
      <div className="update-modal-body">
        <div className="update-version-row">
          <span className="mono">{info.currentVersion}</span>
          <span className="muted">→</span>
          <strong className="mono">{info.latestVersion}</strong>
        </div>

        {info.releaseNotes && (
          <div className="release-notes">
            <span className="eyebrow">{t("updateNotes")}</span>
            <p dir="auto">{info.releaseNotes}</p>
          </div>
        )}

        {installing && (
          <div className="update-progress-box">
            <div className="progress-row">
              <div className="progress-track">
                <span style={{ width: `${percent}%` }} />
              </div>
              <span className="progress-value">{percent.toFixed(0)}%</span>
            </div>
            {progress && (
              <span className="muted small mono">
                {formatBytes(progress.downloaded)}
                {progress.total > 0 ? ` / ${formatBytes(progress.total)}` : ""}
              </span>
            )}
            {stageText && <span className="update-stage">{stageText}</span>}
          </div>
        )}

        <div className="modal-footer">
          <button type="button" className="btn ghost" onClick={onClose} disabled={installing}>
            {t("updateLater")}
          </button>
          <button type="button" className="btn primary" onClick={() => void install()} disabled={installing}>
            {installing
              ? t("installingUpdate")
              : info.canAutoInstall
                ? t("installUpdate")
                : t("openRelease")}
          </button>
        </div>
      </div>
    </Modal>
  );
}
