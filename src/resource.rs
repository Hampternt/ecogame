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
