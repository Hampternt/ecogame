use rusqlite::{params, Connection, Result};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct FlowContribution {
    pub template: String,
    pub tier: i64,
    pub count: i64,
    pub per_unit: i64,
}

/// The currently-active tier of one owned factory for a character.
///
/// Returns `Some(tier)` if the character owns this template; `0` means base.
/// Returns `Ok(None)` if the character does not own this template at all.
pub fn active_tier(conn: &Connection, character: &str, template: &str) -> Result<Option<i64>> {
    let owned = load_owned(conn, character)?;
    let target_template = template.to_string();
    let Some(target) = owned.iter().find(|o| o.template == target_template) else {
        return Ok(None);
    };
    let tiers_by_template = load_tier_data(conn)?;
    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);
    Ok(Some(resolve_active_tier(target, &tiers_by_template, &optimistic_pool)))
}

/// One owned-factory record for resolution purposes.
struct OwnedRow {
    template: String,
    count: i64,
}

/// All inputs and outputs for a template, grouped by tier, sorted by tier descending.
struct TemplateTiers {
    // tier -> (inputs vec, outputs vec); each entry is (resource, per-unit amount)
    by_tier: Vec<(i64, Vec<(String, i64)>, Vec<(String, i64)>)>,
}

impl TemplateTiers {
    fn max_tier(&self) -> i64 {
        self.by_tier.first().map(|t| t.0).unwrap_or(0)
    }
    fn outputs_for_tier(&self, tier: i64) -> &[(String, i64)] {
        for (t, _ins, outs) in &self.by_tier {
            if *t == tier { return outs; }
        }
        &[]
    }
    fn inputs_for_tier(&self, tier: i64) -> &[(String, i64)] {
        for (t, ins, _outs) in &self.by_tier {
            if *t == tier { return ins; }
        }
        &[]
    }
    fn all_tiers_desc(&self) -> impl Iterator<Item = i64> + '_ {
        self.by_tier.iter().map(|t| t.0)
    }
}

fn load_owned(conn: &Connection, character: &str) -> Result<Vec<OwnedRow>> {
    let mut stmt = conn.prepare(
        "SELECT t.name, o.count \
         FROM owned_factory o \
         JOIN character        c ON c.id = o.character_id \
         JOIN factory_template t ON t.id = o.template_id \
         WHERE c.name = ?1"
    )?;
    let rows = stmt.query_map(params![character], |row| {
        Ok(OwnedRow { template: row.get(0)?, count: row.get(1)? })
    })?;
    rows.collect()
}

fn load_tier_data(conn: &Connection) -> Result<HashMap<String, TemplateTiers>> {
    let mut stmt = conn.prepare(
        "SELECT t.name, ti.tier, ti.resource, ti.amount, 'in' as kind \
         FROM template_input ti JOIN factory_template t ON t.id = ti.template_id \
         UNION ALL \
         SELECT t.name, ot.tier, ot.resource, ot.amount, 'out' as kind \
         FROM template_output ot JOIN factory_template t ON t.id = ot.template_id"
    )?;
    let mut acc: HashMap<String, HashMap<i64, (Vec<(String, i64)>, Vec<(String, i64)>)>> =
        HashMap::new();
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    for r in rows {
        let (template, tier, resource, amount, kind) = r?;
        let by_tier = acc.entry(template).or_default();
        let entry = by_tier.entry(tier).or_default();
        if kind == "in" {
            entry.0.push((resource, amount));
        } else {
            entry.1.push((resource, amount));
        }
    }

    let mut out = HashMap::new();
    for (template, by_tier) in acc {
        let mut tiers: Vec<(i64, Vec<(String, i64)>, Vec<(String, i64)>)> = by_tier
            .into_iter()
            .map(|(tier, (ins, outs))| (tier, ins, outs))
            .collect();
        tiers.sort_by(|a, b| b.0.cmp(&a.0));   // descending tier
        out.insert(template, TemplateTiers { by_tier: tiers });
    }
    Ok(out)
}

/// Sum of every owned factory's TOP-TIER outputs, treated as the optimistic pool.
fn compute_optimistic_pool(
    owned: &[OwnedRow],
    tiers_by_template: &HashMap<String, TemplateTiers>,
) -> HashMap<String, i64> {
    let mut pool: HashMap<String, i64> = HashMap::new();
    for row in owned {
        let Some(tiers) = tiers_by_template.get(&row.template) else { continue };
        let top = tiers.max_tier();
        for (resource, amount) in tiers.outputs_for_tier(top) {
            *pool.entry(resource.clone()).or_insert(0) += amount * row.count;
        }
    }
    pool
}

/// For one owned row, walk tiers high-to-low; return the highest whose inputs
/// are met by the pool MINUS that row's own optimistic-tier contribution.
fn resolve_active_tier(
    row: &OwnedRow,
    tiers_by_template: &HashMap<String, TemplateTiers>,
    optimistic_pool: &HashMap<String, i64>,
) -> i64 {
    let Some(tiers) = tiers_by_template.get(&row.template) else { return 0 };
    let top = tiers.max_tier();

    // pool minus this row's optimistic top-tier output
    let mut adjusted = optimistic_pool.clone();
    for (resource, amount) in tiers.outputs_for_tier(top) {
        let val = adjusted.entry(resource.clone()).or_insert(0);
        *val -= amount * row.count;
    }

    for tier in tiers.all_tiers_desc() {
        if tier == 0 { continue }   // tier 0 has no inputs to satisfy
        let inputs = tiers.inputs_for_tier(tier);
        let satisfied = inputs.iter().all(|(resource, amount_per_unit)| {
            let required = amount_per_unit * row.count;
            adjusted.get(resource).copied().unwrap_or(0) >= required
        });
        if satisfied {
            return tier;
        }
    }
    0
}

/// Net resource flow for a character: for every resource produced or consumed
/// by their owned factories (at each factory's active tier), the signed sum.
/// Positive = surplus, negative = deficit. Resources not touched are omitted.
pub fn resource_flow(conn: &Connection, character: &str) -> Result<HashMap<String, i64>> {
    let owned = load_owned(conn, character)?;
    let tiers_by_template = load_tier_data(conn)?;
    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);

    let mut flow: HashMap<String, i64> = HashMap::new();
    for row in &owned {
        let active = resolve_active_tier(row, &tiers_by_template, &optimistic_pool);
        let Some(tiers) = tiers_by_template.get(&row.template) else { continue };

        for (resource, amount) in tiers.outputs_for_tier(active) {
            *flow.entry(resource.clone()).or_insert(0) += amount * row.count;
        }
        for (resource, amount) in tiers.inputs_for_tier(active) {
            *flow.entry(resource.clone()).or_insert(0) -= amount * row.count;
        }
    }
    Ok(flow)
}

/// Per-template contributions to one resource's flow, signed.
/// Each entry's `per_unit` is positive for outputs, negative for inputs.
/// Tier is the factory's currently-active tier.
pub fn breakdown(
    conn: &Connection,
    character: &str,
    resource: &str,
) -> Result<Vec<FlowContribution>> {
    let owned = load_owned(conn, character)?;
    let tiers_by_template = load_tier_data(conn)?;
    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);

    let mut out = Vec::new();
    for row in &owned {
        let active = resolve_active_tier(row, &tiers_by_template, &optimistic_pool);
        let Some(tiers) = tiers_by_template.get(&row.template) else { continue };

        let mut per_unit: i64 = 0;
        for (r, amount) in tiers.outputs_for_tier(active) {
            if r == resource { per_unit += amount; }
        }
        for (r, amount) in tiers.inputs_for_tier(active) {
            if r == resource { per_unit -= amount; }
        }
        if per_unit != 0 {
            out.push(FlowContribution {
                template: row.template.clone(),
                tier: active,
                count: row.count,
                per_unit,
            });
        }
    }
    out.sort_by(|a, b| a.template.cmp(&b.template));
    Ok(out)
}

/// If the character bought ONE more of this template, what tier could it run at
/// given the existing world? Returns `Ok(None)` if the template doesn't exist.
pub fn can_support(conn: &Connection, character: &str, template: &str) -> Result<Option<i64>> {
    let template_exists: bool = conn.query_row(
        "SELECT COUNT(*) FROM factory_template WHERE name = ?1",
        params![template],
        |r| r.get::<_, i64>(0),
    )? > 0;
    if !template_exists {
        return Ok(None);
    }

    let mut owned = load_owned(conn, character)?;
    let tiers_by_template = load_tier_data(conn)?;

    // Splice in one hypothetical owned factory of this template (or +1 to existing).
    let mut found = false;
    for row in owned.iter_mut() {
        if row.template == template {
            row.count += 1;
            found = true;
            break;
        }
    }
    if !found {
        owned.push(OwnedRow { template: template.to_string(), count: 1 });
    }

    let optimistic_pool = compute_optimistic_pool(&owned, &tiers_by_template);
    let target = owned.iter().find(|o| o.template == template).unwrap();
    Ok(Some(resolve_active_tier(target, &tiers_by_template, &optimistic_pool)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{character, db, factory_template, owned_factory, resource};

    /// Build a minimal world: a coal mine producing coal at tier 1 (no input cost),
    /// owned by Alice. The mine's highest tier is 1 and it's always active.
    fn world_one_mine() -> Connection {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();
        owned_factory::give(&conn, "Alice", "mine", 1).unwrap();
        conn
    }

    #[test]
    fn active_tier_returns_none_when_not_owned() {
        let conn = world_one_mine();
        factory_template::create(&conn, "bakery", "").unwrap();
        assert!(active_tier(&conn, "Alice", "bakery").unwrap().is_none());
    }

    #[test]
    fn active_tier_one_for_mine_with_no_inputs() {
        let conn = world_one_mine();
        assert_eq!(active_tier(&conn, "Alice", "mine").unwrap(), Some(1));
    }

    #[test]
    fn active_tier_falls_back_to_zero_when_inputs_unmet() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();
        owned_factory::give(&conn, "Alice", "steelworks", 1).unwrap();
        // No mine in the world — coal is unavailable.
        assert_eq!(active_tier(&conn, "Alice", "steelworks").unwrap(), Some(0));
    }

    #[test]
    fn resource_flow_one_mine_produces_two_coal() {
        let conn = world_one_mine();
        let flow = resource_flow(&conn, "Alice").unwrap();
        assert_eq!(flow.get("coal").copied(), Some(2));
    }

    #[test]
    fn resource_flow_chain_mine_feeds_steelworks() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();

        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();

        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();

        owned_factory::give(&conn, "Alice", "mine", 1).unwrap();
        owned_factory::give(&conn, "Alice", "steelworks", 1).unwrap();

        let flow = resource_flow(&conn, "Alice").unwrap();
        // mine produces 2 coal at tier 1; steelworks consumes 1 coal at tier 1 (active)
        // and produces 1 steel.
        assert_eq!(flow.get("coal").copied(),  Some(1));
        assert_eq!(flow.get("steel").copied(), Some(1));
    }

    #[test]
    fn resource_flow_steelworks_alone_falls_to_base_zero() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();
        owned_factory::give(&conn, "Alice", "steelworks", 1).unwrap();

        let flow = resource_flow(&conn, "Alice").unwrap();
        // No coal source -> steelworks at tier 0 (no inputs, no outputs).
        assert!(flow.get("coal").is_none() || flow.get("coal").copied() == Some(0));
        assert!(flow.get("steel").is_none() || flow.get("steel").copied() == Some(0));
    }

    #[test]
    fn breakdown_lists_per_template_contributions() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();
        owned_factory::give(&conn, "Alice", "mine", 3).unwrap();

        let parts = breakdown(&conn, "Alice", "coal").unwrap();
        assert_eq!(parts, vec![FlowContribution {
            template: "mine".into(),
            tier: 1,
            count: 3,
            per_unit: 2,
        }]);
    }

    #[test]
    fn can_support_with_existing_coal_supply() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 2).unwrap();
        factory_template::create(&conn, "steelworks", "").unwrap();
        factory_template::add_input(&conn, "steelworks", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "steelworks", 1, "steel", 1).unwrap();

        owned_factory::give(&conn, "Alice", "mine", 1).unwrap();

        // Alice could buy a steelworks; with 2 coal available it would run at tier 1.
        assert_eq!(can_support(&conn, "Alice", "steelworks").unwrap(), Some(1));
    }

    #[test]
    fn can_support_unknown_template_returns_none() {
        let conn = db::test_db();
        character::create(&conn, "Alice").unwrap();
        assert!(can_support(&conn, "Alice", "ghost").unwrap().is_none());
    }

    #[test]
    fn active_tier_factory_cannot_sustain_itself_with_own_output() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        character::create(&conn, "Alice").unwrap();
        // A "regenerator" that both consumes 1 coal and produces 2 coal at tier 1.
        // Net output is +1 coal per unit — but it cannot start itself: at the
        // moment the optimistic pool is computed, only its OWN output exists,
        // and the resolver subtracts that before checking inputs.
        factory_template::create(&conn, "regenerator", "").unwrap();
        factory_template::add_input(&conn, "regenerator", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "regenerator", 1, "coal", 2).unwrap();
        owned_factory::give(&conn, "Alice", "regenerator", 1).unwrap();

        // Without an external coal source, the regenerator must fall back to tier 0.
        assert_eq!(active_tier(&conn, "Alice", "regenerator").unwrap(), Some(0));
    }

    #[test]
    fn active_tier_falls_back_to_lower_tier_when_top_inputs_unmet() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        resource::create(&conn, "iron").unwrap();
        resource::create(&conn, "steel").unwrap();
        character::create(&conn, "Alice").unwrap();

        // A mine producing 1 coal at tier 1 (always active, no inputs).
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 1).unwrap();
        owned_factory::give(&conn, "Alice", "mine", 1).unwrap();

        // A "smelter" with two tiers:
        //   tier 1: needs 1 coal, produces 1 iron.
        //   tier 3: needs 1 iron, produces 1 steel.    (no iron available)
        // Optimistic pool computes against tier 3, but the smelter falls back to
        // tier 1 because iron is missing.
        factory_template::create(&conn, "smelter", "").unwrap();
        factory_template::add_input(&conn, "smelter", 1, "coal", 1).unwrap();
        factory_template::add_output(&conn, "smelter", 1, "iron", 1).unwrap();
        factory_template::add_input(&conn, "smelter", 3, "iron", 1).unwrap();
        factory_template::add_output(&conn, "smelter", 3, "steel", 1).unwrap();
        owned_factory::give(&conn, "Alice", "smelter", 1).unwrap();

        assert_eq!(active_tier(&conn, "Alice", "smelter").unwrap(), Some(1));
    }

    #[test]
    fn can_support_increments_existing_ownership() {
        let conn = db::test_db();
        resource::create(&conn, "coal").unwrap();
        character::create(&conn, "Alice").unwrap();
        factory_template::create(&conn, "mine", "").unwrap();
        factory_template::add_output(&conn, "mine", 1, "coal", 1).unwrap();
        owned_factory::give(&conn, "Alice", "mine", 2).unwrap();

        // The mine has no input requirements at tier 1 — it always runs at tier 1.
        // can_support on an already-owned template hits the "count += 1" branch.
        assert_eq!(can_support(&conn, "Alice", "mine").unwrap(), Some(1));

        // And ownership wasn't actually persisted.
        let owned: i64 = conn.query_row(
            "SELECT count FROM owned_factory \
             WHERE character_id = (SELECT id FROM character WHERE name='Alice') \
               AND template_id  = (SELECT id FROM factory_template WHERE name='mine')",
            [], |r| r.get(0)
        ).unwrap();
        assert_eq!(owned, 2, "can_support must not write to the DB");
    }
}
