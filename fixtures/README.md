# telerush-fixtures

Dependency-free stable Rust library. No random seed, clock, files, or stored
history. All coordinates are zero-based: `0 <= chat < 1000` and
`0 <= index < 100000`. Direct lookups panic on invalid coordinates.

## Porting contract

Use unpadded ASCII decimal numbers and exact UTF-8 strings in logical order.
`chat_title(chat)` returns `Chat ` followed by the chat number.
For `message(chat, index)`, select the zero-based entry of `BODIES` in
`src/lib.rs` at `(3 * chat + index) % 8`. Append one ASCII space, then
`(`, the chat number, `:`, the index, and `)`. Media markers are text only.

`window(chat, start, len)` returns an empty iterator for invalid chats or
`start >= 100000`. Otherwise, yield `min(len, 256, 100000 - start)` messages
in ascending order from `start`, formatting only consumed entries. No window
or history allocation is needed.

| Call | Result |
| --- | --- |
| `chat_title(0)` | `Chat 0` |
| `chat_title(999)` | `Chat 999` |
| `message(0, 0)` | `OK (0:0)` |
| `message(0, 2)` | `مرحبا بالعالم (0:2)` |
| `message(1, 0)` | `東京で会いましょう 🌸 (1:0)` |
| `message(999, 99999)` | `[photo] sunset.jpg (999:99999)` |

Verify from this directory: `cargo fmt --check && cargo test --locked`.
