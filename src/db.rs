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
