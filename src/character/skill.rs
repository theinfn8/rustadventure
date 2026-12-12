use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Skill { Combat, Defense, Arcana, Thievery }

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Skills { pub combat: i32, pub defense: i32, pub arcana: i32, pub thievery: i32 }

impl Skills {
    pub fn get(&self, skill: Skill) -> i32 {
        match skill {
            Skill::Combat => self.combat,
            Skill::Defense => self.defense,
            Skill::Arcana => self.arcana,
            Skill::Thievery => self.thievery,
        }
    }

    pub fn get_mut(&mut self, skill: Skill) -> &mut i32 {
        match skill {
            Skill::Combat => &mut self.combat,
            Skill::Defense => &mut self.defense,
            Skill::Arcana => &mut self.arcana,
            Skill::Thievery => &mut self.thievery,
        }
    }
}