# iOS — decisions

Why the iPhone app does a thing the way it does, dated, one section each. The upstream repository's
`docs/decisions/` are Cratarr's own and are never edited here; these are the app's, in the same shape
(decision 0112: a decision says why, and a later one supersedes it and says so — it is never rewritten).

---

## D1 — 2026-12-26: the page reads what the app keeps over a loopback address, not a proxy scheme

**The question, which S5 left open.** The app keeps Cratarr's library index on the phone
(`Store/DeviceIndex.swift`, `/api/index` fetched with the page's sign-in) and reports it as
`device-index`. On Android the page reads that copy from the app's own server, same origin, at two
paths: `GET /__device/index` (the bytes, `X-Cratarr-At`) and `GET /__device/answer?ask=…`
(`web/src/lib/deviceIndex.svelte.ts:96`, `deviceAnswers.svelte.ts:17`). On iOS the page is loaded from
the server's own `http(s)` origin, and `WKURLSchemeHandler` only intercepts requests for a scheme the
app registered — a `fetch('/__device/index')` inside the page goes to Cratarr's server and 404s. Two
ways out were named: a scheme handler that proxies the whole page, or a loopback HTTP server.

**Decided: the loopback server.**

A proxy scheme handler means loading the page from a scheme of the app's own. That moves the page's
origin, and with it: its cookies (the app's own jar and the WebView's would stop being the same
sign-in, which is what #61 fixed), its `localStorage` (where the page keeps its preferences and its
queue), its service-worker scope, and every subresource with a relative or absolute `http` URL — the
`<audio src>` stream with its `Range` requests, the index's `index.wasm` fetch, and the page's
event stream. Each of those would have to be proxied, correctly, with range and streaming semantics,
before the app worked at all. A loopback server leaves all of it untouched: the page keeps the origin
it has, and only the two `/__device/*` paths move to a second base.

**The shape.** A listener bound to `127.0.0.1` on an ephemeral port, started with the shell, serving
only those two read-only paths; anything else is `404`. The page learns the base because the app
writes it before the page runs — a document-start user script setting `window.__cratarrDeviceBase`
(the same seam `page-prefs` already uses to write the stored preferences into `localStorage` before
the page's own code executes). The page's two constants become the base, or nothing: in a browser
`inApp` is false and the base is empty, so the paths resolve exactly as they do today. No CORS
preflight, because both are simple `GET`s; the listener echoes `Access-Control-Allow-Origin` for the
page's own origin anyway, so a change of shape does not silently break.

**Trade-offs, named rather than hidden.**

1. **Mixed content, if the page is ever served over `https`.** Over plain `http` from the owner's LAN
   the loopback fetch is same-scheme and there is nothing to ask. Over `https` it is a mixed-content
   fetch to `http://127.0.0.1`; the web security spec calls loopback a potentially trustworthy
   origin and WebKit follows that, but **this has not been measured on iOS here**, so an `https`
   deployment must measure it before the feature is called supported there.
2. **A listener on the phone.** Bound to loopback only, ephemeral port, no UDP, two read-only paths,
   no credentials in the response — but it is a socket that did not exist before.
3. **A second base to keep.** Two lines in the page (`deviceIndex.svelte.ts`, `deviceAnswers.svelte.ts`)
   and one injected script in the app. A page-side reader that is not given the base keeps going to
   the server, which is the present behaviour, so the failure mode is "no offline reads", not a wrong answer.
4. **Chosen before built.** This is the decision, not the code: the decision is cheap to state and the
   code is not, and every later lane gets to argue with a written trade-off instead of with a mood.
   The building lane: `LoopbackServer` under `Cratarr/Web/`, the document-start script that sets the
   base, the two page lines, and tests on the server's routing (`/__device/index` with its header,
   `/__device/answer` with its `ask`, everything else `404`) and on the base reaching the page.

**What this decision does not say.** Nothing about a background look on iOS (there is no WorkManager;
a `BGTask` is its own decision) and nothing about serving anything other than those two paths.
