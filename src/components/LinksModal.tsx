import { useState } from "react";
import { api } from "../api";
import { errorMessage } from "../errors";
import type { TFunction } from "../i18n";
import type { DownloadItem } from "../types";
import { Modal } from "./Dialog";

/**
 * Edit the primary link and alternate mirrors of an unfinished download.
 * Replacing the primary link only succeeds when the new source serves the
 * same file as the checkpointed segments; mirrors are tried after it fails.
 */
export function LinksModal({
  t,
  item,
  onClose,
  onSaved,
}: {
  t: TFunction;
  item: DownloadItem;
  onClose: () => void;
  onSaved: (mirrors: string[]) => void;
}) {
  const [primary, setPrimary] = useState(item.url);
  const [mirrorsText, setMirrorsText] = useState(item.mirrors.join("\n"));
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  const mirrorCount = mirrorsText
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean).length;

  const save = async () => {
    if (saving) return;
    const nextPrimary = primary.trim();
    if (!nextPrimary) return;
    const mirrors = mirrorsText
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    setSaving(true);
    setError("");
    try {
      if (nextPrimary !== item.url.trim()) {
        await api.replaceDownloadUrl(item.id, nextPrimary);
      }
      const saved = await api.setDownloadMirrors(item.id, mirrors);
      onSaved(saved);
    } catch (caught) {
      setError(errorMessage(t, caught));
      setSaving(false);
    }
  };

  return (
    <Modal
      title={t("editLinksTitle")}
      onClose={onClose}
      closeLabel={t("cancel")}
    >
      <form
        className="update-modal-body"
        onSubmit={(event) => {
          event.preventDefault();
          void save();
        }}
      >
        <label className="field">
          <span className="field-label">{t("primaryLinkLabel")}</span>
          <input
            type="url"
            className="text-input"
            dir="ltr"
            spellCheck={false}
            value={primary}
            onChange={(event) => setPrimary(event.target.value)}
            disabled={saving}
          />
        </label>
        <label className="field">
          <span className="field-label">
            {t("mirrorLinksLabel")}
            <span> · {t("mirrorsCount", { count: mirrorCount })}</span>
          </span>
          <textarea
            className="url-input"
            dir="ltr"
            spellCheck={false}
            rows={4}
            value={mirrorsText}
            onChange={(event) => setMirrorsText(event.target.value)}
            disabled={saving}
          />
          <span className="field-hint">{t("mirrorLinksHint")}</span>
        </label>
        {error && (
          <p className="error-text" role="alert">
            {error}
          </p>
        )}
        <div className="modal-footer">
          <button
            type="button"
            className="btn ghost"
            onClick={onClose}
            disabled={saving}
          >
            {t("cancel")}
          </button>
          <button
            type="submit"
            className="btn primary"
            disabled={saving || !primary.trim()}
          >
            {saving ? t("saving") : t("save")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
