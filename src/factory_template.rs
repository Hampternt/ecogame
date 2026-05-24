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
}
