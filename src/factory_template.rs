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
