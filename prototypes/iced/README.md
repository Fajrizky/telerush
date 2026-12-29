# TeleRush · Iced

Standalone macOS prototype, Iced 0.14 with the tiny-skia software renderer.
Build here with `cargo build --release --locked -j 2`. Launch the binary
directly for measurements:

```sh
./target/release/telerush-iced          # Chat 0, newest page
./target/release/telerush-iced --empty  # blank window, no fixture view
```

Both modes start at 1000 × 700 logical pixels. Scroll the sidebar to choose
one of 1,000 chats. Each has 100,000 synthetic messages. Scroll within a
page; Older and Newer change pages, Latest returns to the bottom. Pages
contain at most 256 rows including any local additions. The header shows
one-based positions; fixture IDs in the message text are zero-based.

Enter or Send appends plain text to the current chat in memory. Switching
chats clears unsent text. Sent text accumulates until exit. No account,
network, media loading, persistence or startup instrumentation.

Check from this directory:

```sh
cargo fmt --check && cargo test --locked && cargo build --release --locked -j 2
```
