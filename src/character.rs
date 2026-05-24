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
