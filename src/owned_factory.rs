use rusqlite::{params, Connection, Result};

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Ownership {
    pub character: String,
    pub template: String,
    pub count: i64,
}

/// Grant a character `count` factories of a template. Increments any existing row.
/// `count == 0` is a no-op. Errors if either name is unknown or `count` is negative.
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
    fn give_zero_is_a_no_op() {
        let conn = db::test_db();
        setup(&conn);
        give(&conn, "Alice", "mine", 0).unwrap();
        let rows: i64 = conn.query_row(
            "SELECT COUNT(*) FROM owned_factory", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(rows, 0, "give(0) must not create a phantom row");

        // Also: give(0) on an existing row must not change anything.
        give(&conn, "Alice", "mine", 3).unwrap();
        give(&conn, "Alice", "mine", 0).unwrap();
        let count: i64 = conn.query_row(
            "SELECT count FROM owned_factory", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(count, 3);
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

    #[test]
    fn take_from_nothing_errors_not_silently_succeeds() {
        let conn = db::test_db();
        setup(&conn);
        // Alice doesn't own any mines. Taking 1 must error (can't go negative),
        // and the error should NOT be a swallowed DB error. We assert .is_err()
        // and that the owned_factory table is still empty afterward.
        assert!(take(&conn, "Alice", "mine", 1).is_err());
        let rows: i64 = conn.query_row(
            "SELECT COUNT(*) FROM owned_factory", [], |r| r.get(0)
        ).unwrap();
        assert_eq!(rows, 0);
    }
}
