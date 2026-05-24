use rusqlite::{params, Connection, Result};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Character {
    pub id: i64,
    pub name: String,
}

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

/// Rename a character. Errors if `new_name` is already taken.
pub fn rename(conn: &Connection, old_name: &str, new_name: &str) -> Result<()> {
    conn.execute(
        "UPDATE character SET name = ?1 WHERE name = ?2",
        params![new_name, old_name],
    )?;
    Ok(())
}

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

    #[test]
    fn list_returns_all_characters_sorted() {
        let conn = db::test_db();
        create(&conn, "Bob").unwrap();
        create(&conn, "Alice").unwrap();
        let chars = list(&conn).unwrap();
        let names: Vec<_> = chars.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Alice", "Bob"]);
    }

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
}
