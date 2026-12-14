# The server's API

What a client needs to know to talk to a Cratarr server: its two APIs, how a request signs in, how answers and errors look, and
where the types come from. The routes themselves are listed by the router (`server/crates/api/src/api.rs` and each area's
`router`), about 390 of them; this page doesn't copy that list, so it can't fall behind it.

## Two APIs

- **Cratarr's own, under `/api`:** what the page, the Android app and the desktop app use. JSON in and out.
- **OpenSubsonic, under `/rest`:** for Subsonic apps. It follows the [OpenSubsonic](https://opensubsonic.netlify.app/) API
  and checks its own logins (an account's name and its Subsonic password).

## Signing in

A request to `/api` passes with one of three
([decision 0043](../decisions/0043-sign-in-everywhere.md)):

- **A session:** the `cratarr_session` cookie the sign-in page (`/signin`) sets
  ([decision 0039](../decisions/0039-sign-in-page-and-sessions.md)). `/api/auth/session` says whose it is; `/signout` ends it.
- **An API key:** `Authorization: Bearer cratarr_…`, made in Settings › Authentication (`/api/auth/keys`).
- **A signed link:** for players that can't send a header (Kodi's playlist, a group's sound).

Open to anyone: the sign-in page, `/api/health`, the proxy's check (`/api/auth/check`) and `/rest`. While sign-in isn't
required (Settings' switch), or before an install has its first account, every request passes. Failed sign-ins are counted
per client and per account over 15 minutes; past 10, more wait.

A change (any method but `GET`, `HEAD` and `OPTIONS`) whose `Origin` is another site's is refused (403), unless it carries a
key; `/rest` and a request with no `Origin` (an app, a script) are as before.

The home address proves it is this install (the Android app asks before it trusts plain http with its session): open,
on the home network only, `GET /api/health/proof?challenge=<32 to 128 hex digits>` answers `{ "proof": … }`, HMAC-SHA256
of the challenge under the key's text; `GET /api/home/key` gives that key (`{ "key": … }`) to a sign-in only. The proof
answers a peer on a local address that came straight: through a reverse proxy (any forwarding header, or a proxy named in
`CRATARR_PROXIES`) or from the internet it is 404, so a relay at the public address proves nothing.

## Answers and errors

- An answer is JSON.
- An error is an HTTP status with `{ "error": "<what went wrong>" }`.
- `503 Service Unavailable` with `Retry-After` means busy or still preparing: ask again after that many seconds
  ([SRV-3](spec/server.md#srv-3-busy-said-past-the-cap)).

## What the server can do

`GET /api/capabilities` answers the server's version and a list of names: what this build's code can do (the same on every
install of it), and what is set up and switched on here. Names only, present only when true: never a value, an address or a
key. A client asks once a load and shows what is listed, rather than comparing versions or trying a call for its 404
([decision 0085](../decisions/0085-offline-first.md)). It sits behind sign-in; the open `/api/health` says nothing of how an
install is set up.

## Events

The server tells clients what changed over Server-Sent Events: `/api/events` carries `state`, `jobs` and `changed`, each when it
changes; `/api/events/players` carries the players and their queues. Each keeps the connection alive every 15 seconds.

## Types

Answer types the page shares with the server are generated from the server's Rust types by
[ts-rs](https://github.com/Aleph-Alpha/ts-rs) by one step, `scripts/generated-types.sh`, into `web/src/lib/generated`; a test
run writes its exports to a scratch folder and leaves that one alone. A change to such a type changes the page's type in the same
commit: the server's tests fail where the committed type is not the one written afresh (`--check` names every such file), and the
page's type check fails where the two no longer agree.

## Planned: one typed contract

0.19 makes every route part of one typed contract: each route's request and answer types in one place, from which the page's
and the Android app's clients are generated, the players' own messages included, with an idempotency key on every command
([SRV-4](spec/server.md#srv-4-a-change-sent-again-is-made-once)). This page's route reference will be generated from that
contract, so it stays the code's own word ([plans](../plans.md), 0.19).
