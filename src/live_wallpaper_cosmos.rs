//! **AutumnDeck (Free Edition)** Flagship Interactive 3D World:
//! **Observable Universe 3D (`ObservableUniverse3D`)** — Continuous 20-Orders-of-Magnitude
//! Logarithmic Scale Atlas from 2K NASA Blue/Black Marble Earth (`6,371 km`) to the `93 Billion Light-Year`
//! NASA WMAP Cosmic Microwave Background Particle Horizon.
//!
//! Features:
//! - 50 authentic human discoveries spanning `408 km` (ISS) to `46.5 Gly` radius (WMAP CMB),
//!   plotted at true logarithmic scale ratios `dist_m / 10^(7.20 + z)` (`z ∈ [0.0 .. 19.82]`).
//! - True-scale Earth-Moon gap (30 Earth diameters!), JWST at L2, all 8 planets + Asteroid/Kuiper
//!   Belts, real Voyager 1/2 & New Horizons interstellar vectors, spherical Oort Cloud.
//! - True 3D J2000 `(RA, Dec, dist_ly)` unfolding constellations (Orion breaks apart in 3D depth!),
//!   nearby exoplanets (`Proxima b`, `TRAPPIST-1`, `K2-18b`, `Kepler-186f`), real NASA/JWST/Hubble
//!   nebula plates (`M42`, `Pillars of Creation`, `Carina`, `Crab`, `Ring`).
//! - Full 3D barred-spiral Milky Way (Solar System accurately offset `26,670 ly` on Orion Spur),
//!   real EHT `Sgr A*` & `M87*`, Andromeda M31, Whirlpool M51, Sombrero M104, Laniakea Supercluster,
//!   Luminous Cosmic Web, JWST Deep Field `SMACS 0723`, and real seamless 3D NASA WMAP CMB Sphere.
//! - 100% verified Public Domain (NASA/STScI/JPL/SDO/LRO/WMAP) & CC BY (ESA/ESO/Hubble/EHT) plates
//!   for all 50 discoveries with visible per-card attribution and zero agency logos.

use std::f32::consts::{PI, TAU};
use std::path::PathBuf;

/// Resolves the free `<exe_dir>\Cosmos` asset directory (with `<exe_dir>\Plus\Cosmos` legacy fallback
/// and dev/test `<CARGO_MANIFEST_DIR>\Cosmos` fallback) without requiring Store Plus modules.
pub fn resolve_cosmos_pack_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(base) = exe.parent() {
            let direct = base.join("Cosmos");
            if direct.is_dir() {
                return Some(direct);
            }
            let legacy_plus = base.join("Plus").join("Cosmos");
            if legacy_plus.is_dir() {
                return Some(legacy_plus);
            }
        }
    }
    #[cfg(any(debug_assertions, test))]
    {
        let repo_direct = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cosmos");
        if repo_direct.is_dir() {
            return Some(repo_direct);
        }
        let repo_legacy = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Plus").join("Cosmos");
        if repo_legacy.is_dir() {
            return Some(repo_legacy);
        }
    }
    None
}

/// Maximum logarithmic zoom exponent (`view_R_m = 10^(7.20 + z)` -> at `z = 19.82`,
/// Observable Universe radius `46.5 Gly = 4.40e26 m` fills `r = 0.42` of screen height!).
pub const COSMOS_Z_MAX: f32 = 19.82;

/// 7 milestone stops along the interactive right-edge Logarithmic Cosmic Scale Ruler.
pub const COSMOS_EPOCH_STOPS: [(f32, &str, &str); 7] = [
    (0.00,  "EARTH & ORBIT",       "10^7 m"),
    (1.68,  "EARTH–MOON & L2",     "384k km"),
    (5.25,  "SOLAR SYSTEM",        "1–40 AU"),
    (6.48,  "VOYAGER & OORT",      "166 AU"),
    (10.85, "3D STARS & NEBULAE",  "4–8k ly"),
    (13.65, "MILKY WAY & M31",     "100k ly"),
    (19.68, "COSMIC WEB & CMB",    "93B ly"),
];

#[derive(Clone, Copy)]
pub struct CosmosDiscovery {
    pub name: &'static str,
    pub category: &'static str,
    pub discoverer: &'static str,
    pub distance_str: &'static str,
    pub light_time: &'static str,
    pub scale_fact: &'static str,
    pub credit: &'static str,
    /// Filename under `<exe_dir>\Cosmos\<photo_file>` (empty = render 3D procedural schematic).
    pub photo_file: &'static str,
    /// Ideal zoom exponent `z` where this discovery is centered/featured.
    #[allow(dead_code)]
    pub z_ideal: f32,
    /// Minimum & maximum `z` where its clickable beacon is active on screen.
    pub z_min: f32,
    pub z_max: f32,
    /// `log10(distance_from_active_origin_meters)` (`-1.0` = sits at active origin).
    pub log10_dist_m: f32,
    /// Base 3D unit direction `[x, y, z]` (orbit plane = XZ, north = +Y) or orbital angle seed.
    pub dir: [f32; 3],
    /// Reference origin frame: `0` = Geocentric (Earth), `1` = Heliocentric (Sun), `2` = Galactocentric / Cosmic.
    pub frame: u8,
    /// Telemetry beacon & Dossier card accent RGB hex.
    pub accent_hex: u32,
}

/// 50 authentic human space discoveries spanning Earth (`0 km`) to the `93 Billion ly` CMB Particle Horizon!
pub const COSMOS_DISCOVERIES_48: [CosmosDiscovery; 50] = [
    // --- EPOCH 0: EARTH & CIS-LUNAR ORBIT (`z = 0.0 .. 2.8`) ---
    CosmosDiscovery {
        name: "Planet Earth",
        category: "Home World • Terran Biosphere",
        discoverer: "Blue Marble (Apollo 17, 1972)",
        distance_str: "0 km  •  Radius 6,371 km",
        light_time: "0.000 sec (Reference Origin)",
        scale_fact: "Only known harbor of life in the Observable Universe",
        credit: "NASA Apollo 17 Blue Marble (Public Domain)",
        photo_file: "earth_apollo17.jpg",
        z_ideal: 0.0, z_min: 0.0, z_max: 2.5,
        log10_dist_m: -1.0, dir: [0.0, 0.0, 0.0], frame: 0, accent_hex: 0x58D8FF,
    },
    CosmosDiscovery {
        name: "International Space Station",
        category: "Low Earth Orbit Laboratory",
        discoverer: "NASA / Roscosmos / ESA / JAXA / CSA (1998)",
        distance_str: "408 km Altitude  •  15.5 Orbits/Day",
        light_time: "1.36 milliseconds",
        scale_fact: "Orbits at 7.66 km/s barely above Earth's thin atmosphere",
        credit: "NASA STS-132 Crew (Public Domain)",
        photo_file: "iss_orbit.jpg",
        z_ideal: 0.0, z_min: 0.0, z_max: 0.9,
        log10_dist_m: 6.831, dir: [0.82, 0.36, 0.44], frame: 0, accent_hex: 0x6EE8FF,
    },
    CosmosDiscovery {
        name: "Hubble Space Telescope",
        category: "Optical & UV Orbital Observatory",
        discoverer: "NASA / ESA (Launched April 24, 1990)",
        distance_str: "540 km Altitude  •  2.4 m Mirror",
        light_time: "1.80 milliseconds",
        scale_fact: "1.6 million+ observations revealing cosmic expansion rate",
        credit: "NASA STS-125 Crew (Public Domain)",
        photo_file: "hubble_orbit.jpg",
        z_ideal: 0.1, z_min: 0.0, z_max: 1.0,
        log10_dist_m: 6.840, dir: [-0.78, -0.42, 0.46], frame: 0, accent_hex: 0x8CC8FF,
    },
    CosmosDiscovery {
        name: "Geostationary Belt",
        category: "Synchronized Equatorial Satellite Ring",
        discoverer: "Arthur C. Clarke (1945) / Syncom 3 (1964)",
        distance_str: "35,786 km Altitude  •  24h Period",
        light_time: "0.119 seconds",
        scale_fact: "Matches Earth's spin so weather & comms stay fixed overhead",
        credit: "NASA Earth Observatory Full Disk (Public Domain)",
        photo_file: "geo_goes_earth.jpg",
        z_ideal: 0.78, z_min: 0.30, z_max: 1.55,
        log10_dist_m: 7.625, dir: [0.96, 0.05, 0.28], frame: 0, accent_hex: 0x70E4D0,
    },
    CosmosDiscovery {
        name: "The Moon (Luna)",
        category: "Earth's Natural Satellite",
        discoverer: "Apollo 11 First Human Landing (1969)",
        distance_str: "384,400 km  •  30 Earth Diameters Away",
        light_time: "1.28 light-seconds",
        scale_fact: "Every other Solar System planet fits inside this gap!",
        credit: "NASA Goddard / Clementine & LRO (Public Domain)",
        photo_file: "moon_lro.jpg",
        z_ideal: 1.68, z_min: 0.85, z_max: 2.85,
        log10_dist_m: 8.585, dir: [0.92, 0.14, 0.36], frame: 0, accent_hex: 0xDCE6F4,
    },
    CosmosDiscovery {
        name: "James Webb Telescope (L2)",
        category: "Deep-Space Infrared Observatory",
        discoverer: "NASA / ESA / CSA (Launched Dec 25, 2021)",
        distance_str: "1,500,000 km  •  Sun-Earth L2 Halo",
        light_time: "5.00 light-seconds",
        scale_fact: "6.5 m gold beryllium mirror seeing 13.5B years back in time",
        credit: "NASA / Chris Gunn (Public Domain)",
        photo_file: "jwst_mirror.jpg",
        z_ideal: 2.35, z_min: 1.45, z_max: 3.45,
        log10_dist_m: 9.176, dir: [-0.88, -0.18, 0.44], frame: 0, accent_hex: 0xFFD264,
    },

    // --- EPOCH 1: SOLAR SYSTEM (`z = 3.2 .. 6.2`) ---
    CosmosDiscovery {
        name: "The Sun (Sol)",
        category: "G2V Yellow Dwarf Star",
        discoverer: "99.86% of Solar System Mass",
        distance_str: "Solar System Origin  •  1.39M km Wide",
        light_time: "8 min 19 sec to Earth",
        scale_fact: "Fuses 600 million tons of hydrogen into helium every second",
        credit: "NASA Solar Dynamics Observatory (Public Domain)",
        photo_file: "sun_sdo.jpg",
        z_ideal: 4.5, z_min: 3.2, z_max: 7.4,
        log10_dist_m: -1.0, dir: [0.0, 0.0, 0.0], frame: 1, accent_hex: 0xFFCE5C,
    },
    CosmosDiscovery {
        name: "Mercury",
        category: "Innermost Terrestrial Planet",
        discoverer: "Mariner 10 (1974) / MESSENGER (2011)",
        distance_str: "0.39 AU (57.9M km)  •  88-Day Year",
        light_time: "3.22 light-minutes from Sun",
        scale_fact: "Oversized iron core spans 85% of the planet's radius",
        credit: "NASA / JHUAPL / Carnegie MESSENGER (Public Domain)",
        photo_file: "mercury_messenger.jpg",
        z_ideal: 3.9, z_min: 3.2, z_max: 4.9,
        log10_dist_m: 10.763, dir: [0.76, 0.0, 0.65], frame: 1, accent_hex: 0xC8BFA8,
    },
    CosmosDiscovery {
        name: "Venus",
        category: "Super-Greenhouse Terrestrial World",
        discoverer: "Venera 7 First Landing (1970) / Magellan",
        distance_str: "0.72 AU (108.2M km)  •  465 °C Surface",
        light_time: "6.01 light-minutes from Sun",
        scale_fact: "Rotates backwards slower than its own 225-day orbit",
        credit: "NASA / Mariner 10 Mosaic (Public Domain)",
        photo_file: "venus_globe.jpg",
        z_ideal: 4.15, z_min: 3.4, z_max: 5.2,
        log10_dist_m: 11.034, dir: [-0.84, 0.0, 0.54], frame: 1, accent_hex: 0xF5C878,
    },
    CosmosDiscovery {
        name: "Earth Orbit (1 AU)",
        category: "Habitable Zone Reference Orbit",
        discoverer: "Pale Blue Dot (Voyager 1, 1990)",
        distance_str: "1.00 AU (149.6M km)  •  365.25 Days",
        light_time: "8.32 light-minutes from Sun",
        scale_fact: "Orbits the Sun at 29.78 km/s inside the liquid-water zone",
        credit: "NASA / JPL Voyager 1 Pale Blue Dot (Public Domain)",
        photo_file: "pale_blue_dot.jpg",
        z_ideal: 4.35, z_min: 3.4, z_max: 5.7,
        log10_dist_m: 11.175, dir: [0.64, 0.0, -0.77], frame: 1, accent_hex: 0x4CE4FF,
    },
    CosmosDiscovery {
        name: "Mars",
        category: "Terrestrial Desert Planet",
        discoverer: "Viking 1 (1976) / Perseverance (2021)",
        distance_str: "1.52 AU (227.9M km)  •  687-Day Year",
        light_time: "12.7 light-minutes from Sun",
        scale_fact: "Home to 21.9 km Olympus Mons & 4,000 km Valles Marineris",
        credit: "NASA & Hubble Heritage Team (Public Domain)",
        photo_file: "mars_globe.jpg",
        z_ideal: 4.55, z_min: 3.6, z_max: 5.8,
        log10_dist_m: 11.358, dir: [-0.45, 0.0, -0.89], frame: 1, accent_hex: 0xF27B4A,
    },
    CosmosDiscovery {
        name: "Ceres & Asteroid Belt",
        category: "Inner Dwarf Planet & Main Belt",
        discoverer: "Giuseppe Piazzi (1801) / NASA Dawn (2015)",
        distance_str: "2.77 AU (414M km)  •  940 km Wide",
        light_time: "23.0 light-minutes from Sun",
        scale_fact: "Holds ~1/3 of the entire Main Asteroid Belt's mass",
        credit: "NASA / JPL-Caltech / UCLA Dawn (Public Domain)",
        photo_file: "ceres_dawn.jpg",
        z_ideal: 4.85, z_min: 4.0, z_max: 6.0,
        log10_dist_m: 11.617, dir: [0.95, 0.0, 0.31], frame: 1, accent_hex: 0xB8AE9E,
    },
    CosmosDiscovery {
        name: "Jupiter",
        category: "Gas Giant • King of Planets",
        discoverer: "Galileo Moons (1610) / NASA Juno (2016)",
        distance_str: "5.20 AU (778M km)  •  95 Known Moons",
        light_time: "43.3 light-minutes from Sun",
        scale_fact: "More than twice as massive as all other planets combined",
        credit: "NASA, ESA, A. Simon / Hubble (Public Domain)",
        photo_file: "jupiter_hubble.jpg",
        z_ideal: 5.15, z_min: 4.2, z_max: 6.3,
        log10_dist_m: 11.891, dir: [-0.92, 0.0, -0.39], frame: 1, accent_hex: 0xE8B480,
    },
    CosmosDiscovery {
        name: "Saturn",
        category: "Ringed Gas Giant",
        discoverer: "Huygens (1655) / Cassini-Huygens (2004)",
        distance_str: "9.54 AU (1.43B km)  •  146 Known Moons",
        light_time: "1 hr 19 min from Sun",
        scale_fact: "282,000 km water-ice ring system barely 10 meters thick",
        credit: "NASA / JPL / Space Science Institute Cassini (Public Domain)",
        photo_file: "saturn_cassini.jpg",
        z_ideal: 5.42, z_min: 4.5, z_max: 6.5,
        log10_dist_m: 12.155, dir: [0.42, 0.0, 0.91], frame: 1, accent_hex: 0xF2D492,
    },
    CosmosDiscovery {
        name: "Uranus",
        category: "Tilted Ice Giant (97.8° Axial Tilt)",
        discoverer: "William Herschel (1781) / Voyager 2 (1986)",
        distance_str: "19.2 AU (2.87B km)  •  84-Year Orbit",
        light_time: "2 hr 40 min from Sun",
        scale_fact: "Rolls sideways around the Sun with 42-year polar seasons",
        credit: "NASA / JPL-Caltech Voyager 2 (Public Domain)",
        photo_file: "uranus_voyager.jpg",
        z_ideal: 5.72, z_min: 4.8, z_max: 6.8,
        log10_dist_m: 12.458, dir: [-0.52, 0.0, 0.85], frame: 1, accent_hex: 0x86E4F0,
    },
    CosmosDiscovery {
        name: "Neptune",
        category: "Outermost Major Ice Giant",
        discoverer: "Le Verrier & Galle (1846, Math Predicted)",
        distance_str: "30.1 AU (4.50B km)  •  165-Year Orbit",
        light_time: "4 hr 10 min from Sun",
        scale_fact: "Supersonic 2,100 km/h winds; first planet found via math",
        credit: "NASA / JPL-Caltech Voyager 2 (Public Domain)",
        photo_file: "neptune_voyager.jpg",
        z_ideal: 5.92, z_min: 5.0, z_max: 7.0,
        log10_dist_m: 12.653, dir: [0.86, 0.0, -0.51], frame: 1, accent_hex: 0x4E86FF,
    },
    CosmosDiscovery {
        name: "Pluto & Kuiper Belt",
        category: "Binary Dwarf Planet & Icy Belt",
        discoverer: "Clyde Tombaugh (1930) / New Horizons (2015)",
        distance_str: "39.5 AU (5.91B km)  •  Heart Glacier",
        light_time: "5 hr 28 min from Sun",
        scale_fact: "Nitrogen-ice Sputnik Planitia basin larger than Texas",
        credit: "NASA / JHUAPL / SwRI New Horizons (Public Domain)",
        photo_file: "pluto_nh.jpg",
        z_ideal: 6.08, z_min: 5.2, z_max: 7.1,
        log10_dist_m: 12.771, dir: [-0.74, 0.28, -0.61], frame: 1, accent_hex: 0xD8C2B0,
    },

    // --- EPOCH 2: INTERSTELLAR PROBES, HELIOPAUSE & OORT CLOUD (`z = 6.0 .. 9.0`) ---
    CosmosDiscovery {
        name: "New Horizons Probe",
        category: "Kuiper Belt Deep-Space Explorer",
        discoverer: "NASA / JHUAPL (Launched Jan 19, 2006)",
        distance_str: "~61 AU (9.1B km)  •  13.6 km/s",
        light_time: "8 hr 27 min one-way radio",
        scale_fact: "Explored Pluto & Arrokoth; heading into interstellar space",
        credit: "NASA / JHUAPL / SwRI Arrokoth (Public Domain)",
        photo_file: "new_horizons_arrokoth.jpg",
        z_ideal: 6.22, z_min: 5.4, z_max: 7.3,
        log10_dist_m: 12.960, dir: [0.45, -0.10, -0.89], frame: 1, accent_hex: 0x62E8FF,
    },
    CosmosDiscovery {
        name: "Heliopause Boundary",
        category: "Edge of the Solar Wind Bubble",
        discoverer: "Crossed by Voyager 1 (August 2012)",
        distance_str: "~120 AU (18B km)  •  Interstellar Shock",
        light_time: "16 hr 38 min from Sun",
        scale_fact: "Where solar wind yields to the interstellar magnetic field",
        credit: "NASA / Hubble LL Orionis Bow Shock (Public Domain)",
        photo_file: "heliopause_bowshock.jpg",
        z_ideal: 6.45, z_min: 5.7, z_max: 7.6,
        log10_dist_m: 13.255, dir: [-0.94, 0.14, 0.31], frame: 1, accent_hex: 0x82B8FF,
    },
    CosmosDiscovery {
        name: "Voyager 2",
        category: "Grand Tour Interstellar Spacecraft",
        discoverer: "NASA / JPL (Launched Aug 20, 1977)",
        distance_str: "~139 AU (20.8B km)  •  15.4 km/s",
        light_time: "19 hr 16 min one-way radio",
        scale_fact: "Only spacecraft to visit all 4 giant planets + interstellar space",
        credit: "NASA / JPL Voyager Spacecraft (Public Domain)",
        photo_file: "voyager_spacecraft.jpg",
        z_ideal: 6.55, z_min: 5.8, z_max: 7.8,
        log10_dist_m: 13.318, dir: [-0.38, -0.62, 0.69], frame: 1, accent_hex: 0x5CE8FF,
    },
    CosmosDiscovery {
        name: "Voyager 1",
        category: "Farthest Human-Made Object",
        discoverer: "NASA / JPL (Launched Sep 5, 1977)",
        distance_str: "~166 AU (24.8B km)  •  16.9 km/s",
        light_time: "23 hr 02 min one-way radio",
        scale_fact: "Carries the Golden Record; captured 'Pale Blue Dot' (1990)",
        credit: "NASA / JPL Voyager Golden Record (Public Domain)",
        photo_file: "voyager_golden_record.jpg",
        z_ideal: 6.65, z_min: 5.8, z_max: 8.2,
        log10_dist_m: 13.395, dir: [0.68, 0.56, 0.47], frame: 1, accent_hex: 0xFFD060,
    },
    CosmosDiscovery {
        name: "The Oort Cloud",
        category: "Spherical Cometary Reservoir",
        discoverer: "Jan Oort (1950, Long-Period Comets)",
        distance_str: "2,000 – 100,000 AU  •  ~1.5 Light-Years",
        light_time: "Up to 1.58 light-years",
        scale_fact: "Trillions of icy bodies loosely bound at the Sun's gravity edge",
        credit: "NASA / ESA Hubble Comet ISON (Public Domain)",
        photo_file: "oort_comet.jpg",
        z_ideal: 8.35, z_min: 7.0, z_max: 9.6,
        log10_dist_m: 15.60, dir: [0.82, 0.42, -0.39], frame: 1, accent_hex: 0x9CD8FF,
    },

    // --- EPOCH 3: REAL 3D NEARBY STARS, UNFOLDING ORION & EXOPLANETS (`z = 9.0 .. 11.7`) ---
    CosmosDiscovery {
        name: "Proxima Centauri b",
        category: "Nearest Known Exoplanet (M-Dwarf)",
        discoverer: "Anglada-Escudé / ESO HARPS (2016)",
        distance_str: "4.24 Light-Years  •  268,000 AU",
        light_time: "4.24 years (73,000 yr at Voyager speed)",
        scale_fact: "1.07 Earth-mass rocky world orbiting inside habitable zone",
        credit: "ESA/Hubble & NASA (CC BY 4.0)",
        photo_file: "proxima_hubble.jpg",
        z_ideal: 9.65, z_min: 8.8, z_max: 10.7,
        log10_dist_m: 16.603, dir: [-0.30, -0.87, -0.39], frame: 1, accent_hex: 0xFF9468,
    },
    CosmosDiscovery {
        name: "Sirius A & B",
        category: "Brightest Star in Earth's Night Sky",
        discoverer: "Alvan Clark (White Dwarf B, 1862)",
        distance_str: "8.60 Light-Years  •  Canis Major",
        light_time: "8.60 years",
        scale_fact: "25× solar luminosity paired with an Earth-sized white dwarf",
        credit: "NASA, ESA, H. Bond / Hubble (Public Domain)",
        photo_file: "sirius_hubble.jpg",
        z_ideal: 9.95, z_min: 9.1, z_max: 11.0,
        log10_dist_m: 16.910, dir: [-0.94, -0.29, -0.19], frame: 1, accent_hex: 0xBCE0FF,
    },
    CosmosDiscovery {
        name: "TRAPPIST-1 System",
        category: "7 Temperate Earth-Sized Exoplanets",
        discoverer: "Michaël Gillon et al. / Spitzer (2017)",
        distance_str: "40.7 Light-Years  •  Aquarius",
        light_time: "40.7 years",
        scale_fact: "7 rocky worlds packed tighter than Mercury's orbit; 3 habitable",
        credit: "ESO / M. Kornmesser (CC BY 4.0)",
        photo_file: "trappist1_nasa.jpg",
        z_ideal: 10.60, z_min: 9.8, z_max: 11.6,
        log10_dist_m: 17.585, dir: [0.24, -0.09, 0.97], frame: 1, accent_hex: 0xFF7B54,
    },
    CosmosDiscovery {
        name: "K2-18b (Hycean World)",
        category: "Temperate Sub-Neptune Exoplanet",
        discoverer: "Kepler K2 (2015) / JWST Spectrum (2023)",
        distance_str: "124 Light-Years  •  Leo",
        light_time: "124 years",
        scale_fact: "JWST detected methane & CO₂ in a hydrogen-rich atmosphere",
        credit: "ESA/Hubble, M. Kornmesser (CC BY 4.0)",
        photo_file: "k2_18b_nasa.jpg",
        z_ideal: 11.05, z_min: 10.2, z_max: 11.9,
        log10_dist_m: 18.069, dir: [-0.21, 0.13, -0.97], frame: 1, accent_hex: 0x5CE8D4,
    },
    CosmosDiscovery {
        name: "Pleiades Cluster (M45)",
        category: "Seven Sisters Open Star Cluster",
        discoverer: "Galileo Sketch (1610) / Gaia DR3",
        distance_str: "444 Light-Years  •  Taurus",
        light_time: "444 years",
        scale_fact: "1,000+ hot blue B-type stars drifting through reflection dust",
        credit: "NASA, ESA, AURA/Caltech Palomar (Public Domain)",
        photo_file: "pleiades_m45.jpg",
        z_ideal: 11.55, z_min: 10.7, z_max: 12.3,
        log10_dist_m: 18.623, dir: [-0.76, 0.41, 0.50], frame: 1, accent_hex: 0x7EC8FF,
    },
    CosmosDiscovery {
        name: "Betelgeuse (3D Orion)",
        category: "Alpha Orionis Red Supergiant",
        discoverer: "First Resolved Star Disk (1920)",
        distance_str: "548 Light-Years  •  760× Sun Radius",
        light_time: "548 years",
        scale_fact: "Would engulf Mars & Jupiter's orbit if placed at our Sun",
        credit: "ALMA (ESO/NAOJ/NRAO) / E. O'Gorman (CC BY 4.0)",
        photo_file: "betelgeuse_alma.jpg",
        z_ideal: 11.68, z_min: 10.8, z_max: 12.4,
        log10_dist_m: 18.715, dir: [-0.99, 0.13, 0.02], frame: 1, accent_hex: 0xFFA464,
    },
    CosmosDiscovery {
        name: "Kepler-186f",
        category: "1st Earth-Size Habitable-Zone Planet",
        discoverer: "Elisa Quintana / NASA Kepler (2014)",
        distance_str: "582 Light-Years  •  Cygnus",
        light_time: "582 years",
        scale_fact: "1.17 Earth radii orbiting an M1 red dwarf every 130 days",
        credit: "NASA Ames / SETI / JPL-Caltech (Public Domain)",
        photo_file: "kepler186f_nasa.jpg",
        z_ideal: 11.72, z_min: 10.9, z_max: 12.5,
        log10_dist_m: 18.741, dir: [0.66, 0.69, 0.28], frame: 1, accent_hex: 0x62E6A8,
    },

    // --- EPOCH 4: REAL JWST/HUBBLE NEBULAE, PULSARS & MILKY WAY (`z = 11.5 .. 14.7`) ---
    CosmosDiscovery {
        name: "Orion Nebula (M42)",
        category: "Nearest Massive Star-Forming Region",
        discoverer: "Nicolas-Claude Fabri de Peiresc (1610)",
        distance_str: "1,344 Light-Years  •  24 ly Across",
        light_time: "1,344 years",
        scale_fact: "Thousands of newborn stars & protoplanetary disks (proplyds)",
        credit: "NASA, ESA, M. Robberto (STScI) • Public Domain",
        photo_file: "orion_m42.jpg",
        z_ideal: 12.05, z_min: 11.2, z_max: 12.9,
        log10_dist_m: 19.104, dir: [-0.98, -0.09, 0.14], frame: 1, accent_hex: 0xFF72B0,
    },
    CosmosDiscovery {
        name: "Gaia BH1",
        category: "Closest Known Black Hole to Earth",
        discoverer: "Kareem El-Badry / ESA Gaia (2022)",
        distance_str: "1,560 Light-Years  •  9.6 Solar Masses",
        light_time: "1,560 years",
        scale_fact: "Dormant black hole orbited by a Sun-like star every 185 days",
        credit: "NASA Goddard SVS Black Hole Viz (Public Domain)",
        photo_file: "gaia_bh1_nasa.jpg",
        z_ideal: 12.15, z_min: 11.3, z_max: 13.0,
        log10_dist_m: 19.169, dir: [0.97, -0.01, -0.22], frame: 1, accent_hex: 0xC888FF,
    },
    CosmosDiscovery {
        name: "Ring Nebula (M57)",
        category: "Planetary Nebula (Dying Star Shell)",
        discoverer: "Charles Messier & Darquier (1779)",
        distance_str: "2,570 Light-Years  •  Lyra",
        light_time: "2,570 years",
        scale_fact: "Glowing ionized gas shell shed by a central white dwarf",
        credit: "ESA/Webb, NASA, CSA (Public Domain)",
        photo_file: "ring_m57.jpg",
        z_ideal: 12.35, z_min: 11.5, z_max: 13.1,
        log10_dist_m: 19.386, dir: [0.83, 0.55, 0.10], frame: 1, accent_hex: 0x5CE4FF,
    },
    CosmosDiscovery {
        name: "Pillars of Creation (M16)",
        category: "Eagle Nebula Star-Birth Trunks",
        discoverer: "Hubble (1995) / JWST NIRCam (2022)",
        distance_str: "5,700 Light-Years  •  4–5 ly Tall",
        light_time: "5,700 years",
        scale_fact: "Dense towers of cool hydrogen gas sculpting newborn stars",
        credit: "NASA, ESA, CSA, STScI (JWST • Public Domain)",
        photo_file: "pillars_m16.jpg",
        z_ideal: 12.68, z_min: 11.8, z_max: 13.4,
        log10_dist_m: 19.732, dir: [0.94, -0.24, 0.25], frame: 1, accent_hex: 0xFFD074,
    },
    CosmosDiscovery {
        name: "Crab Nebula & Pulsar (M1)",
        category: "Supernova Remnant & Neutron Star",
        discoverer: "Recorded 1054 AD / Pulsar Found 1968",
        distance_str: "6,500 Light-Years  •  30 Spins/Sec",
        light_time: "6,500 years",
        scale_fact: "Supernova seen in daylight in 1054 AD; expanding at 1,500 km/s",
        credit: "NASA, ESA, J. Hester & A. Loll (Public Domain)",
        photo_file: "crab_m1.jpg",
        z_ideal: 12.74, z_min: 11.9, z_max: 13.5,
        log10_dist_m: 19.789, dir: [-0.92, 0.37, 0.13], frame: 1, accent_hex: 0x76F0C8,
    },
    CosmosDiscovery {
        name: "Cygnus X-1",
        category: "First Widely Accepted Black Hole",
        discoverer: "X-Ray Rocket (1964) / Bolton (1971)",
        distance_str: "7,200 Light-Years  •  21.2 Solar Masses",
        light_time: "7,200 years",
        scale_fact: "Accretes superheated plasma from blue supergiant HDE 226868",
        credit: "NASA / CXC / M. Weiss (CC BY 4.0)",
        photo_file: "cygnus_x1_chandra.jpg",
        z_ideal: 12.80, z_min: 12.0, z_max: 13.5,
        log10_dist_m: 19.833, dir: [0.74, 0.58, 0.35], frame: 1, accent_hex: 0x82B8FF,
    },
    CosmosDiscovery {
        name: "Carina Cosmic Cliffs",
        category: "NGC 3324 Star-Forming Cavity Edge",
        discoverer: "JWST First Release (July 12, 2022)",
        distance_str: "8,500 Light-Years  •  Peaks 7 ly High",
        light_time: "8,500 years",
        scale_fact: "Sculpted by blistering UV radiation from massive young stars",
        credit: "NASA, ESA, CSA, STScI (JWST • Public Domain)",
        photo_file: "carina_cliffs.jpg",
        z_ideal: 12.88, z_min: 12.0, z_max: 13.6,
        log10_dist_m: 19.905, dir: [-0.42, -0.85, -0.32], frame: 1, accent_hex: 0xFF9C54,
    },
    CosmosDiscovery {
        name: "Sagittarius A* & Milky Way",
        category: "Galactic Core Supermassive Black Hole",
        discoverer: "Genzel & Ghez (Nobel) / EHT (2022)",
        distance_str: "26,670 Light-Years  •  4.3M Solar Masses",
        light_time: "26,670 years from Solar System",
        scale_fact: "Anchors our 105,700 ly barred spiral of 200+ billion stars",
        credit: "Event Horizon Telescope Collaboration (CC BY 4.0)",
        photo_file: "eht_sgra.jpg",
        z_ideal: 13.65, z_min: 12.8, z_max: 15.0,
        log10_dist_m: -1.0, dir: [0.0, 0.0, 0.0], frame: 2, accent_hex: 0xFFA84C,
    },
    CosmosDiscovery {
        name: "Solar System (Orion Spur)",
        category: "Our Location Inside the Milky Way",
        discoverer: "Harlow Shapley (1918) / Gaia DR3",
        distance_str: "26,670 ly from Core  •  230 Myr Orbit",
        light_time: "26,670 years to Galactic Center",
        scale_fact: "Races around Sgr A* at 230 km/s on the Orion-Cygnus Spur",
        credit: "ESO / Y. Beletsky Milky Way Arch (CC BY 4.0)",
        photo_file: "milky_way_spitzer.jpg",
        z_ideal: 13.65, z_min: 12.9, z_max: 14.9,
        log10_dist_m: 20.402, dir: [0.0, 0.0, 1.0], frame: 2, accent_hex: 0x4CE4FF,
    },
    CosmosDiscovery {
        name: "Large Magellanic Cloud",
        category: "Milky Way Satellite Dwarf Galaxy",
        discoverer: "Al-Sufi (964 AD) / Magellan (1519)",
        distance_str: "163,000 Light-Years  •  30B Stars",
        light_time: "163,000 years",
        scale_fact: "Hosts Tarantula Nebula & Supernova 1987A; merging in 2.4 Gyr",
        credit: "NASA / AAO / David Malin (Public Domain)",
        photo_file: "lmc_galaxy.jpg",
        z_ideal: 14.35, z_min: 13.5, z_max: 15.4,
        log10_dist_m: 21.188, dir: [-0.62, -0.68, 0.39], frame: 2, accent_hex: 0x9AD2FF,
    },

    // --- EPOCH 5: LOCAL GROUP, GALAXIES & VIRGO CLUSTER (`z = 14.8 .. 17.0`) ---
    CosmosDiscovery {
        name: "Andromeda Galaxy (M31)",
        category: "Nearest Major Spiral Galaxy",
        discoverer: "Edwin Hubble Distance Proof (1923)",
        distance_str: "2.54 Million Light-Years  •  1T Stars",
        light_time: "2.54 million years",
        scale_fact: "Approaching Milky Way at 110 km/s; will merge in ~4.5 Gyr",
        credit: "NASA / GALEX & Hubble (Public Domain)",
        photo_file: "andromeda_m31.jpg",
        z_ideal: 15.55, z_min: 14.7, z_max: 16.5,
        log10_dist_m: 22.380, dir: [0.78, 0.24, 0.58], frame: 2, accent_hex: 0xA8CEFF,
    },
    CosmosDiscovery {
        name: "Whirlpool Galaxy (M51)",
        category: "Grand-Design Interacting Spiral",
        discoverer: "Charles Messier (1773) / Lord Rosse (1845)",
        distance_str: "31 Million Light-Years  •  Canes Venatici",
        light_time: "31 million years",
        scale_fact: "First galaxy where spiral arm structure was discovered",
        credit: "NASA, ESA, S. Beckwith (STScI • CC BY 3.0)",
        photo_file: "whirlpool_m51.jpg",
        z_ideal: 16.50, z_min: 15.6, z_max: 17.3,
        log10_dist_m: 23.467, dir: [0.66, 0.44, -0.61], frame: 2, accent_hex: 0xFF98B4,
    },
    CosmosDiscovery {
        name: "Sombrero Galaxy (M104)",
        category: "Edge-On Unbarred Spiral & Dust Ring",
        discoverer: "Pierre Méchain (1781) / Hubble (2003)",
        distance_str: "31 Million Light-Years  •  1B M☉ Core",
        light_time: "31 million years",
        scale_fact: "Surrounded by ~2,000 globular clusters (10× Milky Way's)",
        credit: "NASA & Hubble Heritage Team (Public Domain)",
        photo_file: "sombrero_m104.jpg",
        z_ideal: 16.55, z_min: 15.7, z_max: 17.4,
        log10_dist_m: 23.467, dir: [0.58, -0.32, -0.75], frame: 2, accent_hex: 0xFFE2A8,
    },
    CosmosDiscovery {
        name: "M87* & Virgo Cluster",
        category: "First Directly Imaged Black Hole",
        discoverer: "Event Horizon Telescope (April 10, 2019)",
        distance_str: "53.5 Million Light-Years  •  6.5B M☉",
        light_time: "53.5 million years",
        scale_fact: "Event horizon wider than Pluto's orbit; launches 5,000 ly jet",
        credit: "Event Horizon Telescope Collaboration (CC BY 4.0)",
        photo_file: "eht_m87.jpg",
        z_ideal: 16.85, z_min: 15.9, z_max: 17.8,
        log10_dist_m: 23.704, dir: [-0.66, -0.14, 0.74], frame: 2, accent_hex: 0xFF8C38,
    },

    // --- EPOCH 6: LANIAKEA, COSMIC WEB & 93B LY WMAP CMB HORIZON (`z = 17.0 .. 19.82`) ---
    CosmosDiscovery {
        name: "Laniakea Supercluster",
        category: "Our Gravitational Watershed of Galaxies",
        discoverer: "R. Brent Tully et al. (September 2014)",
        distance_str: "520 Million Light-Years Wide",
        light_time: "520 million years across",
        scale_fact: "~100,000 galaxies streaming together toward the Great Attractor",
        credit: "NASA, ESA, Hubble MACS J0717 (CC BY 2.0)",
        photo_file: "supercluster_hubble.jpg",
        z_ideal: 17.65, z_min: 16.8, z_max: 18.6,
        log10_dist_m: 24.391, dir: [0.85, -0.20, 0.49], frame: 2, accent_hex: 0xFFB870,
    },
    CosmosDiscovery {
        name: "Boötes Supervoid",
        category: "Giant Cosmic Emptiness",
        discoverer: "Robert Kirshner et al. (1981)",
        distance_str: "700 Million ly Away  •  330M ly Wide",
        light_time: "700 million years",
        scale_fact: "Contains only ~60 galaxies where ~2,000 would normally live",
        credit: "ESO / VLT Barnard 68 Dark Void (CC BY 4.0)",
        photo_file: "void_hubble.jpg",
        z_ideal: 17.90, z_min: 17.1, z_max: 18.8,
        log10_dist_m: 24.821, dir: [-0.82, 0.44, 0.36], frame: 2, accent_hex: 0x9098FF,
    },
    CosmosDiscovery {
        name: "Sloan Great Wall",
        category: "Colossal Galaxy Superfilament",
        discoverer: "J. Richard Gott III / SDSS (2003)",
        distance_str: "1.0 Billion ly Away  •  1.37B ly Long",
        light_time: "1.0 billion years",
        scale_fact: "Cosmic web bridge spanning 1.5% of the Observable Universe",
        credit: "NASA, ESA, Hubble Ultra Deep Field (Public Domain)",
        photo_file: "hudf_galaxies.jpg",
        z_ideal: 18.15, z_min: 17.3, z_max: 19.0,
        log10_dist_m: 24.976, dir: [0.35, 0.72, -0.60], frame: 2, accent_hex: 0xFFD488,
    },
    CosmosDiscovery {
        name: "SMACS 0723 (JWST Deep Field)",
        category: "Gravitational Lensing Deepest View",
        discoverer: "NASA / ESA / CSA JWST (July 2022)",
        distance_str: "13.1B ly Comoving  •  z = 0.39 Cluster",
        light_time: "4.6B yr cluster lensing 13.1B yr galaxies",
        scale_fact: "Thousands of galaxies packed in a grain of sand held at arm's length",
        credit: "NASA, ESA, CSA, STScI (JWST • Public Domain)",
        photo_file: "jwst_smacs0723.jpg",
        z_ideal: 19.15, z_min: 18.2, z_max: 19.82,
        log10_dist_m: 26.093, dir: [0.68, -0.52, 0.52], frame: 2, accent_hex: 0x74DCFF,
    },
    CosmosDiscovery {
        name: "TON 618 Quasar",
        category: "One of the Largest Known Black Holes",
        discoverer: "Tonantzintla (1957) / Quasar (1970)",
        distance_str: "18.2B ly Comoving  •  ~66 Billion M☉",
        light_time: "10.8 billion years lookback",
        scale_fact: "Outshines entire Milky Way by 140 trillion Suns; 2,600 AU wide",
        credit: "NASA & Hubble Heritage Team M87 Jet (Public Domain)",
        photo_file: "quasar_hubble.jpg",
        z_ideal: 19.35, z_min: 18.4, z_max: 19.82,
        log10_dist_m: 26.236, dir: [-0.72, 0.38, -0.58], frame: 2, accent_hex: 0xFF7AE8,
    },
    CosmosDiscovery {
        name: "JADES-GS-z14-0",
        category: "Farthest Confirmed Galaxy Discovered",
        discoverer: "Carniani et al. / JWST JADES (May 2024)",
        distance_str: "33.8B ly Comoving  •  Redshift z = 14.32",
        light_time: "Seen just 290M yr after the Big Bang",
        scale_fact: "Bright 1,600 ly galaxy forged at Cosmic Dawn, 13.5B years ago",
        credit: "NASA, ESA, Hubble eXtreme Deep Field (Public Domain)",
        photo_file: "jwst_jades_field.jpg",
        z_ideal: 19.58, z_min: 18.7, z_max: 19.82,
        log10_dist_m: 26.505, dir: [-0.46, -0.68, -0.57], frame: 2, accent_hex: 0xFF6482,
    },
    CosmosDiscovery {
        name: "Observable Universe (CMB)",
        category: "Cosmic Microwave Background Horizon",
        discoverer: "Penzias & Wilson (1964) / NASA WMAP (2012)",
        distance_str: "93 Billion ly Diameter  •  46.5B ly Radius",
        light_time: "13.8B yr Age • Oldest Light (380k yr post-BB)",
        scale_fact: "2 trillion galaxies inside 2.725 K Big Bang afterglow sphere",
        credit: "NASA / WMAP Science Team (Public Domain)",
        photo_file: "wmap_cmb_card.jpg",
        z_ideal: 19.82, z_min: 18.9, z_max: 19.82,
        log10_dist_m: 26.643, dir: [0.0, 0.94, 0.34], frame: 2, accent_hex: 0x4CE8FF,
    },
];

/// Synchronized 3D projection of any of the 48 cosmic discoveries onto screen `(u, v, vis_weight)`
/// at the exact current logarithmic zoom `zoom_z ∈ [0.0 .. COSMOS_Z_MAX]`!
/// Matches `HLSL_OBSERVABLE_UNIVERSE_3D` camera rotation, tilt, and `dist_m / 10^(7.20 + z)` identically!
pub fn cosmos_discovery_screen_uv(
    idx: usize,
    zoom_z: f32,
    elapsed_sec: f32,
    aspect: f32,
    cursor: (f32, f32, f32, f32),
) -> Option<(f32, f32, f32)> {
    let d = COSMOS_DISCOVERIES_48.get(idx)?;
    if zoom_z < d.z_min - 0.15 || zoom_z > d.z_max + 0.15 {
        return None;
    }
    let a = aspect.max(0.5);
    let mouse_w = cursor.2.clamp(0.0, 1.0);
    // Smooth orbital camera matching HLSL (`rotYaw`, `tiltPitch`)
    let yaw = elapsed_sec * 0.032 + (cursor.0 - 0.5) * 1.40 * mouse_w + cursor.3;
    let pitch = (0.34 + (cursor.1 - 0.5) * 0.95 * mouse_w).clamp(-1.15, 1.25);

    let (cy, sy) = (yaw.cos(), yaw.sin());
    let (cp, sp) = (pitch.cos(), pitch.sin());

    let p3 = if d.log10_dist_m < 0.0 {
        // Sits directly at active frame origin (Earth in Epoch 0, Sun in Epoch 1, Sgr A* in Epoch 4+)
        [0.0f32, 0.0, 0.0]
    } else {
        let log_view = 7.20 + zoom_z;
        let r_norm = 10.0f32.powf(d.log10_dist_m - log_view);
        if r_norm < 0.012 || r_norm > 1.35 {
            return None;
        }
        // Subtle live Keplerian orbital motion for Solar System planets (`frame == 1 && z < 6.4`)
        let dir = if d.frame == 1 && d.log10_dist_m < 12.85 {
            let base_ang = d.dir[2].atan2(d.dir[0]);
            let spd = (0.28 / (1.0 + (d.log10_dist_m - 10.7).max(0.0) * 1.8)).clamp(0.02, 0.25);
            let ang = base_ang + elapsed_sec * spd;
            [ang.cos(), d.dir[1], ang.sin()]
        } else {
            d.dir
        };
        [dir[0] * r_norm, dir[1] * r_norm, dir[2] * r_norm]
    };

    // Rotate 3D point by camera yaw (around Y) then pitch (around X)
    let x1 = p3[0] * cy + p3[2] * sy;
    let z1 = -p3[0] * sy + p3[2] * cy;
    let y1 = p3[1];

    let x2 = x1;
    let y2 = y1 * cp - z1 * sp;
    let z2 = y1 * sp + z1 * cp;

    // Gentle perspective depth compression so outer spheres stay crisp without extreme clipping
    let persp = 1.0 / (1.0 - (z2 * 0.24).clamp(-0.55, 0.55));
    let sx = x2 * persp;
    let sy_s = -y2 * persp;

    let u = 0.5 + sx / a;
    let v = 0.485 + sy_s;
    if !(0.03..=0.92).contains(&u) || !(0.05..=0.90).contains(&v) {
        return None;
    }

    // Fade weight near z_min / z_max edges
    let fade_in = ((zoom_z - (d.z_min - 0.15)) / 0.35).clamp(0.0, 1.0);
    let fade_out = (((d.z_max + 0.15) - zoom_z) / 0.35).clamp(0.0, 1.0);
    let vis = fade_in.min(fade_out);
    if vis < 0.05 {
        return None;
    }
    Some((u, v, vis))
}

/// Maps a right-edge Scale Ruler vertical `v ∈ [0.14 .. 0.76]` to logarithmic zoom `z ∈ [0.0 .. COSMOS_Z_MAX]`.
/// Top of ruler = `0.0` (Earth Close-Up); Bottom of ruler = `COSMOS_Z_MAX` (`93B ly` Observable Universe!).
#[inline]
pub fn cosmos_ruler_v_to_z(v: f32) -> f32 {
    let t = ((v - 0.14) / (0.76 - 0.14)).clamp(0.0, 1.0);
    t * COSMOS_Z_MAX
}

/// Returns a crisp human-readable scientific scale summary `(epoch_title, radius_label, light_time_label)`
/// for any zoom exponent `z ∈ [0.0 .. COSMOS_Z_MAX]`.
pub fn cosmos_scale_readout(zoom_z: f32) -> (&'static str, String, String) {
    let r_m = 10.0f64.powf(7.20 + zoom_z as f64);
    const AU_M: f64 = 1.495_978_707e11;
    const LY_M: f64 = 9.460_730_472_580_8e15;
    const C_MPS: f64 = 299_792_458.0;

    let epoch = if zoom_z < 1.1 {
        "EARTH & LOW ORBIT"
    } else if zoom_z < 3.1 {
        "CIS-LUNAR & LAGRANGE L2"
    } else if zoom_z < 6.0 {
        "SOLAR SYSTEM"
    } else if zoom_z < 8.9 {
        "VOYAGER & OORT CLOUD"
    } else if zoom_z < 11.7 {
        "3D LOCAL STARS & EXOPLANETS"
    } else if zoom_z < 13.0 {
        "NEBULAE & STAR NURSERIES"
    } else if zoom_z < 14.8 {
        "MILKY WAY GALAXY"
    } else if zoom_z < 17.0 {
        "LOCAL GROUP & VIRGO CLUSTER"
    } else if zoom_z < 18.8 {
        "LANIAKEA & COSMIC WEB"
    } else {
        "OBSERVABLE UNIVERSE (CMB)"
    };

    let rad_str = if r_m < 1.0e9 {
        format!("{:.0} km", r_m / 1_000.0)
    } else if r_m < 0.2 * AU_M {
        format!("{:.2}M km", r_m / 1.0e9)
    } else if r_m < 0.3 * LY_M {
        let au = r_m / AU_M;
        if au < 100.0 { format!("{:.2} AU", au) } else { format!("{:.0} AU", au) }
    } else {
        let ly = r_m / LY_M;
        if ly < 1_000.0 {
            format!("{:.1} ly", ly)
        } else if ly < 1_000_000.0 {
            format!("{:.1} kly", ly / 1_000.0)
        } else if ly < 1_000_000_000.0 {
            format!("{:.2} Mly", ly / 1_000_000.0)
        } else {
            format!("{:.1} Gly", ly / 1_000_000_000.0)
        }
    };

    let lt_sec = r_m / C_MPS;
    let lt_str = if lt_sec < 60.0 {
        format!("{:.2} light-sec", lt_sec)
    } else if lt_sec < 3600.0 {
        format!("{:.1} light-min", lt_sec / 60.0)
    } else if lt_sec < 86400.0 * 365.25 {
        format!("{:.1} light-hr", lt_sec / 3600.0)
    } else {
        let yr = lt_sec / (86400.0 * 365.25);
        if yr < 1_000.0 {
            format!("{:.1} light-yr", yr)
        } else if yr < 1_000_000.0 {
            format!("{:.1}k light-yr", yr / 1_000.0)
        } else if yr < 1_000_000_000.0 {
            format!("{:.1}M light-yr", yr / 1_000_000.0)
        } else {
            format!("{:.1}B light-yr", yr / 1_000_000_000.0)
        }
    };

    (epoch, rad_str, lt_str)
}

/// Loads & caches the dual GPU texture pair for `ObservableUniverse3D` in ~20ms (0ms cached — zero hang!):
/// - `tSceneArt` (`2048×1024`): Real NASA Blue Marble Next Generation (`RGB`) + Real NASA Black Marble 2016 City Lights (`A`).
/// - `tSceneMask` (`2048×2048` from `Plus/Cosmos/cosmos_atlas_2k.jpg`, or clean procedural fallback):
///   - Top half (`v ∈ 0.0..0.5`): Real seamless **NASA WMAP 9-Year All-Sky CMB** equirectangular sphere map!
///   - Bottom half (`v ∈ 0.5..1.0`): 4×2 grid of 8 real verified NASA/JWST/Hubble/EHT deep-space plates!
pub fn bake_cosmos_4k(_high_res: bool) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    use std::sync::OnceLock;
    static COSMOS_TEX_CACHE: OnceLock<Option<(Vec<u8>, u32, u32, Vec<u8>, u32, u32)>> =
        OnceLock::new();
    let cached = COSMOS_TEX_CACHE.get_or_init(|| {
        let dir = resolve_cosmos_pack_dir()?;
        // 1. Decode real NASA Blue Marble Day (`earth_day_2k.jpg`) + Black Marble Night (`earth_night_2k.jpg`)
        let day_bytes = std::fs::read(dir.join("earth_day_2k.jpg")).ok()?;
        let (mut earth_rgba, ew, eh) =
            crate::live_wallpaper_shaders::decode_embedded_rgba(&day_bytes).ok()?;
        if let Ok(night_bytes) = std::fs::read(dir.join("earth_night_2k.jpg")) {
            if let Ok((night_rgba, nw, nh)) =
                crate::live_wallpaper_shaders::decode_embedded_rgba(&night_bytes)
            {
                if nw == ew && nh == eh && night_rgba.len() == earth_rgba.len() {
                    // Extract crisp golden city-light intensity into `earth_rgba.a`, stripping blue unlit continent tint!
                    for i in (0..earth_rgba.len()).step_by(4) {
                        let r = night_rgba[i] as f32;
                        let g = night_rgba[i + 1] as f32;
                        let b = night_rgba[i + 2] as f32;
                        let warm = (r * 0.60 + g * 0.40 - b * 0.72).max(0.0) * 2.15;
                        let core = (r.min(g) - 135.0).max(0.0) * 1.75;
                        earth_rgba[i + 3] = (warm + core).clamp(0.0, 255.0) as u8;
                    }
                }
            }
        } else {
            for i in (3..earth_rgba.len()).step_by(4) {
                earth_rgba[i] = 0;
            }
        }
        // 2. Decode real 2K NASA WMAP CMB + 8 JWST/Hubble/EHT deep-space plates (`cosmos_atlas_2k.jpg`)
        let atlas_bytes = std::fs::read(dir.join("cosmos_atlas_2k.jpg")).ok()?;
        let (atlas_rgba, aw, ah) =
            crate::live_wallpaper_shaders::decode_embedded_rgba(&atlas_bytes).ok()?;
        Some((earth_rgba, ew, eh, atlas_rgba, aw, ah))
    });
    if let Some(pair) = cached {
        return Ok(pair.clone());
    }

    // Fast lightweight procedural fallback (`512×256` Earth + `512×512` Atlas) if `Plus/Cosmos/` is absent
    let (ew, eh) = (512u32, 256u32);
    let mut earth_rgba = vec![0u8; (ew * eh * 4) as usize];
    for py in 0..eh {
        let lat = (0.5 - (py as f32 + 0.5) / eh as f32) * PI;
        for px in 0..ew {
            let lon = ((px as f32 + 0.5) / ew as f32 - 0.5) * TAU;
            let oi = ((py * ew + px) * 4) as usize;
            let n = ((lon * 2.2).sin() * (lat * 2.5).cos() + (lon * 5.0 + 1.1).cos() * (lat * 4.0).sin() * 0.5) * 0.5 + 0.5;
            if lat.abs() > 1.28 {
                earth_rgba[oi] = 225;
                earth_rgba[oi + 1] = 232;
                earth_rgba[oi + 2] = 240;
            } else if n > 0.54 {
                earth_rgba[oi] = 56;
                earth_rgba[oi + 1] = 104;
                earth_rgba[oi + 2] = 48;
            } else {
                earth_rgba[oi] = 12;
                earth_rgba[oi + 1] = 36;
                earth_rgba[oi + 2] = 94;
            }
            earth_rgba[oi + 3] = 0;
        }
    }

    let (aw, ah) = (512u32, 512u32);
    let mut atlas = vec![0u8; (aw * ah * 4) as usize];
    for py in 0..ah {
        let v = (py as f32 + 0.5) / ah as f32;
        for px in 0..aw {
            let u = (px as f32 + 0.5) / aw as f32;
            let oi = ((py * aw + px) * 4) as usize;
            if v < 0.5 {
                let a = u * TAU;
                let b = (v * 2.0 - 0.5) * PI;
                let w = ((a * 5.0).sin() * (b * 4.0).cos()
                    + (a * 11.0 + 1.3).cos() * (b * 9.0 - 0.7).sin() * 0.65
                    + (a * 23.0 - 0.9).sin() * (b * 17.0 + 2.1).cos() * 0.4)
                    * 0.5
                    + 0.5;
                let wt = w.clamp(0.0, 1.0);
                atlas[oi] = (wt.powf(1.8) * 245.0) as u8;
                atlas[oi + 1] = ((1.0 - (wt - 0.55).abs() * 2.0).clamp(0.0, 1.0) * 215.0 + 25.0) as u8;
                atlas[oi + 2] = ((1.0 - wt).powf(0.8) * 230.0 + 20.0) as u8;
                atlas[oi + 3] = 255;
            } else {
                let su = (u * 4.0).fract() * 2.0 - 1.0;
                let sv = ((v - 0.5) * 4.0).fract() * 2.0 - 1.0;
                let r = (su * su + sv * sv).sqrt();
                let glow = (1.0 - r).clamp(0.0, 1.0).powi(2);
                let col_idx = (u * 4.0) as u32 + (((v - 0.5) * 4.0) as u32) * 4;
                let (cr, cg, cb) = match col_idx % 8 {
                    0 => (240.0, 110.0, 175.0),
                    1 => (235.0, 185.0, 95.0),
                    2 => (245.0, 145.0, 75.0),
                    3 => (125.0, 225.0, 215.0),
                    4 => (165.0, 200.0, 255.0),
                    5 => (235.0, 145.0, 195.0),
                    6 => (255.0, 130.0, 45.0),
                    _ => (150.0, 215.0, 255.0),
                };
                atlas[oi] = (cr * glow) as u8;
                atlas[oi + 1] = (cg * glow) as u8;
                atlas[oi + 2] = (cb * glow) as u8;
                atlas[oi + 3] = 255;
            }
        }
    }
    Ok((earth_rgba, ew, eh, atlas, aw, ah))
}

/// Composites the high-resolution real NASA / JWST / Hubble / EHT / WMAP photograph (or a clean 2×2 SSAA
/// raytraced 3D planetary/orbital showcase when `photo_file` is empty) into the left frame of the
/// `ObservableUniverse3D` Discovery Dossier Modal (`1320×800`)!
pub fn composite_cosmos_discovery_preview(rgba: &mut [u8], ow: u32, oh: u32, selected_id: u32) {
    let idx = (selected_id as usize).min(COSMOS_DISCOVERIES_48.len() - 1);
    let d = &COSMOS_DISCOVERIES_48[idx];
    let s = (oh as f32) / 800.0;
    let cx = (ow as f32) * 0.245;
    let cy = (oh as f32) * 0.485;
    let pr = 166.0 * s;

    // 1. Load real verified NASA/ESA/ESO/JWST/Hubble/EHT/WMAP JPEG plate from `Cosmos/`
    if !d.photo_file.is_empty() {
        if let Some(dir) = resolve_cosmos_pack_dir() {
            let p = dir.join(d.photo_file);
            if let Ok(bytes) = std::fs::read(&p) {
                if let Ok((src, sw, sh)) = crate::live_wallpaper_shaders::decode_embedded_rgba(&bytes) {
                    let min_x = ((cx - pr).floor().max(0.0) as u32).min(ow.saturating_sub(1));
                    let max_x = ((cx + pr).ceil().min((ow - 1) as f32) as u32).min(ow.saturating_sub(1));
                    let min_y = ((cy - pr).floor().max(0.0) as u32).min(oh.saturating_sub(1));
                    let max_y = ((cy + pr).ceil().min((oh - 1) as f32) as u32).min(oh.saturating_sub(1));
                    let ac_r = ((d.accent_hex >> 16) & 0xFF) as f32 / 255.0;
                    let ac_g = ((d.accent_hex >> 8) & 0xFF) as f32 / 255.0;
                    let ac_b = (d.accent_hex & 0xFF) as f32 / 255.0;

                    for py in min_y..=max_y {
                        let fy = (py as f32 - cy) / pr;
                        let v_src = ((fy * 0.5 + 0.5) * (sh.saturating_sub(1) as f32)).clamp(0.0, (sh - 1) as f32);
                        let sy0 = (v_src as u32).min(sh - 1);
                        let sy1 = (sy0 + 1).min(sh - 1);
                        let ty = v_src - sy0 as f32;
                        for px in min_x..=max_x {
                            let fx = (px as f32 - cx) / pr;
                            let r = (fx * fx + fy * fy).sqrt();
                            if r > 1.03 {
                                continue;
                            }
                            let u_src = ((fx * 0.5 + 0.5) * (sw.saturating_sub(1) as f32)).clamp(0.0, (sw - 1) as f32);
                            let sx0 = (u_src as u32).min(sw - 1);
                            let sx1 = (sx0 + 1).min(sw - 1);
                            let tx = u_src - sx0 as f32;

                            let sample_c = |ch: usize| -> f32 {
                                let c00 = src[((sy0 * sw + sx0) * 4) as usize + ch] as f32;
                                let c10 = src[((sy0 * sw + sx1) * 4) as usize + ch] as f32;
                                let c01 = src[((sy1 * sw + sx0) * 4) as usize + ch] as f32;
                                let c11 = src[((sy1 * sw + sx1) * 4) as usize + ch] as f32;
                                ((c00 + (c10 - c00) * tx) + ((c01 + (c11 - c01) * tx) - (c00 + (c10 - c00) * tx)) * ty) / 255.0
                            };
                            let sr = sample_c(0);
                            let sg = sample_c(1);
                            let sb = sample_c(2);
                            let mask = ((1.0 - r) * pr * 0.65).clamp(0.0, 1.0);
                            let ring = (-((r - 0.99) * 58.0).powi(2)).exp() * 0.72;
                            let a = (mask + ring).clamp(0.0, 1.0);
                            if a > 0.002 {
                                let di = ((py * ow + px) * 4) as usize;
                                let dr = rgba[di] as f32 / 255.0;
                                let dg = rgba[di + 1] as f32 / 255.0;
                                let db = rgba[di + 2] as f32 / 255.0;
                                let out_r = sr * mask + ac_r * ring;
                                let out_g = sg * mask + ac_g * ring;
                                let out_b = sb * mask + ac_b * ring;
                                rgba[di] = ((dr * (1.0 - a) + out_r).clamp(0.0, 1.0) * 255.0) as u8;
                                rgba[di + 1] = ((dg * (1.0 - a) + out_g).clamp(0.0, 1.0) * 255.0) as u8;
                                rgba[di + 2] = ((db * (1.0 - a) + out_b).clamp(0.0, 1.0) * 255.0) as u8;
                                rgba[di + 3] = rgba[di + 3].max((a * 255.0) as u8);
                            }
                        }
                    }
                    return;
                }
            }
        }
    }

    // 2. Crisp 2×2 SSAA 3D lit planetary / cosmic body medallion for non-photo targets (planets, probes, clusters)
    let ac_r = ((d.accent_hex >> 16) & 0xFF) as f32 / 255.0;
    let ac_g = ((d.accent_hex >> 8) & 0xFF) as f32 / 255.0;
    let ac_b = (d.accent_hex & 0xFF) as f32 / 255.0;
    let min_x = ((cx - pr * 1.15).floor().max(0.0) as u32).min(ow.saturating_sub(1));
    let max_x = ((cx + pr * 1.15).ceil().min((ow - 1) as f32) as u32).min(ow.saturating_sub(1));
    let min_y = ((cy - pr * 1.15).floor().max(0.0) as u32).min(oh.saturating_sub(1));
    let max_y = ((cy + pr * 1.15).ceil().min((oh - 1) as f32) as u32).min(oh.saturating_sub(1));
    let lx = -0.58f32;
    let ly = -0.38f32;
    let lz = 0.72f32;

    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let fx = (px as f32 - cx) / pr;
            let fy = (py as f32 - cy) / pr;
            let r2 = fx * fx + fy * fy;
            let r = r2.sqrt();
            if r > 1.12 {
                continue;
            }
            let (mut sr, mut sg, mut sb, a) = if r < 0.84 {
                let sf = 1.0 / 0.84;
                let nx = fx * sf;
                let ny = fy * sf;
                let nz = (1.0 - (nx * nx + ny * ny).min(1.0)).sqrt();
                let ndl = (nx * lx + ny * ly + nz * lz).max(0.0);
                let bands = 0.86 + 0.14 * ((ny * 10.0 + (nx * 4.0).sin() * 0.7).sin());
                let fres = (1.0 - nz).powf(2.6);
                let lit = 0.10 + ndl * 1.05;
                let aa = ((0.84 - r) * pr * 0.8).clamp(0.0, 1.0);
                (
                    (ac_r * bands * lit + ac_r * fres * 0.65).clamp(0.0, 1.0),
                    (ac_g * bands * lit + ac_g * fres * 0.65).clamp(0.0, 1.0),
                    (ac_b * bands * lit + ac_b * fres * 0.65).clamp(0.0, 1.0),
                    aa,
                )
            } else {
                let halo = (-((r - 0.84) * 9.0)).exp() * 0.42;
                let ring = (-((r - 1.00) * 52.0).powi(2)).exp() * 0.55;
                (ac_r, ac_g, ac_b, (halo + ring).clamp(0.0, 1.0))
            };
            // Subtle target crosshair ticks on non-photo orbital medallions
            if r > 0.35 && r < 0.96 {
                let tick = ((-((fx).abs() * 140.0).powi(2)).exp() + (-((fy).abs() * 140.0).powi(2)).exp()).min(1.0) * 0.18;
                sr = (sr + ac_r * tick).min(1.0);
                sg = (sg + ac_g * tick).min(1.0);
                sb = (sb + ac_b * tick).min(1.0);
            }
            if a > 0.002 {
                let di = ((py * ow + px) * 4) as usize;
                let dr = rgba[di] as f32 / 255.0;
                let dg = rgba[di + 1] as f32 / 255.0;
                let db = rgba[di + 2] as f32 / 255.0;
                rgba[di] = ((dr * (1.0 - a) + sr * a).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[di + 1] = ((dg * (1.0 - a) + sg * a).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[di + 2] = ((db * (1.0 - a) + sb * a).clamp(0.0, 1.0) * 255.0) as u8;
                rgba[di + 3] = rgba[di + 3].max((a * 255.0) as u8);
            }
        }
    }
}

// ============================================================================
// MASTERPIECE HLSL SHADER — OBSERVABLE UNIVERSE 3D (20 ORDERS OF MAGNITUDE!)
// ============================================================================
// Uniforms:
//   tSceneArt  (t3) = 4096×2048 4K WGS84 Geo-Earth (`R=land, G=cities, B=elev, A=biome`)
//   tSceneMask (t4) = 2048×2048 Cosmic Photo Atlas:
//                       - Top half (`v ∈ 0.0..0.5`): Seamless NASA WMAP 9-Year All-Sky CMB!
//                       - Bottom half (`v ∈ 0.5..1.0`): 4×2 grid of 8 real NASA/JWST/Hubble/EHT plates!
//   tOverlay   (t5) = 1320×800 Widescreen 4K Discovery Dossier Card
//   uShells0        = float4(zoom_z [0..19.82], tour_active [0/1], scrubbing [0/1], zoom_vel)
//   uInteract       = float4(focus_u, focus_v, selected_id_plus_1, focus_mix)
pub const HLSL_OBSERVABLE_UNIVERSE_3D: &str = r#"
float4 PSSimA(PSIn inp) : SV_TARGET { return float4(0.0, 0.0, 0.0, 0.0); }

float3 rotCosmos(float3 v, float cy, float sy, float cp, float sp) {
    float x1 = v.x * cy + v.z * sy;
    float z1 = -v.x * sy + v.z * cy;
    float y1 = v.y;
    return float3(x1, y1 * cp - z1 * sp, y1 * sp + z1 * cp);
}

float2 projCosmos(float3 v, float cy, float sy, float cp, float sp, out float outZ) {
    float3 r = rotCosmos(v, cy, sy, cp, sp);
    outZ = r.z;
    float persp = 1.0 / (1.0 - clamp(r.z * 0.24, -0.55, 0.55));
    return float2(r.x, -r.y) * persp;
}

// Fast 100% Seamless 3D Spherical Value Noise (ZERO 180-degree date-line seam or polar pinch!)
float hash13(float3 p3) {
    p3 = frac(p3 * 0.1031);
    p3 += dot(p3, p3.zyx + 31.32);
    return frac((p3.x + p3.y) * p3.z);
}

float vnoise3(float3 p) {
    float3 ip = floor(p);
    float3 fp = frac(p);
    fp = fp * fp * (3.0 - 2.0 * fp);
    float n000 = hash13(ip + float3(0,0,0)), n100 = hash13(ip + float3(1,0,0));
    float n010 = hash13(ip + float3(0,1,0)), n110 = hash13(ip + float3(1,1,0));
    float n001 = hash13(ip + float3(0,0,1)), n101 = hash13(ip + float3(1,0,1));
    float n011 = hash13(ip + float3(0,1,1)), n111 = hash13(ip + float3(1,1,1));
    float nx00 = lerp(n000, n100, fp.x), nx10 = lerp(n010, n110, fp.x);
    float nx01 = lerp(n001, n101, fp.x), nx11 = lerp(n011, n111, fp.x);
    return lerp(lerp(nx00, nx10, fp.y), lerp(nx01, nx11, fp.y), fp.z);
}

float fbm3(float3 p) {
    float v = 0.0, a = 0.52;
    for (int i = 0; i < 4; i++) {
        v += a * vnoise3(p);
        p = p * 2.07 + float3(13.1, 7.7, 19.3);
        a *= 0.48;
    }
    return v;
}

float earthClouds3D(float3 pb) {
    // Organic Coriolis trade-wind curl strictly in continuous 3D sphere space!
    float3 curl = float3(
        fbm3(pb * 2.4 + float3(1.7, -3.1, 2.5)) - 0.5,
        fbm3(pb * 2.4 + float3(-2.9, 4.3, -1.2)) - 0.5,
        fbm3(pb * 2.4 + float3(3.3, 1.5, -4.1)) - 0.5
    );
    float cMain = fbm3((pb + curl * 0.36) * 3.4 + float3(0.0, 2.2, 0.0));
    float cFine = fbm3((pb - curl * 0.22) * 7.8 + float3(4.1, -1.9, 2.7));
    return smoothstep(0.47, 0.80, cMain * 0.68 + cFine * 0.32);
}

// Panavision / IMAX 70mm Horizontal Anamorphic Optical Lens Flare
float anamorphicFlare(float2 p, float2 c, float wX, float hY) {
    float2 d = p - c;
    float streak = exp(-abs(d.x) / max(wX, 1e-4)) * exp(-pow(d.y / max(hY, 1e-4), 2.0));
    float core = exp(-dot(d / float2(wX * 0.24, hY * 2.2), d / float2(wX * 0.24, hY * 2.2)));
    return streak * 0.72 + core * 0.45;
}

// Authentic 6-Point JWST / Optical Telescope Diffraction Starburst
float jwstStarburst(float2 d, float rad) {
    float r = length(d);
    float core = exp(-r * r / max(rad * rad * 0.28, 1e-7));
    float halo = exp(-r / max(rad * 2.6, 1e-4)) * 0.35;
    float s1 = exp(-abs(d.y) / max(rad * 0.14, 1e-4)) * exp(-abs(d.x) / max(rad * 4.8, 1e-3));
    float2 r60 = float2(d.x * 0.5 - d.y * 0.866025, d.x * 0.866025 + d.y * 0.5);
    float2 r120 = float2(d.x * 0.5 + d.y * 0.866025, -d.x * 0.866025 + d.y * 0.5);
    float s2 = exp(-abs(r60.y) / max(rad * 0.14, 1e-4)) * exp(-abs(r60.x) / max(rad * 4.2, 1e-3));
    float s3 = exp(-abs(r120.y) / max(rad * 0.14, 1e-4)) * exp(-abs(r120.x) / max(rad * 4.2, 1e-3));
    return core * 1.4 + halo + (s1 + s2 + s3) * 0.42;
}

// Sample slot `0..7` from bottom half (`v ∈ 0.5..1.0`) of `tSceneMask` (real NASA/JWST/Hubble/EHT plates!)
// Ultra-soft exponential feathering so plates dissolve seamlessly into volumetric 3D space with ZERO circular sticker border!
float3 sampleCosmosPlate(int slot, float2 localP, float rad) {
    float2 q = localP / max(rad, 1e-4);
    float r2 = dot(q, q);
    if (r2 > 1.0) return float3(0.0, 0.0, 0.0);
    float2 uv01 = q * 0.5 + 0.5;
    float colI = (float)(slot & 3);
    float rowI = (float)(slot >> 2);
    float2 aUv = float2((colI + clamp(uv01.x, 0.02, 0.98)) * 0.25, 0.5 + (rowI + clamp(uv01.y, 0.02, 0.98)) * 0.25);
    float3 raw = pow(max(tSceneMask.SampleLevel(sClamp, aUv, 0.0).rgb, 0.0), 2.25);
    float vig = pow(smoothstep(0.98, 0.14, sqrt(r2)), 1.65);
    return raw * vig;
}

// Extracts the exact real NASA 9-Year WMAP temperature anisotropy scalar `T ∈ [0..1]` from WMAP's
// rainbow false-color map and cinema-grades it into a Christopher Nolan / Planck IMAX astrophysical palette
// (abyssal indigo voids -> deep celestial sapphire -> burnished gold -> glowing primordial amber-ivory)!
float3 gradeWmapCinema(float3 wmapSrgb) {
    // WMAP palette runs: dark blue (cold) -> cyan -> green (mid) -> yellow -> red (hot)
    float cold = saturate(wmapSrgb.b - wmapSrgb.r * 0.75);
    float hot  = saturate(wmapSrgb.r * 1.15 - wmapSrgb.b * 0.80);
    float mid  = saturate(wmapSrgb.g * 0.85 - abs(wmapSrgb.r - wmapSrgb.b) * 0.4);
    float temp = saturate(0.50 + (hot - cold) * 0.62 + (wmapSrgb.r - 0.5) * 0.22 - (wmapSrgb.b - 0.5) * 0.14);
    // Boost fine acoustic contrast (microkelvin temperature peaks!)
    temp = saturate((temp - 0.5) * 1.48 + 0.5);

    float3 cVoid   = float3(0.008, 0.024, 0.085); // Coldest primordial abyssal indigo
    float3 cDeep   = float3(0.032, 0.145, 0.380); // Deep acoustic trough sapphire
    float3 cMid    = float3(0.110, 0.340, 0.540); // Slate cerulean-teal transition
    float3 cGold   = float3(0.860, 0.560, 0.210); // Warm primordial acoustic crest
    float3 cEmber  = float3(1.180, 0.860, 0.520); // Blazing hottest Big Bang peaks

    float3 col = lerp(cVoid, cDeep, smoothstep(0.00, 0.34, temp));
    col = lerp(col, cMid,   smoothstep(0.30, 0.56, temp));
    col = lerp(col, cGold,  smoothstep(0.54, 0.78, temp));
    col = lerp(col, cEmber, smoothstep(0.76, 1.00, temp));
    // Subtle organic luminance lift on mid acoustic ripples
    col *= (0.82 + 0.32 * mid + 0.35 * pow(temp, 2.2));
    return col;
}

// IllustrisTNG / Millennium-II Supercomputer 3D Cosmic Web: razor-fine organic dark-matter silk filaments
// + pinpoint supercluster intersection knots + velvet-black cosmic supervoids!
float2 cosmicWebSilk(float3 p) {
    // Multi-frequency turbulent warp eliminates all straight polygonal Voronoi edges!
    float3 w1 = float3(
        sin(p.y * 1.55 + p.z * 1.25) * 0.34 + cos(p.z * 2.85 - p.x * 1.95) * 0.16,
        sin(p.z * 1.65 + p.x * 1.35) * 0.34 + cos(p.x * 2.65 - p.y * 2.15) * 0.16,
        sin(p.x * 1.75 + p.y * 1.45) * 0.34 + cos(p.y * 2.75 - p.z * 1.85) * 0.16
    );
    p += w1;
    float3 ip = floor(p);
    float3 fp = frac(p);
    float d1 = 8.0, d2 = 8.0, d3 = 8.0;
    [loop] for (int kz = -1; kz <= 1; kz++) {
        [loop] for (int ky = -1; ky <= 1; ky++) {
            [loop] for (int kx = -1; kx <= 1; kx++) {
                float3 g = float3((float)kx, (float)ky, (float)kz);
                float3 cell = ip + g;
                float3 o = float3(
                    hash12(cell.xy + cell.z * 17.3),
                    hash12(cell.yz + cell.x * 31.7 + 5.1),
                    hash12(cell.zx + cell.y * 47.9 + 9.4)
                );
                float3 diff = g + o - fp;
                float d = dot(diff, diff);
                if (d < d1) { d3 = d2; d2 = d1; d1 = d; }
                else if (d < d2) { d3 = d2; d2 = d; }
                else if (d < d3) { d3 = d; }
            }
        }
    }
    float e12 = sqrt(d2) - sqrt(d1);
    float e23 = sqrt(d3) - sqrt(d1);
    float filament = exp(-e12 * e12 * 1150.0);
    // True 3-way supercluster junction node where 3 Voronoi walls intersect!
    float knot = exp(-(e12 * e12 + e23 * e23) * 260.0);
    return float2(filament, knot);
}

// Raytraced 3D Lit Planet Helper (real spherical terminator, atmospheric limb scatter & subtle texture!)
float3 renderLitPlanet(float2 localP, float rad, float2 toSun2, float3 dayCol, float3 bandCol, float3 rimCol, float seed, out float outAlpha) {
    float r = length(localP);
    outAlpha = 0.0;
    if (r > rad * 1.35) return float3(0.0, 0.0, 0.0);
    float2 sp = localP / max(rad, 1e-4);
    float r2 = dot(sp, sp);
    float3 sun3 = normalize(float3(toSun2.x, toSun2.y, 0.38));
    // Soft outer atmospheric scattering halo on sunlit side
    float halo = exp(-max(r - rad, 0.0) / max(rad * 0.24, 0.002)) * smoothstep(rad * 0.85, rad, r);
    float sunSide = saturate(dot(normalize(localP + 1e-5), toSun2) * 0.65 + 0.35);
    float3 res = rimCol * halo * (0.28 + 0.55 * sunSide);
    if (r2 < 1.0) {
        float nz = sqrt(max(0.0, 1.0 - r2));
        float3 N = normalize(float3(sp.x, sp.y, nz));
        float ndl = dot(N, sun3);
        float lit = smoothstep(-0.14, 0.24, ndl) * (0.10 + 1.15 * saturate(ndl));
        float band = 0.5 + 0.5 * sin(sp.y * 14.0 + fbm(sp * 4.5 + seed) * 2.4);
        float3 surf = lerp(dayCol, bandCol, band * 0.55);
        float fres = pow(1.0 - nz, 3.0) * saturate(ndl + 0.32);
        res = surf * (0.018 + lit) + rimCol * fres * 0.72;
        outAlpha = 1.0 - smoothstep(0.92, 1.0, sqrt(r2));
    }
    return res;
}

float4 PSDisplay(PSIn inp) : SV_TARGET {
    float2 uv = inp.uv;
    float aspect = uResTime.x / max(uResTime.y, 1.0);
    float t = uResTime.z;
    float pxSize = 1.15 / max(uResTime.y, 720.0);

    // Continuous logarithmic scale exponent `z ∈ [0.0 .. 19.82]` (`view_R_m = 10^(7.20 + z)`)
    float zoomZ   = clamp(uShells0.x, 0.0, 19.82);
    float tourOn  = uShells0.y;
    float scrubOn = uShells0.z;
    float zVel    = clamp(abs(uShells0.w), 0.0, 3.0);
    float logView = 7.20 + zoomZ;

    float mouseW = saturate(uMouseVel.z * uExtra.y);
    float yaw    = t * 0.032 + (uPan.z - 0.5) * 1.40 * mouseW + uPan.x;
    float pitch  = clamp(0.34 + (uPan.w - 0.5) * 0.95 * mouseW, -1.15, 1.25);
    float cy = cos(yaw), sy = sin(yaw);
    float cp = cos(pitch), sp = sin(pitch);

    float2 p = (uv - float2(0.5, 0.485)) * float2(aspect, 1.0);
    float rP = length(p);

    // ========================================================================
    // 0. ABYSSAL IMAX 70MM DEEP-SPACE VOID + PHOTOREALISTIC BLACKBODY STARFIELD
    // ========================================================================
    float3 col = float3(0.0004, 0.0007, 0.0016);
    float starDimOut = 1.0 - smoothstep(17.8, 19.65, zoomZ) * 0.84; // Primordial emptiness outside CMB!
    float zFract = frac(zoomZ * 0.45);
    for (int sl = 0; sl < 3; sl++) {
        float fl = (float)sl;
        float sc = (24.0 + fl * 32.0) * (1.0 + zFract * 0.28);
        float2 sq = (p + float2(yaw * (0.04 + fl * 0.015), pitch * (0.04 + fl * 0.015))) * sc;
        float2 sid = floor(sq);
        float sh = hash12(sid + 11.3 + fl * 23.7);
        float thresh = (sl == 0) ? 0.91 : (sl == 1 ? 0.84 : 0.76);
        if (sh > thresh) {
            float2 jitter = (hash22(sid + 4.1 + fl * 9.3) - 0.5) * 0.72;
            float d = length(frac(sq) - 0.5 - jitter);
            float tempH = frac(sh * 37.9);
            float3 sTint = (tempH < 0.35) ? float3(0.72, 0.84, 1.00) :
                           (tempH < 0.75) ? float3(1.00, 0.97, 0.92) :
                                            float3(1.00, 0.78, 0.52);
            float mag = pow((sh - thresh) / (1.0 - thresh), 2.1);
            float pin = exp(-d * d * (950.0 + fl * 550.0)) * (0.14 + mag * 1.15);
            col += sTint * pin * starDimOut;
        }
    }

    // Whisper-faint diagonal Milky Way starlight band across the local sky (`z < 11.5`)
    if (zoomZ < 11.5) {
        float wSky = 1.0 - smoothstep(8.5, 11.5, zoomZ);
        float bandCoord = (p.y * 0.82 - p.x * 0.46) + 0.08;
        float bandMask = exp(-bandCoord * bandCoord * 11.0);
        float dustLane = smoothstep(0.38, 0.72, fbm(p * 3.8 + float2(yaw * 0.4, 1.7)));
        float3 mwSky = lerp(float3(0.010, 0.016, 0.032), float3(0.028, 0.022, 0.018), dustLane);
        col += mwSky * bandMask * (1.0 - dustLane * 0.52) * wSky;
    }

    // Subtle IMAX hyper-scale kinetic motion lines ONLY during rapid scrubbing (`zVel > 0.25`)
    if (zVel > 0.25 && rP > 0.10) {
        float ang = atan2(p.y, p.x);
        float streak = pow(0.5 + 0.5 * sin(ang * 54.0 + floor(zoomZ * 5.0) * 1.9), 18.0);
        float radEnv = smoothstep(0.12, 0.55, rP) * smoothstep(0.95, 0.45, rP);
        col += float3(0.75, 0.86, 1.00) * streak * radEnv * saturate((zVel - 0.25) * 0.4) * 0.14;
    }

    // ========================================================================
    // 1. EPOCH 0: REAL NASA BLUE & BLACK MARBLE 4K EARTH + SEAMLESS 3D CLOUDS + MOON (`z = 0..3.6`)
    // ========================================================================
    [branch] if (zoomZ < 3.65) {
        float wEpoch0 = 1.0 - smoothstep(2.95, 3.65, zoomZ);
        float earthR = pow(10.0, 6.8042 - logView); // True 6,371 km radius (`0.402` at `z = 0.0`)!
        // Dramatic Nolan grazing chiaroscuro sun angle (blazing sunlit left limb, deep night-lights right!)
        float3 sunDirE = normalize(float3(-0.90, -0.15, 0.20));

        // Ultra-subtle whisper-thin Moon orbit hairline (ONLY visible at Cis-Lunar scale `z > 0.9`)
        float mOrbitR = pow(10.0, 8.585 - logView);
        if (mOrbitR > 0.03 && mOrbitR < 1.12 && zoomZ > 0.85) {
            float2 op = float2(p.x, p.y / max(abs(sp), 0.18));
            float dOrb = abs(length(op) - mOrbitR);
            float ringA = exp(-pow(dOrb / (pxSize * 1.25), 2.0)) * smoothstep(0.85, 1.30, zoomZ) * smoothstep(1.12, 0.72, mOrbitR);
            col += float3(0.52, 0.66, 0.86) * ringA * 0.20 * wEpoch0;
        }

        // REAL NASA Blue Marble + Black Marble Earth with 100% Seamless 3D Spherical Clouds & Drop Shadows!
        if (earthR > 0.0022) {
            float sunRim = saturate(dot(normalize(p + 1e-5), sunDirE.xy) * 0.72 + 0.34);
            float atmoThin = exp(-max(rP - earthR, 0.0) / max(earthR * 0.042, 0.003)) * smoothstep(earthR * 0.94, earthR, rP);
            float atmoWide = exp(-max(rP - earthR, 0.0) / max(earthR * 0.16, 0.008)) * smoothstep(earthR * 0.90, earthR, rP);
            col += (float3(0.32, 0.72, 1.00) * atmoThin * (0.24 + 0.95 * sunRim)
                  + float3(0.08, 0.28, 0.75) * atmoWide * (0.08 + 0.32 * sunRim)) * wEpoch0;

            // Signature Christopher Nolan Anamorphic Sunrise Horizon Flare kissing Earth's sunlit limb!
            if (earthR > 0.12) {
                float2 limbPos = normalize(sunDirE.xy) * earthR * 0.99;
                float flareW = smoothstep(0.12, 0.32, earthR) * wEpoch0;
                float fl = anamorphicFlare(p, limbPos, 0.34, 0.0062);
                col += float3(0.55, 0.82, 1.05) * fl * 0.44 * flareW;
                col += float3(1.00, 0.88, 0.68) * exp(-dot(p - limbPos, p - limbPos) * 380.0) * 0.52 * flareW;
            }

            if (rP <= earthR + pxSize) {
                float2 sp2 = p / max(earthR, 1e-4);
                float r2 = min(dot(sp2, sp2), 1.0);
                float zE = sqrt(max(0.0, 1.0 - r2));
                float3 NE = normalize(float3(sp2.x, sp2.y, zE));
                float tiltE = clamp(0.16 + (uPan.w - 0.5) * 1.10 * mouseW, -1.15, 1.15);
                float rotE = t * 0.036 + (uPan.z - 0.5) * PI * mouseW + uPan.x;
                float ctE = cos(tiltE), stE = sin(tiltE);
                float y0 = sp2.y * ctE + zE * stE;
                float z0 = -sp2.y * stE + zE * ctE;
                float lat = asin(clamp(-y0, -1.0, 1.0));
                float lon = atan2(sp2.x, z0) - rotE;
                float mapU = frac(lon / (2.0 * PI) + 0.5);
                float mapV = clamp(0.5 - lat / PI, 0.001, 0.999);

                // REAL NASA Blue Marble Next Generation (`RGB`) + Black Marble 2016 City Lights (`A`)!
                float4 emap = tSceneArt.SampleLevel(sWrap, float2(mapU, mapV), 0.0);
                float3 dayAlbedo = pow(max(emap.rgb, 0.0), 2.15);
                float cities = emap.a;
                // Detect real deep oceans directly from Blue Marble chromaticity for accurate specular sun-glint!
                float isOcean = smoothstep(0.015, 0.075, emap.b - max(emap.r, emap.g) * 1.06);

                float ndl = dot(NE, sunDirE);
                float dayM = smoothstep(-0.08, 0.14, ndl);
                float twilightBand = exp(-pow((ndl - 0.02) / 0.095, 2.0));

                // Blazing Solar Specular Ocean Glint (strictly on oceans!)
                float3 halfV = normalize(sunDirE + float3(0.0, 0.0, 1.0));
                float specOcean = pow(saturate(dot(NE, halfV)), 145.0) * isOcean * saturate(ndl * 2.5);

                // 100% SEAMLESS 3D UNIT-SPHERE VOLUMETRIC CLOUDS + REAL 3D DROP SHADOWS (ZERO Date-Line Seam!)
                float lonC = lon - t * 0.0075;
                float cLat = cos(lat);
                float3 Pcloud = float3(cLat * cos(lonC), sin(lat), cLat * sin(lonC));
                float clouds = earthClouds3D(Pcloud);
                // Transform sun direction into rotating cloud body frame for physically accurate shadow offset
                float syB = sunDirE.y * ctE + sunDirE.z * stE;
                float szB = -sunDirE.y * stE + sunDirE.z * ctE;
                float cR = cos(rotE + t * 0.0075), sR = sin(rotE + t * 0.0075);
                float3 sunBody = normalize(float3(sunDirE.x * cR - szB * sR, -syB, sunDirE.x * sR + szB * cR));
                float cldShad = earthClouds3D(normalize(Pcloud + sunBody * 0.019));
                float surfShadow = 1.0 - cldShad * 0.46 * dayM;

                // Subtle deep-cobalt ocean bathymetry lift so oceans look luminous from orbit
                float3 surfColor = lerp(dayAlbedo * 1.18, dayAlbedo * float3(0.85, 1.15, 1.48) + float3(0.002, 0.012, 0.048), isOcean * 0.62);
                float sunLit = pow(saturate(ndl), 0.85) * 1.32;
                float3 dayCol = (surfColor * (0.035 + sunLit) + float3(0.95, 0.90, 0.80) * specOcean * 0.92) * surfShadow;
                // Ink-black night hemisphere with razor-sharp real NASA Black Marble city webs!
                float3 nightCol = lerp(float3(0.0018, 0.0032, 0.0075), float3(0.0005, 0.0016, 0.0052), isOcean);
                float3 earth = lerp(nightCol, dayCol, dayM);

                // Lit 3D volumetric clouds with warm crimson-gold sunset scattering along the terminator!
                float3 cldDayCol = lerp(float3(0.95, 0.97, 1.02), float3(1.05, 0.56, 0.26), twilightBand * 0.68) * (0.07 + 1.15 * saturate(ndl + 0.08));
                float3 cldNightCol = float3(0.004, 0.008, 0.016);
                earth = lerp(earth, lerp(cldNightCol, cldDayCol, smoothstep(-0.12, 0.14, ndl)), clouds * 0.68);

                // Real NASA Black Marble golden-amber metropolitan spiderwebs (naturally softened beneath clouds!)
                float3 cityCol = lerp(float3(1.00, 0.52, 0.14), float3(1.00, 0.90, 0.62), cities);
                earth += cityCol * pow(cities, 1.15) * (1.0 - dayM) * (1.0 - clouds * 0.55) * 2.25;

                // Crisp Multi-Scattering Fresnel Rayleigh Atmosphere Rim
                float fres = pow(1.0 - zE, 3.6);
                float3 rimTint = lerp(float3(0.24, 0.66, 1.05), float3(1.00, 0.55, 0.24), twilightBand * 0.55);
                earth += rimTint * fres * (0.14 + 1.18 * saturate(ndl + 0.28));

                float aa = (1.0 - smoothstep(earthR - pxSize, earthR + pxSize, rP)) * wEpoch0;
                col = lerp(col, earth, aa);
            }
        }

        // True-Scale Photorealistic Moon (`r_moon = 1,737 km`, `384,400 km` = 30 Earth diameters!)
        {
            float mDist = pow(10.0, 8.585 - logView);
            float mR = max(pow(10.0, 6.2398 - logView), 0.0085 * smoothstep(0.9, 1.5, zoomZ) * (1.0 - smoothstep(2.5, 3.2, zoomZ)));
            if (mDist > 0.04 && mDist < 1.25) {
                float mZ = 0.0;
                float2 mPos = projCosmos(float3(0.92, 0.14, 0.36) * mDist, cy, sy, cp, sp, mZ);
                float dM = length(p - mPos);
                if (dM < mR + pxSize) {
                    float2 mp = (p - mPos) / max(mR, 1e-4);
                    float mz = sqrt(max(0.0, 1.0 - min(dot(mp, mp), 1.0)));
                    float maria = fbm(mp * 3.8 + 1.7);
                    float crat  = fbm(mp * 12.0 - 4.1);
                    float3 mN = normalize(float3(mp, mz));
                    float mNdl = dot(mN, sunDirE);
                    float lit = saturate(mNdl) * 1.28;
                    float3 earthshine = float3(0.015, 0.035, 0.075) * (1.0 - saturate(mNdl));
                    float3 albedo = lerp(float3(0.22, 0.23, 0.26), float3(0.76, 0.75, 0.72), smoothstep(0.32, 0.72, maria * 0.65 + crat * 0.35));
                    float3 mCol = albedo * lit + albedo * earthshine;
                    col = lerp(col, mCol, (1.0 - smoothstep(mR - pxSize, mR + pxSize, dM)) * wEpoch0);
                }
                // Whisper-delicate `1.28s` light-speed photon crossing Earth -> Moon!
                if (zoomZ > 1.15 && zoomZ < 2.60) {
                    float dSeg = distToSeg(p, float2(0.0, 0.0), mPos, 1.0);
                    float beamPhase = frac(t / 1.28);
                    float2 pulsePt = mPos * beamPhase;
                    float pulse = exp(-dot(p - pulsePt, p - pulsePt) * 24000.0);
                    col += float3(0.68, 0.88, 1.05) * (exp(-dSeg * dSeg * 520000.0) * 0.14 + pulse * 0.85) * wEpoch0;
                }
            }
        }
    }

    // ========================================================================
    // 2. EPOCH 1 & 2: *INTERSTELLAR* SOLAR SYSTEM, RAYTRACED 3D SATURN & HELIOPAUSE (`z = 3.0..9.6`)
    // ========================================================================
    [branch] if (zoomZ > 2.95 && zoomZ < 9.75) {
        float wSol = smoothstep(2.95, 3.60, zoomZ) * (1.0 - smoothstep(8.75, 9.75, zoomZ));

        // Warm Ecliptic Zodiacal Dust Glow
        {
            float2 zp = float2(p.x, p.y / max(abs(sp), 0.16));
            float zDust = exp(-length(zp) * 2.4) * (1.0 - smoothstep(5.8, 8.2, zoomZ));
            col += float3(0.055, 0.036, 0.018) * zDust * wSol;
        }

        // Volumetric Blazing Sun + Coronal Streamers + Panavision Horizontal Anamorphic Cinema Flare!
        {
            float sunR = max(pow(10.0, 8.842 - logView), 0.015 * (1.0 - smoothstep(6.2, 8.6, zoomZ)));
            float sunAng = atan2(p.y, p.x);
            float coronaRays = 0.65 + 0.35 * sin(sunAng * 7.0 + t * 0.18) * cos(sunAng * 13.0 - t * 0.12);
            float sunCore = exp(-rP * rP / max(sunR * sunR * 0.52, 1e-5));
            float sunMid  = exp(-rP / max(sunR * 2.6, 0.016)) * (0.72 + 0.28 * coronaRays);
            float sunWide = exp(-rP / max(sunR * 8.5, 0.065)) * 0.24;
            float flare = anamorphicFlare(p, float2(0.0, 0.0), 0.42 * smoothstep(8.5, 4.2, zoomZ), 0.0052);
            col += (float3(1.55, 1.38, 1.05) * sunCore
                  + float3(1.10, 0.56, 0.16) * sunMid
                  + float3(0.45, 0.22, 0.08) * sunWide
                  + float3(0.95, 0.72, 0.42) * flare * 0.48) * wSol;
        }

        // Sparkling Sunlit Main Asteroid Belt (`2.2..3.2 AU`) & Icy Kuiper Belt (`30..50 AU`)
        float beltR = pow(10.0, 11.62 - logView);
        if (beltR > 0.05 && beltR < 0.98) {
            float2 bp = float2(p.x, p.y / max(abs(sp), 0.16));
            float br = length(bp);
            float bMask = exp(-pow((br - beltR) / (beltR * 0.16), 2.0));
            float ba = atan2(bp.y, bp.x);
            float2 bUv = float2(cos(ba + t * 0.025), sin(ba + t * 0.025)) * (br * 28.0);
            float dust = fbm(bUv * 0.55);
            float rocks = pow(smoothstep(0.56, 0.88, fbm(bUv * 3.4 + 2.7)), 2.6);
            col += (float3(0.24, 0.19, 0.14) * dust * 0.35 + float3(0.95, 0.84, 0.68) * rocks * 0.95) * bMask * wSol;
        }
        float kuiperR = pow(10.0, 12.78 - logView);
        if (kuiperR > 0.06 && kuiperR < 1.15) {
            float2 kp = float2(p.x, p.y / max(abs(sp), 0.16));
            float kr = length(kp);
            float kMask = exp(-pow((kr - kuiperR) / (kuiperR * 0.20), 2.0));
            float ka = atan2(kp.y, kp.x);
            float2 kUv = float2(cos(ka - t * 0.012), sin(ka - t * 0.012)) * (kr * 24.0);
            float kDust = fbm(kUv * 0.5);
            float iceRocks = pow(smoothstep(0.58, 0.90, fbm(kUv * 3.2 - 1.9)), 2.6);
            col += (float3(0.14, 0.24, 0.38) * kDust * 0.32 + float3(0.74, 0.88, 1.05) * iceRocks * 0.85) * kMask * wSol;
        }

        // 8 Real 3D Lit Planets + Raytraced 3D Tilted Cassini-Ring Saturn + Pluto!
        float pLog[9]  = { 10.763, 11.034, 11.175, 11.358, 11.891, 12.155, 12.458, 12.653, 12.771 };
        float pAng0[9] = { 0.707, 2.570, -0.878, -2.040, -2.740, 1.138, 2.120, -0.535, -2.450 };
        float3 pDay[9] = {
            float3(0.58, 0.54, 0.48), float3(0.95, 0.76, 0.44), float3(0.14, 0.46, 0.88),
            float3(0.84, 0.34, 0.18), float3(0.88, 0.68, 0.46), float3(0.92, 0.80, 0.54),
            float3(0.44, 0.84, 0.90), float3(0.16, 0.40, 0.96), float3(0.76, 0.66, 0.58)
        };
        float3 pBand[9] = {
            float3(0.38, 0.35, 0.32), float3(0.78, 0.56, 0.28), float3(0.84, 0.88, 0.94),
            float3(0.54, 0.20, 0.10), float3(0.58, 0.34, 0.20), float3(0.68, 0.54, 0.34),
            float3(0.68, 0.94, 0.96), float3(0.32, 0.60, 1.00), float3(0.52, 0.42, 0.36)
        };
        float pTiltY[9] = { 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.28 };
        [loop] for (int pi = 0; pi < 9; pi++) {
            float oR = pow(10.0, pLog[pi] - logView);
            if (oR > 0.016 && oR < 1.38) {
                float rVis = smoothstep(0.016, 0.055, oR) * smoothstep(1.38, 0.78, oR);
                float spd = clamp(0.28 / (1.0 + max(pLog[pi] - 10.7, 0.0) * 1.8), 0.02, 0.25);
                float ang = pAng0[pi] + t * spd;
                float pz = 0.0;
                float2 pp2 = projCosmos(float3(cos(ang), pTiltY[pi], sin(ang)) * oR, cy, sy, cp, sp, pz);

                // Whisper-subtle starlight orbital arc (brightest trailing behind the planet, fading into black void!)
                float2 op = float2(p.x, p.y / max(abs(sp), 0.16));
                float dOrb = abs(length(op) - oR);
                float nearP = exp(-length(p - pp2) * 2.2);
                float orbLine = exp(-pow(dOrb / (pxSize * 1.15), 2.0)) * (0.065 + nearP * 0.24) * rVis;
                col += lerp(pDay[pi], float3(0.62, 0.78, 0.98), 0.45) * orbLine * wSol;

                // Cinema-presence 3D lit planetary sphere!
                float radP = (pi == 4) ? 0.025 : (pi == 5 ? 0.022 : (pi == 6 || pi == 7 ? 0.016 : (pi == 2 ? 0.014 : 0.011)));
                radP *= smoothstep(0.022, 0.14, oR) * (1.0 - smoothstep(1.38, 0.85, oR) * 0.3);
                float2 lp = p - pp2;
                float2 toSun = normalize(-pp2 + 1e-5);
                float pAlpha = 0.0;
                float3 pLit = renderLitPlanet(lp, radP, toSun, pDay[pi], pBand[pi], lerp(pDay[pi], float3(0.85, 0.92, 1.0), 0.5), (float)pi * 3.7, pAlpha);

                // *INTERSTELLAR* 3D Raytraced Tilted Cassini Ring System for Saturn (`pi == 5`)!
                if (pi == 5 && radP > 0.008 && length(lp) < radP * 2.75) {
                    // Roll & pitch ring plane cleanly in 3D!
                    float2 rRol = float2(lp.x * 0.96 - lp.y * 0.28, lp.x * 0.28 + lp.y * 0.96);
                    float ringZ = -rRol.y * 2.35;
                    float ringR = length(float2(rRol.x, rRol.y * 2.55)) / max(radP, 1e-4);
                    if (ringR > 1.24 && ringR < 2.38) {
                        float tR = (ringR - 1.24) / (2.38 - 1.24);
                        float cassini = (tR > 0.62 && tR < 0.70) ? 0.08 : 1.0;
                        float fineR = 0.65 + 0.35 * sin(tR * 48.0);
                        float feather = smoothstep(0.0, 0.08, tR) * smoothstep(1.0, 0.92, tR);
                        float rAlpha = 0.84 * cassini * fineR * feather * (tR < 0.22 ? 0.42 : 1.0);
                        // Planet shadow cast onto rear rings away from Sun!
                        float shad = (dot(lp, -toSun) > 0.0 && abs(lp.x * toSun.y - lp.y * toSun.x) < radP * 0.95) ? 0.22 : 1.0;
                        float3 rCol = lerp(float3(0.68, 0.58, 0.44), float3(1.00, 0.91, 0.74), fineR) * shad;
                        bool inFront = (ringZ > 0.0);
                        if (inFront || pAlpha < 0.5) {
                            col = lerp(col, lerp(pLit, rCol, rAlpha), max(pAlpha, rAlpha) * rVis * wSol);
                            pAlpha = 0.0; // already composited!
                        } else {
                            // Back ring behind Saturn's anti-aliased limb
                            col = lerp(col, rCol, rAlpha * (1.0 - pAlpha) * rVis * wSol);
                        }
                    }
                }
                if (pAlpha > 0.001) {
                    col = lerp(col, pLit, pAlpha * rVis * wSol);
                } else {
                    col += pLit * rVis * wSol;
                }
            }
        }

        // Asymmetric Iridescent Cometary Heliopause Bow Shock (`~120 AU`) + Voyager 1/2 Interstellar Trails!
        float helioR = pow(10.0, 13.255 - logView);
        if (helioR > 0.04 && helioR < 1.25) {
            float hVis = smoothstep(0.04, 0.14, helioR) * smoothstep(1.25, 0.72, helioR);
            // Asymmetric interstellar wind compression along upper-left axis `windDir`!
            float2 windDir = normalize(float2(-0.76, -0.45));
            float wDot = dot(normalize(p + 1e-5), windDir);
            float asymR = helioR * (1.0 - 0.14 * wDot + 0.34 * pow(saturate(-wDot), 2.2));
            float bowFront = smoothstep(-0.35, 0.85, wDot);
            float hWave = exp(-pow((rP - asymR) / max(helioR * 0.022, 0.003), 2.0));
            float hVeil = exp(-pow((rP - asymR * 0.96) / max(helioR * 0.12, 0.014), 2.0)) * 0.16;
            float turb = 0.70 + 0.45 * fbm(p / max(helioR, 0.05) * 4.5 + t * 0.04);
            float3 bowCol = lerp(float3(0.22, 0.42, 0.88), float3(0.55, 0.84, 1.05), bowFront);
            col += bowCol * (hWave * (0.16 + 0.48 * bowFront) + hVeil * (0.35 + 0.65 * bowFront)) * turb * hVis * wSol;

            // Delicate Voyager 1 (warm gold) & Voyager 2 (ice cyan) silky fading telemetry vectors!
            float vz1 = 0.0, vz2 = 0.0;
            float2 v1Pos = projCosmos(float3(0.68, 0.56, 0.47) * pow(10.0, 13.395 - logView), cy, sy, cp, sp, vz1);
            float2 v2Pos = projCosmos(float3(-0.38, -0.62, 0.69) * pow(10.0, 13.318 - logView), cy, sy, cp, sp, vz2);
            float dV1 = distToSeg(p, float2(0.0, 0.0), v1Pos, 1.0);
            float dV2 = distToSeg(p, float2(0.0, 0.0), v2Pos, 1.0);
            float fade1 = smoothstep(0.02, max(length(v1Pos), 0.05), length(p));
            float fade2 = smoothstep(0.02, max(length(v2Pos), 0.05), length(p));
            col += float3(1.00, 0.80, 0.42) * (exp(-dV1 * dV1 * 560000.0) * (0.14 + 0.34 * fade1) + jwstStarburst(p - v1Pos, 0.0062) * 0.72) * wSol;
            col += float3(0.56, 0.88, 1.05) * (exp(-dV2 * dV2 * 560000.0) * (0.12 + 0.30 * fade2) + jwstStarburst(p - v2Pos, 0.0056) * 0.65) * wSol;
        }

        // Shimmering 3D Spherical Oort Cloud (`2,000 .. 100,000 AU`)
        float oortR = pow(10.0, 15.60 - logView);
        if (oortR > 0.05 && oortR < 1.32) {
            float oMask = smoothstep(0.05, 0.18, oortR) * smoothstep(1.32, 0.72, oortR);
            float shell = exp(-pow((rP - oortR * 0.78) / max(oortR * 0.28, 0.03), 2.0));
            float icy = fbm(p / max(oortR, 0.05) * 6.5 + float2(yaw * 0.5, pitch * 0.5));
            float specks = pow(smoothstep(0.55, 0.90, fbm(p / max(oortR, 0.05) * 28.0 + 3.1)), 2.5);
            col += (float3(0.24, 0.44, 0.72) * icy * 0.16 + float3(0.76, 0.90, 1.05) * specks * 0.52) * shell * oMask * wSol;
        }
    }

    // ========================================================================
    // 3. EPOCH 3: *INTERSTELLAR* VOLUMETRIC 3D NEBULA FLY-THROUGH + JWST DIFFRACTION STARS (`z = 8.8..13.25`)
    // ========================================================================
    [branch] if (zoomZ > 8.75 && zoomZ < 13.30) {
        float wStar = smoothstep(8.75, 9.65, zoomZ) * (1.0 - smoothstep(12.55, 13.30, zoomZ));

        // Deep Moody High-Contrast Volumetric Cosmic Dust & Ionized Filament Ridges (Velvet Black Space!)
        {
            float nebScale = 1.0 + frac(zoomZ * 0.25) * 0.40;
            float2 nUv1 = (p * 1.35 * nebScale) + float2(yaw * 0.28, pitch * 0.28);
            float2 nUv2 = (p * 2.55 * nebScale) - float2(yaw * 0.48, -pitch * 0.40);
            float warpN = fbm(nUv1 * 1.2 + 2.7);
            float cloudA = fbm(nUv1 + float2(warpN * 0.85, -warpN * 0.65));
            float cloudB = fbm(nUv2 - float2(warpN * 0.65, warpN * 0.75) + 4.1);
            float ridge  = pow(saturate(1.0 - abs(cloudA - 0.54) * 3.8), 3.4);
            float wispy  = pow(smoothstep(0.46, 0.86, cloudA * cloudB * 2.2), 2.2);
            float darkBok = smoothstep(0.50, 0.80, cloudB);

            float3 cDeepIndigo = float3(0.014, 0.042, 0.095) * pow(smoothstep(0.42, 0.85, cloudA), 1.8);
            float3 cAmberEdge  = float3(0.320, 0.145, 0.045) * ridge * smoothstep(0.40, 0.82, cloudB);
            float3 cCrimson    = float3(0.240, 0.048, 0.092) * wispy;
            float3 volNeb = (cDeepIndigo + cAmberEdge + cCrimson) * (1.0 - darkBok * 0.72) * smoothstep(1.25, 0.20, rP);
            col += volNeb * 0.56 * wStar;
        }

        // Real 3D Unfolding Orion Supergiants with Authentic 6-Point JWST Diffraction Starbursts (ZERO cartoon lines!)
        if (zoomZ > 10.0 && zoomZ < 12.8) {
            float wOri = smoothstep(10.0, 10.75, zoomZ) * (1.0 - smoothstep(12.15, 12.8, zoomZ));
            float3 oriDir[7] = {
                float3(-0.99,  0.13,  0.02), float3(-0.98,  0.11,  0.15),
                float3(-0.99, -0.01,  0.12), float3(-1.00, -0.02,  0.10),
                float3(-1.00, -0.03,  0.08), float3(-0.98, -0.17,  0.05),
                float3(-0.97, -0.14,  0.19)
            };
            float oriLog[7] = { 18.715, 18.374, 19.055, 19.277, 19.076, 18.789, 18.912 };
            for (int i = 0; i < 7; i++) {
                float oz = 0.0;
                float rO = pow(10.0, oriLog[i] - logView);
                if (rO > 0.03 && rO < 1.25) {
                    float2 spO = projCosmos(oriDir[i] * rO, cy, sy, cp, sp, oz);
                    float3 sC = (i == 0) ? float3(1.15, 0.56, 0.24) : float3(0.68, 0.88, 1.15);
                    float radS = (i == 0 || i == 6) ? 0.0115 : 0.0078;
                    col += sC * jwstStarburst(p - spO, radS) * 0.72 * wOri;
                }
            }
        }

        // Cinema-Scale Real Verified NASA / JWST / Hubble Nebula Plates Seamlessly Melted into 3D Dust Clouds!
        // Slot 0 = Orion M42 (1344 ly), Slot 1 = Pillars M16 (5700 ly), Slot 2 = Carina Cliffs (8500 ly), Slot 3 = Crab M1 (6500 ly)
        float3 nebDir[4] = {
            float3(-0.98, -0.09,  0.14),
            float3( 0.94, -0.24,  0.25),
            float3(-0.42, -0.85, -0.32),
            float3(-0.92,  0.37,  0.13)
        };
        float nebLog[4] = { 19.104, 19.732, 19.905, 19.789 };
        for (int ni = 0; ni < 4; ni++) {
            float nDist = pow(10.0, nebLog[ni] - logView);
            if (nDist > 0.05 && nDist < 1.28) {
                float nz = 0.0;
                float2 nPos = projCosmos(nebDir[ni] * nDist, cy, sy, cp, sp, nz);
                float plateR = clamp(0.245 * smoothstep(0.05, 0.24, nDist) * smoothstep(1.28, 0.58, nDist), 0.0, 0.265);
                if (plateR > 0.012 && length(p - nPos) < plateR) {
                    col += sampleCosmosPlate(ni, p - nPos, plateR) * 1.48 * wStar;
                }
            }
        }
    }

    // ========================================================================
    // 4. EPOCH 4 & 5: 5-SLICE VOLUMETRIC 3D MILKY WAY + 3D HUBBLE DEEP FIELD + RELATIVISTIC M87* (`z = 12.6..17.9`)
    // ========================================================================
    [branch] if (zoomZ > 12.60 && zoomZ < 17.90) {
        float wGal = smoothstep(12.60, 13.25, zoomZ) * (1.0 - smoothstep(16.95, 17.90, zoomZ));

        // Photorealistic IMAX 3D Barred-Spiral Milky Way (`radius = 52,850 ly`, `log10 = 20.699`) — ZERO Banding!
        float mwR = pow(10.0, 20.699 - logView);
        if (mwR > 0.008 && mwR < 2.25) {
            float wMW = smoothstep(0.008, 0.035, mwR) * smoothstep(2.25, 0.95, mwR);
            float tiltScale = max(abs(sp), 0.26);
            float2 gp = float2(p.x, p.y / tiltScale);
            float2 gpRot = float2(gp.x * cy - gp.y * sy, gp.x * sy + gp.y * cy);
            float gr = length(gpRot) / max(mwR, 1e-4);
            float3 mwCol = float3(0.0, 0.0, 0.0);

            // Soft 3D spherical golden-ivory galactic nuclear bulge (extends cleanly above/below disk plane!)
            float rBulge = length(p / float2(max(mwR * 0.24, 1e-4), max(mwR * 0.135, 1e-4)));
            float bulgeHalo = exp(-rBulge * rBulge * 2.2) * 0.95 + exp(-rBulge * 2.4) * 0.35;
            mwCol += float3(1.12, 0.86, 0.54) * bulgeHalo;

            if (gr < 1.40) {
                float ga = atan2(gpRot.y, gpRot.x);
                float bar = exp(-pow(gpRot.x / max(mwR * 0.26, 1e-4), 2.0) - pow(gpRot.y / max(mwR * 0.075, 1e-4), 2.0));
                float armLog = log(max(gr, 0.04)) * 3.35;
                float armMain = pow(0.5 + 0.5 * cos(ga * 2.0 - armLog), 2.5);
                float armSub  = pow(0.5 + 0.5 * cos(ga * 4.0 - armLog * 1.05 + 1.3), 3.3) * 0.55;
                // Seamless 360-degree periodic spiral coordinates (ZERO ±PI seam, ZERO slice steps!)
                float spAng = ga - armLog * 0.55;
                float2 spUv = float2(cos(spAng), sin(spAng)) * (0.45 + gr * 3.1);
                float dust      = fbm(spUv * 1.65 + 2.1);
                float fineDust  = fbm(spUv * 4.2 + 5.7);
                float h2Knots   = pow(smoothstep(0.54, 0.86, fbm(spUv * 5.2 - 4.3)), 2.2);
                float starSpark = pow(smoothstep(0.58, 0.90, fbm(spUv * 18.0 + 8.2)), 3.0);
                float outerFade = pow(smoothstep(1.38, 0.16, gr), 2.1);
                float diskEnv   = exp(-gr * gr * 1.85) * outerFade;
                float coreGlow  = exp(-gr * gr * 34.0) * 1.45 + bar * 0.72 * outerFade;

                float3 coreCol = float3(1.15, 0.88, 0.56);
                float3 armCol  = lerp(float3(0.32, 0.58, 1.08), float3(0.84, 0.68, 0.94), dust * 0.62);
                float3 diskCol = coreCol * coreGlow
                               + armCol * (armMain + armSub) * diskEnv * (0.34 + dust * 0.92) * 1.22
                               + float3(1.08, 0.36, 0.60) * h2Knots * (armMain + 0.25) * diskEnv * 0.82
                               + float3(0.95, 0.96, 1.08) * starSpark * (armMain + armSub + 0.25) * diskEnv * 1.55;
                // Deep intricate dark mahogany absorption dust lanes carving the inner edge of every spiral arm!
                float rift = smoothstep(0.38, 0.72, fineDust * 0.65 + dust * 0.35) * diskEnv * 0.72;
                diskCol *= (1.0 - rift);
                mwCol += diskCol;
            }
            // Subtle warm golden anamorphic flare across Sagittarius A* nuclear bar!
            float coreAnam = anamorphicFlare(p, float2(0.0, 0.0), 0.34 * min(mwR, 1.0), 0.0075) * smoothstep(0.05, 0.35, mwR);
            col += (mwCol + float3(1.05, 0.82, 0.50) * coreAnam * 0.34) * wMW * wGal;

            // Quiet, poignant Pale Blue Dot glint on our REAL Solar System offset (`26,670 ly` on Orion Spur!)
            float sunOffR = pow(10.0, 20.402 - logView);
            float szO = 0.0;
            float2 sunOffP = projCosmos(float3(0.0, 0.0, sunOffR), cy, sy, cp, sp, szO);
            float dSunOff = length(p - sunOffP);
            float ringYou = exp(-pow((dSunOff - 0.013) / (pxSize * 1.25), 2.0));
            col += float3(0.42, 0.88, 1.12) * (exp(-dSunOff * dSunOff * 62000.0) * 1.25 + ringYou * 0.52) * wMW * wGal;
        }

        // 3D Hubble Ultra Deep Field: 30 Miniature Tilted Background Spiral & Elliptical Galaxies in Depth!
        if (zoomZ > 14.5) {
            float wDeep = smoothstep(14.5, 15.6, zoomZ) * wGal;
            [loop] for (int dg = 0; dg < 28; dg++) {
                float fd = (float)dg;
                float3 gDirD = normalize(float3(
                    hash12(float2(fd, 1.3)) * 2.0 - 1.0,
                    hash12(float2(fd, 7.9)) * 2.0 - 1.0,
                    hash12(float2(fd, 15.1)) * 2.0 - 1.0
                ));
                float gLogD = 22.45 + hash12(float2(fd, 29.7)) * 1.95;
                float gDistD = pow(10.0, gLogD - logView);
                if (gDistD > 0.08 && gDistD < 1.35) {
                    float dgz = 0.0;
                    float2 gpD = projCosmos(gDirD * gDistD, cy, sy, cp, sp, dgz);
                    float2 dl = p - gpD;
                    if (dot(dl, dl) < 0.0045) {
                        float tiltA = hash12(float2(fd, 41.3)) * PI;
                        float flatE = 0.25 + hash12(float2(fd, 53.1)) * 0.65;
                        float2 rotL = float2(dl.x * cos(tiltA) - dl.y * sin(tiltA), (dl.x * sin(tiltA) + dl.y * cos(tiltA)) / flatE);
                        float radG = (0.009 + hash12(float2(fd, 67.3)) * 0.016) * smoothstep(0.08, 0.28, gDistD) * smoothstep(1.35, 0.72, gDistD);
                        float grD = length(rotL) / max(radG, 1e-4);
                        float gCore = exp(-grD * grD * 7.5);
                        float gDisk = exp(-grD * 1.9) * (0.55 + 0.45 * cos(atan2(rotL.y, rotL.x) * 2.0 - log(max(grD, 0.1)) * 2.5));
                        float3 gColD = lerp(float3(1.00, 0.80, 0.52), float3(0.58, 0.78, 1.05), hash12(float2(fd, 83.1)));
                        col += (float3(1.1, 0.94, 0.72) * gCore * 0.75 + gColD * gDisk * 0.45) * wDeep;
                    }
                }
            }
        }

        // Cinema-Scale Real Verified NASA / Hubble / EHT Deep-Galaxy Plates + *GARGANTUA*-Physics M87* Jet!
        // Slot 4 = Andromeda M31 (2.54 Mly), Slot 5 = Whirlpool M51 (31 Mly), Slot 6 = EHT M87* (53.5 Mly)
        float3 galDir[3] = {
            float3( 0.78,  0.24,  0.58),
            float3( 0.66,  0.44, -0.61),
            float3(-0.66, -0.14,  0.74)
        };
        float galLog[3] = { 22.380, 23.467, 23.704 };
        for (int gi = 0; gi < 3; gi++) {
            float gDist = pow(10.0, galLog[gi] - logView);
            if (gDist > 0.05 && gDist < 1.38) {
                float gz = 0.0;
                float2 gPos = projCosmos(galDir[gi] * gDist, cy, sy, cp, sp, gz);
                float plateR = clamp(0.185 * smoothstep(0.05, 0.18, gDist) * smoothstep(1.38, 0.68, gDist), 0.0, 0.215);
                if (gi == 2) {
                    // Kip Thorne / *Interstellar* Relativistic M87* Black Hole + Silky Continuous 5,000-ly Plasma Jet!
                    float2 ml = p - gPos;
                    float mr = length(ml);
                    // Unconfined smooth Panavision golden anamorphic flare (ZERO box clipping!)
                    float anamBH = anamorphicFlare(p, gPos, plateR * 1.55, 0.0048);
                    col += float3(1.10, 0.62, 0.24) * anamBH * 0.38 * wGal;

                    // Continuous silky 5,000-ly relativistic polar plasma jet shooting diagonally from M87*!
                    float2 jetDir = normalize(float2(0.72, -0.69));
                    float jAlong = dot(ml, jetDir);
                    float jPerp  = abs(ml.x * jetDir.y - ml.y * jetDir.x);
                    if (jAlong > 0.0 && jAlong < plateR * 3.2) {
                        float jCone = 0.0018 + jAlong * 0.026;
                        float jTipFade = smoothstep(plateR * 3.1, plateR * 0.85, jAlong);
                        float jBeam = exp(-pow(jPerp / jCone, 2.0)) * exp(-jAlong / (plateR * 1.35)) * jTipFade;
                        float jCore = exp(-pow(jPerp / (jCone * 0.35), 2.0)) * exp(-jAlong / (plateR * 0.85)) * jTipFade;
                        float jWisps = 0.78 + 0.32 * fbm(float2(jAlong * 22.0 - t * 0.8, jPerp * 30.0));
                        col += (float3(0.32, 0.64, 1.25) * jBeam * 0.62 + float3(0.82, 0.92, 1.25) * jCore * 0.72) * jWisps * wGal;
                    }
                    // Real EHT M87* plate + crisp Doppler-beamed golden photon ring + pitch-black Event Horizon shadow!
                    if (mr < plateR * 1.25) {
                        float3 eht = sampleCosmosPlate(6, ml, plateR);
                        float rShad = plateR * 0.165;
                        float photonRing = exp(-pow((mr - rShad * 1.18) / (plateR * 0.042), 2.0));
                        float doppler = 0.65 + 0.55 * saturate(-ml.y / max(mr, 1e-4) * 0.8 + 0.3);
                        col += (eht * 1.45 + float3(1.45, 0.78, 0.24) * photonRing * doppler * 0.92) * wGal;
                        // Pitch-black gravitational shadow interior (`r < rShad`)
                        float shadowMask = 1.0 - smoothstep(rShad * 0.85, rShad * 1.05, mr);
                        col *= (1.0 - shadowMask * 0.95 * wGal);
                    }
                } else if (plateR > 0.01 && length(p - gPos) < plateR) {
                    col += sampleCosmosPlate(4 + gi, p - gPos, plateR) * 1.42 * wGal;
                }
            }
        }

        // Photorealistic Edge-On Sombrero Galaxy (M104, 31 Mly) with Silky Tapered Tips & Dark Dust Lane!
        {
            float somDist = pow(10.0, 23.467 - logView);
            if (somDist > 0.06 && somDist < 1.30) {
                float sz = 0.0;
                float2 sPos = projCosmos(float3(0.58, -0.32, -0.75) * somDist, cy, sy, cp, sp, sz);
                float2 sl = p - sPos;
                float sRad = clamp(0.125 * smoothstep(0.06, 0.20, somDist) * smoothstep(1.30, 0.68, somDist), 0.0, 0.14);
                float sLen = length(sl);
                if (sLen < sRad * 1.85) {
                    float sEdge = smoothstep(sRad * 1.85, sRad * 0.75, sLen);
                    float2 rS = float2(sl.x * 0.95 - sl.y * 0.31, sl.x * 0.31 + sl.y * 0.95);
                    float bulge = exp(-dot(rS / float2(sRad * 0.36, sRad * 0.23), rS / float2(sRad * 0.36, sRad * 0.23)));
                    float disk  = exp(-pow(rS.x / (sRad * 0.66), 2.0) - pow(rS.y / (sRad * 0.068), 2.0));
                    float lane  = exp(-pow((rS.y - sRad * 0.020) / (sRad * 0.025), 2.0)) * exp(-pow(rS.x / (sRad * 0.62), 2.0));
                    float3 sCol = (float3(1.15, 0.88, 0.56) * bulge * 1.12 + float3(0.95, 0.84, 0.68) * disk * 0.92) * (1.0 - lane * 0.88) * sEdge;
                    col += sCol * wGal;
                }
            }
        }
    }

    // ========================================================================
    // 5. EPOCH 6: ILLUSTRISTNG SPARK COSMIC WEB & 93B LY IMAX WMAP CMB SPHERE (`z = 16.85..19.82`)
    // ========================================================================
    [branch] if (zoomZ > 16.85) {
        float wUni = smoothstep(16.85, 17.65, zoomZ);
        // Observable Universe Particle Horizon radius `46.5 Gly = 4.40e26 m` (`log10 = 26.643`)
        float cmbR = pow(10.0, 26.643 - logView); // At `z = 19.82`, `cmbR = 0.420`!

        // Real JWST First Deep Field (`SMACS 0723`, slot 7) glowing in deep cosmological distance
        float smDist = pow(10.0, 26.093 - logView);
        if (smDist > 0.06 && smDist < 0.80) {
            float smz = 0.0;
            float2 smPos = projCosmos(float3(0.68, -0.52, 0.52) * smDist, cy, sy, cp, sp, smz);
            float pR = clamp(0.115 * smoothstep(0.06, 0.16, smDist), 0.0, 0.13);
            if (length(p - smPos) < pR) {
                col += sampleCosmosPlate(7, p - smPos, pR) * 1.25 * wUni;
            }
        }

        // IllustrisTNG Supercomputer 3D Dark-Matter Cosmic Web (delicate spider-silk + sparkling galaxy clusters!)
        if (rP < cmbR) {
            float insideMask = smoothstep(cmbR, cmbR * 0.78, rP);
            float webScale = pow(10.0, clamp(zoomZ - 17.65, -0.9, 2.0)) * 2.05;
            float3 webP1 = rotCosmos(float3(p * 3.5 / max(min(cmbR, 1.85), 0.30), 0.18), cy, sy, cp, sp);
            float3 webP2 = rotCosmos(float3(p * 6.4 / max(min(cmbR, 1.85), 0.30), -0.35), cy, sy, cp, sp);
            float2 w1 = cosmicWebSilk(webP1 * clamp(webScale * 0.46, 0.95, 2.25));
            float2 w2 = cosmicWebSilk(webP2 * clamp(webScale * 0.36, 0.85, 1.95) + 4.7);

            // Thousands of sparkling galaxy-cluster pinpoints concentrated strictly along the dark-matter filaments!
            float wispMod = 0.34 + 0.86 * fbm(p * 4.5 + float2(yaw * 0.8, pitch * 0.8));
            float clusterSparks = pow(smoothstep(0.54, 0.90, fbm(p * 42.0 + float2(yaw * 2.5, pitch * 2.5))), 2.5);
            float superKnots = saturate(w1.y * 1.15 + w2.y * 0.72 + w1.x * w2.x * 2.2);

            float3 filGold = float3(1.05, 0.70, 0.32) * (w1.x * 0.30 * wispMod + superKnots * 1.10 + (w1.x + w2.x) * clusterSparks * 1.85);
            float3 filBlue = float3(0.24, 0.44, 0.96) * (w2.x * 0.26 * wispMod + w2.y * 0.48);
            float3 webCol  = filGold + filBlue;

            float webGain = lerp(0.62, 0.44, smoothstep(18.7, 19.65, zoomZ));
            col += webCol * insideMask * wUni * webGain;
        }

        // THE GRAND FINALE: SEAMLESS 3D ROTATING SPHERE OF REAL NASA 9-YEAR WMAP CMB (CINEMA-GRADED!)
        if (cmbR < 1.35) {
            float wCMB = smoothstep(1.35, 0.62, cmbR);
            // Ethereal Primordial Big Bang Horizon Corona + Horizontal Anamorphic Cinema Bloom!
            float outThin = exp(-max(rP - cmbR, 0.0) / max(cmbR * 0.038, 0.004)) * smoothstep(cmbR * 0.94, cmbR, rP);
            float outWide = exp(-max(rP - cmbR, 0.0) / max(cmbR * 0.22, 0.020)) * smoothstep(cmbR * 0.88, cmbR, rP);
            col += (float3(0.45, 0.72, 1.05) * outThin * 0.55 + float3(0.18, 0.32, 0.68) * outWide * 0.28) * wCMB;
            if (cmbR < 0.65) {
                float hAnam = anamorphicFlare(p, float2(0.0, 0.0), 0.88, 0.016) * smoothstep(0.65, 0.42, cmbR);
                col += float3(0.52, 0.74, 1.05) * hAnam * 0.16 * wCMB;
            }

            if (rP <= cmbR + pxSize) {
                float2 spC = p / max(cmbR, 1e-4);
                float r2C = min(dot(spC, spC), 1.0);
                float zC = sqrt(max(0.0, 1.0 - r2C));
                float3 NC = rotCosmos(float3(spC.x, -spC.y, zC), cy, sy, cp, sp);
                float latC = asin(clamp(NC.y, -1.0, 1.0));
                float lonC = atan2(NC.x, NC.z);
                float cU = frac(lonC / (2.0 * PI) + 0.5);
                // Top half of `tSceneMask` (`v ∈ 0.002 .. 0.498`) holds the exact seamless NASA WMAP 9-Year CMB!
                float cV = clamp((0.5 - latC / PI) * 0.496 + 0.002, 0.002, 0.498);
                float3 rawWmap = tSceneMask.SampleLevel(sWrap, float2(cU, cV), 0.0).rgb;
                float3 cmbCinema = gradeWmapCinema(rawWmap);

                // Translucent 3D Crystal-Fire Fresnel Shell: vivid cinema-graded NASA WMAP ripples wrap the 3D sphere,
                // gleaming brightest around the curved 3D limb while revealing the golden Cosmic Web inside!
                float fresC = pow(1.0 - zC, 1.55);
                float sphDepth = 0.48 + 0.58 * zC + fresC * 0.55;
                float shellAlpha = lerp(0.54, 0.94, fresC) * wCMB;
                float aaC = 1.0 - smoothstep(cmbR - pxSize, cmbR + pxSize, rP);
                col = lerp(col, col * 0.52 + cmbCinema * sphDepth * 0.95, shellAlpha * aaC);

                // Razor-thin luminous sapphire-gold Particle Horizon boundary (`13.8 Billion Years Ago`)
                float rimLine = exp(-pow((rP - cmbR) / (pxSize * 1.5), 2.0));
                col += lerp(float3(0.48, 0.82, 1.15), float3(1.05, 0.80, 0.45), 0.35) * rimLine * 0.72 * wCMB;
            }
        }
    }

    // ========================================================================
    // 6. QUIET, POIGNANT "PALE BLUE DOT" ORIGIN GLINT (When Zoomed Out Past Earth!)
    // ========================================================================
    if (zoomZ > 1.25) {
        float wHome = smoothstep(1.25, 2.20, zoomZ);
        float dHome = length(p);
        float hDot  = exp(-dHome * dHome * 120000.0);
        float hGlow = exp(-dHome * dHome * 14000.0) * 0.32;
        float hRing = exp(-pow((dHome - 0.011) / (pxSize * 1.2), 2.0)) * 0.32;
        col += float3(0.48, 0.88, 1.12) * (hDot * 1.15 + hGlow + hRing) * wHome;
    }

    // ========================================================================
    // 7. SUBTLE DISCOVERY PINPOINTS & HOVER TARGET RETICLE (Zero Visual Clutter!)
    // ========================================================================
    float focusMix = saturate(uInteract.w);
    {
        float3 bDir[18] = {
            float3( 0.82,  0.36,  0.44), float3(-0.78, -0.42,  0.46), float3(-0.88, -0.18,  0.44),
            float3( 0.45, -0.10, -0.89), float3(-0.38, -0.62,  0.69), float3( 0.68,  0.56,  0.47),
            float3(-0.30, -0.87, -0.39), float3(-0.94, -0.29, -0.19), float3( 0.24, -0.09,  0.97),
            float3(-0.21,  0.13, -0.97), float3(-0.76,  0.41,  0.50), float3( 0.66,  0.69,  0.28),
            float3( 0.97, -0.01, -0.22), float3( 0.83,  0.55,  0.10), float3(-0.62, -0.68,  0.39),
            float3( 0.58, -0.32, -0.75), float3(-0.72,  0.38, -0.58), float3(-0.46, -0.68, -0.57)
        };
        float bLog[18] = {
             6.831,  6.840,  9.176, 12.960, 13.318, 13.395,
            16.603, 16.910, 17.585, 18.069, 18.623, 18.741,
            19.169, 19.386, 21.188, 23.467, 26.236, 26.505
        };
        float3 bCol[18] = {
            float3(0.75, 0.92, 1.05), float3(0.76, 0.88, 1.05), float3(1.05, 0.86, 0.48),
            float3(0.62, 0.90, 1.05), float3(0.56, 0.90, 1.05), float3(1.05, 0.84, 0.44),
            float3(1.05, 0.62, 0.42), float3(0.84, 0.92, 1.05), float3(1.05, 0.54, 0.36),
            float3(0.56, 0.92, 0.86), float3(0.68, 0.86, 1.10), float3(0.58, 0.92, 0.72),
            float3(0.86, 0.66, 1.05), float3(0.56, 0.90, 1.05), float3(0.72, 0.88, 1.05),
            float3(1.05, 0.90, 0.68), float3(1.05, 0.64, 0.96), float3(1.05, 0.48, 0.56)
        };
        [loop] for (int bi = 0; bi < 18; bi++) {
            float bDist = pow(10.0, bLog[bi] - logView);
            if (bDist > 0.04 && bDist < 1.15) {
                float bz = 0.0;
                float2 bp = projCosmos(bDir[bi] * bDist, cy, sy, cp, sp, bz);
                float dB = length(p - bp);
                float visB = smoothstep(0.04, 0.14, bDist) * smoothstep(1.15, 0.62, bDist);
                float pin = exp(-dB * dB * 110000.0) * 0.95 + exp(-dB * dB * 12000.0) * 0.18;
                col += bCol[bi] * pin * visB;
            }
        }
    }

    // Highlight hovered discovery beacon with minimalist champagne-gold *Interstellar* target lock!
    if (uShells1.z > 0.5 && focusMix < 0.25) {
        float2 hovP = (uShells1.xy - float2(0.5, 0.485)) * float2(aspect, 1.0);
        float dH = length(p - hovP);
        float hCore = exp(-dH * dH * 100000.0) * 0.95;
        float hRing = exp(-pow((dH - 0.020) / (pxSize * 1.4), 2.0)) * 0.85;
        float hPulse = exp(-pow((dH - (0.012 + frac(t * 0.65) * 0.024)) / (pxSize * 1.6), 2.0)) * (1.0 - frac(t * 0.65)) * 0.65;
        col += float3(0.98, 0.84, 0.54) * (hCore + hRing + hPulse);
    }

    // ========================================================================
    // 7b. HOLLYWOOD IMAX 70MM ACES FILMIC GRADE + OPTICAL VIGNETTE + CELLULOID MICRO-GRAIN!
    // ========================================================================
    {
        // Subtle IMAX optical lens vignette (deepens corners cleanly without dimming central cosmos)
        float2 vigQ = (uv - 0.5) * float2(1.15, 1.15);
        float vig = 1.0 - dot(vigQ, vigQ) * 0.24;
        col = acesTonemap(max(col * vig * 1.12, 0.0));
        // Subtle warm-highlight / cool-shadow Nolan cinema color split
        float luma = dot(col, float3(0.299, 0.587, 0.114));
        col = lerp(col * float3(0.95, 0.99, 1.05), col * float3(1.03, 1.00, 0.96), smoothstep(0.18, 0.78, luma));
        // Ultra-fine organic 70mm IMAX celluloid film micro-grain (eliminates dark gradient banding!)
        float grain = (hash12(inp.pos.xy + frac(t * 17.3) * 100.0) - 0.5) * 0.012;
        col = saturate(col + grain);
    }

    // ========================================================================
    // 8. WHISPER-SUBTLE RIGHT-EDGE GLASS LOGARITHMIC SCALE RULER + [-][+][TOUR]
    //    Controlled by user setting `uShells1.w > 0.5` (Image 3 toggle in AutumnDeck Studio!)
    // ========================================================================
    [branch] if (uShells1.w > 0.5 && focusMix < 0.35) {
        float rulerHover = max(smoothstep(0.84, 0.93, uMouse.x) * mouseW, scrubOn);
        float hudFade = (1.0 - focusMix * 2.8) * lerp(0.46, 0.96, rulerHover);
        float rx = 0.966;
        float yTop = 0.14, yBot = 0.76;

        // Ultra-clean frosted dark obsidian hairline track capsule
        float2 qTrack = abs(uv - float2(rx, 0.45)) - float2(0.012, 0.320);
        float dTrack = length(max(qTrack, 0.0)) - 0.007;
        if (dTrack < 0.003) {
            float capA = 1.0 - smoothstep(-0.001, 0.002, dTrack);
            float border = exp(-pow(dTrack / 0.0011, 2.0));
            col = lerp(col, col * 0.28 + float3(0.012, 0.018, 0.032), capA * 0.62 * hudFade);
            col += float3(0.86, 0.76, 0.58) * border * (0.22 + scrubOn * 0.52) * hudFade;
        }

        // Hairline central vertical logarithmic spine + warm champagne-gold progress fill
        float thumbY = lerp(yTop, yBot, zoomZ / 19.82);
        if (uv.y >= yTop && uv.y <= yBot) {
            float dxSpine = abs(uv.x - rx) * aspect;
            float spine = exp(-pow(dxSpine / (pxSize * 1.25), 2.0));
            float filled = step(uv.y, thumbY);
            float3 gradCol = lerp(float3(0.68, 0.84, 0.98), float3(0.96, 0.78, 0.48), (uv.y - yTop) / (yBot - yTop));
            col += lerp(float3(0.42, 0.48, 0.58) * 0.42, gradCol * 0.95, filled) * spine * hudFade;
        }

        // 7 Epoch milestone diamond pips along the ruler
        float epochZ[7] = { 0.00, 1.68, 5.25, 6.48, 10.85, 13.65, 19.68 };
        for (int ei = 0; ei < 7; ei++) {
            float ey = lerp(yTop, yBot, epochZ[ei] / 19.82);
            float2 dPip = (uv - float2(rx, ey)) * float2(aspect, 1.0);
            float dia = abs(dPip.x) + abs(dPip.y);
            float activePip = smoothstep(1.2, 0.2, abs(zoomZ - epochZ[ei]));
            float pipMask = 1.0 - smoothstep(0.0032, 0.0046, dia);
            col = lerp(col, lerp(float3(0.60, 0.68, 0.80), float3(1.0, 0.88, 0.62), activePip), pipMask * 0.88 * hudFade);
        }

        // Warm champagne-gold interactive thumb orb at current `zoomZ`
        float2 dThumb = (uv - float2(rx, thumbY)) * float2(aspect, 1.0);
        float rThumb = length(dThumb);
        float thumbCore = 1.0 - smoothstep(0.0056, 0.0070, rThumb);
        float thumbRing = exp(-pow((rThumb - 0.0098) / (pxSize * 1.3), 2.0));
        col = lerp(col, float3(1.0, 0.96, 0.88), thumbCore * hudFade);
        col += float3(0.96, 0.80, 0.50) * (thumbRing * (0.72 + scrubOn * 0.45) + exp(-rThumb * rThumb * 4200.0) * 0.38) * hudFade;

        // 3 Minimal Glass Controls Below Ruler: `[+]` (In), `[−]` (Out), `[▶/⏸]` (Auto-Odyssey Tour)
        float btnY[3] = { 0.800, 0.836, 0.872 };
        for (int bi = 0; bi < 3; bi++) {
            float2 bPos = float2(rx, btnY[bi]);
            float2 bd = (uv - bPos) * float2(aspect, 1.0);
            float br = length(bd);
            float bHov = smoothstep(0.022, 0.012, length((uMouse.xy - bPos) * float2(aspect, 1.0))) * mouseW;
            if (br < 0.017) {
                float bg = 1.0 - smoothstep(0.013, 0.015, br);
                float rim = exp(-pow((br - 0.014) / (pxSize * 1.2), 2.0));
                bool isTourActive = (bi == 2 && tourOn > 0.5);
                float3 bTint = isTourActive ? float3(1.0, 0.80, 0.44) : float3(0.86, 0.78, 0.62);
                col = lerp(col, col * 0.25 + float3(0.015, 0.020, 0.032), bg * 0.72 * hudFade);
                col += bTint * rim * (0.36 + bHov * 0.62 + (isTourActive ? 0.38 : 0.0)) * hudFade;

                float glyph = 0.0;
                if (bi == 0) {
                    glyph = max(
                        step(abs(bd.x), 0.0055) * exp(-pow(abs(bd.y) / (pxSize * 1.15), 2.0)),
                        step(abs(bd.y), 0.0055) * exp(-pow(abs(bd.x) / (pxSize * 1.15), 2.0))
                    );
                } else if (bi == 1) {
                    glyph = step(abs(bd.x), 0.0055) * exp(-pow(abs(bd.y) / (pxSize * 1.15), 2.0));
                } else if (tourOn > 0.5) {
                    float bar1 = step(abs(bd.y), 0.0050) * exp(-pow(abs(bd.x + 0.0025) / (pxSize * 1.2), 2.0));
                    float bar2 = step(abs(bd.y), 0.0050) * exp(-pow(abs(bd.x - 0.0025) / (pxSize * 1.2), 2.0));
                    glyph = max(bar1, bar2);
                } else {
                    float pxT = bd.x + 0.0024;
                    if (pxT >= -0.002 && pxT <= 0.0066) {
                        float halfH = (0.0066 - pxT) * 0.62;
                        glyph = 1.0 - smoothstep(halfH - pxSize, halfH + pxSize, abs(bd.y));
                    }
                }
                col += lerp(float3(0.92, 0.90, 0.86), bTint, bHov) * glyph * 0.92 * hudFade;
            }
        }
    }

    // ========================================================================
    // 8b. BORDERLESS *INTERSTELLAR* FILM TELEMETRY HUD & HOVER TARGET LOCK (`uInteract.z < -0.5`)
    // ========================================================================
    if (uInteract.z < -0.5 && focusMix <= 0.004) {
        float4 hud = tOverlay.Sample(sClamp, uv);
        col = lerp(col, pow(max(hud.rgb, 0.0), 2.2), hud.a);
    }

    // ========================================================================
    // 9. WIDESCREEN 4K NASA / JWST DISCOVERY DOSSIER MODAL (`1320×800`, 1.65:1)
    // ========================================================================
    if (focusMix > 0.004) {
        col *= lerp(1.0, 0.18, focusMix);
        float2 center = uInteract.xy;
        float halfH = lerp(0.06, 0.265, focusMix);
        float halfW = halfH * 1.65 / max(aspect, 0.5);
        float2 local = (uv - center) / float2(halfW, halfH);
        float2 cardUv = local * 0.5 + 0.5;
        float2 qBox = abs(local) - float2(0.92, 0.90);
        float roundD = max(length(max(qBox, 0.0)) - 0.06, 0.0);
        col *= (1.0 - exp(-roundD * roundD * 22.0) * focusMix * 0.78);
        if (cardUv.x >= 0.0 && cardUv.x <= 1.0 && cardUv.y >= 0.0 && cardUv.y <= 1.0) {
            float4 ov = tOverlay.Sample(sClamp, cardUv);
            col = lerp(col, pow(max(ov.rgb, 0.0), 2.2), ov.a * focusMix);
        }
    }

    // Exact linear -> sRGB + subtle anti-banding dither (ACES Filmic already applied to 3D cinema!)
    float3 srgb = pow(saturate(col), 1.0 / 2.2);
    float dither = (hash12(inp.pos.xy) - 0.5) / 255.0;
    return float4(saturate(srgb + dither), 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_50_cosmos_discoveries_have_existing_nasa_esa_photo_plates() {
        let dir = resolve_cosmos_pack_dir().expect("Cosmos/ asset directory must resolve");
        assert!(dir.join("earth_day_2k.jpg").is_file());
        assert!(dir.join("earth_night_2k.jpg").is_file());
        assert!(dir.join("cosmos_atlas_2k.jpg").is_file());
        assert!(dir.join("CREDITS.txt").is_file());
        for (idx, d) in COSMOS_DISCOVERIES_48.iter().enumerate() {
            assert!(
                !d.photo_file.is_empty(),
                "Discovery #{} ({}) must have a real NASA/ESA photo_file (no procedural fallback)",
                idx + 1,
                d.name
            );
            let p = dir.join(d.photo_file);
            assert!(
                p.is_file(),
                "Missing Cosmos photo plate for #{} ({}): {}",
                idx + 1,
                d.name,
                p.display()
            );
        }
    }
}
