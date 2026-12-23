// The service worker the browser keeps subscribed to Web Push.
//
// The sender pushes a small JSON object: `{title, body, tag, data:{url}, icon}` and, for
// kinds where a replacement should still make a sound, `renotify: true`. Everything except
// `title`/`body` is optional, so this file prefers the sender's answer and falls back
// rather than inventing one — the sender knows whether two notifications are about the
// same thing; a service worker guessing from `kind` alone would collapse every mention on
// the instance into one banner.
//
// Plain JavaScript on purpose: it is served by the SSR host from `assets/` as one file, and
// nothing here is worth a bundler's build step.

/// The sender's tag when it names one, so two notifications about the SAME post replace
/// each other and two about different posts never do. `kind` is only a fallback for a
/// sender that predates the tag.
const tagFor = (payload) =>
  payload.tag || 'nodus-' + (payload.kind || 'notification');

/// The column a click lands on when the payload names no usable in-app target.
const NOTIFICATIONS_PATH = '/notifications';

/// Where a click lands: the sender's `data.url`, then a bare `url`, then the notifications
/// column. The server sends `data.url`; the others keep an older payload working.
const urlFor = (payload) =>
  (payload.data && payload.data.url) || payload.url || NOTIFICATIONS_PATH;

/// Resolve a click target inside this app. A push payload is untrusted input, so an
/// absolute URL naming another origin, a non-HTTP scheme, a path outside the app's scope,
/// or a string the URL parser rejects all fall back to the notifications column instead of
/// handing `openWindow` a URL the sender chose.
const clickTargetFor = (raw, scope) => {
  const scopeUrl = new URL(scope);
  const fallback = new URL(NOTIFICATIONS_PATH, scopeUrl);
  if (typeof raw !== 'string' || raw === '') {
    return fallback;
  }
  let target;
  try {
    target = new URL(raw, scopeUrl);
  } catch {
    return fallback;
  }
  if (
    target.origin !== scopeUrl.origin ||
    target.protocol !== scopeUrl.protocol ||
    !target.pathname.startsWith(scopeUrl.pathname)
  ) {
    return fallback;
  }
  return target;
};

self.addEventListener('push', (event) => {
  if (!event.data) {
    return;
  }
  let payload;
  try {
    payload = event.data.json();
  } catch {
    return;
  }

  const title = payload.title || 'Nodus';
  const body = payload.body || 'You have a new notification';
  const options = {
    body,
    tag: tagFor(payload),
    // The sender decides whether a replacement should still alert: a second favourite on
    // the same post is news, a second notification about one follower is not.
    renotify: payload.renotify === true,
    data: { url: urlFor(payload) },
  };
  if (payload.icon) {
    // Only when the sender names one: an icon path that does not exist is a broken image
    // in a place nobody can debug.
    options.icon = payload.icon;
  }
  event.waitUntil(self.registration.showNotification(title, options));
});

self.addEventListener('notificationclick', (event) => {
  event.notification.close();
  const target = clickTargetFor(
    event.notification.data && event.notification.data.url,
    self.registration.scope,
  );

  event.waitUntil(
    (async () => {
      const windows = await self.clients.matchAll({
        type: 'window',
        includeUncontrolled: true,
      });
      // A tab already showing the notification's page is brought forward; opening a second
      // copy of the same column would leave the reader with two identical pages.
      for (const client of windows) {
        if (new URL(client.url).href === target.href && 'focus' in client) {
          return client.focus();
        }
      }
      return self.clients.openWindow(target.href);
    })(),
  );
});
