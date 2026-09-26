# Slepau Coding Style Guide

> **Slepau** (meaning "atoms" in Lojban) is a modular microservices architecture. This document captures the hand-programmed coding style throughout the project for LLM consumption and consistency.

> The code excerpts below are illustrations of *shape*, lifted when auth
> still had sites and every service kept a `db.json` savefile as its truth.
> The sites are gone and the spine head is the truth now — the savefile
> survives as a rung of the boot ladder (`docs/persistence.md`) — and auth,
> chunk, kurji and zarci persist through `common::spine`
> (`docs/persistence.md`). The patterns (View/Set/Data, `LockedAtomic`,
> `lazy_static` config, handler ordering, serde rules) still hold; read
> the crate for today's names.

---

## Table of Contents

1. [Project Philosophy](#project-philosophy)
2. [Rust Backend Style](#rust-backend-style)
3. [Frontend Style (Svelte/JS/TS)](#frontend-style)
4. [Shared Patterns](#shared-patterns)
5. [Configuration & Build](#configuration--build)
6. [Naming Conventions Summary](#naming-conventions-summary)

---

## Project Philosophy

### Core Principles

- **Self-contained services**: Each slepau is an independent microservice with minimal external dependencies
- **Minimalist design**: Prefer lean code over feature-heavy abstractions
- **Shared utilities**: Common patterns extracted to `common/` crate and `web/common/`
- **Human-readable IDs**: Proquint encoding for all IDs (e.g., `babab_dabab`)
- **PASETO over JWT**: Secure token handling with PASETO v4
- **Time-series logging**: All activity tracked via Sonnerie DB in vreji

### Architecture

```
┌─────────────┐
│   Nginx     │  (Reverse Proxy)
└──────┬──────┘
       │
┌──────┼──────────────────────────┐
│      │                          │
│  ┌───▼───┐   ┌─────────────┐   │
│  │ Auth  │◄──┤   Services  │   │
│  │(PASETO)│   │ chunk/kurji │   │
│  └───┬───┘   │ samn/zarci  │   │
│      │       └──────┬──────┘   │
│  ┌───▼───┐          │          │
│  │ Vreji │◄─────────┘          │
│  │(Logs) │                     │
│  └───────┘                     │
└────────────────────────────────┘
```

---

## Rust Backend Style

### Module Organization

**Feature-based structure** with CRUD operations split into separate files:

```
service/src/
├── main.rs          # Entry point, server setup, routes
├── lib.rs           # Public API exports
├── ends/            # HTTP endpoint handlers
│   ├── mod.rs       # Main routes
│   └── admin.rs     # Admin-specific routes
├── db/              # Database layer (split by operation)
│   ├── mod.rs       # Core struct + complex operations
│   ├── data.rs      # Serialization types
│   ├── new.rs       # Create operations
│   ├── get.rs       # Read operations
│   ├── modify.rs    # Update operations
│   ├── delete.rs    # Delete operations
│   └── tests.rs     # Unit tests
└── validate/        # Authentication/authorization
    ├── mod.rs       # Token validation middleware
    └── flow.rs      # Authorization middleware
```

### Import Organization

Group imports in this order (`rustfmt.toml`'s `group_imports =
"StdExternalCrate"`):

```rust
// 1. Standard library
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, RwLock},
};

// 2. External crates (alphabetically)
use axum::{...};
use common::{...};
use hyper::StatusCode;
use log::{error, info};
use serde::{Deserialize, Serialize};

// 3. The crate's own
use auth::validate::KPR;

// 4. Local modules
mod db;
mod ends;
```

### View/Set/Data Pattern

Use distinct types for different API boundaries:

```rust
// Internal storage type
#[derive(Clone, Debug)]
pub struct User {
    pub user: String,
    pub pass_hash: String,
    pub active: bool,
    pub claims: BTreeMap<String, Value>,
}

// Serialization/persistence type
#[derive(Serialize, Deserialize)]
pub struct UserData {
    pub user: String,
    pub pass_hash: String,
    pub active: bool,
    pub claims: BTreeMap<String, Value>,
}

// JSON response type (read)
#[derive(Serialize)]
pub struct UserView {
    pub user: String,
    pub active: bool,
    pub claims: BTreeMap<String, Value>,
}

// JSON request type (write)
#[derive(Deserialize)]
pub struct UserSet {
    pub active: bool,
    pub claims: BTreeMap<String, Value>,
}

impl From<&User> for UserView { ... }
```

### Error Handling

**Centralized error enum** with `IntoResponse` implementation:

```rust
#[derive(Debug, PartialEq, Serialize, Eq, Clone)]
pub enum DbError {
    UserTaken,
    AuthError,
    InvalidHost,
    InvalidSite(&'static str),
    InvalidUsername(&'static str),
    InvalidPassword(&'static str),
    InvalidChunk(&'static str),
    Custom(String),
    NotFound,
}

impl IntoResponse for DbError {
    fn into_response(self) -> axum::response::Response {
        (
            match self {
                DbError::Custom(_) => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::FORBIDDEN,
            },
            match self {
                DbError::Custom(v) => v,
                v => serde_json::to_string(&v).unwrap(),
            },
        ).into_response()
    }
}
```

**Error patterns used:**

```rust
// ok_or for Option -> Result
let site = self.sites.get(&site).ok_or(DbError::InvalidSite("No site found."))?;

// inspect_err for logging without consuming
.inspect_err(|err| {
    error!("Failed login: {:?}", &err);
    log_ip_user("auth_login_error", ip.0, &user);
})

// From trait for ergonomic conversion
impl From<&str> for DbError {
    fn from(value: &str) -> Self { Self::Custom(value.into()) }
}
```

### Thread-Safe State

**Type aliases for readability:**

```rust
pub type LockedAtomic<T> = Arc<RwLock<T>>;
pub type LockedWeak<T> = Weak<RwLock<T>>;
```

**Access pattern:**

```rust
// Read lock
let db = db.read().unwrap();

// Write lock
let mut db = db.write().unwrap();

// Weak references for relationships (prevents cycles)
pub struct Admin {
    pub user: User,
    pub sites: Vec<LockedWeak<Site>>,  // Weak refs to owned sites
}
```

### Axum Handler Pattern

**Consistent extractor ordering:**

```rust
pub async fn login(
    TypedHeader(host): TypedHeader<headers::Host>,  // Headers first
    Query(query): Query<LoginQuery>,                 // Query params
    Extension(db): Extension<LockedAtomic<DBAuth>>, // Shared state
    ip: ClientIp,                                    // Client info
    Json(body): Json<AuthBody>,                      // Body last
) -> Result<impl IntoResponse, DbError> {
    // Handler logic
    Ok(Json(response))
}
```

**Route organization:**

```rust
let app = Router::new()
    // User routes
    .route("/login", post(login))
    .route("/register", post(register))
    .route("/user", get(get_user).patch(patch_user))
    // Admin routes (with middleware)
    .nest("/admin", Router::new()
        .route("/sites", get(get_sites).post(post_site))
        .route("/sites/:id", put(put_site).delete(delete_site))
        .layer(axum::middleware::from_fn(only_admins))
    )
    // Global middleware (applied bottom-up)
    .layer(axum::middleware::from_fn(authenticate))
    .layer(TimeoutLayer::new(Duration::from_secs(30)))
    .layer(ConcurrencyLimitLayer::new(100));
```

### Configuration with lazy_static

```rust
lazy_static! {
    pub static ref DB_PATH: String = 
        env::var("DB_PATH").unwrap_or_else(|_| "db.json".into());
    pub static ref SOCKET: SocketAddr = 
        SocketAddr::from_str(
            env::var("SOCKET").unwrap_or_else(|_| "0.0.0.0:4000".into()).as_str()
        ).expect("Socket address to be valid");
    pub static ref URL: String = 
        env::var("URL").unwrap_or_else(|_| "http://localhost:4000".into());
    pub static ref SECURE: bool = URL.starts_with("https");
}

// Compile-time regex from build environment
lazy_static! {
    pub static ref REGEX_USERNAME: Regex = Regex::new(env!("REGEX_USERNAME")).unwrap();
}
```

### Service Initialization Pattern

Every service follows this structure:

```rust
#[tokio::main]
async fn main() {
    // 1. Initialize logging
    let env = Env::default()
        .filter_or("LOG_LEVEL", "info")
        .write_style_or("LOG_STYLE", "auto");
    env_logger::init_from_env(env);
    
    // 2. Print service personality
    print!("\
Hi, I'm [Service Name]!\n\
[Description]\n\n\
I'm a rusty HTTP slepau\n\
that aims to be self contained.\n\n");

    // 3. Initialize cryptographic keys
    lazy_static::initialize(&KPR);
    
    // 4. Initialize cache and database
    let cache: LockedAtomic<Cache> = Arc::new(RwLock::new(init_cache()));
    let db: LockedAtomic<DB> = Arc::new(RwLock::new(init_db()));
    
    // 5. Create shutdown channel
    let (shutdown_tx, shutdown_rx) = watch::channel(());
    
    // 6. Build router with middleware
    let app = Router::new()
        // ... routes ...
        .layer(Extension(db.clone()))
        .layer(Extension(cache.clone()));
    
    // 7. Spawn background services
    let backup = tokio::spawn(backup_service(db.clone(), cache.clone(), shutdown_rx.clone()));
    
    // 8. Start server with graceful shutdown
    let server = axum::Server::bind(&SOCKET)
        .serve(app.into_make_service())
        .with_graceful_shutdown(async { wait_terminate().await });
    
    info!("Listening on '{}'.", SOCKET.to_string());
    
    if let Err(err) = server.await {
        error!("Server error: {err}");
    }
    
    // 9. Send shutdown signal and wait
    shutdown_tx.send(()).ok();
    backup.await.ok();
    
    // 10. Save state
    save_db(&db, true);
    save_cache(&cache, true);
    
    info!("Goodbye!");
}
```

### Serde Patterns

```rust
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]  // Use Default for missing fields
pub struct Site {
    pub name: String,
    
    #[serde(skip_serializing_if = "is_false")]  // Omit if false
    pub admin: bool,
    
    #[serde(rename = "super")]  // Handle reserved keywords
    pub _super: bool,
    
    #[serde(skip)]  // Never serialize
    internal_state: usize,
}

// Helper for skip_serializing_if
fn is_false(v: &bool) -> bool { !v }
```

### Documentation Style

**Sparse, focused on non-obvious behavior:**

```rust
/// Max age for the token (in secs, default is 1d)
pub max_age: usize,

/// Reset a user password
/// Admins should call with no old_pass to skip password check.
pub fn reset(&mut self, user: &str, pass: &str, old_pass: Option<&str>) -> Result<(), DbError>
```

**Inline comments for intent:**

```rust
// Throw error if no site found and user doesn't wanna login as admin.
// To prevent an inadvertent login as admin.
if query.admin {
    site_id = None;
} else if site_id.is_none() {
    return Err(DbError::InvalidSite("No site setup yet."));
}
```

### Test Organization

Tests in dedicated `tests.rs` files:

```rust
#[test]
fn users() {
    let mut db = DBAuth::default();
    db.new_admin("john12", "john12").unwrap();
    let site_id = db.new_site("john12").unwrap();
    
    assert!(
        db.new_user("Nana3", "1234", site_id).is_err(),
        "Username characters invalid, only lowercase"
    );
}
```

---

## Frontend Style

### Svelte Component Structure

```svelte
<script>
    // Imports
    import { onDestroy } from 'svelte';
    import { socket_status$ } from "@stores/socket";
    
    // Props (export let)
    export let id = undefined;
    export let selected = false, selectable = false;  // Related props on one line
    
    // Reactive subscriptions
    $: chunk$ = id ? db.subscribeTo(`chunks/${id}`) : undefined;
    $: chunk = $chunk$;
    
    // Reactive statements
    $: if (epoch_seconds) { update() }
    
    // Functions
    function handleClick() { /* ... */ }
    
    // Cleanup
    onDestroy(() => clearTimeout(timer));
</script>

<!-- Template with class directives -->
<div class="container" class:selected class:selectable>
    {#if chunk}
        <slot {chunk} name="content" />
    {/if}
</div>

<style>
    .container { /* scoped styles */ }
</style>
```

### Store Patterns

**Store naming convention:** Stores end with `$` suffix

```javascript
export const editing_id$ = writable()
export const local_settings$ = writable({})
```

**WebSocket-based reactive stores:**

```typescript
export class SocketDB {
    subscribeTo(resource: string, { init_with, request_on } = {}) {
        // Returns writable store with auto-fetch on subscription
    }
    send(message, on_ok?, on_err?) {
        // Queue or send with optional callbacks
    }
}
```

**Custom stores with methods:**

```javascript
export const notifications = (() => {
    let { subscribe, set, update } = writable({})
    
    function add(n) { /* ... */ }
    function remove(id) { /* ... */ }
    function addError(n) { /* ... */ }
    
    return { subscribe, add, addError, remove }
})()
```

**LocalStorage-backed stores:**

```javascript
export const local_settings$ = (() => {
    let stored = localStorage.getItem('settings')
    let { subscribe, set, update } = writable(stored ? JSON.parse(stored) : {})
    
    return {
        subscribe,
        set: (v) => { localStorage.setItem('settings', JSON.stringify(v)); set(v) },
        update: (fn) => update(v => { 
            let r = fn(v); 
            localStorage.setItem('settings', JSON.stringify(r)); 
            return r 
        })
    }
})()
```

### JavaScript/TypeScript Patterns

**Arrow functions for utilities:**

```javascript
export const stringToColour = (str) => {
    let hash = 0;
    for (let i = 0; i < str.length; i++) {
        hash = str.charCodeAt(i) + ((hash << 5) - hash);
    }
    return `hsl(${hash % 360}, 70%, 50%)`;
}
```

**JSDoc comments:**

```javascript
/**
 * Turns seconds since epoch to pretty time elapsed
 * @param {number} v - Epoch seconds
 * @returns {[string, number]} [pretty time, millis until change]
 */
export function passed_since_pretty(v) { /* ... */ }
```

**Debounce pattern:**

```javascript
const timers = {}
export const debounce = (handler, delay_ms = 200, id = "default") => {
    clearTimeout(timers[id])
    timers[id] = setTimeout(handler, delay_ms)
}
```

**Fetch wrappers with error handling:**

```typescript
export const fetchE = (input, init = {}) =>
    fetch(input, init)
        .then(v => v.ok ? Promise.resolve(v) : Promise.reject(`${v.status}`))

export const fetchJson = (input, init = {}) =>
    fetchE(input, {
        method: "POST",
        ...init,
        body: JSON.stringify(init.body),
        headers: { "content-type": "application/json", ...init.headers },
    })
```

### SCSS/CSS Patterns

**Theme system with CSS custom properties** — no preprocessor layer
(`web/common/optics/styles/index.css`, "Plain CSS on purpose"): an
island's hue is `--hue-offset` on `body` (`web/common/stores/islands.js`),
and the shared layer's own vars sit on `:root` with a
`prefers-color-scheme: dark` block beside them.

```css
:root {
  --background-transparent: oklch(0.955 0.024 var(--h) / 0.8);
}

@media (prefers-color-scheme: dark) {
  :root {
    --background-transparent: oklch(0.23 0.024 var(--h) / 0.8);
  }
}
```

**Utility classes:**

```scss
// Flexbox shortcuts
.f, .fr, .fc { display: flex; }
.fr { flex-direction: row; }
.fc { flex-direction: column; }
.fac { align-items: center; }
.fjc { justify-content: center; }
.fg1 { flex-grow: 1; }

// Responsive grid
.grid-r {
    display: grid;
    --cols: 1;
    grid-template-columns: repeat(var(--cols), 1fr);
}
@media (min-width: 36rem) { .grid-r { --cols: 2; } }
@media (min-width: 56rem) { .grid-r { --cols: 3; } }
```

**CSS custom properties for theming:**

```scss
:root {
    --button-icon-size: 64px;
    --background-transparent: #efefefCC;
}

@media (prefers-color-scheme: dark) {
    :root { --background-transparent: #161f27CC; }
}
```

**Performance-conscious styling:**

```scss
// Disable blur on mobile/non-hover devices
@media (hover: hover) and (pointer: fine) {
    @supports (backdrop-filter: blur(5px)) {
        .container {
            background: var(--background-transparent);
            backdrop-filter: blur(8px);
        }
    }
}
```

### HTML Patterns

**Class directives:**

```svelte
<div class="chunk" class:selected class:selectable>
```

**Conditional rendering:**

```svelte
{#if value}
    <div class="container">...</div>
{/if}

{#each items as item (item.id)}
    <div transition:slide>...</div>
{/each}

{#await $status}
    <Loading />
{:then}
    <div class="status" />
{:catch}
    <div class="status bad" />
{/await}
```

**Inline SVG icons** (rather than icon libraries):

```svelte
<svg viewBox="0 0 24 24" fill="currentColor">
    <path d="M12 2L2 7l10 5 10-5-10-5z"/>
</svg>
```

---

## Shared Patterns

### Proquint IDs

All IDs use proquint encoding for human readability:

```rust
// Rust: Proquint wrapper with full serde support
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(transparent)]
pub struct Proquint<T>(T);

// Usage
let id: Proquint<u32> = "babab_dabab".parse().unwrap();
let s = id.to_quint();  // "babab_dabab"
```

```javascript
// JavaScript: Used in API calls and display
const id = "babab_dabab"
fetch(`/chunks/${id}`)
```

### Logging (Vreji Integration)

All services log activity to vreji:

```rust
// Logging helpers in common/src/vreji.rs
pub fn log_actor(name: &str, ip: IpAddr, actor: &str)
pub fn log_actor_id(name: &str, ip: IpAddr, actor: &str, id: u64)
pub fn log_actor_id_bytes(name: &str, ip: IpAddr, actor: &str, id: u64, bytes: u64)

// Usage in services
log_actor_id("progra_repo", ip.0, &user_claims.user, id.inner());
log_ip_user_id("chunk_get_id", ip.0, &user_claims.user, id.inner().into());
```

### Cross-Platform Signal Handling

```rust
#[cfg(target_family = "windows")]
async fn wait_terminate() {
    tokio::signal::ctrl_c().await.ok();
}

#[cfg(not(target_family = "windows"))]
async fn wait_terminate() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut s0 = signal(SignalKind::interrupt()).unwrap();
    let mut s1 = signal(SignalKind::terminate()).unwrap();
    tokio::select! {
        _ = s0.recv() => {},
        _ = s1.recv() => {},
    }
}
```

### Serialization is compact, and corpus-sized bytes are a stream

The savefile used to be pretty-printed in debug and compact in release.
That split is **retired** (docs/ram.md, L3): a corpus-sized savefile
pretty-printed in debug is the dev lane amplifying the exact problem it
is there to debug — 191 MB of `String` on lanli's box. `talebox doc` and
`jq` are the pretty-printers.

Whole-DB bytes never become a `String` or a `Vec<u8>`. Serialize through
the one atomic write, which hands serde a `BufWriter` and lands the file
with the same fsync → rename → dir-fsync it always did:

```rust
write_atomic_with(Path::new(&db_path), |out| {
	serde_json::to_writer(out, &*db.rlock()).map_err(io::Error::other)
})
```

The rule behind it: **a slepau's resident set is `O(working set +
compact indexes)`, never `O(corpus bytes)`.** Anything that scales with
the corpus — a save, a seal, an export, a sweep — is a stream with a
bounded buffer or a spool file, never a value held whole.

---

## Configuration & Build

### rustfmt.toml

```toml
indent_style = "Block"
reorder_imports = true
blank_lines_upper_bound = 1
hard_tabs = true
tab_spaces = 2
max_width = 90
```

### Workspace Dependencies

Shared dependencies defined in root `Cargo.toml`:

```toml
[workspace.dependencies]
common = { path = "common" }
axum = { version = "0.6.6", features = ["ws", "macros", "headers", "tracing"] }
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
```

Services reference with `.workspace = true`:

```toml
[dependencies]
common.workspace = true
axum.workspace = true
```

### Environment Configuration

```toml
# config/auth/dev.toml
DB_BACKUP_FOLDER=".tmp/auth_back"
CACHE_PATH=".tmp/auth.cache.json"
DB_PATH=".tmp/auth.db.json"
SOCKET="0.0.0.0:4001"
URL="http://localhost:4001"
```

The port is the one `config/routes.toml` gives the service — that table is
what nginx is rendered from, and `slepau/talebox/tests/it/config_audit.rs`
fails if a config drifts from it.

### Parcel Path Aliases

```json
// web/package.json
{
  "alias": {
    "routing": "./common/routing",
    "@deps/*": "/deps/$1",
    "@styles/*": "/common/optics/styles/$1",
    "@optics/*": "/common/optics/$1",
    "@comps/*": "/common/comps/$1",
    "@pages/*": "/common/pages/$1",
    "@utils/*": "/common/utils/$1",
    "@stores/*": "/common/stores/$1"
  }
}
```

---

## Naming Conventions Summary

| Context | Convention | Example |
|---------|------------|---------|
| **Rust structs** | PascalCase | `UserClaims`, `DBAuth` |
| **Rust functions** | snake_case | `write_journaled`, `verify_login` |
| **Rust constants** | SCREAMING_SNAKE_CASE | `SECS_IN_DAY`, `BLACKLIST` |
| **Rust modules** | snake_case | `validate`, `ends` |
| **Rust type aliases** | PascalCase | `LockedAtomic<T>`, `SiteId` |
| **Reserved keywords** | Underscore prefix | `_super`, `_type` |
| **Svelte stores** | Suffix with `$` | `editing_id$`, `chunk$` |
| **JS/TS functions** | camelCase | `stringToColour`, `fetchJson` |
| **CSS classes** | kebab-case or abbreviated | `container`, `fc`, `fac` |
| **CSS custom props** | `--kebab-case` | `--button-icon-size` |
| **Files (Rust)** | snake_case | `mod.rs`, `spine.rs` |
| **Files (Svelte)** | PascalCase | `Modal.svelte`, `Drawer.svelte` |
| **Files (JS/TS utils)** | camelCase or kebab | `network.ts`, `timeout.js` |

---

## Quick Reference: Common Patterns

### Database Access

```rust
// Read
let value = db.read().unwrap().get(&id)?;

// Write
db.write().unwrap().insert(id, value);
```

### HTTP Handler

```rust
pub async fn handler(
    Extension(db): Extension<LockedAtomic<DB>>,
    Json(body): Json<Request>,
) -> Result<impl IntoResponse, DbError> {
    let result = db.write().unwrap().operation(&body)?;
    Ok(Json(result))
}
```

### Svelte Reactive Subscription

```svelte
<script>
    export let id;
    $: data$ = id ? db.subscribeTo(`resource/${id}`) : undefined;
    $: data = $data$;
</script>

{#if data}
    <div>{data.value}</div>
{/if}
```

### Fetch with Error Handling

```javascript
setStatus(
    fetchJson('/api/resource', { body: { data } })
        .then(r => r.json())
        .then(data => store.update(s => ({ ...s, data })))
)
```

---

*This style guide reflects patterns observed across auth, vreji, chunk, kurji, samn, zarci, lasna, and shared common code; its citations were re-checked against the tree on 2026-09-26 (`0.7.12`, the root `Cargo.toml`).*
