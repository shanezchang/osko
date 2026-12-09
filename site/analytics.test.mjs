import assert from "node:assert/strict";
import test from "node:test";
import { analyticsAllowed, sanitizeEvent } from "./analytics.js";

test("analyticsAllowed permits only production HTTPS public routes without DNT/GPC", () => {
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/" },
      { doNotTrack: null, globalPrivacyControl: false },
    ),
    true,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/zh/" },
      { doNotTrack: null, globalPrivacyControl: false },
    ),
    true,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/index.html" },
      { doNotTrack: null, globalPrivacyControl: false },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app:8443", pathname: "/" },
      { doNotTrack: null, globalPrivacyControl: false },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/" },
      { doNotTrack: "1", globalPrivacyControl: false },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/" },
      { doNotTrack: "yes", globalPrivacyControl: false },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/" },
      { doNotTrack: null, msDoNotTrack: "1", globalPrivacyControl: false },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/" },
      { doNotTrack: null, globalPrivacyControl: false },
      { doNotTrack: "1" },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac.vercel.app", pathname: "/" },
      { doNotTrack: null, globalPrivacyControl: true },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "https://osko-mac-git-main.vercel.app", pathname: "/" },
      { doNotTrack: null, globalPrivacyControl: false },
    ),
    false,
  );
  assert.equal(
    analyticsAllowed(
      { origin: "http://localhost:4321", pathname: "/" },
      { doNotTrack: null, globalPrivacyControl: false },
    ),
    false,
  );
});

test("sanitizeEvent strips query/hash and allows only public / and /zh/ pageviews", () => {
  assert.deepEqual(
    sanitizeEvent({
      type: "pageview",
      url: "https://osko-mac.vercel.app/?ref=hn#cli",
    }),
    {
      type: "pageview",
      url: "https://osko-mac.vercel.app/",
    },
  );
  assert.deepEqual(
    sanitizeEvent({
      type: "pageview",
      url: "https://osko-mac.vercel.app/zh/?utm=1#install",
    }),
    {
      type: "pageview",
      url: "https://osko-mac.vercel.app/zh/",
    },
  );
  assert.equal(
    sanitizeEvent({
      type: "event",
      url: "https://osko-mac.vercel.app/",
    }),
    null,
  );
  assert.equal(
    sanitizeEvent({
      type: "pageview",
      url: "https://osko-mac.vercel.app/404.html",
    }),
    null,
  );
  assert.equal(
    sanitizeEvent({
      type: "pageview",
      url: "https://evil.example.com/",
    }),
    null,
  );
});
