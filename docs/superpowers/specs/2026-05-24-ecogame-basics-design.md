# Ecogame — Basics Design

**Status:** draft for review
**Date:** 2026-05-24
**Scope:** the minimum data model and operation surface needed to run a synergy-tycoon economy in a terminal. No terminal interaction layer; no bonus mechanics; no time progression.

---

## 1. What this is

Ecogame is a small Rust + SQLite project. The user-facing concept is a synergy-style tycoon: characters own factories, factories consume resources and produce other resources, and the "state of the world" at any moment is just whatever production minus consumption nets out across everything currently owned.

There is **no concept of time, ticks, accumulation, or scheduled production**. The database describes what *currently exists*; queries compute what that currently means. Changing the world means inserting, updating, or deleting rows — there is no game loop running in the background.

The project is also a learning vehicle. Code must be readable and obvious; see §8 for style requirements.

## 2. Scope

### In scope

- A SQLite-backed data model for resources, factory templates (with tiered inputs/outputs), characters, and ownership.
- A function-level operation surface (one module per entity) that hides SQL behind game-domain verbs.
- A snapshot query layer (`world::*`) that computes net resource flow and per-factory active tier for a given character.
- A `db` module that opens a database file, applies the schema, and enables foreign-key enforcement.

### Out of scope (deferred to later specs)

- Any terminal interaction (REPL, CLI subcommands, TUI).
- Bonus mechanics (the `template_bonus` table is not created in this spec).
- Save-file management beyond "one DB file in a known path."
- Sophisticated tier-resolution algorithms; this spec defines a deliberately simple single-pass resolver (see §6).
- Performance work; correctness and clarity come first.

## 3. Technology

| Choice | Why |
|---|---|
| **Rust** (edition 2021) | User wants to learn it. |
| **`rusqlite` crate** with `bundled` feature | Synchronous, minimal abstraction, SQL stays visible. No need to install SQLite separately. |
| **SQLite STRICT tables** | Enforces declared column types instead of accepting anything stringly. Good discipline. |
| **`PRAGMA foreign_keys = ON`** on every connection | SQLite ignores `FOREIGN KEY` declarations by default; we flip enforcement on per-connection in `db::open`. |

No async runtime. No ORM. No migration framework — the schema is small enough that `CREATE TABLE IF NOT EXISTS` is sufficient for now; migrations become their own spec when the schema first needs to change.

## 4. Data model

### 4.1 Entity overview

- **`resource`** — a lookup table of valid resource names. Prevents typo drift (`"coal"` vs `"Coal"`).
- **`factory_template`** — a blueprint. Defines what a factory of this type can do, independently of who owns it.
- **`template_input`** — per-tier input requirements for a template. A factory must satisfy these to be "active" at that tier.
- **`template_output`** — per-tier output amounts for a template.
- **`character`** — an owner. Multiple characters may exist; each one has their own pool of factories.
- **`owned_factory`** — how many of each template a character owns.

### 4.2 SQL schema

```sql
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS resource (
    name TEXT PRIMARY KEY
) STRICT;

CREATE TABLE IF NOT EXISTS character (
    id   INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE
) STRICT;

CREATE TABLE IF NOT EXISTS factory_template (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE IF NOT EXISTS template_input (
    template_id INTEGER NOT NULL,
    tier        INTEGER NOT NULL CHECK (tier >= 1),
    resource    TEXT    NOT NULL,
    amount      INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (template_id, tier, resource),
    FOREIGN KEY (template_id) REFERENCES factory_template(id) ON DELETE CASCADE,
    FOREIGN KEY (resource)    REFERENCES resource(name)
) STRICT;

CREATE TABLE IF NOT EXISTS template_output (
    template_id INTEGER NOT NULL,
    tier        INTEGER NOT NULL CHECK (tier >= 0),
    resource    TEXT    NOT NULL,
    amount      INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (template_id, tier, resource),
    FOREIGN KEY (template_id) REFERENCES factory_template(id) ON DELETE CASCADE,
    FOREIGN KEY (resource)    REFERENCES resource(name)
) STRICT;

CREATE TABLE IF NOT EXISTS owned_factory (
    character_id INTEGER NOT NULL,
    template_id  INTEGER NOT NULL,
    count        INTEGER NOT NULL CHECK (count >= 0),
    PRIMARY KEY (character_id, template_id),
    FOREIGN KEY (character_id) REFERENCES character(id),
    FOREIGN KEY (template_id)  REFERENCES factory_template(id)
) STRICT;
```

### 4.3 Schema notes

- **Tier 0 has no input rows.** `template_input.tier` is `CHECK (tier >= 1)` — base tier is "always available, no requirements." If a factory has output rows at tier 0, those produce unconditionally; if not, an unsatisfied factory produces nothing.
- **Sparse tiers are allowed.** A template can have tiers `1` and `3` with no `2`; the engine walks whatever tier numbers actually have rows.
- **`amount` is always positive.** Direction is encoded by the table (input vs output), not by sign.
- **`CASCADE` is used only where child rows have no independent meaning** (tier rows belong to a template — delete the template and the tier rows are meaningless). Cross-entity references (a template referenced by `owned_factory`, a resource referenced by `template_input`, etc.) use default `RESTRICT` semantics; the application layer provides explicit `_force` operations for when cascading is intended (see §7).

## 5. Module organization

One file per entity, plus `db.rs` for connection setup and `world.rs` for snapshot queries.

```
src/
├── main.rs              -- example/scratch wiring; the real entry point lives here later
├── db.rs                -- open_db(path) -> Connection, schema init
├── resource.rs          -- pub fn create, list, exists, delete, delete_force, rename
├── character.rs         -- pub fn create, list, find, rename, delete, delete_force
├── factory_template.rs  -- pub fn create, get, list, set_description, rename,
│                           add_input, remove_input, add_output, remove_output,
│                           remove_tier, list_tiers, delete, delete_force
├── owned_factory.rs     -- pub fn give, take, set_count, list_for, owners_of
└── world.rs             -- pub fn resource_flow, active_tier, breakdown, can_support
```

Each module owns the SQL for its entity. Call sites use module-path syntax (`resource::create(&conn, "coal")?`); rationale is captured in the project's code-style preferences and summarized in §8.

## 6. Operation surface

All functions take `conn: &Connection` as their first parameter. Return type is `rusqlite::Result<T>` unless noted.

### 6.1 `db`

```rust
/// Open (or create) a SQLite database file at `path` and apply the schema.
/// Enables `PRAGMA foreign_keys = ON` on the returned connection.
pub fn open(path: &str) -> Result<Connection>;

/// Apply the schema to an open connection. Idempotent.
pub fn init_schema(conn: &Connection) -> Result<()>;
```

### 6.2 `resource`

```rust
/// Register a new resource type. Errors if a resource with this name already exists.
pub fn create(conn: &Connection, name: &str) -> Result<()>;

/// All known resource names, sorted alphabetically.
pub fn list(conn: &Connection) -> Result<Vec<String>>;

/// Quick existence check; does not fetch the row.
pub fn exists(conn: &Connection, name: &str) -> Result<bool>;

/// Delete a resource. Errors if any factory template references it.
pub fn delete(conn: &Connection, name: &str) -> Result<()>;

/// Delete a resource AND all template input/output rows that reference it.
/// Runs in a transaction. Use with care: design data is destroyed.
pub fn delete_force(conn: &Connection, name: &str) -> Result<()>;

/// Rename a resource. Updates all referencing rows in template_input/template_output.
/// Errors if `new_name` is already taken.
pub fn rename(conn: &Connection, old_name: &str, new_name: &str) -> Result<()>;
```

### 6.3 `character`

```rust
/// Create a new character. Errors if a character with this name already exists.
/// Returns the assigned id.
pub fn create(conn: &Connection, name: &str) -> Result<i64>;

/// All characters, sorted alphabetically.
pub fn list(conn: &Connection) -> Result<Vec<Character>>;

/// Look up a character by name. Returns Ok(None) if not found.
pub fn find(conn: &Connection, name: &str) -> Result<Option<Character>>;

/// Rename a character. Errors if `new_name` is already taken.
pub fn rename(conn: &Connection, old_name: &str, new_name: &str) -> Result<()>;

/// Delete a character. Errors if they own any factories.
pub fn delete(conn: &Connection, name: &str) -> Result<()>;

/// Delete a character AND all their owned_factory rows. Runs in a transaction.
pub fn delete_force(conn: &Connection, name: &str) -> Result<()>;

pub struct Character { pub id: i64, pub name: String }
```

### 6.4 `factory_template`

```rust
/// Create a new (empty) factory template. Returns the assigned id.
pub fn create(conn: &Connection, name: &str, description: &str) -> Result<i64>;

/// Fetch a template's full definition: metadata + all tier inputs + all tier outputs.
/// Returns Ok(None) if the template does not exist.
pub fn get(conn: &Connection, name: &str) -> Result<Option<FullTemplate>>;

/// All templates, sorted alphabetically. Metadata only — no tier rows.
pub fn list(conn: &Connection) -> Result<Vec<TemplateSummary>>;

/// Update the description of an existing template.
pub fn set_description(conn: &Connection, name: &str, description: &str) -> Result<()>;

/// Rename a template. Errors if `new_name` is already taken.
pub fn rename(conn: &Connection, old_name: &str, new_name: &str) -> Result<()>;

/// Add one input requirement to a tier of a template.
/// `tier` must be >= 1. Errors if the resource does not exist or the row already exists.
pub fn add_input(conn: &Connection, template: &str, tier: i64, resource: &str, amount: i64) -> Result<()>;

/// Remove an input row. No-op if the row does not exist.
pub fn remove_input(conn: &Connection, template: &str, tier: i64, resource: &str) -> Result<()>;

/// Add one output row to a tier of a template.
/// `tier` must be >= 0. Errors if the resource does not exist or the row already exists.
pub fn add_output(conn: &Connection, template: &str, tier: i64, resource: &str, amount: i64) -> Result<()>;

/// Remove an output row. No-op if the row does not exist.
pub fn remove_output(conn: &Connection, template: &str, tier: i64, resource: &str) -> Result<()>;

/// Delete all input and output rows for a given tier of a template. Runs in a transaction.
pub fn remove_tier(conn: &Connection, template: &str, tier: i64) -> Result<()>;

/// All distinct tier numbers this template has rows for, sorted ascending.
pub fn list_tiers(conn: &Connection, template: &str) -> Result<Vec<i64>>;

/// Delete a template. Errors if any character owns one. Cascades to tier rows automatically.
pub fn delete(conn: &Connection, name: &str) -> Result<()>;

/// Delete a template AND all owned_factory rows referencing it. Runs in a transaction.
pub fn delete_force(conn: &Connection, name: &str) -> Result<()>;

pub struct TemplateSummary { pub id: i64, pub name: String, pub description: String }
pub struct TierRow { pub tier: i64, pub resource: String, pub amount: i64 }
pub struct FullTemplate {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub inputs: Vec<TierRow>,   -- sorted by (tier, resource)
    pub outputs: Vec<TierRow>,
}
```

### 6.5 `owned_factory`

```rust
/// Grant a character `count` factories of a template. If they already own some,
/// increments the existing row. Errors if either name does not exist or count is negative.
pub fn give(conn: &Connection, character: &str, template: &str, count: i64) -> Result<()>;

/// Remove `count` factories from a character. If their resulting count would be < 0, errors.
/// If the resulting count is 0, the row is deleted entirely.
pub fn take(conn: &Connection, character: &str, template: &str, count: i64) -> Result<()>;

/// Set the count directly, overwriting whatever was there. If `count` is 0, the row is deleted.
pub fn set_count(conn: &Connection, character: &str, template: &str, count: i64) -> Result<()>;

/// All templates this character owns, with counts. Sorted by template name.
pub fn list_for(conn: &Connection, character: &str) -> Result<Vec<Ownership>>;

/// All characters who own at least one of this template, with counts. Sorted by character name.
pub fn owners_of(conn: &Connection, template: &str) -> Result<Vec<Ownership>>;

pub struct Ownership { pub character: String, pub template: String, pub count: i64 }
```

### 6.6 `world`

Snapshot queries. These compute derived values; they never write.

```rust
/// Net resource flow for a character at this moment: for every resource that any
/// owned factory produces or consumes (at the active tier of that factory), the
/// signed sum. Positive = surplus produced, negative = deficit, zero = balanced.
pub fn resource_flow(conn: &Connection, character: &str) -> Result<HashMap<String, i64>>;

/// The currently-active tier of one owned factory for this character.
/// Returns `0` if no higher tier's inputs are satisfied (base / off).
/// Returns Ok(None) if the character does not own this template.
pub fn active_tier(conn: &Connection, character: &str, template: &str) -> Result<Option<i64>>;

/// For a single resource, who's contributing to its flow and by how much.
/// Each entry is one owned-factory's contribution AT ITS ACTIVE TIER.
pub fn breakdown(conn: &Connection, character: &str, resource: &str) -> Result<Vec<FlowContribution>>;

/// If the character bought one more of this template, what tier could it run at
/// given the existing world? Returns Ok(None) if the template does not exist.
pub fn can_support(conn: &Connection, character: &str, template: &str) -> Result<Option<i64>>;

pub struct FlowContribution {
    pub template: String,
    pub tier: i64,
    pub count: i64,         -- number of owned factories of this template
    pub per_unit: i64,      -- signed: + for output, - for input
}
```

### 6.7 Tier-resolution algorithm (used by `world::*`)

Given a character `C`:

1. **Maximum-tier optimistic pool.** For each `owned_factory` row of `C`, look up the template's highest defined tier (call it `T_max`). Assume the factory is active at `T_max` and sum its tier-`T_max` outputs into a pool `P`. (Inputs are not yet subtracted.)

2. **Per-factory active-tier resolution.** For each `owned_factory` row, walk that template's tiers from highest to lowest. The active tier is the highest tier `T` such that every tier-`T` input row's `amount * count` is satisfied by `P` *after subtracting that factory's own optimistic contribution* (so a factory cannot sustain itself with its own output). If no tier ≥ 1 qualifies, active tier is 0.

3. **Final pool.** Recompute the pool from each factory's *actual* active tier — that is the snapshot.

This is intentionally a **single pass**. It handles simple producer-then-consumer chains correctly; it does not converge to a fixed point in cyclic/mutually-dependent setups. A more sophisticated resolver (iterative or constraint-solving) is a future spec.

## 7. Cascade policy

| Reference | Schema-level | Application-level |
|---|---|---|
| `template_input.template_id → factory_template(id)` | `CASCADE` | always cascades |
| `template_output.template_id → factory_template(id)` | `CASCADE` | always cascades |
| `template_input.resource → resource(name)` | `RESTRICT` (default) | `resource::delete` blocks; `resource::delete_force` cascades in a transaction |
| `template_output.resource → resource(name)` | `RESTRICT` (default) | same |
| `owned_factory.character_id → character(id)` | `RESTRICT` (default) | `character::delete` blocks; `character::delete_force` cascades |
| `owned_factory.template_id → factory_template(id)` | `RESTRICT` (default) | `factory_template::delete` blocks; `factory_template::delete_force` cascades |

The pattern: **destruction of meaningful data requires explicit consent** (the `_force` variant); destruction of structurally-dependent rows happens silently (the schema does it).

## 8. Code conventions

Saved in detail in the project memory; summary:

- **Module-path grouping.** Functions live as module-level free functions, called as `module::verb(...)`. No repository structs, no instance methods, no `impl Type::method(...)` constructors for entities that don't have independent in-memory existence.
- **Minimal nesting.** `?` for error propagation, early-return guard clauses, `let-else` for fail-fast binding, iterator chains over nested loops. If a function body exceeds ~2 levels past the signature, refactor.
- **Self-documenting names.** Verbs for state changes (`create`, `delete`, `rename`); nouns for getters; `is_` / `has_` / `can_` for booleans; `list` for "all of X"; `find` / `get` for single-item lookup; `exists` for cheap existence checks.
- **`///` doc comments on every `pub` item.** One-line summary minimum; an explicit `Errors:` note when error conditions are non-obvious. These show up in rust-analyzer autocomplete.
- **`snake_case`** throughout (Rust convention).
- **No inline `//` comments explaining WHAT the code does.** Names carry that. Inline `//` only for WHY: a non-obvious constraint, a workaround, a surprising invariant.

## 9. Deferred / future work

These are explicitly *not* part of this spec; they each get their own spec when their time comes.

- **Terminal interaction layer** — REPL vs CLI subcommands vs TUI.
- **Bonus mechanics** — what bonuses *do* and how they hook into resource flow.
- **Tier dependency resolution** beyond single-pass — iterative fixed-point or constraint-solving for cyclic setups.
- **Save management** — multiple save files / profile slots, where they live on disk, import/export.
- **Player-defined types UX** — the workflow by which a player adds a new factory template or resource at runtime (the *data model* supports it already; the UX is what's missing).
- **Migrations** — when the schema first needs to change for an existing save.
- **Testing strategy** — picked up in the implementation plan.

## 10. Glossary

- **Active tier** — the tier a factory is currently producing at, given the world's resource pool.
- **Live snapshot model** — the design choice that the world has no time dimension; the database represents what *is*, and queries compute what that *means*, with no scheduled advancement.
- **Sparse tiers** — a template may define tiers `1` and `3` without `2`. The engine walks whatever tiers have rows.
- **Static I/O** — factories declare their inputs and outputs as fixed amounts; resources are never accumulated as growing pools.
- **Synergy** — the gameplay property that the value of one factory depends on what other factories the character owns.
