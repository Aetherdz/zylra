import { memo, useId, type ReactNode } from "react";

/**
 * Brand marks for well-known platforms. Download rows fall back to these when
 * a site provides no thumbnail (TikTok, Instagram and Facebook routinely block
 * preview extraction), so the row still shows which platform it came from.
 */
export type PlatformId =
  | "youtube"
  | "instagram"
  | "tiktok"
  | "facebook"
  | "x"
  | "vimeo"
  | "reddit"
  | "snapchat"
  | "linkedin"
  | "pinterest"
  | "telegram"
  | "twitch"
  | "whatsapp"
  | "threads"
  | "spotify"
  | "soundcloud"
  | "discord"
  | "kick"
  | "dailymotion"
  | "rumble"
  | "bilibili";

const HOST_MATCHERS: Array<[PlatformId, string[]]> = [
  ["youtube", ["youtube.com", "youtu.be", "youtube-nocookie.com"]],
  ["instagram", ["instagram.com", "instagr.am", "cdninstagram.com"]],
  ["tiktok", ["tiktok.com", "tiktokv.com", "vm.tiktok.com"]],
  ["facebook", ["facebook.com", "fb.com", "fb.watch", "fb.me"]],
  ["x", ["x.com", "twitter.com", "t.co"]],
  ["vimeo", ["vimeo.com"]],
  ["reddit", ["reddit.com", "redd.it"]],
  ["snapchat", ["snapchat.com"]],
  ["linkedin", ["linkedin.com", "lnkd.in"]],
  ["pinterest", ["pinterest.com", "pin.it"]],
  ["telegram", ["telegram.org", "t.me", "telegram.me"]],
  ["twitch", ["twitch.tv"]],
  ["whatsapp", ["whatsapp.com", "wa.me"]],
  ["threads", ["threads.net", "threads.com"]],
  ["spotify", ["spotify.com", "spoti.fi"]],
  ["soundcloud", ["soundcloud.com"]],
  ["discord", ["discord.com", "discord.gg"]],
  ["kick", ["kick.com"]],
  ["dailymotion", ["dailymotion.com", "dai.ly"]],
  ["rumble", ["rumble.com"]],
  ["bilibili", ["bilibili.com", "b23.tv"]],
];

/** Best-effort platform detection from a media page URL. */
export function platformOf(url: string): PlatformId | null {
  let host: string;
  try {
    host = new URL(url).hostname.toLowerCase();
  } catch {
    return null;
  }
  for (const [id, hosts] of HOST_MATCHERS) {
    for (const candidate of hosts) {
      if (host === candidate || host.endsWith(`.${candidate}`)) return id;
    }
  }
  return null;
}

const ROUNDED = { rx: 11 };

function Square({ fill, children }: { fill: string; children: ReactNode }) {
  return (
    <>
      <rect width="48" height="48" {...ROUNDED} fill={fill} />
      {children}
    </>
  );
}

function Mark({ id }: { id: PlatformId }) {
  // One document can hold several Instagram rows, so each mark needs its own
  // gradient id to keep `url(#…)` references valid.
  const gradientId = `${useId().replace(/[^a-zA-Z0-9_-]/g, "")}-zl-ig-grad`;
  switch (id) {
    case "youtube":
      return (
        <>
          <rect width="65" height="44" rx="10" fill="#e12a2d" />
          <path
            d="M25.5 12.9c0-1.4 1.5-2.2 2.7-1.5l15.9 9.1c1.2.7 1.2 2.3 0 3l-15.9 9.1c-1.2.7-2.7-.1-2.7-1.5Z"
            fill="#ffffff"
          />
        </>
      );
    case "instagram":
      return (
        <>
          <defs>
            <linearGradient id={gradientId} x1="0" y1="1" x2="1" y2="0">
              <stop offset="0" stopColor="#feda75" />
              <stop offset="0.3" stopColor="#fa7e1e" />
              <stop offset="0.6" stopColor="#d62976" />
              <stop offset="0.85" stopColor="#962fbf" />
              <stop offset="1" stopColor="#4f5bd5" />
            </linearGradient>
          </defs>
          <Square fill={`url(#${gradientId})`}>
            <rect x="12" y="12" width="24" height="24" rx="7" fill="none" stroke="#fff" strokeWidth="2.8" />
            <circle cx="24" cy="24" r="6" fill="none" stroke="#fff" strokeWidth="2.8" />
            <circle cx="32.6" cy="15.4" r="1.9" fill="#fff" />
          </Square>
        </>
      );
    case "tiktok":
      return (
        <Square fill="#0a0a0c">
          <g transform="translate(1.2 1.2)">
            <path
              d="M27.5 10v19.4a7.4 7.4 0 1 1-5.8-7.2"
              fill="none"
              stroke="#25f4ee"
              strokeWidth="4.6"
              strokeLinecap="round"
              transform="translate(-2 0)"
            />
            <path
              d="M27.5 10v19.4a7.4 7.4 0 1 1-5.8-7.2"
              fill="none"
              stroke="#fe2c55"
              strokeWidth="4.6"
              strokeLinecap="round"
              transform="translate(2 0)"
            />
            <path
              d="M27.5 10v19.4a7.4 7.4 0 1 1-5.8-7.2"
              fill="none"
              stroke="#fff"
              strokeWidth="4.2"
              strokeLinecap="round"
            />
            <path
              d="M28 10c.6 4.4 3.5 7 7.6 7.4"
              fill="none"
              stroke="#fff"
              strokeWidth="4.2"
              strokeLinecap="round"
            />
          </g>
        </Square>
      );
    case "facebook":
      return (
        <Square fill="#1877f2">
          <path
            d="M27.2 40V26.6h4.6l.8-5.4h-5.4v-3.4c0-1.6.5-2.7 2.8-2.7h2.8V10.4c-.5-.1-2.2-.2-4.1-.2-4.1 0-7 2.5-7 7.1v4h-4.6v5.4h4.6V40Z"
            fill="#fff"
          />
        </Square>
      );
    case "x":
      return (
        <Square fill="#0a0a0c">
          <path d="M11.5 11h6.6l18.6 26h-6.6Z" fill="#fff" />
          <path d="M35.6 11h3.3L15.7 37h-3.3Z" fill="#fff" />
        </Square>
      );
    case "vimeo":
      return (
        <Square fill="#1ab7ea">
          <path
            d="M38.6 17.4c-.2 4.2-3.2 10-9 17.3-6 7.6-11.1 11.4-15.3 11.4-2.6 0-4.8-2.4-6.6-7.2L5 24.1c1.3-1.2 2.7-1.8 4.1-1.9 2.2-.2 3.5 1.3 4 4.5.5 3.1 1 4.7 1.5 4.7 1.1 0 2.7-1.7 4.8-5.2 2.1-3.5 3.2-6.1 3.3-7.8.3-2.8-1-4.2-3.8-4.3-1.4 0-2.8.3-4.3.9 2.8-9.3 8.2-13.8 16.1-13.5 5.9.3 8.6 3.9 7.9 10.9Z"
            fill="#fff"
          />
        </Square>
      );
    case "reddit":
      return (
        <>
          <circle cx="24" cy="24" r="22" fill="#ff4500" />
          <path d="M24 16.5 25.7 10l6.1 1.3" fill="none" stroke="#fff" strokeWidth="2.2" strokeLinecap="round" />
          <circle cx="33.5" cy="11.6" r="2.6" fill="#fff" />
          <ellipse cx="24" cy="27" rx="13.5" ry="10" fill="#fff" />
          <circle cx="13.2" cy="20.5" r="3.4" fill="#fff" />
          <circle cx="34.8" cy="20.5" r="3.4" fill="#fff" />
          <circle cx="18.6" cy="25.4" r="2.1" fill="#ff4500" />
          <circle cx="29.4" cy="25.4" r="2.1" fill="#ff4500" />
          <path d="M17.5 31c3.6 2.7 9.4 2.7 13 0" fill="none" stroke="#ff4500" strokeWidth="1.9" strokeLinecap="round" />
        </>
      );
    case "snapchat":
      return (
        <Square fill="#fffc00">
          <path
            d="M24 10.5c-5.3 0-8.4 3.6-8.4 8.5v4.2c-1.2.6-3 .9-4.2 1.3-.7.3-.8 1.2-.1 1.7.9.6 2.8 1 3.8 1.6.4.2.5.7.4 1.3-.5 2.1-2 4.7-4.5 6.2-.5.3-.4 1 .2 1.2 1.4.4 3.3.4 4.9.1.7-.1 1.3.5 1.6 1.4.5 1.5 1.7 2.2 3.7 2.2s3.2-.7 3.7-2.2c.3-.9.9-1.5 1.6-1.4 1.6.3 3.5.3 4.9-.1.6-.2.7-.9.2-1.2-2.5-1.5-4-4.1-4.5-6.2-.1-.6 0-1.1.4-1.3 1-.6 2.9-1 3.8-1.6.7-.5.6-1.4-.1-1.7-1.2-.4-3-.7-4.2-1.3V19c0-4.9-3.1-8.5-8.4-8.5Z"
            fill="#fff"
            stroke="#a9a600"
            strokeWidth="0.8"
          />
        </Square>
      );
    case "linkedin":
      return (
        <Square fill="#0a66c2">
          <circle cx="14.8" cy="14.8" r="3" fill="#fff" />
          <rect x="12" y="20" width="5.6" height="16" rx="0.8" fill="#fff" />
          <path
            d="M21 20h5.4v2.4c.9-1.7 2.8-2.9 5.4-2.9 4.4 0 5.9 2.8 5.9 7V36h-5.6v-8.3c0-2-.7-3.4-2.5-3.4-1.9 0-3 1.4-3 3.4V36H21Z"
            fill="#fff"
          />
        </Square>
      );
    case "pinterest":
      return (
        <>
          <circle cx="24" cy="24" r="22" fill="#e60023" />
          <circle cx="25.2" cy="18.6" r="7.4" fill="none" stroke="#fff" strokeWidth="4.6" />
          <path d="M19.4 23.5 14.6 41" fill="none" stroke="#fff" strokeWidth="5.2" strokeLinecap="round" />
        </>
      );
    case "telegram":
      return (
        <>
          <circle cx="24" cy="24" r="22" fill="#28a8ea" />
          <path
            d="M11.2 23.4 35.4 13.8c1.2-.5 2.2.3 1.8 1.9l-4.1 19.6c-.3 1.4-1.1 1.7-2.3.9l-6.1-4.5-2.9 2.8c-.3.3-.6.6-1.3.6l.4-6.3 11.5-10.4c.5-.4-.1-.7-.8-.3L16.4 27.3l-5.9-1.9c-1.3-.4-1.3-1.4.7-2Z"
            fill="#fff"
          />
        </>
      );
    case "twitch":
      return (
        <Square fill="#9146ff">
          <path d="M12 10h24v17.5l-6 6h-4.5L21 38h-4v-4.5H12Z" fill="#fff" />
          <rect x="18" y="15" width="3" height="9" fill="#9146ff" />
          <rect x="27" y="15" width="3" height="9" fill="#9146ff" />
        </Square>
      );
    case "whatsapp":
      return (
        <>
          <circle cx="24" cy="24" r="22" fill="#25d366" />
          <path
            d="M24 11.5c-6.9 0-12.4 5.5-12.4 12.3 0 2.4.7 4.6 1.9 6.5l-1.9 6.2 6.5-1.8c1.8 1 3.8 1.5 5.9 1.5 6.9 0 12.4-5.5 12.4-12.4S30.9 11.5 24 11.5Z"
            fill="none"
            stroke="#fff"
            strokeWidth="3"
          />
          <path
            d="M19.6 17.6c-.5-.2-1 .1-1.3.6-.7 1.3-.5 3 .8 4.8 1.3 1.8 3.4 3.6 6 4.6 1.7.6 3.2.4 4.1-.6.4-.5.4-1.1.1-1.5l-1.8-1.6c-.4-.3-.9-.3-1.3 0l-.9.8c-1.4-.7-2.6-1.9-3.3-3.3l.8-.9c.3-.4.3-.9 0-1.3Z"
            fill="#fff"
          />
        </>
      );
    case "threads":
      return (
        <Square fill="#0a0a0c">
          <path
            d="M24.5 37.5c-8.6 0-13.5-5.8-13.5-13.6S16 10.3 24.4 10.3c6.5 0 11 4 12.1 10.4-1.2-.5-2.5-.8-3.9-.8-4.9 0-8.4 2.9-8.4 6.8 0 3.3 2.7 5.7 6.3 5.7 4.2 0 6.8-3 6.8-8.1 0-7.3-4.6-12.5-12.8-12.5-8.3 0-13.7 5.5-13.7 13.4 0 8.4 5.9 13.9 15.4 13.9 2.6 0 5-.3 7.2-.9"
            fill="none"
            stroke="#fff"
            strokeWidth="2.5"
            strokeLinecap="round"
          />
        </Square>
      );
    case "spotify":
      return (
        <>
          <circle cx="24" cy="24" r="22" fill="#1db954" />
          <g fill="none" stroke="#07160d" strokeWidth="3" strokeLinecap="round">
            <path d="M13.5 18.5c6.2-2 13.6-1.4 20.2 2" />
            <path d="M15 25.3c5.1-1.6 11.2-1.1 16.6 1.7" />
            <path d="M16.6 31.5c4-1.2 8.5-.8 12.7 1" />
          </g>
        </>
      );
    case "soundcloud":
      return (
        <Square fill="#ff5500">
          <g fill="#fff">
            <rect x="9" y="20" width="2.6" height="10" rx="1.3" />
            <rect x="14" y="15" width="3" height="19" rx="1.5" />
            <rect x="19.5" y="12" width="3" height="26" rx="1.5" />
            <path d="M24.5 13.5c1.6-1.6 3.7-2.5 6-2.5 4.6 0 8.5 3.2 9.1 7.5 2.4.3 4.4 2.2 4.4 4.7v4.3h-19.5Z" />
          </g>
        </Square>
      );
    case "discord":
      return (
        <Square fill="#5865f2">
          <path
            d="M37.5 14.6a31 31 0 0 0-7.7-2.4l-.6 1.2a28 28 0 0 1 6.6 2.1 24 24 0 0 0-20.9-.8 25 25 0 0 1 6.4-1.3l-.6-1.2a30 30 0 0 0-7.7 2.4C9.4 19.6 8 27 8.6 34.2a28 28 0 0 0 8.6 4.3l1.7-2.8a18 18 0 0 1-3-1.4l.8-.6a21 21 0 0 0 17.6 0l.8.6a19 19 0 0 1-3 1.4l1.7 2.8a28 28 0 0 0 8.6-4.3c.7-8.3-1.3-15.6-4.9-19.6ZM18.6 29.4c-1.7 0-3.1-1.6-3.1-3.5s1.4-3.5 3.1-3.5 3.1 1.6 3.1 3.5-1.4 3.5-3.1 3.5Zm10.8 0c-1.7 0-3.1-1.6-3.1-3.5s1.4-3.5 3.1-3.5 3.1 1.6 3.1 3.5-1.4 3.5-3.1 3.5Z"
            fill="#fff"
          />
        </Square>
      );
    case "kick":
      return (
        <Square fill="#53fc18">
          <path d="M13 10h7v10l8-10h8L26 23l10 15h-8l-6-9-2 2v7h-7Z" fill="#0a0a0c" />
        </Square>
      );
    case "dailymotion":
      return (
        <Square fill="#0a0a0c">
          <path
            d="M18 10h12v28h-8v-2.6c-1.8 2-4.2 3.1-7.2 3.1C9.4 38.5 5 34 5 27.8S9.5 17 14.8 17c2.7 0 4.9 1 6.7 2.8V10Zm-4 23.8c2.7 0 4.7-2.1 4.7-5s-2-5-4.7-5-4.8 2.2-4.8 5 2 5 4.8 5Z"
            fill="#fff"
            transform="translate(5 0)"
          />
        </Square>
      );
    case "rumble":
      return (
        <Square fill="#85c742">
          <path d="M13 10h10.5c6 0 10 3 10 8.4 0 3.5-1.8 6-4.8 7.2L34.5 38h-7.6l-5.4-11.2V38H13Zm7 6.2v5.2h3.1c2 0 3.2-.9 3.2-2.6s-1.2-2.6-3.2-2.6Z" fill="#0c2008" />
        </Square>
      );
    case "bilibili":
      return (
        <Square fill="#fb7299">
          <path d="M15 11l4 4M33 11l-4 4" fill="none" stroke="#fff" strokeWidth="2.8" strokeLinecap="round" />
          <rect x="9" y="16" width="30" height="22" rx="5" fill="none" stroke="#fff" strokeWidth="2.8" />
          <path d="M18.5 24v4M29.5 24v4" fill="none" stroke="#fff" strokeWidth="2.8" strokeLinecap="round" />
        </Square>
      );
  }
}

/** Generic video mark for sites we don't have a brand for. */
function GenericVideoMark() {
  return (
    <Square fill="#11323f">
      <circle cx="24" cy="24" r="14" fill="none" stroke="#3fc0d8" strokeWidth="2.4" />
      <path d="M20.5 17.5v13l11-6.5Z" fill="#3fc0d8" />
    </Square>
  );
}

export const PlatformMark = memo(function PlatformMark({
  id,
  className,
}: {
  id: PlatformId | null;
  className?: string;
}) {
  if (id === "youtube") {
    return (
      <svg
        className={className}
        viewBox="0 0 65 44"
        width="65"
        height="44"
        aria-hidden="true"
        focusable="false"
      >
        <Mark id="youtube" />
      </svg>
    );
  }
  return (
    <svg
      className={className}
      viewBox="0 0 48 48"
      width="48"
      height="48"
      aria-hidden="true"
      focusable="false"
    >
      {id ? <Mark id={id} /> : <GenericVideoMark />}
    </svg>
  );
});
