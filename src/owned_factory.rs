use rusqlite::{params, Connection, Result};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Ownership {
    pub character: String,
    pub template: String,
    pub count: i64,
}

/// Grant a character `count` factories of a template. Increments any existing row.
/// Errors if either name is unknown or `count` is negative.
pub fn give(conn: &Connection, character: &str, template: &str, count: i64) -> Result<()> {
    if count < 0 {
        return Err(rusqlite::Error::InvalidQuery);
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
    let current: i64 = tx.query_row(
        "SELECT count FROM owned_factory WHERE character_id = ?1 AND template_id = ?2",
        params![char_id, template_id],
        |r| r.get(0),
    ).unwrap_or(0);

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
