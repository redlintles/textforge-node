# Compatibility and distribution matrix

| Component | Supported baseline | Evidence |
| --- | --- | --- |
| Binding | 0.3.0 (unreleased; 0.1.0 and 0.2.0 are published) | Local build and tests |
| Core | Published 0.5.0, revision 862fbeb582979d46665ecd23850113a211a7a111, unmodified | Hash manifest checked against the crates.io crate, independent public-Rust oracles |
| Node.js | 22 and 24 | CI matrix; local execution on 22.24.0 |
| N-API | Version 8 | Addon build configuration |
| Rust | Stable, edition 2024; dependencies locked | CI stable; local 1.100.1. The core declares 1.89; the adapter makes no lower MSRV claim |
| Linux x64, glibc 2.35+ | Supported CI target | Locally verified |
| Windows x64, MSVC | Supported CI target | Workflow configured; execution unverified in this checkout |
| macOS arm64 | Supported CI target | Workflow configured; execution unverified in this checkout |
| Bytecode / watchers / buffered | All enabled in production | Capability and native integration tests |
| `test_access` | Test oracles only | Production feature tree excludes it |
| ESM / CommonJS | Same named API, separate declarations | Runtime and installed consumer tests |
| Performance | Measured on Linux x64 only | [Benchmarks](benchmarks.md): `npm run benchmark` against the native core |

Other architectures, musl, other Node versions and alternative JavaScript
runtimes are unverified source-build possibilities, not supported binary targets.
No browser or asynchronous Node stream protocol is exposed. Synchronous stream
hooks cover the portable stream surface. No core functionality is intentionally
omitted; internal Rust trait objects are represented by owned descriptions.

`npm run build` creates an addon for the current platform. Addons cannot be reused
across operating systems, architectures or incompatible libc variants, so each is
its own package, listed in `scripts/platforms.mjs`:

| Package | Platform |
| --- | --- |
| `textforge-node` | JavaScript, types and documentation; pins the packages below in `optionalDependencies` |
| `textforge-node-linux-x64-gnu` | Linux x64, glibc 2.35 or later |
| `textforge-node-win32-x64-msvc` | Windows x64 |
| `textforge-node-darwin-arm64` | macOS arm64 |

npm installs only the package whose `os`, `cpu` and `libc` match. Packages have no
install scripts. `npm run package` builds and packs the main package and the one of
the current platform into `release/`; `npm pack` and `npm publish` refuse to run in
the checkout, whose files are not what is published.

`npm run test:distribution` runs `npm run package`, installs those exact tarballs in
a clean consumer directory containing spaces, runs the Node suites and actual
package-name imports/requires there, checks both `.mts` and `.cts` consumers, and
checks the error of a missing platform package. Runtime tests exchange plans and
compiled objects between module formats and export/import files.

`node scripts/check-distribution.mjs --source` first creates and extracts a source
archive outside this checkout, runs `npm ci` and `npm run package`
there (which must build the missing outputs), and validates the resulting installed
package. The source includes Rust, TypeScript, the bundled core, lockfiles, tests,
declarations and maintenance tools.
There is no dependency on the neighboring TextForge or Python repositories.

CI runs the installed-package checks on every configured OS/Node combination;
it also rebuilds a source archive on Linux Node 24. Remote CI status is not
claimed until that workflow has actually run. CI gathers the tested tarballs
of every platform in the `release` artifact; no npm/crates.io publication is
configured.

`vendor/CORE_REVISION` identifies the published 0.5.0 crate; source hashes pin
every bundled file to it. Binding 0.1.0 bundled core 0.2.0, binding 0.2.0
core 0.4.0 and binding 0.3.0 core 0.5.0; core 0.3.x was never bundled.
