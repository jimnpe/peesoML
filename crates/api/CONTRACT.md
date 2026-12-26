# `api` Crate Contract

An OpenAI-compatible HTTP API for the home network, so that chat apps such as LibreChat can use
peesoML as a model named `peeso`.

## Inputs
- A listening socket, whose address `home::listen` has checked.
- A `Peeso`: whose key a request came with, the answer, and what is found out after it.
- HTTP/1.1 requests: `GET /v1/models`, `GET /v1/models/peeso`, `POST /v1/chat/completions`, each
  with `Authorization: Bearer <key>`. At most 64 at a time, 16 KB of headers, 4 MB of body, 20
  seconds to send it.

## Outputs
- Replies in the OpenAI format: one JSON object, or with `"stream": true` server-sent events that
  end in `[DONE]`. The text is the answer as `chat` gives it. `sources` is an extra field, there
  when the answer has some. `usage` counts words.
- Errors in the OpenAI format: 400, 401, 404, 405, 408, 411, 413, 431, 500, 503.
- One line per request in the audit trail, before the reply: time (UTC), account, key id, route,
  status, milliseconds.
- While a backup is made (crate `maintenance`) those lines are held, and added after it.

## Rules
- Connections from outside loopback, private and link-local addresses are closed unread, and a
  public listen address is refused. No setting changes this.
- System messages, tools and sampling settings have no effect. Images, audio and files are
  refused, not ignored.
- A request whose last message asks for a title, tags or a summary of the conversation comes from
  the app, not from a person. It gets a fixed title, `Peeso` is not called, and the audit trail
  marks it.

## Forbidden Operations
- Writing a message, an answer, a key or an unknown path to a log or to disk.
- Answering without a valid key, or without a line in the audit trail.
- Changing an answer, or knowing anything of accounts, personal layers or knowledge images.
- Outgoing connections.
