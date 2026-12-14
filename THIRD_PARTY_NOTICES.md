# Third-party notices

## ROM

`rx` embeds the `rom` Rust library (version 0.6.2), Copyright © the ROM
contributors, licensed under the European Union Public Licence (EUPL) version
1.2. ROM is linked into the `rx` binary to render Nix internal-JSON build logs;
no external ROM executable is used.

- Source: <https://github.com/manic-systems/rom>
- Crate: <https://crates.io/crates/rom/0.6.2>
- License: EUPL-1.2

## dix

`rx` embeds the `dix` Rust library (version 3.0.0), Copyright © the dix
contributors, licensed under the GNU General Public License version 3. `dix`
turns two store-path snapshots into the closure diff that `--diff` shows; its
`store` feature reads the Nix store database through SQLite. Linking `dix` is
what makes `rx` itself GPL-3.0.

- Source: <https://github.com/manic-systems/dix>
- Crate: <https://crates.io/crates/dix/3.0.0>
- License: GPL-3.0-only (see [LICENSE](LICENSE))

## yansi

`rx` depends on `yansi` 1.0.1 (MIT OR Apache-2.0), the styling layer `dix`
renders through. `rx` sets its colour condition from the palette it already
computes, so a piped stdout stays plain.

- Source: <https://github.com/SergioBenitez/yansi>
- Crate: <https://crates.io/crates/yansi/1.0.1>

## SQLite

`dix` reaches the store database through `rusqlite`, which links SQLite
(public domain) from the system.

The complete source dependency graph and exact versions are recorded in
`Cargo.lock`. The corresponding upstream source is available from the links
above and the crates.io registry.
