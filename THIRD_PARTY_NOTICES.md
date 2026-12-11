# Third-party notices

## ROM

`rx` embeds the `rom` Rust library (version 0.6.2), Copyright © the ROM
contributors, licensed under the European Union Public Licence (EUPL) version
1.2. ROM is linked into the `rx` binary to render Nix internal-JSON build logs;
no external ROM executable is used.

- Source: <https://github.com/manic-systems/rom>
- Crate: <https://crates.io/crates/rom/0.6.2>
- License: [EUPL-1.2](LICENSE)

## signal-hook

`rx` uses `signal-hook` (version 0.4.6), Copyright © the signal-hook contributors,
licensed under either MIT or Apache-2.0, at the user's option. It handles
terminal Ctrl-C (`SIGINT`) so ROM's live graph can be retired without unsafe
signal handlers in `rx`.

- Source: <https://github.com/vorner/signal-hook>
- Crate: <https://crates.io/crates/signal-hook/0.4.6>
- License: MIT OR Apache-2.0

The complete source dependency graph and exact versions are recorded in
`Cargo.lock`. The corresponding upstream source is available from the links
above and the crates.io registry.
