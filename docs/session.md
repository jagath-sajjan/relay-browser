# RELAY session v1

A .relay file is a UTF8 JSON object. See [the sample](../fixtures/express.relay). Portable parsing and validation live in `relay::session::Session`. Files are limited to 1 MiB. Unknown fields, enum values and versions are rejected.

| Field | Meaning |
| --- | --- |
| version | Integer 1 |
| origin | Canonical HTTP or HTTPS origin on localhost, 127.0.0.1 or [::1] |
| initial_page | Absolute path on that origin |
| viewport | CSS pixel width from 160 to 4096 and height from 120 to 4096 |
| engine | webkit or webview2, for compatibility information |
| events | At most 1024 ordered objects containing at_ms and event |

Array order breaks ties. Times are nondecreasing integer milliseconds from capture start, up to 86400000. Timing is informational. Each event has a kind.

* `click` stores a target with tag, by and value. Only id, data-relay, data-test or data-testid are allowed. Null indicates no safe, unique target.
* `navigate` stores page and via. Open, back, forward, reload and observed are lowercase. Observed navigation is a page outcome.
* `failure` stores source (fetch or xhr), status (400 through 599, or 0 for a network error), optional path and optional link. A link references a prior click by its event number starting at 1. Dispatch means a request began during that click. Recent means it followed within 1500 ms. Neither proves causality.

Paths are limited to 512 bytes, with UTF8 percent encoding, no query, fragment, credentials, traversal or encoded separators. Identifiers are restricted to 48 ASCII letters, digits and underscores or hyphens, starting with a letter. Privacy filters reject risky names and long opaque segments. No page text, form values, cookies, request headers or bodies are part of this format.

Review paths and identifiers before sharing. Short private business identifiers can resemble ordinary names. Use `data-relay-ignore` on sensitive controls. Treat imported actions as untrusted. Import never opens the recorded page. Approve replay only against an authorized local test instance.
