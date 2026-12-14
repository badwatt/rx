# rx

**rx** — CLI mínimo para actualizar NixOS desde tu repo de dotfiles: `git pull`, `nix flake update`, stage de los cambios, `nixos-rebuild switch`, limpieza de generaciones y diff de closures. Dependencias Rust permitidas: `rom` (EUPL-1.2), integrada para monitorizar el rebuild sin binario externo, y `dix` (GPL-3.0-only), integrada para calcular el diff de closures; `yansi` solo para que dix respete la paleta. Pensado para un único usuario en su máquina.

> ⚠️ **Usa las skills de Rust: obligatorio, sin excepciones.** Antes de escribir, revisar, refactorizar o portar código, carga las skills de Rust disponibles (descúbrelas si hace falta). Si hay varias, aplica la que corresponda; si dudas, todas. Código que contradiga una skill de Rust está mal aunque compile.

## 0. Comunicación

- Conversación en español; código, commits, docs y comentarios en inglés.
- CAVEMAN MODE: frases cortas, sin relleno. Términos técnicos exactos; los bloques de código no se tocan.
- Antes de implementar: di los supuestos. Si hay dos lecturas, preséntalas. Si algo no cuadra, para y pregunta.

## 1. Datos del proyecto: se leen, no se escriben

| Dato | Dónde vive | Cómo se lee |
|---|---|---|
| Nombre | `[package] name` (`rx`) · en workspace, el del crate del binario | `env!("CARGO_PKG_NAME")` |
| Versión | `[package] version`, CalVer `YY.MM.N` · en workspace, `[workspace.package] version` + `version.workspace = true` | `env!("CARGO_PKG_VERSION")` |
| Edición | `[package] edition` (`2024`) | `Cargo.toml`, y el CI lo compila |
| MSRV | `rust-toolchain.toml` (1.100, pineado) | el devShell del flake |
| Tipo | binario (`src/main.rs`, todo `pub(crate)`); sin deps de framework | lo que exista en el repo |
| Entorno | `flake.nix` · `mise.toml` · `devcontainer.json` | el primero que exista (rx: `flake.nix`) |
| Cobertura mínima | `.github/workflows/ci.yml` | **100** regiones/funciones/líneas |

- No hay campo `rust-version`: el toolchain pineado **es** el soportado; no se declara un MSRV sin verificar.
- ⛔ Archivo `VERSION`, literales repetidos (README, rustdoc, `--version`, títulos) y tags escritos a mano.
- ⛔ Copiar aquí o en el README la edición, el MSRV o la lista de herramientas: se leen del repo.
- El workflow de release lee `[package] version` con un `awk` anclado a la tabla (`rx` no es workspace). Si algún día hay workspace (`version.workspace = true`), pasa a `cargo metadata --no-deps --format-version 1` / `cargo pkgid`. ⛔ Regex sobre el TOML que asuma `version = "..."` en cualquier sitio.
- El tag `v<version>` es **consecuencia** de la versión, nunca su causa.
- `name`, `version`, `edition` y `rust-version` se consultan con el usuario.

## 2. Arquitectura

- **Hexagonal** — dominio puro en el centro; `std::process`, `git`/`nix` solo en adaptadores. El dominio no conoce la herramienta.
- **Feature-first / vertical slicing** — cada feature es una carpeta autocontenida con `application`, `ports`, `adapters` y tests.
- **Screaming architecture** — los directorios dicen *qué hace* el sistema, no *qué herramienta usa*.
- **Clean code** — funciones cortas, un nivel de abstracción por función, nombres que no necesiten comentario.
- Dependencias hacia dentro: `adapters → ports → domain`. Nunca al revés.

```
src/main.rs                composición: parse → adaptadores → workflow
src/domain/                kernel puro: config.rs, error.rs, step.rs
src/terminal/              ansi.rs (palette), osc.rs (7501), progress.rs (9;4)
src/test_support.rs        test doubles and failing writers (cfg(test))
src/infra/                 command.rs (seam), process.rs, dry_run.rs, exit.rs
src/system_update/         feature
├── application/           run, elevated + steps/{pull,flake,stage,rebuild,cleanup,diff}.rs
├── ports/                 repo.rs · nix.rs · user_io.rs (traits)
└── adapters/              git.rs · nix/{mod,argv}.rs · terminal.rs
src/cli/                   parse, defaults, hostname, completions, help, entry
tests/integration.rs       binario real, sin efectos
```

### Invariantes de rx

- Puertos **semánticos** (`Repo`, `Nix`, `UserIo`); los adaptadores son dueños del argv. `CommandRunner` **no** es un puerto: es un seam interno de adaptador para que `--dry-run` decore una sola implementación.
- Composición en `main`; `cli` solo parsea (`Intent`) y nunca importa adaptadores del feature.
- **Un solo canal de salida**: todo lo del usuario va por `UserIo`; los errores de parseo y el único error de nivel superior van a **stderr**.
- `COLOR=true|false` (o `--color=true|false`, que gana) fuerzan color/plano en ambos streams; sin ellos, `is_terminal()` decide por stream. `NO_COLOR` ya no se lee.
- **Exit codes**: `2` args/config inválidos, `141` (128 + SIGPIPE) al cerrar stdout, `128 + N` si el hijo muere por señal, si no `1`.
- **Error enum**: una variante por modo de fallo — `Io`, `GitPullFailed`, `GitStatusFailed`, `NotAGitRepo`, `FlakeUpdateFailed`, `RebuildFailed`, `PasswordFailed`, `HostnameUnknown`, `CleanupFailed`, `GitAddFailed`, `DiffFailed`, `InvalidArgs`, `InvalidConfig`.
- **Sin shell**: todo comando externo por argv. El filtrado del diff se hace en Rust.
- **Fail-fast**: cada paso comprueba el exit status; un fallo aborta antes del siguiente, así el cleanup nunca corre tras un rebuild fallido.
- **Rebuild con ROM**: la biblioteca `rom` parsea `internal-json` desde stderr de `nixos-rebuild`; stdin/stdout del hijo se heredan, así el prompt de sudo sigue funcionando y el exit que cuenta es el del rebuild. El historial y `NH_ROM_LOG` siguen el contrato de `nh` 4.5.2; Ctrl-C conserva la acción por defecto del grupo foreground y un error de monitor termina al hijo. `--rom=false` desactiva el monitor; no se ejecuta un binario ROM externo.
- **Rebuild probado por capacidad**: probe `nixos-rebuild --elevate=none list-generations`; exit 0 → `-ng` (`--elevate=sudo --no-reexec`), otro → clásico (`sudo … --fast`). Ambos evitan el re-exec.
- **Config validada** (`Config::validate` → exit 2): repo vacío, hostname explícitamente vacío, `keep == 0`, `jobs`/`cores == 0`. Un hostname no detectado (`None`) es válido aquí; el workflow lo convierte en `HostnameUnknown` antes de cualquier efecto.
- **Declinar / EOF**: declinar el prompt imprime `Aborted.` y sale 0; un stdin cerrado **nunca** es un sí. Declinar el staging aborta antes del rebuild.
- **Selección de pasos**: `--only pull,flake,stage,rebuild,cleanup,diff`; la lista gana sobre `--update`/`--diff`. Las flags largas aceptan `--flag=value`.
- **Update command**: `--update-command` sustituye `nix flake update`; se ejecuta con cwd = repo, argv partido por whitespace (sin shell, comillas literales) e implica `--update` en el pipeline por defecto (`--only` sigue mandando).
- **Una sola voz de error**: `UserIo` no tiene `error()`; solo `main` reporta.
- **Git no interactivo**: `git pull --ff-only` con `GIT_TERMINAL_PROMPT=0`, así una rama divergida o sin credenciales falla en vez de colgarse.
- **Raíz del repo obligatoria**: `git rev-parse --show-prefix` vacío; un subdirectorio de otro repo se rechaza.
- **Hostname**: `/proc/sys/kernel/hostname` → `$HOSTNAME` → `hostname` (cada fuente se recorta; una vacía pasa a la siguiente).
- **Sudo**: `sudo -n true` (probe silencioso) y `sudo -v` (prompt) antes del comando elevado, nunca en `--dry-run`; un hilo detached renueva el ticket con `sudo -n -v` cada 60 s para que un build largo no vuelva a preguntar sin anunciarlo.
- **OSC 7501 + 9;4**: `UserIo::progress` reporta `working`, `blocked:kind=permission|auth`, `done`, `error` y `idle` (abortar o declinar no finge un `done`) solo en TTY (nunca con `TERM=dumb` ni en `--dry-run`); `msg` sanea caracteres de control (el terminal descartaría el report entero) y se capa a 512 bytes; se valida la config antes de reportar y tras cada prompt se vuelve a `working`, o el tab sin foco se queda en "needs attention". El mismo estado mueve una barra **OSC 9;4** con el state 3 (indeterminate) re-emitido cada 100 ms en un hilo: el terminal dibuja su pulse y así no lo da por viejo ni se queda quieto; `9;4;0;0` en cuanto hace falta el usuario (prompt, sudo) o al acabar, así que el loading desaparece, nunca se congela; el hilo se despierta con unpark y se une en `hide`.
- **Completions**: `--completions bash|zsh|fish` imprime scripts estáticos; un test garantiza que mencionan el binario y las flags compartidas. `rx.1` es la página de manual.
- **Dry-run honesto**: `DryRunRunner` delega `probe` al runner real (silencioso), así el preview muestra el flavor realmente instalado; el resto no se ejecuta y sudo no se toca.
- **Cleanup**: `nix-env --delete-generations +N` y luego `nix store gc` (sin `-d`, para respetar `--keep N`).

## 3. Reglas

| ⛔ Nunca | ✅ En su lugar |
|---|---|
| `unsafe`, punteros raw, `transmute`, `mem::forget`, `ManuallyDrop`, `MaybeUninit`, `Box::leak` | Cero tolerancia, sin excepciones |
| `Rc`/`RefCell` fuera de tests | Préstamos o propiedad única; tests pueden usar `Rc` para registrar llamadas |
| `Arc` por reflejo · `clone()` para calmar al borrow checker | Préstamos (`&T`, `&str`, `&[T]`), mover valores, `Box<T>` si el dueño es único |
| `String` donde basta `&str` · `Cow` sin necesidad | Préstamo por defecto; `Cow<'_, str>` solo si el ownership es condicional |
| Struct con más de 5 parámetros o campos públicos por comodidad | Struct de config o builder, campos privados con accesores. Un record de datos (`Config`) o un fake de test sin invariantes no cuenta |
| `.unwrap()` en cualquier sitio · `.expect()` en producción | `?`, `match` o fallback explícito. `.expect("motivo")` solo si el fallo es **imposible por construcción** (p. ej. `write!` a un `String`), y el motivo lo dice |
| Tragarse un error (`let _ =`, `ok()`) · `panic!` para flujo esperado | `Result`; `Display`/`Error` a mano para errores propios; no añadir `thiserror`. `let _ =` solo en best-effort **documentado**: mensaje final cuando el workflow ya termina, eco de `--dry-run`, `JoinHandle` del keepalive |
| `pub` en un binario | `pub(crate)` |
| Mensajes que filtran secretos | Qué falló y con qué input, sin datos sensibles |
| Secretos, tokens o PII en el código o en los logs | Fuera de git y nunca en un log; rx no maneja secretos hoy |
| Estado global mutado en tests (`set_var`, env, CWD) · fixtures sin mensaje | Configuración inyectada (`&dyn` ports, parámetros) y `.expect("contexto")` |
| Helpers de test que ignoran un `Result` | Que el test falle |
| Valores hardcodeados (URLs, timeouts, colores) | Constantes, configuración o `Palette`; los textos de UI viven en el step que los imprime |
| Nombre o versión a mano | `env!("CARGO_PKG_NAME")`, `env!("CARGO_PKG_VERSION")` |
| `_` como catch-all en un `match` sobre un enum propio | Brazos exhaustivos: una variante nueva debe romper la compilación |
| `println!`/`dbg!` en el código entregado | La salida del usuario va por `UserIo`/`ansi`; el diagnóstico por el único error de nivel superior (sin instrumentación `tracing` en rx) |
| Dependencias injustificadas · inputs de flake que sobran | Cero deps salvo justificación fuerte; cada input justifica su mantenimiento |
| Dependencias desactualizadas · pins exactos sin motivo | Usar siempre el release estable más nuevo compatible con el toolchain, semver, plataforma/features y cooldown de 7 días; verificar al añadir/actualizar (`cargo info`/`cargo search`), actualizar `Cargo.lock` y revisar el diff. Exact pins (`=...`) solo con justificación técnica documentada. |
| `cargo install`, `nix profile install`, `nix-env -i`, paquetes del sistema | Toda herramienta se declara en `flake.nix` |
| `--impure`, `builtins.getEnv`, rutas absolutas del host | El resultado depende solo del flake |
| Optimizar «por si acaso» · afinar el benchmark para cumplir el requisito | Benchmark o perfil primero, y medición honesta |
| Lógica repetida ×2 | Extraer a función, tipo o módulo |
| Código muerto o comentado · `#[allow]` sin motivo | Borrar; `#[expect(clippy::lint, reason = "…")]` en el ítem |
| Warnings de `fmt`/`clippy`/`doc` · `#![deny(warnings)]` en el código | Cero: `-D warnings` en el CI |
| API pública sin documentar | rustdoc en lo no obvio y `# Errors` si devuelve `Result` (rx no expone API pública: todo es `pub(crate)`) |

- `String::from_utf8_lossy(&buf)`, `.is_ok()`/`.is_err()`/`.is_some()`, `.expect_err("contexto")`, `assert_ne!(x, "")` (clippy rechaza `assert!(!x.is_empty())`).
- `impl Display`/`Error` manuales con `source()`: cero dependencias.
- Preferir `&mut dyn Write` a `<W: Write>`: las monomorphizaciones dejan regiones sin cubrir.
- `[lints]` del crate: `unsafe_code = "forbid"` y `clippy::unwrap_used = "deny"`; el compilador hace cumplir dos reglas de la tabla, sin `#[allow]`.
- rx es **síncrono y mono-hilo**: `async`, `spawn_blocking`, `Arc` compartido y `Send + Sync` no aplican.

## 4. Entorno Nix

- `flake.nix` es el **único** sitio donde se declaran herramientas (toolchain de Rust, `clippy`, `rustfmt`, `cargo-llvm-cov`, LLVM).
- `devShells.default` lleva las herramientas de desarrollo (y exporta `LLVM_COV`/`LLVM_PROFDATA`); `packages.default`/`packages.rx` construyen el binario con `meta.mainProgram = "rx"`. Sin duplicar dependencias entre ambos.
- La versión de Rust sale de `rust-toolchain.toml` vía `rust-overlay` (`rust-bin.fromRustupToolchainFile`), para el shell **y** para el paquete; nixpkgs va por detrás de un release estable.
- Salidas que deben seguir funcionando: `nix build`, `nix develop`, `nix flake check`, y los cross builds en `legacyPackages.<system>.cross.<target>`.
- `checks.<system>.default` refleja el paquete, así `nix flake check` construye algo real (no re-declara fmt/clippy/test: eso lo corre el CI).
- El paquete instala `rx.1` y las completions generadas por el propio binario, así no divergen del parser; `rom` va enlazada en el binario. `LICENSE` y `Cargo.toml` reflejan GPL-3.0-only: es la licencia de `dix`, que se enlaza en el binario; `rom` sigue siendo EUPL-1.2 y se conserva su aviso.
- Uso diario: `nix develop` (o `direnv` + `use flake`). Un comando suelto: `nix develop -c <cmd>`.
- `flake.lock` se commitea. Actualizar es una decisión explícita (`nix flake update`) revisando el diff de inputs.
- La versión de Rust la fija `rust-toolchain.toml` dentro del shell; ⛔ `rustup default` global.
- El shell exporta `LLVM_COV`/`LLVM_PROFDATA` desde el componente `llvm-tools` del propio toolchain, así que casan siempre con `rustc` (un LLVM más viejo no puede leer el raw profile).
- `.cargo/config.toml` fija un **cooldown de dependencias** (`[registry] global-min-publish-age = "7 days"`, Cargo 1.100): conserva el cooldown de ROM y sus dependencias transitivas.

## 5. TDD y cobertura

Cada cambio empieza con un test en **rojo**, cada commit lleva sus tests, y nunca se avanza de feature con tests rojos.

```
1. RED      → el test falla por la razón correcta
2. GREEN    → mínimo código para que pase
3. REFACTOR → limpiar; los tests siguen verdes
```

```rust
#[test]
fn validate_rejects_empty_repo() {
    let config = Config { repo: String::new(), ..sample() };
    assert_eq!(
        config.validate().expect_err("empty repo").to_string(),
        "repo path cannot be empty"
    );
}
```

- **Cobertura 100 estricta** — toda línea y rama nueva o modificada (diff) y el total: el CI exige 100 en ambos, no hay margen del 90 %. Regiones, funciones y líneas. Comando único:
  `cargo llvm-cov --all-targets --no-default-ignore-filename-regex`
  (sin la flag, cargo-llvm-cov ignora `tests.rs`/`tests/` y el código de test no cuenta).
- **Los tests cuentan**: no se excluyen. `#[coverage(off)]` no está disponible (toolchain pineado, sin nightly) y sería el último recurso.
- Preferir **arreglos estructurales** a excluir ramas: extraer funciones, mover el `?`. Una closure se instrumenta por sitio de expresión: comparte una `fn` nombrada para que sus ramas se fusionen entre tests.
- Cada `?` crea una rama: ambos caminos (Ok, Err) los ejercita algún test.
- Sin `#[should_panic]` (deja sin cubrir el retorno normal); si hace falta el camino de pánico, `std::panic::catch_unwind` en un test normal.
- Un test: `<verbo>_<sujeto>_<escenario>_<resultado>()`, un concepto y un `assert` cuando se pueda, estructura Arrange-Act-Assert, determinista (sin red, sin sleeps, sin timestamps reales). Junto al módulo (`#[cfg(test)] mod tests` o `tests.rs` hermano) o en `tests/integration.rs` para el binario.
- Los helpers de test (p. ej. `ok_ui`) cubren sus dos ramas y fallan con mensaje.
- **Integración sin efectos**: nunca el workflow real. `--dry-run -y`, declinar por stdin (`n`), o un `--repo` inexistente. Pasa `--hostname` explícito cuando el test llegue al rebuild (el sandbox de Nix no tiene `hostname`).
- Sin tests de relleno ni overrides de `assert!`/`assert_eq!` para inflar cobertura. Lo no testeable se justifica: `// No test: <motivo>. Cubierto por <integración | manual | N/A>`.

| Testeable ✅ | No testeable ⛔ → aislar en un adaptador fino y cubrir con integración |
|---|---|
| Funciones puras, argv builders, parseo, `Display` | TTY real, prompt de sudo, `nixos-rebuild` de verdad |
| Puertos con fakes, `UserIo`, `CommandRunner` con stub | UI generada por macro, WASM y APIs de plataforma |

## 6. Inyección de dependencias

Todo servicio con efectos (I/O, procesos, tiempo, red) expone un trait; la capa de aplicación depende del trait, nunca de la implementación. `rx` es síncrono y de un solo hilo: **no** hay `async`, `Arc` ni `tokio`.

```rust
pub(crate) trait Nix {
    fn rebuild(&self, repo: &str, hostname: &str, options: BuildOptions) -> Result<(), Error>;
    fn password_pending(&self) -> Result<bool, Error>;
    fn refresh_credentials(&self) -> Result<(), Error>;
    // …
}

pub(crate) struct NixCli<'a> { runner: &'a dyn CommandRunner }

impl Nix for NixCli<'_> {
    fn rebuild(&self, repo: &str, hostname: &str, options: BuildOptions) -> Result<(), Error> {
        let status = self.runner.run(&cmd_rebuild(repo, hostname, options))?;
        ensure_success(status, Error::RebuildFailed)
    }
    // …
}
```

- El caso de uso recibe `&dyn Repo`, `&dyn Nix`, `&dyn UserIo`; `main` elige los adaptadores (proceso o dry-run).
- Los fakes viven en `src/system_update/application/tests.rs` (`MockRepo`, `MockNix`, `MockUi`) y se configuran **por constructor** (`Box<dyn Fn …>`), nunca mutando estado global ni env.
- Los fakes por defecto son funciones nombradas (`ok_str`, `no_password_pending`), para que sus ramas se fusionen entre tests.
- `CommandRunner` se decora (`ProcessRunner` → `DryRunRunner`) en la composición, no se convierte en puerto.

## 7. Calidad y cierre

Antes de cada commit, dentro del devShell (`nix develop`):

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo doc --no-deps --document-private-items   # sin warnings
cargo llvm-cov --all-targets --no-default-ignore-filename-regex
```

- `nix flake check` debe pasar (evalúa el paquete y el man page).
- Un `RUSTC_WRAPPER` de caché (kache y similares) puede mezclar artefactos de compilaciones distintas: si coverage sale raro, `RUSTC_WRAPPER= cargo llvm-cov …` o borra `target/`.
- Un workflow modificado se valida con `actionlint` (devShell) antes del push; para ejecutarlo entero hace falta `act` y Docker.
- CI (`.github/workflows/ci.yml`): `fmt`, `clippy -D warnings`, `test`, `doc` con `RUSTDOCFLAGS=-D warnings` y `coverage` con `--fail-under-lines/functions/regions 100`. Se queda en verde siempre.

**Terminado** cuando: hay un test que falla sin el cambio y pasa con él · cobertura 100 sin bajar · los comandos de arriba y `nix flake check` en verde · el código respeta las skills de Rust aplicables · no hay `unwrap`, `clone` ni dependencia nuevos sin justificar · README/rustdoc actualizados si cambió el comportamiento público · si cambió `version`, las notas del release las genera el workflow (no hay `CHANGELOG.md`).

## 8. Release y versionado

Un release se dispara por el **cambio de `version` en `Cargo.toml`**, nunca por un archivo aparte ni un tag manual.

- **CalVer `YY.MM.N`** (el esquema de memos, p. ej. `26.11.1`): año y mes del release más un contador para releases del mismo mes. No SemVer: `rx` no tiene API de librería cuyos breaks pueda anunciar. ⛔ Sufijo de letra (`26.11.0a`): semver lo lee como pre-release y ordena *antes*.
- `[package] version` es la **única fuente de verdad**: el binario la embebe con `env!("CARGO_PKG_VERSION")`, `flake.nix` la lee con `builtins.fromTOML`, y el workflow la parsea de la tabla `[package]`.
- Workflow (`.github/workflows/release.yml`):
  - Detecta la versión; si el tag `v<version>` ya existe → no-op en verde. **Idempotente**: re-ejecutar no duplica tags ni releases.
  - `workflow_dispatch` siempre construye la matriz; solo publica con `publish` y sin tag.
  - Matriz: `x86_64-unknown-linux-musl` (testeado y compilado nativo), `aarch64-unknown-linux-musl` (cross), `aarch64-apple-darwin` y `x86_64-apple-darwin` (runners macOS, sin firmar). Artefactos por target, `SHA256SUMS`, release en un job aparte.
  - Verifica antes de publicar (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all-targets --locked`), construye, empaqueta `rx-v<version>-<target>.tar.gz` y publica.
  - Notas: **changelog categorizado**, no `--generate-notes`. `release-changelog-builder-action` en modo `COMMIT` agrupa los subjects convencionales entre el tag anterior y el release (breaking, feat, fix, perf, refactor, test, docs, style, build, ci, chore, revert). `git describe --tags --abbrev=0 HEAD^` fija el límite inferior; `toTag` es el SHA del commit del release porque el tag aún no existe, y el step de publish recorta las líneas en blanco que deja la plantilla y añade el link de diff tag-a-tag.
  - Cada `label_extractor` debe consumir el subject **entero** (`…:([\s\S]*)`): la acción *reemplaza* el match por el target, así que un patrón de solo prefijo produce un label basura y nada se categoriza. Un tipo de commit nuevo necesita su `categories`, o sus entradas van a uncategorized.
  - Sin cache de CI a propósito: cero dependencias y jobs de menos de un minuto; una cache añadiría una acción de terceros sin ganancia medible.
  - CI pinea rust 1.100 (`dtolnay/rust-toolchain@1.100`); mantenlo en sync con `rust-toolchain.toml`.
- ⛔ Bump desde el CI o commit de vuelta al repo · ⛔ tag a mano antes de que la versión esté en `Cargo.toml`.

**Commits**: `type(scope): description` (`feat`, `fix`, `test`, `refactor`, `docs`, `chore`, `perf`, `ci`, `build`, `style`, `revert`), en imperativo, un cambio coherente con sus tests, generado desde `git diff --cached`. **Preguntar siempre** antes de `git push`, antes de operaciones destructivas (purge, delete, force-push, rebase) y antes de tocar `name`/`version`. Nunca push sin permiso explícito.
