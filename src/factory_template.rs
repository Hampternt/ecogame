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
}
