// Only the production Osko website participates; previews, forks, and local demos stay untracked.
const ALLOWED_ORIGIN = "https://osko-mac.vercel.app";
const ALLOWED_HOSTNAME = "osko-mac.vercel.app";
const ALLOWED_PATHS = ["/", "/zh/"];

export function analyticsAllowed(loc, nav) {
  return (
    loc.hostname === ALLOWED_HOSTNAME &&
    loc.protocol === "https:" &&
    nav.doNotTrack !== "1" &&
    nav.globalPrivacyControl !== true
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

if (typeof window !== "undefined" && analyticsAllowed(location, navigator)) {
  // Keep analytics isolated so network or blocker errors never affect the page.
  import("./vercel-analytics.mjs")
    .then(({ inject }) =>
      inject({ mode: "production", beforeSend: sanitizeEvent }),
    )
    .catch(() => {});
}
