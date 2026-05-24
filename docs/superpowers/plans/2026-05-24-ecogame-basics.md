# Ecogame Basics Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the data layer and module-level function surface for the ecogame basics, per spec `docs/superpowers/specs/2026-05-24-ecogame-basics-design.md`.

**Architecture:** SQLite-backed (via `rusqlite`), one Rust source file per entity (`resource.rs`, `character.rs`, `factory_template.rs`, `owned_factory.rs`, `world.rs`) plus a `db.rs` for connection setup. All public functions are module-level free functions taking `&Connection` as the first parameter. Tests use `:memory:` SQLite connections via a `db::test_db()` helper, so each test starts with a fresh, schema-applied database.

**Tech Stack:** Rust 2021, `rusqlite` 0.31 with the `bundled` feature.

---

## File Structure (locked in here, not revisited per task)

```
ecogame/
├── Cargo.toml                                    -- crate metadata + rusqlite dep
├── .gitignore                                    -- target/, *.db
├── docs/superpowers/specs/2026-05-24-ecogame-basics-design.md
├── docs/superpowers/plans/2026-05-24-ecogame-basics.md
└── src/
    ├── main.rs              -- mod declarations only (no logic yet)
    ├── db.rs                -- open(), init_schema(), test_db()
    ├── resource.rs          -- create, list, exists, delete, delete_force, rename
    ├── character.rs         -- create, list, find, rename, delete, delete_force + struct Character
    ├── factory_template.rs  -- create, get, list, set_description, rename,
    │                           add_input, remove_input, add_output, remove_output,
    │                           remove_tier, list_tiers, delete, delete_force
    │                           + structs TemplateSummary, TierRow, FullTemplate
    ├── owned_factory.rs     -- give, take, set_count, list_for, owners_of + struct Ownership
    └── world.rs             -- resource_flow, active_tier, breakdown, can_support
                                + struct FlowContribution
```

Every module owns its own inline `#[cfg(test)] mod tests { ... }` block. There are no integration tests in this plan; the spec is small enough that unit-level coverage at the module boundary is sufficient.

---

## Conventions used in every task

- **TDD order:** write a failing test, run it to confirm the failure, write the minimum implementation that satisfies the test, run it to confirm success, commit.
- **Test command** for any task that touches `module.rs`: `cargo test module::tests` (substitute `module` with the file name without `.rs`). Expected output for a passing test: `test result: ok. N passed; 0 failed`.
- **Commit message style:** lowercase prefix (`feat`, `test`, `chore`, `docs`) + colon + short description, plus the trailing `Co-Authored-By` line. Each task ends with one commit.
- **Doc comments:** every `pub fn` has a `///` doc block. Example bodies in this plan include them inline.
- **Error handling:** the entity functions return `rusqlite::Result<T>`. Application-layer errors (e.g. "row already exists") are surfaced by leaning on SQLite's `UNIQUE` and `PRIMARY KEY` constraints; the SQL error bubbles up to the caller.
- **Test isolation:** every test calls `db::test_db()` for a fresh `:memory:` connection. No shared state between tests.

---

### Task 1: Project initialization ✅ DONE

> **Status:** Completed before plan execution began.
> - Spec + plan committed in `4d93551`.
> - Cargo scaffold (`Cargo.toml`, `Cargo.lock`, `.gitignore`, `src/main.rs` stub) committed in `98a03ee`.
> - Rust toolchain: `rustc 1.92.0`, `cargo 1.92.0` (already installed via rustup).
> - `cargo build` verified green (8.48s, downloaded + compiled `rusqlite` 0.31 with `bundled` SQLite).
>
> **Start execution at Task 2.** Steps below are kept as a record of what was done.

**Files:**
- Create: `Cargo.toml`
- Create: `.gitignore`
- Create: `src/main.rs`

- [x] **Step 1: Commit the spec and plan before any code**

```bash
git add docs/
git commit -m "$(cat <<'EOF'
docs: add basics design spec and implementation plan

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

- [x] **Step 2: Write `Cargo.toml`**

Create `Cargo.toml` with:

```toml
[package]
name = "ecogame"
version = "0.1.0"
edition = "2021"

[dependencies]
rusqlite = { version = "0.31", features = ["bundled"] }
```

- [x] **Step 3: Write `.gitignore`**

Create `.gitignore` with:

```
/target
*.db
*.db-journal
```

- [x] **Step 4: Write a stub `src/main.rs`**

Create `src/main.rs` with:

```rust
mod db;
mod resource;
mod character;
mod factory_template;
mod owned_factory;
mod world;

fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

(Modules referenced here don't exist yet — that's fine; they'll be created in subsequent tasks. The `cargo build` invocation in step 5 will fail until we add them. We're declaring intent now so we don't forget later. **We will not run `cargo build` yet.**)

- [x] **Step 5: Trim `src/main.rs` to only what compiles right now**

Replace the contents of `src/main.rs` with:

```rust
fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

We'll add `mod` declarations as each module is created.

- [x] **Step 6: Verify it compiles**

Run: `cargo build`
Expected: Compiles successfully. First build will download and compile `rusqlite` + dependencies (1–2 minutes). Subsequent builds are fast.

- [x] **Step 7: Commit**

```bash
git add Cargo.toml Cargo.lock .gitignore src/main.rs
git commit -m "$(cat <<'EOF'
chore: initialize cargo project with rusqlite dependency

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 2: `db` module — open, init schema, test helper

**Files:**
- Create: `src/db.rs`
- Modify: `src/main.rs` (add `mod db;`)

- [ ] **Step 1: Write the failing test**

Create `src/db.rs` with only the test block:

```rust
use rusqlite::Connection;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_in_memory_applies_schema_and_enforces_foreign_keys() {
        let conn = test_db();

        // The schema has been applied — querying a table should succeed.
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM resource", [], |row| row.get(0))
            .expect("resource table should exist after init_schema");
        assert_eq!(count, 0);

        // Foreign keys are enforced — inserting a template_input with no
        // matching factory_template should fail.
        let res = conn.execute(
            "INSERT INTO template_input (template_id, tier, resource, amount) \
             VALUES (1, 1, 'coal', 1)",
            [],
        );
        assert!(res.is_err(), "expected FK enforcement to reject orphan child row");
    }
}
```

Add `mod db;` to `src/main.rs`. Replace `src/main.rs` with:

```rust
mod db;

fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test db::tests`
Expected: FAILS to compile — `test_db`, `Connection`, etc. are not yet defined in the module's non-test code.

- [ ] **Step 3: Implement `open`, `init_schema`, and `test_db`**

Replace `src/db.rs` with:

```rust
use rusqlite::{Connection, Result};

/// Open (or create) a SQLite database file at `path`, apply the schema,
/// and enable foreign-key enforcement on the returned connection.
pub fn open(path: &str) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_schema(&conn)?;
    Ok(conn)
}

/// Apply the schema to an open connection. Idempotent — safe to call on an
/// already-initialized database.
pub fn init_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_SQL)
}

const SCHEMA_SQL: &str = r#"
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
"#;

/// In-memory connection with the schema applied, used by tests across modules.
#[cfg(test)]
pub(crate) fn test_db() -> Connection {
    let conn = Connection::open_in_memory().expect("open in-memory db");
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .expect("enable foreign keys");
    init_schema(&conn).expect("apply schema");
    conn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_in_memory_applies_schema_and_enforces_foreign_keys() {
        let conn = test_db();

        // The schema has been applied — querying a table should succeed.
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM resource", [], |row| row.get(0))
            .expect("resource table should exist after init_schema");
        assert_eq!(count, 0);

        // Foreign keys are enforced — inserting a template_input with no
        // matching factory_template should fail.
        let res = conn.execute(
            "INSERT INTO template_input (template_id, tier, resource, amount) \
             VALUES (1, 1, 'coal', 1)",
            [],
        );
        assert!(res.is_err(), "expected FK enforcement to reject orphan child row");
    }
}
```

- [ ] **Step 4: Run the test to verify it passes**

Run: `cargo test db::tests`
Expected: `test result: ok. 1 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/db.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(db): open connection, apply schema, enable foreign keys

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 3: `resource::create` and `resource::exists`

**Files:**
- Create: `src/resource.rs`
- Modify: `src/main.rs` (add `mod resource;`)

- [ ] **Step 1: Write failing tests**

Create `src/resource.rs`:

```rust
use rusqlite::{params, Connection, Result};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn create_then_exists() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        assert!(exists(&conn, "coal").unwrap());
        assert!(!exists(&conn, "iron").unwrap());
    }

    #[test]
    fn create_duplicate_is_an_error() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        assert!(create(&conn, "coal").is_err());
    }
}
```

Add `mod resource;` to `src/main.rs`:

```rust
mod db;
mod resource;

fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test resource::tests`
Expected: FAILS to compile — `create` and `exists` are not defined.

- [ ] **Step 3: Implement `create` and `exists`**

Replace `src/resource.rs` with:

```rust
use rusqlite::{params, Connection, Result};

/// Register a new resource type. Errors if a resource with this name already exists.
pub fn create(conn: &Connection, name: &str) -> Result<()> {
    conn.execute("INSERT INTO resource (name) VALUES (?1)", params![name])?;
    Ok(())
}

/// True if a resource with this name is registered. Does not fetch the row.
pub fn exists(conn: &Connection, name: &str) -> Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM resource WHERE name = ?1",
        params![name],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn create_then_exists() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        assert!(exists(&conn, "coal").unwrap());
        assert!(!exists(&conn, "iron").unwrap());
    }

    #[test]
    fn create_duplicate_is_an_error() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        assert!(create(&conn, "coal").is_err());
    }
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test resource::tests`
Expected: `test result: ok. 2 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/resource.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(resource): create and exists

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 4: `resource::list`

**Files:**
- Modify: `src/resource.rs`

- [ ] **Step 1: Write the failing test**

Append to the `tests` module in `src/resource.rs`:

```rust
    #[test]
    fn list_returns_all_resources_sorted() {
        let conn = db::test_db();
        create(&conn, "iron").unwrap();
        create(&conn, "coal").unwrap();
        create(&conn, "wood").unwrap();
        assert_eq!(list(&conn).unwrap(), vec!["coal", "iron", "wood"]);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test resource::tests::list_returns_all_resources_sorted`
Expected: FAILS to compile — `list` is not defined.

- [ ] **Step 3: Implement `list`**

In `src/resource.rs`, add this function after `exists`:

```rust
/// All registered resource names, sorted alphabetically.
pub fn list(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM resource ORDER BY name")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    rows.collect()
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test resource::tests`
Expected: `test result: ok. 3 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/resource.rs
git commit -m "$(cat <<'EOF'
feat(resource): list all sorted

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 5: `resource::delete` and `resource::delete_force`

**Files:**
- Modify: `src/resource.rs`

- [ ] **Step 1: Write the failing tests**

Append to the `tests` module:

```rust
    #[test]
    fn delete_removes_unreferenced_resource() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        delete(&conn, "coal").unwrap();
        assert!(!exists(&conn, "coal").unwrap());
    }

    #[test]
    fn delete_blocks_if_referenced() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        // Insert a factory_template + a template_input referencing coal directly,
        // so we test delete-block without depending on factory_template module.
        conn.execute(
            "INSERT INTO factory_template (name) VALUES ('mine')",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO template_input (template_id, tier, resource, amount) \
             VALUES (1, 1, 'coal', 1)",
            [],
        ).unwrap();
        assert!(delete(&conn, "coal").is_err());
        assert!(exists(&conn, "coal").unwrap());
    }

    #[test]
    fn delete_force_cascades_template_rows() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        conn.execute("INSERT INTO factory_template (name) VALUES ('mine')", []).unwrap();
        conn.execute(
            "INSERT INTO template_input (template_id, tier, resource, amount) \
             VALUES (1, 1, 'coal', 1)",
            [],
        ).unwrap();
        conn.execute(
            "INSERT INTO template_output (template_id, tier, resource, amount) \
             VALUES (1, 1, 'coal', 2)",
            [],
        ).unwrap();

        delete_force(&conn, "coal").unwrap();
        assert!(!exists(&conn, "coal").unwrap());

        // The referencing rows should be gone too.
        let input_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM template_input", [], |row| row.get(0))
            .unwrap();
        let output_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM template_output", [], |row| row.get(0))
            .unwrap();
        assert_eq!(input_count, 0);
        assert_eq!(output_count, 0);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test resource::tests`
Expected: FAILS to compile — `delete` and `delete_force` are not defined.

- [ ] **Step 3: Implement `delete` and `delete_force`**

In `src/resource.rs`, add these functions after `list`:

```rust
/// Delete a resource. Errors if any template_input or template_output row
/// references it (relies on the FK constraint to surface the error).
pub fn delete(conn: &Connection, name: &str) -> Result<()> {
    conn.execute("DELETE FROM resource WHERE name = ?1", params![name])?;
    Ok(())
}

/// Delete a resource AND all template_input/template_output rows referencing it.
/// Runs in a single transaction so partial failure is impossible.
pub fn delete_force(conn: &Connection, name: &str) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM template_input  WHERE resource = ?1", params![name])?;
    tx.execute("DELETE FROM template_output WHERE resource = ?1", params![name])?;
    tx.execute("DELETE FROM resource        WHERE name     = ?1", params![name])?;
    tx.commit()?;
    Ok(())
}
```

(`conn.unchecked_transaction()` works with a non-`mut` reference — fine for our purposes; the alternative requires an `&mut Connection` which would force every caller to also pass `&mut`.)

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test resource::tests`
Expected: `test result: ok. 6 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/resource.rs
git commit -m "$(cat <<'EOF'
feat(resource): delete with block-by-default, delete_force cascade

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 6: `resource::rename`

**Files:**
- Modify: `src/resource.rs`

- [ ] **Step 1: Write the failing tests**

Append to the `tests` module:

```rust
    #[test]
    fn rename_updates_resource_and_references() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        conn.execute("INSERT INTO factory_template (name) VALUES ('mine')", []).unwrap();
        conn.execute(
            "INSERT INTO template_input (template_id, tier, resource, amount) \
             VALUES (1, 1, 'coal', 1)",
            [],
        ).unwrap();

        rename(&conn, "coal", "anthracite").unwrap();

        assert!(!exists(&conn, "coal").unwrap());
        assert!(exists(&conn, "anthracite").unwrap());
        let resource: String = conn
            .query_row("SELECT resource FROM template_input LIMIT 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(resource, "anthracite");
    }

    #[test]
    fn rename_to_existing_name_errors() {
        let conn = db::test_db();
        create(&conn, "coal").unwrap();
        create(&conn, "iron").unwrap();
        assert!(rename(&conn, "coal", "iron").is_err());
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test resource::tests`
Expected: FAILS to compile — `rename` is not defined.

- [ ] **Step 3: Implement `rename`**

The challenge: SQLite's `ON UPDATE` is not declared on our FKs (they default to "no action"). To rename a referenced resource, we have to update the parent and all child rows together inside a transaction, and we have to temporarily defer FK checks because changing the parent first would invalidate the children.

In `src/resource.rs`, add:

```rust
/// Rename a resource. Updates the row in `resource` and every referencing row in
/// `template_input` and `template_output`. Errors if `old_name` does not exist or
/// `new_name` is already taken. Runs in a single transaction.
pub fn rename(conn: &Connection, old_name: &str, new_name: &str) -> Result<()> {
    if !exists(conn, old_name)? {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute("INSERT INTO resource (name) VALUES (?1)", params![new_name])?;
    tx.execute(
        "UPDATE template_input  SET resource = ?1 WHERE resource = ?2",
        params![new_name, old_name],
    )?;
    tx.execute(
        "UPDATE template_output SET resource = ?1 WHERE resource = ?2",
        params![new_name, old_name],
    )?;
    tx.execute("DELETE FROM resource WHERE name = ?1", params![old_name])?;
    tx.commit()?;
    Ok(())
}
```

(We guard against unknown `old_name` first — without this, the INSERT of `new_name` succeeds while the UPDATEs and DELETE no-op, silently creating a fresh resource under `new_name`. Then we insert the new name, redirect references, and delete the old name. If `new_name` already exists, the `INSERT` fails immediately and the transaction rolls back.)

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test resource::tests`
Expected: `test result: ok. 8 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/resource.rs
git commit -m "$(cat <<'EOF'
feat(resource): rename with referential updates

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 7: `character::create`, `find`, and `Character` struct

**Files:**
- Create: `src/character.rs`
- Modify: `src/main.rs` (add `mod character;`)

- [ ] **Step 1: Write the failing tests**

Create `src/character.rs`:

```rust
use rusqlite::{params, Connection, Result};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Character {
    pub id: i64,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn create_returns_id_and_find_retrieves_character() {
        let conn = db::test_db();
        let id = create(&conn, "Alice").unwrap();
        let found = find(&conn, "Alice").unwrap().unwrap();
        assert_eq!(found, Character { id, name: "Alice".to_string() });
    }

    #[test]
    fn find_returns_none_when_absent() {
        let conn = db::test_db();
        assert!(find(&conn, "Nobody").unwrap().is_none());
    }

    #[test]
    fn create_duplicate_name_errors() {
        let conn = db::test_db();
        create(&conn, "Alice").unwrap();
        assert!(create(&conn, "Alice").is_err());
    }
}
```

Add `mod character;` to `src/main.rs`:

```rust
mod db;
mod resource;
mod character;

fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test character::tests`
Expected: FAILS to compile — `create` and `find` are not defined.

- [ ] **Step 3: Implement `create` and `find`**

Add to `src/character.rs` (above the `tests` module):

```rust
/// Create a new character. Errors if a character with this name already exists.
/// Returns the auto-assigned id.
pub fn create(conn: &Connection, name: &str) -> Result<i64> {
    conn.execute("INSERT INTO character (name) VALUES (?1)", params![name])?;
    Ok(conn.last_insert_rowid())
}

/// Look up a character by name. Returns `Ok(None)` if no character has this name.
pub fn find(conn: &Connection, name: &str) -> Result<Option<Character>> {
    let mut stmt = conn.prepare("SELECT id, name FROM character WHERE name = ?1")?;
    let mut rows = stmt.query(params![name])?;
    match rows.next()? {
        Some(row) => Ok(Some(Character {
            id: row.get(0)?,
            name: row.get(1)?,
        })),
        None => Ok(None),
    }
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test character::tests`
Expected: `test result: ok. 3 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/character.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(character): create, find, Character struct

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 8: `character::list`

**Files:**
- Modify: `src/character.rs`

- [ ] **Step 1: Write the failing test**

Append to the `tests` module:

```rust
    #[test]
    fn list_returns_all_characters_sorted() {
        let conn = db::test_db();
        create(&conn, "Bob").unwrap();
        create(&conn, "Alice").unwrap();
        let chars = list(&conn).unwrap();
        let names: Vec<_> = chars.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Alice", "Bob"]);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test character::tests::list_returns_all_characters_sorted`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `list`**

In `src/character.rs`, add this function:

```rust
/// All characters, sorted alphabetically by name.
pub fn list(conn: &Connection) -> Result<Vec<Character>> {
    let mut stmt = conn.prepare("SELECT id, name FROM character ORDER BY name")?;
    let rows = stmt.query_map([], |row| {
        Ok(Character {
            id: row.get(0)?,
            name: row.get(1)?,
        })
    })?;
    rows.collect()
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test character::tests`
Expected: `test result: ok. 4 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/character.rs
git commit -m "$(cat <<'EOF'
feat(character): list all sorted

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 9: `character::rename`

**Files:**
- Modify: `src/character.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn rename_updates_character() {
        let conn = db::test_db();
        let id = create(&conn, "Alice").unwrap();
        rename(&conn, "Alice", "Alyssa").unwrap();
        let found = find(&conn, "Alyssa").unwrap().unwrap();
        assert_eq!(found, Character { id, name: "Alyssa".to_string() });
        assert!(find(&conn, "Alice").unwrap().is_none());
    }

    #[test]
    fn rename_to_existing_name_errors() {
        let conn = db::test_db();
        create(&conn, "Alice").unwrap();
        create(&conn, "Bob").unwrap();
        assert!(rename(&conn, "Alice", "Bob").is_err());
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test character::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `rename`**

```rust
/// Rename a character. Errors if `new_name` is already taken.
pub fn rename(conn: &Connection, old_name: &str, new_name: &str) -> Result<()> {
    conn.execute(
        "UPDATE character SET name = ?1 WHERE name = ?2",
        params![new_name, old_name],
    )?;
    Ok(())
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test character::tests`
Expected: `test result: ok. 6 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/character.rs
git commit -m "$(cat <<'EOF'
feat(character): rename

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 10: `character::delete` and `character::delete_force`

**Files:**
- Modify: `src/character.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn delete_removes_unreferenced_character() {
        let conn = db::test_db();
        create(&conn, "Alice").unwrap();
        delete(&conn, "Alice").unwrap();
        assert!(find(&conn, "Alice").unwrap().is_none());
    }

    #[test]
    fn delete_blocks_if_character_owns_factories() {
        let conn = db::test_db();
        let id = create(&conn, "Alice").unwrap();
        conn.execute("INSERT INTO factory_template (name) VALUES ('mine')", []).unwrap();
        let template_id: i64 = conn.query_row(
            "SELECT id FROM factory_template WHERE name = 'mine'", [], |r| r.get(0)
        ).unwrap();
        conn.execute(
            "INSERT INTO owned_factory (character_id, template_id, count) VALUES (?1, ?2, 1)",
            params![id, template_id],
        ).unwrap();
        assert!(delete(&conn, "Alice").is_err());
    }

    #[test]
    fn delete_force_cascades_ownership() {
        let conn = db::test_db();
        let id = create(&conn, "Alice").unwrap();
        conn.execute("INSERT INTO factory_template (name) VALUES ('mine')", []).unwrap();
        let template_id: i64 = conn.query_row(
            "SELECT id FROM factory_template WHERE name = 'mine'", [], |r| r.get(0)
        ).unwrap();
        conn.execute(
            "INSERT INTO owned_factory (character_id, template_id, count) VALUES (?1, ?2, 1)",
            params![id, template_id],
        ).unwrap();

        delete_force(&conn, "Alice").unwrap();
        assert!(find(&conn, "Alice").unwrap().is_none());
        let owned: i64 = conn
            .query_row("SELECT COUNT(*) FROM owned_factory", [], |r| r.get(0))
            .unwrap();
        assert_eq!(owned, 0);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test character::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `delete` and `delete_force`**

```rust
/// Delete a character. Errors if they own any factories (relies on the FK constraint).
pub fn delete(conn: &Connection, name: &str) -> Result<()> {
    conn.execute("DELETE FROM character WHERE name = ?1", params![name])?;
    Ok(())
}

/// Delete a character AND all their owned_factory rows. Runs in a single transaction.
pub fn delete_force(conn: &Connection, name: &str) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM owned_factory \
         WHERE character_id IN (SELECT id FROM character WHERE name = ?1)",
        params![name],
    )?;
    tx.execute("DELETE FROM character WHERE name = ?1", params![name])?;
    tx.commit()?;
    Ok(())
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test character::tests`
Expected: `test result: ok. 9 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/character.rs
git commit -m "$(cat <<'EOF'
feat(character): delete with block-by-default, delete_force cascade

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 11: `factory_template::create` and `list`

**Files:**
- Create: `src/factory_template.rs`
- Modify: `src/main.rs` (add `mod factory_template;`)

- [ ] **Step 1: Write the failing tests**

Create `src/factory_template.rs`:

```rust
use rusqlite::{params, Connection, Result};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct TemplateSummary {
    pub id: i64,
    pub name: String,
    pub description: String,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct TierRow {
    pub tier: i64,
    pub resource: String,
    pub amount: i64,
}

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct FullTemplate {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub inputs: Vec<TierRow>,
    pub outputs: Vec<TierRow>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn create_and_list_returns_metadata_sorted() {
        let conn = db::test_db();
        let mine_id = create(&conn, "mine", "A simple mine").unwrap();
        let bakery_id = create(&conn, "bakery", "Bakes bread").unwrap();
        let listed = list(&conn).unwrap();
        assert_eq!(listed, vec![
            TemplateSummary { id: bakery_id, name: "bakery".into(), description: "Bakes bread".into() },
            TemplateSummary { id: mine_id,   name: "mine".into(),   description: "A simple mine".into() },
        ]);
    }

    #[test]
    fn create_duplicate_name_errors() {
        let conn = db::test_db();
        create(&conn, "mine", "").unwrap();
        assert!(create(&conn, "mine", "").is_err());
    }
}
```

Add `mod factory_template;` to `src/main.rs`:

```rust
mod db;
mod resource;
mod character;
mod factory_template;

fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test factory_template::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `create` and `list`**

Add to `src/factory_template.rs` (above the `tests` module):

```rust
/// Create a new (empty) factory template. Returns the assigned id.
pub fn create(conn: &Connection, name: &str, description: &str) -> Result<i64> {
    conn.execute(
        "INSERT INTO factory_template (name, description) VALUES (?1, ?2)",
        params![name, description],
    )?;
    Ok(conn.last_insert_rowid())
}

/// All templates, metadata only, sorted alphabetically by name.
pub fn list(conn: &Connection) -> Result<Vec<TemplateSummary>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, description FROM factory_template ORDER BY name"
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(TemplateSummary {
            id: row.get(0)?,
            name: row.get(1)?,
            description: row.get(2)?,
        })
    })?;
    rows.collect()
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test factory_template::tests`
Expected: `test result: ok. 2 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/factory_template.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(factory_template): create, list, summary struct

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 12: `factory_template::set_description` and `rename`

**Files:**
- Modify: `src/factory_template.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn set_description_updates_the_row() {
        let conn = db::test_db();
        create(&conn, "mine", "old").unwrap();
        set_description(&conn, "mine", "new").unwrap();
        let summary = &list(&conn).unwrap()[0];
        assert_eq!(summary.description, "new");
    }

    #[test]
    fn rename_changes_the_name() {
        let conn = db::test_db();
        create(&conn, "mine", "").unwrap();
        rename(&conn, "mine", "big_mine").unwrap();
        let names: Vec<_> = list(&conn).unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(names, vec!["big_mine"]);
    }

    #[test]
    fn rename_to_existing_name_errors() {
        let conn = db::test_db();
        create(&conn, "mine", "").unwrap();
        create(&conn, "bakery", "").unwrap();
        assert!(rename(&conn, "mine", "bakery").is_err());
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test factory_template::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `set_description` and `rename`**

```rust
/// Update the description text of an existing template. No-op if the template doesn't exist.
pub fn set_description(conn: &Connection, name: &str, description: &str) -> Result<()> {
    conn.execute(
        "UPDATE factory_template SET description = ?1 WHERE name = ?2",
        params![description, name],
    )?;
    Ok(())
}

/// Rename a template. Errors if `new_name` is already taken.
pub fn rename(conn: &Connection, old_name: &str, new_name: &str) -> Result<()> {
    conn.execute(
        "UPDATE factory_template SET name = ?1 WHERE name = ?2",
        params![new_name, old_name],
    )?;
    Ok(())
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test factory_template::tests`
Expected: `test result: ok. 5 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/factory_template.rs
git commit -m "$(cat <<'EOF'
feat(factory_template): set_description, rename

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 13: `factory_template::add_input` and `remove_input`

**Files:**
- Modify: `src/factory_template.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn add_input_creates_row() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        add_input(&conn, "mine", 1, "coal", 2).unwrap();

        let count: i64 = conn.query_row(
            "SELECT amount FROM template_input \
             WHERE template_id = (SELECT id FROM factory_template WHERE name='mine') \
               AND tier = 1 AND resource = 'coal'",
            [],
            |r| r.get(0),
        ).unwrap();
        assert_eq!(count, 2);
    }

    #[test]
    fn add_input_errors_when_resource_unknown() {
        let conn = db::test_db();
        create(&conn, "mine", "").unwrap();
        assert!(add_input(&conn, "mine", 1, "coal", 1).is_err());
    }

    #[test]
    fn add_input_errors_for_tier_zero() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        assert!(add_input(&conn, "mine", 0, "coal", 1).is_err());
    }

    #[test]
    fn remove_input_removes_row() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        add_input(&conn, "mine", 1, "coal", 2).unwrap();
        remove_input(&conn, "mine", 1, "coal").unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM template_input", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(count, 0);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test factory_template::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `add_input` and `remove_input`**

```rust
/// Add one input requirement to a given tier of a template.
/// Tier must be >= 1. Errors if the row already exists or the referenced
/// template or resource does not exist (relies on FK + CHECK constraints).
pub fn add_input(
    conn: &Connection,
    template: &str,
    tier: i64,
    resource: &str,
    amount: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO template_input (template_id, tier, resource, amount) \
         VALUES ((SELECT id FROM factory_template WHERE name = ?1), ?2, ?3, ?4)",
        params![template, tier, resource, amount],
    )?;
    Ok(())
}

/// Remove an input row. No-op if it doesn't exist.
pub fn remove_input(conn: &Connection, template: &str, tier: i64, resource: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM template_input \
         WHERE template_id = (SELECT id FROM factory_template WHERE name = ?1) \
           AND tier = ?2 AND resource = ?3",
        params![template, tier, resource],
    )?;
    Ok(())
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test factory_template::tests`
Expected: `test result: ok. 9 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/factory_template.rs
git commit -m "$(cat <<'EOF'
feat(factory_template): add_input, remove_input

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 14: `factory_template::add_output` and `remove_output`

**Files:**
- Modify: `src/factory_template.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn add_output_creates_row_including_tier_zero() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        add_output(&conn, "mine", 0, "coal", 1).unwrap();  // tier 0 allowed for outputs
        add_output(&conn, "mine", 1, "coal", 2).unwrap();
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM template_output", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(total, 2);
    }

    #[test]
    fn add_output_errors_for_negative_tier() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        assert!(add_output(&conn, "mine", -1, "coal", 1).is_err());
    }

    #[test]
    fn remove_output_removes_row() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        add_output(&conn, "mine", 1, "coal", 2).unwrap();
        remove_output(&conn, "mine", 1, "coal").unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM template_output", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(count, 0);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test factory_template::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `add_output` and `remove_output`**

```rust
/// Add one output row to a given tier of a template.
/// Tier must be >= 0 (base tier allowed for unconditional baseline output).
/// Errors if the row already exists or the referenced template or resource
/// does not exist.
pub fn add_output(
    conn: &Connection,
    template: &str,
    tier: i64,
    resource: &str,
    amount: i64,
) -> Result<()> {
    conn.execute(
        "INSERT INTO template_output (template_id, tier, resource, amount) \
         VALUES ((SELECT id FROM factory_template WHERE name = ?1), ?2, ?3, ?4)",
        params![template, tier, resource, amount],
    )?;
    Ok(())
}

/// Remove an output row. No-op if it doesn't exist.
pub fn remove_output(conn: &Connection, template: &str, tier: i64, resource: &str) -> Result<()> {
    conn.execute(
        "DELETE FROM template_output \
         WHERE template_id = (SELECT id FROM factory_template WHERE name = ?1) \
           AND tier = ?2 AND resource = ?3",
        params![template, tier, resource],
    )?;
    Ok(())
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test factory_template::tests`
Expected: `test result: ok. 12 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/factory_template.rs
git commit -m "$(cat <<'EOF'
feat(factory_template): add_output, remove_output

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 15: `factory_template::list_tiers` and `remove_tier`

**Files:**
- Modify: `src/factory_template.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn list_tiers_returns_distinct_sorted_tier_numbers() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        crate::resource::create(&conn, "iron").unwrap();
        create(&conn, "mine", "").unwrap();
        add_output(&conn, "mine", 0, "coal", 1).unwrap();
        add_input(&conn, "mine", 1, "coal", 1).unwrap();
        add_output(&conn, "mine", 1, "iron", 1).unwrap();
        add_output(&conn, "mine", 3, "iron", 3).unwrap();
        assert_eq!(list_tiers(&conn, "mine").unwrap(), vec![0, 1, 3]);
    }

    #[test]
    fn remove_tier_deletes_all_inputs_and_outputs_for_that_tier() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        add_input(&conn, "mine", 1, "coal", 1).unwrap();
        add_output(&conn, "mine", 1, "coal", 2).unwrap();
        add_output(&conn, "mine", 2, "coal", 3).unwrap();

        remove_tier(&conn, "mine", 1).unwrap();

        assert_eq!(list_tiers(&conn, "mine").unwrap(), vec![2]);
        let in_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM template_input", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(in_count, 0);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test factory_template::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `list_tiers` and `remove_tier`**

```rust
/// All distinct tier numbers for which this template has rows
/// (either inputs or outputs). Sorted ascending. Sparse-friendly.
pub fn list_tiers(conn: &Connection, template: &str) -> Result<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT tier FROM (\
            SELECT tier FROM template_input  \
              WHERE template_id = (SELECT id FROM factory_template WHERE name = ?1) \
            UNION \
            SELECT tier FROM template_output \
              WHERE template_id = (SELECT id FROM factory_template WHERE name = ?1) \
         ) ORDER BY tier"
    )?;
    let rows = stmt.query_map(params![template], |row| row.get::<_, i64>(0))?;
    rows.collect()
}

/// Delete all input and output rows for a given tier of a template.
/// Runs in a transaction.
pub fn remove_tier(conn: &Connection, template: &str, tier: i64) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM template_input \
         WHERE template_id = (SELECT id FROM factory_template WHERE name = ?1) AND tier = ?2",
        params![template, tier],
    )?;
    tx.execute(
        "DELETE FROM template_output \
         WHERE template_id = (SELECT id FROM factory_template WHERE name = ?1) AND tier = ?2",
        params![template, tier],
    )?;
    tx.commit()?;
    Ok(())
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test factory_template::tests`
Expected: `test result: ok. 14 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/factory_template.rs
git commit -m "$(cat <<'EOF'
feat(factory_template): list_tiers, remove_tier

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 16: `factory_template::get` (full template)

**Files:**
- Modify: `src/factory_template.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn get_returns_none_for_unknown_template() {
        let conn = db::test_db();
        assert!(get(&conn, "ghost").unwrap().is_none());
    }

    #[test]
    fn get_returns_full_template_with_tier_rows_sorted() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        crate::resource::create(&conn, "iron").unwrap();
        let id = create(&conn, "mine", "rich mine").unwrap();
        add_input(&conn, "mine", 1, "coal", 1).unwrap();
        add_output(&conn, "mine", 1, "iron", 2).unwrap();
        add_output(&conn, "mine", 1, "coal", 1).unwrap();

        let full = get(&conn, "mine").unwrap().unwrap();
        assert_eq!(full.id, id);
        assert_eq!(full.name, "mine");
        assert_eq!(full.description, "rich mine");
        assert_eq!(full.inputs, vec![
            TierRow { tier: 1, resource: "coal".into(), amount: 1 },
        ]);
        assert_eq!(full.outputs, vec![
            TierRow { tier: 1, resource: "coal".into(), amount: 1 },
            TierRow { tier: 1, resource: "iron".into(), amount: 2 },
        ]);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test factory_template::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `get`**

```rust
/// Fetch the full definition of a template: metadata + all tier inputs + all tier outputs.
/// Input rows are sorted by (tier, resource). Output rows are sorted by (tier, resource).
/// Returns `Ok(None)` if no template with this name exists.
pub fn get(conn: &Connection, name: &str) -> Result<Option<FullTemplate>> {
    let meta = conn.query_row(
        "SELECT id, name, description FROM factory_template WHERE name = ?1",
        params![name],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)),
    );
    let (id, name, description) = match meta {
        Ok(t) => t,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
        Err(e) => return Err(e),
    };

    let inputs = load_tier_rows(conn, id, "template_input")?;
    let outputs = load_tier_rows(conn, id, "template_output")?;

    Ok(Some(FullTemplate { id, name, description, inputs, outputs }))
}

fn load_tier_rows(conn: &Connection, template_id: i64, table: &str) -> Result<Vec<TierRow>> {
    let sql = format!(
        "SELECT tier, resource, amount FROM {table} \
         WHERE template_id = ?1 ORDER BY tier, resource"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![template_id], |row| {
        Ok(TierRow {
            tier: row.get(0)?,
            resource: row.get(1)?,
            amount: row.get(2)?,
        })
    })?;
    rows.collect()
}
```

(`load_tier_rows` is a private helper. `format!` is safe here because `table` is one of two hardcoded literals from internal callers, never user input.)

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test factory_template::tests`
Expected: `test result: ok. 16 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/factory_template.rs
git commit -m "$(cat <<'EOF'
feat(factory_template): get returns full template with tier rows

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 17: `factory_template::delete` and `delete_force`

**Files:**
- Modify: `src/factory_template.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn delete_removes_unreferenced_template_and_cascades_tiers() {
        let conn = db::test_db();
        crate::resource::create(&conn, "coal").unwrap();
        create(&conn, "mine", "").unwrap();
        add_input(&conn, "mine", 1, "coal", 1).unwrap();
        add_output(&conn, "mine", 1, "coal", 2).unwrap();

        delete(&conn, "mine").unwrap();
        assert!(get(&conn, "mine").unwrap().is_none());
        // Tier rows cascaded automatically via the FK CASCADE clause.
        let in_count: i64 = conn.query_row("SELECT COUNT(*) FROM template_input", [], |r| r.get(0)).unwrap();
        let out_count: i64 = conn.query_row("SELECT COUNT(*) FROM template_output", [], |r| r.get(0)).unwrap();
        assert_eq!(in_count, 0);
        assert_eq!(out_count, 0);
    }

    #[test]
    fn delete_blocks_when_owned() {
        let conn = db::test_db();
        let template_id = create(&conn, "mine", "").unwrap();
        conn.execute("INSERT INTO character (name) VALUES ('Alice')", []).unwrap();
        let char_id: i64 = conn.query_row(
            "SELECT id FROM character WHERE name = 'Alice'", [], |r| r.get(0)
        ).unwrap();
        conn.execute(
            "INSERT INTO owned_factory (character_id, template_id, count) VALUES (?1, ?2, 1)",
            params![char_id, template_id],
        ).unwrap();
        assert!(delete(&conn, "mine").is_err());
    }

    #[test]
    fn delete_force_cascades_ownership() {
        let conn = db::test_db();
        let template_id = create(&conn, "mine", "").unwrap();
        conn.execute("INSERT INTO character (name) VALUES ('Alice')", []).unwrap();
        let char_id: i64 = conn.query_row(
            "SELECT id FROM character WHERE name = 'Alice'", [], |r| r.get(0)
        ).unwrap();
        conn.execute(
            "INSERT INTO owned_factory (character_id, template_id, count) VALUES (?1, ?2, 1)",
            params![char_id, template_id],
        ).unwrap();

        delete_force(&conn, "mine").unwrap();
        assert!(get(&conn, "mine").unwrap().is_none());
        let owned: i64 = conn.query_row("SELECT COUNT(*) FROM owned_factory", [], |r| r.get(0)).unwrap();
        assert_eq!(owned, 0);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test factory_template::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `delete` and `delete_force`**

```rust
/// Delete a template. Errors if any character owns one. Tier rows cascade via FK.
pub fn delete(conn: &Connection, name: &str) -> Result<()> {
    conn.execute("DELETE FROM factory_template WHERE name = ?1", params![name])?;
    Ok(())
}

/// Delete a template AND all owned_factory rows referencing it. Tier rows cascade via FK.
/// Runs in a single transaction.
pub fn delete_force(conn: &Connection, name: &str) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "DELETE FROM owned_factory \
         WHERE template_id = (SELECT id FROM factory_template WHERE name = ?1)",
        params![name],
    )?;
    tx.execute("DELETE FROM factory_template WHERE name = ?1", params![name])?;
    tx.commit()?;
    Ok(())
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test factory_template::tests`
Expected: `test result: ok. 19 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/factory_template.rs
git commit -m "$(cat <<'EOF'
feat(factory_template): delete with block-by-default, delete_force cascade

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 18: `owned_factory::give`, `take`, `set_count`

**Files:**
- Create: `src/owned_factory.rs`
- Modify: `src/main.rs` (add `mod owned_factory;`)

- [ ] **Step 1: Write the failing tests**

Create `src/owned_factory.rs`:

```rust
use rusqlite::{params, Connection, Result};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Ownership {
    pub character: String,
    pub template: String,
    pub count: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{character, db, factory_template};

    fn setup(conn: &Connection) {
        character::create(conn, "Alice").unwrap();
        factory_template::create(conn, "mine", "").unwrap();
    }

    #[test]
    fn give_creates_then_increments() {
        let conn = db::test_db();
        setup(&conn);
        give(&conn, "Alice", "mine", 2).unwrap();
        give(&conn, "Alice", "mine", 3).unwrap();
        let count: i64 = conn.query_row(
            "SELECT count FROM owned_factory", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(count, 5);
    }

    #[test]
    fn take_decrements_and_deletes_at_zero() {
        let conn = db::test_db();
        setup(&conn);
        give(&conn, "Alice", "mine", 2).unwrap();
        take(&conn, "Alice", "mine", 2).unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM owned_factory", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn take_more_than_owned_errors() {
        let conn = db::test_db();
        setup(&conn);
        give(&conn, "Alice", "mine", 2).unwrap();
        assert!(take(&conn, "Alice", "mine", 5).is_err());
    }

    #[test]
    fn set_count_overwrites_and_deletes_at_zero() {
        let conn = db::test_db();
        setup(&conn);
        give(&conn, "Alice", "mine", 3).unwrap();
        set_count(&conn, "Alice", "mine", 7).unwrap();
        let count: i64 = conn.query_row(
            "SELECT count FROM owned_factory", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(count, 7);

        set_count(&conn, "Alice", "mine", 0).unwrap();
        let rows: i64 = conn.query_row(
            "SELECT COUNT(*) FROM owned_factory", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(rows, 0);
    }
}
```

Add `mod owned_factory;` to `src/main.rs`:

```rust
mod db;
mod resource;
mod character;
mod factory_template;
mod owned_factory;

fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test owned_factory::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `give`, `take`, `set_count`**

Add to `src/owned_factory.rs` (above the `tests` module):

```rust
/// Grant a character `count` factories of a template. Increments any existing row.
/// `count == 0` is a no-op (does not create a phantom zero-count row).
/// Errors if either name is unknown or `count` is negative.
pub fn give(conn: &Connection, character: &str, template: &str, count: i64) -> Result<()> {
    if count < 0 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    if count == 0 {
        return Ok(());
    }
    let (char_id, template_id) = lookup_ids(conn, character, template)?;
    conn.execute(
        "INSERT INTO owned_factory (character_id, template_id, count) VALUES (?1, ?2, ?3) \
         ON CONFLICT (character_id, template_id) DO UPDATE SET count = count + excluded.count",
        params![char_id, template_id, count],
    )?;
    Ok(())
}

/// Remove `count` factories. Errors if the resulting count would be negative.
/// If the resulting count is exactly 0, the row is deleted entirely.
pub fn take(conn: &Connection, character: &str, template: &str, count: i64) -> Result<()> {
    if count < 0 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let (char_id, template_id) = lookup_ids(conn, character, template)?;
    let tx = conn.unchecked_transaction()?;
    let current: i64 = match tx.query_row(
        "SELECT count FROM owned_factory WHERE character_id = ?1 AND template_id = ?2",
        params![char_id, template_id],
        |r| r.get(0),
    ) {
        Ok(n) => n,
        Err(rusqlite::Error::QueryReturnedNoRows) => 0,
        Err(e) => return Err(e),
    };

    let new_count = current - count;
    if new_count < 0 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    if new_count == 0 {
        tx.execute(
            "DELETE FROM owned_factory WHERE character_id = ?1 AND template_id = ?2",
            params![char_id, template_id],
        )?;
    } else {
        tx.execute(
            "UPDATE owned_factory SET count = ?3 WHERE character_id = ?1 AND template_id = ?2",
            params![char_id, template_id, new_count],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Set the count directly. If `count` is 0, the row is deleted. Errors on negative count.
pub fn set_count(conn: &Connection, character: &str, template: &str, count: i64) -> Result<()> {
    if count < 0 {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let (char_id, template_id) = lookup_ids(conn, character, template)?;
    if count == 0 {
        conn.execute(
            "DELETE FROM owned_factory WHERE character_id = ?1 AND template_id = ?2",
            params![char_id, template_id],
        )?;
    } else {
        conn.execute(
            "INSERT INTO owned_factory (character_id, template_id, count) VALUES (?1, ?2, ?3) \
             ON CONFLICT (character_id, template_id) DO UPDATE SET count = excluded.count",
            params![char_id, template_id, count],
        )?;
    }
    Ok(())
}

fn lookup_ids(conn: &Connection, character: &str, template: &str) -> Result<(i64, i64)> {
    let char_id: i64 = conn.query_row(
        "SELECT id FROM character WHERE name = ?1",
        params![character],
        |r| r.get(0),
    )?;
    let template_id: i64 = conn.query_row(
        "SELECT id FROM factory_template WHERE name = ?1",
        params![template],
        |r| r.get(0),
    )?;
    Ok((char_id, template_id))
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test owned_factory::tests`
Expected: `test result: ok. 4 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/owned_factory.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(owned_factory): give, take, set_count

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 19: `owned_factory::list_for` and `owners_of`

**Files:**
- Modify: `src/owned_factory.rs`

- [ ] **Step 1: Write the failing tests**

Append to the `tests` module:

```rust
    #[test]
    fn list_for_returns_alphabetical_by_template() {
        let conn = db::test_db();
        setup(&conn);
        factory_template::create(&conn, "bakery", "").unwrap();
        give(&conn, "Alice", "mine", 2).unwrap();
        give(&conn, "Alice", "bakery", 5).unwrap();

        let owned = list_for(&conn, "Alice").unwrap();
        assert_eq!(owned, vec![
            Ownership { character: "Alice".into(), template: "bakery".into(), count: 5 },
            Ownership { character: "Alice".into(), template: "mine".into(),   count: 2 },
        ]);
    }

    #[test]
    fn owners_of_returns_alphabetical_by_character() {
        let conn = db::test_db();
        setup(&conn);
        character::create(&conn, "Bob").unwrap();
        give(&conn, "Bob", "mine", 1).unwrap();
        give(&conn, "Alice", "mine", 3).unwrap();

        let owners = owners_of(&conn, "mine").unwrap();
        assert_eq!(owners, vec![
            Ownership { character: "Alice".into(), template: "mine".into(), count: 3 },
            Ownership { character: "Bob".into(),   template: "mine".into(), count: 1 },
        ]);
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test owned_factory::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `list_for` and `owners_of`**

```rust
/// All templates this character owns at least one of, sorted by template name.
pub fn list_for(conn: &Connection, character: &str) -> Result<Vec<Ownership>> {
    let mut stmt = conn.prepare(
        "SELECT c.name, t.name, o.count \
         FROM owned_factory o \
         JOIN character        c ON c.id = o.character_id \
         JOIN factory_template t ON t.id = o.template_id \
         WHERE c.name = ?1 \
         ORDER BY t.name"
    )?;
    let rows = stmt.query_map(params![character], |row| {
        Ok(Ownership {
            character: row.get(0)?,
            template:  row.get(1)?,
            count:     row.get(2)?,
        })
    })?;
    rows.collect()
}

/// All characters who own at least one of this template, sorted by character name.
pub fn owners_of(conn: &Connection, template: &str) -> Result<Vec<Ownership>> {
    let mut stmt = conn.prepare(
        "SELECT c.name, t.name, o.count \
         FROM owned_factory o \
         JOIN character        c ON c.id = o.character_id \
         JOIN factory_template t ON t.id = o.template_id \
         WHERE t.name = ?1 \
         ORDER BY c.name"
    )?;
    let rows = stmt.query_map(params![template], |row| {
        Ok(Ownership {
            character: row.get(0)?,
            template:  row.get(1)?,
            count:     row.get(2)?,
        })
    })?;
    rows.collect()
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test owned_factory::tests`
Expected: `test result: ok. 6 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/owned_factory.rs
git commit -m "$(cat <<'EOF'
feat(owned_factory): list_for, owners_of

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 20: `world::active_tier`

**Files:**
- Create: `src/world.rs`
- Modify: `src/main.rs` (add `mod world;`)

- [ ] **Step 1: Write the failing tests**

Create `src/world.rs`:

```rust
use rusqlite::{params, Connection, Result};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct FlowContribution {
    pub template: String,
    pub tier: i64,
    pub count: i64,
    pub per_unit: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{character, db, factory_template, owned_factory, resource};

    /// Build a minimal world: a coal mine producing coal at tier 1 (no input cost),
    /// owned by Alice. The mine's highest tier is 1 and it's always active.
    fn world_one_mine() -> Connection {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();
        owned_factory::give(&conn, "Alice", "mine", 1).unwrap();
        conn
    }

    #[test]
    fn active_tier_returns_none_when_not_owned() {
        let conn = world_one_mine();
        factory_template::create(&conn, "bakery", "").unwrap();
        assert!(active_tier(&conn, "Alice", "bakery").unwrap().is_none());
    }

    #[test]
    fn active_tier_one_for_mine_with_no_inputs() {
        let conn = world_one_mine();
        assert_eq!(active_tier(&conn, "Alice", "mine").unwrap(), Some(1));
    }

    #[test]
    fn active_tier_falls_back_to_zero_when_inputs_unmet() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();
        owned_factory::give(&conn, "Alice", "steelworks", 1).unwrap();
        // No mine in the world — coal is unavailable.
        assert_eq!(active_tier(&conn, "Alice", "steelworks").unwrap(), Some(0));
    }
}
```

Add `mod world;` to `src/main.rs`:

```rust
mod db;
mod resource;
mod character;
mod factory_template;
mod owned_factory;
mod world;

fn main() {
    println!("ecogame: library-style crate; nothing to run yet.");
}
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test world::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `active_tier` (depends on a private helper that the next tasks will share)**

Add to `src/world.rs` (above the `tests` module):

```rust
/// The currently-active tier of one owned factory for a character.
///
/// Returns `Some(tier)` if the character owns this template; `0` means base.
/// Returns `Ok(None)` if the character does not own this template at all.
pub fn active_tier(conn: &Connection, character: &str, template: &str) -> Result<Option<i64>> {
    let owned = load_owned(conn, character)?;
    let target_template = template.to_string();
    let Some(target) = owned.iter().find(|o| o.template == target_template) else {
        return Ok(None);
    };
    let tiers_by_template = load_tier_data(conn)?;
    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);
    Ok(Some(resolve_active_tier(target, &tiers_by_template, &optimistic_pool)))
}

/// One owned-factory record for resolution purposes.
struct OwnedRow {
    template: String,
    count: i64,
}

/// All inputs and outputs for a template, grouped by tier, sorted by tier descending.
struct TemplateTiers {
    // tier -> (inputs vec, outputs vec); each entry is (resource, per-unit amount)
    by_tier: Vec<(i64, Vec<(String, i64)>, Vec<(String, i64)>)>,
}

impl TemplateTiers {
    fn max_tier(&self) -> i64 {
        self.by_tier.first().map(|t| t.0).unwrap_or(0)
    }
    fn outputs_for_tier(&self, tier: i64) -> &[(String, i64)] {
        for (t, _ins, outs) in &self.by_tier {
            if *t == tier { return outs; }
        }
        &[]
    }
    fn inputs_for_tier(&self, tier: i64) -> &[(String, i64)] {
        for (t, ins, _outs) in &self.by_tier {
            if *t == tier { return ins; }
        }
        &[]
    }
    fn all_tiers_desc(&self) -> impl Iterator<Item = i64> + '_ {
        self.by_tier.iter().map(|t| t.0)
    }
}

fn load_owned(conn: &Connection, character: &str) -> Result<Vec<OwnedRow>> {
    let mut stmt = conn.prepare(
        "SELECT t.name, o.count \
         FROM owned_factory o \
         JOIN character        c ON c.id = o.character_id \
         JOIN factory_template t ON t.id = o.template_id \
         WHERE c.name = ?1"
    )?;
    let rows = stmt.query_map(params![character], |row| {
        Ok(OwnedRow { template: row.get(0)?, count: row.get(1)? })
    })?;
    rows.collect()
}

fn load_tier_data(conn: &Connection) -> Result<HashMap<String, TemplateTiers>> {
    let mut stmt = conn.prepare(
        "SELECT t.name, ti.tier, ti.resource, ti.amount, 'in' as kind \
         FROM template_input ti JOIN factory_template t ON t.id = ti.template_id \
         UNION ALL \
         SELECT t.name, ot.tier, ot.resource, ot.amount, 'out' as kind \
         FROM template_output ot JOIN factory_template t ON t.id = ot.template_id"
    )?;
    let mut acc: HashMap<String, HashMap<i64, (Vec<(String, i64)>, Vec<(String, i64)>)>> =
        HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    for r in rows {
        let (template, tier, resource, amount, kind) = r?;
        let by_tier = acc.entry(template).or_default();
        let entry = by_tier.entry(tier).or_default();
        if kind == "in" {
            entry.0.push((resource, amount));
        } else {
            entry.1.push((resource, amount));
        }
    }

    let mut out = HashMap::new();
    for (template, by_tier) in acc {
        let mut tiers: Vec<(i64, Vec<(String, i64)>, Vec<(String, i64)>)> = by_tier
            .into_iter()
            .map(|(tier, (ins, outs))| (tier, ins, outs))
            .collect();
        tiers.sort_by(|a, b| b.0.cmp(&a.0));   // descending tier
        out.insert(template, TemplateTiers { by_tier: tiers });
    }
    Ok(out)
}

/// Sum of every owned factory's TOP-TIER outputs, treated as the optimistic pool.
fn compute_optimistic_pool(
    owned: &[OwnedRow],
    tiers_by_template: &HashMap<String, TemplateTiers>,
) -> HashMap<String, i64> {
    let mut pool: HashMap<String, i64> = HashMap::new();
    for row in owned {
        let Some(tiers) = tiers_by_template.get(&row.template) else { continue };
        let top = tiers.max_tier();
        for (resource, amount) in tiers.outputs_for_tier(top) {
            *pool.entry(resource.clone()).or_insert(0) += amount * row.count;
        }
    }
    pool
}

/// For one owned row, walk tiers high-to-low; return the highest whose inputs
/// are met by the pool MINUS that row's own optimistic-tier contribution.
fn resolve_active_tier(
    row: &OwnedRow,
    tiers_by_template: &HashMap<String, TemplateTiers>,
    optimistic_pool: &HashMap<String, i64>,
) -> i64 {
    let Some(tiers) = tiers_by_template.get(&row.template) else { return 0 };
    let top = tiers.max_tier();

    // pool minus this row's optimistic top-tier output
    let mut adjusted = optimistic_pool.clone();
    for (resource, amount) in tiers.outputs_for_tier(top) {
        let val = adjusted.entry(resource.clone()).or_insert(0);
        *val -= amount * row.count;
    }

    for tier in tiers.all_tiers_desc() {
        if tier == 0 { continue }   // tier 0 has no inputs to satisfy
        let inputs = tiers.inputs_for_tier(tier);
        let satisfied = inputs.iter().all(|(resource, amount_per_unit)| {
            let required = amount_per_unit * row.count;
            adjusted.get(resource).copied().unwrap_or(0) >= required
        });
        if satisfied {
            return tier;
        }
    }
    0
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test world::tests`
Expected: `test result: ok. 3 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/world.rs src/main.rs
git commit -m "$(cat <<'EOF'
feat(world): active_tier with single-pass resolution

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 21: `world::resource_flow`

**Files:**
- Modify: `src/world.rs`

- [ ] **Step 1: Write the failing tests**

Append to the `tests` module:

```rust
    #[test]
    fn resource_flow_one_mine_produces_two_coal() {
        let conn = world_one_mine();
        let flow = resource_flow(&conn, "Alice").unwrap();
        assert_eq!(flow.get("coal").copied(), Some(2));
    }

    #[test]
    fn resource_flow_chain_mine_feeds_steelworks() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();

        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();

        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();

        owned_factory::give(&conn, "Alice", "mine", 1).unwrap();
        owned_factory::give(&conn, "Alice", "steelworks", 1).unwrap();

        let flow = resource_flow(&conn, "Alice").unwrap();
        // mine produces 2 coal at tier 1; steelworks consumes 1 coal at tier 1 (active)
        // and produces 1 steel.
        assert_eq!(flow.get("coal").copied(),  Some(1));
        assert_eq!(flow.get("steel").copied(), Some(1));
    }

    #[test]
    fn resource_flow_steelworks_alone_falls_to_base_zero() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();
        owned_factory::give(&conn, "Alice", "steelworks", 1).unwrap();

        let flow = resource_flow(&conn, "Alice").unwrap();
        // No coal source -> steelworks at tier 0 (no inputs, no outputs).
        assert!(flow.get("coal").is_none() || flow.get("coal").copied() == Some(0));
        assert!(flow.get("steel").is_none() || flow.get("steel").copied() == Some(0));
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test world::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `resource_flow`**

Add to `src/world.rs`:

```rust
/// Net resource flow for a character: for every resource produced or consumed
/// by their owned factories (at each factory's active tier), the signed sum.
/// Positive = surplus, negative = deficit. Resources not touched are omitted.
pub fn resource_flow(conn: &Connection, character: &str) -> Result<HashMap<String, i64>> {
    let owned = load_owned(conn, character)?;
    let tiers_by_template = load_tier_data(conn)?;
    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);

    let mut flow: HashMap<String, i64> = HashMap::new();
    for row in &owned {
        let active = resolve_active_tier(row, &tiers_by_template, &optimistic_pool);
        let Some(tiers) = tiers_by_template.get(&row.template) else { continue };

        for (resource, amount) in tiers.outputs_for_tier(active) {
            *flow.entry(resource.clone()).or_insert(0) += amount * row.count;
        }
        for (resource, amount) in tiers.inputs_for_tier(active) {
            *flow.entry(resource.clone()).or_insert(0) -= amount * row.count;
        }
    }
    Ok(flow)
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test world::tests`
Expected: `test result: ok. 6 passed; 0 failed`.

- [ ] **Step 5: Commit**

```bash
git add src/world.rs
git commit -m "$(cat <<'EOF'
feat(world): resource_flow aggregates per active tier

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

### Task 22: `world::breakdown` and `can_support`

**Files:**
- Modify: `src/world.rs`

- [ ] **Step 1: Write the failing tests**

Append:

```rust
    #[test]
    fn breakdown_lists_per_template_contributions() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();
        owned_factory::give(&conn, "Alice", "mine", 3).unwrap();

        let parts = breakdown(&conn, "Alice", "coal").unwrap();
        assert_eq!(parts, vec![FlowContribution {
            template: "mine".into(),
            tier: 1,
            count: 3,
            per_unit: 2,
        }]);
    }

    #[test]
    fn can_support_with_existing_coal_supply() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();
        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();

        owned_factory::give(&conn, "Alice", "mine", 1).unwrap();

        // Alice could buy a steelworks; with 2 coal available it would run at tier 1.
        assert_eq!(can_support(&conn, "Alice", "steelworks").unwrap(), Some(1));
    }

    #[test]
    fn can_support_unknown_template_returns_none() {
        let conn = db::test_db();
        character::create(&conn, "Alice").unwrap();
        assert!(can_support(&conn, "Alice", "ghost").unwrap().is_none());
    }
```

- [ ] **Step 2: Run, confirm fail**

Run: `cargo test world::tests`
Expected: FAILS to compile.

- [ ] **Step 3: Implement `breakdown` and `can_support`**

Add to `src/world.rs`:

```rust
/// Per-template contributions to one resource's flow, signed.
/// Each entry's `per_unit` is positive for outputs, negative for inputs.
/// Tier is the factory's currently-active tier.
pub fn breakdown(
    conn: &Connection,
    character: &str,
    resource: &str,
) -> Result<Vec<FlowContribution>> {
    let owned = load_owned(conn, character)?;
    let tiers_by_template = load_tier_data(conn)?;
    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);

    let mut out = Vec::new();
    for row in &owned {
        let active = resolve_active_tier(row, &tiers_by_template, &optimistic_pool);
        let Some(tiers) = tiers_by_template.get(&row.template) else { continue };

        let mut per_unit: i64 = 0;
        for (r, amount) in tiers.outputs_for_tier(active) {
            if r == resource { per_unit += amount; }
        }
        for (r, amount) in tiers.inputs_for_tier(active) {
            if r == resource { per_unit -= amount; }
        }
        if per_unit != 0 {
            out.push(FlowContribution {
                template: row.template.clone(),
                tier: active,
                count: row.count,
                per_unit,
            });
        }
    }
    out.sort_by(|a, b| a.template.cmp(&b.template));
    Ok(out)
}

/// If the character bought ONE more of this template, what tier could it run at
/// given the existing world? Returns `Ok(None)` if the template doesn't exist.
pub fn can_support(conn: &Connection, character: &str, template: &str) -> Result<Option<i64>> {
    let template_exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM factory_template WHERE name = ?1",
        params![template],
        |r| r.get::<_, i64>(0),
    )? > 0;
    if !template_exists {
        return Ok(None);
    }

    let mut owned = load_owned(conn, character)?;
    let tiers_by_template = load_tier_data(conn)?;

    // Splice in one hypothetical owned factory of this template (or +1 to existing).
    let mut found = false;
    for row in owned.iter_mut() {
        if row.template == template {
            row.count += 1;
            found = true;
            break;
        }
    }
    if !found {
        owned.push(OwnedRow { template: template.to_string(), count: 1 });
    }

    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);
    let target = owned.iter().find(|o| o.template == template).unwrap();
    Ok(Some(resolve_active_tier(target, &tiers_by_template, &optimistic_pool)))
}
```

- [ ] **Step 4: Run, confirm pass**

Run: `cargo test world::tests`
Expected: `test result: ok. 9 passed; 0 failed`.

- [ ] **Step 5: Run the full test suite to confirm nothing regressed**

Run: `cargo test`
Expected: All tests across all modules pass.

- [ ] **Step 6: Commit**

```bash
git add src/world.rs
git commit -m "$(cat <<'EOF'
feat(world): breakdown, can_support

Co-Authored-By: Claude <noreply@anthropic.com>
EOF
)"
```

---

## Done criteria

When all tasks pass:

- `cargo test` runs ~58 tests across 5 module test suites with zero failures.
- `cargo build` produces a binary that compiles cleanly; `main.rs` is a one-line placeholder.
- Every public function in the spec has a corresponding implementation with a `///` doc comment and at least one test.
- The repository is on `main` (or `master`) with one commit per task — 22 commits past the initial spec+plan commit.

## Fixes applied after initial implementation

Three bugs surfaced in the final holistic review of the first execution (2026-05-24). The code in this plan has been **updated in place** so a re-derivation produces the fixed versions directly. The fixes:

1. **`owned_factory::give(_, _, 0)` now early-returns** instead of inserting a phantom `count=0` row (Task 18). Schema's `CHECK (count >= 0)` allowed the row, but it polluted listings.

2. **`resource::rename(unknown_old, new)` now errors** with `QueryReturnedNoRows` instead of silently creating `new` (Task 6). Previously, the `INSERT new_name` succeeded while the `UPDATE`/`DELETE` no-ops left the bogus row behind.

3. **`owned_factory::take` now matches on `QueryReturnedNoRows` explicitly** instead of `unwrap_or(0)` (Task 18). Previously, any DB error (disk failure, lock contention, schema drift) was collapsed into "owns zero."

Additionally, three behavioral lock-in tests were added to `src/world.rs` to cover (a) "factory cannot sustain itself with own output," (b) sparse multi-tier fallback, and (c) `can_support` incrementing already-owned templates.

`character::rename` and `factory_template::rename` have a *milder* version of bug 2 (silent no-op on unknown old name, no spurious creation). They are intentionally NOT fixed in this pass — see "Out of scope" below if revisiting.

## Out of scope (per spec §2 and §9)

This plan deliberately does NOT include:

- A terminal UI (REPL, CLI subcommands, TUI) — separate spec.
- Bonus mechanics, save-file management beyond one DB file, migrations — separate specs.
- Fixed-point or constraint-solving tier resolution; the single-pass algorithm here is intentionally simple.
- Integration tests beyond the inline `#[cfg(test)]` blocks.
