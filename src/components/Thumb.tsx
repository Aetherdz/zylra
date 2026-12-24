import { memo, useState, type ReactNode } from "react";
import { thumbnailSource } from "../api";

/** Intrinsic size attributes for the 320 px JPEG previews; CSS sizes the box. */
const THUMB_WIDTH = 320;
const THUMB_HEIGHT = 180;

/**
 * Shared list thumbnail. `thumbnailSource` rejects remote http(s) URLs, so an
 * unconverted row shows its flat fallback label instead of loading remote
 * imagery. A missing or unreadable local file also falls back rather than
 * leaving a broken image.
 */
export const Thumb = memo(function Thumb({
  className,
  value,
  fallback,
}: {
  className: string;
  value: string;
  fallback: ReactNode;
}) {
  const source = thumbnailSource(value);
  const [failedSource, setFailedSource] = useState<string | null>(null);
  const showImage = source !== "" && failedSource !== source;
  return (
    <div className={className}>
      {showImage ? (
        <img
          src={source}
          alt=""
          loading="lazy"
          decoding="async"
          width={THUMB_WIDTH}
          height={THUMB_HEIGHT}
          onError={() => setFailedSource(source)}
        />
      ) : (
        fallback
      )}
    </div>
  );
});
