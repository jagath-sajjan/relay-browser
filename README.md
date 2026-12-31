# RELAY

Record a frontend bug on localhost. Share a portable `.relay` file. Replay it on another local instance, one step at a time.

![RELAY replaying the delivery bug at 390 × 844. The timeline shows two completed clicks and the HTTP 503 check next.](docs/images/replay.png)

## Try it

Extract the archive and open RELAY.app, `./relay` or `relay.exe`. Linux needs GTK 3 and WebKitGTK 4.1. Windows needs WebView2 Evergreen. Builds require no account or Rust installation to run.

1. Choose **Open sample**. Select **Phone** in the viewport menu.
2. Press **Record**, **Express**, then **Calculate shipping**. Expect HTTP 503.
3. Press **Stop** and **Save**. Review the paths and names before sharing.
4. Relaunch, choose **Open sample**, then **Events** and **Import**. Review the file.
5. Choose **Replay**, **Use current**, then **Start replay**. Press **Next step** three times.

Use Cmd K on macOS or Ctrl K elsewhere for commands. Try `:open localhost:3000` and `:viewport 390x844`. Approve only your own local test app. Clicks can change data. Use unique IDs or `data-testid` on controls. Queries, fragments and typed values are omitted.

## Replay on another port

If your sample runs on port 4175, import the [sample session](fixtures/express.relay) and run `:replay 4175`. Review the actions and destination before choosing **Start replay**.

![Session preview showing the original app on port 4174, three recorded events and the new replay destination on port 4175.](docs/images/session-preview.png)

## Build

With Rust 1.92 or newer and native development libraries installed, run `cargo run --locked`. Use `cargo test --workspace` to test. See [contributing](CONTRIBUTING.md) and the [session format](docs/session.md).

MIT. IBM Plex Mono is licensed under the SIL OFL.
