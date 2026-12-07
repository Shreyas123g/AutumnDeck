//! True 3D Stellarium Celestial Sphere Dataset, Camera Projection & 4K Dome Baker.
//!
//! Encodes 24 real IAU / Stellarium constellations at authentic J2000 Right Ascension `(0..24h)`
//! and Declination `(-90°..+90°)` spherical coordinates, projects them through a real-time 3D
//! perspective planetarium camera, and bakes a `4096x2048` equirectangular sky dome + ID mask.

use std::f32::consts::{PI, TAU};
use std::ffi::c_void;

use windows::core::{w, Interface};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_numerics::Vector2;

pub struct StellariumConstellation {
    pub iau: &'static str,
    pub name: &'static str,
    pub subtitle: &'static str,
    pub alpha_star: &'static str,
    pub dist: &'static str,
    pub center_ra_h: f32,
    pub center_dec_deg: f32,
    /// `(ra_hours, dec_deg, rel_size, spectral_rgb)`
    pub stars: &'static [(f32, f32, f32, u32)],
    pub edges: &'static [(usize, usize)],
}

/// 24 real IAU / Stellarium constellations spanning the Northern, Zodiacal & Southern 3D sky dome!
pub const STELLARIUM_24: [StellariumConstellation; 24] = [
    // 0. ORION — The Hunter
    StellariumConstellation {
        iau: "ORI", name: "Orion", subtitle: "The Celestial Hunter",
        alpha_star: "Rigel (β Ori, 0.13m) & Betelgeuse", dist: "640 – 1,344 ly",
        center_ra_h: 5.55, center_dec_deg: 2.5,
        stars: &[
            (5.92,  7.41, 1.45, 0xFFB074), // 0 Betelgeuse (red supergiant)
            (5.42,  6.35, 1.22, 0xBFD8FF), // 1 Bellatrix
            (5.53, -0.30, 1.12, 0xD2E6FF), // 2 Mintaka
            (5.60, -1.20, 1.24, 0xCFE4FF), // 3 Alnilam
            (5.68, -1.94, 1.20, 0xCCE2FF), // 4 Alnitak
            (5.79, -9.67, 1.16, 0xD6E8FF), // 5 Saiph
            (5.24, -8.20, 1.50, 0xB8D8FF), // 6 Rigel (blue supergiant)
            (5.59,  9.93, 0.96, 0xE6F0FF), // 7 Meissa (head)
            (4.83,  6.96, 0.88, 0xF5EFE2), // 8 Pi3 Ori (shield)
            (4.85,  8.90, 0.84, 0xF5EFE2), // 9 Pi2 Ori
            (4.90,  5.60, 0.84, 0xF5EFE2), // 10 Pi4 Ori
            (6.03, 14.77, 0.85, 0xFFF2DE), // 11 Chi1 Ori (club)
        ],
        edges: &[
            (0, 7), (7, 1), (0, 4), (1, 2), (2, 3), (3, 4),
            (4, 5), (2, 6), (5, 6), (1, 8), (8, 9), (8, 10), (0, 11),
        ],
    },
    // 1. TAURUS — The Bull (+ Hyades & Pleiades)
    StellariumConstellation {
        iau: "TAU", name: "Taurus", subtitle: "The Bull & Pleiades",
        alpha_star: "Aldebaran (α Tau, 0.86m)", dist: "65 – 444 ly",
        center_ra_h: 4.55, center_dec_deg: 18.5,
        stars: &[
            (4.60, 16.51, 1.40, 0xFFAE6E), // 0 Aldebaran
            (5.44, 28.61, 1.24, 0xC8E2FF), // 1 Elnath (north horn)
            (5.63, 21.14, 1.05, 0xD2E6FF), // 2 Tianguan (south horn)
            (4.48, 19.18, 0.92, 0xFFF0D8), // 3 Ain (Epsilon Tau)
            (4.33, 15.63, 0.92, 0xFFE8C8), // 4 Hyadum I (Gamma Tau)
            (4.01, 12.49, 0.94, 0xE8F0FF), // 5 Lambda Tau
            (3.79, 24.11, 1.18, 0xB8DCFF), // 6 Alcyone (Pleiades M45)
        ],
        edges: &[(1, 3), (3, 4), (4, 0), (0, 2), (4, 5), (3, 6)],
    },
    // 2. GEMINI — The Twins
    StellariumConstellation {
        iau: "GEM", name: "Gemini", subtitle: "The Immortal Twins",
        alpha_star: "Pollux (β Gem, 1.14m) & Castor", dist: "34 – 51 ly",
        center_ra_h: 7.10, center_dec_deg: 24.0,
        stars: &[
            (7.58, 31.89, 1.28, 0xE8F2FF), // 0 Castor
            (7.76, 28.03, 1.36, 0xFFC988), // 1 Pollux
            (6.63, 16.40, 1.18, 0xE6F0FF), // 2 Alhena
            (6.73, 25.13, 1.00, 0xFFE2AE), // 3 Mebsuta
            (6.38, 22.51, 1.00, 0xFFBE86), // 4 Tejat
            (7.34, 21.98, 0.95, 0xFFF2DC), // 5 Wasat
            (7.07, 20.57, 0.92, 0xFFEBC2), // 6 Mekbuda
        ],
        edges: &[(0, 1), (0, 3), (3, 4), (1, 5), (5, 6), (6, 2)],
    },
    // 3. AURIGA — The Charioteer
    StellariumConstellation {
        iau: "AUR", name: "Auriga", subtitle: "The Charioteer",
        alpha_star: "Capella (α Aur, 0.08m)", dist: "43 ly",
        center_ra_h: 5.65, center_dec_deg: 40.5,
        stars: &[
            (5.28, 46.00, 1.48, 0xFFE6A2), // 0 Capella
            (5.99, 44.95, 1.18, 0xE8F2FF), // 1 Menkalinan
            (5.99, 37.21, 1.05, 0xE4EEFF), // 2 Mahasim
            (5.44, 28.61, 1.18, 0xC8E2FF), // 3 Elnath
            (4.95, 33.17, 1.02, 0xFFB878), // 4 Hassaleh
        ],
        edges: &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 0)],
    },
    // 4. CANIS MAJOR — The Great Dog
    StellariumConstellation {
        iau: "CMA", name: "Canis Major", subtitle: "The Great Dog",
        alpha_star: "Sirius (α CMa, -1.46m — Brightest)", dist: "8.6 ly",
        center_ra_h: 6.85, center_dec_deg: -22.0,
        stars: &[
            (6.75, -16.72, 1.62, 0xD2E8FF), // 0 Sirius!
            (6.38, -17.96, 1.18, 0xB8D8FF), // 1 Mirzam
            (7.14, -26.39, 1.20, 0xFFE8BA), // 2 Wezen
            (6.98, -28.97, 1.26, 0xBBD8FF), // 3 Adhara
            (7.40, -29.30, 1.08, 0xC8E0FF), // 4 Aludra
            (7.05, -15.63, 0.90, 0xE2EEFF), // 5 Muliphein
        ],
        edges: &[(1, 0), (0, 5), (0, 2), (2, 3), (2, 4)],
    },
    // 5. URSA MAJOR — The Great Bear
    StellariumConstellation {
        iau: "UMA", name: "Ursa Major", subtitle: "The Great Bear",
        alpha_star: "Alioth (ε UMa, 1.77m) & Dubhe", dist: "81 – 124 ly",
        center_ra_h: 11.60, center_dec_deg: 54.0,
        stars: &[
            (11.06, 61.75, 1.28, 0xFFD298), // 0 Dubhe
            (11.03, 56.38, 1.18, 0xE6F0FF), // 1 Merak
            (11.90, 53.69, 1.16, 0xE8F2FF), // 2 Phecda
            (12.26, 57.03, 1.00, 0xEEF4FF), // 3 Megrez
            (12.90, 55.96, 1.30, 0xEAF2FF), // 4 Alioth
            (13.40, 54.93, 1.22, 0xEAF2FF), // 5 Mizar
            (13.79, 49.31, 1.26, 0xC4DEFF), // 6 Alkaid
            (9.52,  51.68, 0.96, 0xFFF0D6), // 7 Theta UMa
            (8.99,  48.04, 0.95, 0xEEF4FF), // 8 Talitha
            (10.37, 41.50, 0.94, 0xFFCE92), // 9 Tania Australis
            (11.31, 33.09, 0.94, 0xFFC888), // 10 Alula Borealis
        ],
        edges: &[
            (0, 1), (1, 2), (2, 3), (3, 0), (3, 4), (4, 5), (5, 6),
            (1, 7), (7, 8), (2, 9), (9, 10),
        ],
    },
    // 6. URSA MINOR — The Little Bear (Polaris!)
    StellariumConstellation {
        iau: "UMI", name: "Ursa Minor", subtitle: "The North Pole Star",
        alpha_star: "Polaris (α UMi, 1.98m)", dist: "433 ly",
        center_ra_h: 15.20, center_dec_deg: 78.0,
        stars: &[
            (2.53,  89.26, 1.34, 0xFFF2CA), // 0 Polaris
            (17.54, 86.59, 0.92, 0xEEF4FF), // 1 Yildun
            (16.76, 82.04, 0.92, 0xFFF0D8), // 2 Epsilon UMi
            (15.73, 77.79, 0.94, 0xE8F0FF), // 3 Zeta UMi
            (16.29, 75.76, 0.90, 0xF5EFE0), // 4 Eta UMi
            (14.84, 74.16, 1.26, 0xFFBE80), // 5 Kochab
            (15.35, 71.83, 1.08, 0xEAF2FF), // 6 Pherkad
        ],
        edges: &[(0, 1), (1, 2), (2, 3), (3, 5), (5, 6), (6, 4), (4, 3)],
    },
    // 7. CASSIOPEIA — The Seated Queen
    StellariumConstellation {
        iau: "CAS", name: "Cassiopeia", subtitle: "The Seated Queen",
        alpha_star: "Schedar (α Cas, 2.24m)", dist: "55 – 613 ly",
        center_ra_h: 1.05, center_dec_deg: 60.5,
        stars: &[
            (0.15, 59.15, 1.20, 0xFFF0DA), // 0 Caph
            (0.68, 56.54, 1.26, 0xFFC888), // 1 Schedar
            (0.95, 60.72, 1.28, 0xB8DCFF), // 2 Gamma Cas
            (1.43, 60.24, 1.12, 0xEAF2FF), // 3 Ruchbah
            (1.91, 63.67, 1.02, 0xC8E2FF), // 4 Segin
        ],
        edges: &[(0, 1), (1, 2), (2, 3), (3, 4)],
    },
    // 8. CYGNUS — The Northern Cross
    StellariumConstellation {
        iau: "CYG", name: "Cygnus", subtitle: "The Swan & Northern Cross",
        alpha_star: "Deneb (α Cyg, 1.25m)", dist: "1,400 – 2,600 ly",
        center_ra_h: 20.40, center_dec_deg: 40.5,
        stars: &[
            (20.69, 45.28, 1.44, 0xDCEBFF), // 0 Deneb
            (20.37, 40.26, 1.20, 0xFFF0CA), // 1 Sadr
            (19.51, 27.96, 1.08, 0xFFD28E), // 2 Albireo
            (19.75, 45.13, 1.08, 0xE6F0FF), // 3 Fawaris (Delta Cyg)
            (20.77, 33.97, 1.14, 0xFFD090), // 4 Gienah (Epsilon Cyg)
            (19.49, 51.73, 0.90, 0xFFF0DC), // 5 Iota Cyg (wingtip)
            (21.22, 30.23, 0.92, 0xFFE6BA), // 6 Zeta Cyg (wingtip)
        ],
        edges: &[(0, 1), (1, 2), (5, 3), (3, 1), (1, 4), (4, 6)],
    },
    // 9. LYRA — The Orphic Harp
    StellariumConstellation {
        iau: "LYR", name: "Lyra", subtitle: "The Celestial Harp",
        alpha_star: "Vega (α Lyr, 0.03m)", dist: "25 ly",
        center_ra_h: 18.82, center_dec_deg: 36.5,
        stars: &[
            (18.62, 38.78, 1.52, 0xCFE4FF), // 0 Vega
            (18.74, 37.60, 0.92, 0xEEF4FF), // 1 Zeta Lyr
            (18.91, 36.90, 0.90, 0xFFC288), // 2 Delta2 Lyr
            (18.83, 33.36, 1.02, 0xD8E8FF), // 3 Sheliak
            (18.98, 32.69, 1.04, 0xDCEBFF), // 4 Sulafat
        ],
        edges: &[(0, 1), (1, 2), (2, 4), (4, 3), (3, 1)],
    },
    // 10. AQUILA — The Eagle
    StellariumConstellation {
        iau: "AQL", name: "Aquila", subtitle: "The Soaring Eagle",
        alpha_star: "Altair (α Aql, 0.76m)", dist: "16.7 ly",
        center_ra_h: 19.65, center_dec_deg: 6.5,
        stars: &[
            (19.85,  8.87, 1.42, 0xE6F0FF), // 0 Altair
            (19.77, 10.61, 1.08, 0xFFC682), // 1 Tarazed
            (19.92,  6.41, 0.96, 0xFFF0D4), // 2 Alshain
            (19.09, 13.86, 1.04, 0xE8F2FF), // 3 Okab (Zeta Aql)
            (19.42,  3.11, 1.00, 0xFFF2DA), // 4 Delta Aql
            (20.19, -0.82, 1.02, 0xDCEBFF), // 5 Theta Aql
            (19.10, -4.88, 1.00, 0xCFE4FF), // 6 Lambda Aql
        ],
        edges: &[(1, 0), (0, 2), (3, 4), (4, 0), (4, 6), (0, 5)],
    },
    // 11. LEO — The Lion
    StellariumConstellation {
        iau: "LEO", name: "Leo", subtitle: "The Nemean Lion",
        alpha_star: "Regulus (α Leo, 1.36m)", dist: "36 – 79 ly",
        center_ra_h: 10.75, center_dec_deg: 16.5,
        stars: &[
            (10.14, 11.97, 1.36, 0xC8E0FF), // 0 Regulus
            (10.12, 16.76, 0.98, 0xE6F0FF), // 1 Eta Leo
            (10.33, 19.84, 1.22, 0xFFD292), // 2 Algieba
            (10.28, 23.42, 0.98, 0xFFF0D4), // 3 Adhafera
            (9.88,  26.01, 0.96, 0xFFCA8C), // 4 Rasalas
            (11.24, 20.52, 1.16, 0xEAF2FF), // 5 Zosma
            (11.24, 15.43, 1.04, 0xEEF4FF), // 6 Chertan
            (11.82, 14.57, 1.24, 0xEAF2FF), // 7 Denebola
        ],
        edges: &[(4, 3), (3, 2), (2, 1), (1, 0), (2, 5), (5, 7), (7, 6), (6, 0)],
    },
    // 12. SCORPIUS — The Scorpion
    StellariumConstellation {
        iau: "SCO", name: "Scorpius", subtitle: "The Celestial Scorpion",
        alpha_star: "Antares (α Sco, 1.06m)", dist: "550 ly",
        center_ra_h: 16.85, center_dec_deg: -30.0,
        stars: &[
            (16.49, -26.43, 1.46, 0xFFA468), // 0 Antares (red supergiant)
            (16.09, -19.81, 1.08, 0xC4DEFF), // 1 Graffias
            (16.00, -22.62, 1.14, 0xC2DCFF), // 2 Dschubba
            (15.98, -26.11, 1.04, 0xC6E0FF), // 3 Pi Sco
            (16.84, -34.29, 1.16, 0xFFCE8E), // 4 Larawag (Epsilon Sco)
            (16.86, -38.05, 1.06, 0xC8E2FF), // 5 Mu1 Sco
            (16.91, -42.36, 0.98, 0xFFE6B6), // 6 Zeta2 Sco
            (17.20, -43.24, 1.02, 0xFFF0D8), // 7 Eta Sco
            (17.62, -43.00, 1.20, 0xFFF2CC), // 8 Sargas
            (17.56, -37.10, 1.30, 0xC0DCFF), // 9 Shaula (stinger!)
        ],
        edges: &[(1, 2), (2, 3), (2, 0), (0, 4), (4, 5), (5, 6), (6, 7), (7, 8), (8, 9)],
    },
    // 13. SAGITTARIUS — The Archer (Teapot!)
    StellariumConstellation {
        iau: "SGR", name: "Sagittarius", subtitle: "The Galactic Core Archer",
        alpha_star: "Kaus Australis (ε Sgr, 1.79m)", dist: "143 ly",
        center_ra_h: 18.65, center_dec_deg: -28.5,
        stars: &[
            (18.40, -34.38, 1.28, 0xD8E8FF), // 0 Kaus Australis
            (18.09, -30.42, 1.08, 0xFFD292), // 1 Alnasl (spout)
            (18.35, -29.83, 1.12, 0xFFC686), // 2 Kaus Media
            (18.47, -25.42, 1.10, 0xFFD496), // 3 Kaus Borealis (lid)
            (18.92, -26.30, 1.24, 0xC4DEFF), // 4 Nunki
            (19.04, -29.88, 1.12, 0xEAF2FF), // 5 Ascella
            (19.12, -27.67, 1.00, 0xFFD090), // 6 Tau Sgr
            (18.76, -27.04, 0.98, 0xCCE2FF), // 7 Phi Sgr
        ],
        edges: &[(1, 2), (2, 0), (0, 5), (5, 6), (6, 4), (4, 7), (7, 3), (3, 2), (7, 2)],
    },
    // 14. ANDROMEDA — The Chained Princess
    StellariumConstellation {
        iau: "AND", name: "Andromeda", subtitle: "Home of Galaxy M31",
        alpha_star: "Alpheratz (α And, 2.06m)", dist: "97 ly (M31: 2.5M ly)",
        center_ra_h: 1.00, center_dec_deg: 36.5,
        stars: &[
            (0.14, 29.09, 1.26, 0xCFE4FF), // 0 Alpheratz
            (0.66, 30.86, 1.06, 0xFFCA88), // 1 Delta And
            (1.16, 35.62, 1.26, 0xFFB474), // 2 Mirach
            (2.07, 42.33, 1.24, 0xFFD294), // 3 Almach
            (0.79, 41.08, 0.92, 0xEEF4FF), // 4 Mu And (towards M31!)
        ],
        edges: &[(0, 1), (1, 2), (2, 3), (2, 4)],
    },
    // 15. PEGASUS — The Winged Horse (Great Square)
    StellariumConstellation {
        iau: "PEG", name: "Pegasus", subtitle: "The Great Winged Square",
        alpha_star: "Enif (ε Peg, 2.38m) & Markab", dist: "133 – 690 ly",
        center_ra_h: 22.95, center_dec_deg: 19.5,
        stars: &[
            (23.08, 15.21, 1.20, 0xDCEBFF), // 0 Markab
            (23.06, 28.08, 1.20, 0xFFB072), // 1 Scheat
            (0.22,  15.18, 1.12, 0xC4DEFF), // 2 Algenib
            (0.14,  29.09, 1.24, 0xCFE4FF), // 3 Alpheratz (shared corner)
            (21.74,  9.88, 1.22, 0xFFC27E), // 4 Enif (nose)
            (22.71, 10.83, 0.98, 0xDCEBFF), // 5 Homam (neck)
            (22.72, 30.22, 1.02, 0xFFE6AC), // 6 Matar (leg)
        ],
        edges: &[(0, 1), (1, 3), (3, 2), (2, 0), (0, 5), (5, 4), (1, 6)],
    },
    // 16. PERSEUS — The Hero
    StellariumConstellation {
        iau: "PER", name: "Perseus", subtitle: "Champion of Andromeda",
        alpha_star: "Mirfak (α Per, 1.79m) & Algol", dist: "93 – 510 ly",
        center_ra_h: 3.55, center_dec_deg: 44.5,
        stars: &[
            (3.41, 49.86, 1.30, 0xFFF2CC), // 0 Mirfak
            (3.14, 40.96, 1.24, 0xD2E6FF), // 1 Algol (Demon Star)
            (3.08, 53.51, 1.02, 0xFFE6AC), // 2 Gamma Per
            (2.84, 55.90, 0.94, 0xFFC484), // 3 Eta Per
            (3.72, 47.79, 1.04, 0xC8E0FF), // 4 Delta Per
            (3.96, 40.01, 1.06, 0xC2DCFF), // 5 Epsilon Per
            (3.90, 31.88, 1.06, 0xC4DEFF), // 6 Zeta Per
        ],
        edges: &[(3, 2), (2, 0), (0, 1), (0, 4), (4, 5), (5, 6)],
    },
    // 17. BOÖTES — The Herdsman
    StellariumConstellation {
        iau: "BOO", name: "Boötes", subtitle: "Guardian of the Bear",
        alpha_star: "Arcturus (α Boo, -0.05m)", dist: "36.7 ly",
        center_ra_h: 14.65, center_dec_deg: 30.5,
        stars: &[
            (14.26, 19.18, 1.54, 0xFFBC78), // 0 Arcturus!
            (14.75, 27.07, 1.18, 0xFFD69A), // 1 Izar
            (15.26, 33.31, 1.02, 0xFFE4AE), // 2 Delta Boo
            (15.03, 40.39, 1.02, 0xFFE2AA), // 3 Nekkar
            (14.53, 38.31, 1.06, 0xE8F0FF), // 4 Seginus
            (14.46, 30.37, 0.96, 0xFFCE92), // 5 Rho Boo
            (13.91, 18.40, 1.10, 0xFFF0CC), // 6 Muphrid
        ],
        edges: &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5), (5, 0), (0, 6)],
    },
    // 18. VIRGO — The Maiden
    StellariumConstellation {
        iau: "VIR", name: "Virgo", subtitle: "The Harvest Maiden",
        alpha_star: "Spica (α Vir, 0.97m)", dist: "250 ly",
        center_ra_h: 13.10, center_dec_deg: -2.0,
        stars: &[
            (13.42, -11.16, 1.40, 0xBAD8FF), // 0 Spica
            (12.69,  -1.45, 1.10, 0xFFF4DC), // 1 Porrima
            (13.04,  10.96, 1.12, 0xFFE6AC), // 2 Vindemiatrix
            (12.93,   3.40, 1.00, 0xFFB878), // 3 Auva (Delta Vir)
            (12.33,  -0.67, 0.94, 0xEEF4FF), // 4 Zaniah
            (11.84,   1.76, 0.96, 0xFFF4DC), // 5 Zavijava
            (13.58,  -0.60, 1.02, 0xEAF2FF), // 6 Heze
        ],
        edges: &[(0, 1), (1, 3), (3, 2), (1, 4), (4, 5), (0, 6), (6, 3)],
    },
    // 19. DRACO — The Dragon
    StellariumConstellation {
        iau: "DRA", name: "Draco", subtitle: "The Circumpolar Dragon",
        alpha_star: "Eltanin (γ Dra, 2.23m)", dist: "154 ly",
        center_ra_h: 17.50, center_dec_deg: 61.0,
        stars: &[
            (17.94, 51.49, 1.24, 0xFFBC7A), // 0 Eltanin (head)
            (17.51, 52.30, 1.14, 0xFFE6AE), // 1 Rastaban
            (17.89, 56.87, 0.96, 0xFFD294), // 2 Xi Dra
            (17.15, 65.71, 1.04, 0xD2E6FF), // 3 Zeta Dra
            (19.21, 67.66, 1.04, 0xFFE4AA), // 4 Altais (Delta Dra)
            (16.40, 61.51, 1.12, 0xFFE2A6), // 5 Eta Dra
            (15.42, 58.97, 1.00, 0xFFD090), // 6 Edasich
            (14.07, 64.38, 0.98, 0xEAF2FF), // 7 Thuban (ancient pole star!)
            (11.52, 69.33, 0.94, 0xFFBC7A), // 8 Gianfar (tail tip)
        ],
        edges: &[(0, 1), (1, 2), (2, 0), (2, 4), (4, 3), (3, 5), (5, 6), (6, 7), (7, 8)],
    },
    // 20. HERCULES — The Keystone Hero
    StellariumConstellation {
        iau: "HER", name: "Hercules", subtitle: "The Keystone & Cluster M13",
        alpha_star: "Kornephoros (β Her, 2.77m)", dist: "139 ly (M13: 22k ly)",
        center_ra_h: 17.05, center_dec_deg: 32.0,
        stars: &[
            (16.50, 21.49, 1.12, 0xFFE2A6), // 0 Kornephoros
            (16.69, 31.60, 1.12, 0xFFF2D2), // 1 Zeta Her (Keystone SW)
            (16.71, 38.92, 1.02, 0xFFE6B0), // 2 Eta Her (Keystone NW — M13 edge!)
            (17.25, 36.81, 1.08, 0xFFC282), // 3 Pi Her (Keystone NE)
            (17.25, 24.84, 1.08, 0xEAF2FF), // 4 Delta Her (Sarin)
            (17.01, 30.93, 0.96, 0xEAF2FF), // 5 Epsilon Her (Keystone SE)
            (17.94, 37.25, 0.96, 0xFFE2A8), // 6 Theta Her
        ],
        edges: &[(0, 1), (1, 2), (2, 3), (3, 5), (5, 1), (5, 4), (3, 6)],
    },
    // 21. CORONA BOREALIS — The Northern Crown
    StellariumConstellation {
        iau: "CRB", name: "Corona Borealis", subtitle: "The Northern Crown",
        alpha_star: "Alphecca (α CrB, 2.23m)", dist: "75 ly",
        center_ra_h: 15.72, center_dec_deg: 29.0,
        stars: &[
            (15.55, 31.36, 0.94, 0xDCEBFF), // 0 Theta CrB
            (15.46, 29.11, 0.98, 0xF2F6FF), // 1 Beta CrB (Nusakan)
            (15.58, 26.71, 1.24, 0xDCEBFF), // 2 Alphecca!
            (15.71, 26.30, 0.96, 0xEAF2FF), // 3 Gamma CrB
            (15.83, 26.07, 0.92, 0xFFF0CC), // 4 Delta CrB
            (15.96, 26.88, 0.96, 0xFFCE8E), // 5 Epsilon CrB
        ],
        edges: &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)],
    },
    // 22. CENTAURUS — The Centaur (Alpha Centauri!)
    StellariumConstellation {
        iau: "CEN", name: "Centaurus", subtitle: "Nearest Stellar Neighbor",
        alpha_star: "Rigil Kentaurus (α Cen, -0.27m)", dist: "4.37 ly",
        center_ra_h: 13.85, center_dec_deg: -48.5,
        stars: &[
            (14.66, -60.83, 1.56, 0xFFF0C6), // 0 Alpha Centauri!
            (14.06, -60.37, 1.44, 0xBAD8FF), // 1 Hadar (Beta Cen)
            (14.11, -36.37, 1.20, 0xFFCE8E), // 2 Menkent (Theta Cen)
            (13.92, -47.29, 1.12, 0xC4DEFF), // 3 Zeta Cen
            (13.67, -53.47, 1.16, 0xC2DCFF), // 4 Epsilon Cen
            (12.69, -48.96, 1.18, 0xEAF2FF), // 5 Muhlifain (Gamma Cen)
        ],
        edges: &[(0, 1), (1, 4), (4, 3), (3, 2), (4, 5)],
    },
    // 23. CRUX — The Southern Cross
    StellariumConstellation {
        iau: "CRU", name: "Crux", subtitle: "The Southern Cross",
        alpha_star: "Acrux (α Cru, 0.76m) & Mimosa", dist: "88 – 320 ly",
        center_ra_h: 12.45, center_dec_deg: -59.5,
        stars: &[
            (12.44, -63.10, 1.44, 0xB8D8FF), // 0 Acrux
            (12.80, -59.69, 1.38, 0xBCD8FF), // 1 Mimosa
            (12.52, -57.11, 1.32, 0xFFA86B), // 2 Gacrux (red giant)
            (12.25, -58.75, 1.10, 0xC8E0FF), // 3 Imai (Delta Cru)
        ],
        edges: &[(2, 0), (1, 3)],
    },
];

#[inline]
pub fn ra_dec_to_unit_vec(ra_hours: f32, dec_deg: f32) -> [f32; 3] {
    // Inside-looking-out celestial sphere: North = +Y, East (+RA) = screen LEFT!
    let ra = (ra_hours / 24.0) * TAU;
    let dec = dec_deg.to_radians();
    let cd = dec.cos();
    [-cd * ra.sin(), dec.sin(), cd * ra.cos()]
}

/// Synchronized 3D Stellarium perspective camera matching `HLSL_CONSTELLATION_ATLAS`!
/// Projects any constellation's J2000 center `(RA, Dec)` onto screen `(u, v, view_z)`.
pub fn stellarium_constellation_screen_uv(
    idx: usize,
    elapsed_sec: f32,
    aspect: f32,
    cursor: (f32, f32, f32, f32),
) -> Option<(f32, f32, f32)> {
    let c = STELLARIUM_24.get(idx)?;
    stellarium_project_ra_dec(c.center_ra_h, c.center_dec_deg, elapsed_sec, aspect, cursor)
}

pub fn stellarium_project_ra_dec(
    ra_hours: f32,
    dec_deg: f32,
    elapsed_sec: f32,
    aspect: f32,
    cursor: (f32, f32, f32, f32),
) -> Option<(f32, f32, f32)> {
    let a = aspect.max(0.5);
    let mouse_w = cursor.2.clamp(0.0, 1.0);
    // Moving cursor/pan RIGHT looks further West (decreasing RA), while diurnal drift gently sweeps East->West.
    // Default framing centers Orion cleanly above the bottom Windows Taskbar / AutumnDeck Dock!
    let cam_ra = 5.55 * (TAU / 24.0) + elapsed_sec * 0.010 - (cursor.0 - 0.5) * 4.40 * mouse_w - cursor.3;
    let cam_dec = (0.08 - (cursor.1 - 0.5) * 2.40 * mouse_w).clamp(-1.32, 1.36);
    let fov_tan = 0.95f32; // ~90 deg wide-field Stellarium sky dome

    let cd = cam_dec.cos();
    let sd = cam_dec.sin();
    let sr = cam_ra.sin();
    let cr = cam_ra.cos();

    let fwd = [-cd * sr, sd, cd * cr];
    let right = [cr, 0.0, sr];
    // up = d(fwd)/d(dec) = (sd * sr, cd, -sd * cr) -> Celestial North points UP!
    let up = [sd * sr, cd, -sd * cr];

    let s = ra_dec_to_unit_vec(ra_hours, dec_deg);
    let dz = s[0] * fwd[0] + s[1] * fwd[1] + s[2] * fwd[2];
    if dz <= 0.16 {
        return None;
    }
    let dx = (s[0] * right[0] + s[1] * right[1] + s[2] * right[2]) / (dz * fov_tan);
    let dy = -(s[0] * up[0] + s[1] * up[1] + s[2] * up[2]) / (dz * fov_tan);

    let u = 0.5 + dx / a;
    let v = 0.5 + dy;
    if (-0.05..=1.05).contains(&u) && (-0.05..=1.05).contains(&v) {
        Some((u, v, dz))
    } else {
        None
    }
}

#[inline]
fn rgb_f(hex: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((hex >> 16) & 0xFF) as f32 / 255.0,
        g: ((hex >> 8) & 0xFF) as f32 / 255.0,
        b: (hex & 0xFF) as f32 / 255.0,
        a,
    }
}

#[inline]
fn hash2(x: f32, y: f32) -> f32 {
    let s = (x * 127.1 + y * 311.7).sin() * 43758.5453;
    s - s.floor()
}

/// Bakes the 4K Equirectangular 3D Stellarium Celestial Dome (`4096x2048` in `high_res`, `1280x640` in test/thumb):
/// - `art`: Curved equatorial RA/Dec grid, golden ecliptic circle, 3,200 spectral Hipparcos stars,
///   and all 24 real IAU constellations with latitude-compensated round stars, spikes & labels!
/// - `mask`: `R` = `(constellation_id + 1) / 32.0` around each constellation, `G` = line/star luminance for live 3D hover boost!
pub fn bake_stellarium_dome_4k(
    high_res: bool,
) -> Result<(Vec<u8>, u32, u32, Vec<u8>, u32, u32), String> {
    let (w, h) = if high_res { (4096u32, 2048u32) } else { (1280u32, 640u32) };

    let art = unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
            .map_err(|e| format!("D2D Stellarium: {}", e))?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
            .map_err(|e| format!("DW Stellarium: {}", e))?;
        let hdc = CreateCompatibleDC(None);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| format!("DIB Stellarium: {}", e))?;
        let old = SelectObject(hdc, hbmp.into());
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            ..Default::default()
        };
        let dc_rt: ID2D1DCRenderTarget = d2d
            .CreateDCRenderTarget(&props)
            .map_err(|e| format!("DCRT Stellarium: {}", e))?;
        let rc = RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        dc_rt.BindDC(hdc, &rc).map_err(|e| format!("BindDC Stellarium: {}", e))?;
        let rt: ID2D1RenderTarget = dc_rt.cast().map_err(|e| format!("cast Stellarium: {}", e))?;

        let wf = w as f32;
        let hf = h as f32;
        let s = hf / 1024.0;

        rt.BeginDraw();
        rt.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

        let map_eq = |ra_h: f32, dec_d: f32| -> (f32, f32, f32) {
            // Inside-looking-out East-left sky dome: higher RA maps to smaller `u` (LEFT on screen),
            // matching `dirToEqUv(dir)` so constellations match the real sky while text reads left-to-right!
            let u = (1.0 - ra_h / 24.0).rem_euclid(1.0);
            let v = ((90.0 - dec_d) / 180.0).clamp(0.002, 0.998);
            let stretch = (1.0 / dec_d.to_radians().cos().abs().max(0.20)).min(5.0);
            (u * wf, v * hf, stretch)
        };

        // 1. Stellarium Equatorial RA/Dec Graticule (delicate razor-thin astrometric lines)
        if let Ok(gr) = rt.CreateSolidColorBrush(&rgb_f(0x4E82BE, 0.14), None) {
            for ra_i in 0..24 {
                let x = (ra_i as f32 / 24.0) * wf;
                let y_top = (10.0 / 180.0) * hf;
                let y_bot = (170.0 / 180.0) * hf;
                rt.DrawLine(
                    Vector2 { X: x, Y: y_top },
                    Vector2 { X: x, Y: y_bot },
                    &gr,
                    (if ra_i % 6 == 0 { 0.85 } else { 0.50 }) * s,
                    None,
                );
            }
            for dec_d in [-75, -60, -45, -30, -15, 0, 15, 30, 45, 60, 75] {
                let y = ((90.0 - dec_d as f32) / 180.0) * hf;
                let w_line = if dec_d == 0 { 0.92 * s } else { 0.50 * s };
                rt.DrawLine(Vector2 { X: 0.0, Y: y }, Vector2 { X: wf, Y: y }, &gr, w_line, None);
            }
        }

        // 2. Golden Ecliptic Great Circle (`23.44°` obliquity passing through the 12 Zodiac constellations!)
        if let Ok(ecl) = rt.CreateSolidColorBrush(&rgb_f(0xE8B458, 0.28), None) {
            let obliq = 23.44f32.to_radians();
            for step in 0..180 {
                if step % 2 == 1 {
                    continue; // Crisp Stellarium dashed ecliptic arc
                }
                let l0 = (step as f32 / 180.0) * TAU;
                let l1 = ((step + 1) as f32 / 180.0) * TAU;
                let to_uv = |lam: f32| -> (f32, f32) {
                    let dec = (lam.sin() * obliq.sin()).asin();
                    let ra = (lam.sin() * obliq.cos()).atan2(lam.cos()).rem_euclid(TAU);
                    (((1.0 - ra / TAU).rem_euclid(1.0)) * wf, (0.5 - dec / PI) * hf)
                };
                let p0 = to_uv(l0);
                let p1 = to_uv(l1);
                if (p1.0 - p0.0).abs() < wf * 0.4 {
                    rt.DrawLine(Vector2 { X: p0.0, Y: p0.1 }, Vector2 { X: p1.0, Y: p1.1 }, &ecl, 0.90 * s, None);
                }
            }
        }

        // 3. 4,200 Background Hipparcos-style Pinpoint Spectral Stars (uniformly distributed on the 3D sphere!)
        let spec_palette = [0xBAD8FFu32, 0xDCEBFF, 0xF4F7FF, 0xFFF2D6, 0xFFD296, 0xFFB276];
        let mut brushes = Vec::with_capacity(spec_palette.len());
        for &hex in &spec_palette {
            if let Ok(b) = rt.CreateSolidColorBrush(&rgb_f(hex, 0.88), None) {
                brushes.push(b);
            }
        }
        if brushes.len() == spec_palette.len() {
            for si in 0..4200 {
                let fi = si as f32;
                let u_rand = hash2(fi * 1.17, 3.71);
                let z_rand = hash2(fi * 2.31, 9.13) * 2.0 - 1.0; // uniform cos-latitude on sphere!
                let dec_rad = z_rand.clamp(-0.995, 0.995).asin();
                let stretch = (1.0 / dec_rad.cos().max(0.20)).min(5.0);
                let sx = u_rand * wf;
                let sy = (0.5 - dec_rad / PI) * hf;
                let mag_r = (0.28 + hash2(fi * 0.73, 5.19).powi(4) * 0.72) * s;
                let b_idx = (si * 7) % brushes.len();
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: Vector2 { X: sx, Y: sy },
                        radiusX: mag_r * stretch,
                        radiusY: mag_r,
                    },
                    &brushes[b_idx],
                );
            }
        }

        // 4. All 24 Real Stellarium Constellations: crisp lines, pinpoint optical stars, spikes & clean names!
        let line_br = rt.CreateSolidColorBrush(&rgb_f(0x6CB4FF, 0.50), None).ok();
        let spike_br = rt.CreateSolidColorBrush(&rgb_f(0xDCEEFF, 0.68), None).ok();
        let tf_name: Option<IDWriteTextFormat> = dw
            .CreateTextFormat(
                w!("Segoe UI Variable Display"),
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                9.5 * s,
                w!("en-US"),
            )
            .ok();
        if let Some(ref tf) = tf_name {
            let _ = tf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        let tf_sub: Option<IDWriteTextFormat> = dw
            .CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                6.8 * s,
                w!("en-US"),
            )
            .ok();
        if let Some(ref tf) = tf_sub {
            let _ = tf.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = tf.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = tf.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }

        let draw_wrapped_line = |x0: f32, y0: f32, x1: f32, y1: f32, br: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush, sw: f32| {
            let dx = x1 - x0;
            if dx.abs() <= wf * 0.5 {
                rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, br, sw, None);
            } else if dx > 0.0 {
                // Wraps across `x = 0` (`x0` near left, `x1` near right)
                rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1 - wf, Y: y1 }, br, sw, None);
                rt.DrawLine(Vector2 { X: x0 + wf, Y: y0 }, Vector2 { X: x1, Y: y1 }, br, sw, None);
            } else {
                rt.DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1 + wf, Y: y1 }, br, sw, None);
                rt.DrawLine(Vector2 { X: x0 - wf, Y: y0 }, Vector2 { X: x1, Y: y1 }, br, sw, None);
            }
        };

        // Collect all constellation star positions, edges & centers so labels never overlap
        // bright stars, lines, or drift into a neighboring constellation's territory!
        let mut all_star_px: Vec<(f32, f32)> = Vec::with_capacity(220);
        let mut all_edges_px: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(240);
        let mut all_centers_px: Vec<(f32, f32)> = Vec::with_capacity(STELLARIUM_24.len());
        for c in &STELLARIUM_24 {
            let (ccx, ccy, _) = map_eq(c.center_ra_h, c.center_dec_deg);
            all_centers_px.push((ccx, ccy));
            for &(ra_h, dec_d, _, _) in c.stars {
                let (sx, sy, _) = map_eq(ra_h, dec_d);
                all_star_px.push((sx, sy));
            }
            for &(a, b) in c.edges {
                let (ax, ay, _) = map_eq(c.stars[a].0, c.stars[a].1);
                let (bx, by, _) = map_eq(c.stars[b].0, c.stars[b].1);
                let mut dx = bx - ax;
                if dx > wf * 0.5 {
                    dx -= wf;
                } else if dx < -wf * 0.5 {
                    dx += wf;
                }
                all_edges_px.push((ax, ay, ax + dx, by));
            }
        }
        let mut placed_labels: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(STELLARIUM_24.len());

        for (ci_self, c) in STELLARIUM_24.iter().enumerate() {
            if let Some(ref lbr) = line_br {
                for &(a, b) in c.edges {
                    let pa = map_eq(c.stars[a].0, c.stars[a].1);
                    let pb = map_eq(c.stars[b].0, c.stars[b].1);
                    draw_wrapped_line(pa.0, pa.1, pb.0, pb.1, lbr, 0.95 * s);
                }
            }

            let (cx_raw, cy_raw, _) = map_eq(c.center_ra_h, c.center_dec_deg);
            let mut min_ux = f32::INFINITY;
            let mut max_ux = f32::NEG_INFINITY;
            let mut min_uy = f32::INFINITY;
            let mut max_uy = f32::NEG_INFINITY;

            for &(ra_h, dec_d, rel_sz, hex) in c.stars {
                let (sx, sy, stretch) = map_eq(ra_h, dec_d);
                let mut dx_u = sx - cx_raw;
                if dx_u > wf * 0.5 {
                    dx_u -= wf;
                } else if dx_u < -wf * 0.5 {
                    dx_u += wf;
                }
                let ux = cx_raw + dx_u;
                min_ux = min_ux.min(ux);
                max_ux = max_ux.max(ux);
                min_uy = min_uy.min(sy);
                max_uy = max_uy.max(sy);

                let r = 1.15 * rel_sz * s;
                // Tight concentrated optical corona (stays razor-sharp when projected onto 4K/8K dome!)
                let stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: rgb_f(hex, 0.78) },
                    D2D1_GRADIENT_STOP { position: 0.35, color: rgb_f(hex, 0.24) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: rgb_f(hex, 0.0) },
                ];
                if let Ok(coll) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                    let gprops = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: Vector2 { X: sx, Y: sy },
                        gradientOriginOffset: Vector2 { X: 0.0, Y: 0.0 },
                        radiusX: (r * 2.4 * stretch).max(1.0),
                        radiusY: (r * 2.4).max(1.0),
                    };
                    if let Ok(gbr) = rt.CreateRadialGradientBrush(&gprops, None, &coll) {
                        rt.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: Vector2 { X: sx, Y: sy },
                                radiusX: r * 2.4 * stretch,
                                radiusY: r * 2.4,
                            },
                            &gbr,
                        );
                    }
                }
                // Crisp 4-point telescope diffraction spikes on primary navigation stars
                if rel_sz >= 1.24 {
                    if let Some(ref sb) = spike_br {
                        let sl = r * 3.1;
                        rt.DrawLine(
                            Vector2 { X: sx - sl * stretch, Y: sy },
                            Vector2 { X: sx + sl * stretch, Y: sy },
                            sb,
                            0.62 * s,
                            None,
                        );
                        rt.DrawLine(
                            Vector2 { X: sx, Y: sy - sl },
                            Vector2 { X: sx, Y: sy + sl },
                            sb,
                            0.62 * s,
                            None,
                        );
                    }
                }
                if let Ok(core_br) = rt.CreateSolidColorBrush(&rgb_f(0xFFFDF8, 1.0), None) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: Vector2 { X: sx, Y: sy },
                            radiusX: r * stretch,
                            radiusY: r,
                        },
                        &core_br,
                    );
                }
            }

            // Smart non-overlapping Stellarium label placement cleanly outside stars/lines & neighboring constellations!
            let mid_ux = 0.5 * (min_ux + max_ux);
            let mid_uy = 0.5 * (min_uy + max_uy);
            let stretch_c = (1.0 / c.center_dec_deg.to_radians().cos().abs().max(0.20)).min(2.6);
            let candidates = [
                (mid_ux, max_uy + 14.5 * s, 0.0f32),
                (min_ux * 0.25 + max_ux * 0.75, max_uy + 14.0 * s, -0.5),
                (min_ux * 0.75 + max_ux * 0.25, max_uy + 14.0 * s, -0.5),
                (mid_ux, min_uy - 17.0 * s, -0.9),
                (cx_raw, cy_raw, -1.4), // Clean open center for wide hollow polygons (e.g. Auriga, Pegasus!)
                (max_ux + 34.0 * s * stretch_c, mid_uy, -1.8),
                (min_ux - 34.0 * s * stretch_c, mid_uy, -1.8),
                (max_ux + 24.0 * s * stretch_c, max_uy + 10.0 * s, -2.3),
                (min_ux - 24.0 * s * stretch_c, max_uy + 10.0 * s, -2.3),
            ];
            let mut best_lx = mid_ux.rem_euclid(wf);
            let mut best_ly = (max_uy + 14.5 * s).clamp(24.0 * s, hf - 24.0 * s);
            let mut best_score = f32::NEG_INFINITY;

            for &(rx, ry, pref_bias) in &candidates {
                let lx = rx.rem_euclid(wf);
                let ly = ry.clamp(24.0 * s, hf - 24.0 * s);
                let dec_cand = 90.0 - (ly / hf) * 180.0;
                let st_cand = (1.0 / dec_cand.to_radians().cos().abs().max(0.20)).min(3.5);

                // Penalize proximity to ANY bright constellation star
                let mut pen = 0.0f32;
                let half_w_ang = (c.name.len() as f32 * 3.1 + 10.0) * s;
                let half_h_ang = 10.5 * s;
                for &(sx, sy) in &all_star_px {
                    let mut dx = (sx - lx).abs();
                    dx = dx.min(wf - dx) / st_cand;
                    let dy = (sy - ly).abs();
                    let rx_o = (dx - half_w_ang).max(0.0);
                    let ry_o = (dy - half_h_ang).max(0.0);
                    let d = (rx_o * rx_o + ry_o * ry_o).sqrt();
                    if d < 10.0 * s {
                        pen += (10.0 * s - d) * 3.5;
                    }
                }
                // Penalize crossing ANY constellation's asterism lines
                for &(ax, ay, bx, by) in &all_edges_px {
                    let mid_ex = 0.5 * (ax + bx);
                    let mut lx_rel = lx;
                    if lx_rel - mid_ex > wf * 0.5 {
                        lx_rel -= wf;
                    } else if lx_rel - mid_ex < -wf * 0.5 {
                        lx_rel += wf;
                    }
                    let vx = bx - ax;
                    let vy = by - ay;
                    let len2 = (vx * vx + vy * vy).max(1e-4);
                    let t = (((lx_rel - ax) * vx + (ly - ay) * vy) / len2).clamp(0.0, 1.0);
                    let px_seg = ax + vx * t;
                    let py_seg = ay + vy * t;
                    let d_seg = (((lx_rel - px_seg) / st_cand).powi(2) + (ly - py_seg).powi(2)).sqrt();
                    if d_seg < 12.5 * s {
                        pen += (12.5 * s - d_seg) * 3.0;
                    }
                }
                // Penalize drifting closer to a NEIGHBOR constellation's center than to our own!
                let mut d_ctr = (lx - cx_raw).abs();
                d_ctr = d_ctr.min(wf - d_ctr) / st_cand;
                let dist_self = (d_ctr * d_ctr + (ly - cy_raw).powi(2)).sqrt();
                for (oi, &(ocx, ocy)) in all_centers_px.iter().enumerate() {
                    if oi == ci_self {
                        continue;
                    }
                    let mut odx = (lx - ocx).abs();
                    odx = odx.min(wf - odx) / st_cand;
                    let dist_other = (odx * odx + (ly - ocy).powi(2)).sqrt();
                    if dist_other < dist_self * 1.08 {
                        pen += (dist_self * 1.08 - dist_other) * 2.2;
                    }
                }
                // Penalize overlap with already-placed labels
                for &(plx, ply, plhw, plhh) in &placed_labels {
                    let mut dx = (plx - lx).abs();
                    dx = dx.min(wf - dx);
                    let dy = (ply - ly).abs();
                    if dx < (plhw + half_w_ang * st_cand) && dy < (plhh + half_h_ang) {
                        pen += 120.0;
                    }
                }
                let score = pref_bias - pen - (dist_self / s) * 0.04;
                if score > best_score {
                    best_score = score;
                    best_lx = lx;
                    best_ly = ly;
                }
            }

            let dec_lbl = 90.0 - (best_ly / hf) * 180.0;
            let l_stretch = (1.0 / dec_lbl.to_radians().cos().abs().max(0.20)).min(2.2);
            let box_w = 88.0 * s * l_stretch;
            let est_hw = (c.name.len() as f32 * 3.1 + 10.0) * s * l_stretch;
            placed_labels.push((best_lx, best_ly, est_hw, 11.0 * s));

            let up_name = c.name.to_uppercase();
            let wide_name: Vec<u16> = up_name.encode_utf16().collect();
            let wide_iau: Vec<u16> = c.iau.encode_utf16().collect();
            let shadow_br = rt.CreateSolidColorBrush(&rgb_f(0x020610, 0.85), None).ok();
            let name_br = rt.CreateSolidColorBrush(&rgb_f(0xC2E2FF, 0.90), None).ok();
            let iau_br = rt.CreateSolidColorBrush(&rgb_f(0x88B2DC, 0.62), None).ok();

            // Wrap-duplicate label if close to the RA = 0h/24h texture edge so it never clips!
            let mut draw_xs = [best_lx, -1e9, -1e9];
            let mut n_xs = 1usize;
            if best_lx < box_w {
                draw_xs[n_xs] = best_lx + wf;
                n_xs += 1;
            } else if best_lx > wf - box_w {
                draw_xs[n_xs] = best_lx - wf;
                n_xs += 1;
            }
            for &lx in &draw_xs[..n_xs] {
                if let (Some(ref tf), Some(ref tbr)) = (&tf_name, &name_br) {
                    if let Some(ref sbr) = shadow_br {
                        rt.DrawText(
                            &wide_name,
                            tf,
                            &D2D_RECT_F {
                                left: lx - box_w + 0.9 * s,
                                top: best_ly - 7.0 * s + 0.9 * s,
                                right: lx + box_w + 0.9 * s,
                                bottom: best_ly + 6.5 * s + 0.9 * s,
                            },
                            sbr,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                    }
                    rt.DrawText(
                        &wide_name,
                        tf,
                        &D2D_RECT_F { left: lx - box_w, top: best_ly - 7.0 * s, right: lx + box_w, bottom: best_ly + 6.5 * s },
                        tbr,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                if let (Some(ref tf), Some(ref sbr)) = (&tf_sub, &iau_br) {
                    rt.DrawText(
                        &wide_iau,
                        tf,
                        &D2D_RECT_F { left: lx - box_w, top: best_ly + 5.5 * s, right: lx + box_w, bottom: best_ly + 15.0 * s },
                        sbr,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
            }
        }

        let _ = rt.EndDraw(None, None);
        let len = (w as usize) * (h as usize) * 4;
        let bgra = std::slice::from_raw_parts(bits as *const u8, len);
        let mut rgba = vec![0u8; len];
        for i in (0..len).step_by(4) {
            let b = bgra[i];
            let g = bgra[i + 1];
            let r = bgra[i + 2];
            let a = bgra[i + 3];
            if a == 255 || a == 0 {
                rgba[i] = r;
                rgba[i + 1] = g;
                rgba[i + 2] = b;
                rgba[i + 3] = a;
            } else {
                let inv = 255.0 / (a as f32);
                rgba[i] = ((r as f32) * inv).min(255.0) as u8;
                rgba[i + 1] = ((g as f32) * inv).min(255.0) as u8;
                rgba[i + 2] = ((b as f32) * inv).min(255.0) as u8;
                rgba[i + 3] = a;
            }
        }
        SelectObject(hdc, old);
        let _ = DeleteObject(hbmp.into());
        let _ = DeleteDC(hdc);
        rgba
    };

    // Build compact spherical Voronoi constellation ID mask (`512x256`) so pointing at ANY of the
    // 24 constellations in 3D highlights its stars & lines smoothly in HLSL!
    let (mw, mh) = (512u32, 256u32);
    let centers_3d: Vec<[f32; 3]> = STELLARIUM_24
        .iter()
        .map(|c| ra_dec_to_unit_vec(c.center_ra_h, c.center_dec_deg))
        .collect();
    let mut mask = vec![0u8; (mw * mh * 4) as usize];
    for py in 0..mh {
        let dec = PI * (0.5 - (py as f32 + 0.5) / mh as f32);
        let cd = dec.cos();
        let sd = dec.sin();
        for px in 0..mw {
            // `theta = u * TAU = atan2(d.x, d.z)` matches `dirToEqUv(dir)` for inside-looking-out East-left sky!
            let theta = ((px as f32 + 0.5) / mw as f32) * TAU;
            let dir = [cd * theta.sin(), sd, cd * theta.cos()];
            let mut best_id = 0usize;
            let mut best_dot = -1.0f32;
            for (ci, c3) in centers_3d.iter().enumerate() {
                let dp = dir[0] * c3[0] + dir[1] * c3[1] + dir[2] * c3[2];
                if dp > best_dot {
                    best_dot = dp;
                    best_id = ci + 1;
                }
            }
            let proximity = ((best_dot - 0.88) / 0.11).clamp(0.0, 1.0);
            let mi = ((py * mw + px) * 4) as usize;
            mask[mi] = if proximity > 0.01 { (best_id * 8) as u8 } else { 0 };
            mask[mi + 1] = (proximity * 255.0) as u8;
            mask[mi + 2] = 0;
            mask[mi + 3] = 255;
        }
    }

    Ok((art, w, h, mask, mw, mh))
}
