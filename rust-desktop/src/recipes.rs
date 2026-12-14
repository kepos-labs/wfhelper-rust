#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_a_shallow_chain_whose_shared_branches_expand_past_the_work_limit() {
        let mut rows = serde_json::Map::new();
        for tier in 0..=18 {
            for side in ['A', 'B'] {
                let ingredients = if tier == 0 {
                    json!([{"ItemType": "/Ore"}])
                } else {
                    json!([
                        {"ItemType": format!("/Part{}A", tier - 1)},
                        {"ItemType": format!("/Part{}B", tier - 1)}
                    ])
                };
                rows.insert(
                    format!("/Bp{tier}{side}"),
                    json!({
                        "resultType": format!("/Part{tier}{side}"), "ingredients": ingredients
                    }),
                );
            }
        }
        let book = parse_recipe_export(&Value::Object(rows)).unwrap();
        let result = plan_craft_chain(
            &book,
            &Counts::new(),
            &Counts::new(),
            &Counts::from([("/Bp18A".into(), 1)]),
        );
        assert!(result.unwrap_err().contains("trop complexe"));
    }

    #[test]
    fn keeps_recipe_duration_and_distinguishes_a_missing_credit_cost_from_zero() {
        let book = parse_recipe_export(&json!({
            "/Forma": {"resultType": "/Product", "buildTime": 82800, "buildPrice": 35000, "ingredients": []},
            "/Free": {"resultType": "/FreeProduct", "buildTime": 0, "buildPrice": 0, "ingredients": []},
            "/Unknown": {"resultType": "/UnknownProduct", "ingredients": []}
        })).unwrap();
        assert_eq!(book["/Forma"].duration_seconds, Some(82800));
        assert_eq!(book["/Forma"].credits, 35000);
        assert_eq!(book["/Free"].duration_seconds, Some(0));
        assert!(book["/Free"].credits_known);
        assert_eq!(book["/Unknown"].duration_seconds, None);
        assert!(!book["/Unknown"].credits_known);
        let goals = Counts::from([("/Forma".into(), 1), ("/Unknown".into(), 1)]);
        let plan = plan_crafts(&book, &Counts::new(), &Counts::new(), &goals).unwrap();
        assert_eq!(plan.credits, 35000);
        assert_eq!(plan.unknown_credit_builds, 1);
    }

    #[test]
    fn shares_batch_surplus_and_reserves_final_goal_outputs() {
        let book = parse_recipe_export(&json!({
            "/BpA": {"resultType": "/A", "buildPrice": 5, "ingredients": [{"ItemType": "/Part", "ItemCount": 2}]},
            "/BpB": {"resultType": "/B", "buildPrice": 15, "ingredients": [{"ItemType": "/Part", "ItemCount": 1}]},
            "/BpPart": {"resultType": "/Part", "buildPrice": 10, "num": 3, "ingredients": [{"ItemType": "/Ore", "ItemCount": 2}]}
        })).unwrap();
        let stock = Counts::from([
            ("/BpA".into(), 1),
            ("/BpB".into(), 1),
            ("/BpPart".into(), 2),
            ("/Ore".into(), 4),
        ]);
        let goals = Counts::from([
            ("/BpA".into(), 1),
            ("/BpB".into(), 1),
            ("/BpPart".into(), 1),
        ]);
        let plan = plan_craft_chain(&book, &stock, &Counts::new(), &goals).unwrap();
        assert_eq!(plan.subcrafts, Counts::from([("/BpPart".into(), 1)]));
        assert_eq!(
            plan.requirements.blueprints["/BpPart"],
            Requirement {
                needed: 2,
                owned: 2
            }
        );
        assert_eq!(
            plan.requirements.ingredients["/Ore"],
            Requirement {
                needed: 4,
                owned: 4
            }
        );
        assert_eq!(plan.requirements.products["/Part"], 3);
        assert_eq!(plan.requirements.credits, 40);
        assert!(plan.requirements.has_required_items());
    }

    #[test]
    fn reserves_owned_craftable_parts_but_not_future_batch_surplus() {
        let book = parse_recipe_export(&json!({
            "/Bow": {"resultType": "/Weapon", "ingredients": [{"ItemType": "/Forma"}]},
            "/MakeForma": {"resultType": "/Forma", "num": 2, "ingredients": [{"ItemType": "/Ore"}]}
        })).unwrap();
        let stock = Counts::from([("/Forma".into(), 1)]);
        let goals = Counts::from([("/Bow".into(), 3)]);
        let combined = plan_craft_chain(&book, &stock, &Counts::new(), &goals).unwrap();
        let (ordered, details) = plan_craft_chain_by_goal(
            &book, &stock, &Counts::new(), &["/Bow", "/Bow", "/Bow"],
        ).unwrap();
        for plan in [&combined, &ordered] {
            assert_eq!(plan.requirements.ingredients["/Forma"], Requirement { needed: 1, owned: 1 });
            assert_eq!(plan.subcrafts["/MakeForma"], 1);
            assert_eq!(plan.requirements.ingredients["/Ore"].missing(), 1);
        }
        assert_eq!(details[0].requirements.ingredients["/Forma"].owned, 1);
        assert!(details[1..].iter().all(|goal| goal.needs_subcrafts
            && !goal.requirements.ingredients.contains_key("/Forma")));
    }

    #[test]
    fn reports_an_active_cycle_but_accepts_a_cycle_broken_by_owned_parts() {
        let book = parse_recipe_export(&json!({
            "/BpA": {"resultType": "/A", "consumeOnUse": false, "ingredients": [{"ItemType": "/B"}]},
            "/BpB": {"resultType": "/B", "consumeOnUse": false, "ingredients": [{"ItemType": "/A"}]}
        })).unwrap();
        let mut stock = Counts::from([("/BpA".into(), 1), ("/BpB".into(), 1)]);
        let goals = Counts::from([("/BpA".into(), 1)]);
        assert!(plan_craft_chain(&book, &stock, &Counts::new(), &goals)
            .unwrap_err()
            .contains("Cycle"));
        stock.insert("/A".into(), 1);
        let plan = plan_craft_chain(&book, &stock, &Counts::new(), &goals).unwrap();
        assert_eq!(plan.subcrafts, Counts::from([("/BpB".into(), 1)]));
        assert!(plan.requirements.has_required_items());
    }

    #[test]
    fn groups_shared_resource_stock_and_pending_blueprints_across_goals() {
        let book = parse_recipe_export(&json!({"ExportRecipes": [
            {"uniqueName": "/BpA", "resultType": "/A", "buildPrice": 15, "ingredients": [
                {"ItemType": "/Resource", "ItemCount": 4},
                {"ItemType": "/Resource", "ItemCount": 1}
            ]},
            {"uniqueName": "/BpB", "resultType": "/B", "buildPrice": 25, "num": 2,
             "consumeOnUse": false, "ingredients": [{"ItemType": "/Resource", "ItemCount": 4}]}
        ]}))
        .unwrap();
        let stock = Counts::from([
            ("/BpA".into(), 2),
            ("/BpB".into(), 1),
            ("/Resource".into(), 13),
        ]);
        let pending = Counts::from([("/BpA".into(), 1), ("/BpB".into(), 3)]);
        let goals = Counts::from([("/BpA".into(), 2), ("/BpB".into(), 2)]);
        let plan = plan_crafts(&book, &stock, &pending, &goals).unwrap();
        assert_eq!(
            plan.ingredients["/Resource"],
            Requirement {
                needed: 18,
                owned: 13
            }
        );
        assert_eq!(plan.ingredients["/Resource"].missing(), 5);
        assert_eq!(
            plan.blueprints["/BpA"],
            Requirement {
                needed: 2,
                owned: 1
            }
        );
        assert_eq!(
            plan.blueprints["/BpB"],
            Requirement {
                needed: 1,
                owned: 1
            }
        );
        assert_eq!(plan.products["/B"], 4);
        assert_eq!(plan.credits, 80);
        assert!(!plan.has_required_items());
    }

    #[test]
    fn rejects_unknown_recipes_and_overflow_without_returning_a_partial_plan() {
        let book = parse_recipe_export(&json!({
            "/Bp": {"resultType": "/A", "ingredients": [{"ItemType": "/Resource", "ItemCount": 2}]}
        }))
        .unwrap();
        let empty = Counts::new();
        assert!(plan_crafts(
            &book,
            &empty,
            &empty,
            &Counts::from([("/Unknown".into(), 1)])
        )
        .is_err());
        assert!(plan_crafts(
            &book,
            &empty,
            &empty,
            &Counts::from([("/Bp".into(), u64::MAX)])
        )
        .is_err());
        assert!(parse_recipe_export(&json!({
            "/Bp": {"resultType": "/A", "ingredients": [{"ItemType": "/Resource", "ItemCount": -2}]}
        }))
        .is_err());
    }
}
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub type Counts = BTreeMap<String, u64>;
pub type RecipeBook = BTreeMap<String, Recipe>;

#[derive(Debug, PartialEq, Eq)]
pub struct Recipe {
    pub product: String,
    pub output: u64,
    pub credits: u64,
    pub credits_known: bool,
    pub duration_seconds: Option<u64>,
    pub reusable: bool,
    pub ingredients: Counts,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Requirement {
    pub needed: u64,
    pub owned: u64,
}

impl Requirement {
    pub fn missing(&self) -> u64 {
        self.needed.saturating_sub(self.owned)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CraftPlan {
    pub blueprints: BTreeMap<String, Requirement>,
    pub ingredients: BTreeMap<String, Requirement>,
    pub credits: u64,
    pub unknown_credit_builds: u64,
    pub products: Counts,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CraftChainPlan {
    pub requirements: CraftPlan,
    /// Additional builds keyed by blueprint, excluding the explicit goals.
    pub subcrafts: Counts,
}

#[derive(Debug, Default)]
pub struct GoalCraftPlan {
    pub requirements: CraftPlan,
    pub needs_subcrafts: bool,
}

impl CraftPlan {
    /// Credit affordability is checked separately against the account balance.
    pub fn has_required_items(&self) -> bool {
        self.blueprints
            .values()
            .chain(self.ingredients.values())
            .all(|item| item.missing() == 0)
    }

    fn add_cost(&mut self, recipe: &Recipe, count: u64) -> Result<(), String> {
        if recipe.credits_known {
            self.credits = self
                .credits
                .checked_add(multiply(recipe.credits, count)?)
                .ok_or("Coût total trop élevé")?;
        } else {
            self.unknown_credit_builds = self
                .unknown_credit_builds
                .checked_add(count)
                .ok_or("Nombre de fabrications trop élevé")?;
        }
        Ok(())
    }
}

/// Accept the DE manifest array and the bundled Public Export Plus map.
pub fn parse_recipe_export(data: &Value) -> Result<RecipeBook, String> {
    let data = data.get("ExportRecipes").unwrap_or(data);
    let mut recipes = RecipeBook::new();
    let mut add = |blueprint: &str, data: &Value| {
        let ingredients = data["ingredients"]
            .as_array()
            .ok_or_else(|| format!("Liste d’ingrédients manquante pour {blueprint}"))?;
        let mut counts = Counts::new();
        for ingredient in ingredients {
            add_count(
                &mut counts,
                id(&ingredient["ItemType"])?,
                amount(ingredient.get("ItemCount"), 1)?,
            )?;
        }
        let output = amount(data.get("num"), 1)?;
        if output == 0 {
            return Err(format!("Quantité de sortie nulle pour {blueprint}"));
        }
        let reusable = match data.get("consumeOnUse") {
            Some(value) => !value.as_bool().ok_or("Type de schéma inconnu")?,
            None => false,
        };
        let recipe = Recipe {
            product: id(&data["resultType"])?.to_owned(),
            output,
            credits: amount(data.get("buildPrice"), 0)?,
            credits_known: data.get("buildPrice").is_some(),
            duration_seconds: data.get("buildTime").and_then(Value::as_u64),
            reusable,
            ingredients: counts,
        };
        if recipes.insert(blueprint.to_owned(), recipe).is_some() {
            return Err(format!("Schéma en double dans le catalogue : {blueprint}"));
        }
        Ok(())
    };
    match data {
        Value::Array(entries) => {
            for entry in entries {
                add(id(&entry["uniqueName"])?, entry)?;
            }
        }
        Value::Object(entries) => {
            for (blueprint, entry) in entries {
                add(blueprint, entry)?;
            }
        }
        _ => return Err("Catalogue de recettes non reconnu".into()),
    }
    Ok(recipes)
}

/// Combine goals in number of builds, using the same stock for all goals.
/// Pending orders still occupy their consumable blueprint copies.
pub fn plan_crafts(
    catalog: &RecipeBook,
    stock: &Counts,
    pending_blueprints: &Counts,
    goals: &Counts,
) -> Result<CraftPlan, String> {
    let mut plan = CraftPlan::default();
    let mut available = stock.clone();
    let mut ingredients = Counts::new();
    for (blueprint, &pending) in pending_blueprints {
        match catalog.get(blueprint) {
            Some(recipe) if recipe.reusable => {}
            _ => {
                let count = available.entry(blueprint.clone()).or_default();
                *count = count.saturating_sub(pending);
            }
        }
    }
    for (blueprint, &builds) in goals.iter().filter(|(_, count)| **count != 0) {
        let recipe = catalog
            .get(blueprint)
            .ok_or_else(|| format!("Schéma sans recette connue : {blueprint}"))?;
        let needed = if recipe.reusable { 1 } else { builds };
        let owned = available.entry(blueprint.clone()).or_default();
        plan.blueprints.insert(
            blueprint.clone(),
            Requirement {
                needed,
                owned: *owned,
            },
        );
        *owned = owned.saturating_sub(needed);
        for (item, &quantity) in &recipe.ingredients {
            add_count(&mut ingredients, item, multiply(quantity, builds)?)?;
        }
        add_count(
            &mut plan.products,
            &recipe.product,
            multiply(recipe.output, builds)?,
        )?;
        plan.add_cost(recipe, builds)?;
    }
    plan.ingredients = ingredients
        .into_iter()
        .map(|(item, needed)| {
            let owned = available.get(&item).copied().unwrap_or_default();
            (item, Requirement { needed, owned })
        })
        .collect();
    Ok(plan)
}

const CHAIN_WORK_LIMIT: usize = 100_000;

/// Expand ingredients into subcrafts using one stock pool. Products of explicit
/// goals stay reserved for those goals, while spare subcraft outputs can be reused.
pub fn plan_craft_chain(
    catalog: &RecipeBook,
    stock: &Counts,
    pending_blueprints: &Counts,
    goals: &Counts,
) -> Result<CraftChainPlan, String> {
    build_chain(catalog, stock, pending_blueprints, goals.iter().map(|(id, &count)| (id.as_str(), count)), false)
        .map(|(plan, _)| plan)
}

/// Attribute requirements to goals in the given order while sharing recipe inputs and batch surplus.
pub fn plan_craft_chain_by_goal(
    catalog: &RecipeBook,
    stock: &Counts,
    pending_blueprints: &Counts,
    goals: &[&str],
) -> Result<(CraftChainPlan, Vec<GoalCraftPlan>), String> {
    build_chain(catalog, stock, pending_blueprints, goals.iter().map(|&id| (id, 1)), true)
}

fn build_chain<'a>(
    catalog: &'a RecipeBook,
    stock: &Counts,
    pending_blueprints: &Counts,
    goals: impl Iterator<Item = (&'a str, u64)>,
    track_goals: bool,
) -> Result<(CraftChainPlan, Vec<GoalCraftPlan>), String> {
    let mut by_product = BTreeMap::<&str, Vec<(&str, &Recipe)>>::new();
    for (blueprint, recipe) in catalog {
        by_product
            .entry(&recipe.product)
            .or_default()
            .push((blueprint, recipe));
    }
    let mut chain = Chain {
        stock: stock.clone(),
        by_product,
        plan: CraftChainPlan::default(),
        goal: None,
        spare_outputs: Counts::new(),
        active: BTreeSet::new(),
        work_remaining: CHAIN_WORK_LIMIT,
    };
    for (blueprint, &pending) in pending_blueprints {
        if !catalog.get(blueprint).is_some_and(|recipe| recipe.reusable) {
            chain.take(blueprint, pending);
        }
    }
    let mut builds = Vec::new();
    for (blueprint, count) in goals.filter(|(_, count)| *count != 0) {
        let recipe = catalog
            .get(blueprint)
            .ok_or_else(|| format!("Schéma sans recette connue : {blueprint}"))?;
        chain.goal = track_goals.then(GoalCraftPlan::default);
        chain.reserve(blueprint, recipe, count)?;
        builds.push((blueprint, recipe, count, chain.goal.take()));
    }
    let mut per_goal = Vec::new();
    for (blueprint, recipe, count, goal) in builds {
        chain.goal = goal;
        chain.build(blueprint, recipe, count)?;
        per_goal.extend(chain.goal.take());
        add_count(
            &mut chain.plan.requirements.products,
            &recipe.product,
            multiply(recipe.output, count)?,
        )?;
    }
    Ok((chain.plan, per_goal))
}

struct Chain<'a> {
    stock: Counts,
    by_product: BTreeMap<&'a str, Vec<(&'a str, &'a Recipe)>>,
    plan: CraftChainPlan,
    goal: Option<GoalCraftPlan>,
    spare_outputs: Counts,
    active: BTreeSet<&'a str>,
    work_remaining: usize,
}

impl<'a> Chain<'a> {
    fn spend_work(&mut self, steps: usize) -> Result<(), String> {
        self.work_remaining = self
            .work_remaining
            .checked_sub(steps)
            .ok_or("Chaîne de fabrication trop complexe à vérifier")?;
        Ok(())
    }

    fn take(&mut self, item: &str, quantity: u64) -> u64 {
        let Some(stock) = self.stock.get_mut(item) else {
            return 0;
        };
        let used = (*stock).min(quantity);
        *stock -= used;
        if let Some(spare) = self.spare_outputs.get_mut(item) {
            let used_spare = spare.saturating_sub(*stock);
            *spare -= used_spare;
            if let Some(goal) = &mut self.goal {
                goal.needs_subcrafts |= used_spare > 0;
            }
        }
        used
    }

    fn reserve(&mut self, blueprint: &str, recipe: &Recipe, count: u64) -> Result<(), String> {
        if recipe.reusable {
            if let Some(required) = self.plan.requirements.blueprints.get(blueprint) {
                if required.missing() > 0 {
                    if let Some(goal) = &mut self.goal {
                        goal.requirements.blueprints.entry(blueprint.to_owned()).or_insert(Requirement { needed: 1, owned: 0 });
                    }
                }
                return Ok(());
            }
        }
        let needed = if recipe.reusable { 1 } else { count };
        let owned = self.take(blueprint, needed);
        if let Some(goal) = &mut self.goal {
            record(&mut goal.requirements.blueprints, blueprint, needed, owned)?;
        }
        record(
            &mut self.plan.requirements.blueprints,
            blueprint,
            needed,
            owned,
        )
    }

    fn build(&mut self, blueprint: &'a str, recipe: &'a Recipe, count: u64) -> Result<(), String> {
        self.spend_work(recipe.ingredients.len().saturating_add(1))?;
        if self.active.len() >= 64 {
            return Err("Chaîne de fabrication trop profonde".into());
        }
        if !self.active.insert(blueprint) {
            return Err(format!("Cycle de fabrication : {blueprint}"));
        }
        for (item, &quantity) in &recipe.ingredients {
            self.satisfy(item, multiply(quantity, count)?)?;
        }
        self.plan.requirements.add_cost(recipe, count)?;
        if let Some(goal) = &mut self.goal {
            goal.requirements.add_cost(recipe, count)?;
        }
        self.active.remove(blueprint);
        Ok(())
    }

    fn satisfy(&mut self, item: &str, quantity: u64) -> Result<(), String> {
        if quantity == 0 {
            return Ok(());
        }
        // A batch is made only after existing stock is exhausted. Its surplus
        // is already accounted for by its inputs, never reserve it as stock.
        let surplus = self.spare_outputs.get(item).copied().unwrap_or_default();
        let used = self.take(item, quantity);
        let reserved = used.saturating_sub(surplus);
        let recipes = self.by_product.get(item);
        let required = if recipes.is_some() { reserved } else { quantity };
        if required > 0 {
            if let Some(goal) = &mut self.goal {
                record(&mut goal.requirements.ingredients, item, required, reserved)?;
            }
            record(&mut self.plan.requirements.ingredients, item, required, reserved)?;
        }
        let Some(recipes) = recipes else { return Ok(()) };
        let deficit = quantity - used;
        if deficit == 0 {
            return Ok(());
        }
        let candidate_count = recipes.len();
        self.spend_work(candidate_count)?;
        let recipes = &self.by_product[item];
        // Prefer a recipe whose required blueprint copies are already available.
        // Remaining choices are deterministic. This is a feasibility pass, not an optimizer.
        let (blueprint, recipe, builds) = recipes
            .iter()
            .copied()
            .filter(|(blueprint, recipe)| !self.active.contains(blueprint) && recipe.output != 0)
            .map(|(blueprint, recipe)| (blueprint, recipe, deficit.div_ceil(recipe.output)))
            .min_by_key(|(blueprint, recipe, builds)| {
                let owned = self.stock.get(*blueprint).copied().unwrap_or_default();
                let available = if recipe.reusable
                    && self
                        .plan
                        .requirements
                        .blueprints
                        .get(*blueprint)
                        .is_some_and(|entry| entry.missing() == 0)
                {
                    1
                } else {
                    owned
                };
                let needed = if recipe.reusable { 1 } else { *builds };
                (needed.saturating_sub(available), *blueprint)
            })
            .ok_or_else(|| format!("Cycle de fabrication ou rendement nul : {item}"))?;
        self.reserve(blueprint, recipe, builds)?;
        self.build(blueprint, recipe, builds)?;
        add_count(&mut self.plan.subcrafts, blueprint, builds)?;
        let spare = multiply(recipe.output, builds)? - deficit;
        if let Some(goal) = &mut self.goal {
            goal.needs_subcrafts = true;
        }
        add_count(&mut self.spare_outputs, item, spare)?;
        add_count(&mut self.stock, item, spare)
    }
}

fn record(
    requirements: &mut BTreeMap<String, Requirement>,
    item: &str,
    needed: u64,
    owned: u64,
) -> Result<(), String> {
    let entry = requirements.entry(item.to_owned()).or_insert(Requirement {
        needed: 0,
        owned: 0,
    });
    entry.needed = entry
        .needed
        .checked_add(needed)
        .ok_or("Quantité cumulée trop élevée")?;
    entry.owned = entry
        .owned
        .checked_add(owned)
        .ok_or("Quantité cumulée trop élevée")?;
    Ok(())
}

fn id(value: &Value) -> Result<&str, String> {
    value
        .as_str()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "Identifiant de recette invalide".into())
}

fn amount(value: Option<&Value>, default: u64) -> Result<u64, String> {
    value.map_or(Ok(default), |value| {
        value
            .as_u64()
            .ok_or_else(|| "Quantité de recette invalide".into())
    })
}

fn add_count(counts: &mut Counts, key: &str, amount: u64) -> Result<(), String> {
    let count = counts.entry(key.to_owned()).or_default();
    *count = count
        .checked_add(amount)
        .ok_or("Quantité cumulée trop élevée")?;
    Ok(())
}

fn multiply(amount: u64, builds: u64) -> Result<u64, String> {
    amount
        .checked_mul(builds)
        .ok_or_else(|| "Quantité cumulée trop élevée".into())
}
