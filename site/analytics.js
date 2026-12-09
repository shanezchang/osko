// Only the production Osko website participates; previews, forks, and local demos stay untracked.
const ALLOWED_ORIGIN = "https://osko-mac.vercel.app";
const ALLOWED_PATHS = ["/", "/zh/"];

function isDntEnabled(nav, win) {
  const candidates = [nav?.doNotTrack, win?.doNotTrack, nav?.msDoNotTrack];
  return candidates.some((val) => val === "1" || val === "yes");
}

export function analyticsAllowed(loc, nav, win = undefined) {
  const origin =
    loc?.origin ||
    (loc?.protocol && loc?.hostname
      ? `${loc.protocol}//${loc.hostname}${loc.port ? `:${loc.port}` : ""}`
      : "");
  const pathname = loc?.pathname ?? "/";
  return (
    origin === ALLOWED_ORIGIN &&
    ALLOWED_PATHS.includes(pathname) &&
    !isDntEnabled(nav, win) &&
    nav?.globalPrivacyControl !== true
  );
}

export function sanitizeEvent(event) {
  try {
    const url = new URL(event.url);
    if (
      event.type !== "pageview" ||
      url.origin !== ALLOWED_ORIGIN ||
      !ALLOWED_PATHS.includes(url.pathname)
    ) {
      return null;
    }
    url.search = "";
    url.hash = "";
    return { ...event, url: url.href };
  } catch {
    return null;
  }
}

if (typeof window !== "undefined" && analyticsAllowed(location, navigator, window)) {
  // Keep analytics isolated so network or blocker errors never affect the page.
  import("./vercel-analytics.mjs")
    .then(({ inject }) =>
      inject({ mode: "production", beforeSend: sanitizeEvent }),
    )
    .catch(() => {});
}
