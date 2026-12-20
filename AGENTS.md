# AGENTS.md - YARA

## Product and source boundaries

YARA is a superfast, lightweight Reticulum chat client built on the Rust
Reticulum/LXMF daemon and its MeshChat-compatible API. Keep it simple (KISS):
chat first, secondary features behind contextual entry points, no new
top-level screens without a clear need. Read README.md and docs/rust-poc.md
before changing its scope or launch behavior.

Read and apply [Frontend engineering principles](FRONTEND_ENGINEERING_PRINCIPLES.md)
before JavaScript/TypeScript UI design, implementation, refactoring, or review.
Its repository appendix gives the reviewed source boundaries and local checks.
Business/domain authority stays in the designated backend or native runtime;
stores, hooks, composables, and frontend services are not alternative owners.
This supplements the existing architecture, safety, toolchain, and workflow rules.

## Repository map

- `native/yara-rune/`: YARA 2, the native Rust client; `package.sh` builds its bundles.
- `src/frontend/`: Vue JavaScript web UI, built into `public/` and served by the daemon.
- `patches/`, `scripts/fabric-ref.sh`, `scripts/apply-fabric-patches.sh`: the
  Fabric (LXMF-rs) daemon build that YARA 2 bundles.
- `src/frontend/public/`: static assets, including vendored flasher dependencies.

Keep domain/protocol rules and authoritative message state in the selected
daemon. Views own presentation and draft interaction. Do not reimplement the
daemon in JavaScript stores/services or in the native client. Preserve
compatible REST/WebSocket semantics and explicit unsupported-capability states.
Retain upstream copyright and license notices in reused source.

## Safe work and Git

Inspect root, branch, status, relevant tests, and existing instructions first.
Use the canonical checkout and existing development branch (`main`). Preserve
staged, unstaged, untracked, and ignored user files. Stage only task-owned paths.
Do not create additional branches, worktrees, copied checkouts, or PRs unless
explicitly authorized. Do not stash, reset, force-push, delete data, or publish
releases as incidental work. Commit/push only when requested; a push is not a
release promotion. Resolve conflicts locally without discarding unrelated work.

## Local validation

Use the existing npm manifest and lockfile; inspect scripts before running them.
Reuse installed dependencies. Do not change the module format, introduce a new
package manager, or convert the app to TypeScript as incidental cleanup.

`npm run build-frontend` checks the web UI build; `npm run test:profile-icon`
and `npm run test:rnode-presets` are focused UI tests. `native/yara-rune` uses
`cargo test`. The manifest has no general UI lint/typecheck script. Use focused tests
and real affected UI flows when code changes. Claims about send/receive,
delivery, reconnect, or restart require a real compatible daemon test.

Documentation-only changes need document/link/diff checks, not an app build.
Report exact checks and limitations, commits/push status, and remaining local
changes. Never claim device, native, release, or runtime coverage from mock or
build-only evidence. Do not add optional features or broad refactors just to
apply the principles.
