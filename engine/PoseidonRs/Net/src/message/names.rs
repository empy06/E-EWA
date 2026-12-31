//! Names that are sent as numbers. Their order is part of the protocol.

use std::ffi::CStr;

/// Which table; `NetIdStrings` and `NetIdMoves`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Names {
    /// Weapons, vehicles, and items of formats.
    Generic,
    Moves,
}

impl Names {
    fn table(self) -> &'static Table {
        match self {
            Self::Generic => &GENERIC,
            Self::Moves => &MOVES,
        }
    }

    pub fn get(self, index: usize) -> Option<&'static CStr> {
        self.table().names.get(index).copied()
    }

    /// Upper and lower case differ.
    pub fn find(self, name: &[u8]) -> Option<usize> {
        let Table { names, slots } = self.table();
        let mut slot = hash(name);
        loop {
            let index = usize::from(slots[slot % SLOTS].checked_sub(1)?);
            if names[index].to_bytes() == name {
                return Some(index);
            }
            slot += 1;
        }
    }
}

/// More than four times as many as names.
const SLOTS: usize = 512;

struct Table {
    names: &'static [&'static CStr],
    /// Number of the name + 1, or 0. A name is in the slot of its hash or the next free one.
    slots: [u8; SLOTS],
}

impl Table {
    const fn new(names: &'static [&'static CStr]) -> Self {
        let mut slots = [0; SLOTS];
        let mut i = 0;
        while i < names.len() {
            let mut slot = hash(names[i].to_bytes());
            while slots[slot % SLOTS] != 0 {
                slot += 1;
            }
            i += 1;
            slots[slot % SLOTS] = i as u8;
        }
        Self { names, slots }
    }
}

/// Looks at a few letters only, which is enough to tell most of the names apart.
const fn hash(name: &[u8]) -> usize {
    let [first, .., b, c] = name else { return name.len() };
    let middle = name[name.len() / 2] as usize;
    name.len() * 7 + *first as usize * 31 + middle * 11 + *b as usize * 5 + *c as usize * 3
}

static GENERIC: Table = Table::new(&[
    c"M16",
    c"AK74",
    c"HandGrenade",
    c"M60",
    c"M4",
    c"Put",
    c"Throw",
    c"NVGoggles",
    c"CarHorn",
    c"TruckHorn",
    c"AK47",
    c"KozliceBall",
    c"KozliceShell",
    c"M21",
    c"GrenadeLauncher",
    c"AK47CZ",
    c"Kozlice",
    c"AK47GrenadeLauncher",
    c"SmokeShell",
    c"Binocular",
    c"Bullet7_6W",
    c"Bullet12_7W",
    c"Bullet7_6E",
    c"Bullet12_7E",
    c"Bullet7_6G",
    c"Bullet12_7G",
    c"BulletBurstW",
    c"BulletSingleW",
    c"BulletFullAutoW",
    c"BulletBurstE",
    c"BulletSingleE",
    c"BulletFullAutoE",
    c"BulletBurstG",
    c"BulletSingleG",
    c"BulletFullAutoG",
    c"ZsuCannon",
    c"MachineGun7_6",
    c"Wire",
    c"PK",
    c"AT3Launcher",
    c"Heat73",
    c"Gun73",
    c"AK74SU",
    c"Shell73",
    c"Heat120",
    c"Gun120",
    c"Shell120",
    c"RPGLauncher",
    c"LAWLauncher",
    c"StrokeFist",
    c"HellfireLauncherCobra",
    c"MachineGun30",
    c"ZuniLauncher38",
    c"SoldierEB",
    c"SoldierECrew",
    c"SoldierWB",
    c"SoldierWCrew",
    c"FenceWood",
    c"Danger",
    c"ObjectDestructed",
    c"objectId",
    c"objectPosition",
    c"objectCreator",
    c"vehicle",
    c"dammage",
    c"canSmoke",
    c"isDestroyed",
    c"destroyed",
    c"targetSide",
    c"name",
    c"type",
    c"magazines",
    c"initialUpdate",
    c"weapons",
    c"currentWeapon",
    c"magazineSlots",
    c"action",
    c"pilotLight",
    c"fireTarget",
    c"hit",
    c"isDead",
    c"position",
    c"fuelCargo",
    c"ammoCargo",
    c"infantryAmmoCargo",
    c"repairCargo",
    c"alloc",
    c"actionParam",
    c"actionParam2",
    c"id",
    c"actionParam3",
    c"supplying",
]);

static MOVES: Table = Table::new(&[
    c"stand",
    c"combatsprintrf",
    c"combatsprintf",
    c"combatsprintlf",
    c"combat",
    c"combatrunr",
    c"combatrunl",
    c"combatrunb",
    c"combatrunf",
    c"combatrunrb",
    c"crouchrunf",
    c"combatrelaxed",
    c"combatturnlrelaxed",
    c"combatturnrrelaxed",
    c"combatrelaxedstill",
    c"lyingfastcrawlf",
    c"lyingcrawlf",
    c"crouch",
    c"lying",
    c"crouchrunr",
    c"combatrunlb",
    c"crouchrunl",
    c"crouchrunrf",
    c"civilrunf",
    c"crouchrunlf",
    c"combatwalkf",
    c"combatrunrf",
    c"lyingcrawlrf",
    c"crouchrunlb",
    c"civil",
    c"combatrunlf",
    c"crouchrunb",
    c"crouchrunrb",
    c"lyingcrawllf",
    c"civillying",
    c"lyingcrawlb",
    c"lyingcrawllb",
    c"crouchsprintf",
    c"combatdeadver2",
    c"civillyingcrawlf",
    c"lyingcrawlrb",
    c"combatrundead",
    c"civillyingfastcrawlf",
    c"combatturnr",
    c"lyingturnl",
    c"combatturnl",
    c"civilwalkf",
    c"lyingdead",
    c"combatstillplayer",
    c"lyingturnr",
    c"combatwalkr",
    c"civilstillv1",
    c"civilrunrf",
    c"combatdeadver3",
    c"putdown",
    c"binoclying",
    c"binoc",
]);
