//! Abilities and the disciplines that group them: the read-only data, and the
//! checks for it. `data` loads them from abilities/ and disciplines/ folders.

mod ability;
mod condition;
mod discipline;

pub use ability::{Ability, AbilityKind, ScaledEffect, SkillCost, MIN_COOLDOWN};
pub use condition::Condition;
pub use discipline::{validate_trainer, Discipline, TrainerOffer};

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use super::*;
    use crate::combat::DamageType;
    use crate::items::Effect;

    fn tags() -> HashSet<String> {
        ["sword", "light armor", "medium armor", "heavy armor", "shield"].iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn sample_data() {
        let _ = crate::data::init();
        let data = crate::data::get();

        let bolt = &data.abilities["fire_bolt"];
        assert_eq!(bolt.max_rank(), 4);
        assert_eq!(bolt.uses_for_rank(2), Some(10));
        assert_eq!(bolt.uses_for_rank(4), Some(70));
        assert_eq!(bolt.uses_for_rank(5), None);
        assert_eq!(bolt.train_cost_for(3), Some(120));
        assert_eq!(bolt.cooldown_at(1), Some(30));
        assert_eq!(bolt.cooldown_at(4), Some(21));
        match &bolt.effects_at(3)[0] { Effect::Damage { amount, .. } => assert_eq!(*amount, 5), e => panic!("{e:?}") }

        // Defaults when there are no lists.
        let moss = &data.abilities["mending_moss"];
        assert_eq!(moss.train_cost_for(2), Some(50));
        let cauterize = &data.abilities["cauterize"];
        assert_eq!(cauterize.max_rank(), 3);
        assert_eq!(cauterize.uses_for_rank(3), Some(40));

        // Rank bonuses appear from their rank on.
        let stone = &data.abilities["stone_throw"];
        assert_eq!(stone.effects_at(2).len(), 1);
        assert_eq!(stone.effects_at(3).len(), 2);
        assert_eq!(stone.effects_at(4).len(), 2);

        // Wards and their guards; requirements.
        let thorns = &data.abilities["thorn_armor"];
        assert!(thorns.guards_against(DamageType::Physical) && !thorns.guards_against(DamageType::Fire));
        assert!(thorns.cooldown_at(3).is_none());

        // Trainer limits.
        let offer: TrainerOffer = serde_json::from_str(r#"{"discipline":"fire_elementalist","max_rank":2,"max_ability_level":0}"#).unwrap();
        assert_eq!(offer.rank_limit(bolt), 2);
        assert!(!offer.teaches(bolt));
        validate_trainer(&[offer.clone()], &data.disciplines).unwrap();
        assert!(validate_trainer(&[offer.clone(), offer], &data.disciplines).is_err());
        let bad: TrainerOffer = serde_json::from_str(r#"{"discipline":"necromancer"}"#).unwrap();
        assert!(validate_trainer(&[bad], &data.disciplines).is_err());
    }

    fn check(json: &str) -> Result<(), String> {
        let a: Ability = serde_json::from_str(json).map_err(|e| e.to_string())?;
        a.validate(&tags())
    }

    #[test]
    fn rejects_bad_abilities() {
        let base = r#""id":"x","name":"X","codex":"","use_text":"""#;
        let ok = format!(r#"{{{base},"kind":"attack","cooldown":10,"effects":[{{"type":"damage","amount":1,"damage_type":"Fire"}}]}}"#);
        check(&ok).unwrap();
        let cases = [
            (r#""kind":"attack","effects":[{"type":"damage","amount":1,"damage_type":"Fire"}]"#, "need a cooldown"),
            (r#""kind":"defense","cooldown":5,"effects":[{"type":"defend","amount":1}]"#, "no cooldown"),
            (r#""kind":"attack","cooldown":5,"effects":[{"type":"heal","amount":1}]"#, "at least one damage"),
            (r#""kind":"misc","cooldown":5,"effects":[{"type":"defend","amount":1}]"#, "can't be used"),
            (r#""kind":"defense","effects":[{"type":"capacity","slots":1}]"#, "can't be used"),
            (r#""kind":"misc","cooldown":5,"effects":[{"type":"cure","per_rank":1}]"#, "no amount"),
            (r#""kind":"misc","cooldown":5,"effects":[{"type":"heal","amount":1}],"rank_at":[10,5]"#, "go up"),
            (r#""kind":"misc","cooldown":5,"effects":[{"type":"heal","amount":1}],"rank_at":[10],"train_cost":[1,2]"#, "entries"),
            (r#""kind":"misc","cooldown":5,"effects":[{"type":"heal","amount":1}],"rank_bonus":{"1":[]}"#, "rank_bonus"),
            (r#""kind":"defense","effects":[{"type":"defend","amount":1}],"requirements":[{"type":"equipped","tags":["Dager"]}]"#, "isn't on any item"),
            (r#""kind":"misc","cooldown":5,"effects":[]"#, "no effects"),
        ];
        for (fields, expect) in cases {
            let err = check(&format!("{{{base},{fields}}}")).unwrap_err();
            assert!(err.contains(expect), "{fields}\n  got: {err}");
        }
    }
}
