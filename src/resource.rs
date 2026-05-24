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

/// All registered resource names, sorted alphabetically.
pub fn list(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM resource ORDER BY name")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    rows.collect()
}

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

    #[test]
    fn list_returns_all_resources_sorted() {
        let conn = db::test_db();
        create(&conn, "iron").unwrap();
        create(&conn, "coal").unwrap();
        create(&conn, "wood").unwrap();
        assert_eq!(list(&conn).unwrap(), vec!["coal", "iron", "wood"]);
    }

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

    #[test]
    fn rename_unknown_resource_errors_and_does_not_create() {
        let conn = db::test_db();
        let result = rename(&conn, "ghost", "anthracite");
        assert!(result.is_err(), "renaming an unknown resource must error");
        assert!(
            !exists(&conn, "anthracite").unwrap(),
            "rename must not silently create the target name"
        );
        assert!(!exists(&conn, "ghost").unwrap(), "and old name still doesn't exist");
    }
}
