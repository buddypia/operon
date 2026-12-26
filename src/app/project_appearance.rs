//! Per-project and per-group icons and accent colours in the left session
//! column and project detail header (change 406).
//!
//! State persists in `project-appearance.json` beside `store-v2.json` and
//! user-uploaded icons live under `custom-icons/`, keeping `src/store.rs` and
//! `src/models.rs` untouched. All filesystem I/O and image decoding/normalizing
//! live in `src/util.rs`; all colour math lives in `ProjectColor` in
//! `src/theme.rs`.

use crate::*;
use rand_core::{OsRng, RngCore};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

fn project_appearance_schema_version() -> u32 {
    1
}

/// Twelve icon genres offered in the appearance picker (12 art + 14 glyphs each).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum AppearanceGenre {
    Dev,
    Animals,
    Nature,
    Space,
    Food,
    MusicArt,
    Games,
    Fantasy,
    Travel,
    Work,
    Craft,
    Abstract,
}

impl AppearanceGenre {
    pub(crate) const ALL: [Self; 12] = [
        Self::Dev,
        Self::Animals,
        Self::Nature,
        Self::Space,
        Self::Food,
        Self::MusicArt,
        Self::Games,
        Self::Fantasy,
        Self::Travel,
        Self::Work,
        Self::Craft,
        Self::Abstract,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Dev => tr("開発・テック"),
            Self::Animals => tr("動物・生き物"),
            Self::Nature => tr("自然・植物"),
            Self::Space => tr("宇宙・SF"),
            Self::Food => tr("食べ物・飲み物"),
            Self::MusicArt => tr("音楽・アート"),
            Self::Games => tr("ゲーム・スポーツ"),
            Self::Fantasy => tr("ファンタジー・魔法"),
            Self::Travel => tr("乗り物・旅"),
            Self::Work => tr("仕事・学び"),
            Self::Craft => tr("道具・科学"),
            Self::Abstract => tr("幾何学・シンボル"),
        }
    }

    pub(crate) fn search_key(self) -> &'static str {
        match self {
            Self::Dev => "dev tech code",
            Self::Animals => "animals creatures pet",
            Self::Nature => "nature plants botanic",
            Self::Space => "space scifi cosmos",
            Self::Food => "food drink meal",
            Self::MusicArt => "music art creative",
            Self::Games => "games sports play",
            Self::Fantasy => "fantasy magic rpg",
            Self::Travel => "travel vehicle trip",
            Self::Work => "work study office",
            Self::Craft => "craft tools science",
            Self::Abstract => "abstract geometric symbol",
        }
    }
}

/// Icon source chosen for a project or group.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub(crate) enum ItemIcon {
    Art(String),
    Glyph(String),
    Custom(String),
}

/// Saved appearance for one project or group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct ItemAppearance {
    #[serde(default)]
    pub(crate) icon: Option<ItemIcon>,
    #[serde(default, deserialize_with = "lenient_project_color")]
    pub(crate) color: ProjectColor,
}

/// Sidecar contents of `project-appearance.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProjectAppearanceStore {
    #[serde(default = "project_appearance_schema_version")]
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) items: BTreeMap<Uuid, ItemAppearance>,
}

impl Default for ProjectAppearanceStore {
    fn default() -> Self {
        Self {
            version: project_appearance_schema_version(),
            items: BTreeMap::new(),
        }
    }
}

impl Hash for ProjectAppearanceStore {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.version.hash(state);
        self.items.len().hash(state);
        for (id, appearance) in &self.items {
            id.hash(state);
            appearance.hash(state);
        }
    }
}

pub(crate) struct ArtIconEntry {
    pub(crate) id: &'static str,
    pub(crate) genre: AppearanceGenre,
    pub(crate) keywords: &'static str,
    pub(crate) bytes: &'static [u8],
}

pub(crate) struct GlyphIconEntry {
    pub(crate) id: &'static str,
    pub(crate) genre: AppearanceGenre,
    pub(crate) keywords: &'static str,
    pub(crate) glyph: &'static str,
}

macro_rules! art_icon {
    ($id:literal, $genre:expr, $kw:literal) => {
        ArtIconEntry {
            id: $id,
            genre: $genre,
            keywords: $kw,
            bytes: include_bytes!(concat!("../../assets/project-icons/", $id, ".webp")),
        }
    };
}

/// 144 original bundled artwork icons (12 genres × 12 icons, 128×128 WebP).
pub(crate) const ART_ICON_CATALOG: &[ArtIconEntry] = &[
    // dev
    art_icon!(
        "dev_terminal",
        AppearanceGenre::Dev,
        "terminal cli shell console"
    ),
    art_icon!(
        "dev_code",
        AppearanceGenre::Dev,
        "code brackets programming"
    ),
    art_icon!(
        "dev_server",
        AppearanceGenre::Dev,
        "server rack backend infra"
    ),
    art_icon!(
        "dev_database",
        AppearanceGenre::Dev,
        "database db sql storage"
    ),
    art_icon!(
        "dev_circuit",
        AppearanceGenre::Dev,
        "circuit chip hardware cpu"
    ),
    art_icon!("dev_cloud", AppearanceGenre::Dev, "cloud sync deploy saas"),
    art_icon!("dev_robot", AppearanceGenre::Dev, "robot ai bot agent"),
    art_icon!(
        "dev_satellite",
        AppearanceGenre::Dev,
        "satellite network orbit"
    ),
    art_icon!("dev_bug", AppearanceGenre::Dev, "bug beetle debug issue"),
    art_icon!("dev_api", AppearanceGenre::Dev, "api nodes graph connect"),
    art_icon!(
        "dev_container",
        AppearanceGenre::Dev,
        "container box cargo package"
    ),
    art_icon!(
        "dev_shield",
        AppearanceGenre::Dev,
        "shield security auth guard"
    ),
    // animals
    art_icon!(
        "animals_fox",
        AppearanceGenre::Animals,
        "fox animal orange wild"
    ),
    art_icon!(
        "animals_cat",
        AppearanceGenre::Animals,
        "cat kitty feline pet"
    ),
    art_icon!(
        "animals_dog",
        AppearanceGenre::Animals,
        "dog puppy canine pet"
    ),
    art_icon!(
        "animals_owl",
        AppearanceGenre::Animals,
        "owl bird night wise"
    ),
    art_icon!(
        "animals_panda",
        AppearanceGenre::Animals,
        "panda bear bamboo cute"
    ),
    art_icon!(
        "animals_whale",
        AppearanceGenre::Animals,
        "whale ocean sea marine"
    ),
    art_icon!(
        "animals_octopus",
        AppearanceGenre::Animals,
        "octopus squid sea marine"
    ),
    art_icon!(
        "animals_penguin",
        AppearanceGenre::Animals,
        "penguin bird ice arctic"
    ),
    art_icon!(
        "animals_bear",
        AppearanceGenre::Animals,
        "bear cub forest animal"
    ),
    art_icon!(
        "animals_deer",
        AppearanceGenre::Animals,
        "deer stag antlers forest"
    ),
    art_icon!(
        "animals_butterfly",
        AppearanceGenre::Animals,
        "butterfly insect wings"
    ),
    art_icon!(
        "animals_shiba",
        AppearanceGenre::Animals,
        "shiba inu dog pet japan"
    ),
    // nature
    art_icon!(
        "nature_bonsai",
        AppearanceGenre::Nature,
        "bonsai tree pine zen"
    ),
    art_icon!(
        "nature_sakura",
        AppearanceGenre::Nature,
        "sakura cherry blossom flower"
    ),
    art_icon!(
        "nature_mountain",
        AppearanceGenre::Nature,
        "mountain alpine peak snow"
    ),
    art_icon!(
        "nature_wave",
        AppearanceGenre::Nature,
        "wave ocean sea water"
    ),
    art_icon!(
        "nature_cactus",
        AppearanceGenre::Nature,
        "cactus desert plant pot"
    ),
    art_icon!(
        "nature_mushroom",
        AppearanceGenre::Nature,
        "mushroom forest fungi"
    ),
    art_icon!(
        "nature_maple",
        AppearanceGenre::Nature,
        "maple leaf autumn fall"
    ),
    art_icon!(
        "nature_sunflower",
        AppearanceGenre::Nature,
        "sunflower bloom yellow"
    ),
    art_icon!(
        "nature_aurora",
        AppearanceGenre::Nature,
        "aurora sky lights arctic"
    ),
    art_icon!(
        "nature_crystal",
        AppearanceGenre::Nature,
        "crystal amethyst mineral gem"
    ),
    art_icon!(
        "nature_pine",
        AppearanceGenre::Nature,
        "pine evergreen forest tree"
    ),
    art_icon!(
        "nature_lotus",
        AppearanceGenre::Nature,
        "lotus flower pond water"
    ),
    // space
    art_icon!(
        "space_rocket",
        AppearanceGenre::Space,
        "rocket launch ship space"
    ),
    art_icon!(
        "space_saturn",
        AppearanceGenre::Space,
        "saturn planet ring orbit"
    ),
    art_icon!(
        "space_astronaut",
        AppearanceGenre::Space,
        "astronaut helmet cosmonaut"
    ),
    art_icon!("space_ufo", AppearanceGenre::Space, "ufo saucer alien beam"),
    art_icon!(
        "space_comet",
        AppearanceGenre::Space,
        "comet meteor streak tail"
    ),
    art_icon!(
        "space_nebula",
        AppearanceGenre::Space,
        "nebula cosmic cloud dust"
    ),
    art_icon!(
        "space_moon",
        AppearanceGenre::Space,
        "moon crescent night stars"
    ),
    art_icon!(
        "space_telescope",
        AppearanceGenre::Space,
        "telescope astronomy lens"
    ),
    art_icon!(
        "space_station",
        AppearanceGenre::Space,
        "station orbit solar space"
    ),
    art_icon!(
        "space_galaxy",
        AppearanceGenre::Space,
        "galaxy spiral cosmos"
    ),
    art_icon!(
        "space_rover",
        AppearanceGenre::Space,
        "rover mars exploration"
    ),
    art_icon!(
        "space_star",
        AppearanceGenre::Space,
        "star radiant gold burst"
    ),
    // food
    art_icon!(
        "food_coffee",
        AppearanceGenre::Food,
        "coffee mug cafe espresso"
    ),
    art_icon!(
        "food_ramen",
        AppearanceGenre::Food,
        "ramen noodle bowl soup"
    ),
    art_icon!(
        "food_sushi",
        AppearanceGenre::Food,
        "sushi nigiri salmon rice"
    ),
    art_icon!(
        "food_pizza",
        AppearanceGenre::Food,
        "pizza slice cheese pepperoni"
    ),
    art_icon!(
        "food_burger",
        AppearanceGenre::Food,
        "burger hamburger sandwich"
    ),
    art_icon!(
        "food_donut",
        AppearanceGenre::Food,
        "donut doughnut sweet pink"
    ),
    art_icon!(
        "food_matcha",
        AppearanceGenre::Food,
        "matcha green tea latte"
    ),
    art_icon!(
        "food_croissant",
        AppearanceGenre::Food,
        "croissant bakery bread"
    ),
    art_icon!(
        "food_onigiri",
        AppearanceGenre::Food,
        "onigiri rice ball nori"
    ),
    art_icon!(
        "food_avocado",
        AppearanceGenre::Food,
        "avocado green fruit fresh"
    ),
    art_icon!(
        "food_cupcake",
        AppearanceGenre::Food,
        "cupcake cake cherry sweet"
    ),
    art_icon!("food_bento", AppearanceGenre::Food, "bento lunch box meal"),
    // music_art
    art_icon!(
        "music_art_headphones",
        AppearanceGenre::MusicArt,
        "headphones audio sound"
    ),
    art_icon!(
        "music_art_vinyl",
        AppearanceGenre::MusicArt,
        "vinyl record lp music"
    ),
    art_icon!(
        "music_art_guitar",
        AppearanceGenre::MusicArt,
        "guitar acoustic instrument"
    ),
    art_icon!(
        "music_art_piano",
        AppearanceGenre::MusicArt,
        "piano keys keyboard music"
    ),
    art_icon!(
        "music_art_palette",
        AppearanceGenre::MusicArt,
        "palette paint art brush"
    ),
    art_icon!(
        "music_art_camera",
        AppearanceGenre::MusicArt,
        "camera photo film lens"
    ),
    art_icon!(
        "music_art_cinema",
        AppearanceGenre::MusicArt,
        "cinema movie clapperboard"
    ),
    art_icon!(
        "music_art_microphone",
        AppearanceGenre::MusicArt,
        "microphone mic vocal podcast"
    ),
    art_icon!(
        "music_art_synthesizer",
        AppearanceGenre::MusicArt,
        "synthesizer synth midi pad"
    ),
    art_icon!(
        "music_art_origami",
        AppearanceGenre::MusicArt,
        "origami crane paper craft"
    ),
    art_icon!(
        "music_art_fountain_pen",
        AppearanceGenre::MusicArt,
        "fountain pen nib ink write"
    ),
    art_icon!(
        "music_art_violin",
        AppearanceGenre::MusicArt,
        "violin strings classical"
    ),
    // games
    art_icon!(
        "games_gamepad",
        AppearanceGenre::Games,
        "gamepad controller console"
    ),
    art_icon!(
        "games_dice",
        AppearanceGenre::Games,
        "dice boardgame random luck"
    ),
    art_icon!(
        "games_chess",
        AppearanceGenre::Games,
        "chess knight strategy board"
    ),
    art_icon!(
        "games_trophy",
        AppearanceGenre::Games,
        "trophy cup winner award"
    ),
    art_icon!(
        "games_arcade",
        AppearanceGenre::Games,
        "arcade joystick retro game"
    ),
    art_icon!(
        "games_soccer",
        AppearanceGenre::Games,
        "soccer football ball sport"
    ),
    art_icon!(
        "games_basketball",
        AppearanceGenre::Games,
        "basketball hoop orange sport"
    ),
    art_icon!(
        "games_bowling",
        AppearanceGenre::Games,
        "bowling ball pin strike"
    ),
    art_icon!(
        "games_darts",
        AppearanceGenre::Games,
        "darts target bullseye aim"
    ),
    art_icon!(
        "games_medal",
        AppearanceGenre::Games,
        "medal ribbon gold award"
    ),
    art_icon!(
        "games_puzzle",
        AppearanceGenre::Games,
        "puzzle jigsaw piece logic"
    ),
    art_icon!(
        "games_cards",
        AppearanceGenre::Games,
        "cards playing deck poker"
    ),
    // fantasy
    art_icon!(
        "fantasy_dragon",
        AppearanceGenre::Fantasy,
        "dragon wyrm fantasy fire"
    ),
    art_icon!(
        "fantasy_crystal_ball",
        AppearanceGenre::Fantasy,
        "crystal ball oracle magic"
    ),
    art_icon!(
        "fantasy_potion",
        AppearanceGenre::Fantasy,
        "potion flask elixir alchemy"
    ),
    art_icon!(
        "fantasy_wizard_hat",
        AppearanceGenre::Fantasy,
        "wizard hat mage magic"
    ),
    art_icon!(
        "fantasy_sword",
        AppearanceGenre::Fantasy,
        "sword blade weapon rpg"
    ),
    art_icon!(
        "fantasy_castle",
        AppearanceGenre::Fantasy,
        "castle turret tower fort"
    ),
    art_icon!(
        "fantasy_phoenix",
        AppearanceGenre::Fantasy,
        "phoenix bird fire myth"
    ),
    art_icon!(
        "fantasy_lantern",
        AppearanceGenre::Fantasy,
        "lantern light lamp warm"
    ),
    art_icon!(
        "fantasy_grimoire",
        AppearanceGenre::Fantasy,
        "grimoire spellbook tome magic"
    ),
    art_icon!(
        "fantasy_crown",
        AppearanceGenre::Fantasy,
        "crown royal king queen"
    ),
    art_icon!(
        "fantasy_compass_rune",
        AppearanceGenre::Fantasy,
        "compass rune celestial"
    ),
    art_icon!(
        "fantasy_treasure",
        AppearanceGenre::Fantasy,
        "treasure chest gold loot"
    ),
    // travel
    art_icon!(
        "travel_airplane",
        AppearanceGenre::Travel,
        "airplane flight jet travel"
    ),
    art_icon!(
        "travel_shinkansen",
        AppearanceGenre::Travel,
        "shinkansen train bullet rail"
    ),
    art_icon!(
        "travel_sailboat",
        AppearanceGenre::Travel,
        "sailboat yacht sea wind"
    ),
    art_icon!(
        "travel_lighthouse",
        AppearanceGenre::Travel,
        "lighthouse beacon coast"
    ),
    art_icon!(
        "travel_tent",
        AppearanceGenre::Travel,
        "tent camp outdoor nature"
    ),
    art_icon!(
        "travel_backpack",
        AppearanceGenre::Travel,
        "backpack rucksack hike"
    ),
    art_icon!(
        "travel_hot_air_balloon",
        AppearanceGenre::Travel,
        "balloon sky float travel"
    ),
    art_icon!(
        "travel_scooter",
        AppearanceGenre::Travel,
        "scooter moped bike ride"
    ),
    art_icon!(
        "travel_torii",
        AppearanceGenre::Travel,
        "torii shrine gate japan"
    ),
    art_icon!(
        "travel_globe",
        AppearanceGenre::Travel,
        "globe earth world map"
    ),
    art_icon!(
        "travel_suitcase",
        AppearanceGenre::Travel,
        "suitcase luggage trip"
    ),
    art_icon!(
        "travel_submarine",
        AppearanceGenre::Travel,
        "submarine underwater sea"
    ),
    // work
    art_icon!(
        "work_briefcase",
        AppearanceGenre::Work,
        "briefcase business office"
    ),
    art_icon!(
        "work_notebook",
        AppearanceGenre::Work,
        "notebook journal notes"
    ),
    art_icon!(
        "work_chart",
        AppearanceGenre::Work,
        "chart analytics graph metrics"
    ),
    art_icon!(
        "work_books",
        AppearanceGenre::Work,
        "books library reading study"
    ),
    art_icon!(
        "work_grad_cap",
        AppearanceGenre::Work,
        "graduation cap study edu"
    ),
    art_icon!(
        "work_calendar",
        AppearanceGenre::Work,
        "calendar schedule date plan"
    ),
    art_icon!(
        "work_megaphone",
        AppearanceGenre::Work,
        "megaphone announce marketing"
    ),
    art_icon!(
        "work_piggy_bank",
        AppearanceGenre::Work,
        "piggy bank finance savings"
    ),
    art_icon!(
        "work_storefront",
        AppearanceGenre::Work,
        "storefront shop retail"
    ),
    art_icon!(
        "work_lightbulb",
        AppearanceGenre::Work,
        "lightbulb idea spark"
    ),
    art_icon!(
        "work_target",
        AppearanceGenre::Work,
        "target goal bullseye okr"
    ),
    art_icon!(
        "work_inbox",
        AppearanceGenre::Work,
        "inbox mail tray message"
    ),
    // craft
    art_icon!(
        "craft_wrench",
        AppearanceGenre::Craft,
        "wrench tool repair fix"
    ),
    art_icon!(
        "craft_flask",
        AppearanceGenre::Craft,
        "flask chemistry lab science"
    ),
    art_icon!(
        "craft_microscope",
        AppearanceGenre::Craft,
        "microscope lab biology"
    ),
    art_icon!(
        "craft_dna",
        AppearanceGenre::Craft,
        "dna helix genetics bio"
    ),
    art_icon!(
        "craft_magnet",
        AppearanceGenre::Craft,
        "magnet physics attract"
    ),
    art_icon!(
        "craft_gear",
        AppearanceGenre::Craft,
        "gear cog engine settings"
    ),
    art_icon!(
        "craft_blueprint",
        AppearanceGenre::Craft,
        "blueprint plan architecture"
    ),
    art_icon!(
        "craft_anvil",
        AppearanceGenre::Craft,
        "anvil forge smith craft"
    ),
    art_icon!(
        "craft_prism",
        AppearanceGenre::Craft,
        "prism spectrum light optics"
    ),
    art_icon!(
        "craft_hourglass",
        AppearanceGenre::Craft,
        "hourglass timer sand time"
    ),
    art_icon!(
        "craft_toolbox",
        AppearanceGenre::Craft,
        "toolbox workshop kit"
    ),
    art_icon!(
        "craft_package",
        AppearanceGenre::Craft,
        "package parcel box ship"
    ),
    // abstract
    art_icon!(
        "abstract_gem",
        AppearanceGenre::Abstract,
        "gem diamond jewel crystal"
    ),
    art_icon!(
        "abstract_infinity",
        AppearanceGenre::Abstract,
        "infinity loop mobius"
    ),
    art_icon!(
        "abstract_origami_cube",
        AppearanceGenre::Abstract,
        "cube isometric origami 3d"
    ),
    art_icon!(
        "abstract_prism_wave",
        AppearanceGenre::Abstract,
        "wave prism ribbon spectrum"
    ),
    art_icon!(
        "abstract_spiral",
        AppearanceGenre::Abstract,
        "spiral swirl fibonacci"
    ),
    art_icon!(
        "abstract_portal",
        AppearanceGenre::Abstract,
        "portal ring vortex glow"
    ),
    art_icon!(
        "abstract_flame",
        AppearanceGenre::Abstract,
        "flame fire energy heat"
    ),
    art_icon!(
        "abstract_bolt",
        AppearanceGenre::Abstract,
        "bolt lightning electric fast"
    ),
    art_icon!(
        "abstract_hex_grid",
        AppearanceGenre::Abstract,
        "hexagon grid honeycomb mesh"
    ),
    art_icon!(
        "abstract_orb",
        AppearanceGenre::Abstract,
        "orb sphere pearl glass"
    ),
    art_icon!(
        "abstract_ribbon",
        AppearanceGenre::Abstract,
        "ribbon knot silk loop"
    ),
    art_icon!(
        "abstract_spark",
        AppearanceGenre::Abstract,
        "spark starburst gleam star"
    ),
];

/// 168 tintable Phosphor vector icons (12 genres × 14 icons, no brand logos).
pub(crate) const GLYPH_ICON_CATALOG: &[GlyphIconEntry] = &[
    // Dev (14)
    GlyphIconEntry {
        id: "dev_g_code",
        genre: AppearanceGenre::Dev,
        keywords: "code source dev",
        glyph: icons::CODE,
    },
    GlyphIconEntry {
        id: "dev_g_terminal",
        genre: AppearanceGenre::Dev,
        keywords: "terminal shell cli",
        glyph: icons::TERMINAL_WINDOW,
    },
    GlyphIconEntry {
        id: "dev_g_branch",
        genre: AppearanceGenre::Dev,
        keywords: "git branch version",
        glyph: icons::GIT_BRANCH,
    },
    GlyphIconEntry {
        id: "dev_g_database",
        genre: AppearanceGenre::Dev,
        keywords: "database db sql",
        glyph: icons::DATABASE,
    },
    GlyphIconEntry {
        id: "dev_g_cpu",
        genre: AppearanceGenre::Dev,
        keywords: "cpu chip processor",
        glyph: icons::CPU,
    },
    GlyphIconEntry {
        id: "dev_g_bug",
        genre: AppearanceGenre::Dev,
        keywords: "bug debug issue",
        glyph: icons::BUG,
    },
    GlyphIconEntry {
        id: "dev_g_cloud",
        genre: AppearanceGenre::Dev,
        keywords: "cloud server deploy",
        glyph: icons::CLOUD,
    },
    GlyphIconEntry {
        id: "dev_g_globe",
        genre: AppearanceGenre::Dev,
        keywords: "globe web network",
        glyph: icons::GLOBE,
    },
    GlyphIconEntry {
        id: "dev_g_plugs",
        genre: AppearanceGenre::Dev,
        keywords: "plug api connect",
        glyph: icons::PLUGS_CONNECTED,
    },
    GlyphIconEntry {
        id: "dev_g_brackets",
        genre: AppearanceGenre::Dev,
        keywords: "brackets json curly",
        glyph: icons::BRACKETS_CURLY,
    },
    GlyphIconEntry {
        id: "dev_g_robot",
        genre: AppearanceGenre::Dev,
        keywords: "robot ai agent",
        glyph: icons::ROBOT,
    },
    GlyphIconEntry {
        id: "dev_g_drives",
        genre: AppearanceGenre::Dev,
        keywords: "server rack storage",
        glyph: icons::HARD_DRIVES,
    },
    GlyphIconEntry {
        id: "dev_g_circuit",
        genre: AppearanceGenre::Dev,
        keywords: "circuit board hardware",
        glyph: icons::CIRCUITRY,
    },
    GlyphIconEntry {
        id: "dev_g_gpu",
        genre: AppearanceGenre::Dev,
        keywords: "gpu graphics card",
        glyph: icons::GRAPHICS_CARD,
    },
    // Animals (14)
    GlyphIconEntry {
        id: "animals_g_cat",
        genre: AppearanceGenre::Animals,
        keywords: "cat pet feline",
        glyph: icons::CAT,
    },
    GlyphIconEntry {
        id: "animals_g_dog",
        genre: AppearanceGenre::Animals,
        keywords: "dog pet puppy",
        glyph: icons::DOG,
    },
    GlyphIconEntry {
        id: "animals_g_bird",
        genre: AppearanceGenre::Animals,
        keywords: "bird wing sky",
        glyph: icons::BIRD,
    },
    GlyphIconEntry {
        id: "animals_g_fish",
        genre: AppearanceGenre::Animals,
        keywords: "fish sea ocean",
        glyph: icons::FISH,
    },
    GlyphIconEntry {
        id: "animals_g_butterfly",
        genre: AppearanceGenre::Animals,
        keywords: "butterfly insect",
        glyph: icons::BUTTERFLY,
    },
    GlyphIconEntry {
        id: "animals_g_paw",
        genre: AppearanceGenre::Animals,
        keywords: "paw print animal",
        glyph: icons::PAW_PRINT,
    },
    GlyphIconEntry {
        id: "animals_g_rabbit",
        genre: AppearanceGenre::Animals,
        keywords: "rabbit bunny hop",
        glyph: icons::RABBIT,
    },
    GlyphIconEntry {
        id: "animals_g_horse",
        genre: AppearanceGenre::Animals,
        keywords: "horse steed run",
        glyph: icons::HORSE,
    },
    GlyphIconEntry {
        id: "animals_g_cow",
        genre: AppearanceGenre::Animals,
        keywords: "cow farm milk",
        glyph: icons::COW,
    },
    GlyphIconEntry {
        id: "animals_g_shrimp",
        genre: AppearanceGenre::Animals,
        keywords: "shrimp ocean prawn",
        glyph: icons::SHRIMP,
    },
    GlyphIconEntry {
        id: "animals_g_beetle",
        genre: AppearanceGenre::Animals,
        keywords: "beetle bug insect",
        glyph: icons::BUG_BEETLE,
    },
    GlyphIconEntry {
        id: "animals_g_feather",
        genre: AppearanceGenre::Animals,
        keywords: "feather plume bird",
        glyph: icons::FEATHER,
    },
    GlyphIconEntry {
        id: "animals_g_bone",
        genre: AppearanceGenre::Animals,
        keywords: "bone pet treat",
        glyph: icons::BONE,
    },
    GlyphIconEntry {
        id: "animals_g_egg",
        genre: AppearanceGenre::Animals,
        keywords: "egg nest hatch",
        glyph: icons::EGG,
    },
    // Nature (14)
    GlyphIconEntry {
        id: "nature_g_leaf",
        genre: AppearanceGenre::Nature,
        keywords: "leaf plant eco",
        glyph: icons::LEAF,
    },
    GlyphIconEntry {
        id: "nature_g_tree",
        genre: AppearanceGenre::Nature,
        keywords: "tree forest wood",
        glyph: icons::TREE,
    },
    GlyphIconEntry {
        id: "nature_g_pine",
        genre: AppearanceGenre::Nature,
        keywords: "pine evergreen",
        glyph: icons::TREE_EVERGREEN,
    },
    GlyphIconEntry {
        id: "nature_g_palm",
        genre: AppearanceGenre::Nature,
        keywords: "palm tropical beach",
        glyph: icons::TREE_PALM,
    },
    GlyphIconEntry {
        id: "nature_g_flower",
        genre: AppearanceGenre::Nature,
        keywords: "flower blossom bloom",
        glyph: icons::FLOWER,
    },
    GlyphIconEntry {
        id: "nature_g_lotus",
        genre: AppearanceGenre::Nature,
        keywords: "lotus zen pond",
        glyph: icons::FLOWER_LOTUS,
    },
    GlyphIconEntry {
        id: "nature_g_tulip",
        genre: AppearanceGenre::Nature,
        keywords: "tulip spring flower",
        glyph: icons::FLOWER_TULIP,
    },
    GlyphIconEntry {
        id: "nature_g_cactus",
        genre: AppearanceGenre::Nature,
        keywords: "cactus desert plant",
        glyph: icons::CACTUS,
    },
    GlyphIconEntry {
        id: "nature_g_clover",
        genre: AppearanceGenre::Nature,
        keywords: "clover luck green",
        glyph: icons::CLOVER,
    },
    GlyphIconEntry {
        id: "nature_g_mountains",
        genre: AppearanceGenre::Nature,
        keywords: "mountains peak hike",
        glyph: icons::MOUNTAINS,
    },
    GlyphIconEntry {
        id: "nature_g_sun",
        genre: AppearanceGenre::Nature,
        keywords: "sun bright day",
        glyph: icons::SUN,
    },
    GlyphIconEntry {
        id: "nature_g_snowflake",
        genre: AppearanceGenre::Nature,
        keywords: "snowflake winter ice",
        glyph: icons::SNOWFLAKE,
    },
    GlyphIconEntry {
        id: "nature_g_drop",
        genre: AppearanceGenre::Nature,
        keywords: "drop water rain",
        glyph: icons::DROP,
    },
    GlyphIconEntry {
        id: "nature_g_waves",
        genre: AppearanceGenre::Nature,
        keywords: "waves sea ocean",
        glyph: icons::WAVES,
    },
    // Space (14)
    GlyphIconEntry {
        id: "space_g_rocket",
        genre: AppearanceGenre::Space,
        keywords: "rocket space ship",
        glyph: icons::ROCKET,
    },
    GlyphIconEntry {
        id: "space_g_launch",
        genre: AppearanceGenre::Space,
        keywords: "rocket launch blast",
        glyph: icons::ROCKET_LAUNCH,
    },
    GlyphIconEntry {
        id: "space_g_planet",
        genre: AppearanceGenre::Space,
        keywords: "planet ring saturn",
        glyph: icons::PLANET,
    },
    GlyphIconEntry {
        id: "space_g_meteor",
        genre: AppearanceGenre::Space,
        keywords: "meteor comet fall",
        glyph: icons::METEOR,
    },
    GlyphIconEntry {
        id: "space_g_moon",
        genre: AppearanceGenre::Space,
        keywords: "moon night crescent",
        glyph: icons::MOON,
    },
    GlyphIconEntry {
        id: "space_g_moon_stars",
        genre: AppearanceGenre::Space,
        keywords: "moon stars sky",
        glyph: icons::MOON_STARS,
    },
    GlyphIconEntry {
        id: "space_g_shooting_star",
        genre: AppearanceGenre::Space,
        keywords: "shooting star wish",
        glyph: icons::SHOOTING_STAR,
    },
    GlyphIconEntry {
        id: "space_g_ufo",
        genre: AppearanceGenre::Space,
        keywords: "ufo saucer space",
        glyph: icons::FLYING_SAUCER,
    },
    GlyphIconEntry {
        id: "space_g_alien",
        genre: AppearanceGenre::Space,
        keywords: "alien scifi space",
        glyph: icons::ALIEN,
    },
    GlyphIconEntry {
        id: "space_g_atom",
        genre: AppearanceGenre::Space,
        keywords: "atom orbit physics",
        glyph: icons::ATOM,
    },
    GlyphIconEntry {
        id: "space_g_globe_stand",
        genre: AppearanceGenre::Space,
        keywords: "globe stand earth",
        glyph: icons::GLOBE_STAND,
    },
    GlyphIconEntry {
        id: "space_g_compass_rose",
        genre: AppearanceGenre::Space,
        keywords: "compass star north",
        glyph: icons::COMPASS_ROSE,
    },
    GlyphIconEntry {
        id: "space_g_solar",
        genre: AppearanceGenre::Space,
        keywords: "solar panel energy",
        glyph: icons::SOLAR_PANEL,
    },
    GlyphIconEntry {
        id: "space_g_vr",
        genre: AppearanceGenre::Space,
        keywords: "vr virtual reality",
        glyph: icons::VIRTUAL_REALITY,
    },
    // Food (14)
    GlyphIconEntry {
        id: "food_g_coffee",
        genre: AppearanceGenre::Food,
        keywords: "coffee cafe drink",
        glyph: icons::COFFEE,
    },
    GlyphIconEntry {
        id: "food_g_bean",
        genre: AppearanceGenre::Food,
        keywords: "coffee bean roast",
        glyph: icons::COFFEE_BEAN,
    },
    GlyphIconEntry {
        id: "food_g_pizza",
        genre: AppearanceGenre::Food,
        keywords: "pizza slice food",
        glyph: icons::PIZZA,
    },
    GlyphIconEntry {
        id: "food_g_burger",
        genre: AppearanceGenre::Food,
        keywords: "hamburger burger meal",
        glyph: icons::HAMBURGER,
    },
    GlyphIconEntry {
        id: "food_g_cake",
        genre: AppearanceGenre::Food,
        keywords: "cake party sweet",
        glyph: icons::CAKE,
    },
    GlyphIconEntry {
        id: "food_g_cookie",
        genre: AppearanceGenre::Food,
        keywords: "cookie snack sweet",
        glyph: icons::COOKIE,
    },
    GlyphIconEntry {
        id: "food_g_ice_cream",
        genre: AppearanceGenre::Food,
        keywords: "ice cream dessert",
        glyph: icons::ICE_CREAM,
    },
    GlyphIconEntry {
        id: "food_g_bowl",
        genre: AppearanceGenre::Food,
        keywords: "ramen bowl soup",
        glyph: icons::BOWL_STEAM,
    },
    GlyphIconEntry {
        id: "food_g_onigiri",
        genre: AppearanceGenre::Food,
        keywords: "onigiri rice ball",
        glyph: icons::ONIGIRI,
    },
    GlyphIconEntry {
        id: "food_g_avocado",
        genre: AppearanceGenre::Food,
        keywords: "avocado green food",
        glyph: icons::AVOCADO,
    },
    GlyphIconEntry {
        id: "food_g_carrot",
        genre: AppearanceGenre::Food,
        keywords: "carrot vegetable",
        glyph: icons::CARROT,
    },
    GlyphIconEntry {
        id: "food_g_cheese",
        genre: AppearanceGenre::Food,
        keywords: "cheese dairy slice",
        glyph: icons::CHEESE,
    },
    GlyphIconEntry {
        id: "food_g_cherries",
        genre: AppearanceGenre::Food,
        keywords: "cherries fruit red",
        glyph: icons::CHERRIES,
    },
    GlyphIconEntry {
        id: "food_g_utensils",
        genre: AppearanceGenre::Food,
        keywords: "fork knife dining",
        glyph: icons::FORK_KNIFE,
    },
    // MusicArt (14)
    GlyphIconEntry {
        id: "music_g_note",
        genre: AppearanceGenre::MusicArt,
        keywords: "music note melody",
        glyph: icons::MUSIC_NOTE,
    },
    GlyphIconEntry {
        id: "music_g_notes",
        genre: AppearanceGenre::MusicArt,
        keywords: "music notes song",
        glyph: icons::MUSIC_NOTES,
    },
    GlyphIconEntry {
        id: "music_g_guitar",
        genre: AppearanceGenre::MusicArt,
        keywords: "guitar instrument",
        glyph: icons::GUITAR,
    },
    GlyphIconEntry {
        id: "music_g_piano",
        genre: AppearanceGenre::MusicArt,
        keywords: "piano keys synth",
        glyph: icons::PIANO_KEYS,
    },
    GlyphIconEntry {
        id: "music_g_headphones",
        genre: AppearanceGenre::MusicArt,
        keywords: "headphones audio",
        glyph: icons::HEADPHONES,
    },
    GlyphIconEntry {
        id: "music_g_mic",
        genre: AppearanceGenre::MusicArt,
        keywords: "microphone vocal",
        glyph: icons::MICROPHONE_STAGE,
    },
    GlyphIconEntry {
        id: "music_g_vinyl",
        genre: AppearanceGenre::MusicArt,
        keywords: "vinyl record lp",
        glyph: icons::VINYL_RECORD,
    },
    GlyphIconEntry {
        id: "music_g_palette",
        genre: AppearanceGenre::MusicArt,
        keywords: "palette color art",
        glyph: icons::PALETTE,
    },
    GlyphIconEntry {
        id: "music_g_brush",
        genre: AppearanceGenre::MusicArt,
        keywords: "paint brush draw",
        glyph: icons::PAINT_BRUSH,
    },
    GlyphIconEntry {
        id: "music_g_camera",
        genre: AppearanceGenre::MusicArt,
        keywords: "camera photo lens",
        glyph: icons::CAMERA,
    },
    GlyphIconEntry {
        id: "music_g_slate",
        genre: AppearanceGenre::MusicArt,
        keywords: "film slate movie",
        glyph: icons::FILM_SLATE,
    },
    GlyphIconEntry {
        id: "music_g_pen_nib",
        genre: AppearanceGenre::MusicArt,
        keywords: "pen nib design",
        glyph: icons::PEN_NIB,
    },
    GlyphIconEntry {
        id: "music_g_mask",
        genre: AppearanceGenre::MusicArt,
        keywords: "mask theater drama",
        glyph: icons::MASK_HAPPY,
    },
    GlyphIconEntry {
        id: "music_g_disco",
        genre: AppearanceGenre::MusicArt,
        keywords: "disco ball party",
        glyph: icons::DISCO_BALL,
    },
    // Games (14)
    GlyphIconEntry {
        id: "games_g_controller",
        genre: AppearanceGenre::Games,
        keywords: "gamepad controller",
        glyph: icons::GAME_CONTROLLER,
    },
    GlyphIconEntry {
        id: "games_g_joystick",
        genre: AppearanceGenre::Games,
        keywords: "joystick arcade",
        glyph: icons::JOYSTICK,
    },
    GlyphIconEntry {
        id: "games_g_dice",
        genre: AppearanceGenre::Games,
        keywords: "dice random board",
        glyph: icons::DICE_FIVE,
    },
    GlyphIconEntry {
        id: "games_g_poker",
        genre: AppearanceGenre::Games,
        keywords: "poker chip casino",
        glyph: icons::POKER_CHIP,
    },
    GlyphIconEntry {
        id: "games_g_puzzle",
        genre: AppearanceGenre::Games,
        keywords: "puzzle piece jigsaw",
        glyph: icons::PUZZLE_PIECE,
    },
    GlyphIconEntry {
        id: "games_g_trophy",
        genre: AppearanceGenre::Games,
        keywords: "trophy award win",
        glyph: icons::TROPHY,
    },
    GlyphIconEntry {
        id: "games_g_medal",
        genre: AppearanceGenre::Games,
        keywords: "medal prize ribbon",
        glyph: icons::MEDAL,
    },
    GlyphIconEntry {
        id: "games_g_soccer",
        genre: AppearanceGenre::Games,
        keywords: "soccer football",
        glyph: icons::SOCCER_BALL,
    },
    GlyphIconEntry {
        id: "games_g_basketball",
        genre: AppearanceGenre::Games,
        keywords: "basketball hoop",
        glyph: icons::BASKETBALL,
    },
    GlyphIconEntry {
        id: "games_g_baseball",
        genre: AppearanceGenre::Games,
        keywords: "baseball sport",
        glyph: icons::BASEBALL,
    },
    GlyphIconEntry {
        id: "games_g_tennis",
        genre: AppearanceGenre::Games,
        keywords: "tennis ball sport",
        glyph: icons::TENNIS_BALL,
    },
    GlyphIconEntry {
        id: "games_g_bowling",
        genre: AppearanceGenre::Games,
        keywords: "bowling ball pin",
        glyph: icons::BOWLING_BALL,
    },
    GlyphIconEntry {
        id: "games_g_barbell",
        genre: AppearanceGenre::Games,
        keywords: "barbell gym fitness",
        glyph: icons::BARBELL,
    },
    GlyphIconEntry {
        id: "games_g_flag",
        genre: AppearanceGenre::Games,
        keywords: "flag checkered race",
        glyph: icons::FLAG_CHECKERED,
    },
    // Fantasy (14)
    GlyphIconEntry {
        id: "fantasy_g_crown",
        genre: AppearanceGenre::Fantasy,
        keywords: "crown royal king",
        glyph: icons::CROWN,
    },
    GlyphIconEntry {
        id: "fantasy_g_sword",
        genre: AppearanceGenre::Fantasy,
        keywords: "sword blade rpg",
        glyph: icons::SWORD,
    },
    GlyphIconEntry {
        id: "fantasy_g_shield",
        genre: AppearanceGenre::Fantasy,
        keywords: "shield star guard",
        glyph: icons::SHIELD_STAR,
    },
    GlyphIconEntry {
        id: "fantasy_g_wand",
        genre: AppearanceGenre::Fantasy,
        keywords: "magic wand spell",
        glyph: icons::MAGIC_WAND,
    },
    GlyphIconEntry {
        id: "fantasy_g_sparkle",
        genre: AppearanceGenre::Fantasy,
        keywords: "sparkle magic glow",
        glyph: icons::SPARKLE,
    },
    GlyphIconEntry {
        id: "fantasy_g_castle",
        genre: AppearanceGenre::Fantasy,
        keywords: "castle turret fort",
        glyph: icons::CASTLE_TURRET,
    },
    GlyphIconEntry {
        id: "fantasy_g_ghost",
        genre: AppearanceGenre::Fantasy,
        keywords: "ghost spirit spooky",
        glyph: icons::GHOST,
    },
    GlyphIconEntry {
        id: "fantasy_g_skull",
        genre: AppearanceGenre::Fantasy,
        keywords: "skull dungeon bone",
        glyph: icons::SKULL,
    },
    GlyphIconEntry {
        id: "fantasy_g_chest",
        genre: AppearanceGenre::Fantasy,
        keywords: "treasure chest loot",
        glyph: icons::TREASURE_CHEST,
    },
    GlyphIconEntry {
        id: "fantasy_g_scroll",
        genre: AppearanceGenre::Fantasy,
        keywords: "scroll parchment",
        glyph: icons::SCROLL,
    },
    GlyphIconEntry {
        id: "fantasy_g_key",
        genre: AppearanceGenre::Fantasy,
        keywords: "key secret lock",
        glyph: icons::KEY,
    },
    GlyphIconEntry {
        id: "fantasy_g_hourglass",
        genre: AppearanceGenre::Fantasy,
        keywords: "hourglass time sand",
        glyph: icons::HOURGLASS,
    },
    GlyphIconEntry {
        id: "fantasy_g_flame",
        genre: AppearanceGenre::Fantasy,
        keywords: "flame fire spell",
        glyph: icons::FLAME,
    },
    GlyphIconEntry {
        id: "fantasy_g_campfire",
        genre: AppearanceGenre::Fantasy,
        keywords: "campfire rest rpg",
        glyph: icons::CAMPFIRE,
    },
    // Travel (14)
    GlyphIconEntry {
        id: "travel_g_airplane",
        genre: AppearanceGenre::Travel,
        keywords: "airplane flight jet",
        glyph: icons::AIRPLANE_TILT,
    },
    GlyphIconEntry {
        id: "travel_g_car",
        genre: AppearanceGenre::Travel,
        keywords: "car drive auto",
        glyph: icons::CAR,
    },
    GlyphIconEntry {
        id: "travel_g_train",
        genre: AppearanceGenre::Travel,
        keywords: "train rail express",
        glyph: icons::TRAIN,
    },
    GlyphIconEntry {
        id: "travel_g_subway",
        genre: AppearanceGenre::Travel,
        keywords: "subway metro rail",
        glyph: icons::SUBWAY,
    },
    GlyphIconEntry {
        id: "travel_g_bicycle",
        genre: AppearanceGenre::Travel,
        keywords: "bicycle bike cycle",
        glyph: icons::BICYCLE,
    },
    GlyphIconEntry {
        id: "travel_g_moto",
        genre: AppearanceGenre::Travel,
        keywords: "motorcycle bike",
        glyph: icons::MOTORCYCLE,
    },
    GlyphIconEntry {
        id: "travel_g_sailboat",
        genre: AppearanceGenre::Travel,
        keywords: "sailboat wind sea",
        glyph: icons::SAILBOAT,
    },
    GlyphIconEntry {
        id: "travel_g_boat",
        genre: AppearanceGenre::Travel,
        keywords: "boat ship cruise",
        glyph: icons::BOAT,
    },
    GlyphIconEntry {
        id: "travel_g_bus",
        genre: AppearanceGenre::Travel,
        keywords: "bus transit coach",
        glyph: icons::BUS,
    },
    GlyphIconEntry {
        id: "travel_g_anchor",
        genre: AppearanceGenre::Travel,
        keywords: "anchor port sea",
        glyph: icons::ANCHOR,
    },
    GlyphIconEntry {
        id: "travel_g_lighthouse",
        genre: AppearanceGenre::Travel,
        keywords: "lighthouse beacon",
        glyph: icons::LIGHTHOUSE,
    },
    GlyphIconEntry {
        id: "travel_g_tent",
        genre: AppearanceGenre::Travel,
        keywords: "tent camp outdoor",
        glyph: icons::TENT,
    },
    GlyphIconEntry {
        id: "travel_g_compass",
        genre: AppearanceGenre::Travel,
        keywords: "compass map guide",
        glyph: icons::COMPASS,
    },
    GlyphIconEntry {
        id: "travel_g_suitcase",
        genre: AppearanceGenre::Travel,
        keywords: "suitcase luggage",
        glyph: icons::SUITCASE,
    },
    // Work (14)
    GlyphIconEntry {
        id: "work_g_briefcase",
        genre: AppearanceGenre::Work,
        keywords: "briefcase office",
        glyph: icons::BRIEFCASE,
    },
    GlyphIconEntry {
        id: "work_g_book_open",
        genre: AppearanceGenre::Work,
        keywords: "book open read",
        glyph: icons::BOOK_OPEN,
    },
    GlyphIconEntry {
        id: "work_g_books",
        genre: AppearanceGenre::Work,
        keywords: "books library",
        glyph: icons::BOOKS,
    },
    GlyphIconEntry {
        id: "work_g_grad",
        genre: AppearanceGenre::Work,
        keywords: "graduation study",
        glyph: icons::GRADUATION_CAP,
    },
    GlyphIconEntry {
        id: "work_g_notebook",
        genre: AppearanceGenre::Work,
        keywords: "notebook journal",
        glyph: icons::NOTEBOOK,
    },
    GlyphIconEntry {
        id: "work_g_chart_line",
        genre: AppearanceGenre::Work,
        keywords: "chart line trend",
        glyph: icons::CHART_LINE_UP,
    },
    GlyphIconEntry {
        id: "work_g_chart_pie",
        genre: AppearanceGenre::Work,
        keywords: "chart pie report",
        glyph: icons::CHART_PIE,
    },
    GlyphIconEntry {
        id: "work_g_kanban",
        genre: AppearanceGenre::Work,
        keywords: "kanban board tasks",
        glyph: icons::KANBAN,
    },
    GlyphIconEntry {
        id: "work_g_presentation",
        genre: AppearanceGenre::Work,
        keywords: "presentation deck",
        glyph: icons::PRESENTATION_CHART,
    },
    GlyphIconEntry {
        id: "work_g_bank",
        genre: AppearanceGenre::Work,
        keywords: "bank finance money",
        glyph: icons::BANK,
    },
    GlyphIconEntry {
        id: "work_g_store",
        genre: AppearanceGenre::Work,
        keywords: "storefront shop",
        glyph: icons::STOREFRONT,
    },
    GlyphIconEntry {
        id: "work_g_buildings",
        genre: AppearanceGenre::Work,
        keywords: "buildings company",
        glyph: icons::BUILDINGS,
    },
    GlyphIconEntry {
        id: "work_g_lightbulb",
        genre: AppearanceGenre::Work,
        keywords: "lightbulb idea",
        glyph: icons::LIGHTBULB,
    },
    GlyphIconEntry {
        id: "work_g_target",
        genre: AppearanceGenre::Work,
        keywords: "target goal okr",
        glyph: icons::TARGET,
    },
    // Craft (14)
    GlyphIconEntry {
        id: "craft_g_wrench",
        genre: AppearanceGenre::Craft,
        keywords: "wrench tool fix",
        glyph: icons::WRENCH,
    },
    GlyphIconEntry {
        id: "craft_g_hammer",
        genre: AppearanceGenre::Craft,
        keywords: "hammer build",
        glyph: icons::HAMMER,
    },
    GlyphIconEntry {
        id: "craft_g_screwdriver",
        genre: AppearanceGenre::Craft,
        keywords: "screwdriver repair",
        glyph: icons::SCREWDRIVER,
    },
    GlyphIconEntry {
        id: "craft_g_gear",
        genre: AppearanceGenre::Craft,
        keywords: "gear cog settings",
        glyph: icons::GEAR_SIX,
    },
    GlyphIconEntry {
        id: "craft_g_toolbox",
        genre: AppearanceGenre::Craft,
        keywords: "toolbox kit",
        glyph: icons::TOOLBOX,
    },
    GlyphIconEntry {
        id: "craft_g_flask",
        genre: AppearanceGenre::Craft,
        keywords: "flask chemistry",
        glyph: icons::FLASK,
    },
    GlyphIconEntry {
        id: "craft_g_tube",
        genre: AppearanceGenre::Craft,
        keywords: "test tube lab",
        glyph: icons::TEST_TUBE,
    },
    GlyphIconEntry {
        id: "craft_g_microscope",
        genre: AppearanceGenre::Craft,
        keywords: "microscope bio",
        glyph: icons::MICROSCOPE,
    },
    GlyphIconEntry {
        id: "craft_g_dna",
        genre: AppearanceGenre::Craft,
        keywords: "dna helix gene",
        glyph: icons::DNA,
    },
    GlyphIconEntry {
        id: "craft_g_magnet",
        genre: AppearanceGenre::Craft,
        keywords: "magnet physics",
        glyph: icons::MAGNET,
    },
    GlyphIconEntry {
        id: "craft_g_ruler",
        genre: AppearanceGenre::Craft,
        keywords: "ruler measure",
        glyph: icons::RULER,
    },
    GlyphIconEntry {
        id: "craft_g_scissors",
        genre: AppearanceGenre::Craft,
        keywords: "scissors cut craft",
        glyph: icons::SCISSORS,
    },
    GlyphIconEntry {
        id: "craft_g_blueprint",
        genre: AppearanceGenre::Craft,
        keywords: "blueprint plan",
        glyph: icons::BLUEPRINT,
    },
    GlyphIconEntry {
        id: "craft_g_package",
        genre: AppearanceGenre::Craft,
        keywords: "package box ship",
        glyph: icons::PACKAGE,
    },
    // Abstract (14)
    GlyphIconEntry {
        id: "abstract_g_diamond",
        genre: AppearanceGenre::Abstract,
        keywords: "diamond gem shape",
        glyph: icons::DIAMOND,
    },
    GlyphIconEntry {
        id: "abstract_g_hexagon",
        genre: AppearanceGenre::Abstract,
        keywords: "hexagon polygon",
        glyph: icons::HEXAGON,
    },
    GlyphIconEntry {
        id: "abstract_g_octagon",
        genre: AppearanceGenre::Abstract,
        keywords: "octagon polygon",
        glyph: icons::OCTAGON,
    },
    GlyphIconEntry {
        id: "abstract_g_cube",
        genre: AppearanceGenre::Abstract,
        keywords: "cube 3d box",
        glyph: icons::CUBE,
    },
    GlyphIconEntry {
        id: "abstract_g_sphere",
        genre: AppearanceGenre::Abstract,
        keywords: "sphere orb ball",
        glyph: icons::SPHERE,
    },
    GlyphIconEntry {
        id: "abstract_g_spiral",
        genre: AppearanceGenre::Abstract,
        keywords: "spiral swirl loop",
        glyph: icons::SPIRAL,
    },
    GlyphIconEntry {
        id: "abstract_g_star",
        genre: AppearanceGenre::Abstract,
        keywords: "star favorite",
        glyph: icons::STAR,
    },
    GlyphIconEntry {
        id: "abstract_g_star_four",
        genre: AppearanceGenre::Abstract,
        keywords: "star four spark",
        glyph: icons::STAR_FOUR,
    },
    GlyphIconEntry {
        id: "abstract_g_heart",
        genre: AppearanceGenre::Abstract,
        keywords: "heart love like",
        glyph: icons::HEART,
    },
    GlyphIconEntry {
        id: "abstract_g_infinity",
        genre: AppearanceGenre::Abstract,
        keywords: "infinity loop",
        glyph: icons::INFINITY,
    },
    GlyphIconEntry {
        id: "abstract_g_lightning",
        genre: AppearanceGenre::Abstract,
        keywords: "lightning bolt fast",
        glyph: icons::LIGHTNING,
    },
    GlyphIconEntry {
        id: "abstract_g_rainbow",
        genre: AppearanceGenre::Abstract,
        keywords: "rainbow prism arc",
        glyph: icons::RAINBOW,
    },
    GlyphIconEntry {
        id: "abstract_g_fire",
        genre: AppearanceGenre::Abstract,
        keywords: "fire flame hot",
        glyph: icons::FIRE,
    },
    GlyphIconEntry {
        id: "abstract_g_shapes",
        genre: AppearanceGenre::Abstract,
        keywords: "shapes geometric",
        glyph: icons::SHAPES,
    },
];

pub(crate) fn find_art_icon(id: &str) -> Option<&'static ArtIconEntry> {
    ART_ICON_CATALOG.iter().find(|entry| entry.id == id)
}

pub(crate) fn find_glyph_icon(id: &str) -> Option<&'static GlyphIconEntry> {
    GLYPH_ICON_CATALOG.iter().find(|entry| entry.id == id)
}

/// Picks a random unused icon (preferring art icons, then glyph icons, then
/// least-used) and a random unused preset colour (falling back to least-used).
pub(crate) fn pick_random_unused_appearance(
    existing: &BTreeMap<Uuid, ItemAppearance>,
    exclude_item: Option<Uuid>,
    rng_u64: &mut impl FnMut() -> u64,
) -> ItemAppearance {
    let mut icon_counts: HashMap<ItemIcon, usize> = HashMap::new();
    let mut color_counts: HashMap<ProjectColor, usize> = HashMap::new();
    for (id, appearance) in existing {
        if exclude_item == Some(*id) {
            continue;
        }
        if let Some(icon) = &appearance.icon {
            *icon_counts.entry(icon.clone()).or_insert(0) += 1;
        }
        if !appearance.color.is_none() {
            *color_counts.entry(appearance.color).or_insert(0) += 1;
        }
    }

    let unused_art: Vec<&'static ArtIconEntry> = ART_ICON_CATALOG
        .iter()
        .filter(|entry| {
            icon_counts
                .get(&ItemIcon::Art(entry.id.to_owned()))
                .copied()
                .unwrap_or(0)
                == 0
        })
        .collect();
    let chosen_icon = if !unused_art.is_empty() {
        let idx = (rng_u64() as usize) % unused_art.len();
        ItemIcon::Art(unused_art[idx].id.to_owned())
    } else {
        let unused_glyphs: Vec<&'static GlyphIconEntry> = GLYPH_ICON_CATALOG
            .iter()
            .filter(|entry| {
                icon_counts
                    .get(&ItemIcon::Glyph(entry.id.to_owned()))
                    .copied()
                    .unwrap_or(0)
                    == 0
            })
            .collect();
        if !unused_glyphs.is_empty() {
            let idx = (rng_u64() as usize) % unused_glyphs.len();
            ItemIcon::Glyph(unused_glyphs[idx].id.to_owned())
        } else {
            let mut candidates: Vec<(ItemIcon, usize)> =
                Vec::with_capacity(ART_ICON_CATALOG.len() + GLYPH_ICON_CATALOG.len());
            for entry in ART_ICON_CATALOG {
                let icon = ItemIcon::Art(entry.id.to_owned());
                let count = icon_counts.get(&icon).copied().unwrap_or(0);
                candidates.push((icon, count));
            }
            for entry in GLYPH_ICON_CATALOG {
                let icon = ItemIcon::Glyph(entry.id.to_owned());
                let count = icon_counts.get(&icon).copied().unwrap_or(0);
                candidates.push((icon, count));
            }
            let min_count = candidates.iter().map(|(_, c)| *c).min().unwrap_or(0);
            let least: Vec<ItemIcon> = candidates
                .into_iter()
                .filter(|(_, c)| *c == min_count)
                .map(|(icon, _)| icon)
                .collect();
            let idx = (rng_u64() as usize) % least.len();
            least[idx].clone()
        }
    };

    let min_color = ProjectColor::PRESETS
        .iter()
        .map(|c| color_counts.get(c).copied().unwrap_or(0))
        .min()
        .unwrap_or(0);
    let color_pool: Vec<ProjectColor> = ProjectColor::PRESETS
        .iter()
        .copied()
        .filter(|c| color_counts.get(c).copied().unwrap_or(0) == min_color)
        .collect();
    let chosen_color = color_pool[(rng_u64() as usize) % color_pool.len()];

    ItemAppearance {
        icon: Some(chosen_icon),
        color: chosen_color,
    }
}

fn os_random_u64() -> u64 {
    OsRng.next_u64()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppearanceTargetKind {
    Project,
    Group,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppearancePickerTab {
    Art,
    Glyph,
    Upload,
}

#[derive(Debug, Clone)]
pub(crate) struct AppearancePickerState {
    pub(crate) target_id: Uuid,
    pub(crate) target_kind: AppearanceTargetKind,
    pub(crate) target_name: String,
    pub(crate) draft: ItemAppearance,
    pub(crate) hex_input: String,
    pub(crate) tab: AppearancePickerTab,
    pub(crate) genre: Option<AppearanceGenre>,
    pub(crate) search: String,
    pub(crate) error: Option<String>,
    pub(crate) staged_uploads: Vec<String>,
}

/// Consolidated runtime state kept on `OperonApp` as a single field so
/// `src/app.rs` stays compact.
#[derive(Default)]
pub(crate) struct ProjectAppearanceRuntime {
    pub(crate) store: ProjectAppearanceStore,
    pub(crate) custom_icon_bytes: HashMap<String, Vec<u8>>,
    pub(crate) custom_icon_revision: u64,
    pub(crate) picker: Option<AppearancePickerState>,
}

impl ProjectAppearanceRuntime {
    pub(crate) fn load(data_file: &Path) -> (Self, Option<PathBuf>) {
        let (store, aside) = load_project_appearance_reporting(data_file);
        let custom_icon_bytes = load_custom_icon_bytes_map(data_file, &store);
        (
            Self {
                store,
                custom_icon_bytes,
                custom_icon_revision: 0,
                picker: None,
            },
            aside,
        )
    }

    pub(crate) fn hash_for_sidebar(&self, hasher: &mut impl Hasher) {
        self.store.hash(hasher);
        self.custom_icon_revision.hash(hasher);
    }
}

/// Paints a 2.5px vertical accent bar along the left edge of a project or group
/// heading without consuming horizontal layout space.
pub(crate) fn paint_heading_color_bar(
    ui: &egui::Ui,
    heading_rect: egui::Rect,
    color: ProjectColor,
    palette: &Palette,
) {
    let Some(ink) = color.accent_bar(palette) else {
        return;
    };
    let bar_h = 16.0_f32.min((heading_rect.height() - 4.0).max(8.0));
    let bar_rect = egui::Rect::from_min_size(
        egui::pos2(
            heading_rect.left() + 1.0,
            heading_rect.center().y - bar_h / 2.0,
        ),
        egui::vec2(2.5, bar_h),
    );
    ui.painter()
        .rect_filled(bar_rect, egui::CornerRadius::same(2), ink);
}

/// Quiet non-interactive 18×18 icon badge for the 「未分類」 heading.
pub(crate) fn ui_unsorted_icon_badge(ui: &mut egui::Ui, palette: &Palette) {
    let (rect, _) =
        ui.allocate_exact_size(egui::Vec2::splat(PROJECT_ICON_SIZE), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let rounding = egui::CornerRadius::same(4);
    ui.painter().rect_filled(rect, rounding, palette.control);
    ui.painter().rect_stroke(
        rect,
        rounding,
        egui::Stroke::new(1.0_f32, palette.border_subtle),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        ICON_UNSORTED,
        egui::FontId::proportional(11.5),
        palette.text_muted,
    );
}

fn pick_custom_icon_file() -> Option<PathBuf> {
    #[cfg(not(test))]
    {
        rfd::FileDialog::new()
            .add_filter("Images", &["png", "jpg", "jpeg", "webp", "gif"])
            .pick_file()
    }
    #[cfg(test)]
    {
        None
    }
}

fn entry_matches_query(
    genre: AppearanceGenre,
    id: &str,
    keywords: &str,
    filter_genre: Option<AppearanceGenre>,
    needle: &str,
) -> bool {
    if let Some(target) = filter_genre {
        if genre != target {
            return false;
        }
    }
    if needle.is_empty() {
        return true;
    }
    id.contains(needle)
        || keywords.contains(needle)
        || genre.search_key().contains(needle)
        || genre.label().to_lowercase().contains(needle)
}

impl OperonApp {
    pub(crate) fn item_appearance(&self, id: Uuid) -> ItemAppearance {
        self.appearance
            .store
            .items
            .get(&id)
            .cloned()
            .unwrap_or_default()
    }

    pub(crate) fn commit_project_appearance(&mut self) {
        if let Err(error) = save_project_appearance(&self.data_file, &self.appearance.store) {
            self.notice = Some(tf!(
                "アイコンと色の保存に失敗しました: {error}",
                error = error
            ));
        }
    }

    /// Assigns an unused random icon and colour to `id` if it has none yet.
    pub(crate) fn ensure_item_appearance(&mut self, id: Uuid) {
        if id == UNSORTED_PROJECT_ID || self.appearance.store.items.contains_key(&id) {
            return;
        }
        let picked = pick_random_unused_appearance(
            &self.appearance.store.items,
            Some(id),
            &mut os_random_u64,
        );
        self.appearance.store.items.insert(id, picked);
        self.commit_project_appearance();
    }

    /// Backfills missing appearances for every registered project and group on
    /// startup or after workspace import. Best-effort save avoids noisy notices.
    pub(crate) fn sync_project_appearances(&mut self) {
        let mut ids: Vec<Uuid> = registered_projects(&self.store.projects)
            .map(|p| p.id)
            .collect();
        for group in &self.session_arrangement.groups {
            ids.push(group.id);
        }
        let mut changed = false;
        for id in ids {
            if self.appearance.store.items.contains_key(&id) {
                continue;
            }
            let picked = pick_random_unused_appearance(
                &self.appearance.store.items,
                Some(id),
                &mut os_random_u64,
            );
            self.appearance.store.items.insert(id, picked);
            changed = true;
        }
        if changed {
            let _ = save_project_appearance(&self.data_file, &self.appearance.store);
        }
    }

    fn custom_icon_referenced_elsewhere(&self, file_name: &str, exclude_id: Option<Uuid>) -> bool {
        self.appearance.store.items.iter().any(|(id, item)| {
            exclude_id != Some(*id)
                && matches!(&item.icon, Some(ItemIcon::Custom(name)) if name == file_name)
        })
    }

    fn remove_custom_icon_if_unreferenced(&mut self, file_name: &str, exclude_id: Option<Uuid>) {
        let in_picker = self.appearance.picker.as_ref().is_some_and(
            |p| matches!(&p.draft.icon, Some(ItemIcon::Custom(name)) if name == file_name),
        );
        if in_picker || self.custom_icon_referenced_elsewhere(file_name, exclude_id) {
            return;
        }
        self.appearance.custom_icon_bytes.remove(file_name);
        remove_custom_icon_file(&self.data_file, file_name);
    }

    fn cleanup_staged_uploads(&mut self, staged: Vec<String>) {
        for file_name in staged {
            self.remove_custom_icon_if_unreferenced(&file_name, None);
        }
    }

    pub(crate) fn remove_item_appearance(&mut self, id: Uuid) {
        let Some(removed) = self.appearance.store.items.remove(&id) else {
            return;
        };
        if let Some(ItemIcon::Custom(file_name)) = removed.icon {
            self.remove_custom_icon_if_unreferenced(&file_name, None);
        }
        self.commit_project_appearance();
    }

    pub(crate) fn open_appearance_picker(
        &mut self,
        id: Uuid,
        kind: AppearanceTargetKind,
        name: String,
    ) {
        if id == UNSORTED_PROJECT_ID {
            return;
        }
        let draft = self.item_appearance(id);
        let tab = match &draft.icon {
            Some(ItemIcon::Glyph(_)) => AppearancePickerTab::Glyph,
            Some(ItemIcon::Custom(_)) => AppearancePickerTab::Upload,
            _ => AppearancePickerTab::Art,
        };
        let hex_input = draft.color.to_hex();
        self.appearance.picker = Some(AppearancePickerState {
            target_id: id,
            target_kind: kind,
            target_name: name,
            draft,
            hex_input,
            tab,
            genre: None,
            search: String::new(),
            error: None,
            staged_uploads: Vec::new(),
        });
    }

    /// Reads, validates, normalizes (128×128 rounded PNG), and persists a
    /// custom uploaded icon file for `target_id`.
    pub(crate) fn apply_custom_icon_path(
        &mut self,
        target_id: Uuid,
        source: &Path,
    ) -> std::result::Result<String, String> {
        let png = read_and_normalize_custom_icon(source).map_err(|e| e.to_string())?;
        let file_name =
            save_custom_icon_bytes(&self.data_file, target_id, &png).map_err(|e| e.to_string())?;
        self.appearance
            .custom_icon_bytes
            .insert(file_name.clone(), png);
        self.appearance.custom_icon_revision = self.appearance.custom_icon_revision.wrapping_add(1);
        Ok(file_name)
    }

    pub(crate) fn apply_appearance_picker(&mut self, target_id: Uuid, draft: ItemAppearance) {
        let previous_custom = self
            .appearance
            .store
            .items
            .get(&target_id)
            .and_then(|item| match &item.icon {
                Some(ItemIcon::Custom(name)) => Some(name.clone()),
                _ => None,
            });
        self.appearance.store.items.insert(target_id, draft.clone());
        if let Some(old_file) = previous_custom {
            let kept = matches!(&draft.icon, Some(ItemIcon::Custom(name)) if name == &old_file);
            if !kept {
                self.remove_custom_icon_if_unreferenced(&old_file, None);
            }
        }
        self.commit_project_appearance();
    }

    /// Draws the project heading icon slot (`18×18`); returns true when clicked
    /// to open the appearance picker (always false for 「未分類」).
    pub(crate) fn ui_project_heading_icon(
        &self,
        ui: &mut egui::Ui,
        palette: &Palette,
        project_id: Uuid,
        unsorted: bool,
    ) -> bool {
        if unsorted {
            ui_unsorted_icon_badge(ui, palette);
            return false;
        }
        let appearance = self.item_appearance(project_id);
        self.ui_item_icon_badge(ui, palette, &appearance, PROJECT_ICON_SIZE, false, true)
            .clicked()
    }

    /// Draws the group heading icon slot (`18×18`); returns true when clicked
    /// to open the appearance picker.
    pub(crate) fn ui_group_heading_icon(
        &self,
        ui: &mut egui::Ui,
        palette: &Palette,
        group_id: Uuid,
    ) -> bool {
        let appearance = self.item_appearance(group_id);
        self.ui_item_icon_badge(ui, palette, &appearance, PROJECT_ICON_SIZE, true, true)
            .clicked()
    }

    /// Draws a square icon badge for a project or group.
    pub(crate) fn ui_item_icon_badge(
        &self,
        ui: &mut egui::Ui,
        palette: &Palette,
        appearance: &ItemAppearance,
        size: f32,
        is_group: bool,
        clickable: bool,
    ) -> egui::Response {
        let sense = if clickable {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(egui::Vec2::splat(size), sense);
        if ui.is_rect_visible(rect) {
            let rounding = egui::CornerRadius::same(((size * 0.22).round() as u8).max(3));
            let mut drew_image = false;
            match &appearance.icon {
                Some(ItemIcon::Art(id)) => {
                    if let Some(entry) = find_art_icon(id) {
                        if let Some(tex) = webp_texture(ui.ctx(), entry.id, entry.bytes) {
                            let img_rect = if appearance.color.is_none() {
                                rect
                            } else {
                                rect.shrink(1.0)
                            };
                            ui.painter().image(
                                tex.id(),
                                img_rect,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                ProjectColor::image_tint(),
                            );
                            if !appearance.color.is_none() {
                                ui.painter().rect_stroke(
                                    rect,
                                    rounding,
                                    egui::Stroke::new(
                                        1.5_f32,
                                        appearance.color.badge_stroke(palette),
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            drew_image = true;
                        }
                    }
                }
                Some(ItemIcon::Custom(file_name)) => {
                    if let Some(bytes) = self.appearance.custom_icon_bytes.get(file_name) {
                        if let Some(tex) = custom_icon_texture(
                            ui.ctx(),
                            file_name,
                            self.appearance.custom_icon_revision,
                            bytes,
                        ) {
                            let img_rect = if appearance.color.is_none() {
                                rect
                            } else {
                                rect.shrink(1.0)
                            };
                            ui.painter().image(
                                tex.id(),
                                img_rect,
                                egui::Rect::from_min_max(
                                    egui::pos2(0.0, 0.0),
                                    egui::pos2(1.0, 1.0),
                                ),
                                ProjectColor::image_tint(),
                            );
                            if !appearance.color.is_none() {
                                ui.painter().rect_stroke(
                                    rect,
                                    rounding,
                                    egui::Stroke::new(
                                        1.5_f32,
                                        appearance.color.badge_stroke(palette),
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            drew_image = true;
                        }
                    }
                }
                _ => {}
            }
            if !drew_image {
                let glyph = match &appearance.icon {
                    Some(ItemIcon::Glyph(id)) => find_glyph_icon(id)
                        .map_or(if is_group { ICON_GROUP } else { icons::CODE }, |e| e.glyph),
                    _ if is_group => ICON_GROUP,
                    _ => icons::CODE,
                };
                ui.painter()
                    .rect_filled(rect, rounding, appearance.color.badge_fill(palette));
                ui.painter().rect_stroke(
                    rect,
                    rounding,
                    egui::Stroke::new(1.0_f32, appearance.color.badge_stroke(palette)),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    egui::FontId::proportional((size * 0.64).max(10.0)),
                    appearance.color.resolve(palette),
                );
            }
            if clickable && response.hovered() {
                ui.painter().rect_stroke(
                    rect.expand(1.0),
                    rounding,
                    egui::Stroke::new(1.0_f32, palette.border_strong),
                    egui::StrokeKind::Outside,
                );
            }
        }
        if clickable {
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tr("アイコンと色を変更"))
        } else {
            response
        }
    }

    pub(crate) fn ui_appearance_picker(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.appearance.picker.take() else {
            return;
        };
        let palette = self.store.theme.palette();
        let screen = ctx.content_rect();
        let scrim = egui::Area::new(egui::Id::unique("appearance-picker-scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(rect, 0.0, palette.scrim);
                resp
            });
        let esc = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if esc || scrim.inner.clicked() {
            self.cleanup_staged_uploads(state.staged_uploads);
            return;
        }

        let mut used_icons: HashMap<ItemIcon, usize> = HashMap::new();
        let mut used_colors: HashMap<ProjectColor, usize> = HashMap::new();
        for (id, item) in &self.appearance.store.items {
            if *id == state.target_id {
                continue;
            }
            if let Some(icon) = &item.icon {
                *used_icons.entry(icon.clone()).or_insert(0) += 1;
            }
            if !item.color.is_none() {
                *used_colors.entry(item.color).or_insert(0) += 1;
            }
        }

        let mut close_cancel = false;
        let mut apply_draft = false;
        let mut upload_clicked = false;
        let is_group = state.target_kind == AppearanceTargetKind::Group;
        const WIDTH: f32 = 560.0;
        let pos = egui::pos2(
            (screen.center().x - WIDTH / 2.0 - SPACE_LG).max(screen.left() + 8.0),
            (screen.top() + screen.height() * 0.08).max(screen.top() + 8.0),
        );

        egui::Area::new(egui::Id::unique("appearance-picker-sheet"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette.raised)
                    .stroke(egui::Stroke::new(1.0_f32, palette.border))
                    .corner_radius(egui::CornerRadius::same(RADIUS_WINDOW))
                    .inner_margin(egui::Margin::same(SPACE_LG as i8))
                    .shadow(ui.style().visuals.popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        // Header + live preview
                        ui.horizontal(|ui| {
                            let preview_rect = ui.available_rect_before_wrap();
                            let bar_rect = egui::Rect::from_min_size(
                                preview_rect.min,
                                egui::vec2(4.0, 40.0),
                            );
                            paint_heading_color_bar(ui, bar_rect, state.draft.color, palette);
                            ui.add_space(SPACE_SM);
                            let _ = self.ui_item_icon_badge(
                                ui,
                                palette,
                                &state.draft,
                                40.0,
                                is_group,
                                false,
                            );
                            ui.add_space(SPACE_XS);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(tr("アイコンと色を変更"))
                                        .size(16.0)
                                        .strong()
                                        .color(palette.text_strong),
                                );
                                ui.label(
                                    RichText::new(&state.target_name)
                                        .size(12.5)
                                        .color(palette.text_muted),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if secondary_button(ui, tr("ランダム"))
                                        .on_hover_text(tr("未使用のアイコンと色からランダムに選びます"))
                                        .clicked()
                                    {
                                        let picked = pick_random_unused_appearance(
                                            &self.appearance.store.items,
                                            Some(state.target_id),
                                            &mut os_random_u64,
                                        );
                                        state.hex_input = picked.color.to_hex();
                                        state.tab = match &picked.icon {
                                            Some(ItemIcon::Glyph(_)) => AppearancePickerTab::Glyph,
                                            _ => AppearancePickerTab::Art,
                                        };
                                        state.draft = picked;
                                        state.error = None;
                                    }
                                },
                            );
                        });
                        ui.add_space(SPACE_MD);
                        hairline(ui, palette);
                        ui.add_space(SPACE_SM);

                        // Colour section
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr("カラー"))
                                    .size(12.5)
                                    .strong()
                                    .color(palette.text_strong),
                            );
                            ui.add_space(SPACE_SM);
                            ui.label(
                                RichText::new(state.draft.color.label())
                                    .size(12.0)
                                    .color(palette.text_muted),
                            );
                        });
                        ui.add_space(SPACE_XS);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                            for swatch in ProjectColor::ALL_SWATCHES {
                                let selected = state.draft.color == swatch;
                                let in_use = !swatch.is_none()
                                    && used_colors.get(&swatch).copied().unwrap_or(0) > 0;
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::Vec2::splat(22.0),
                                    egui::Sense::click(),
                                );
                                if ui.is_rect_visible(rect) {
                                    let center = rect.center();
                                    let radius = 9.0;
                                    if swatch.is_none() {
                                        ui.painter().circle_filled(center, radius, palette.control);
                                        ui.painter().circle_stroke(
                                            center,
                                            radius,
                                            egui::Stroke::new(1.0_f32, palette.border),
                                        );
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(center.x - 5.0, center.y + 5.0),
                                                egui::pos2(center.x + 5.0, center.y - 5.0),
                                            ],
                                            egui::Stroke::new(1.5_f32, palette.text_muted),
                                        );
                                    } else {
                                        ui.painter().circle_filled(
                                            center,
                                            radius,
                                            swatch.resolve(palette),
                                        );
                                    }
                                    if selected {
                                        ui.painter().circle_stroke(
                                            center,
                                            radius + 2.0,
                                            egui::Stroke::new(1.5_f32, palette.border_strong),
                                        );
                                        if !swatch.is_none() {
                                            ui.painter().text(
                                                center,
                                                egui::Align2::CENTER_CENTER,
                                                ICON_AVAILABLE,
                                                egui::FontId::proportional(11.5),
                                                swatch.swatch_check_ink(palette),
                                            );
                                        }
                                    } else if in_use {
                                        ui.painter().circle_filled(
                                            egui::pos2(rect.right() - 2.0, rect.top() + 2.0),
                                            2.5,
                                            palette.text_muted,
                                        );
                                    }
                                }
                                let resp = resp
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(if in_use {
                                        tf!("{p0}（他の項目で使用中）", p0 = swatch.label())
                                    } else {
                                        swatch.label().to_owned()
                                    });
                                if resp.clicked() {
                                    state.draft.color = swatch;
                                    state.hex_input = swatch.to_hex();
                                }
                            }
                            ui.add_space(SPACE_XS);
                            let hex_resp = ui.add_sized(
                                egui::vec2(88.0, CONTROL_HEIGHT_SMALL),
                                egui::TextEdit::singleline(&mut state.hex_input)
                                    .hint_text("#4C8DF6"),
                            );
                            if hex_resp.changed() {
                                if let Some(parsed) = ProjectColor::parse_hex(&state.hex_input) {
                                    state.draft.color = parsed;
                                } else if state.hex_input.trim().is_empty() {
                                    state.draft.color = ProjectColor::None;
                                }
                            }
                        });

                        ui.add_space(SPACE_MD);
                        hairline(ui, palette);
                        ui.add_space(SPACE_SM);

                        // Icon tabs
                        ui.horizontal(|ui| {
                            if tab_item_with_count(
                                ui,
                                palette,
                                tr("アート"),
                                Some(ART_ICON_CATALOG.len()),
                                state.tab == AppearancePickerTab::Art,
                                false,
                            )
                            .clicked()
                            {
                                state.tab = AppearancePickerTab::Art;
                            }
                            if tab_item_with_count(
                                ui,
                                palette,
                                tr("記号"),
                                Some(GLYPH_ICON_CATALOG.len()),
                                state.tab == AppearancePickerTab::Glyph,
                                false,
                            )
                            .clicked()
                            {
                                state.tab = AppearancePickerTab::Glyph;
                            }
                            if tab_item_with_count(
                                ui,
                                palette,
                                tr("アップロード"),
                                None,
                                state.tab == AppearancePickerTab::Upload,
                                false,
                            )
                            .clicked()
                            {
                                state.tab = AppearancePickerTab::Upload;
                            }
                        });
                        ui.add_space(SPACE_XS);

                        match state.tab {
                            AppearancePickerTab::Art | AppearancePickerTab::Glyph => {
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        egui::vec2(220.0, CONTROL_HEIGHT_SMALL),
                                        egui::TextEdit::singleline(&mut state.search)
                                            .hint_text(tr("アイコンを検索")),
                                    );
                                    if !state.search.is_empty()
                                        && quiet_button(ui, palette, tr("クリア")).clicked()
                                    {
                                        state.search.clear();
                                    }
                                });
                                ui.add_space(SPACE_XS);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                    let all_active = state.genre.is_none();
                                    if ui
                                        .selectable_label(all_active, tr("すべて"))
                                        .clicked()
                                    {
                                        state.genre = None;
                                    }
                                    for genre in AppearanceGenre::ALL {
                                        let active = state.genre == Some(genre);
                                        if ui
                                            .selectable_label(active, genre.label())
                                            .clicked()
                                        {
                                            state.genre = Some(genre);
                                        }
                                    }
                                });
                                ui.add_space(SPACE_XS);
                                let needle = state.search.trim().to_lowercase();
                                let grid_h = (screen.height() * 0.42).clamp(200.0, 320.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("appearance-icon-grid")
                                    .max_height(grid_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                            if state.tab == AppearancePickerTab::Art {
                                                for entry in ART_ICON_CATALOG {
                                                    if !entry_matches_query(
                                                        entry.genre,
                                                        entry.id,
                                                        entry.keywords,
                                                        state.genre,
                                                        &needle,
                                                    ) {
                                                        continue;
                                                    }
                                                    let item_icon = ItemIcon::Art(entry.id.to_owned());
                                                    let selected = state.draft.icon.as_ref() == Some(&item_icon);
                                                    let in_use = used_icons.get(&item_icon).copied().unwrap_or(0) > 0;
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        egui::Vec2::splat(36.0),
                                                        egui::Sense::click(),
                                                    );
                                                    if ui.is_rect_visible(rect) {
                                                        let bg = if selected {
                                                            palette.row_selected
                                                        } else {
                                                            palette.panel
                                                        };
                                                        let stroke_color = if selected {
                                                            palette.accent
                                                        } else {
                                                            palette.border_subtle
                                                        };
                                                        let rounding = egui::CornerRadius::same(7);
                                                        ui.painter().rect_filled(rect, rounding, bg);
                                                        if let Some(tex) = webp_texture(ui.ctx(), entry.id, entry.bytes) {
                                                            ui.painter().image(
                                                                tex.id(),
                                                                rect.shrink(3.0),
                                                                egui::Rect::from_min_max(
                                                                    egui::pos2(0.0, 0.0),
                                                                    egui::pos2(1.0, 1.0),
                                                                ),
                                                                ProjectColor::image_tint(),
                                                            );
                                                        }
                                                        ui.painter().rect_stroke(
                                                            rect,
                                                            rounding,
                                                            egui::Stroke::new(if selected { 2.0 } else { 1.0 }, stroke_color),
                                                            egui::StrokeKind::Inside,
                                                        );
                                                        if in_use {
                                                            ui.painter().circle_filled(
                                                                egui::pos2(rect.right() - 4.0, rect.top() + 4.0),
                                                                3.0,
                                                                palette.accent,
                                                            );
                                                        }
                                                    }
                                                    let tip = if in_use {
                                                        format!("{} · {}", entry.genre.label(), tr("他の項目で使用中"))
                                                    } else {
                                                        entry.genre.label().to_owned()
                                                    };
                                                    if resp
                                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                        .on_hover_text(tip)
                                                        .clicked()
                                                    {
                                                        state.draft.icon = Some(item_icon);
                                                    }
                                                }
                                            } else {
                                                for entry in GLYPH_ICON_CATALOG {
                                                    if !entry_matches_query(
                                                        entry.genre,
                                                        entry.id,
                                                        entry.keywords,
                                                        state.genre,
                                                        &needle,
                                                    ) {
                                                        continue;
                                                    }
                                                    let item_icon = ItemIcon::Glyph(entry.id.to_owned());
                                                    let selected = state.draft.icon.as_ref() == Some(&item_icon);
                                                    let in_use = used_icons.get(&item_icon).copied().unwrap_or(0) > 0;
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        egui::Vec2::splat(36.0),
                                                        egui::Sense::click(),
                                                    );
                                                    if ui.is_rect_visible(rect) {
                                                        let bg = if selected {
                                                            state.draft.color.badge_fill(palette)
                                                        } else {
                                                            palette.panel
                                                        };
                                                        let stroke_color = if selected {
                                                            palette.accent
                                                        } else {
                                                            palette.border_subtle
                                                        };
                                                        let rounding = egui::CornerRadius::same(7);
                                                        ui.painter().rect_filled(rect, rounding, bg);
                                                        ui.painter().text(
                                                            rect.center(),
                                                            egui::Align2::CENTER_CENTER,
                                                            entry.glyph,
                                                            egui::FontId::proportional(20.0),
                                                            if selected {
                                                                state.draft.color.resolve(palette)
                                                            } else {
                                                                palette.text
                                                            },
                                                        );
                                                        ui.painter().rect_stroke(
                                                            rect,
                                                            rounding,
                                                            egui::Stroke::new(if selected { 2.0 } else { 1.0 }, stroke_color),
                                                            egui::StrokeKind::Inside,
                                                        );
                                                        if in_use {
                                                            ui.painter().circle_filled(
                                                                egui::pos2(rect.right() - 4.0, rect.top() + 4.0),
                                                                3.0,
                                                                palette.accent,
                                                            );
                                                        }
                                                    }
                                                    let tip = if in_use {
                                                        format!("{} · {}", entry.genre.label(), tr("他の項目で使用中"))
                                                    } else {
                                                        entry.genre.label().to_owned()
                                                    };
                                                    if resp
                                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                        .on_hover_text(tip)
                                                        .clicked()
                                                    {
                                                        state.draft.icon = Some(item_icon);
                                                    }
                                                }
                                            }
                                        });
                                    });
                            }
                            AppearancePickerTab::Upload => {
                                ui.add_space(SPACE_SM);
                                ui.label(
                                    RichText::new(tr("PNG / JPEG / WebP / GIF（最大 10 MB）をアップロードすると、中央を正方形にトリミングして 128×128 の角丸アイコンに整えます。"))
                                        .size(12.5)
                                        .color(palette.text_muted),
                                );
                                ui.add_space(SPACE_SM);
                                ui.horizontal(|ui| {
                                    if matches!(&state.draft.icon, Some(ItemIcon::Custom(_))) {
                                        let _ = self.ui_item_icon_badge(
                                            ui,
                                            palette,
                                            &state.draft,
                                            56.0,
                                            is_group,
                                            false,
                                        );
                                        ui.add_space(SPACE_SM);
                                    }
                                    if secondary_button(ui, tr("画像ファイルを選択…")).clicked() {
                                        upload_clicked = true;
                                    }
                                });
                                if let Some(err) = &state.error {
                                    ui.add_space(SPACE_XS);
                                    ui.label(RichText::new(err).color(palette.danger));
                                }
                                ui.add_space(SPACE_LG);
                            }
                        }

                        ui.add_space(SPACE_MD);
                        hairline(ui, palette);
                        ui.add_space(SPACE_SM);

                        // Footer actions
                        ui.horizontal(|ui| {
                            if quiet_button(ui, palette, tr("リセット"))
                                .on_hover_text(tr("アイコンと色を既定に戻します"))
                                .clicked()
                            {
                                state.draft = ItemAppearance::default();
                                state.hex_input.clear();
                                state.error = None;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if primary_button(ui, palette, ICON_AVAILABLE, tr("適用"))
                                        .clicked()
                                    {
                                        apply_draft = true;
                                    }
                                    if secondary_button(ui, tr("キャンセル")).clicked() {
                                        close_cancel = true;
                                    }
                                },
                            );
                        });
                    });
            });

        if upload_clicked {
            if let Some(path) = pick_custom_icon_file() {
                match self.apply_custom_icon_path(state.target_id, &path) {
                    Ok(file_name) => {
                        state.staged_uploads.push(file_name.clone());
                        state.draft.icon = Some(ItemIcon::Custom(file_name));
                        state.error = None;
                    }
                    Err(err) => {
                        state.error = Some(err);
                    }
                }
            }
        }

        if apply_draft {
            self.apply_appearance_picker(state.target_id, state.draft);
            self.cleanup_staged_uploads(state.staged_uploads);
            return;
        }
        if close_cancel {
            self.cleanup_staged_uploads(state.staged_uploads);
            return;
        }
        self.appearance.picker = Some(state);
    }
}
